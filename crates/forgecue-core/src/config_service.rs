//! Atomic, schema-validated configuration file service.
//!
//! Matches Gitify's reliability guarantees:
//! - 1 MiB file size cap (enforced safely on open file descriptor via `Read::take`)
//! - Atomic writes via temp file in same directory + `0o600` perms on Unix + rename
//! - Read-only, dangling-symlink, and newer-schema protection
//! - Unknown keys tolerated on load, preserved across RFC 7396 merge patches, rejected at any
//!   depth by strict `--config-check` via `#[serde(deny_unknown_fields)]`
//! - Isolated in-memory mode for ephemeral SDK engines (no `/tmp` collisions)
//! - Safe non-sensitive Gitify config import

use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use forgecue_models::{
    AutomaticUpdates, CONFIG_SCHEMA_VERSION, ConfigStatus, CoreError, CrossPlatformSettings,
    DesignLanguage, ErrorKind, ForgeCueConfig, ForgeKind, GroupBy, IssueStatusFilter, Language,
    MAX_CONFIG_FILE_BYTES, NotificationReason, OpenPreference, PlatformSettings, PortableFilters,
    ReviewRequestFilter, SearchToken, SourceCategory, StateFilter, SubjectType, Theme,
    TrayIconAppearance, UiPreferences, Urgency, UserTypeFilter,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tempfile::NamedTempFile;

/// Result of strict configuration validation (exposed to CLI `--config-check`).
#[non_exhaustive]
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

/// Apply an RFC 7396 JSON Merge Patch in place.
///
/// - When `patch` is a JSON object, non-object `target` becomes `{}` and each key is merged
///   recursively; `null` values delete the corresponding key from `target`.
/// - When `patch` is any non-object JSON value, `target` is replaced wholesale with `patch`.
pub fn apply_merge_patch(target: &mut Value, patch: &Value) {
    if let Value::Object(patch_map) = patch {
        if !target.is_object() {
            *target = Value::Object(serde_json::Map::new());
        }
        if let Value::Object(target_map) = target {
            for (k, v) in patch_map {
                if v.is_null() {
                    target_map.remove(k);
                } else {
                    apply_merge_patch(target_map.entry(k.clone()).or_insert(Value::Null), v);
                }
            }
        }
    } else {
        *target = patch.clone();
    }
}

/// Overlay known normalized JSON fields from `overlay` onto `target`, recursing into nested
/// objects while preserving any unknown forward-compatible keys already present in `target`.
fn overlay_known_fields(target: &mut Value, overlay: &Value) {
    match (target, overlay) {
        (Value::Object(t_map), Value::Object(o_map)) => {
            for (k, v) in o_map {
                match t_map.get_mut(k) {
                    Some(existing) if existing.is_object() && v.is_object() => {
                        overlay_known_fields(existing, v);
                    }
                    _ => {
                        t_map.insert(k.clone(), v.clone());
                    }
                }
            }
        }
        (t, o) => *t = o.clone(),
    }
}

#[derive(Debug, Clone)]
struct MemoryConfigState {
    config: ForgeCueConfig,
    raw: Value,
}

#[derive(Debug, Clone)]
enum ConfigBackend {
    File(PathBuf),
    Memory {
        virtual_path: PathBuf,
        stored: Arc<Mutex<MemoryConfigState>>,
    },
}

/// File-backed or isolated in-memory configuration manager.
#[derive(Debug, Clone)]
pub struct ConfigService {
    backend: ConfigBackend,
}

impl ConfigService {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self {
            backend: ConfigBackend::File(path.into()),
        }
    }

    /// Create an isolated in-memory configuration service that never reads or writes disk.
    pub fn in_memory() -> Self {
        let config = ForgeCueConfig::default();
        let raw =
            serde_json::to_value(&config).unwrap_or_else(|_| Value::Object(serde_json::Map::new()));
        Self {
            backend: ConfigBackend::Memory {
                virtual_path: PathBuf::from(":memory:"),
                stored: Arc::new(Mutex::new(MemoryConfigState { config, raw })),
            },
        }
    }

    pub fn path(&self) -> &Path {
        match &self.backend {
            ConfigBackend::File(p) => p,
            ConfigBackend::Memory { virtual_path, .. } => virtual_path,
        }
    }

    /// Load configuration from disk (or memory); falls back to defaults with status metadata on error.
    pub fn load(&self) -> (ForgeCueConfig, ConfigStatus) {
        let path = match &self.backend {
            ConfigBackend::File(p) => p,
            ConfigBackend::Memory {
                virtual_path,
                stored,
            } => {
                let guard = stored
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                return (
                    guard.config.clone(),
                    ConfigStatus::ok(virtual_path.display().to_string()),
                );
            }
        };

        let path_str = path.display().to_string();

        if !path.exists() {
            if fs::symlink_metadata(path).is_ok() {
                return invalid_status(path_str, "unreadable: dangling symlink");
            }
            return (ForgeCueConfig::default(), ConfigStatus::ok(path_str));
        }

        let read_only_fs = is_file_read_only(path);
        let raw = match read_capped(path) {
            Ok(bytes) => bytes,
            Err(e) => return invalid_status(path_str, e.message),
        };

        let val: Value = match serde_json::from_str(&raw) {
            Ok(v) => v,
            Err(e) => return invalid_status(path_str, format!("invalid JSON: {e}")),
        };

        // Check newer schemaVersion guard BEFORE full deserialization
        if let Some(sv) = val.get("schemaVersion").and_then(Value::as_u64)
            && sv > u64::from(CONFIG_SCHEMA_VERSION)
        {
            return (
                ForgeCueConfig::default(),
                ConfigStatus::new(
                    path_str,
                    true,
                    true,
                    true,
                    Some(format!(
                        "configuration schemaVersion {sv} is newer than supported version {CONFIG_SCHEMA_VERSION}"
                    )),
                ),
            );
        }

        let mut cfg: ForgeCueConfig = match serde_json::from_value(val) {
            Ok(c) => c,
            Err(e) => {
                return invalid_status(path_str, format!("invalid configuration schema: {e}"));
            }
        };

        cfg.normalize();
        if let Err(e) = cfg.validate() {
            let newer = e.kind == ErrorKind::ConfigReadOnly;
            return (
                ForgeCueConfig::default(),
                ConfigStatus::new(path_str, newer, true, newer, Some(e.message)),
            );
        }

        (
            cfg,
            ConfigStatus::new(path_str, true, read_only_fs, false, None),
        )
    }

    /// Strict check matching Gitify `--config-check` (rejects unknown keys at any depth and invalid fields).
    pub fn check_strict(&self) -> ConfigCheckReport {
        let path = match &self.backend {
            ConfigBackend::File(p) => p,
            ConfigBackend::Memory { virtual_path, .. } => {
                return ConfigCheckReport {
                    path: virtual_path.display().to_string(),
                    valid: true,
                    read_only: false,
                    newer_schema: false,
                    error: None,
                    detail: None,
                };
            }
        };

        let path_str = path.display().to_string();
        if !path.exists() {
            if fs::symlink_metadata(path).is_ok() {
                return ConfigCheckReport {
                    path: path_str,
                    valid: false,
                    read_only: true,
                    newer_schema: false,
                    error: Some("unreadable".to_string()),
                    detail: Some("dangling symlink".to_string()),
                };
            }
            return ConfigCheckReport {
                path: path_str,
                valid: false,
                read_only: false,
                newer_schema: false,
                error: Some("missing".to_string()),
                detail: Some("configuration file does not exist".to_string()),
            };
        }

        let read_only = is_file_read_only(path);
        let raw = match read_capped(path) {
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

        match serde_json::from_value::<StrictForgeCueConfig>(val) {
            Ok(strict_cfg) => {
                let cfg: ForgeCueConfig = strict_cfg.into();
                match cfg.validate() {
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
                }
            }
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

    /// Atomically persist `config` after normalizing, validating, and checking write guards.
    /// Returns the normalized config alongside the updated [`ConfigStatus`].
    pub fn save(
        &self,
        config: &ForgeCueConfig,
    ) -> Result<(ForgeCueConfig, ConfigStatus), CoreError> {
        let mut normalized = config.clone();
        normalized.normalize();
        normalized.validate()?;

        let serialized = serde_json::to_string_pretty(&normalized).map_err(|e| {
            CoreError::new(
                ErrorKind::ConfigInvalid,
                format!("serialize config failed: {e}"),
            )
        })?;

        match &self.backend {
            ConfigBackend::Memory {
                virtual_path,
                stored,
            } => {
                let raw = serde_json::to_value(&normalized).map_err(|e| {
                    CoreError::new(
                        ErrorKind::ConfigInvalid,
                        format!("serialize config value failed: {e}"),
                    )
                })?;
                let mut guard = stored
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                guard.config = normalized.clone();
                guard.raw = raw;
                Ok((
                    normalized,
                    ConfigStatus::ok(virtual_path.display().to_string()),
                ))
            }
            ConfigBackend::File(path) => {
                ensure_file_writable(path)?;
                write_serialized_atomically(path, &serialized)?;
                Ok((normalized, ConfigStatus::ok(path.display().to_string())))
            }
        }
    }

    /// Apply an RFC 7396 JSON Merge Patch to the persisted configuration document while preserving
    /// any unknown forward-compatible keys on disk, validating before atomic write.
    pub fn patch_json(
        &self,
        patch_json: &str,
        fallback_current: &ForgeCueConfig,
    ) -> Result<(ForgeCueConfig, ConfigStatus), CoreError> {
        let patch_val: Value = serde_json::from_str(patch_json).map_err(|e| {
            CoreError::new(
                ErrorKind::ConfigInvalid,
                format!("invalid configuration patch JSON: {e}"),
            )
        })?;
        if !patch_val.is_object() {
            return Err(CoreError::new(
                ErrorKind::ConfigInvalid,
                "configuration merge patch must be a JSON object",
            ));
        }

        match &self.backend {
            ConfigBackend::Memory {
                virtual_path,
                stored,
            } => {
                let mut guard = stored
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                let mut merged = guard.raw.clone();
                apply_merge_patch(&mut merged, &patch_val);
                let (normalized, final_doc) = validate_and_finalize_patched_doc(merged)?;
                guard.config = normalized.clone();
                guard.raw = final_doc;
                Ok((
                    normalized,
                    ConfigStatus::ok(virtual_path.display().to_string()),
                ))
            }
            ConfigBackend::File(path) => {
                ensure_file_writable(path)?;
                let mut base_doc = if path.exists() {
                    let raw = read_capped(path)?;
                    let parsed: Value = serde_json::from_str(&raw).map_err(|e| {
                        CoreError::new(
                            ErrorKind::ConfigInvalid,
                            format!("existing configuration file is invalid JSON: {e}"),
                        )
                    })?;
                    if !parsed.is_object() {
                        return Err(CoreError::new(
                            ErrorKind::ConfigInvalid,
                            "existing configuration document must be a JSON object",
                        ));
                    }
                    parsed
                } else {
                    serde_json::to_value(fallback_current).map_err(|e| {
                        CoreError::new(
                            ErrorKind::ConfigInvalid,
                            format!("serialize base config failed: {e}"),
                        )
                    })?
                };

                apply_merge_patch(&mut base_doc, &patch_val);
                let (normalized, final_doc) = validate_and_finalize_patched_doc(base_doc)?;
                let serialized = serde_json::to_string_pretty(&final_doc).map_err(|e| {
                    CoreError::new(
                        ErrorKind::ConfigInvalid,
                        format!("serialize patched config failed: {e}"),
                    )
                })?;
                write_serialized_atomically(path, &serialized)?;
                Ok((normalized, ConfigStatus::ok(path.display().to_string())))
            }
        }
    }

    /// Reset configuration file to clean defaults (matching Gitify "Reset file").
    pub fn reset_file(&self) -> Result<(ForgeCueConfig, ConfigStatus), CoreError> {
        let fresh = ForgeCueConfig::default();
        self.save(&fresh)
    }

    /// Import non-sensitive settings & filters from a Gitify `config.json` path and persist.
    pub fn import_gitify_file(
        &self,
        gitify_config_path: &Path,
    ) -> Result<(ForgeCueConfig, ConfigStatus, Vec<String>), CoreError> {
        let raw = read_capped(gitify_config_path)?;
        let (cfg, warnings) = ForgeCueConfig::import_from_gitify_json(&raw)?;
        let (saved, status) = self.save(&cfg)?;
        Ok((saved, status, warnings))
    }
}

fn validate_and_finalize_patched_doc(
    mut merged: Value,
) -> Result<(ForgeCueConfig, Value), CoreError> {
    if let Some(sv) = merged.get("schemaVersion").and_then(Value::as_u64)
        && sv > u64::from(CONFIG_SCHEMA_VERSION)
    {
        return Err(CoreError::new(
            ErrorKind::ConfigReadOnly,
            format!(
                "configuration schemaVersion {sv} is newer than supported version {CONFIG_SCHEMA_VERSION}"
            ),
        ));
    }

    let mut cfg: ForgeCueConfig = serde_json::from_value(merged.clone()).map_err(|e| {
        CoreError::new(
            ErrorKind::ConfigInvalid,
            format!("invalid patched configuration schema: {e}"),
        )
    })?;
    cfg.normalize();
    cfg.validate()?;

    let normalized_val = serde_json::to_value(&cfg).map_err(|e| {
        CoreError::new(
            ErrorKind::ConfigInvalid,
            format!("serialize normalized config failed: {e}"),
        )
    })?;
    overlay_known_fields(&mut merged, &normalized_val);
    Ok((cfg, merged))
}

fn ensure_file_writable(path: &Path) -> Result<(), CoreError> {
    // Refuse to overwrite a dangling symlink, read-only file, or newer-schema file
    if !path.exists() && fs::symlink_metadata(path).is_ok() {
        return Err(CoreError::new(
            ErrorKind::ConfigInvalid,
            "refusing to overwrite dangling configuration symlink",
        ));
    }

    if path.exists() {
        if is_file_read_only(path) {
            return Err(CoreError::new(
                ErrorKind::ConfigReadOnly,
                "configuration file is read-only",
            ));
        }
        if let Ok(existing_raw) = read_capped(path)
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
    Ok(())
}

fn write_serialized_atomically(path: &Path, serialized: &str) -> Result<(), CoreError> {
    // Account for trailing newline byte written to disk
    if serialized.len().saturating_add(1) > MAX_CONFIG_FILE_BYTES {
        return Err(CoreError::new(
            ErrorKind::ConfigInvalid,
            "serialized configuration exceeds 1 MiB limit",
        ));
    }

    let target = resolve_symlink_target(path);
    let parent = target.parent().ok_or_else(|| {
        CoreError::new(
            ErrorKind::ConfigInvalid,
            "configuration path has no parent directory",
        )
    })?;
    #[cfg(unix)]
    let parent_existed = parent.exists();
    fs::create_dir_all(parent).map_err(|e| {
        CoreError::new(
            ErrorKind::Persistence,
            format!("create config dir failed: {e}"),
        )
    })?;

    // Restrict permissions only when we newly created the directory (never chmod $HOME or /tmp)
    #[cfg(unix)]
    if !parent_existed {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(parent, fs::Permissions::from_mode(0o700));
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
    tmp.as_file()
        .sync_all()
        .map_err(|e| CoreError::new(ErrorKind::Persistence, format!("fsync config failed: {e}")))?;
    tmp.persist(&target).map_err(|e| {
        CoreError::new(ErrorKind::Persistence, format!("atomic rename failed: {e}"))
    })?;

    Ok(())
}

fn invalid_status(path: String, message: impl Into<String>) -> (ForgeCueConfig, ConfigStatus) {
    (
        ForgeCueConfig::default(),
        ConfigStatus::new(path, false, true, false, Some(message.into())),
    )
}

fn read_capped(path: &Path) -> Result<String, CoreError> {
    let file = File::open(path).map_err(|e| {
        CoreError::new(
            ErrorKind::ConfigInvalid,
            format!("cannot open config file: {e}"),
        )
    })?;
    let meta = file.metadata().map_err(|e| {
        CoreError::new(
            ErrorKind::ConfigInvalid,
            format!("cannot read config metadata: {e}"),
        )
    })?;
    if !meta.is_file() {
        return Err(CoreError::new(
            ErrorKind::ConfigInvalid,
            "configuration path must be a regular file",
        ));
    }
    if meta.len() > MAX_CONFIG_FILE_BYTES as u64 {
        return Err(CoreError::new(
            ErrorKind::ConfigInvalid,
            "configuration file exceeds 1 MiB size limit",
        ));
    }

    let limit = (MAX_CONFIG_FILE_BYTES + 1) as u64;
    let mut buf = Vec::with_capacity(usize::try_from(meta.len()).unwrap_or(4096).min(64 * 1024));
    file.take(limit).read_to_end(&mut buf).map_err(|e| {
        CoreError::new(
            ErrorKind::ConfigInvalid,
            format!("cannot read config file: {e}"),
        )
    })?;
    if buf.len() > MAX_CONFIG_FILE_BYTES {
        return Err(CoreError::new(
            ErrorKind::ConfigInvalid,
            "configuration file exceeds 1 MiB size limit",
        ));
    }
    String::from_utf8(buf).map_err(|e| {
        CoreError::new(
            ErrorKind::ConfigInvalid,
            format!("configuration file is not valid UTF-8: {e}"),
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
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        meta.permissions().readonly() || (meta.permissions().mode() & 0o222) == 0
    }
    #[cfg(not(unix))]
    {
        meta.permissions().readonly()
    }
}

// ---- Strict `deny_unknown_fields` deserialization mirror ----
//
// The exhaustive `From` conversions below guarantee at compile time that adding any field to
// `ForgeCueConfig` or its nested sections in `forgecue-models` cannot drift out of sync here.

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
struct StrictCrossPlatformSettings {
    fetch_interval_ms: u64,
    fetch_all_notifications: bool,
    detailed_notifications: bool,
    participating: bool,
    fetch_read_notifications: bool,
    mark_as_done_on_open: bool,
    mark_as_done_on_unsubscribe: bool,
    delay_notification_state: bool,
    max_concurrent_requests: usize,
    max_pages_per_sync: u32,
}

impl Default for StrictCrossPlatformSettings {
    fn default() -> Self {
        let d = CrossPlatformSettings::default();
        Self {
            fetch_interval_ms: d.fetch_interval_ms,
            fetch_all_notifications: d.fetch_all_notifications,
            detailed_notifications: d.detailed_notifications,
            participating: d.participating,
            fetch_read_notifications: d.fetch_read_notifications,
            mark_as_done_on_open: d.mark_as_done_on_open,
            mark_as_done_on_unsubscribe: d.mark_as_done_on_unsubscribe,
            delay_notification_state: d.delay_notification_state,
            max_concurrent_requests: d.max_concurrent_requests,
            max_pages_per_sync: d.max_pages_per_sync,
        }
    }
}

impl From<StrictCrossPlatformSettings> for CrossPlatformSettings {
    fn from(s: StrictCrossPlatformSettings) -> Self {
        Self {
            fetch_interval_ms: s.fetch_interval_ms,
            fetch_all_notifications: s.fetch_all_notifications,
            detailed_notifications: s.detailed_notifications,
            participating: s.participating,
            fetch_read_notifications: s.fetch_read_notifications,
            mark_as_done_on_open: s.mark_as_done_on_open,
            mark_as_done_on_unsubscribe: s.mark_as_done_on_unsubscribe,
            delay_notification_state: s.delay_notification_state,
            max_concurrent_requests: s.max_concurrent_requests,
            max_pages_per_sync: s.max_pages_per_sync,
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
struct StrictUiPreferences {
    language: Option<Language>,
    design_language: DesignLanguage,
    theme: Theme,
    increase_contrast: bool,
    show_status_icon_colors: bool,
    zoom_percentage: u8,
    show_account_header: bool,
    wrap_notification_title: bool,
    group_by: GroupBy,
    sticky_repository_headers: bool,
    show_pills: bool,
    show_number: bool,
}

impl Default for StrictUiPreferences {
    fn default() -> Self {
        let d = UiPreferences::default();
        Self {
            language: d.language,
            design_language: d.design_language,
            theme: d.theme,
            increase_contrast: d.increase_contrast,
            show_status_icon_colors: d.show_status_icon_colors,
            zoom_percentage: d.zoom_percentage,
            show_account_header: d.show_account_header,
            wrap_notification_title: d.wrap_notification_title,
            group_by: d.group_by,
            sticky_repository_headers: d.sticky_repository_headers,
            show_pills: d.show_pills,
            show_number: d.show_number,
        }
    }
}

impl From<StrictUiPreferences> for UiPreferences {
    fn from(s: StrictUiPreferences) -> Self {
        Self {
            language: s.language,
            design_language: s.design_language,
            theme: s.theme,
            increase_contrast: s.increase_contrast,
            show_status_icon_colors: s.show_status_icon_colors,
            zoom_percentage: s.zoom_percentage,
            show_account_header: s.show_account_header,
            wrap_notification_title: s.wrap_notification_title,
            group_by: s.group_by,
            sticky_repository_headers: s.sticky_repository_headers,
            show_pills: s.show_pills,
            show_number: s.show_number,
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
struct StrictPlatformSettings {
    show_notifications: bool,
    play_sound: bool,
    notification_volume: u8,
    show_notifications_count_in_tray: bool,
    use_unread_active_icon: bool,
    tray_icon_appearance: TrayIconAppearance,
    open_links: OpenPreference,
    keyboard_shortcut: bool,
    open_shortcut: String,
    keep_window_on_blur: bool,
    automatic_updates: AutomaticUpdates,
    show_update_notifications: bool,
}

impl Default for StrictPlatformSettings {
    fn default() -> Self {
        let d = PlatformSettings::default();
        Self {
            show_notifications: d.show_notifications,
            play_sound: d.play_sound,
            notification_volume: d.notification_volume,
            show_notifications_count_in_tray: d.show_notifications_count_in_tray,
            use_unread_active_icon: d.use_unread_active_icon,
            tray_icon_appearance: d.tray_icon_appearance,
            open_links: d.open_links,
            keyboard_shortcut: d.keyboard_shortcut,
            open_shortcut: d.open_shortcut,
            keep_window_on_blur: d.keep_window_on_blur,
            automatic_updates: d.automatic_updates,
            show_update_notifications: d.show_update_notifications,
        }
    }
}

impl From<StrictPlatformSettings> for PlatformSettings {
    fn from(s: StrictPlatformSettings) -> Self {
        Self {
            show_notifications: s.show_notifications,
            play_sound: s.play_sound,
            notification_volume: s.notification_volume,
            show_notifications_count_in_tray: s.show_notifications_count_in_tray,
            use_unread_active_icon: s.use_unread_active_icon,
            tray_icon_appearance: s.tray_icon_appearance,
            open_links: s.open_links,
            keyboard_shortcut: s.keyboard_shortcut,
            open_shortcut: s.open_shortcut,
            keep_window_on_blur: s.keep_window_on_blur,
            automatic_updates: s.automatic_updates,
            show_update_notifications: s.show_update_notifications,
        }
    }
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
struct StrictPortableFilters {
    include_search_tokens: Vec<SearchToken>,
    exclude_search_tokens: Vec<SearchToken>,
    user_types: Vec<UserTypeFilter>,
    subject_types: Vec<SubjectType>,
    states: Vec<StateFilter>,
    issue_statuses: Vec<IssueStatusFilter>,
    reasons: Vec<NotificationReason>,
    review_request_types: Vec<ReviewRequestFilter>,
    forges: Vec<ForgeKind>,
    source_categories: Vec<SourceCategory>,
    urgencies: Vec<Urgency>,
    hide_bots: bool,
}

impl From<StrictPortableFilters> for PortableFilters {
    fn from(s: StrictPortableFilters) -> Self {
        Self {
            include_search_tokens: s.include_search_tokens,
            exclude_search_tokens: s.exclude_search_tokens,
            user_types: s.user_types,
            subject_types: s.subject_types,
            states: s.states,
            issue_statuses: s.issue_statuses,
            reasons: s.reasons,
            review_request_types: s.review_request_types,
            forges: s.forges,
            source_categories: s.source_categories,
            urgencies: s.urgencies,
            hide_bots: s.hide_bots,
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
struct StrictForgeCueConfig {
    #[serde(rename = "$schema")]
    schema: Option<String>,
    schema_version: u32,
    settings: StrictCrossPlatformSettings,
    ui: StrictUiPreferences,
    platform: StrictPlatformSettings,
    filters: StrictPortableFilters,
}

impl Default for StrictForgeCueConfig {
    fn default() -> Self {
        Self {
            schema: None,
            schema_version: CONFIG_SCHEMA_VERSION,
            settings: StrictCrossPlatformSettings::default(),
            ui: StrictUiPreferences::default(),
            platform: StrictPlatformSettings::default(),
            filters: StrictPortableFilters::default(),
        }
    }
}

impl From<StrictForgeCueConfig> for ForgeCueConfig {
    fn from(s: StrictForgeCueConfig) -> Self {
        Self {
            schema: s.schema,
            schema_version: s.schema_version,
            settings: s.settings.into(),
            ui: s.ui.into(),
            platform: s.platform.into(),
            filters: s.filters.into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use tempfile::TempDir;

    use super::*;

    #[test]
    fn atomic_save_load_and_strict_check_work() {
        let dir = TempDir::new().expect("tempdir");
        let svc = ConfigService::new(dir.path().join("config.json"));

        let mut cfg = ForgeCueConfig {
            schema: Some("https://forgecue.dev/schema.json".to_string()),
            ..Default::default()
        };
        cfg.settings.participating = true;
        cfg.ui.language = Some(Language::Ja);
        cfg.ui.zoom_percentage = 110;
        let (saved, _) = svc.save(&cfg).expect("save");
        assert!(saved.settings.participating);

        let (loaded, status) = svc.load();
        assert!(status.valid);
        assert!(!status.read_only);
        assert!(loaded.settings.participating);
        assert_eq!(loaded.ui.language, Some(Language::Ja));
        assert_eq!(loaded.ui.zoom_percentage, 110);

        let report = svc.check_strict();
        assert!(report.valid, "strict report: {report:?}");
        assert!(report.error.is_none());
    }

    #[test]
    fn unknown_key_at_any_depth_is_tolerated_on_load_but_rejected_by_strict_check() {
        let dir = TempDir::new().expect("tempdir");
        let cases = [
            (r#"{"schemaVersion": 1, "futureHint": true}"#, "futureHint"),
            (
                r#"{"schemaVersion": 1, "settings": {"futureKnob": 42}}"#,
                "futureKnob",
            ),
            (
                r#"{"schemaVersion": 1, "ui": {"language": "en", "bogusUi": true}}"#,
                "bogusUi",
            ),
            (
                r#"{"schemaVersion": 1, "platform": {"unknownFlag": false}}"#,
                "unknownFlag",
            ),
            (
                r#"{"schemaVersion": 1, "filters": {"mysteryFilter": []}}"#,
                "mysteryFilter",
            ),
        ];

        for (idx, (payload, expected_field)) in cases.iter().enumerate() {
            let path = dir.path().join(format!("config-{idx}.json"));
            fs::write(&path, payload).expect("write");

            let svc = ConfigService::new(&path);
            let (_cfg, status) = svc.load();
            assert!(
                status.valid,
                "tolerant load must accept forward-compatible key '{expected_field}'"
            );

            let strict = svc.check_strict();
            assert!(
                !strict.valid,
                "strict check must reject unknown key '{expected_field}'"
            );
            assert!(
                strict
                    .detail
                    .as_deref()
                    .is_some_and(|d| d.contains(expected_field)),
                "strict detail should mention '{expected_field}', got {:?}",
                strict.detail
            );
        }
    }

    #[test]
    fn rfc7396_apply_merge_patch_matches_standard_test_vectors() {
        let cases = [
            (json!({"a": "b"}), json!({"a": "c"}), json!({"a": "c"})),
            (
                json!({"a": "b"}),
                json!({"b": "c"}),
                json!({"a": "b", "b": "c"}),
            ),
            (json!({"a": "b"}), json!({"a": null}), json!({})),
            (
                json!({"a": "b", "b": "c"}),
                json!({"a": null}),
                json!({"b": "c"}),
            ),
            (json!({"a": ["b"]}), json!({"a": "c"}), json!({"a": "c"})),
            (json!({"a": "c"}), json!({"a": ["b"]}), json!({"a": ["b"]})),
            (
                json!({"a": {"b": "c"}}),
                json!({"a": {"b": "d", "c": null}}),
                json!({"a": {"b": "d"}}),
            ),
            (
                json!({"a": [{"b": "c"}]}),
                json!({"a": [1]}),
                json!({"a": [1]}),
            ),
            (json!(["a", "b"]), json!(["c", "d"]), json!(["c", "d"])),
            (json!({"a": "b"}), json!(["c"]), json!(["c"])),
            (json!({"a": "foo"}), json!(null), json!(null)),
            (json!({"a": "foo"}), json!("bar"), json!("bar")),
            (
                json!({"e": null}),
                json!({"a": 1}),
                json!({"e": null, "a": 1}),
            ),
            (
                json!([1, 2]),
                json!({"a": "b", "c": null}),
                json!({"a": "b"}),
            ),
            (
                json!({}),
                json!({"a": {"bb": {"ccc": null}}}),
                json!({"a": {"bb": {}}}),
            ),
        ];

        for (mut target, patch, expected) in cases {
            apply_merge_patch(&mut target, &patch);
            assert_eq!(target, expected);
        }
    }

    #[test]
    fn patch_json_preserves_unknown_forward_compatible_fields_and_validates_before_save() {
        let dir = TempDir::new().expect("tempdir");
        let path = dir.path().join("config.json");
        fs::write(
            &path,
            r#"{
  "schemaVersion": 1,
  "futureRoot": "keep-me",
  "settings": {
    "participating": false,
    "futureSetting": { "nested": 99 }
  },
  "ui": {
    "language": "ja",
    "zoomPercentage": 100
  }
}"#,
        )
        .expect("seed");

        let svc = ConfigService::new(&path);
        let (loaded, _) = svc.load();
        assert_eq!(loaded.ui.language, Some(Language::Ja));

        // 1. Valid patch updates known fields, deletes ui.language via null, and preserves unknown keys
        let (patched, status) = svc
            .patch_json(
                r#"{"settings": {"participating": true}, "ui": {"language": null, "zoomPercentage": 115}}"#,
                &loaded,
            )
            .expect("patch ok");
        assert!(status.valid);
        assert!(patched.settings.participating);
        assert_eq!(patched.ui.language, None);
        assert_eq!(patched.ui.zoom_percentage, 115);

        let raw_on_disk: Value =
            serde_json::from_str(&fs::read_to_string(&path).expect("read")).expect("json");
        assert_eq!(raw_on_disk["futureRoot"], "keep-me");
        assert_eq!(raw_on_disk["settings"]["futureSetting"]["nested"], 99);
        assert_eq!(raw_on_disk["settings"]["participating"], true);
        assert!(raw_on_disk["ui"].get("language").is_none());
        assert_eq!(raw_on_disk["ui"]["zoomPercentage"], 115);

        // 2. Invalid patch fails validation WITHOUT modifying disk!
        let err = svc
            .patch_json(r#"{"settings": {"fetchIntervalMs": 1234}}"#, &patched)
            .expect_err("must reject invalid fetchIntervalMs");
        assert_eq!(err.kind, ErrorKind::ConfigInvalid);

        let after_failed: Value =
            serde_json::from_str(&fs::read_to_string(&path).expect("read2")).expect("json2");
        assert_eq!(after_failed["settings"]["fetchIntervalMs"], 60_000);
        assert_eq!(after_failed["futureRoot"], "keep-me");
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

        let patch_err = svc
            .patch_json(
                r#"{"settings": {"participating": true}}"#,
                &ForgeCueConfig::default(),
            )
            .expect_err("patch must also reject newer schema");
        assert_eq!(patch_err.kind, ErrorKind::ConfigReadOnly);
    }

    #[test]
    fn in_memory_config_service_isolates_instances() {
        let a = ConfigService::in_memory();
        let b = ConfigService::in_memory();

        let mut cfg = ForgeCueConfig::default();
        cfg.settings.participating = true;
        a.save(&cfg).expect("save a");

        assert!(a.load().0.settings.participating);
        assert!(!b.load().0.settings.participating);
    }

    #[cfg(unix)]
    #[test]
    fn dangling_symlink_is_rejected_by_save_and_strict_check() {
        let dir = TempDir::new().expect("tempdir");
        let link = dir.path().join("config.json");
        std::os::unix::fs::symlink(dir.path().join("does-not-exist.json"), &link).expect("symlink");

        let svc = ConfigService::new(&link);
        let strict = svc.check_strict();
        assert!(!strict.valid);
        assert_eq!(strict.error.as_deref(), Some("unreadable"));
        assert_eq!(strict.detail.as_deref(), Some("dangling symlink"));

        let err = svc
            .save(&ForgeCueConfig::default())
            .expect_err("must reject dangling symlink");
        assert_eq!(err.kind, ErrorKind::ConfigInvalid);
    }
}
