//! Native GNU gettext (`.po` / `.mo`) localization engine for `forgecue-gnome`.
//!
//! Strictly enforces `#![forbid(unsafe_code)]`, zero `.unwrap()`, and zero external dependencies:
//! - Parses compiled GNU `.mo` catalogs via `mo_parser` (little-endian and big-endian).
//! - Delegates exact CLDR plural category selection to `forgecue::Language::plural_category(...)`.
//! - Checks runtime XDG/FHS locale directories first and falls back to `.mo` catalogs compiled
//!   dynamically by `build.rs` from `po/LINGUAS` and keyed by `Language::posix_locale()`.
//! - Caches parsed catalogs in a `Language::ALL`-sized `OnceLock` table so `tr`, `trc`, `trn`,
//!   and `trnc` return `&'static str` with zero per-call heap allocations.

mod domain_labels;
mod formatters;
mod mo_parser;

use std::fs;
use std::path::PathBuf;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU8, Ordering};

use forgecue::{Language, PluralCategory};

use self::mo_parser::MoCatalog;

pub(crate) use self::domain_labels::{
    auth_method_label, check_status_label, done_action_label, error_description, forge_label,
    group_by_label, issue_field_label, mark_read_tooltip, open_preference_label, platform_label,
    reason_label, review_decision_label, review_state_label, smart_view_label, sort_order_label,
    source_category_label, subject_state_label, subject_type_label, theme_label, urgency_label,
};
pub(crate) use self::formatters::{
    format_compact_relative_time, format_relative_time, group_header_title,
};

mod embedded {
    include!(concat!(env!("OUT_DIR"), "/embedded_catalogs.rs"));
}

const DOMAIN: &str = "forgecue-gnome";

const UNSET_LANG: u8 = u8::MAX;
static ACTIVE_LANGUAGE: AtomicU8 = AtomicU8::new(UNSET_LANG);

static CATALOGS: [OnceLock<Option<MoCatalog>>; Language::ALL.len()] =
    [const { OnceLock::new() }; Language::ALL.len()];

#[cfg(test)]
pub(super) static LANG_TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn lang_to_u8(lang: Language) -> u8 {
    Language::ALL
        .iter()
        .position(|&candidate| candidate == lang)
        .unwrap_or(0) as u8
}

fn u8_to_lang(val: u8) -> Language {
    Language::ALL
        .get(usize::from(val))
        .copied()
        .unwrap_or(Language::En)
}

fn catalog_slot(lang: Language) -> Option<&'static OnceLock<Option<MoCatalog>>> {
    if lang == Language::En {
        return None;
    }
    let idx = Language::ALL
        .iter()
        .position(|&candidate| candidate == lang)?;
    CATALOGS.get(idx)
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
    let posix = lang.posix_locale();
    for candidate in runtime_mo_candidate_paths(posix) {
        if let Ok(bytes) = fs::read(&candidate)
            && let Ok(catalog) = MoCatalog::parse(&bytes)
        {
            return Some(catalog);
        }
    }

    embedded::embedded_mo_bytes(posix).and_then(|bytes| MoCatalog::parse(bytes).ok())
}

fn catalog_for(lang: Language) -> Option<&'static MoCatalog> {
    let slot = catalog_slot(lang)?;
    slot.get_or_init(|| load_catalog(lang)).as_ref()
}

/// Evaluate the GNU gettext `.mo` plural form index for `lang` and quantity `n`
/// using Core's authoritative `forgecue::Language::plural_category(n)`.
pub(crate) const fn plural_index(lang: Language, n: u64) -> usize {
    match lang.plural_category(n) {
        PluralCategory::One => 0,
        PluralCategory::Few => 1,
        PluralCategory::Many => 2,
        PluralCategory::Other => match lang {
            Language::ZhHans | Language::ZhHant | Language::Ja | Language::Ko => 0,
            Language::Ru | Language::Pl => 2,
            _ => 1,
        },
    }
}

/// Expected number of plural forms declared in `Plural-Forms:` for `lang`.
#[cfg(test)]
const fn plural_count(lang: Language) -> usize {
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
pub(crate) fn detect_system_language() -> Language {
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
pub(crate) fn set_language(pref: Option<Language>) {
    let resolved = pref.unwrap_or_else(detect_system_language);
    ACTIVE_LANGUAGE.store(lang_to_u8(resolved), Ordering::Release);
}

/// Return the active resolved UI language.
pub(crate) fn current_language() -> Language {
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
pub(crate) fn tr_for(lang: Language, msgid: &'static str) -> &'static str {
    if lang == Language::En {
        return msgid;
    }
    catalog_for(lang)
        .and_then(|cat| cat.lookup_static(None, msgid, None, 0))
        .unwrap_or(msgid)
}

/// Translate `msgid` disambiguated by GNU gettext `msgctxt` for an explicit `Language`.
pub(crate) fn trc_for(lang: Language, context: &'static str, msgid: &'static str) -> &'static str {
    if lang == Language::En {
        return msgid;
    }
    catalog_for(lang)
        .and_then(|cat| cat.lookup_static(Some(context), msgid, None, 0))
        .unwrap_or(msgid)
}

/// Translate a pluralizable message (`ngettext`) for an explicit `Language`.
pub(crate) fn trn_for(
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
pub(crate) fn trnc_for(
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
pub(crate) fn tr(msgid: &'static str) -> &'static str {
    tr_for(current_language(), msgid)
}

/// Translate a context-disambiguated message (`pgettext`) in the active UI language.
pub(crate) fn trc(context: &'static str, msgid: &'static str) -> &'static str {
    trc_for(current_language(), context, msgid)
}

/// Translate a count-dependent pluralizable message (`ngettext`) in the active UI language.
pub(crate) fn trn(singular: &'static str, plural: &'static str, n: u64) -> &'static str {
    trn_for(current_language(), singular, plural, n)
}

/// Translate a context-disambiguated count-dependent message (`npgettext`) in the active language.
pub(crate) fn trnc(
    context: &'static str,
    singular: &'static str,
    plural: &'static str,
    n: u64,
) -> &'static str {
    trnc_for(current_language(), context, singular, plural, n)
}

/// Substitute `{name}` placeholders in a translated template in a single pass so substituted
/// values containing braces are never re-expanded.
pub(crate) fn tr_fmt(template: &str, args: &[(&str, &str)]) -> String {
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

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used)]

    use super::*;

    const POT_TEMPLATE: &str = include_str!("../../po/forgecue-gnome.pot");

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
                    Some('\\') | None => out.push('\\'),
                    Some(other) => {
                        out.push('\\');
                        out.push(other);
                    }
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
            let posix = lang.posix_locale();
            let bytes = embedded::embedded_mo_bytes(posix)
                .unwrap_or_else(|| panic!("missing embedded .mo catalog for {posix}"));
            let cat = MoCatalog::parse(bytes)
                .unwrap_or_else(|err| panic!("failed to parse embedded .mo for {posix}: {err}"));
            assert!(
                cat.header().contains("charset=UTF-8"),
                "{posix} .mo header must specify UTF-8"
            );
            assert!(
                cat.header().contains("Plural-Forms:"),
                "{posix} .mo header must declare Plural-Forms"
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
                            "missing translation in {posix} for ctx={:?} msgid={:?} plural={:?}",
                            entry.context, entry.msgid, entry.plural
                        )
                    });
                if entry.plural.is_some() {
                    assert_eq!(
                        forms.len(),
                        expected_plurals,
                        "{posix} expected {expected_plurals} plural forms for msgid={:?}, found {}",
                        entry.msgid,
                        forms.len()
                    );
                }
                for (i, form) in forms.iter().enumerate() {
                    assert!(
                        !form.trim().is_empty(),
                        "{posix} has empty msgstr[{i}] for ctx={:?} msgid={:?}",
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

        let ru_one = trn_for(Language::Ru, "{n} comment", "{n} comments", 1);
        let ru_few = trn_for(Language::Ru, "{n} comment", "{n} comments", 2);
        let ru_many = trn_for(Language::Ru, "{n} comment", "{n} comments", 5);
        let ru_twenty_one = trn_for(Language::Ru, "{n} comment", "{n} comments", 21);
        assert_ne!(ru_one, ru_few);
        assert_ne!(ru_few, ru_many);
        assert_ne!(ru_one, ru_many);
        assert_eq!(ru_one, ru_twenty_one);

        // Polish: 1 -> one (0); 2, 22 -> few (1); 5, 12, 21 -> many (2).
        assert_eq!(plural_index(Language::Pl, 1), 0);
        assert_eq!(plural_index(Language::Pl, 2), 1);
        assert_eq!(plural_index(Language::Pl, 5), 2);
        assert_eq!(plural_index(Language::Pl, 21), 2);
        assert_eq!(plural_index(Language::Pl, 22), 1);

        let pl_one = trn_for(Language::Pl, "{n} comment", "{n} comments", 1);
        let pl_few = trn_for(Language::Pl, "{n} comment", "{n} comments", 2);
        let pl_many = trn_for(Language::Pl, "{n} comment", "{n} comments", 5);
        let pl_twenty_one = trn_for(Language::Pl, "{n} comment", "{n} comments", 21);
        assert_ne!(pl_one, pl_few);
        assert_ne!(pl_few, pl_many);
        assert_ne!(pl_one, pl_many);
        assert_eq!(pl_many, pl_twenty_one);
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
    fn posix_and_gnu_gettext_locale_precedence_is_exact() {
        assert_eq!(
            resolve_system_language_from_env(None, None, Some("en_US.UTF-8"), Some("de:en")),
            Language::De
        );
        assert_eq!(
            resolve_system_language_from_env(None, None, Some("en_US.UTF-8"), Some("xx_YY:ja:en")),
            Language::Ja
        );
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
        assert_eq!(
            resolve_system_language_from_env(
                Some(""),
                Some("zh_CN.UTF-8"),
                Some("en_US.UTF-8"),
                None
            ),
            Language::ZhHans
        );
        assert_eq!(
            resolve_system_language_from_env(None, None, Some("de_DE.UTF-8"), Some("C:fr")),
            Language::En
        );
    }
}
