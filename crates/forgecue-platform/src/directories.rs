//! Cross-platform application directory resolution.

use std::path::{Path, PathBuf};

use directories::ProjectDirs;
use forgecue_models::{CoreError, ErrorKind};

/// Resolved standard paths for ForgeCue configuration, SQLite database, and cache.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppPaths {
    /// Path to `config.json`.
    pub config_file: PathBuf,
    /// Path to `forgecue.sqlite`.
    pub database_file: PathBuf,
    /// Directory for transient caches.
    pub cache_dir: PathBuf,
    /// True when `config_file` was explicitly overridden by env var or caller config.
    pub config_path_overridden: bool,
}

impl AppPaths {
    /// Resolve standard OS paths respecting `FORGECUE_CONFIG_PATH` and `FORGECUE_DATA_DIR`.
    pub fn resolve() -> Result<Self, CoreError> {
        let project = ProjectDirs::from("io", "forgecue", "ForgeCue").ok_or_else(|| {
            CoreError::new(
                ErrorKind::Persistence,
                "could not resolve OS standard application directories",
            )
        })?;

        let (config_file, config_path_overridden) = match std::env::var_os("FORGECUE_CONFIG_PATH") {
            Some(override_path) if !override_path.is_empty() => {
                (PathBuf::from(override_path), true)
            }
            _ => {
                // Keep ~/.config/forgecue/config.json portable across macOS/Linux (like Gitify)
                // and %APPDATA%\ForgeCue\config.json on Windows.
                #[cfg(target_os = "macos")]
                let default_cfg = std::env::var_os("HOME").map_or_else(
                    || project.config_dir().join("config.json"),
                    |h| {
                        PathBuf::from(h)
                            .join(".config")
                            .join("forgecue")
                            .join("config.json")
                    },
                );
                #[cfg(not(target_os = "macos"))]
                let default_cfg = project.config_dir().join("config.json");
                (default_cfg, false)
            }
        };

        let data_dir = match std::env::var_os("FORGECUE_DATA_DIR") {
            Some(override_dir) if !override_dir.is_empty() => PathBuf::from(override_dir),
            _ => project.data_local_dir().to_path_buf(),
        };

        Ok(Self {
            config_file,
            database_file: data_dir.join("forgecue.sqlite"),
            cache_dir: project.cache_dir().to_path_buf(),
            config_path_overridden,
        })
    }

    /// Construct isolated paths inside a custom root directory (ideal for tests & embedded SDKs).
    pub fn in_directory(root: impl AsRef<Path>) -> Self {
        let root = root.as_ref();
        Self {
            config_file: root.join("config.json"),
            database_file: root.join("forgecue.sqlite"),
            cache_dir: root.join("cache"),
            config_path_overridden: true,
        }
    }

    /// Default path where an existing Gitify `config.json` resides on the current OS.
    pub fn default_gitify_config_path() -> Option<PathBuf> {
        #[cfg(target_os = "windows")]
        {
            std::env::var_os("APPDATA").map(|p| PathBuf::from(p).join("Gitify").join("config.json"))
        }
        #[cfg(target_os = "linux")]
        {
            if let Some(xdg) = std::env::var_os("XDG_CONFIG_HOME") {
                let p = PathBuf::from(xdg);
                if p.is_absolute() {
                    return Some(p.join("gitify").join("config.json"));
                }
            }
            std::env::var_os("HOME").map(|h| {
                PathBuf::from(h)
                    .join(".config")
                    .join("gitify")
                    .join("config.json")
            })
        }
        #[cfg(target_os = "macos")]
        {
            std::env::var_os("HOME").map(|h| {
                PathBuf::from(h)
                    .join(".config")
                    .join("gitify")
                    .join("config.json")
            })
        }
        #[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
        {
            None
        }
    }
}
