//! Atomic, schema-validated configuration file service.
//!
//! Matches Gitify's reliability guarantees:
//! - 1 MiB file size cap
//! - Atomic writes via temp file in same directory + `0o600` perms on Unix + rename
//! - Read-only and newer-schema protection (never overwrites newer releases' configs)
//! - Unknown keys tolerated on load, stripped only on explicit save, rejected by strict `--config-check`
//! - Safe non-sensitive Gitify config import

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use forgecue_models::{
    CONFIG_SCHEMA_VERSION, ConfigStatus, CoreError, ErrorKind, ForgeCueConfig,
    MAX_CONFIG_FILE_BYTES,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tempfile::NamedTempFile;

/// Result of strict configuration validation (exposed to CLI `--config-check`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConfigCheckReport {
    pub path: String,
    pub valid: bool,
    pub read_only: bool,
    pub newer_schema: bool,
    pub error: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

/// File-backed configuration manager.
#[derive(Debug, Clone)]
pub struct ConfigService {
    path: PathBuf,
}

impl ConfigService {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Load configuration from disk; falls back to defaults with status metadata on error.
    pub fn load(&self) -> (ForgeCueConfig, ConfigStatus) {
        let path_str = self.path.display().to_string();

        if !self.path.exists() {
            // Distinguish genuinely missing from dangling symlink
            if fs::symlink_metadata(&self.path).is_ok() {
                return (
                    ForgeCueConfig::default(),
                    ConfigStatus {
                        path: path_str,
                        valid: false,
                        read_only: true,
                        newer_schema: false,
                        error: Some("unreadable: dangling symlink".to_string()),
                    },
                );
            }
            return (
                ForgeCueConfig::default(),
                ConfigStatus {
                    path: path_str,
                    valid: true,
                    read_only: false,
                    newer_schema: false,
                    error: None,
                },
            );
        }

        let read_only_fs = is_file_read_only(&self.path);
        let raw = match read_capped(&self.path) {
            Ok(bytes) => bytes,
            Err(e) => {
                return (
                    ForgeCueConfig::default(),
                    ConfigStatus {
                        path: path_str,
                        valid: false,
                        read_only: true,
                        newer_schema: false,
                        error: Some(e.message),
                    },
                );
            }
        };

        let val: Value = match serde_json::from_str(&raw) {
            Ok(v) => v,
            Err(e) => {
                return (
                    ForgeCueConfig::default(),
                    ConfigStatus {
                        path: path_str,
                        valid: false,
                        read_only: true,
                        newer_schema: false,
                        error: Some(format!("invalid JSON: {e}")),
                    },
                );
            }
        };

        // Check newer schemaVersion guard BEFORE full deserialization
        if let Some(sv) = val.get("schemaVersion").and_then(Value::as_u64)
            && sv > u64::from(CONFIG_SCHEMA_VERSION)
        {
            return (
                ForgeCueConfig::default(),
                ConfigStatus {
                    path: path_str,
                    valid: true,
                    read_only: true,
                    newer_schema: true,
                    error: Some(format!(
                        "configuration schemaVersion {sv} is newer than supported version {CONFIG_SCHEMA_VERSION}"
                    )),
                },
            );
        }

        let mut cfg: ForgeCueConfig = match serde_json::from_value(val) {
            Ok(c) => c,
            Err(e) => {
                return (
                    ForgeCueConfig::default(),
                    ConfigStatus {
                        path: path_str,
                        valid: false,
                        read_only: true,
                        newer_schema: false,
                        error: Some(format!("invalid configuration schema: {e}")),
                    },
                );
            }
        };

        cfg.normalize();
        if let Err(e) = cfg.validate() {
            let newer = e.kind == ErrorKind::ConfigReadOnly;
            return (
                ForgeCueConfig::default(),
                ConfigStatus {
                    path: path_str,
                    valid: newer,
                    read_only: true,
                    newer_schema: newer,
                    error: Some(e.message),
                },
            );
        }

        (
            cfg,
            ConfigStatus {
                path: path_str,
                valid: true,
                read_only: read_only_fs,
                newer_schema: false,
                error: None,
            },
        )
    }

    /// Strict check matching Gitify `--config-check` (rejects unknown keys).
    pub fn check_strict(&self) -> ConfigCheckReport {
        let path_str = self.path.display().to_string();
        if !self.path.exists() {
            return ConfigCheckReport {
                path: path_str,
                valid: false,
                read_only: false,
                newer_schema: false,
                error: Some("missing".to_string()),
                detail: Some("configuration file does not exist".to_string()),
            };
        }

        let read_only = is_file_read_only(&self.path);
        let raw = match read_capped(&self.path) {
            Ok(r) => r,
            Err(e) => {
                return ConfigCheckReport {
                    path: path_str,
                    valid: false,
                    read_only: true,
                    newer_schema: false,
                    error: Some("unreadable".to_string()),
                    detail: Some(e.message),
                };
            }
        };

        let val: Value = match serde_json::from_str(&raw) {
            Ok(v) => v,
            Err(e) => {
                return ConfigCheckReport {
                    path: path_str,
                    valid: false,
                    read_only,
                    newer_schema: false,
                    error: Some("invalid".to_string()),
                    detail: Some(format!("JSON parse error: {e}")),
                };
            }
        };

        if let Some(sv) = val.get("schemaVersion").and_then(Value::as_u64)
            && sv > u64::from(CONFIG_SCHEMA_VERSION)
        {
            return ConfigCheckReport {
                path: path_str,
                valid: true,
                read_only: true,
                newer_schema: true,
                error: None,
                detail: Some(format!(
                    "configuration uses newer schemaVersion {sv}; read-only"
                )),
            };
        }

        // Reject unknown top-level / section keys via strict check
        if let Some(unknown) = find_unknown_keys(&val) {
            return ConfigCheckReport {
                path: path_str,
                valid: false,
                read_only,
                newer_schema: false,
                error: Some("invalid".to_string()),
                detail: Some(format!("unknown configuration key: {unknown}")),
            };
        }

        let schema = ForgeCueConfig::json_schema();
        if let Ok(validator) = jsonschema::validator_for(&schema)
            && let Err(first) = validator.validate(&val)
        {
            return ConfigCheckReport {
                path: path_str,
                valid: false,
                read_only,
                newer_schema: false,
                error: Some("invalid".to_string()),
                detail: Some(format!("schema validation error: {first}")),
            };
        }

        match serde_json::from_value::<ForgeCueConfig>(val) {
            Ok(cfg) => match cfg.validate() {
                Ok(()) => ConfigCheckReport {
                    path: path_str,
                    valid: true,
                    read_only,
                    newer_schema: false,
                    error: None,
                    detail: None,
                },
                Err(e) => ConfigCheckReport {
                    path: path_str,
                    valid: false,
                    read_only,
                    newer_schema: false,
                    error: Some("invalid".to_string()),
                    detail: Some(e.message),
                },
            },
            Err(e) => ConfigCheckReport {
                path: path_str,
                valid: false,
                read_only,
                newer_schema: false,
                error: Some("invalid".to_string()),
                detail: Some(format!("deserialization error: {e}")),
            },
        }
    }

    /// Atomically persist `config` after validating it and checking read-only protection.
    pub fn save(&self, config: &ForgeCueConfig) -> Result<ConfigStatus, CoreError> {
        let mut normalized = config.clone();
        normalized.normalize();
        normalized.validate()?;

        // Refuse to overwrite a read-only or newer-schema file
        if self.path.exists() {
            if is_file_read_only(&self.path) {
                return Err(CoreError::new(
                    ErrorKind::ConfigReadOnly,
                    "configuration file is read-only",
                ));
            }
            if let Ok(existing_raw) = read_capped(&self.path)
                && let Ok(existing_val) = serde_json::from_str::<Value>(&existing_raw)
                && existing_val
                    .get("schemaVersion")
                    .and_then(Value::as_u64)
                    .is_some_and(|sv| sv > u64::from(CONFIG_SCHEMA_VERSION))
            {
                return Err(CoreError::new(
                    ErrorKind::ConfigReadOnly,
                    "refusing to overwrite configuration created by a newer ForgeCue version",
                ));
            }
        }

        let target = resolve_symlink_target(&self.path);
        let parent = target.parent().ok_or_else(|| {
            CoreError::new(
                ErrorKind::ConfigInvalid,
                "configuration path has no parent directory",
            )
        })?;
        fs::create_dir_all(parent).map_err(|e| {
            CoreError::new(
                ErrorKind::Persistence,
                format!("create config dir failed: {e}"),
            )
        })?;

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(parent, fs::Permissions::from_mode(0o700));
        }

        let serialized = serde_json::to_string_pretty(&normalized).map_err(|e| {
            CoreError::new(
                ErrorKind::ConfigInvalid,
                format!("serialize config failed: {e}"),
            )
        })?;
        if serialized.len() > MAX_CONFIG_FILE_BYTES {
            return Err(CoreError::new(
                ErrorKind::ConfigInvalid,
                "serialized configuration exceeds 1 MiB limit",
            ));
        }

        let mut tmp = NamedTempFile::new_in(parent).map_err(|e| {
            CoreError::new(
                ErrorKind::Persistence,
                format!("create temp config file failed: {e}"),
            )
        })?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = tmp
                .as_file()
                .set_permissions(fs::Permissions::from_mode(0o600));
        }
        tmp.write_all(serialized.as_bytes()).map_err(|e| {
            CoreError::new(
                ErrorKind::Persistence,
                format!("write temp config failed: {e}"),
            )
        })?;
        tmp.write_all(b"\n").map_err(|e| {
            CoreError::new(ErrorKind::Persistence, format!("write newline failed: {e}"))
        })?;
        tmp.as_file().sync_all().map_err(|e| {
            CoreError::new(ErrorKind::Persistence, format!("fsync config failed: {e}"))
        })?;
        tmp.persist(&target).map_err(|e| {
            CoreError::new(ErrorKind::Persistence, format!("atomic rename failed: {e}"))
        })?;

        Ok(ConfigStatus {
            path: self.path.display().to_string(),
            valid: true,
            read_only: false,
            newer_schema: false,
            error: None,
        })
    }

    /// Reset configuration file to clean defaults (matching Gitify "Reset file").
    pub fn reset_file(&self) -> Result<(ForgeCueConfig, ConfigStatus), CoreError> {
        let fresh = ForgeCueConfig::default();
        let status = self.save(&fresh)?;
        Ok((fresh, status))
    }

    /// Import non-sensitive settings & filters from a Gitify `config.json` path and persist.
    pub fn import_gitify_file(
        &self,
        gitify_config_path: &Path,
    ) -> Result<(ForgeCueConfig, ConfigStatus, Vec<String>), CoreError> {
        let raw = read_capped(gitify_config_path)?;
        let (cfg, warnings) = ForgeCueConfig::import_from_gitify_json(&raw)?;
        let status = self.save(&cfg)?;
        Ok((cfg, status, warnings))
    }
}

fn read_capped(path: &Path) -> Result<String, CoreError> {
    let meta = fs::metadata(path).map_err(|e| {
        CoreError::new(
            ErrorKind::ConfigInvalid,
            format!("cannot read config metadata: {e}"),
        )
    })?;
    if meta.len() > MAX_CONFIG_FILE_BYTES as u64 {
        return Err(CoreError::new(
            ErrorKind::ConfigInvalid,
            "configuration file exceeds 1 MiB size limit",
        ));
    }
    fs::read_to_string(path).map_err(|e| {
        CoreError::new(
            ErrorKind::ConfigInvalid,
            format!("cannot read config file: {e}"),
        )
    })
}

fn resolve_symlink_target(path: &Path) -> PathBuf {
    fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

fn is_file_read_only(path: &Path) -> bool {
    let Ok(meta) = fs::metadata(path) else {
        return false;
    };
    if meta.permissions().readonly() {
        return true;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if (meta.permissions().mode() & 0o222) == 0 {
            return true;
        }
    }
    false
}

fn find_unknown_keys(val: &Value) -> Option<String> {
    let obj = val.as_object()?;
    let allowed_root = [
        "$schema",
        "schemaVersion",
        "settings",
        "ui",
        "platform",
        "filters",
    ];
    for k in obj.keys() {
        if !allowed_root.contains(&k.as_str()) {
            return Some(format!("/{k}"));
        }
    }
    // Check nested sections against default serialized keys
    let default_val = serde_json::to_value(ForgeCueConfig::default()).ok()?;
    for section in ["settings", "ui", "platform", "filters"] {
        if let Some(sub) = obj.get(section).and_then(Value::as_object)
            && let Some(def_sub) = default_val.get(section).and_then(Value::as_object)
        {
            for k in sub.keys() {
                // `language` is skipped when None in default serialization
                if section == "ui" && k == "language" {
                    continue;
                }
                if !def_sub.contains_key(k) {
                    return Some(format!("/{section}/{k}"));
                }
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use tempfile::TempDir;

    use super::*;

    #[test]
    fn atomic_save_load_and_strict_check_work() {
        let dir = TempDir::new().expect("tempdir");
        let svc = ConfigService::new(dir.path().join("config.json"));

        let mut cfg = ForgeCueConfig::default();
        cfg.settings.participating = true;
        cfg.ui.zoom_percentage = 110;
        svc.save(&cfg).expect("save");

        let (loaded, status) = svc.load();
        assert!(status.valid);
        assert!(!status.read_only);
        assert!(loaded.settings.participating);
        assert_eq!(loaded.ui.zoom_percentage, 110);

        let report = svc.check_strict();
        assert!(report.valid);
        assert!(report.error.is_none());
    }

    #[test]
    fn unknown_key_is_tolerated_on_load_but_rejected_by_strict_check() {
        let dir = TempDir::new().expect("tempdir");
        let path = dir.path().join("config.json");
        fs::write(&path, r#"{"schemaVersion": 1, "futureHint": true}"#).expect("write");

        let svc = ConfigService::new(&path);
        let (_cfg, status) = svc.load();
        assert!(status.valid);

        let strict = svc.check_strict();
        assert!(!strict.valid);
        assert!(
            strict
                .detail
                .as_deref()
                .is_some_and(|d| d.contains("futureHint"))
        );
    }

    #[test]
    fn newer_schema_opens_read_only_and_blocks_writes() {
        let dir = TempDir::new().expect("tempdir");
        let path = dir.path().join("config.json");
        fs::write(&path, r#"{"schemaVersion": 99}"#).expect("write");

        let svc = ConfigService::new(&path);
        let (_cfg, status) = svc.load();
        assert!(status.read_only);
        assert!(status.newer_schema);

        let err = svc
            .save(&ForgeCueConfig::default())
            .expect_err("must reject");
        assert_eq!(err.kind, ErrorKind::ConfigReadOnly);
    }
}
