//! Cross-platform secure credential storage abstractions.
//!
//! Never degrades silently to plaintext disk persistence.

use std::collections::HashMap;
use std::sync::RwLock;

use async_trait::async_trait;
use forgecue_models::{CoreError, ErrorKind};
use secrecy::{ExposeSecret, SecretString};

/// Service namespace in OS credential vaults (macOS Keychain, Windows Credential Manager,
/// Linux Secret Service).
pub const DEFAULT_KEYRING_SERVICE: &str = "io.forgecue.credentials";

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

/// Native OS credential vault backed by `keyring`:
/// - macOS: Keychain Services (`security-framework`)
/// - Windows: Windows Credential Manager
/// - Linux: Secret Service (D-Bus)
///
/// Fails closed with `ErrorKind::CredentialStoreUnavailable` if the OS keyring
/// is inaccessible (e.g., headless servers without D-Bus/Secret Service).
#[derive(Debug, Clone)]
pub struct OsCredentialStore {
    service: String,
}

impl OsCredentialStore {
    pub fn new(service: impl Into<String>) -> Self {
        Self {
            service: service.into(),
        }
    }
}

impl Default for OsCredentialStore {
    fn default() -> Self {
        Self::new(DEFAULT_KEYRING_SERVICE)
    }
}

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

#[async_trait]
impl CredentialStore for OsCredentialStore {
    async fn set_secret(&self, key: &str, secret: SecretString) -> Result<(), CoreError> {
        let service = self.service.clone();
        let key = key.to_string();
        tokio::task::spawn_blocking(move || {
            let entry = keyring::Entry::new(&service, &key).map_err(|e| map_keyring_error(&e))?;
            entry
                .set_password(secret.expose_secret())
                .map_err(|e| map_keyring_error(&e))
        })
        .await
        .map_err(|e| CoreError::new(ErrorKind::Unknown, format!("credential task failed: {e}")))?
    }

    async fn get_secret(&self, key: &str) -> Result<Option<SecretString>, CoreError> {
        let service = self.service.clone();
        let key = key.to_string();
        tokio::task::spawn_blocking(move || {
            let entry = keyring::Entry::new(&service, &key).map_err(|e| map_keyring_error(&e))?;
            match entry.get_password() {
                Ok(val) => Ok(Some(SecretString::from(val))),
                Err(keyring::Error::NoEntry) => Ok(None),
                Err(e) => Err(map_keyring_error(&e)),
            }
        })
        .await
        .map_err(|e| CoreError::new(ErrorKind::Unknown, format!("credential task failed: {e}")))?
    }

    async fn delete_secret(&self, key: &str) -> Result<(), CoreError> {
        let service = self.service.clone();
        let key = key.to_string();
        tokio::task::spawn_blocking(move || {
            let entry = keyring::Entry::new(&service, &key).map_err(|e| map_keyring_error(&e))?;
            match entry.delete_credential() {
                Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
                Err(e) => Err(map_keyring_error(&e)),
            }
        })
        .await
        .map_err(|e| CoreError::new(ErrorKind::Unknown, format!("credential task failed: {e}")))?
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
}
