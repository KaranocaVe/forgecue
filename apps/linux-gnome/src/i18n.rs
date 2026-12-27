//! Native GNU gettext (`.po` / `.mo`) localization engine for `forgecue-gnome`.
//!
//! Strictly enforces `#![forbid(unsafe_code)]`, zero `.unwrap()`, and zero external dependencies:
//! - Parses compiled GNU `.mo` catalogs (little-endian `0x950412de` and big-endian `0xde120495`)
//!   with full support for `msgid`, `msgctxt\x04msgid`, `msgid\0msgid_plural`, and NUL-separated
//!   plural forms `msgstr[0..N]`.
//! - Evaluates exact CLDR / GNU `Plural-Forms` expressions for all 12 supported LTR languages,
//!   including 3-form Slavic plurals for Russian (`ru`) and Polish (`pl`).
//! - Checks runtime XDG/FHS locale directories first (`$XDG_DATA_DIRS/locale`,
//!   `<exe>/../share/locale`, `/usr/local/share/locale`, `/usr/share/locale`) and falls back
//!   seamlessly to `.mo` catalogs compiled by `build.rs` and embedded into the binary.
//! - Caches parsed catalogs in per-language `OnceLock`s so `tr`, `trc`, `trn`, and `trnc` return
//!   `&'static str` with zero per-call heap allocations.

use std::borrow::Cow;
use std::collections::HashMap;
use std::fmt;
use std::fs;
use std::path::PathBuf;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU8, Ordering};

use chrono::{DateTime, Datelike, NaiveDate, Utc};
use forgecue::{
    AuthMethod, CheckStatus, DoneSemantics, ForgeKind, GroupBy, InboxCategory, Language,
    NotificationReason, OpenPreference, PlatformKind, ReadStateOwnership, ReviewDecision,
    ReviewState, SortOrder, SourceCategory, SubjectState, SubjectType, Theme, Urgency,
};

mod embedded {
    include!(concat!(env!("OUT_DIR"), "/embedded_catalogs.rs"));
}

const DOMAIN: &str = "forgecue-gnome";
const MO_MAGIC_LE: u32 = 0x9504_12de;
const MO_MAGIC_BE: u32 = 0xde12_0495;
const CONTEXT_SEPARATOR: u8 = 0x04;
const PLURAL_SEPARATOR: u8 = 0x00;

const UNSET_LANG: u8 = u8::MAX;
static ACTIVE_LANGUAGE: AtomicU8 = AtomicU8::new(UNSET_LANG);

static CATALOG_ZH_HANS: OnceLock<Option<MoCatalog>> = OnceLock::new();
static CATALOG_ZH_HANT: OnceLock<Option<MoCatalog>> = OnceLock::new();
static CATALOG_JA: OnceLock<Option<MoCatalog>> = OnceLock::new();
static CATALOG_KO: OnceLock<Option<MoCatalog>> = OnceLock::new();
static CATALOG_DE: OnceLock<Option<MoCatalog>> = OnceLock::new();
static CATALOG_FR: OnceLock<Option<MoCatalog>> = OnceLock::new();
static CATALOG_ES: OnceLock<Option<MoCatalog>> = OnceLock::new();
static CATALOG_PT_BR: OnceLock<Option<MoCatalog>> = OnceLock::new();
static CATALOG_RU: OnceLock<Option<MoCatalog>> = OnceLock::new();
static CATALOG_IT: OnceLock<Option<MoCatalog>> = OnceLock::new();
static CATALOG_PL: OnceLock<Option<MoCatalog>> = OnceLock::new();

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct CatalogKey {
    context: Option<Cow<'static, str>>,
    msgid: Cow<'static, str>,
    plural: Option<Cow<'static, str>>,
}

/// Parse error returned when a binary GNU `.mo` file is malformed or truncated.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MoParseError {
    Truncated,
    InvalidMagic(u32),
    UnsupportedRevision(u32),
    InvalidUtf8,
}

impl fmt::Display for MoParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Truncated => {
                f.write_str("GNU .mo catalog is truncated or has out-of-bounds offsets")
            }
            Self::InvalidMagic(magic) => write!(f, "invalid GNU .mo magic: 0x{magic:08x}"),
            Self::UnsupportedRevision(rev) => {
                write!(f, "unsupported GNU .mo major revision: {rev}")
            }
            Self::InvalidUtf8 => f.write_str("GNU .mo catalog contains invalid UTF-8 bytes"),
        }
    }
}

/// Parsed in-memory GNU gettext `.mo` catalog.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MoCatalog {
    #[cfg_attr(not(test), allow(dead_code))]
    header: String,
    entries: HashMap<CatalogKey, Vec<String>>,
}

impl MoCatalog {
    /// Parse a binary GNU gettext `.mo` buffer (supports both little-endian and big-endian).
    pub fn parse(data: &[u8]) -> Result<Self, MoParseError> {
        if data.len() < 20 {
            return Err(MoParseError::Truncated);
        }

        let raw_magic = read_u32(data, 0, false)?;
        let big_endian = match raw_magic {
            MO_MAGIC_LE => false,
            MO_MAGIC_BE => true,
            other => return Err(MoParseError::InvalidMagic(other)),
        };

        let revision = read_u32(data, 4, big_endian)?;
        let major_rev = revision >> 16;
        if major_rev > 1 {
            return Err(MoParseError::UnsupportedRevision(major_rev));
        }

        let n_strings =
            usize::try_from(read_u32(data, 8, big_endian)?).map_err(|_| MoParseError::Truncated)?;
        let orig_table_offset = usize::try_from(read_u32(data, 12, big_endian)?)
            .map_err(|_| MoParseError::Truncated)?;
        let trans_table_offset = usize::try_from(read_u32(data, 16, big_endian)?)
            .map_err(|_| MoParseError::Truncated)?;

        let table_bytes = n_strings.checked_mul(8).ok_or(MoParseError::Truncated)?;
        if orig_table_offset
            .checked_add(table_bytes)
            .is_none_or(|end| end > data.len())
            || trans_table_offset
                .checked_add(table_bytes)
                .is_none_or(|end| end > data.len())
        {
            return Err(MoParseError::Truncated);
        }

        let mut header = String::new();
        let mut entries = HashMap::with_capacity(n_strings);

        for idx in 0..n_strings {
            let slot_delta = idx * 8;
            let orig_len =
                usize::try_from(read_u32(data, orig_table_offset + slot_delta, big_endian)?)
                    .map_err(|_| MoParseError::Truncated)?;
            let orig_off = usize::try_from(read_u32(
                data,
                orig_table_offset + slot_delta + 4,
                big_endian,
            )?)
            .map_err(|_| MoParseError::Truncated)?;
            let trans_len =
                usize::try_from(read_u32(data, trans_table_offset + slot_delta, big_endian)?)
                    .map_err(|_| MoParseError::Truncated)?;
            let trans_off = usize::try_from(read_u32(
                data,
                trans_table_offset + slot_delta + 4,
                big_endian,
            )?)
            .map_err(|_| MoParseError::Truncated)?;

            let orig_end = orig_off
                .checked_add(orig_len)
                .ok_or(MoParseError::Truncated)?;
            let trans_end = trans_off
                .checked_add(trans_len)
                .ok_or(MoParseError::Truncated)?;
            let orig_bytes = data
                .get(orig_off..orig_end)
                .ok_or(MoParseError::Truncated)?;
            let trans_bytes = data
                .get(trans_off..trans_end)
                .ok_or(MoParseError::Truncated)?;

            if orig_bytes.is_empty() {
                header = std::str::from_utf8(trans_bytes)
                    .map_err(|_| MoParseError::InvalidUtf8)?
                    .to_string();
                continue;
            }

            let (context, rest) = match orig_bytes.iter().position(|&b| b == CONTEXT_SEPARATOR) {
                Some(pos) => {
                    let ctx_str = std::str::from_utf8(&orig_bytes[..pos])
                        .map_err(|_| MoParseError::InvalidUtf8)?;
                    (
                        Some(Cow::Owned(ctx_str.to_string())),
                        &orig_bytes[pos + 1..],
                    )
                }
                None => (None, orig_bytes),
            };

            let (msgid, plural) = match rest.iter().position(|&b| b == PLURAL_SEPARATOR) {
                Some(pos) => {
                    let singular_str =
                        std::str::from_utf8(&rest[..pos]).map_err(|_| MoParseError::InvalidUtf8)?;
                    let plural_str = std::str::from_utf8(&rest[pos + 1..])
                        .map_err(|_| MoParseError::InvalidUtf8)?;
                    (
                        Cow::Owned(singular_str.to_string()),
                        Some(Cow::Owned(plural_str.to_string())),
                    )
                }
                None => {
                    let singular_str =
                        std::str::from_utf8(rest).map_err(|_| MoParseError::InvalidUtf8)?;
                    (Cow::Owned(singular_str.to_string()), None)
                }
            };

            let mut forms = Vec::new();
            for part in trans_bytes.split(|&b| b == PLURAL_SEPARATOR) {
                let text = std::str::from_utf8(part).map_err(|_| MoParseError::InvalidUtf8)?;
                forms.push(text.to_string());
            }

            entries.insert(
                CatalogKey {
                    context,
                    msgid,
                    plural,
                },
                forms,
            );
        }

        Ok(Self { header, entries })
    }

    /// Return the metadata header block stored under the empty `""` `msgid`.
    #[cfg(test)]
    pub fn header(&self) -> &str {
        &self.header
    }

    /// Return the number of translated entries (excluding the metadata header).
    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Look up a static key without allocating on the heap.
    fn lookup_static(
        &self,
        context: Option<&'static str>,
        msgid: &'static str,
        plural: Option<&'static str>,
        form_index: usize,
    ) -> Option<&str> {
        let key = CatalogKey {
            context: context.map(Cow::Borrowed),
            msgid: Cow::Borrowed(msgid),
            plural: plural.map(Cow::Borrowed),
        };
        let forms = self.entries.get(&key)?;
        forms
            .get(form_index)
            .or_else(|| forms.first())
            .map(String::as_str)
            .filter(|s| !s.is_empty())
    }

    /// Look up all stored plural forms for a dynamically allocated key (used by verification tests).
    #[cfg(test)]
    fn lookup_forms_dyn(
        &self,
        context: Option<&str>,
        msgid: &str,
        plural: Option<&str>,
    ) -> Option<&[String]> {
        let key = CatalogKey {
            context: context.map(|s| Cow::Owned(s.to_string())),
            msgid: Cow::Owned(msgid.to_string()),
            plural: plural.map(|s| Cow::Owned(s.to_string())),
        };
        self.entries.get(&key).map(Vec::as_slice)
    }
}

fn read_u32(data: &[u8], offset: usize, big_endian: bool) -> Result<u32, MoParseError> {
    let end = offset.checked_add(4).ok_or(MoParseError::Truncated)?;
    let slice = data.get(offset..end).ok_or(MoParseError::Truncated)?;
    let bytes: [u8; 4] = slice.try_into().map_err(|_| MoParseError::Truncated)?;
    Ok(if big_endian {
        u32::from_be_bytes(bytes)
    } else {
        u32::from_le_bytes(bytes)
    })
}

fn lang_to_u8(lang: Language) -> u8 {
    match lang {
        Language::En => 0,
        Language::ZhHans => 1,
        Language::ZhHant => 2,
        Language::Ja => 3,
        Language::Ko => 4,
        Language::De => 5,
        Language::Fr => 6,
        Language::Es => 7,
        Language::PtBr => 8,
        Language::Ru => 9,
        Language::It => 10,
        Language::Pl => 11,
        _ => 0,
    }
}

fn u8_to_lang(val: u8) -> Language {
    match val {
        1 => Language::ZhHans,
        2 => Language::ZhHant,
        3 => Language::Ja,
        4 => Language::Ko,
        5 => Language::De,
        6 => Language::Fr,
        7 => Language::Es,
        8 => Language::PtBr,
        9 => Language::Ru,
        10 => Language::It,
        11 => Language::Pl,
        _ => Language::En,
    }
}

fn catalog_slot(lang: Language) -> Option<&'static OnceLock<Option<MoCatalog>>> {
    match lang {
        Language::ZhHans => Some(&CATALOG_ZH_HANS),
        Language::ZhHant => Some(&CATALOG_ZH_HANT),
        Language::Ja => Some(&CATALOG_JA),
        Language::Ko => Some(&CATALOG_KO),
        Language::De => Some(&CATALOG_DE),
        Language::Fr => Some(&CATALOG_FR),
        Language::Es => Some(&CATALOG_ES),
        Language::PtBr => Some(&CATALOG_PT_BR),
        Language::Ru => Some(&CATALOG_RU),
        Language::It => Some(&CATALOG_IT),
        Language::Pl => Some(&CATALOG_PL),
        _ => None,
    }
}

fn runtime_mo_candidate_paths(posix_locale: &str) -> Vec<PathBuf> {
    let mut paths = Vec::new();
    let suffix = PathBuf::from("locale")
        .join(posix_locale)
        .join("LC_MESSAGES")
        .join(format!("{DOMAIN}.mo"));

    if let Ok(xdg_dirs) = std::env::var("XDG_DATA_DIRS") {
        for dir in xdg_dirs.split(':').map(str::trim).filter(|s| !s.is_empty()) {
            paths.push(PathBuf::from(dir).join(&suffix));
        }
    }

    if let Ok(exe) = std::env::current_exe()
        && let Some(prefix) = exe.parent().and_then(|bin_dir| bin_dir.parent())
    {
        paths.push(prefix.join("share").join(&suffix));
    }

    paths.push(PathBuf::from("/usr/local/share").join(&suffix));
    paths.push(PathBuf::from("/usr/share").join(&suffix));
    paths
}

fn load_catalog(lang: Language) -> Option<MoCatalog> {
    for candidate in runtime_mo_candidate_paths(lang.posix_locale()) {
        if let Ok(bytes) = fs::read(&candidate)
            && let Ok(catalog) = MoCatalog::parse(&bytes)
        {
            return Some(catalog);
        }
    }

    embedded::embedded_mo_bytes(lang).and_then(|bytes| MoCatalog::parse(bytes).ok())
}

fn catalog_for(lang: Language) -> Option<&'static MoCatalog> {
    let slot = catalog_slot(lang)?;
    slot.get_or_init(|| load_catalog(lang)).as_ref()
}

/// Evaluate the GNU gettext plural form index for `lang` and quantity `n`.
///
/// Matches the exact CLDR / GNU gettext `Plural-Forms:` expressions in `po/*.po`.
pub const fn plural_index(lang: Language, n: u64) -> usize {
    match lang {
        Language::ZhHans | Language::ZhHant | Language::Ja | Language::Ko => 0,
        Language::Fr | Language::PtBr => {
            if n > 1 {
                1
            } else {
                0
            }
        }
        Language::Ru => {
            let mod10 = n % 10;
            let mod100 = n % 100;
            if mod10 == 1 && mod100 != 11 {
                0
            } else if matches!(mod10, 2..=4) && !matches!(mod100, 12..=14) {
                1
            } else {
                2
            }
        }
        Language::Pl => {
            let mod10 = n % 10;
            let mod100 = n % 100;
            if n == 1 {
                0
            } else if matches!(mod10, 2..=4) && !matches!(mod100, 12..=14) {
                1
            } else {
                2
            }
        }
        // English, German, Spanish, Italian, and default fallback (`n != 1`).
        _ => {
            if n != 1 {
                1
            } else {
                0
            }
        }
    }
}

/// Expected number of plural forms declared in `Plural-Forms:` for `lang`.
#[cfg(test)]
pub const fn plural_count(lang: Language) -> usize {
    match lang {
        Language::ZhHans | Language::ZhHant | Language::Ja | Language::Ko => 1,
        Language::Ru | Language::Pl => 3,
        _ => 2,
    }
}

fn clean_locale_tag(raw: &str) -> &str {
    let trimmed = raw.trim();
    let without_codeset = trimmed.split('.').next().unwrap_or(trimmed);
    let without_modifier = without_codeset.split('@').next().unwrap_or(without_codeset);
    without_modifier.trim()
}

/// Resolve system UI language following GNU gettext / POSIX locale precedence:
/// 1. Effective POSIX locale is the first non-empty of `LC_ALL`, `LC_MESSAGES`, `LANG`.
/// 2. If that effective locale is `C` or `POSIX`, `LANGUAGE` is ignored and English is returned.
/// 3. Otherwise colon-separated entries from `LANGUAGE` take precedence ahead of
///    `[LC_ALL, LC_MESSAGES, LANG]`.
fn resolve_system_language_from_env(
    lc_all: Option<&str>,
    lc_messages: Option<&str>,
    lang: Option<&str>,
    language: Option<&str>,
) -> Language {
    let effective_posix = [lc_all, lc_messages, lang]
        .into_iter()
        .flatten()
        .map(clean_locale_tag)
        .find(|s| !s.is_empty());

    if matches!(effective_posix, Some("C" | "POSIX")) {
        return Language::En;
    }

    let mut locales = Vec::new();
    if let Some(lang_list) = language {
        for part in lang_list.split(':') {
            let cleaned = clean_locale_tag(part);
            if cleaned.is_empty() {
                continue;
            }
            if cleaned == "C" || cleaned == "POSIX" {
                locales.push("en".to_string());
                break;
            }
            locales.push(cleaned.to_string());
        }
    }

    for val in [lc_all, lc_messages, lang].into_iter().flatten() {
        let cleaned = clean_locale_tag(val);
        if !cleaned.is_empty() && cleaned != "C" && cleaned != "POSIX" {
            locales.push(cleaned.to_string());
        }
    }

    Language::resolve(None, &locales)
}

/// Resolve system locale tags from environment variables using `forgecue::Language::resolve`.
pub fn detect_system_language() -> Language {
    let lc_all = std::env::var("LC_ALL").ok();
    let lc_messages = std::env::var("LC_MESSAGES").ok();
    let lang = std::env::var("LANG").ok();
    let language = std::env::var("LANGUAGE").ok();
    resolve_system_language_from_env(
        lc_all.as_deref(),
        lc_messages.as_deref(),
        lang.as_deref(),
        language.as_deref(),
    )
}

/// Apply the user's configured language (or fall back to system locale when `None`).
pub fn set_language(pref: Option<Language>) {
    let resolved = pref.unwrap_or_else(detect_system_language);
    ACTIVE_LANGUAGE.store(lang_to_u8(resolved), Ordering::Release);
}

/// Return the active resolved UI language.
pub fn current_language() -> Language {
    let raw = ACTIVE_LANGUAGE.load(Ordering::Acquire);
    if raw != UNSET_LANG {
        return u8_to_lang(raw);
    }
    let detected = detect_system_language();
    let encoded = lang_to_u8(detected);
    match ACTIVE_LANGUAGE.compare_exchange(UNSET_LANG, encoded, Ordering::AcqRel, Ordering::Acquire)
    {
        Ok(_) => detected,
        Err(existing) => u8_to_lang(existing),
    }
}

/// Translate `msgid` for an explicit `Language` (zero heap allocation).
pub fn tr_for(lang: Language, msgid: &'static str) -> &'static str {
    if lang == Language::En {
        return msgid;
    }
    catalog_for(lang)
        .and_then(|cat| cat.lookup_static(None, msgid, None, 0))
        .unwrap_or(msgid)
}

/// Translate `msgid` disambiguated by GNU gettext `msgctxt` for an explicit `Language`.
pub fn trc_for(lang: Language, context: &'static str, msgid: &'static str) -> &'static str {
    if lang == Language::En {
        return msgid;
    }
    catalog_for(lang)
        .and_then(|cat| cat.lookup_static(Some(context), msgid, None, 0))
        .unwrap_or(msgid)
}

/// Translate a pluralizable message (`ngettext`) for an explicit `Language`.
pub fn trn_for(
    lang: Language,
    singular: &'static str,
    plural: &'static str,
    n: u64,
) -> &'static str {
    let fallback = if n == 1 { singular } else { plural };
    if lang == Language::En {
        return fallback;
    }
    let idx = plural_index(lang, n);
    catalog_for(lang)
        .and_then(|cat| cat.lookup_static(None, singular, Some(plural), idx))
        .unwrap_or(fallback)
}

/// Translate a context-disambiguated pluralizable message (`npgettext`) for an explicit `Language`.
pub fn trnc_for(
    lang: Language,
    context: &'static str,
    singular: &'static str,
    plural: &'static str,
    n: u64,
) -> &'static str {
    let fallback = if n == 1 { singular } else { plural };
    if lang == Language::En {
        return fallback;
    }
    let idx = plural_index(lang, n);
    catalog_for(lang)
        .and_then(|cat| cat.lookup_static(Some(context), singular, Some(plural), idx))
        .unwrap_or(fallback)
}

/// Translate a message (`gettext`) in the active UI language.
pub fn tr(msgid: &'static str) -> &'static str {
    tr_for(current_language(), msgid)
}

/// Translate a context-disambiguated message (`pgettext`) in the active UI language.
pub fn trc(context: &'static str, msgid: &'static str) -> &'static str {
    trc_for(current_language(), context, msgid)
}

/// Translate a count-dependent pluralizable message (`ngettext`) in the active UI language.
pub fn trn(singular: &'static str, plural: &'static str, n: u64) -> &'static str {
    trn_for(current_language(), singular, plural, n)
}

/// Translate a context-disambiguated count-dependent message (`npgettext`) in the active language.
pub fn trnc(
    context: &'static str,
    singular: &'static str,
    plural: &'static str,
    n: u64,
) -> &'static str {
    trnc_for(current_language(), context, singular, plural, n)
}

/// Substitute `{name}` placeholders in a translated template in a single pass so substituted
/// values containing braces are never re-expanded.
pub fn tr_fmt(template: &str, args: &[(&str, &str)]) -> String {
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        let after_open = &rest[open + 1..];
        if let Some(close) = after_open.find('}') {
            let key = &after_open[..close];
            if let Some(&(_, value)) = args.iter().find(|&&(k, _)| k == key) {
                out.push_str(value);
                rest = &after_open[close + 1..];
                continue;
            }
        }
        out.push('{');
        rest = after_open;
    }
    out.push_str(rest);
    out
}

/// Localized label for a Smart View (`InboxCategory`).
pub fn smart_view_label(cat: InboxCategory) -> &'static str {
    match cat {
        InboxCategory::All => tr("All"),
        InboxCategory::Unread => tr("Unread"),
        InboxCategory::Reviews => trc("smart-view", "Reviews"),
        InboxCategory::Mentions => tr("Mentions"),
        InboxCategory::Alerts => tr("Alerts"),
        InboxCategory::Tasks => tr("Tasks"),
        InboxCategory::Feeds => trc("smart-view", "Feeds"),
        _ => tr("All"),
    }
}

/// Localized label for a provider `SourceCategory`.
pub fn source_category_label(cat: SourceCategory) -> &'static str {
    match cat {
        SourceCategory::GitForge => tr("Git Forges"),
        SourceCategory::CodeReview => tr("Code Review"),
        SourceCategory::IssueTracker => tr("Issue Trackers"),
        SourceCategory::Community => tr("Developer Communities"),
        SourceCategory::Observability => tr("Observability & Alerts"),
        SourceCategory::PushRelay => tr("Push Relays"),
        SourceCategory::Feed => trc("source-category", "Feeds"),
        _ => tr("Other Sources"),
    }
}

/// Localized label for a `GroupBy` mode.
pub fn group_by_label(mode: GroupBy) -> &'static str {
    match mode {
        GroupBy::Repository => tr("Repository"),
        GroupBy::Date => tr("Date"),
        GroupBy::Account => tr("Account"),
        GroupBy::SourceCategory => tr("Source"),
        GroupBy::Urgency => trc("group-by", "Urgency"),
        _ => tr("Repository"),
    }
}

/// Localized label for a `SortOrder`.
pub fn sort_order_label(order: SortOrder) -> &'static str {
    match order {
        SortOrder::Stabilized => tr("Stabilized"),
        SortOrder::UpdatedDesc => tr("Newest First"),
        SortOrder::UpdatedAsc => tr("Oldest First"),
        SortOrder::UrgencyThenUpdated => trc("sort-order", "Urgency"),
        SortOrder::RepositoryAlpha => tr("Repository A–Z"),
        _ => tr("Stabilized"),
    }
}

/// Localized label for a `Theme`.
pub fn theme_label(theme: Theme) -> &'static str {
    match theme {
        Theme::System => tr("Follow System"),
        Theme::Light | Theme::LightColorblind | Theme::LightTritanopia => tr("Light"),
        Theme::Dark | Theme::DarkColorblind | Theme::DarkTritanopia | Theme::DarkDimmed => {
            tr("Dark")
        }
        _ => tr("Follow System"),
    }
}

/// Localized label for `OpenPreference`.
pub fn open_preference_label(pref: OpenPreference) -> &'static str {
    match pref {
        OpenPreference::Foreground => tr("Foreground"),
        OpenPreference::Background => tr("Background"),
        _ => tr("Foreground"),
    }
}

/// Localized label for `Urgency`.
pub fn urgency_label(u: Urgency) -> &'static str {
    match u {
        Urgency::Urgent => tr("Urgent"),
        Urgency::High => tr("High"),
        Urgency::Normal => tr("Normal"),
        Urgency::Low => tr("Low"),
        _ => tr("Normal"),
    }
}

/// Localized label for `NotificationReason`.
pub fn reason_label(reason: NotificationReason) -> &'static str {
    match reason {
        NotificationReason::ReviewRequested => tr("Review requested"),
        NotificationReason::ApprovalRequested => tr("Approval requested"),
        NotificationReason::AttentionRequested => tr("Attention requested"),
        NotificationReason::Mention => tr("Mentioned"),
        NotificationReason::TeamMention => tr("Team mention"),
        NotificationReason::Assign => tr("Assigned"),
        NotificationReason::Author => tr("Author"),
        NotificationReason::Comment => tr("Comment"),
        NotificationReason::Reply => tr("Reply"),
        NotificationReason::CiActivity => tr("CI activity"),
        NotificationReason::SecurityAlert => tr("Security alert"),
        NotificationReason::SecurityAdvisoryCredit => tr("Security advisory"),
        NotificationReason::Alert => tr("Alert"),
        NotificationReason::StateChange => tr("State change"),
        NotificationReason::Subscribed => tr("Subscribed"),
        NotificationReason::Broadcast => tr("Feed"),
        NotificationReason::Invitation => tr("Invitation"),
        NotificationReason::Manual => tr("Manual"),
        NotificationReason::MemberFeatureRequested => tr("Feature request"),
        NotificationReason::AgentSessionFinished => tr("Agent finished"),
        _ => tr("Activity"),
    }
}

/// Localized label for `SubjectState`.
pub fn subject_state_label(state: SubjectState) -> &'static str {
    match state {
        SubjectState::Open => trc("subject-state", "Open"),
        SubjectState::Reopened => tr("Reopened"),
        SubjectState::Closed => tr("Closed"),
        SubjectState::Completed => tr("Completed"),
        SubjectState::Duplicate => tr("Duplicate"),
        SubjectState::NotPlanned => tr("Not Planned"),
        SubjectState::Resolved => tr("Resolved"),
        SubjectState::Merged => tr("Merged"),
        SubjectState::Draft => tr("Draft"),
        SubjectState::MergeQueue => tr("Merge Queue"),
        SubjectState::Answered => tr("Answered"),
        SubjectState::Outdated => tr("Outdated"),
        SubjectState::ActionRequired => tr("Action Required"),
        SubjectState::Cancelled => tr("Cancelled"),
        SubjectState::Failure => tr("Failed"),
        SubjectState::InProgress => tr("In Progress"),
        SubjectState::Pending => trc("subject-state", "Pending"),
        SubjectState::Queued => tr("Queued"),
        SubjectState::Requested => tr("Requested"),
        SubjectState::Skipped => tr("Skipped"),
        SubjectState::Stale => tr("Stale"),
        SubjectState::Success => tr("Passed"),
        SubjectState::TimedOut => tr("Timed Out"),
        SubjectState::Waiting => tr("Waiting"),
        _ => tr("Active"),
    }
}

/// Localized label for `SubjectType`.
pub fn subject_type_label(st: SubjectType) -> &'static str {
    match st {
        SubjectType::PullRequest => tr("Pull Request"),
        SubjectType::Issue => tr("Issue"),
        SubjectType::CheckSuite | SubjectType::WorkflowRun => tr("CI Workflow"),
        SubjectType::Discussion => tr("Discussion"),
        SubjectType::Release => tr("Release"),
        SubjectType::Commit => tr("Commit"),
        SubjectType::Alert => tr("Alert"),
        SubjectType::RepositoryVulnerabilityAlert
        | SubjectType::RepositoryDependabotAlertsThread
        | SubjectType::RepositoryAdvisory => tr("Security"),
        SubjectType::FeedEntry => tr("Feed Entry"),
        SubjectType::Message => tr("Push Message"),
        SubjectType::Task => tr("Task"),
        SubjectType::ChangeList => tr("Change"),
        SubjectType::Topic => tr("Topic"),
        SubjectType::GitLabTodo => tr("To-Do"),
        _ => tr("Notification"),
    }
}

/// Localized label for `DoneSemantics`.
pub fn done_action_label(semantics: DoneSemantics) -> Option<&'static str> {
    match semantics {
        DoneSemantics::ArchiveInbox => Some(tr("Done")),
        DoneSemantics::LocalDismiss => Some(tr("Dismiss")),
        DoneSemantics::DeleteRemote => Some(tr("Delete")),
        _ => None,
    }
}

/// Localized tooltip for `ReadStateOwnership`.
pub fn mark_read_tooltip(ownership: ReadStateOwnership) -> &'static str {
    match ownership {
        ReadStateOwnership::LocalWatermark => {
            tr("Mark as Read (tracked locally; resurfaces on remote updates)")
        }
        _ => tr("Mark as Read"),
    }
}

/// Localized label for `ReviewDecision`.
pub fn review_decision_label(decision: ReviewDecision) -> &'static str {
    match decision {
        ReviewDecision::Approved => tr("Approved"),
        ReviewDecision::ChangesRequested => trc("review-decision", "Changes requested"),
        ReviewDecision::ReviewRequired => tr("Review required"),
        _ => tr("In review"),
    }
}

/// Localized label for `ReviewState`.
pub fn review_state_label(state: ReviewState) -> &'static str {
    match state {
        ReviewState::Approved => tr("Approved"),
        ReviewState::ChangesRequested => trc("review-state", "Changes requested"),
        ReviewState::Commented => tr("Commented"),
        ReviewState::Dismissed => tr("Dismissed"),
        ReviewState::Pending => trc("review-state", "Pending"),
        _ => tr("Reviewed"),
    }
}

/// Localized label for `CheckStatus`.
pub fn check_status_label(status: CheckStatus) -> &'static str {
    match status {
        CheckStatus::Success => tr("All checks passed"),
        CheckStatus::Failure => tr("Checks failing"),
        CheckStatus::Pending => tr("Checks running"),
        _ => tr("Checks"),
    }
}

/// Localized label for an `AuthMethod`.
pub fn auth_method_label(method: AuthMethod) -> &'static str {
    match method {
        AuthMethod::OAuthDeviceFlow => tr("OAuth"),
        AuthMethod::CustomOAuthApp => tr("Custom OAuth"),
        AuthMethod::GitHubCli => "gh CLI",
        AuthMethod::PersonalAccessToken => trc("auth-method", "Token"),
        AuthMethod::None => tr("Public"),
        _ => trc("auth-method", "Token"),
    }
}

/// Localized display label for a `ForgeKind`, translating generic descriptors while preserving
/// brand names.
pub fn forge_label(forge: &ForgeKind) -> &str {
    match forge {
        ForgeKind::Feed => tr("Atom / RSS Feed"),
        _ => forge.display_name(),
    }
}

/// Localized display label for known adapter `issue_fields` keys, preserving custom forge field
/// names verbatim.
pub fn issue_field_label(name: &str) -> &str {
    match name.trim() {
        "Priority" => tr("Priority"),
        "Level" => tr("Level"),
        "Events" => tr("Events"),
        "Users" => tr("Users"),
        "Summary" => tr("Summary"),
        "Culprit" => tr("Culprit"),
        "Channel" => tr("Channel"),
        "Category" => tr("Category"),
        "Message" => tr("Message"),
        other => other,
    }
}

/// Localized display label for a `PlatformKind`, translating generic deployment descriptors.
pub fn platform_label(platform: &PlatformKind) -> &str {
    match platform {
        PlatformKind::GitHubEnterpriseCloudDataResidency => {
            tr("GitHub Enterprise Cloud with Data Residency")
        }
        PlatformKind::GitHubEnterpriseServer => tr("GitHub Enterprise Server"),
        PlatformKind::GitLabSelfManaged => tr("GitLab Self-Managed"),
        PlatformKind::GiteeEnterprise => tr("Gitee Enterprise"),
        PlatformKind::Gerrit => tr("Gerrit Code Review"),
        PlatformKind::SentrySelfHosted => tr("Sentry Self-Hosted"),
        PlatformKind::NtfySelfHosted => tr("ntfy Self-Hosted"),
        PlatformKind::Feed => tr("Atom / RSS Feed"),
        _ => platform.display_name(),
    }
}

/// Localize non-repository group header titles (`Date`, `Urgency`, `SourceCategory`) according to
/// the active language.
pub fn group_header_title(
    group_by: GroupBy,
    key: &str,
    raw_title: &str,
    source_category: Option<SourceCategory>,
    now: DateTime<Utc>,
) -> String {
    match group_by {
        GroupBy::Date => format_date_group_title(raw_title, now),
        GroupBy::Urgency => match key {
            "urgency:urgent" => urgency_label(Urgency::Urgent).to_string(),
            "urgency:high" => urgency_label(Urgency::High).to_string(),
            "urgency:normal" => urgency_label(Urgency::Normal).to_string(),
            "urgency:low" => urgency_label(Urgency::Low).to_string(),
            _ => raw_title.to_string(),
        },
        GroupBy::SourceCategory => {
            if let Some(cat) = source_category {
                source_category_label(cat).to_string()
            } else {
                raw_title.to_string()
            }
        }
        _ => raw_title.to_string(),
    }
}

fn month_short(month: u32) -> &'static str {
    match month {
        1 => trc("month-short", "Jan"),
        2 => trc("month-short", "Feb"),
        3 => trc("month-short", "Mar"),
        4 => trc("month-short", "Apr"),
        5 => trc("month-short", "May"),
        6 => trc("month-short", "Jun"),
        7 => trc("month-short", "Jul"),
        8 => trc("month-short", "Aug"),
        9 => trc("month-short", "Sep"),
        10 => trc("month-short", "Oct"),
        11 => trc("month-short", "Nov"),
        12 => trc("month-short", "Dec"),
        _ => trc("month-short", "Jan"),
    }
}

fn format_month_day_date(date: NaiveDate) -> String {
    let day = date.day().to_string();
    tr_fmt(
        trc("date-format", "{month} {day}"),
        &[("month", month_short(date.month())), ("day", &day)],
    )
}

fn format_full_date(date: NaiveDate) -> String {
    let day = date.day().to_string();
    let year = date.year().to_string();
    tr_fmt(
        trc("date-format", "{month} {day}, {year}"),
        &[
            ("month", month_short(date.month())),
            ("day", &day),
            ("year", &year),
        ],
    )
}

fn format_date_group_title(raw_day: &str, now: DateTime<Utc>) -> String {
    let Ok(date) = NaiveDate::parse_from_str(raw_day.trim(), "%Y-%m-%d") else {
        return raw_day.to_string();
    };
    let today = now.date_naive();
    if date == today {
        return tr("Today").to_string();
    }
    if today.pred_opt() == Some(date) {
        return tr("Yesterday").to_string();
    }
    if date.year() == today.year() {
        format_month_day_date(date)
    } else {
        format_full_date(date)
    }
}

/// Human-friendly relative timestamp for detail headers (e.g., `12m`, `3h`, `2d`, `12分钟前`, `5月4日`).
pub fn format_relative_time(ts: DateTime<Utc>, now: DateTime<Utc>) -> String {
    let secs = (now - ts).num_seconds();
    if secs < 60 {
        return tr("just now").to_string();
    }
    let mins = (secs / 60) as u64;
    if mins < 60 {
        let n_str = mins.to_string();
        return tr_fmt(
            trnc("relative-time", "{n}m", "{n}m", mins),
            &[("n", &n_str)],
        );
    }
    let hours = mins / 60;
    if hours < 24 {
        let n_str = hours.to_string();
        return tr_fmt(
            trnc("relative-time", "{n}h", "{n}h", hours),
            &[("n", &n_str)],
        );
    }
    let days = hours / 24;
    if days < 14 {
        let n_str = days.to_string();
        return tr_fmt(
            trnc("relative-time", "{n}d", "{n}d", days),
            &[("n", &n_str)],
        );
    }
    format_month_day_date(ts.date_naive())
}

/// Compact relative timestamp for narrow inbox rows (e.g., `14m`, `12h`, `2d`, `14分`, `12时`, `2天`).
pub fn format_compact_relative_time(ts: DateTime<Utc>, now: DateTime<Utc>) -> String {
    let secs = (now - ts).num_seconds();
    if secs < 60 {
        return tr("just now").to_string();
    }
    let mins = (secs / 60) as u64;
    if mins < 60 {
        let n_str = mins.to_string();
        return tr_fmt(trnc("compact-time", "{n}m", "{n}m", mins), &[("n", &n_str)]);
    }
    let hours = mins / 60;
    if hours < 24 {
        let n_str = hours.to_string();
        return tr_fmt(
            trnc("compact-time", "{n}h", "{n}h", hours),
            &[("n", &n_str)],
        );
    }
    let days = hours / 24;
    if days < 14 {
        let n_str = days.to_string();
        return tr_fmt(trnc("compact-time", "{n}d", "{n}d", days), &[("n", &n_str)]);
    }
    format_month_day_date(ts.date_naive())
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;
    use chrono::{Duration, TimeZone};

    static LANG_TEST_LOCK: Mutex<()> = Mutex::new(());

    const POT_TEMPLATE: &str = include_str!("../po/forgecue-gnome.pot");

    #[derive(Debug)]
    struct PotEntry {
        context: Option<String>,
        msgid: String,
        plural: Option<String>,
    }

    fn unescape_po_quoted(line: &str) -> String {
        let trimmed = line.trim();
        let inner = trimmed
            .strip_prefix('"')
            .and_then(|s| s.strip_suffix('"'))
            .expect("PO quoted literal");
        let mut out = String::with_capacity(inner.len());
        let mut chars = inner.chars();
        while let Some(ch) = chars.next() {
            if ch == '\\' {
                match chars.next() {
                    Some('n') => out.push('\n'),
                    Some('t') => out.push('\t'),
                    Some('r') => out.push('\r'),
                    Some('"') => out.push('"'),
                    Some('\\') => out.push('\\'),
                    Some(other) => {
                        out.push('\\');
                        out.push(other);
                    }
                    None => out.push('\\'),
                }
            } else {
                out.push(ch);
            }
        }
        out
    }

    fn parse_pot_entries(pot: &str) -> Vec<PotEntry> {
        let mut entries = Vec::new();
        let mut ctx: Option<String> = None;
        let mut msgid: Option<String> = None;
        let mut plural: Option<String> = None;
        let mut field: Option<&str> = None;

        let flush = |entries: &mut Vec<PotEntry>,
                     ctx: &mut Option<String>,
                     msgid: &mut Option<String>,
                     plural: &mut Option<String>| {
            if let Some(id) = msgid.take()
                && !id.is_empty()
            {
                entries.push(PotEntry {
                    context: ctx.take(),
                    msgid: id,
                    plural: plural.take(),
                });
            } else {
                *ctx = None;
                *plural = None;
            }
        };

        for raw_line in pot.lines() {
            let line = raw_line.trim();
            if line.is_empty() {
                flush(&mut entries, &mut ctx, &mut msgid, &mut plural);
                field = None;
                continue;
            }
            if line.starts_with('#') {
                continue;
            }
            if let Some(rest) = line.strip_prefix("msgctxt ") {
                ctx = Some(unescape_po_quoted(rest));
                field = Some("msgctxt");
            } else if let Some(rest) = line.strip_prefix("msgid_plural ") {
                plural = Some(unescape_po_quoted(rest));
                field = Some("msgid_plural");
            } else if let Some(rest) = line.strip_prefix("msgid ") {
                msgid = Some(unescape_po_quoted(rest));
                field = Some("msgid");
            } else if line.starts_with("msgstr") {
                field = Some("msgstr");
            } else if line.starts_with('"') {
                let piece = unescape_po_quoted(line);
                match field {
                    Some("msgctxt") => {
                        if let Some(ref mut s) = ctx {
                            s.push_str(&piece);
                        }
                    }
                    Some("msgid") => {
                        if let Some(ref mut s) = msgid {
                            s.push_str(&piece);
                        }
                    }
                    Some("msgid_plural") => {
                        if let Some(ref mut s) = plural {
                            s.push_str(&piece);
                        }
                    }
                    _ => {}
                }
            }
        }
        flush(&mut entries, &mut ctx, &mut msgid, &mut plural);
        entries
    }

    fn build_synthetic_mo(big_endian: bool, pairs: &[(&[u8], &[u8])]) -> Vec<u8> {
        let put_u32 = |buf: &mut Vec<u8>, v: u32| {
            let bytes = if big_endian {
                v.to_be_bytes()
            } else {
                v.to_le_bytes()
            };
            buf.extend_from_slice(&bytes);
        };

        let n = pairs.len() as u32;
        let orig_table_off = 28_u32;
        let trans_table_off = orig_table_off + n * 8;
        let mut string_offset = trans_table_off + n * 8;

        let mut orig_meta = Vec::new();
        let mut trans_meta = Vec::new();
        let mut blob = Vec::new();

        for &(orig, _trans) in pairs {
            orig_meta.push((orig.len() as u32, string_offset));
            blob.extend_from_slice(orig);
            blob.push(0);
            string_offset += orig.len() as u32 + 1;
        }
        for &(_, trans) in pairs {
            trans_meta.push((trans.len() as u32, string_offset));
            blob.extend_from_slice(trans);
            blob.push(0);
            string_offset += trans.len() as u32 + 1;
        }

        let mut buf = Vec::new();
        put_u32(&mut buf, MO_MAGIC_LE);
        put_u32(&mut buf, 0);
        put_u32(&mut buf, n);
        put_u32(&mut buf, orig_table_off);
        put_u32(&mut buf, trans_table_off);
        put_u32(&mut buf, 0);
        put_u32(&mut buf, 0);
        for (len, off) in orig_meta {
            put_u32(&mut buf, len);
            put_u32(&mut buf, off);
        }
        for (len, off) in trans_meta {
            put_u32(&mut buf, len);
            put_u32(&mut buf, off);
        }
        buf.extend_from_slice(&blob);
        buf
    }

    #[test]
    fn mo_parser_supports_le_and_be_and_rejects_corrupt_inputs() {
        let pairs: &[(&[u8], &[u8])] = &[
            (b"", b"Content-Type: text/plain; charset=UTF-8\n"),
            (b"Hello", "Hallo".as_bytes()),
            (b"ctx\x04Open", "Ge\u{00f6}ffnet".as_bytes()),
            (
                b"{n} item\x00{n} items",
                "{n} Element\x00{n} Elemente".as_bytes(),
            ),
        ];

        for big_endian in [false, true] {
            let bytes = build_synthetic_mo(big_endian, pairs);
            let cat = MoCatalog::parse(&bytes).expect("valid synthetic .mo");
            assert!(cat.header().contains("charset=UTF-8"));
            assert_eq!(cat.len(), 3);
            assert_eq!(cat.lookup_static(None, "Hello", None, 0), Some("Hallo"));
            assert_eq!(
                cat.lookup_static(Some("ctx"), "Open", None, 0),
                Some("Ge\u{00f6}ffnet")
            );
            assert_eq!(
                cat.lookup_static(None, "{n} item", Some("{n} items"), 0),
                Some("{n} Element")
            );
            assert_eq!(
                cat.lookup_static(None, "{n} item", Some("{n} items"), 1),
                Some("{n} Elemente")
            );
        }

        assert_eq!(MoCatalog::parse(&[]), Err(MoParseError::Truncated));
        assert_eq!(
            MoCatalog::parse(&[0u8; 20]),
            Err(MoParseError::InvalidMagic(0))
        );
    }

    #[test]
    fn all_eleven_embedded_mo_catalogs_parse_and_cover_every_pot_entry() {
        let pot_entries = parse_pot_entries(POT_TEMPLATE);
        assert!(
            pot_entries.len() >= 300,
            "expected comprehensive POT catalog, found {}",
            pot_entries.len()
        );

        let non_en: Vec<Language> = Language::ALL
            .iter()
            .copied()
            .filter(|&lang| lang != Language::En)
            .collect();
        assert_eq!(non_en.len(), 11);

        for lang in non_en {
            let bytes = embedded::embedded_mo_bytes(lang).unwrap_or_else(|| {
                panic!("missing embedded .mo catalog for {}", lang.posix_locale())
            });
            let cat = MoCatalog::parse(bytes).unwrap_or_else(|err| {
                panic!(
                    "failed to parse embedded .mo for {}: {err}",
                    lang.posix_locale()
                )
            });
            assert!(
                cat.header().contains("charset=UTF-8"),
                "{} .mo header must specify UTF-8",
                lang.posix_locale()
            );
            assert!(
                cat.header().contains("Plural-Forms:"),
                "{} .mo header must declare Plural-Forms",
                lang.posix_locale()
            );

            let expected_plurals = plural_count(lang);
            for entry in &pot_entries {
                let forms = cat
                    .lookup_forms_dyn(
                        entry.context.as_deref(),
                        &entry.msgid,
                        entry.plural.as_deref(),
                    )
                    .unwrap_or_else(|| {
                        panic!(
                            "missing translation in {} for ctx={:?} msgid={:?} plural={:?}",
                            lang.posix_locale(),
                            entry.context,
                            entry.msgid,
                            entry.plural
                        )
                    });
                if entry.plural.is_some() {
                    assert_eq!(
                        forms.len(),
                        expected_plurals,
                        "{} expected {} plural forms for msgid={:?}, found {}",
                        lang.posix_locale(),
                        expected_plurals,
                        entry.msgid,
                        forms.len()
                    );
                }
                for (i, form) in forms.iter().enumerate() {
                    assert!(
                        !form.trim().is_empty(),
                        "{} has empty msgstr[{i}] for ctx={:?} msgid={:?}",
                        lang.posix_locale(),
                        entry.context,
                        entry.msgid
                    );
                }
            }
        }
    }

    #[test]
    fn slavic_plural_forms_for_russian_and_polish_are_exact() {
        // Russian: 1, 21 -> one (0); 2, 22 -> few (1); 5, 11, 12 -> many (2).
        assert_eq!(plural_index(Language::Ru, 1), 0);
        assert_eq!(plural_index(Language::Ru, 2), 1);
        assert_eq!(plural_index(Language::Ru, 5), 2);
        assert_eq!(plural_index(Language::Ru, 11), 2);
        assert_eq!(plural_index(Language::Ru, 21), 0);

        let ru_1 = trn_for(Language::Ru, "{n} comment", "{n} comments", 1);
        let ru_2 = trn_for(Language::Ru, "{n} comment", "{n} comments", 2);
        let ru_5 = trn_for(Language::Ru, "{n} comment", "{n} comments", 5);
        let ru_21 = trn_for(Language::Ru, "{n} comment", "{n} comments", 21);
        assert_ne!(ru_1, ru_2);
        assert_ne!(ru_2, ru_5);
        assert_ne!(ru_1, ru_5);
        assert_eq!(ru_1, ru_21);

        // Polish: 1 -> one (0); 2, 22 -> few (1); 5, 12, 21 -> many (2).
        assert_eq!(plural_index(Language::Pl, 1), 0);
        assert_eq!(plural_index(Language::Pl, 2), 1);
        assert_eq!(plural_index(Language::Pl, 5), 2);
        assert_eq!(plural_index(Language::Pl, 21), 2);
        assert_eq!(plural_index(Language::Pl, 22), 1);

        let pl_1 = trn_for(Language::Pl, "{n} comment", "{n} comments", 1);
        let pl_2 = trn_for(Language::Pl, "{n} comment", "{n} comments", 2);
        let pl_5 = trn_for(Language::Pl, "{n} comment", "{n} comments", 5);
        let pl_21 = trn_for(Language::Pl, "{n} comment", "{n} comments", 21);
        assert_ne!(pl_1, pl_2);
        assert_ne!(pl_2, pl_5);
        assert_ne!(pl_1, pl_5);
        assert_eq!(pl_5, pl_21);
    }

    #[test]
    fn tr_fmt_substitutes_in_single_pass_without_reexpanding_values() {
        let rendered = tr_fmt(
            "Connected {account} ({version})",
            &[("account", "{version}"), ("version", "v1.0")],
        );
        assert_eq!(rendered, "Connected {version} (v1.0)");
    }

    #[test]
    fn language_switch_and_relative_time_formatting() {
        let _guard = LANG_TEST_LOCK.lock().expect("lock test language mutex");
        let now = Utc
            .with_ymd_and_hms(2026, 6, 20, 12, 0, 0)
            .single()
            .expect("valid timestamp");
        let older = Utc
            .with_ymd_and_hms(2026, 5, 4, 8, 0, 0)
            .single()
            .expect("valid older timestamp");
        let prev_year = "2025-05-04";

        set_language(Some(Language::En));
        assert_eq!(smart_view_label(InboxCategory::Reviews), "Reviews");
        assert_eq!(
            format_relative_time(now - Duration::minutes(12), now),
            "12m"
        );
        assert_eq!(format_relative_time(now - Duration::hours(3), now), "3h");
        assert_eq!(format_relative_time(older, now), "May 4");
        assert_eq!(
            format_compact_relative_time(now - Duration::minutes(14), now),
            "14m"
        );
        assert_eq!(format_compact_relative_time(older, now), "May 4");
        assert_eq!(
            group_header_title(GroupBy::Date, "date:2025-05-04", prev_year, None, now),
            "May 4, 2025"
        );

        set_language(Some(Language::ZhHans));
        assert_eq!(smart_view_label(InboxCategory::Reviews), "评审");
        assert_eq!(
            format_relative_time(now - Duration::minutes(12), now),
            "12分钟前"
        );
        assert_eq!(
            format_relative_time(now - Duration::hours(3), now),
            "3小时前"
        );
        assert_eq!(format_relative_time(now - Duration::days(2), now), "2天前");
        assert_eq!(format_relative_time(older, now), "5月4日");
        assert_eq!(
            format_compact_relative_time(now - Duration::seconds(10), now),
            "刚刚"
        );
        assert_eq!(
            format_compact_relative_time(now - Duration::minutes(14), now),
            "14分"
        );
        assert_eq!(
            format_compact_relative_time(now - Duration::hours(12), now),
            "12时"
        );
        assert_eq!(
            format_compact_relative_time(now - Duration::days(2), now),
            "2天"
        );
        assert_eq!(format_compact_relative_time(older, now), "5月4日");
        assert_eq!(
            group_header_title(GroupBy::Date, "date:2025-05-04", prev_year, None, now),
            "2025年5月4日"
        );

        // Verify relative time and date headers format cleanly across additional locales.
        for lang in [
            Language::ZhHant,
            Language::Ja,
            Language::De,
            Language::Ru,
            Language::Pl,
        ] {
            set_language(Some(lang));
            let rel_min = format_relative_time(now - Duration::minutes(12), now);
            let rel_day = format_relative_time(now - Duration::days(2), now);
            let compact_hr = format_compact_relative_time(now - Duration::hours(3), now);
            let today_hdr =
                group_header_title(GroupBy::Date, "date:2026-06-20", "2026-06-20", None, now);
            let older_hdr =
                group_header_title(GroupBy::Date, "date:2026-05-04", "2026-05-04", None, now);
            let prev_hdr =
                group_header_title(GroupBy::Date, "date:2025-05-04", prev_year, None, now);

            assert!(rel_min.contains("12"), "{lang:?} rel_min={rel_min}");
            assert!(rel_day.contains('2'), "{lang:?} rel_day={rel_day}");
            assert!(compact_hr.contains('3'), "{lang:?} compact_hr={compact_hr}");
            assert_ne!(today_hdr, "Today", "{lang:?} should localize Today");
            assert!(older_hdr.contains('4'), "{lang:?} older_hdr={older_hdr}");
            assert!(prev_hdr.contains("2025"), "{lang:?} prev_hdr={prev_hdr}");
            assert!(
                !rel_min.contains('{')
                    && !rel_day.contains('{')
                    && !older_hdr.contains('{')
                    && !prev_hdr.contains('{'),
                "{lang:?} left unresolved placeholder"
            );
        }

        set_language(Some(Language::En));
    }

    #[test]
    fn group_headers_and_descriptors_localize_cleanly() {
        let _guard = LANG_TEST_LOCK.lock().expect("lock test language mutex");
        let now = Utc
            .with_ymd_and_hms(2026, 6, 20, 12, 0, 0)
            .single()
            .expect("valid timestamp");

        set_language(Some(Language::ZhHans));
        assert_eq!(
            group_header_title(GroupBy::Date, "date:2026-06-20", "2026-06-20", None, now),
            "今天"
        );
        assert_eq!(
            group_header_title(GroupBy::Date, "date:2026-06-19", "2026-06-19", None, now),
            "昨天"
        );
        assert_eq!(
            group_header_title(GroupBy::Date, "date:2026-05-04", "2026-05-04", None, now),
            "5月4日"
        );
        assert_eq!(
            group_header_title(GroupBy::Urgency, "urgency:urgent", "Urgent", None, now),
            "紧急"
        );
        assert_eq!(
            group_header_title(
                GroupBy::SourceCategory,
                "category:git_forge",
                "Git Forges",
                Some(SourceCategory::GitForge),
                now
            ),
            "代码托管平台"
        );
        assert_eq!(
            auth_method_label(AuthMethod::PersonalAccessToken),
            "访问令牌"
        );
        assert_eq!(auth_method_label(AuthMethod::None), "公开");
        assert_eq!(forge_label(&ForgeKind::Feed), "Atom / RSS 订阅源");
        assert_eq!(
            platform_label(&PlatformKind::SentrySelfHosted),
            "Sentry 自托管"
        );
        assert_eq!(platform_label(&PlatformKind::Feed), "Atom / RSS 订阅源");

        // Verify context disambiguation preserved both Simplified Chinese variants.
        assert_eq!(smart_view_label(InboxCategory::Feeds), "订阅");
        assert_eq!(source_category_label(SourceCategory::Feed), "订阅源");
        assert_eq!(group_by_label(GroupBy::Urgency), "紧急程度");
        assert_eq!(sort_order_label(SortOrder::UrgencyThenUpdated), "按紧急度");
        assert_eq!(subject_state_label(SubjectState::Open), "开启");
        assert_eq!(trc("milestone-state", "Open"), "进行中");
        assert_eq!(
            review_decision_label(ReviewDecision::ChangesRequested),
            "需要修改"
        );
        assert_eq!(
            review_state_label(ReviewState::ChangesRequested),
            "请求修改"
        );

        set_language(Some(Language::En));
        assert_eq!(
            group_header_title(GroupBy::Date, "date:2026-06-20", "2026-06-20", None, now),
            "Today"
        );
        assert_eq!(auth_method_label(AuthMethod::PersonalAccessToken), "Token");
        assert_eq!(forge_label(&ForgeKind::Feed), "Atom / RSS Feed");
    }

    #[test]
    fn posix_and_gnu_gettext_locale_precedence_is_exact() {
        // GNU gettext: LANGUAGE overrides LANG when effective POSIX locale is not C/POSIX.
        assert_eq!(
            resolve_system_language_from_env(None, None, Some("en_US.UTF-8"), Some("de:en")),
            Language::De
        );
        // Unknown first LANGUAGE tag falls through to the next supported tag in LANGUAGE.
        assert_eq!(
            resolve_system_language_from_env(None, None, Some("en_US.UTF-8"), Some("xx_YY:ja:en")),
            Language::Ja
        );
        // POSIX C / POSIX locale disables LANGUAGE and forces English.
        assert_eq!(
            resolve_system_language_from_env(Some("C"), None, Some("zh_CN.UTF-8"), None),
            Language::En
        );
        assert_eq!(
            resolve_system_language_from_env(
                Some("C.UTF-8"),
                None,
                Some("zh_CN.UTF-8"),
                Some("de")
            ),
            Language::En
        );
        assert_eq!(
            resolve_system_language_from_env(None, Some("POSIX"), Some("de_DE.UTF-8"), Some("fr")),
            Language::En
        );
        // Empty LC_ALL falls through to LC_MESSAGES ahead of LANG.
        assert_eq!(
            resolve_system_language_from_env(
                Some(""),
                Some("zh_CN.UTF-8"),
                Some("en_US.UTF-8"),
                None
            ),
            Language::ZhHans
        );
        // C inside LANGUAGE stops fallback to subsequent entries.
        assert_eq!(
            resolve_system_language_from_env(None, None, Some("de_DE.UTF-8"), Some("C:fr")),
            Language::En
        );
    }

    #[test]
    fn issue_field_labels_localize_known_keys_and_preserve_custom_names() {
        let _guard = LANG_TEST_LOCK.lock().expect("lock test language mutex");
        set_language(Some(Language::ZhHans));
        assert_eq!(issue_field_label("Priority"), "优先级");
        assert_eq!(issue_field_label("Level"), "级别");
        assert_eq!(issue_field_label("Events"), "事件数");
        assert_eq!(issue_field_label("Users"), "影响用户");
        assert_eq!(issue_field_label("Summary"), "摘要");
        assert_eq!(issue_field_label("Culprit"), "故障位置");
        assert_eq!(issue_field_label("Channel"), "频道");
        assert_eq!(issue_field_label("Category"), "分类");
        assert_eq!(issue_field_label("Message"), "消息");
        assert_eq!(
            issue_field_label("Custom Squad Field"),
            "Custom Squad Field"
        );

        set_language(Some(Language::De));
        assert_eq!(issue_field_label("Priority"), "Priorität");
        assert_eq!(issue_field_label("Culprit"), "Auslöser");

        set_language(Some(Language::En));
        assert_eq!(issue_field_label("Priority"), "Priority");
    }

    #[test]
    fn done_semantics_labels_match_contract() {
        let _guard = LANG_TEST_LOCK.lock().expect("lock test language mutex");
        set_language(Some(Language::En));
        assert_eq!(done_action_label(DoneSemantics::ArchiveInbox), Some("Done"));
        assert_eq!(
            done_action_label(DoneSemantics::LocalDismiss),
            Some("Dismiss")
        );
        assert_eq!(
            done_action_label(DoneSemantics::DeleteRemote),
            Some("Delete")
        );
        assert_eq!(done_action_label(DoneSemantics::None), None);
    }
}
