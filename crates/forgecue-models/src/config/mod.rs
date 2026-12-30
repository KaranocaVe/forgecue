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

/// CLDR cardinal plural category for integer counts across all 12 supported languages.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(rename_all = "lowercase")]
pub enum PluralCategory {
    /// Singular form (e.g. `1` in English/Polish; `0` and `1` in French; `1, 21, 31, ...` in Russian).
    One,
    /// Slavic paucal form (`2..=4, 22..=24, ...`, excluding teens `12..=14`, in Russian and Polish).
    Few,
    /// Slavic plural/genitive form (`0, 5..=20, ...` in Russian; `0, 5..=21, ...` in Polish).
    Many,
    /// General plural / invariant form (all counts in CJK languages; non-`One` counts in Western European languages).
    Other,
}

impl PluralCategory {
    /// Canonical lowercase CLDR category keyword (`"one"`, `"few"`, `"many"`, `"other"`).
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::One => "one",
            Self::Few => "few",
            Self::Many => "many",
            Self::Other => "other",
        }
    }
}

impl fmt::Display for PluralCategory {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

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

    /// Canonical wire string matching Serde serialization (alias for [`Self::code`]).
    pub const fn as_str(self) -> &'static str {
        self.code()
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

    /// Evaluate the exact CLDR cardinal plural category for integer `count` in this language.
    ///
    /// Rules:
    /// - `en`, `de`, `es`, `it`, `pt-BR`: `count == 1` → [`PluralCategory::One`], else [`PluralCategory::Other`].
    /// - `fr`: `count == 0 || count == 1` → [`PluralCategory::One`], else [`PluralCategory::Other`].
    /// - `zh-Hans`, `zh-Hant`, `ja`, `ko`: always [`PluralCategory::Other`].
    /// - `ru`: exact East Slavic 3-form integer rule (`one` / `few` / `many`).
    /// - `pl`: exact Polish 3-form integer rule (`one` / `few` / `many`).
    pub const fn plural_category(self, count: u64) -> PluralCategory {
        match self {
            Self::En | Self::De | Self::Es | Self::It | Self::PtBr => {
                if count == 1 {
                    PluralCategory::One
                } else {
                    PluralCategory::Other
                }
            }
            Self::Fr => {
                if count == 0 || count == 1 {
                    PluralCategory::One
                } else {
                    PluralCategory::Other
                }
            }
            Self::ZhHans | Self::ZhHant | Self::Ja | Self::Ko => PluralCategory::Other,
            Self::Ru => {
                let mod10 = count % 10;
                let mod100 = count % 100;
                if mod10 == 1 && mod100 != 11 {
                    PluralCategory::One
                } else if mod10 >= 2 && mod10 <= 4 && !(mod100 >= 12 && mod100 <= 14) {
                    PluralCategory::Few
                } else {
                    PluralCategory::Many
                }
            }
            Self::Pl => {
                let mod10 = count % 10;
                let mod100 = count % 100;
                if count == 1 {
                    PluralCategory::One
                } else if mod10 >= 2 && mod10 <= 4 && !(mod100 >= 12 && mod100 <= 14) {
                    PluralCategory::Few
                } else {
                    PluralCategory::Many
                }
            }
        }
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

impl DesignLanguage {
    /// Canonical `lowercase` wire identifier matching Serde serialization.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Classic => "classic",
            Self::Glass => "glass",
        }
    }
}

impl fmt::Display for DesignLanguage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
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

impl Theme {
    /// Canonical `SCREAMING_SNAKE_CASE` wire identifier matching Serde serialization.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::System => "SYSTEM",
            Self::Light => "LIGHT",
            Self::LightColorblind => "LIGHT_COLORBLIND",
            Self::LightTritanopia => "LIGHT_TRITANOPIA",
            Self::Dark => "DARK",
            Self::DarkColorblind => "DARK_COLORBLIND",
            Self::DarkTritanopia => "DARK_TRITANOPIA",
            Self::DarkDimmed => "DARK_DIMMED",
        }
    }
}

impl fmt::Display for Theme {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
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

impl TrayIconAppearance {
    /// Canonical `lowercase` wire identifier matching Serde serialization.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Light => "light",
            Self::Dark => "dark",
        }
    }
}

impl fmt::Display for TrayIconAppearance {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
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

impl OpenPreference {
    /// Canonical `SCREAMING_SNAKE_CASE` wire identifier matching Serde serialization.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Foreground => "FOREGROUND",
            Self::Background => "BACKGROUND",
        }
    }
}

impl fmt::Display for OpenPreference {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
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

impl AutomaticUpdates {
    /// Canonical `lowercase` wire identifier matching Serde serialization.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::Enabled => "enabled",
            Self::Disabled => "disabled",
        }
    }
}

impl fmt::Display for AutomaticUpdates {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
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
            keyboard_shortcut: false,
            open_shortcut: "CommandOrControl+Shift+Alt+G".to_string(),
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

    /// Normalize & deduplicate filter entries and canonicalize `platform.open_shortcut` when valid.
    pub fn normalize(&mut self) {
        self.filters.deduplicate();
        if let Ok(parsed) = Shortcut::parse(&self.platform.open_shortcut) {
            self.platform.open_shortcut = parsed.canonical();
        }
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

/// Canonical cross-platform global keyboard shortcut accelerator.
///
/// Unifies macOS, Windows, and Linux modifier semantics:
/// - `CommandOrControl` is the mandatory primary modifier (`⌘` on macOS, `Ctrl` on Windows/Linux).
/// - `Control` is an optional distinct modifier (`⌃` on macOS; on Windows/Linux where
///   `CommandOrControl` already maps to `Ctrl`, frontends treat `has_control()` as redundant with
///   the primary modifier rather than failing registration).
/// - `Shift` and `Alt` are optional modifiers.
/// - Canonical order is `CommandOrControl[+Control][+Shift][+Alt]+<Key>`.
/// - Supported keys: `F1..=F24`, `Space`, `Tab`, `A..=Z`, `0..=9`, and ASCII punctuation
///   `= [ ] \ ; ' , . / ` -`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Shortcut {
    command_or_control: bool,
    control: bool,
    shift: bool,
    alt: bool,
    key: String,
}

impl Shortcut {
    /// Parse, validate, and normalize an accelerator string (e.g. `"CommandOrControl+Shift+Alt+G"`).
    ///
    /// Accepts modifiers in any order (case-insensitively) and rejects duplicate or unknown
    /// modifiers, missing `CommandOrControl`, or unsupported key names.
    pub fn parse(raw: &str) -> Result<Self, CoreError> {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return Err(CoreError::validation("shortcut must not be empty"));
        }

        let parts: Vec<&str> = trimmed.split('+').collect();
        if parts.len() < 2 {
            return Err(CoreError::validation(
                "shortcut must specify CommandOrControl and a key separated by '+'",
            ));
        }

        let (modifier_parts, key_part) = parts.split_at(parts.len() - 1);
        let raw_key = key_part[0].trim();

        let mut command_or_control = false;
        let mut control = false;
        let mut shift = false;
        let mut alt = false;

        for &part in modifier_parts {
            let m = part.trim();
            if m.eq_ignore_ascii_case("CommandOrControl") {
                if command_or_control {
                    return Err(CoreError::validation(
                        "duplicate CommandOrControl modifier in shortcut",
                    ));
                }
                command_or_control = true;
            } else if m.eq_ignore_ascii_case("Control") {
                if control {
                    return Err(CoreError::validation(
                        "duplicate Control modifier in shortcut",
                    ));
                }
                control = true;
            } else if m.eq_ignore_ascii_case("Shift") {
                if shift {
                    return Err(CoreError::validation(
                        "duplicate Shift modifier in shortcut",
                    ));
                }
                shift = true;
            } else if m.eq_ignore_ascii_case("Alt") {
                if alt {
                    return Err(CoreError::validation("duplicate Alt modifier in shortcut"));
                }
                alt = true;
            } else {
                return Err(CoreError::validation(format!(
                    "unsupported shortcut modifier '{m}'"
                )));
            }
        }

        if !command_or_control {
            return Err(CoreError::validation(
                "shortcut must include the primary CommandOrControl modifier",
            ));
        }

        let key = normalize_shortcut_key(raw_key)?;

        Ok(Self {
            command_or_control,
            control,
            shift,
            alt,
            key,
        })
    }

    /// Format this shortcut in canonical modifier order (`CommandOrControl[+Control][+Shift][+Alt]+<Key>`).
    pub fn canonical(&self) -> String {
        let mut parts: Vec<&str> = Vec::with_capacity(5);
        if self.command_or_control {
            parts.push("CommandOrControl");
        }
        if self.control {
            parts.push("Control");
        }
        if self.shift {
            parts.push("Shift");
        }
        if self.alt {
            parts.push("Alt");
        }
        parts.push(self.key.as_str());
        parts.join("+")
    }

    /// Returns `true` if the primary `CommandOrControl` modifier is active (always `true` for parsed shortcuts).
    pub const fn has_command_or_control(&self) -> bool {
        self.command_or_control
    }

    /// Returns `true` if the distinct `Control` (`⌃` on macOS) modifier is active.
    pub const fn has_control(&self) -> bool {
        self.control
    }

    /// Returns `true` if the `Shift` modifier is active.
    pub const fn has_shift(&self) -> bool {
        self.shift
    }

    /// Returns `true` if the `Alt` (`⌥` on macOS) modifier is active.
    pub const fn has_alt(&self) -> bool {
        self.alt
    }

    /// Normalized key token (`F1..=F24`, `Space`, `Tab`, `A..=Z`, `0..=9`, or punctuation).
    pub fn key(&self) -> &str {
        &self.key
    }
}

fn normalize_shortcut_key(raw: &str) -> Result<String, CoreError> {
    if raw.eq_ignore_ascii_case("Space") {
        return Ok("Space".to_string());
    }
    if raw.eq_ignore_ascii_case("Tab") {
        return Ok("Tab".to_string());
    }
    if let Some(fnum) = raw.strip_prefix(['F', 'f'])
        && !fnum.is_empty()
        && !fnum.starts_with('0')
        && fnum.bytes().all(|b| b.is_ascii_digit())
        && let Ok(n) = fnum.parse::<u8>()
        && (1..=24).contains(&n)
    {
        return Ok(format!("F{n}"));
    }
    if raw.len() == 1 {
        let ch = raw.as_bytes()[0];
        if ch.is_ascii_alphabetic() {
            return Ok((ch.to_ascii_uppercase() as char).to_string());
        }
        if ch.is_ascii_digit() || b"=[]\\;',./`-".contains(&ch) {
            return Ok((ch as char).to_string());
        }
    }
    Err(CoreError::validation(format!(
        "unsupported shortcut key '{raw}'"
    )))
}

impl fmt::Display for Shortcut {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.canonical())
    }
}

impl FromStr for Shortcut {
    type Err = CoreError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::parse(s)
    }
}

impl TryFrom<String> for Shortcut {
    type Error = CoreError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::parse(&value)
    }
}

impl From<Shortcut> for String {
    fn from(shortcut: Shortcut) -> Self {
        shortcut.canonical()
    }
}

/// Validate accelerator syntax using [`Shortcut::parse`].
pub fn is_valid_shortcut(shortcut: &str) -> bool {
    Shortcut::parse(shortcut).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn locale_resolution_covers_all_supported_languages() {
        assert_eq!(Language::ALL.len(), 12);
        assert_eq!(Language::descriptors().len(), 12);

        let tag_cases = [
            ("en-US", Some(Language::En)),
            ("zh_CN.UTF-8", Some(Language::ZhHans)),
            ("zh-Hans-US", Some(Language::ZhHans)),
            ("zh-SG", Some(Language::ZhHans)),
            ("zh-TW", Some(Language::ZhHant)),
            ("zh_HK.UTF-8", Some(Language::ZhHant)),
            ("zh-MO", Some(Language::ZhHant)),
            ("zh-Hant", Some(Language::ZhHant)),
            ("zh-Hant-CN", Some(Language::ZhHant)),
            ("ja-JP", Some(Language::Ja)),
            ("ko_KR.UTF-8", Some(Language::Ko)),
            ("de_DE@euro", Some(Language::De)),
            ("fr-CA", Some(Language::Fr)),
            ("es-419", Some(Language::Es)),
            ("pt-BR", Some(Language::PtBr)),
            ("pt-PT", Some(Language::PtBr)),
            ("ru-RU", Some(Language::Ru)),
            ("it-IT", Some(Language::It)),
            ("pl-PL", Some(Language::Pl)),
            ("sv-SE", None),
        ];
        for (tag, expected) in tag_cases {
            assert_eq!(Language::match_locale_tag(tag), expected, "tag={tag}");
        }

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
    fn shortcut_validator_and_parser_normalize_and_reject_malformed_inputs() {
        for valid in [
            "CommandOrControl+Shift+Alt+G",
            "CommandOrControl+Control+Alt+N",
            "CommandOrControl+Shift+G",
            "CommandOrControl+F12",
            "CommandOrControl+F24",
            "CommandOrControl+Alt+Space",
            "CommandOrControl+Tab",
            "CommandOrControl+Shift+-",
            "CommandOrControl+9",
        ] {
            assert!(is_valid_shortcut(valid), "expected valid: {valid}");
        }

        for invalid in [
            "CommandOrControl+F+1",
            "CommandOrControl+F0",
            "CommandOrControl+F01",
            "CommandOrControl+F25",
            "Shift+G",
            "CommandOrControl+Shift+Shift+G",
            "CommandOrControl+",
            "",
        ] {
            assert!(!is_valid_shortcut(invalid), "expected invalid: {invalid}");
        }

        let parsed = Shortcut::parse("alt+shift+commandorcontrol+control+g").expect("parse");
        assert!(parsed.has_command_or_control());
        assert!(parsed.has_control());
        assert!(parsed.has_shift());
        assert!(parsed.has_alt());
        assert_eq!(parsed.key(), "G");
        assert_eq!(parsed.canonical(), "CommandOrControl+Control+Shift+Alt+G");

        let fkey = Shortcut::parse("CommandOrControl+f1").expect("f1");
        assert_eq!(fkey.canonical(), "CommandOrControl+F1");
        let space = Shortcut::parse("CommandOrControl+alt+space").expect("space");
        assert_eq!(space.canonical(), "CommandOrControl+Alt+Space");
    }

    #[test]
    fn cldr_plural_categories_cover_all_12_supported_languages() {
        // 1. Western European one == 1 (en, de, es, it, pt-BR)
        for lang in [
            Language::En,
            Language::De,
            Language::Es,
            Language::It,
            Language::PtBr,
        ] {
            assert_eq!(lang.plural_category(0), PluralCategory::Other, "{lang} 0");
            assert_eq!(lang.plural_category(1), PluralCategory::One, "{lang} 1");
            assert_eq!(lang.plural_category(2), PluralCategory::Other, "{lang} 2");
            assert_eq!(lang.plural_category(21), PluralCategory::Other, "{lang} 21");
        }

        // 2. French: 0 and 1 -> One, 2+ -> Other
        assert_eq!(Language::Fr.plural_category(0), PluralCategory::One);
        assert_eq!(Language::Fr.plural_category(1), PluralCategory::One);
        assert_eq!(Language::Fr.plural_category(2), PluralCategory::Other);
        assert_eq!(Language::Fr.plural_category(21), PluralCategory::Other);

        // 3. CJK (zh-Hans, zh-Hant, ja, ko): always Other
        for lang in [
            Language::ZhHans,
            Language::ZhHant,
            Language::Ja,
            Language::Ko,
        ] {
            for n in [0, 1, 2, 3, 5, 11, 21, 100] {
                assert_eq!(lang.plural_category(n), PluralCategory::Other, "{lang} {n}");
            }
        }

        // 4. Russian exact Slavic 3-form rule
        let ru_cases = [
            (0, PluralCategory::Many),
            (1, PluralCategory::One),
            (2, PluralCategory::Few),
            (3, PluralCategory::Few),
            (4, PluralCategory::Few),
            (5, PluralCategory::Many),
            (10, PluralCategory::Many),
            (11, PluralCategory::Many),
            (12, PluralCategory::Many),
            (13, PluralCategory::Many),
            (14, PluralCategory::Many),
            (20, PluralCategory::Many),
            (21, PluralCategory::One),
            (22, PluralCategory::Few),
            (24, PluralCategory::Few),
            (25, PluralCategory::Many),
            (100, PluralCategory::Many),
            (101, PluralCategory::One),
            (102, PluralCategory::Few),
            (111, PluralCategory::Many),
            (112, PluralCategory::Many),
            (114, PluralCategory::Many),
            (121, PluralCategory::One),
        ];
        for (n, expected) in ru_cases {
            assert_eq!(Language::Ru.plural_category(n), expected, "ru {n}");
        }

        // 5. Polish exact 3-form rule (21, 31, 101 -> Many, ONLY 1 -> One!)
        let pl_cases = [
            (0, PluralCategory::Many),
            (1, PluralCategory::One),
            (2, PluralCategory::Few),
            (3, PluralCategory::Few),
            (4, PluralCategory::Few),
            (5, PluralCategory::Many),
            (11, PluralCategory::Many),
            (12, PluralCategory::Many),
            (13, PluralCategory::Many),
            (14, PluralCategory::Many),
            (20, PluralCategory::Many),
            (21, PluralCategory::Many),
            (22, PluralCategory::Few),
            (24, PluralCategory::Few),
            (25, PluralCategory::Many),
            (31, PluralCategory::Many),
            (100, PluralCategory::Many),
            (101, PluralCategory::Many),
            (102, PluralCategory::Few),
            (111, PluralCategory::Many),
            (112, PluralCategory::Many),
            (114, PluralCategory::Many),
            (122, PluralCategory::Few),
        ];
        for (n, expected) in pl_cases {
            assert_eq!(Language::Pl.plural_category(n), expected, "pl {n}");
        }

        // Verify `as_str` / Display for all categories
        assert_eq!(PluralCategory::One.as_str(), "one");
        assert_eq!(PluralCategory::Few.as_str(), "few");
        assert_eq!(PluralCategory::Many.as_str(), "many");
        assert_eq!(PluralCategory::Other.as_str(), "other");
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
