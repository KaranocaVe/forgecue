//! High-level startup configuration for constructing an [`crate::Engine`].

use std::path::PathBuf;

use crate::{DEFAULT_EVENT_CHANNEL_CAPACITY, EnginePaths, ForgeCueError, HttpClientConfig};

/// Persistence mode for the engine's SQLite notification and account store.
#[non_exhaustive]
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum StorageMode {
    /// Persist SQLite in the platform's standard application data directory.
    #[default]
    OsDefault,
    /// Persist SQLite (and by default `config.json`) inside a custom directory, deriving an
    /// isolated OS keyring namespace for that directory automatically.
    Directory(PathBuf),
    /// Persist SQLite at an explicit database file path.
    DatabaseFile(PathBuf),
    /// Keep SQLite strictly in process memory (zero disk writes).
    InMemory,
}

/// Persistence mode for the engine's `config.json` document.
#[non_exhaustive]
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum ConfigMode {
    /// Follow storage mode automatically: use OS standard config path (or `storage_dir`), or keep
    /// configuration in memory when storage is purely in-memory with no custom disk paths.
    #[default]
    Auto,
    /// Persist configuration at an explicit `config.json` file path.
    File(PathBuf),
    /// Keep configuration strictly in process memory (zero disk reads or writes).
    InMemory,
}

/// Credential vault mode used when no explicit [`crate::CredentialStore`] is injected on
/// [`crate::EngineBuilder`].
#[non_exhaustive]
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum CredentialMode {
    /// Use the native OS credential vault with the default namespace (or an isolated
    /// directory-derived namespace when a custom storage directory is configured).
    #[default]
    OsKeyring,
    /// Use the native OS credential vault isolated under an explicit service namespace.
    OsKeyringNamespace(String),
    /// Keep credentials strictly in process memory (ideal for tests and ephemeral runs).
    InMemory,
}

/// High-level startup configuration for constructing an [`crate::Engine`].
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EngineConfig {
    /// Custom directory for `config.json` and `forgecue.sqlite` (`None` uses OS standard paths).
    pub storage_dir: Option<PathBuf>,
    /// Explicit override for `config.json` file path.
    pub config_path: Option<PathBuf>,
    /// Explicit override for `forgecue.sqlite` file path.
    pub database_path: Option<PathBuf>,
    /// Keep SQLite purely in memory (useful for ephemeral runs & automated tests).
    pub in_memory_storage: bool,
    /// Explicit override for keeping configuration in memory (`None` automatically enables
    /// in-memory config when `in_memory_storage` is true and no disk path is configured).
    pub in_memory_config: Option<bool>,
    /// Use an ephemeral in-memory credential store instead of the OS Keychain / Secret Service.
    pub in_memory_credentials: bool,
    /// Optional explicit OS keyring service/namespace override for multi-instance isolation.
    /// When `None` and `storage_dir` is set, an isolated namespace is derived automatically.
    pub credential_namespace: Option<String>,
    /// Bounded capacity of reliable state-change broadcast queue.
    pub event_channel_capacity: usize,
    /// Spawn periodic background sync & account refresh timers upon [`crate::Engine::start`].
    pub enable_background_scheduler: bool,
    /// Outbound HTTP client configuration (timeouts, retries, proxy, custom root CA certificates).
    pub http: HttpClientConfig,
}

impl Default for EngineConfig {
    fn default() -> Self {
        Self {
            storage_dir: None,
            config_path: None,
            database_path: None,
            in_memory_storage: false,
            in_memory_config: None,
            in_memory_credentials: false,
            credential_namespace: None,
            event_channel_capacity: DEFAULT_EVENT_CHANNEL_CAPACITY,
            enable_background_scheduler: true,
            http: HttpClientConfig::default(),
        }
    }
}

impl EngineConfig {
    /// Construct a default persistent [`EngineConfig`].
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Ephemeral configuration (in-memory SQLite + in-memory config + in-memory credentials +
    /// no background timers + [`crate::NoopUrlOpener`] default). Completely isolated from disk and
    /// OS keychains; ideal for embedded tests and scripts.
    ///
    /// Chaining `.with_config_path(...)` or `.with_storage_dir(...)` switches config persistence
    /// to that path automatically unless `.with_in_memory_config(true)` is also called.
    #[must_use]
    pub fn ephemeral() -> Self {
        Self {
            storage_dir: None,
            config_path: None,
            database_path: None,
            in_memory_storage: true,
            in_memory_config: None,
            in_memory_credentials: true,
            credential_namespace: None,
            event_channel_capacity: DEFAULT_EVENT_CHANNEL_CAPACITY,
            enable_background_scheduler: false,
            http: HttpClientConfig::default(),
        }
    }

    /// Store both `config.json` and `forgecue.sqlite` inside `dir` (and isolate the default OS
    /// keyring namespace for that directory).
    #[must_use]
    pub fn with_storage_dir(mut self, dir: impl Into<PathBuf>) -> Self {
        self.storage_dir = Some(dir.into());
        self
    }

    /// Override the `config.json` file path.
    #[must_use]
    pub fn with_config_path(mut self, path: impl Into<PathBuf>) -> Self {
        self.config_path = Some(path.into());
        self
    }

    /// Override the `forgecue.sqlite` database file path.
    #[must_use]
    pub fn with_database_path(mut self, path: impl Into<PathBuf>) -> Self {
        self.database_path = Some(path.into());
        self
    }

    /// Configure whether SQLite runs in memory.
    #[must_use]
    pub const fn with_in_memory_storage(mut self, in_memory: bool) -> Self {
        self.in_memory_storage = in_memory;
        self
    }

    /// Explicitly configure whether configuration is kept in memory rather than persisted to disk.
    #[must_use]
    pub const fn with_in_memory_config(mut self, in_memory: bool) -> Self {
        self.in_memory_config = Some(in_memory);
        self
    }

    /// Configure whether credentials are stored only in process memory.
    #[must_use]
    pub const fn with_in_memory_credentials(mut self, in_memory: bool) -> Self {
        self.in_memory_credentials = in_memory;
        self
    }

    /// Set an explicit OS keyring service/namespace string for multi-instance isolation.
    #[must_use]
    pub fn with_credential_namespace(mut self, namespace: impl Into<String>) -> Self {
        self.credential_namespace = Some(namespace.into());
        self
    }

    /// Configure the bounded capacity of the reliable state-change broadcast queue.
    #[must_use]
    pub const fn with_event_channel_capacity(mut self, capacity: usize) -> Self {
        self.event_channel_capacity = capacity;
        self
    }

    /// Enable or disable periodic background sync & metadata refresh schedulers.
    #[must_use]
    pub const fn with_background_scheduler(mut self, enabled: bool) -> Self {
        self.enable_background_scheduler = enabled;
        self
    }

    /// Configure outbound HTTP timeouts, retry policy, proxy, and custom root CA certificates.
    #[must_use]
    pub fn with_http(mut self, http: HttpClientConfig) -> Self {
        self.http = http;
        self
    }

    /// Configure SQLite persistence using the algebraic [`StorageMode`] enum.
    #[must_use]
    pub fn with_storage_mode(mut self, mode: StorageMode) -> Self {
        match mode {
            StorageMode::OsDefault => {
                self.in_memory_storage = false;
                self.storage_dir = None;
                self.database_path = None;
            }
            StorageMode::Directory(dir) => {
                self.in_memory_storage = false;
                self.storage_dir = Some(dir);
                self.database_path = None;
            }
            StorageMode::DatabaseFile(path) => {
                self.in_memory_storage = false;
                self.database_path = Some(path);
            }
            StorageMode::InMemory => {
                self.in_memory_storage = true;
                self.database_path = None;
            }
        }
        self
    }

    /// Configure `config.json` persistence using the algebraic [`ConfigMode`] enum.
    #[must_use]
    pub fn with_config_mode(mut self, mode: ConfigMode) -> Self {
        match mode {
            ConfigMode::Auto => {
                self.in_memory_config = None;
                self.config_path = None;
            }
            ConfigMode::File(path) => {
                self.in_memory_config = Some(false);
                self.config_path = Some(path);
            }
            ConfigMode::InMemory => {
                self.in_memory_config = Some(true);
                self.config_path = None;
            }
        }
        self
    }

    /// Configure credential storage using the algebraic [`CredentialMode`] enum.
    #[must_use]
    pub fn with_credential_mode(mut self, mode: CredentialMode) -> Self {
        match mode {
            CredentialMode::OsKeyring => {
                self.in_memory_credentials = false;
                self.credential_namespace = None;
            }
            CredentialMode::OsKeyringNamespace(ns) => {
                self.in_memory_credentials = false;
                self.credential_namespace = Some(ns);
            }
            CredentialMode::InMemory => {
                self.in_memory_credentials = true;
                self.credential_namespace = None;
            }
        }
        self
    }

    /// Return the effective algebraic [`StorageMode`] represented by this configuration.
    #[must_use]
    pub fn storage_mode(&self) -> StorageMode {
        if self.in_memory_storage {
            StorageMode::InMemory
        } else if let Some(db) = &self.database_path {
            StorageMode::DatabaseFile(db.clone())
        } else if let Some(dir) = &self.storage_dir {
            StorageMode::Directory(dir.clone())
        } else {
            StorageMode::OsDefault
        }
    }

    /// Return the effective algebraic [`ConfigMode`] represented by this configuration.
    #[must_use]
    pub fn config_mode(&self) -> ConfigMode {
        if self.uses_in_memory_config() {
            ConfigMode::InMemory
        } else if let Some(cfg) = &self.config_path {
            ConfigMode::File(cfg.clone())
        } else {
            ConfigMode::Auto
        }
    }

    /// Return the effective algebraic [`CredentialMode`] represented by this configuration.
    #[must_use]
    pub fn credential_mode(&self) -> CredentialMode {
        if self.in_memory_credentials {
            CredentialMode::InMemory
        } else if let Some(ns) = &self.credential_namespace {
            CredentialMode::OsKeyringNamespace(ns.clone())
        } else {
            CredentialMode::OsKeyring
        }
    }

    pub(crate) fn uses_in_memory_config(&self) -> bool {
        self.in_memory_config.unwrap_or_else(|| {
            self.in_memory_storage && self.storage_dir.is_none() && self.config_path.is_none()
        })
    }

    pub(crate) const fn is_ephemeral_mode(&self) -> bool {
        self.in_memory_storage && self.in_memory_credentials
    }

    /// Resolve final [`EnginePaths`] from this config.
    pub fn resolve_paths(&self) -> Result<EnginePaths, ForgeCueError> {
        let mut paths = if let Some(dir) = &self.storage_dir {
            EnginePaths::in_directory(dir)
        } else if self.in_memory_storage && self.uses_in_memory_config() {
            EnginePaths::in_directory(PathBuf::from(":memory:"))
        } else {
            EnginePaths::resolve()?
        };
        if let Some(cfg) = &self.config_path {
            paths.config_file.clone_from(cfg);
            paths.config_path_overridden = true;
        }
        if let Some(db) = &self.database_path {
            paths.database_file.clone_from(db);
        }
        Ok(paths)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn algebraic_modes_roundtrip_and_stay_compatible_with_ephemeral_and_field_builders() {
        let eph = EngineConfig::ephemeral();
        assert_eq!(eph.storage_mode(), StorageMode::InMemory);
        assert_eq!(eph.config_mode(), ConfigMode::InMemory);
        assert_eq!(eph.credential_mode(), CredentialMode::InMemory);

        let custom = EngineConfig::new()
            .with_storage_mode(StorageMode::Directory(PathBuf::from("/tmp/fc-dir")))
            .with_config_mode(ConfigMode::File(PathBuf::from("/tmp/fc-cfg.json")))
            .with_credential_mode(CredentialMode::OsKeyringNamespace(
                "io.forgecue.custom".to_string(),
            ));
        assert_eq!(
            custom.storage_mode(),
            StorageMode::Directory(PathBuf::from("/tmp/fc-dir"))
        );
        assert_eq!(
            custom.config_mode(),
            ConfigMode::File(PathBuf::from("/tmp/fc-cfg.json"))
        );
        assert_eq!(
            custom.credential_mode(),
            CredentialMode::OsKeyringNamespace("io.forgecue.custom".to_string())
        );
        assert!(!custom.in_memory_storage);
        assert!(!custom.in_memory_credentials);
        assert_eq!(custom.in_memory_config, Some(false));

        let mem = custom
            .with_storage_mode(StorageMode::InMemory)
            .with_config_mode(ConfigMode::InMemory)
            .with_credential_mode(CredentialMode::InMemory);
        assert_eq!(mem.storage_mode(), StorageMode::InMemory);
        assert_eq!(mem.config_mode(), ConfigMode::InMemory);
        assert_eq!(mem.credential_mode(), CredentialMode::InMemory);
    }
}
