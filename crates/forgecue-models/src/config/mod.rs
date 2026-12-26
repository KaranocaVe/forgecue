//! Versioned configuration schema, validation, migration, and Gitify import.
//!
//! Strictly separates:
//! - Cross-platform core settings (`CrossPlatformSettings`)
//! - Platform-specific settings (`PlatformSettings`)
//! - UI preferences (`UiPreferences`)
//! - Portable filters (`PortableFilters`)
//!
//! Credentials and account tokens are NEVER permitted in configuration files.

mod gitify_import;

#[cfg(feature = "schema")]
use schemars::{JsonSchema, schema_for};
use serde::{Deserialize, Serialize};
#[cfg(feature = "schema")]
use serde_json::Value;

use std::fmt;
use std::str::FromStr;

use crate::error::{CoreError, ErrorKind};
use crate::filter::PortableFilters;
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

/// Supported UI localization languages (12 LTR languages shared across all native frontends).
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
pub enum Language {
    #[serde(rename = "en")]
    En,
    #[serde(rename = "zh-Hans")]
    ZhHans,
    #[serde(rename = "zh-Hant")]
    ZhHant,
    #[serde(rename = "ja")]
    Ja,
    #[serde(rename = "ko")]
    Ko,
    #[serde(rename = "de")]
    De,
    #[serde(rename = "fr")]
    Fr,
    #[serde(rename = "es")]
    Es,
    #[serde(rename = "pt-BR")]
    PtBr,
    #[serde(rename = "ru")]
    Ru,
    #[serde(rename = "it")]
    It,
    #[serde(rename = "pl")]
    Pl,
}

/// Canonical metadata for a supported UI localization language.
///
/// Frontends use this metadata to populate language pickers and map canonical BCP-47 tags to
/// native platform resource identifiers (Apple `.xcstrings`, Windows MRT Core `.resw`, GNU/KDE
/// gettext `.po`/`.mo`) without duplicating language lists or locale matching rules.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LanguageDescriptor {
    /// Canonical BCP-47 tag stored in `config.json` (e.g. `"en"`, `"zh-Hans"`, `"pt-BR"`).
    pub code: &'static str,
    /// Autonym displayed in settings pickers (e.g. `"日本語"`, `"Deutsch"`).
    pub native_name: &'static str,
    /// English display name for diagnostics and accessibility.
    pub english_name: &'static str,
    /// POSIX / GNU gettext / KDE `KI18n` locale code (e.g. `"zh_CN"`, `"zh_TW"`, `"pt_BR"`).
    pub posix_locale: &'static str,
    /// Windows MRT Core BCP-47 resource folder qualifier (e.g. `"en-US"`, `"zh-Hans"`, `"ja-JP"`).
    pub windows_tag: &'static str,
    /// Whether the script is right-to-left (all 12 currently supported languages are LTR).
    pub is_rtl: bool,
}

impl Language {
    /// All supported UI languages in canonical display order.
    pub const ALL: &'static [Self] = &[
        Self::En,
        Self::ZhHans,
        Self::ZhHant,
        Self::Ja,
        Self::Ko,
        Self::De,
        Self::Fr,
        Self::Es,
        Self::PtBr,
        Self::Ru,
        Self::It,
        Self::Pl,
    ];

    /// Canonical BCP-47 tag serialized in `config.json`.
    pub const fn code(self) -> &'static str {
        match self {
            Self::En => "en",
            Self::ZhHans => "zh-Hans",
            Self::ZhHant => "zh-Hant",
            Self::Ja => "ja",
            Self::Ko => "ko",
            Self::De => "de",
            Self::Fr => "fr",
            Self::Es => "es",
            Self::PtBr => "pt-BR",
            Self::Ru => "ru",
            Self::It => "it",
            Self::Pl => "pl",
        }
    }

    /// Native autonym for UI language selectors.
    pub const fn native_name(self) -> &'static str {
        match self {
            Self::En => "English",
            Self::ZhHans => "简体中文",
            Self::ZhHant => "繁體中文",
            Self::Ja => "日本語",
            Self::Ko => "한국어",
            Self::De => "Deutsch",
            Self::Fr => "Français",
            Self::Es => "Español",
            Self::PtBr => "Português (Brasil)",
            Self::Ru => "Русский",
            Self::It => "Italiano",
            Self::Pl => "Polski",
        }
    }

    /// English name of this language.
    pub const fn english_name(self) -> &'static str {
        match self {
            Self::En => "English",
            Self::ZhHans => "Chinese (Simplified)",
            Self::ZhHant => "Chinese (Traditional)",
            Self::Ja => "Japanese",
            Self::Ko => "Korean",
            Self::De => "German",
            Self::Fr => "French",
            Self::Es => "Spanish",
            Self::PtBr => "Portuguese (Brazil)",
            Self::Ru => "Russian",
            Self::It => "Italian",
            Self::Pl => "Polish",
        }
    }

    /// POSIX / GNU gettext / KDE `KI18n` locale identifier.
    pub const fn posix_locale(self) -> &'static str {
        match self {
            Self::En => "en",
            Self::ZhHans => "zh_CN",
            Self::ZhHant => "zh_TW",
            Self::Ja => "ja",
            Self::Ko => "ko",
            Self::De => "de",
            Self::Fr => "fr",
            Self::Es => "es",
            Self::PtBr => "pt_BR",
            Self::Ru => "ru",
            Self::It => "it",
            Self::Pl => "pl",
        }
    }

    /// Windows MRT Core BCP-47 qualifier tag (`Strings/<windows_tag>/Resources.resw`).
    pub const fn windows_tag(self) -> &'static str {
        match self {
            Self::En => "en-US",
            Self::ZhHans => "zh-Hans",
            Self::ZhHant => "zh-Hant",
            Self::Ja => "ja-JP",
            Self::Ko => "ko-KR",
            Self::De => "de-DE",
            Self::Fr => "fr-FR",
            Self::Es => "es-ES",
            Self::PtBr => "pt-BR",
            Self::Ru => "ru-RU",
            Self::It => "it-IT",
            Self::Pl => "pl-PL",
        }
    }

    /// Returns `true` if this language uses a right-to-left script.
    pub const fn is_rtl(self) -> bool {
        false
    }

    /// Full metadata descriptor for this language.
    pub const fn descriptor(self) -> LanguageDescriptor {
        LanguageDescriptor {
            code: self.code(),
            native_name: self.native_name(),
            english_name: self.english_name(),
            posix_locale: self.posix_locale(),
            windows_tag: self.windows_tag(),
            is_rtl: self.is_rtl(),
        }
    }

    /// Metadata descriptors for every supported language in canonical order.
    pub fn descriptors() -> Vec<LanguageDescriptor> {
        Self::ALL.iter().copied().map(Self::descriptor).collect()
    }

    /// Resolve an explicit language preference against ordered OS system locale tags.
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

    /// Resolve a raw string language preference (`None`, `""`, `"system"`, or a BCP-47/POSIX tag)
    /// against ordered OS system locale tags.
    pub fn resolve_tag(preference: Option<&str>, system_locales: &[String]) -> Self {
        if let Some(raw) = preference {
            let trimmed = raw.trim();
            if !trimmed.is_empty() && !trimmed.eq_ignore_ascii_case("system") {
                return Self::match_locale_tag(trimmed).unwrap_or(Self::En);
            }
        }
        Self::resolve(None, system_locales)
    }

    /// Match a single BCP-47 or POSIX locale tag (e.g. `"zh_TW.UTF-8"`, `"pt-BR"`, `"de_DE@euro"`)
    /// to a supported [`Language`].
    pub fn match_locale_tag(raw: &str) -> Option<Self> {
        let mut normalized = raw.trim();
        if normalized.is_empty() {
            return None;
        }
        if let Some(idx) = normalized.find('.') {
            normalized = &normalized[..idx];
        }
        if let Some(idx) = normalized.find('@') {
            normalized = &normalized[..idx];
        }
        let normalized = normalized.replace('_', "-");
        let parts: Vec<&str> = normalized.split('-').filter(|s| !s.is_empty()).collect();
        let lang = parts.first()?.to_ascii_lowercase();
        match lang.as_str() {
            "en" => Some(Self::En),
            "zh" => {
                // Explicit script takes precedence over region (Hans vs Hant).
                for p in parts.iter().skip(1) {
                    if p.eq_ignore_ascii_case("hans") {
                        return Some(Self::ZhHans);
                    }
                    if p.eq_ignore_ascii_case("hant") {
                        return Some(Self::ZhHant);
                    }
                }
                // Without explicit script: TW, HK, MO map to Traditional Chinese.
                for p in parts.iter().skip(1) {
                    if matches!(p.to_ascii_uppercase().as_str(), "TW" | "HK" | "MO") {
                        return Some(Self::ZhHant);
                    }
                }
                Some(Self::ZhHans)
            }
            "ja" => Some(Self::Ja),
            "ko" => Some(Self::Ko),
            "de" => Some(Self::De),
            "fr" => Some(Self::Fr),
            "es" => Some(Self::Es),
            "pt" => Some(Self::PtBr),
            "ru" => Some(Self::Ru),
            "it" => Some(Self::It),
            "pl" => Some(Self::Pl),
            _ => None,
        }
    }
}

impl fmt::Display for Language {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code())
    }
}

impl FromStr for Language {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::match_locale_tag(s).ok_or_else(|| format!("unsupported language tag '{s}'"))
    }
}

/// Visual design language (Glass leverages native Liquid Glass on macOS 26+).
#[non_exhaustive]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(rename_all = "lowercase")]
pub enum DesignLanguage {
    Classic,
    #[default]
    Glass,
}

/// Theme preference (aligned with Gitify theme variants).
#[non_exhaustive]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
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
#[non_exhaustive]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(rename_all = "lowercase")]
pub enum TrayIconAppearance {
    #[default]
    Auto,
    Light,
    Dark,
}

/// Link activation behavior.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum OpenPreference {
    #[default]
    Foreground,
    Background,
}

/// Automatic application update policy.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(rename_all = "lowercase")]
pub enum AutomaticUpdates {
    #[default]
    Default,
    Enabled,
    Disabled,
}

/// Cross-platform synchronization and notification business settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(rename_all = "camelCase", default)]
pub struct CrossPlatformSettings {
    /// Base polling interval in milliseconds (60,000..=3,600,000, multiple of 60,000).
    pub fetch_interval_ms: u64,
    /// Paginate all notification pages (true) or first page only (false).
    pub fetch_all_notifications: bool,
    /// Fetch GraphQL/REST enriched details (required for metrics & detailed filters).
    pub detailed_notifications: bool,
    /// Participating-only filter ("Focused mode") on providers that support it (GitHub, Gitee, Hugging Face).
    pub participating: bool,
    /// Include read/done notifications from enrolled sources.
    pub fetch_read_notifications: bool,
    /// Mark notifications as done instead of read when opened (on non-destructive `DoneSemantics` providers).
    pub mark_as_done_on_open: bool,
    /// Follow up unsubscribe with mark-as-done instead of mark-as-read on non-destructive `DoneSemantics` providers.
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
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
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
            show_status_icon_colors: true,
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
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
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
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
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
    /// Generate the Draft JSON Schema for `ForgeCueConfig` (requires the `schema` feature).
    #[cfg(feature = "schema")]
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
        gitify_import::import_from_gitify_json(raw_json)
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
        && !fnum.is_empty()
        && fnum.bytes().all(|b| b.is_ascii_digit())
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
    fn locale_resolution_covers_all_supported_languages() {
        assert_eq!(Language::ALL.len(), 12);
        assert_eq!(Language::descriptors().len(), 12);
        assert_eq!(Language::match_locale_tag("en-US"), Some(Language::En));
        assert_eq!(
            Language::match_locale_tag("zh_CN.UTF-8"),
            Some(Language::ZhHans)
        );
        assert_eq!(
            Language::match_locale_tag("zh-Hans-US"),
            Some(Language::ZhHans)
        );
        assert_eq!(Language::match_locale_tag("zh-SG"), Some(Language::ZhHans));
        assert_eq!(Language::match_locale_tag("zh-TW"), Some(Language::ZhHant));
        assert_eq!(
            Language::match_locale_tag("zh_HK.UTF-8"),
            Some(Language::ZhHant)
        );
        assert_eq!(Language::match_locale_tag("zh-MO"), Some(Language::ZhHant));
        assert_eq!(
            Language::match_locale_tag("zh-Hant"),
            Some(Language::ZhHant)
        );
        assert_eq!(
            Language::match_locale_tag("zh-Hant-CN"),
            Some(Language::ZhHant)
        );
        assert_eq!(Language::match_locale_tag("ja-JP"), Some(Language::Ja));
        assert_eq!(
            Language::match_locale_tag("ko_KR.UTF-8"),
            Some(Language::Ko)
        );
        assert_eq!(Language::match_locale_tag("de_DE@euro"), Some(Language::De));
        assert_eq!(Language::match_locale_tag("fr-CA"), Some(Language::Fr));
        assert_eq!(Language::match_locale_tag("es-419"), Some(Language::Es));
        assert_eq!(Language::match_locale_tag("pt-BR"), Some(Language::PtBr));
        assert_eq!(Language::match_locale_tag("pt-PT"), Some(Language::PtBr));
        assert_eq!(Language::match_locale_tag("ru-RU"), Some(Language::Ru));
        assert_eq!(Language::match_locale_tag("it-IT"), Some(Language::It));
        assert_eq!(Language::match_locale_tag("pl-PL"), Some(Language::Pl));
        assert_eq!(Language::match_locale_tag("sv-SE"), None);
        assert_eq!(
            Language::resolve(None, &["zh-TW".to_string(), "en-GB".to_string()]),
            Language::ZhHant
        );
        assert_eq!(
            Language::resolve(None, &["sv-SE".to_string(), "ja-JP".to_string()]),
            Language::Ja
        );
        assert_eq!(
            Language::resolve_tag(Some("system"), &["pl_PL.UTF-8".to_string()]),
            Language::Pl
        );
        assert_eq!(
            Language::resolve_tag(Some("de"), &["ja-JP".to_string()]),
            Language::De
        );
        assert_eq!(
            Language::resolve_tag(Some("unknown"), &["ja-JP".to_string()]),
            Language::En
        );

        // Every Language variant must round-trip cleanly via serde JSON & code()
        for &lang in Language::ALL {
            let json = serde_json::to_string(&lang).expect("serialize");
            assert_eq!(json, format!("\"{}\"", lang.code()));
            let back: Language = serde_json::from_str(&json).expect("deserialize");
            assert_eq!(back, lang);
            assert_eq!(Language::match_locale_tag(lang.code()), Some(lang));
            assert_eq!(Language::match_locale_tag(lang.posix_locale()), Some(lang));
            assert_eq!(Language::match_locale_tag(lang.windows_tag()), Some(lang));
        }
    }

    #[test]
    fn shortcut_validator_rejects_malformed_function_keys() {
        assert!(is_valid_shortcut("CommandOrControl+Shift+G"));
        assert!(is_valid_shortcut("CommandOrControl+F12"));
        assert!(is_valid_shortcut("CommandOrControl+Alt+Space"));
        assert!(!is_valid_shortcut("CommandOrControl+F+1"));
        assert!(!is_valid_shortcut("CommandOrControl+F0"));
        assert!(!is_valid_shortcut("CommandOrControl+F25"));
        assert!(!is_valid_shortcut("Shift+G"));
    }

    #[test]
    fn gitify_config_import_preserves_settings_and_strips_secrets() {
        let raw = r#"{
            "accounts": [{"token": "ghp_secret"}],
            "settings": {
                "theme": "DARK",
                "playSound": false,
                "fetchInterval": 120000,
                "zoomPercentage": 150,
                "groupBy": "DATE",
                "language": "zh-Hans",
                "openGitifyShortcut": "CommandOrControl+Shift+N"
            },
            "filters": {
                "includeSearchTokens": ["org:gitify-app", "org:GITIFY-APP"],
                "reasons": ["review_requested", "mention"],
                "states": ["open", "bogus_state"]
            }
        }"#;
        let (cfg, warnings) = ForgeCueConfig::import_from_gitify_json(raw).expect("valid import");
        assert_eq!(cfg.ui.theme, Theme::Dark);
        assert!(!cfg.platform.play_sound);
        assert_eq!(cfg.settings.fetch_interval_ms, 120_000);
        assert_eq!(cfg.ui.group_by, GroupBy::Date);
        assert_eq!(cfg.ui.language, Some(Language::ZhHans));
        assert_eq!(cfg.platform.open_shortcut, "CommandOrControl+Shift+N");
        // Case-insensitive token dedup keeps only first occurrence
        assert_eq!(cfg.filters.include_search_tokens.len(), 1);
        assert_eq!(cfg.filters.reasons.len(), 2);
        assert_eq!(cfg.filters.states.len(), 1);
        assert!(warnings.iter().any(|w| w.contains("accounts")));
        assert!(warnings.iter().any(|w| w.contains("zoomPercentage")));
        assert!(warnings.iter().any(|w| w.contains("states")));
    }

    #[cfg(feature = "schema")]
    #[test]
    fn generated_json_schema_validates_default_config() {
        let schema = ForgeCueConfig::json_schema();
        let compiled = jsonschema::validator_for(&schema).expect("valid json schema");
        let default_val = serde_json::to_value(ForgeCueConfig::default()).expect("serializes");
        assert!(compiled.is_valid(&default_val));
    }
}
