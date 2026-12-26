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
                // and %APPDATA%\forgecue\ForgeCue\config\config.json on Windows.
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

        let (data_dir, cache_dir) = resolve_local_dirs(&project);

        Ok(Self {
            config_file,
            database_file: data_dir.join("forgecue.sqlite"),
            cache_dir,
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

/// Resolve local data and cache directories, avoiding Windows NTFS case-insensitive
/// collisions with Velopack's `%LOCALAPPDATA%\ForgeCue` installation directory.
fn resolve_local_dirs(project: &ProjectDirs) -> (PathBuf, PathBuf) {
    let env_data_override = std::env::var_os("FORGECUE_DATA_DIR")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from);

    #[cfg(target_os = "windows")]
    {
        // On Windows, `ProjectDirs::from("io", "forgecue", "ForgeCue")` places `data_local_dir`
        // and `cache_dir` under `%LOCALAPPDATA%\forgecue\ForgeCue\...`, which collides on
        // case-insensitive NTFS with Velopack's `%LOCALAPPDATA%\ForgeCue` install root (wiping
        // SQLite state on reinstall/uninstall). Isolate local data and cache under
        // `%LOCALAPPDATA%\KaranocaVe\ForgeCue\...` and migrate any legacy SQLite files once.
        let (default_data, default_cache) = std::env::var_os("LOCALAPPDATA")
            .filter(|v| !v.is_empty())
            .map_or_else(
                || {
                    (
                        project.data_dir().to_path_buf(),
                        project.data_dir().join("cache"),
                    )
                },
                |local| {
                    let base = PathBuf::from(local).join("KaranocaVe").join("ForgeCue");
                    (base.join("data"), base.join("cache"))
                },
            );

        let data_dir = match env_data_override {
            Some(override_dir) => override_dir,
            None => {
                migrate_legacy_sqlite(project.data_local_dir(), &default_data);
                default_data
            }
        };
        (data_dir, default_cache)
    }

    #[cfg(not(target_os = "windows"))]
    {
        let data_dir = env_data_override.unwrap_or_else(|| project.data_local_dir().to_path_buf());
        (data_dir, project.cache_dir().to_path_buf())
    }
}

/// Best-effort, idempotent one-time migration of SQLite database files from a legacy
/// data directory into a new data directory when the destination DB does not yet exist.
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
fn migrate_legacy_sqlite(legacy_dir: &Path, new_dir: &Path) {
    if legacy_dir == new_dir {
        return;
    }
    let legacy_db = legacy_dir.join("forgecue.sqlite");
    let new_db = new_dir.join("forgecue.sqlite");
    if new_db.exists() || !legacy_db.is_file() {
        return;
    }
    if std::fs::create_dir_all(new_dir).is_err() {
        return;
    }
    for name in [
        "forgecue.sqlite",
        "forgecue.sqlite-wal",
        "forgecue.sqlite-shm",
    ] {
        let src = legacy_dir.join(name);
        let dst = new_dir.join(name);
        if src.is_file() && !dst.exists() {
            let _ = std::fs::copy(&src, &dst);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migrate_legacy_sqlite_copies_db_and_sidecars_once() {
        let base = std::env::temp_dir().join(format!(
            "forgecue-migrate-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_nanos())
        ));
        let legacy = base.join("legacy");
        let target = base.join("KaranocaVe").join("ForgeCue").join("data");
        assert!(std::fs::create_dir_all(&legacy).is_ok());
        assert!(std::fs::write(legacy.join("forgecue.sqlite"), b"sqlite-main").is_ok());
        assert!(std::fs::write(legacy.join("forgecue.sqlite-wal"), b"sqlite-wal").is_ok());

        migrate_legacy_sqlite(&legacy, &target);

        assert_eq!(
            std::fs::read(target.join("forgecue.sqlite"))
                .ok()
                .as_deref(),
            Some(b"sqlite-main".as_slice())
        );
        assert_eq!(
            std::fs::read(target.join("forgecue.sqlite-wal"))
                .ok()
                .as_deref(),
            Some(b"sqlite-wal".as_slice())
        );

        // Idempotent: existing target DB must never be overwritten on subsequent calls
        assert!(std::fs::write(target.join("forgecue.sqlite"), b"newer-state").is_ok());
        migrate_legacy_sqlite(&legacy, &target);
        assert_eq!(
            std::fs::read(target.join("forgecue.sqlite"))
                .ok()
                .as_deref(),
            Some(b"newer-state".as_slice())
        );

        let _ = std::fs::remove_dir_all(&base);
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn windows_local_dirs_do_not_collide_with_velopack_install_root() {
        let paths = AppPaths::resolve().expect("resolve paths");
        if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            let velopack_root = PathBuf::from(local)
                .join("ForgeCue")
                .to_string_lossy()
                .to_ascii_lowercase();
            let db_lower = paths.database_file.to_string_lossy().to_ascii_lowercase();
            let cache_lower = paths.cache_dir.to_string_lossy().to_ascii_lowercase();
            assert!(
                !db_lower.starts_with(&format!("{velopack_root}\\")),
                "SQLite DB path must not live inside Velopack install root: {db_lower}"
            );
            assert!(
                !cache_lower.starts_with(&format!("{velopack_root}\\")),
                "Cache dir must not live inside Velopack install root: {cache_lower}"
            );
        }
    }
}
