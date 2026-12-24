//! Versioned configuration schema, validation, migration, and Gitify import.
//!
//! Strictly separates:
//! - Cross-platform core settings (`CrossPlatformSettings`)
//! - Platform-specific settings (`PlatformSettings`)
//! - UI preferences (`UiPreferences`)
//! - Portable filters (`PortableFilters`)
//!
//! Credentials and account tokens are NEVER permitted in configuration files.

use schemars::{JsonSchema, schema_for};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::{CoreError, ErrorKind};
use crate::filter::{
    IssueStatusFilter, PortableFilters, ReviewRequestFilter, SearchToken, StateFilter,
    UserTypeFilter,
};
use crate::notification::{NotificationReason, SubjectType};
use crate::query::GroupBy;

/// Current configuration schema version.
pub const CONFIG_SCHEMA_VERSION: u32 = 1;

/// Maximum permitted configuration file size (1 MiB, matching Gitify).
pub const MAX_CONFIG_FILE_BYTES: usize = 1024 * 1024;

/// Polling interval bounds (matching Gitify: 1 min to 60 min in 1 min steps).
pub const MIN_FETCH_INTERVAL_MS: u64 = 60_000;
pub const DEFAULT_FETCH_INTERVAL_MS: u64 = 60_000;
pub const MAX_FETCH_INTERVAL_MS: u64 = 3_600_000;
pub const FETCH_INTERVAL_STEP_MS: u64 = 60_000;

/// Supported UI localization languages.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub enum Language {
    #[serde(rename = "en")]
    En,
    #[serde(rename = "zh-Hans")]
    ZhHans,
}

impl Language {
    /// Resolve language preference against system locale tags (exact Gitify matching rules).
    pub fn resolve(preference: Option<Self>, system_locales: &[String]) -> Self {
        if let Some(pref) = preference {
            return pref;
        }
        for locale in system_locales {
            if let Some(matched) = Self::match_locale_tag(locale) {
                return matched;
            }
        }
        Self::En
    }

    pub fn match_locale_tag(raw: &str) -> Option<Self> {
        let normalized = raw.trim().replace('_', "-");
        let parts: Vec<&str> = normalized.split('-').collect();
        let lang = parts.first()?.to_ascii_lowercase();
        match lang.as_str() {
            "en" => Some(Self::En),
            "zh" => {
                // Check explicit script first (Hans vs Hant)
                for p in parts.iter().skip(1) {
                    if p.eq_ignore_ascii_case("hans") {
                        return Some(Self::ZhHans);
                    }
                    if p.eq_ignore_ascii_case("hant") {
                        return None;
                    }
                }
                // Without explicit script: TW, HK, MO fall back to English (traditional)
                for p in parts.iter().skip(1) {
                    if matches!(p.to_ascii_uppercase().as_str(), "TW" | "HK" | "MO") {
                        return None;
                    }
                }
                Some(Self::ZhHans)
            }
            _ => None,
        }
    }
}

/// Visual design language (Glass leverages native Liquid Glass on macOS 26+).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum DesignLanguage {
    Classic,
    #[default]
    Glass,
}

/// Theme preference (aligned with Gitify theme variants).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Theme {
    #[default]
    System,
    Light,
    LightColorblind,
    LightTritanopia,
    Dark,
    DarkColorblind,
    DarkTritanopia,
    DarkDimmed,
}

/// Idle menu bar / tray icon appearance.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum TrayIconAppearance {
    #[default]
    Auto,
    Light,
    Dark,
}

/// Link activation behavior.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum OpenPreference {
    #[default]
    Foreground,
    Background,
}

/// Automatic application update policy.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum AutomaticUpdates {
    #[default]
    Default,
    Enabled,
    Disabled,
}

/// Cross-platform synchronization and notification business settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", default)]
pub struct CrossPlatformSettings {
    /// Base polling interval in milliseconds (60,000..=3,600,000, multiple of 60,000).
    pub fetch_interval_ms: u64,
    /// Paginate all notification pages (true) or first page only (false).
    pub fetch_all_notifications: bool,
    /// Fetch GraphQL/REST enriched details (required for metrics & detailed filters).
    pub detailed_notifications: bool,
    /// GitHub participating-only filter ("Focused mode").
    pub participating: bool,
    /// Include read/done notifications from forges.
    pub fetch_read_notifications: bool,
    /// Mark GitHub notifications as done instead of read when opened.
    pub mark_as_done_on_open: bool,
    /// Follow up unsubscribe with mark-as-done instead of mark-as-read on supported GitHub hosts.
    pub mark_as_done_on_unsubscribe: bool,
    /// Keep actioned notifications visible (marked read) until the next sync.
    pub delay_notification_state: bool,
    /// Maximum concurrent forge HTTP requests per sync cycle.
    pub max_concurrent_requests: usize,
    /// Maximum pagination pages per forge sync (safety bound).
    pub max_pages_per_sync: u32,
}

impl Default for CrossPlatformSettings {
    fn default() -> Self {
        Self {
            fetch_interval_ms: DEFAULT_FETCH_INTERVAL_MS,
            fetch_all_notifications: true,
            detailed_notifications: true,
            participating: false,
            fetch_read_notifications: false,
            mark_as_done_on_open: false,
            mark_as_done_on_unsubscribe: false,
            delay_notification_state: false,
            max_concurrent_requests: 6,
            max_pages_per_sync: 20,
        }
    }
}

/// User interface presentation preferences (shared across frontends where applicable).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", default)]
pub struct UiPreferences {
    /// Optional explicit language override (`None` follows OS locale).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub language: Option<Language>,
    pub design_language: DesignLanguage,
    pub theme: Theme,
    pub increase_contrast: bool,
    pub show_status_icon_colors: bool,
    /// UI zoom percentage (0..=120, default 100).
    pub zoom_percentage: u8,
    pub show_account_header: bool,
    pub wrap_notification_title: bool,
    pub group_by: GroupBy,
    pub sticky_repository_headers: bool,
    pub show_pills: bool,
    pub show_number: bool,
}

impl Default for UiPreferences {
    fn default() -> Self {
        Self {
            language: None,
            design_language: DesignLanguage::Glass,
            theme: Theme::System,
            increase_contrast: false,
            show_status_icon_colors: false,
            zoom_percentage: 100,
            show_account_header: false,
            wrap_notification_title: false,
            group_by: GroupBy::Repository,
            sticky_repository_headers: true,
            show_pills: true,
            show_number: true,
        }
    }
}

/// Platform and OS integration settings (alerts, tray, shortcuts, window focus, updater).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", default)]
pub struct PlatformSettings {
    pub show_notifications: bool,
    pub play_sound: bool,
    /// Notification sound volume percentage (0..=100, default 20).
    pub notification_volume: u8,
    pub show_notifications_count_in_tray: bool,
    pub use_unread_active_icon: bool,
    pub tray_icon_appearance: TrayIconAppearance,
    pub open_links: OpenPreference,
    pub keyboard_shortcut: bool,
    pub open_shortcut: String,
    pub keep_window_on_blur: bool,
    pub automatic_updates: AutomaticUpdates,
    pub show_update_notifications: bool,
}

impl Default for PlatformSettings {
    fn default() -> Self {
        Self {
            show_notifications: true,
            play_sound: true,
            notification_volume: 20,
            show_notifications_count_in_tray: true,
            use_unread_active_icon: true,
            tray_icon_appearance: TrayIconAppearance::Auto,
            open_links: OpenPreference::Foreground,
            keyboard_shortcut: true,
            open_shortcut: "CommandOrControl+Shift+G".to_string(),
            keep_window_on_blur: false,
            automatic_updates: AutomaticUpdates::Default,
            show_update_notifications: true,
        }
    }
}

/// Complete portable ForgeCue configuration document persisted as `config.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", default)]
pub struct ForgeCueConfig {
    /// Optional editor JSON Schema URL hint.
    #[serde(rename = "$schema", skip_serializing_if = "Option::is_none")]
    pub schema: Option<String>,
    /// Explicit schema version for forward migrations.
    pub schema_version: u32,
    pub settings: CrossPlatformSettings,
    pub ui: UiPreferences,
    pub platform: PlatformSettings,
    pub filters: PortableFilters,
}

impl Default for ForgeCueConfig {
    fn default() -> Self {
        Self {
            schema: None,
            schema_version: CONFIG_SCHEMA_VERSION,
            settings: CrossPlatformSettings::default(),
            ui: UiPreferences::default(),
            platform: PlatformSettings::default(),
            filters: PortableFilters::default(),
        }
    }
}

impl ForgeCueConfig {
    /// Generate the Draft JSON Schema for `ForgeCueConfig`.
    pub fn json_schema() -> Value {
        serde_json::to_value(schema_for!(Self)).unwrap_or(Value::Null)
    }

    /// Validate domain constraints beyond structural JSON typing.
    pub fn validate(&self) -> Result<(), CoreError> {
        if self.schema_version == 0 {
            return Err(CoreError::new(
                ErrorKind::ConfigInvalid,
                "schemaVersion must be >= 1",
            ));
        }
        if self.schema_version > CONFIG_SCHEMA_VERSION {
            return Err(CoreError::new(
                ErrorKind::ConfigReadOnly,
                format!(
                    "configuration schemaVersion {} is newer than supported version {}",
                    self.schema_version, CONFIG_SCHEMA_VERSION
                ),
            ));
        }
        let interval = self.settings.fetch_interval_ms;
        if !(MIN_FETCH_INTERVAL_MS..=MAX_FETCH_INTERVAL_MS).contains(&interval)
            || !interval.is_multiple_of(FETCH_INTERVAL_STEP_MS)
        {
            return Err(CoreError::new(
                ErrorKind::ConfigInvalid,
                format!(
                    "fetchIntervalMs must be between {MIN_FETCH_INTERVAL_MS} and {MAX_FETCH_INTERVAL_MS} in {FETCH_INTERVAL_STEP_MS}ms increments"
                ),
            ));
        }
        if self.settings.max_concurrent_requests == 0 || self.settings.max_concurrent_requests > 32
        {
            return Err(CoreError::new(
                ErrorKind::ConfigInvalid,
                "maxConcurrentRequests must be between 1 and 32",
            ));
        }
        if self.settings.max_pages_per_sync == 0 || self.settings.max_pages_per_sync > 100 {
            return Err(CoreError::new(
                ErrorKind::ConfigInvalid,
                "maxPagesPerSync must be between 1 and 100",
            ));
        }
        if self.ui.zoom_percentage > 120 {
            return Err(CoreError::new(
                ErrorKind::ConfigInvalid,
                "zoomPercentage must be between 0 and 120",
            ));
        }
        if self.platform.notification_volume > 100 {
            return Err(CoreError::new(
                ErrorKind::ConfigInvalid,
                "notificationVolume must be between 0 and 100",
            ));
        }
        if !is_valid_shortcut(&self.platform.open_shortcut) {
            return Err(CoreError::new(
                ErrorKind::ConfigInvalid,
                "openShortcut has an invalid accelerator format",
            ));
        }
        Ok(())
    }

    /// Normalize & deduplicate filter entries.
    pub fn normalize(&mut self) {
        self.filters.deduplicate();
    }

    /// Reset settings/UI/platform preferences while preserving language and filters
    /// (matching Gitify's "Reset Settings").
    pub fn reset_settings_preserving_language_and_filters(&mut self) {
        let kept_lang = self.ui.language;
        self.settings = CrossPlatformSettings::default();
        self.ui = UiPreferences {
            language: kept_lang,
            ..UiPreferences::default()
        };
        self.platform = PlatformSettings::default();
    }

    /// Safely import non-sensitive settings and portable filters from a Gitify `config.json` document.
    ///
    /// Explicitly ignores any credential or account keys if present, and returns a list of
    /// human-readable warnings for skipped/unmapped entries.
    pub fn import_from_gitify_json(raw_json: &str) -> Result<(Self, Vec<String>), CoreError> {
        if raw_json.len() > MAX_CONFIG_FILE_BYTES {
            return Err(CoreError::new(
                ErrorKind::ConfigInvalid,
                "Gitify configuration exceeds 1 MiB limit",
            ));
        }
        let root: Value = serde_json::from_str(raw_json)
            .map_err(|e| CoreError::new(ErrorKind::ConfigInvalid, format!("invalid JSON: {e}")))?;
        let obj = root.as_object().ok_or_else(|| {
            CoreError::new(
                ErrorKind::ConfigInvalid,
                "Gitify config root must be an object",
            )
        })?;

        let mut cfg = Self::default();
        let mut warnings = Vec::new();

        for forbidden in ["accounts", "tokens", "token", "credentials", "secrets"] {
            if obj.contains_key(forbidden) {
                warnings.push(format!(
                    "skipped sensitive top-level key '{forbidden}' during import"
                ));
            }
        }

        if let Some(settings) = obj.get("settings").and_then(Value::as_object) {
            import_gitify_settings(settings, &mut cfg, &mut warnings);
        }
        if let Some(filters) = obj.get("filters").and_then(Value::as_object) {
            import_gitify_filters(filters, &mut cfg.filters, &mut warnings);
        }

        cfg.normalize();
        cfg.validate()?;
        Ok((cfg, warnings))
    }
}

fn import_gitify_settings(
    map: &serde_json::Map<String, Value>,
    cfg: &mut ForgeCueConfig,
    warnings: &mut Vec<String>,
) {
    let get_bool = |k: &str| map.get(k).and_then(Value::as_bool);
    let get_u64 = |k: &str| map.get(k).and_then(Value::as_u64);
    let get_str = |k: &str| map.get(k).and_then(Value::as_str);

    if let Some(v) = get_u64("fetchInterval") {
        if (MIN_FETCH_INTERVAL_MS..=MAX_FETCH_INTERVAL_MS).contains(&v)
            && v.is_multiple_of(FETCH_INTERVAL_STEP_MS)
        {
            cfg.settings.fetch_interval_ms = v;
        } else {
            warnings.push(format!("ignored out-of-range fetchInterval ({v})"));
        }
    }
    if let Some(v) = get_bool("fetchAllNotifications") {
        cfg.settings.fetch_all_notifications = v;
    }
    if let Some(v) = get_bool("detailedNotifications") {
        cfg.settings.detailed_notifications = v;
    }
    if let Some(v) = get_bool("participating") {
        cfg.settings.participating = v;
    }
    if let Some(v) = get_bool("fetchReadNotifications") {
        cfg.settings.fetch_read_notifications = v;
    }
    if let Some(v) = get_bool("markAsDoneOnOpen") {
        cfg.settings.mark_as_done_on_open = v;
    }
    if let Some(v) = get_bool("markAsDoneOnUnsubscribe") {
        cfg.settings.mark_as_done_on_unsubscribe = v;
    }
    if let Some(v) = get_bool("delayNotificationState") {
        cfg.settings.delay_notification_state = v;
    }

    // UI settings
    if let Some(lang) = map.get("language")
        && let Ok(parsed) = serde_json::from_value::<Language>(lang.clone())
    {
        cfg.ui.language = Some(parsed);
    }
    if let Some(dl) = map.get("designLanguage")
        && let Ok(parsed) = serde_json::from_value::<DesignLanguage>(dl.clone())
    {
        cfg.ui.design_language = parsed;
    }
    if let Some(theme) = map.get("theme")
        && let Ok(parsed) = serde_json::from_value::<Theme>(theme.clone())
    {
        cfg.ui.theme = parsed;
    }
    if let Some(v) = get_bool("increaseContrast") {
        cfg.ui.increase_contrast = v;
    }
    if let Some(v) = get_bool("showStatusIconColors") {
        cfg.ui.show_status_icon_colors = v;
    }
    if let Some(v) = get_u64("zoomPercentage")
        && v <= 120
    {
        cfg.ui.zoom_percentage = v as u8;
    }
    if let Some(v) = get_bool("showAccountHeader") {
        cfg.ui.show_account_header = v;
    }
    if let Some(v) = get_bool("wrapNotificationTitle") {
        cfg.ui.wrap_notification_title = v;
    }
    if let Some(gb) = map.get("groupBy")
        && let Ok(parsed) = serde_json::from_value::<GroupBy>(gb.clone())
    {
        cfg.ui.group_by = parsed;
    }
    if let Some(v) = get_bool("stickyRepositoryHeaders") {
        cfg.ui.sticky_repository_headers = v;
    }
    if let Some(v) = get_bool("showPills") {
        cfg.ui.show_pills = v;
    }
    if let Some(v) = get_bool("showNumber") {
        cfg.ui.show_number = v;
    }

    // Platform settings
    if let Some(v) = get_bool("showNotifications") {
        cfg.platform.show_notifications = v;
    }
    if let Some(v) = get_bool("playSound") {
        cfg.platform.play_sound = v;
    }
    if let Some(v) = get_u64("notificationVolume")
        && v <= 100
    {
        cfg.platform.notification_volume = v as u8;
    }
    if let Some(v) = get_bool("showNotificationsCountInTray") {
        cfg.platform.show_notifications_count_in_tray = v;
    }
    if let Some(v) = get_bool("useUnreadActiveIcon") {
        cfg.platform.use_unread_active_icon = v;
    }
    if let Some(tray) = map.get("trayIconAppearance")
        && let Ok(parsed) = serde_json::from_value::<TrayIconAppearance>(tray.clone())
    {
        cfg.platform.tray_icon_appearance = parsed;
    } else if get_bool("useAlternateIdleIcon") == Some(true) {
        // Legacy Gitify v0 migration
        cfg.platform.tray_icon_appearance = TrayIconAppearance::Light;
    }
    if let Some(ol) = map.get("openLinks")
        && let Ok(parsed) = serde_json::from_value::<OpenPreference>(ol.clone())
    {
        cfg.platform.open_links = parsed;
    }
    if let Some(v) = get_bool("keyboardShortcut") {
        cfg.platform.keyboard_shortcut = v;
    }
    if let Some(s) = get_str("openGitifyShortcut") {
        if is_valid_shortcut(s) {
            cfg.platform.open_shortcut = s.to_string();
        } else {
            warnings.push(format!("ignored invalid openGitifyShortcut '{s}'"));
        }
    }
    if let Some(v) = get_bool("keepWindowOnBlur") {
        cfg.platform.keep_window_on_blur = v;
    }
    if let Some(au) = map.get("automaticUpdates")
        && let Ok(parsed) = serde_json::from_value::<AutomaticUpdates>(au.clone())
    {
        cfg.platform.automatic_updates = parsed;
    }
    if let Some(v) = get_bool("showUpdateNotifications") {
        cfg.platform.show_update_notifications = v;
    }
    if map.contains_key("useX11Backend") {
        warnings.push("skipped Linux Electron-specific key 'useX11Backend'".to_string());
    }
}

fn import_gitify_filters(
    map: &serde_json::Map<String, Value>,
    out: &mut PortableFilters,
    warnings: &mut Vec<String>,
) {
    if let Some(arr) = map.get("includeSearchTokens").and_then(Value::as_array) {
        for item in arr.iter().filter_map(Value::as_str) {
            match SearchToken::parse(item) {
                Ok(tok) => out.include_search_tokens.push(tok),
                Err(_) => warnings.push(format!("ignored invalid includeSearchToken '{item}'")),
            }
        }
    }
    if let Some(arr) = map.get("excludeSearchTokens").and_then(Value::as_array) {
        for item in arr.iter().filter_map(Value::as_str) {
            match SearchToken::parse(item) {
                Ok(tok) => out.exclude_search_tokens.push(tok),
                Err(_) => warnings.push(format!("ignored invalid excludeSearchToken '{item}'")),
            }
        }
    }
    if let Some(arr) = map.get("userTypes").and_then(Value::as_array) {
        for v in arr {
            if let Ok(parsed) = serde_json::from_value::<UserTypeFilter>(v.clone()) {
                out.user_types.push(parsed);
            }
        }
    }
    if let Some(arr) = map.get("subjectTypes").and_then(Value::as_array) {
        for v in arr {
            if let Ok(parsed) = serde_json::from_value::<SubjectType>(v.clone()) {
                out.subject_types.push(parsed);
            }
        }
    }
    if let Some(arr) = map.get("states").and_then(Value::as_array) {
        for v in arr {
            if let Ok(parsed) = serde_json::from_value::<StateFilter>(v.clone()) {
                out.states.push(parsed);
            }
        }
    }
    if let Some(arr) = map.get("issueStatuses").and_then(Value::as_array) {
        for v in arr {
            if let Ok(parsed) = serde_json::from_value::<IssueStatusFilter>(v.clone()) {
                out.issue_statuses.push(parsed);
            }
        }
    }
    if let Some(arr) = map.get("reasons").and_then(Value::as_array) {
        for v in arr {
            if let Ok(parsed) = serde_json::from_value::<NotificationReason>(v.clone()) {
                out.reasons.push(parsed);
            }
        }
    }
    if let Some(arr) = map.get("reviewRequestTypes").and_then(Value::as_array) {
        for v in arr {
            if let Ok(parsed) = serde_json::from_value::<ReviewRequestFilter>(v.clone()) {
                out.review_request_types.push(parsed);
            }
        }
    }
}

/// Validate accelerator syntax matching Gitify's `openGitifyShortcut` regex.
pub fn is_valid_shortcut(shortcut: &str) -> bool {
    let Some(rest) = shortcut.strip_prefix("CommandOrControl+") else {
        return false;
    };
    let rest = rest.strip_prefix("Shift+").unwrap_or(rest);
    let rest = rest.strip_prefix("Alt+").unwrap_or(rest);
    if matches!(rest, "Space" | "Tab") {
        return true;
    }
    if let Some(fnum) = rest.strip_prefix('F')
        && let Ok(n) = fnum.parse::<u8>()
    {
        return (1..=24).contains(&n);
    }
    if rest.len() == 1 {
        let ch = rest.as_bytes()[0];
        return ch.is_ascii_uppercase() || ch.is_ascii_digit() || b"=[]\\;',./`-".contains(&ch);
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn locale_resolution_matches_upstream_rules() {
        assert_eq!(Language::match_locale_tag("en-US"), Some(Language::En));
        assert_eq!(Language::match_locale_tag("zh_CN"), Some(Language::ZhHans));
        assert_eq!(
            Language::match_locale_tag("zh-Hans-US"),
            Some(Language::ZhHans)
        );
        assert_eq!(Language::match_locale_tag("zh-TW"), None);
        assert_eq!(Language::match_locale_tag("zh-Hant"), None);
        assert_eq!(
            Language::resolve(None, &["zh-TW".to_string(), "en-GB".to_string()]),
            Language::En
        );
    }

    #[test]
    fn gitify_config_import_preserves_settings_and_strips_secrets() {
        let raw = r#"{
            "accounts": [{"token": "ghp_secret"}],
            "settings": {
                "theme": "DARK",
                "playSound": false,
                "fetchInterval": 120000,
                "groupBy": "DATE",
                "language": "zh-Hans",
                "openGitifyShortcut": "CommandOrControl+Shift+N"
            },
            "filters": {
                "includeSearchTokens": ["org:gitify-app"],
                "reasons": ["review_requested", "mention"]
            }
        }"#;
        let (cfg, warnings) = ForgeCueConfig::import_from_gitify_json(raw).expect("valid import");
        assert_eq!(cfg.ui.theme, Theme::Dark);
        assert!(!cfg.platform.play_sound);
        assert_eq!(cfg.settings.fetch_interval_ms, 120_000);
        assert_eq!(cfg.ui.group_by, GroupBy::Date);
        assert_eq!(cfg.ui.language, Some(Language::ZhHans));
        assert_eq!(cfg.platform.open_shortcut, "CommandOrControl+Shift+N");
        assert_eq!(cfg.filters.include_search_tokens.len(), 1);
        assert_eq!(cfg.filters.reasons.len(), 2);
        assert!(warnings.iter().any(|w| w.contains("accounts")));
    }

    #[test]
    fn generated_json_schema_validates_default_config() {
        let schema = ForgeCueConfig::json_schema();
        let compiled = jsonschema::validator_for(&schema).expect("valid json schema");
        let default_val = serde_json::to_value(ForgeCueConfig::default()).expect("serializes");
        assert!(compiled.is_valid(&default_val));
    }
}
