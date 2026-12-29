//! Cross-platform secure credential storage abstractions.
//!
//! Never degrades silently to plaintext disk persistence.

use std::collections::HashMap;
use std::path::Path;
use std::sync::RwLock;

use async_trait::async_trait;
use forgecue_models::{CoreError, ErrorKind};
#[cfg(all(feature = "os-keyring", not(target_os = "linux")))]
use secrecy::ExposeSecret;
use secrecy::SecretString;

/// Service namespace in OS credential vaults (macOS Keychain, Windows Credential Manager,
/// Linux Secret Service).
pub const DEFAULT_KEYRING_SERVICE: &str = "io.forgecue.credentials";

/// Derive a deterministic, isolated OS keyring service namespace for a custom storage directory.
///
/// Uses ancestor-based canonicalization so the derived namespace is identical **both before and
/// after** `dir` is created on disk (even through symlinks such as `/tmp` -> `/private/tmp` or
/// relative paths like `./data`).
pub fn derive_keyring_service_for_dir(dir: &Path) -> String {
    let canonical = canonicalize_or_resolve_ancestor(dir);
    let raw = canonical.to_string_lossy();
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in raw.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{DEFAULT_KEYRING_SERVICE}.dir-{hash:016x}")
}

fn canonicalize_or_resolve_ancestor(path: &Path) -> std::path::PathBuf {
    use std::path::{Component, PathBuf};

    let abs = if path.is_absolute() {
        path.to_path_buf()
    } else if let Ok(cwd) = std::env::current_dir() {
        cwd.join(path)
    } else {
        path.to_path_buf()
    };

    // Lexically normalize `.` and `..` before walking ancestors.
    let mut normalized = PathBuf::new();
    for comp in abs.components() {
        match comp {
            Component::CurDir => {}
            Component::ParentDir => {
                normalized.pop();
            }
            other => normalized.push(other.as_os_str()),
        }
    }

    if let Ok(canon) = std::fs::canonicalize(&normalized) {
        return canon;
    }

    // Walk up until the longest existing ancestor, canonicalize it, then re-append tail segments.
    let mut tail = Vec::new();
    let mut cur = normalized.as_path();
    while let Some(parent) = cur.parent() {
        if let Some(name) = cur.file_name() {
            tail.push(name.to_os_string());
        }
        if let Ok(canon_parent) = std::fs::canonicalize(parent) {
            let mut out = canon_parent;
            for seg in tail.into_iter().rev() {
                out.push(seg);
            }
            return out;
        }
        cur = parent;
    }

    normalized
}

/// Abstract secure credential store.
///
/// Implementations must never log secrets and must never silently persist
/// secrets in plaintext on disk.
#[async_trait]
pub trait CredentialStore: Send + Sync {
    /// Persist a secret under `key`.
    async fn set_secret(&self, key: &str, secret: SecretString) -> Result<(), CoreError>;

    /// Retrieve a stored secret, or `Ok(None)` if absent.
    async fn get_secret(&self, key: &str) -> Result<Option<SecretString>, CoreError>;

    /// Remove a stored secret (idempotent if already absent).
    async fn delete_secret(&self, key: &str) -> Result<(), CoreError>;

    /// Human-readable backend identifier for diagnostics (never contains secrets).
    fn backend_name(&self) -> &'static str;
}

/// Fail-closed credential store used when `os-keyring` support is disabled and no explicit
/// store or in-memory mode was configured.
#[derive(Debug, Default, Clone, Copy)]
pub struct UnavailableCredentialStore;

#[async_trait]
impl CredentialStore for UnavailableCredentialStore {
    async fn set_secret(&self, _key: &str, _secret: SecretString) -> Result<(), CoreError> {
        Err(CoreError::new(
            ErrorKind::CredentialStoreUnavailable,
            "OS credential store support is disabled; enable the `os-keyring` feature or configure an explicit CredentialStore",
        ))
    }

    async fn get_secret(&self, _key: &str) -> Result<Option<SecretString>, CoreError> {
        Err(CoreError::new(
            ErrorKind::CredentialStoreUnavailable,
            "OS credential store support is disabled; enable the `os-keyring` feature or configure an explicit CredentialStore",
        ))
    }

    async fn delete_secret(&self, _key: &str) -> Result<(), CoreError> {
        Err(CoreError::new(
            ErrorKind::CredentialStoreUnavailable,
            "OS credential store support is disabled; enable the `os-keyring` feature or configure an explicit CredentialStore",
        ))
    }

    fn backend_name(&self) -> &'static str {
        "unavailable"
    }
}

/// Native OS credential vault:
/// - macOS: Keychain Services (`keyring` `apple-native` / `security-framework`)
/// - Windows: Windows Credential Manager (`keyring` `windows-native`)
/// - Linux: freedesktop.org Secret Service (`secret-service` 6.x over `zbus` 6.x + pure-Rust crypto)
///
/// Fails closed with `ErrorKind::CredentialStoreUnavailable` if the OS keyring
/// is inaccessible (e.g., headless servers without D-Bus/Secret Service).
#[cfg(feature = "os-keyring")]
#[derive(Debug, Clone)]
pub struct OsCredentialStore {
    service: String,
}

#[cfg(feature = "os-keyring")]
impl OsCredentialStore {
    /// Create an OS credential store scoped to the given service namespace.
    pub fn new(service: impl Into<String>) -> Self {
        Self {
            service: service.into(),
        }
    }

    /// Create an OS credential store isolated to a specific custom storage directory.
    pub fn for_storage_dir(dir: &Path) -> Self {
        Self::new(derive_keyring_service_for_dir(dir))
    }

    /// Return the active keyring service namespace.
    pub fn service(&self) -> &str {
        &self.service
    }
}

#[cfg(feature = "os-keyring")]
impl Default for OsCredentialStore {
    fn default() -> Self {
        Self::new(DEFAULT_KEYRING_SERVICE)
    }
}

#[cfg(all(feature = "os-keyring", not(target_os = "linux")))]
fn map_keyring_error(err: &keyring::Error) -> CoreError {
    match err {
        keyring::Error::NoStorageAccess(detail) | keyring::Error::PlatformFailure(detail) => {
            CoreError::new(
                ErrorKind::CredentialStoreUnavailable,
                format!(
                    "OS credential store is unavailable ({detail}); configure an explicit CredentialStore for headless environments"
                ),
            )
        }
        keyring::Error::BadEncoding(_) => CoreError::new(
            ErrorKind::BadCredentials,
            "stored credential could not be decoded",
        ),
        other => CoreError::new(
            ErrorKind::CredentialStoreUnavailable,
            format!("credential store operation failed: {other}"),
        ),
    }
}

#[cfg(all(feature = "os-keyring", target_os = "linux"))]
mod linux_secret_service {
    use std::collections::HashMap;

    use forgecue_models::{CoreError, ErrorKind};
    use secrecy::{ExposeSecret, SecretString};
    use secret_service::{EncryptionType, Error as SsError, SecretService};

    /// Attribute schema identical to `keyring` 3.x so existing Linux credentials migrate seamlessly.
    const DEFAULT_COLLECTION_ALIAS: &str = "default";
    const LEGACY_APP_ATTRIBUTE: &str = "rust-keyring";

    fn map_ss_error(err: &SsError) -> CoreError {
        CoreError::new(
            ErrorKind::CredentialStoreUnavailable,
            format!(
                "OS credential store is unavailable ({err}); configure an explicit CredentialStore for headless environments"
            ),
        )
    }

    pub(super) fn item_attributes<'a>(service: &'a str, key: &'a str) -> HashMap<&'a str, &'a str> {
        HashMap::from([
            ("service", service),
            ("username", key),
            ("target", DEFAULT_COLLECTION_ALIAS),
            ("application", LEGACY_APP_ATTRIBUTE),
        ])
    }

    async fn connect() -> Result<SecretService<'static>, CoreError> {
        SecretService::connect(EncryptionType::Dh)
            .await
            .map_err(|e| map_ss_error(&e))
    }

    pub(super) async fn set_secret(
        service: &str,
        key: &str,
        secret: SecretString,
    ) -> Result<(), CoreError> {
        let ss = connect().await?;
        let collection = match ss.get_default_collection().await {
            Ok(col) => col,
            Err(SsError::NoResult) => ss
                .create_collection(DEFAULT_COLLECTION_ALIAS, DEFAULT_COLLECTION_ALIAS)
                .await
                .map_err(|e| map_ss_error(&e))?,
            Err(err) => return Err(map_ss_error(&err)),
        };
        collection
            .ensure_unlocked()
            .await
            .map_err(|e| map_ss_error(&e))?;

        let attrs = item_attributes(service, key);
        let label = format!("{key}@{service} (ForgeCue)");
        collection
            .create_item(
                &label,
                attrs,
                secret.expose_secret().as_bytes(),
                true,
                "text/plain",
            )
            .await
            .map_err(|e| map_ss_error(&e))?;
        Ok(())
    }

    pub(super) async fn get_secret(
        service: &str,
        key: &str,
    ) -> Result<Option<SecretString>, CoreError> {
        let ss = connect().await?;
        let results = ss
            .search_items(item_attributes(service, key))
            .await
            .map_err(|e| map_ss_error(&e))?;

        let item = if let Some(item) = results.unlocked.into_iter().next() {
            item
        } else if let Some(item) = results.locked.into_iter().next() {
            item.ensure_unlocked().await.map_err(|e| map_ss_error(&e))?;
            item
        } else {
            return Ok(None);
        };

        let bytes = item.get_secret().await.map_err(|e| map_ss_error(&e))?;
        let text = String::from_utf8(bytes).map_err(|_| {
            CoreError::new(
                ErrorKind::BadCredentials,
                "stored credential could not be decoded",
            )
        })?;
        Ok(Some(SecretString::from(text)))
    }

    pub(super) async fn delete_secret(service: &str, key: &str) -> Result<(), CoreError> {
        let ss = connect().await?;
        let results = ss
            .search_items(item_attributes(service, key))
            .await
            .map_err(|e| map_ss_error(&e))?;

        for item in results.unlocked.into_iter().chain(results.locked) {
            item.ensure_unlocked().await.map_err(|e| map_ss_error(&e))?;
            item.delete().await.map_err(|e| map_ss_error(&e))?;
        }
        Ok(())
    }
}

#[cfg(feature = "os-keyring")]
#[async_trait]
impl CredentialStore for OsCredentialStore {
    async fn set_secret(&self, key: &str, secret: SecretString) -> Result<(), CoreError> {
        #[cfg(target_os = "linux")]
        {
            linux_secret_service::set_secret(&self.service, key, secret).await
        }
        #[cfg(not(target_os = "linux"))]
        {
            let service = self.service.clone();
            let key = key.to_string();
            tokio::task::spawn_blocking(move || {
                let entry =
                    keyring::Entry::new(&service, &key).map_err(|e| map_keyring_error(&e))?;
                entry
                    .set_password(secret.expose_secret())
                    .map_err(|e| map_keyring_error(&e))
            })
            .await
            .map_err(|e| {
                CoreError::new(ErrorKind::Unknown, format!("credential task failed: {e}"))
            })?
        }
    }

    async fn get_secret(&self, key: &str) -> Result<Option<SecretString>, CoreError> {
        #[cfg(target_os = "linux")]
        {
            linux_secret_service::get_secret(&self.service, key).await
        }
        #[cfg(not(target_os = "linux"))]
        {
            let service = self.service.clone();
            let key = key.to_string();
            tokio::task::spawn_blocking(move || {
                let entry =
                    keyring::Entry::new(&service, &key).map_err(|e| map_keyring_error(&e))?;
                match entry.get_password() {
                    Ok(val) => Ok(Some(SecretString::from(val))),
                    Err(keyring::Error::NoEntry) => Ok(None),
                    Err(e) => Err(map_keyring_error(&e)),
                }
            })
            .await
            .map_err(|e| {
                CoreError::new(ErrorKind::Unknown, format!("credential task failed: {e}"))
            })?
        }
    }

    async fn delete_secret(&self, key: &str) -> Result<(), CoreError> {
        #[cfg(target_os = "linux")]
        {
            linux_secret_service::delete_secret(&self.service, key).await
        }
        #[cfg(not(target_os = "linux"))]
        {
            let service = self.service.clone();
            let key = key.to_string();
            tokio::task::spawn_blocking(move || {
                let entry =
                    keyring::Entry::new(&service, &key).map_err(|e| map_keyring_error(&e))?;
                match entry.delete_credential() {
                    Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
                    Err(e) => Err(map_keyring_error(&e)),
                }
            })
            .await
            .map_err(|e| {
                CoreError::new(ErrorKind::Unknown, format!("credential task failed: {e}"))
            })?
        }
    }

    fn backend_name(&self) -> &'static str {
        #[cfg(target_os = "macos")]
        {
            "macos-keychain"
        }
        #[cfg(target_os = "windows")]
        {
            "windows-credential-manager"
        }
        #[cfg(target_os = "linux")]
        {
            "linux-secret-service"
        }
        #[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
        {
            "os-keyring"
        }
    }
}

/// Ephemeral in-memory credential store for tests, headless ephemeral runs, or SDK embedding.
#[derive(Default)]
pub struct InMemoryCredentialStore {
    secrets: RwLock<HashMap<String, SecretString>>,
}

impl std::fmt::Debug for InMemoryCredentialStore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let count = self.secrets.read().map_or(0, |m| m.len());
        f.debug_struct("InMemoryCredentialStore")
            .field("entry_count", &count)
            .finish()
    }
}

impl InMemoryCredentialStore {
    /// Construct an empty in-memory credential store.
    pub fn new() -> Self {
        Self::default()
    }
}

#[async_trait]
impl CredentialStore for InMemoryCredentialStore {
    async fn set_secret(&self, key: &str, secret: SecretString) -> Result<(), CoreError> {
        let mut guard = self
            .secrets
            .write()
            .map_err(|_| CoreError::new(ErrorKind::Unknown, "credential store lock poisoned"))?;
        guard.insert(key.to_string(), secret);
        Ok(())
    }

    async fn get_secret(&self, key: &str) -> Result<Option<SecretString>, CoreError> {
        let guard = self
            .secrets
            .read()
            .map_err(|_| CoreError::new(ErrorKind::Unknown, "credential store lock poisoned"))?;
        Ok(guard.get(key).cloned())
    }

    async fn delete_secret(&self, key: &str) -> Result<(), CoreError> {
        let mut guard = self
            .secrets
            .write()
            .map_err(|_| CoreError::new(ErrorKind::Unknown, "credential store lock poisoned"))?;
        guard.remove(key);
        Ok(())
    }

    fn backend_name(&self) -> &'static str {
        "in-memory"
    }
}

#[cfg(test)]
mod tests {
    use secrecy::ExposeSecret;

    use super::*;

    #[tokio::test]
    async fn in_memory_store_roundtrip_and_redacted_debug() {
        let store = InMemoryCredentialStore::new();
        store
            .set_secret("k1", SecretString::from("super_secret_token"))
            .await
            .expect("store");
        let debug_str = format!("{store:?}");
        assert!(!debug_str.contains("super_secret_token"));

        let got = store.get_secret("k1").await.expect("get").expect("present");
        assert_eq!(got.expose_secret(), "super_secret_token");

        store.delete_secret("k1").await.expect("delete");
        assert!(store.get_secret("k1").await.expect("get").is_none());
    }

    #[test]
    fn storage_dir_derives_distinct_isolated_keyring_services() {
        let s1 = derive_keyring_service_for_dir(Path::new("/tmp/forgecue-a"));
        let s2 = derive_keyring_service_for_dir(Path::new("/tmp/forgecue-b"));
        assert_ne!(s1, s2);
        assert_ne!(s1, DEFAULT_KEYRING_SERVICE);
        assert!(s1.starts_with(DEFAULT_KEYRING_SERVICE));
    }

    #[test]
    fn keyring_service_hash_is_stable_before_and_after_dir_creation() {
        let base =
            std::env::temp_dir().join(format!("forgecue-keyring-stable-{}", std::process::id()));
        let nested = base.join("nested").join("profile");
        let _ = std::fs::remove_dir_all(&base);

        // Run 1: directory does NOT exist yet on disk (even through /var -> /private/var symlink)
        let before_create = derive_keyring_service_for_dir(&nested);

        // Run 2: directory now exists on disk
        std::fs::create_dir_all(&nested).expect("create nested dir");
        let after_create = derive_keyring_service_for_dir(&nested);
        let _ = std::fs::remove_dir_all(&base);

        assert_eq!(
            before_create, after_create,
            "derived OS keyring namespace must stay identical across Run 1 (pre-create) and Run 2 (post-create)"
        );
    }

    #[cfg(all(feature = "os-keyring", target_os = "linux"))]
    #[test]
    fn secret_service_attributes_match_keyring_v3_schema() {
        let attrs = linux_secret_service::item_attributes("io.forgecue.credentials", "acct-1");
        assert_eq!(attrs.get("service"), Some(&"io.forgecue.credentials"));
        assert_eq!(attrs.get("username"), Some(&"acct-1"));
        assert_eq!(attrs.get("target"), Some(&"default"));
        assert_eq!(attrs.get("application"), Some(&"rust-keyring"));
    }
}
