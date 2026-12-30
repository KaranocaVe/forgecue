//! Native localization parity validation across macOS (`.xcstrings`), Windows (`.resw`),
//! Linux GNOME (`.po`), and Linux KDE (`.po`) driven directly by `forgecue_models::Language::ALL`.

use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use forgecue_models::Language;
use regex::Regex;
use serde_json::Value;
use tempfile::TempDir;

use crate::xml_util::parse_xml;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct PoKey {
    pub msgctxt: Option<String>,
    pub msgid: String,
    pub msgid_plural: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PoEntry {
    pub msgstrs: BTreeMap<usize, String>,
    pub fuzzy: bool,
}

pub(crate) fn run(root: &Path) -> Result<(), String> {
    let descriptors = Language::descriptors();
    if Language::ALL.len() != 12 || descriptors.len() != 12 {
        return Err(format!(
            "expected 12 canonical languages in Language::ALL, found {}",
            Language::ALL.len()
        ));
    }

    let expected_codes: Vec<&'static str> = descriptors.iter().map(|d| d.code).collect();
    let expected_posix_non_en: Vec<&'static str> = descriptors
        .iter()
        .filter(|d| d.code != "en")
        .map(|d| d.posix_locale)
        .collect();
    let expected_win_tags: Vec<&'static str> = descriptors.iter().map(|d| d.windows_tag).collect();

    let macos_count = check_macos(root, &expected_codes)?;
    let windows_count = check_windows(root, &expected_win_tags)?;

    let has_msgfmt = command_available("msgfmt");
    if !has_msgfmt && is_ci() {
        return Err("msgfmt is required in CI for GNU gettext PO verification".to_string());
    }

    let gnome_count = check_gnome(root, &expected_posix_non_en, has_msgfmt)?;
    let kde_count = check_kde(root, &expected_posix_non_en, has_msgfmt)?;
    check_domain_error_glossary(root)?;

    let msgfmt_note = if has_msgfmt {
        "msgfmt --check --strict verified"
    } else {
        "msgfmt not installed (skipped binary check)"
    };
    println!(
        "==> Localization governance passed ({} languages: {}; macOS={macos_count}, Windows={windows_count}, GNOME={gnome_count}, KDE={kde_count}; {msgfmt_note})",
        expected_codes.len(),
        expected_codes.join(", ")
    );
    Ok(())
}

fn check_macos(root: &Path, expected_codes: &[&str]) -> Result<usize, String> {
    let xcstrings_path =
        root.join("apps/macos/Sources/ForgeCueAppCore/Resources/Localizable.xcstrings");
    let raw = fs::read_to_string(&xcstrings_path)
        .map_err(|err| format!("failed to read {}: {err}", xcstrings_path.display()))?;
    let xc: Value = serde_json::from_str(&raw)
        .map_err(|err| format!("invalid JSON in {}: {err}", xcstrings_path.display()))?;
    let xc_strings = xc
        .get("strings")
        .and_then(Value::as_object)
        .filter(|map| !map.is_empty())
        .ok_or_else(|| "macOS Localizable.xcstrings has no strings".to_string())?;

    let printf_re = Regex::new(r"%(?:(\d+)\$)?(?:ll|l)?([@dufx])|%%")
        .map_err(|err| format!("regex error: {err}"))?;

    for (key, entry) in xc_strings {
        let locs = entry
            .get("localizations")
            .and_then(Value::as_object)
            .ok_or_else(|| format!("macOS key {key:?} missing 'localizations'"))?;
        let en_loc = locs
            .get("en")
            .and_then(Value::as_object)
            .ok_or_else(|| format!("macOS key {key:?} missing 'en'"))?;
        let en_has_subs = en_loc
            .get("substitutions")
            .and_then(Value::as_object)
            .is_some();
        let en_su = en_loc
            .get("stringUnit")
            .and_then(Value::as_object)
            .and_then(|su| su.get("value"))
            .and_then(Value::as_str);
        let en_sig = if en_has_subs {
            None
        } else {
            en_su.map(|val| printf_signature(&printf_re, val))
        };

        for code in expected_codes {
            let loc = locs
                .get(*code)
                .and_then(Value::as_object)
                .ok_or_else(|| format!("macOS key {key:?} missing language {code:?}"))?;
            let texts = collect_xc_texts(loc);
            if texts.is_empty() || texts.iter().any(|t| t.trim().is_empty()) {
                return Err(format!(
                    "macOS key {key:?} has empty translation in {code:?}"
                ));
            }
            let loc_has_subs = loc
                .get("substitutions")
                .and_then(Value::as_object)
                .is_some();
            if let Some(ref expected_sig) = en_sig
                && !loc_has_subs
            {
                for text in &texts {
                    if printf_signature(&printf_re, text) != *expected_sig {
                        return Err(format!(
                            "macOS printf specifier mismatch on {key:?} ({code}): {text:?} vs en {:?}",
                            en_su.unwrap_or_default()
                        ));
                    }
                }
            }
            if let Some(pl) = loc
                .get("variations")
                .and_then(Value::as_object)
                .and_then(|v| v.get("plural"))
                .and_then(Value::as_object)
                && matches!(*code, "ru" | "pl")
            {
                let missing: Vec<&str> = ["one", "few", "many", "other"]
                    .into_iter()
                    .filter(|form| !pl.contains_key(*form))
                    .collect();
                if !missing.is_empty() {
                    return Err(format!(
                        "macOS Slavic plural {key:?} ({code}) missing forms {missing:?}"
                    ));
                }
            }
        }
    }

    let macos_just_path = root.join("just/macos.just");
    let macos_just = fs::read_to_string(&macos_just_path)
        .map_err(|err| format!("failed to read {}: {err}", macos_just_path.display()))?;
    for code in expected_codes {
        let needle = format!("<string>{code}</string>");
        if !macos_just.contains(&needle) {
            return Err(format!(
                "just/macos.just CFBundleLocalizations missing {code:?}"
            ));
        }
    }

    Ok(xc_strings.len())
}

pub(crate) fn printf_signature(printf_re: &Regex, text: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    for caps in printf_re.captures_iter(text) {
        if caps.get(0).map(|m| m.as_str()) == Some("%%") {
            continue;
        }
        if let Some(spec) = caps.get(2) {
            tokens.push(spec.as_str().to_string());
        }
    }
    tokens.sort();
    tokens
}

fn collect_xc_texts(loc: &serde_json::Map<String, Value>) -> Vec<String> {
    let mut texts = Vec::new();
    if let Some(val) = loc
        .get("stringUnit")
        .and_then(Value::as_object)
        .and_then(|su| su.get("value"))
        .and_then(Value::as_str)
    {
        texts.push(val.to_string());
    }
    if let Some(pl) = loc
        .get("variations")
        .and_then(Value::as_object)
        .and_then(|v| v.get("plural"))
        .and_then(Value::as_object)
    {
        for form_obj in pl.values() {
            if let Some(val) = form_obj
                .get("stringUnit")
                .and_then(Value::as_object)
                .and_then(|su| su.get("value"))
                .and_then(Value::as_str)
            {
                texts.push(val.to_string());
            }
        }
    }
    if let Some(subs) = loc.get("substitutions").and_then(Value::as_object) {
        for sub_obj in subs.values() {
            if let Some(pl) = sub_obj
                .get("variations")
                .and_then(Value::as_object)
                .and_then(|v| v.get("plural"))
                .and_then(Value::as_object)
            {
                for form_obj in pl.values() {
                    if let Some(val) = form_obj
                        .get("stringUnit")
                        .and_then(Value::as_object)
                        .and_then(|su| su.get("value"))
                        .and_then(Value::as_str)
                    {
                        texts.push(val.to_string());
                    }
                }
            }
        }
    }
    texts
}

fn check_windows(root: &Path, expected_win_tags: &[&str]) -> Result<usize, String> {
    let win_strings_dir = root.join("apps/windows/ForgeCue.App/Strings");
    let mut actual_dirs = Vec::new();
    let entries = fs::read_dir(&win_strings_dir)
        .map_err(|err| format!("failed to list {}: {err}", win_strings_dir.display()))?;
    for entry_res in entries {
        let entry = entry_res.map_err(|err| format!("failed to read dir entry: {err}"))?;
        if entry.path().is_dir()
            && let Some(name) = entry.file_name().to_str()
        {
            actual_dirs.push(name.to_string());
        }
    }
    actual_dirs.sort();
    let mut expected_sorted: Vec<String> =
        expected_win_tags.iter().map(|s| (*s).to_string()).collect();
    expected_sorted.sort();

    if actual_dirs != expected_sorted {
        return Err(format!(
            "Windows Strings/ folders {actual_dirs:?} != expected Core windows_tag set {expected_sorted:?}"
        ));
    }

    let win_fmt_re =
        Regex::new(r"\{(\d+)(?::[^}]*)?\}").map_err(|err| format!("regex error: {err}"))?;
    let en_resw = load_resw(&win_strings_dir.join("en-US/Resources.resw"))?;
    let en_keys: BTreeSet<&String> = en_resw.keys().collect();

    for tag in expected_win_tags {
        let cur = load_resw(&win_strings_dir.join(tag).join("Resources.resw"))?;
        let cur_keys: BTreeSet<&String> = cur.keys().collect();
        if cur_keys != en_keys {
            let missing: Vec<&&String> = en_keys.difference(&cur_keys).take(5).collect();
            let extra: Vec<&&String> = cur_keys.difference(&en_keys).take(5).collect();
            return Err(format!(
                "Windows {tag} key mismatch (missing={missing:?}, extra={extra:?})"
            ));
        }
        for (key, en_val) in &en_resw {
            let cur_val = cur
                .get(key)
                .ok_or_else(|| format!("Windows {tag} missing key {key:?}"))?;
            if windows_placeholders(&win_fmt_re, cur_val)
                != windows_placeholders(&win_fmt_re, en_val)
            {
                return Err(format!(
                    "Windows placeholder mismatch in {tag} key {key:?}: {cur_val:?} vs {en_val:?}"
                ));
            }
        }
    }

    Ok(en_resw.len())
}

pub(crate) fn windows_placeholders(win_fmt_re: &Regex, text: &str) -> Vec<String> {
    let mut placeholders: Vec<String> = win_fmt_re
        .captures_iter(text)
        .filter_map(|caps| caps.get(1).map(|m| m.as_str().to_string()))
        .collect();
    placeholders.sort();
    placeholders
}

fn load_resw(path: &Path) -> Result<BTreeMap<String, String>, String> {
    let raw = fs::read_to_string(path)
        .map_err(|err| format!("failed to read {}: {err}", path.display()))?;
    let root =
        parse_xml(&raw).map_err(|err| format!("invalid XML in {}: {err}", path.display()))?;
    let mut out = BTreeMap::new();
    for data_el in root.child_elements().filter(|el| el.name == "data") {
        let name = data_el
            .attr("name")
            .filter(|s| !s.is_empty())
            .ok_or_else(|| format!("malformed <data> entry without name in {}", path.display()))?;
        let val_el = data_el
            .find_child("value")
            .ok_or_else(|| format!("missing <value> for {name:?} in {}", path.display()))?;
        let val = val_el.text_content();
        if val.trim().is_empty() {
            return Err(format!("empty <value> for {name:?} in {}", path.display()));
        }
        if out.insert(name.to_string(), val).is_some() {
            return Err(format!("duplicate key {name:?} in {}", path.display()));
        }
    }
    Ok(out)
}

fn check_gnome(
    root: &Path,
    expected_posix_non_en: &[&str],
    has_msgfmt: bool,
) -> Result<usize, String> {
    let gnome_po_dir = root.join("apps/linux-gnome/po");
    let linguas_raw = fs::read_to_string(gnome_po_dir.join("LINGUAS"))
        .map_err(|err| format!("failed to read GNOME po/LINGUAS: {err}"))?;
    let linguas: Vec<String> = linguas_raw
        .lines()
        .map(|line| line.split('#').next().unwrap_or("").trim())
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
        .collect();
    let expected: Vec<String> = expected_posix_non_en
        .iter()
        .map(|s| (*s).to_string())
        .collect();
    if linguas != expected {
        return Err(format!(
            "GNOME po/LINGUAS {linguas:?} != expected {expected:?}"
        ));
    }

    let po_map: BTreeMap<String, PathBuf> = linguas
        .iter()
        .map(|loc| (loc.clone(), gnome_po_dir.join(format!("{loc}.po"))))
        .collect();
    let placeholder_re =
        Regex::new(r"\{[a-zA-Z0-9_]+\}").map_err(|err| format!("regex error: {err}"))?;
    verify_po_suite(
        "GNOME",
        &gnome_po_dir.join("forgecue-gnome.pot"),
        &po_map,
        expected_posix_non_en,
        &placeholder_re,
        has_msgfmt,
    )
}

fn check_kde(
    root: &Path,
    expected_posix_non_en: &[&str],
    has_msgfmt: bool,
) -> Result<usize, String> {
    let kde_po_dir = root.join("apps/linux-kde/po");
    let mut po_map = BTreeMap::new();
    let entries = fs::read_dir(&kde_po_dir)
        .map_err(|err| format!("failed to list {}: {err}", kde_po_dir.display()))?;
    for entry_res in entries {
        let entry = entry_res.map_err(|err| format!("failed to read dir entry: {err}"))?;
        if entry.path().is_dir()
            && let Some(loc) = entry.file_name().to_str()
        {
            po_map.insert(
                loc.to_string(),
                kde_po_dir.join(loc).join("forgecue-kde.po"),
            );
        }
    }
    let placeholder_re = Regex::new(r"%[1-9]").map_err(|err| format!("regex error: {err}"))?;
    verify_po_suite(
        "KDE",
        &kde_po_dir.join("forgecue-kde.pot"),
        &po_map,
        expected_posix_non_en,
        &placeholder_re,
        has_msgfmt,
    )
}

fn verify_po_suite(
    label: &str,
    pot_path: &Path,
    po_map: &BTreeMap<String, PathBuf>,
    expected_posix_non_en: &[&str],
    placeholder_re: &Regex,
    has_msgfmt: bool,
) -> Result<usize, String> {
    let pot_raw = fs::read_to_string(pot_path)
        .map_err(|err| format!("failed to read {label} POT {}: {err}", pot_path.display()))?;
    let pot = parse_po(&pot_raw)?;
    let header_key = PoKey {
        msgctxt: None,
        msgid: String::new(),
        msgid_plural: None,
    };
    let pot_keys: BTreeSet<PoKey> = pot.keys().filter(|k| **k != header_key).cloned().collect();
    if pot_keys.is_empty() {
        return Err(format!(
            "{label} POT template is empty: {}",
            pot_path.display()
        ));
    }

    let actual_locales: Vec<&str> = po_map.keys().map(String::as_str).collect();
    let mut expected_locales: Vec<&str> = expected_posix_non_en.to_vec();
    expected_locales.sort_unstable();
    if actual_locales != expected_locales {
        return Err(format!(
            "{label} locales {actual_locales:?} != expected Core posix_locale set {expected_locales:?}"
        ));
    }

    for (locale, po_path) in po_map {
        if !po_path.is_file() {
            return Err(format!("{label} missing PO file: {}", po_path.display()));
        }
        let catalog_raw = fs::read_to_string(po_path)
            .map_err(|err| format!("failed to read {}: {err}", po_path.display()))?;
        let po = parse_po(&catalog_raw)?;
        let catalog_keys: BTreeSet<PoKey> =
            po.keys().filter(|k| **k != header_key).cloned().collect();
        if catalog_keys != pot_keys {
            let missing: Vec<&PoKey> = pot_keys.difference(&catalog_keys).take(3).collect();
            let extra: Vec<&PoKey> = catalog_keys.difference(&pot_keys).take(3).collect();
            return Err(format!(
                "{label} {locale} PO key mismatch (missing={missing:?}, extra={extra:?})"
            ));
        }

        for key in &pot_keys {
            let entry = po
                .get(key)
                .ok_or_else(|| format!("{label} {locale} missing key {key:?}"))?;
            if entry.fuzzy {
                return Err(format!("{label} {locale} has fuzzy entry {key:?}"));
            }
            if entry.msgstrs.is_empty() || entry.msgstrs.values().any(|v| v.trim().is_empty()) {
                return Err(format!(
                    "{label} {locale} has empty translation for {key:?}"
                ));
            }
            let reference = key.msgid_plural.as_deref().unwrap_or(&key.msgid);
            let expected_ph = extract_unique_placeholders(placeholder_re, reference);
            for (idx, val) in &entry.msgstrs {
                let actual_ph = extract_unique_placeholders(placeholder_re, val);
                if actual_ph != expected_ph {
                    return Err(format!(
                        "{label} {locale} placeholder mismatch on {key:?} form[{idx}]: {val:?} vs {reference:?}"
                    ));
                }
            }
        }

        if has_msgfmt {
            run_msgfmt_check(po_path)?;
        }
    }

    Ok(pot_keys.len())
}

fn extract_unique_placeholders(re: &Regex, text: &str) -> BTreeSet<String> {
    re.find_iter(text).map(|m| m.as_str().to_string()).collect()
}

fn run_msgfmt_check(po_path: &Path) -> Result<(), String> {
    let tmp = TempDir::new().map_err(|err| format!("failed to create temp dir: {err}"))?;
    let out_mo = tmp.path().join("check.mo");
    let output = Command::new("msgfmt")
        .args(["--check", "--strict", "-o"])
        .arg(&out_mo)
        .arg(po_path)
        .output()
        .map_err(|err| format!("failed to run msgfmt on {}: {err}", po_path.display()))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let stdout = String::from_utf8_lossy(&output.stdout);
        return Err(format!(
            "msgfmt failed on {}:\n{stderr}{stdout}",
            po_path.display()
        ));
    }
    Ok(())
}

/// Unescape a GNU gettext PO string literal body.
pub(crate) fn unescape_po(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('\\') | None => out.push('\\'),
                Some('"') => out.push('"'),
                Some('n') => out.push('\n'),
                Some('t') => out.push('\t'),
                Some('r') => out.push('\r'),
                Some(other) => {
                    out.push('\\');
                    out.push(other);
                }
            }
        } else {
            out.push(c);
        }
    }
    out
}

#[derive(Debug, Clone, Copy)]
enum ActiveField {
    Msgctxt,
    Msgid,
    MsgidPlural,
    Msgstr(usize),
}

/// Parse a GNU gettext `.po` or `.pot` file.
pub(crate) fn parse_po(content: &str) -> Result<BTreeMap<PoKey, PoEntry>, String> {
    let msgctxt_re = Regex::new(r#"^msgctxt\s+"(.*)"$"#).map_err(|e| e.to_string())?;
    let msgid_re = Regex::new(r#"^msgid\s+"(.*)"$"#).map_err(|e| e.to_string())?;
    let msgid_plural_re = Regex::new(r#"^msgid_plural\s+"(.*)"$"#).map_err(|e| e.to_string())?;
    let msgstr_idx_re = Regex::new(r#"^msgstr\[(\d+)\]\s+"(.*)"$"#).map_err(|e| e.to_string())?;
    let msgstr_re = Regex::new(r#"^msgstr\s+"(.*)"$"#).map_err(|e| e.to_string())?;
    let cont_re = Regex::new(r#"^"(.*)"$"#).map_err(|e| e.to_string())?;

    let mut entries = BTreeMap::new();
    let mut msgctxt: Option<String> = None;
    let mut msgid: Option<String> = None;
    let mut msgid_plural: Option<String> = None;
    let mut msgstrs: BTreeMap<usize, String> = BTreeMap::new();
    let mut fuzzy = false;
    let mut active: Option<ActiveField> = None;

    let flush = |entries: &mut BTreeMap<PoKey, PoEntry>,
                 msgctxt: &mut Option<String>,
                 msgid: &mut Option<String>,
                 msgid_plural: &mut Option<String>,
                 msgstrs: &mut BTreeMap<usize, String>,
                 fuzzy: &mut bool,
                 active: &mut Option<ActiveField>| {
        if let Some(id) = msgid.take() {
            entries.insert(
                PoKey {
                    msgctxt: msgctxt.take(),
                    msgid: id,
                    msgid_plural: msgid_plural.take(),
                },
                PoEntry {
                    msgstrs: std::mem::take(msgstrs),
                    fuzzy: *fuzzy,
                },
            );
        } else {
            *msgctxt = None;
            *msgid_plural = None;
            msgstrs.clear();
        }
        *fuzzy = false;
        *active = None;
    };

    for raw in content.lines() {
        let line = raw.trim();
        if line.is_empty() {
            flush(
                &mut entries,
                &mut msgctxt,
                &mut msgid,
                &mut msgid_plural,
                &mut msgstrs,
                &mut fuzzy,
                &mut active,
            );
            continue;
        }
        if line.starts_with("#,") && line.contains("fuzzy") {
            fuzzy = true;
            continue;
        }
        if line.starts_with('#') {
            continue;
        }
        if let Some(caps) = msgctxt_re.captures(line) {
            msgctxt = Some(unescape_po(&caps[1]));
            active = Some(ActiveField::Msgctxt);
        } else if let Some(caps) = msgid_re.captures(line) {
            msgid = Some(unescape_po(&caps[1]));
            active = Some(ActiveField::Msgid);
        } else if let Some(caps) = msgid_plural_re.captures(line) {
            msgid_plural = Some(unescape_po(&caps[1]));
            active = Some(ActiveField::MsgidPlural);
        } else if let Some(caps) = msgstr_idx_re.captures(line) {
            let idx: usize = caps[1]
                .parse()
                .map_err(|err| format!("invalid msgstr index in PO line {line:?}: {err}"))?;
            msgstrs.insert(idx, unescape_po(&caps[2]));
            active = Some(ActiveField::Msgstr(idx));
        } else if let Some(caps) = msgstr_re.captures(line) {
            msgstrs.insert(0, unescape_po(&caps[1]));
            active = Some(ActiveField::Msgstr(0));
        } else if let Some(caps) = cont_re.captures(line)
            && let Some(field) = active
        {
            let chunk = unescape_po(&caps[1]);
            match field {
                ActiveField::Msgctxt => msgctxt.get_or_insert_with(String::new).push_str(&chunk),
                ActiveField::Msgid => msgid.get_or_insert_with(String::new).push_str(&chunk),
                ActiveField::MsgidPlural => {
                    msgid_plural
                        .get_or_insert_with(String::new)
                        .push_str(&chunk);
                }
                ActiveField::Msgstr(idx) => {
                    msgstrs.entry(idx).or_default().push_str(&chunk);
                }
            }
        }
    }

    flush(
        &mut entries,
        &mut msgctxt,
        &mut msgid,
        &mut msgid_plural,
        &mut msgstrs,
        &mut fuzzy,
        &mut active,
    );

    Ok(entries)
}

fn check_domain_error_glossary(root: &Path) -> Result<(), String> {
    const CORE_ERROR_SLUGS: &[&str] = &[
        "bad_credentials",
        "missing_scopes",
        "ip_allowlist",
        "action_forbidden",
        "rate_limited",
        "network",
        "offline",
        "cancelled",
        "config_invalid",
        "config_read_only",
        "credential_store_unavailable",
        "not_found",
        "not_running",
        "unsupported_capability",
        "persistence",
        "validation",
        "unknown",
    ];
    const WINDOWS_ERROR_KEYS: &[&str] = &[
        "Error_BadCredentials",
        "Error_MissingScopes",
        "Error_SsoRequired",
        "Error_IpAllowlist",
        "Error_ActionForbidden",
        "Error_RateLimited",
        "Error_Network",
        "Error_Offline",
        "Error_Timeout",
        "Error_ServerError",
        "Error_NotFound",
        "Error_Validation",
        "Error_Storage",
        "Error_CredentialStore",
        "Error_Config",
        "Error_ConfigReadOnly",
        "Error_NotRunning",
        "Error_Cancelled",
        "Error_Unsupported",
        "Error_Unknown",
    ];
    const GNOME_ERROR_MSGIDS: &[&str] = &[
        "Access token is missing required permissions.",
        "Permission denied for this action.",
        "API rate limit exceeded. Try again later.",
        "Network error while contacting the server.",
        "You are currently offline.",
        "Configuration file is invalid.",
        "Configuration file is read-only.",
        "System keyring is unavailable.",
        "Requested item could not be found.",
        "This action is not supported by this provider.",
        "Failed to save local data.",
    ];
    const KDE_ERROR_MSGIDS: &[&str] = &[
        "Authentication failed. Check your access token or credentials.",
        "Token is missing required permissions or OAuth scopes.",
        "SSO authorization is required for this account.",
        "Access blocked by organization IP allow-list.",
        "This action was rejected by the server.",
    ];

    let xc_raw = fs::read_to_string(
        root.join("apps/macos/Sources/ForgeCueAppCore/Resources/Localizable.xcstrings"),
    )
    .map_err(|err| format!("failed to read macOS xcstrings: {err}"))?;
    let xc: Value = serde_json::from_str(&xc_raw)
        .map_err(|err| format!("invalid macOS xcstrings JSON: {err}"))?;
    let xc_strings = xc
        .get("strings")
        .and_then(Value::as_object)
        .ok_or_else(|| "macOS Localizable.xcstrings missing strings object".to_string())?;
    for slug in CORE_ERROR_SLUGS {
        for suffix in ["title", "desc"] {
            let key = format!("error.{slug}.{suffix}");
            if !xc_strings.contains_key(&key) {
                return Err(format!(
                    "macOS Localizable.xcstrings missing required ErrorKind key {key:?}"
                ));
            }
        }
    }

    let win_en_resw =
        load_resw(&root.join("apps/windows/ForgeCue.App/Strings/en-US/Resources.resw"))?;
    for key in WINDOWS_ERROR_KEYS {
        if !win_en_resw.contains_key(*key) {
            return Err(format!(
                "Windows Resources.resw missing required ErrorKind key {key:?}"
            ));
        }
    }

    let gnome_pot = parse_po(
        &fs::read_to_string(root.join("apps/linux-gnome/po/forgecue-gnome.pot"))
            .map_err(|err| format!("failed to read GNOME POT: {err}"))?,
    )?;
    for msgid in GNOME_ERROR_MSGIDS {
        if !gnome_pot.keys().any(|k| k.msgid == *msgid) {
            return Err(format!(
                "GNOME forgecue-gnome.pot missing required ErrorKind msgid {msgid:?}"
            ));
        }
    }

    let kde_pot = parse_po(
        &fs::read_to_string(root.join("apps/linux-kde/po/forgecue-kde.pot"))
            .map_err(|err| format!("failed to read KDE POT: {err}"))?,
    )?;
    for msgid in KDE_ERROR_MSGIDS {
        if !kde_pot.keys().any(|k| k.msgid == *msgid) {
            return Err(format!(
                "KDE forgecue-kde.pot missing required ErrorKind msgid {msgid:?}"
            ));
        }
    }
    Ok(())
}

pub(crate) fn command_available(bin: &str) -> bool {
    Command::new(bin)
        .arg("--version")
        .output()
        .is_ok_and(|out| out.status.success())
}

pub(crate) fn is_ci() -> bool {
    env::var("CI").is_ok_and(|v| v.eq_ignore_ascii_case("true") || v == "1")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_po_entries_with_context_plurals_multiline_and_fuzzy() -> Result<(), String> {
        let sample = r#"
msgid ""
msgstr ""
"Content-Type: text/plain; charset=UTF-8\n"

msgctxt "menu"
msgid "Open \"Settings\""
msgstr "打开 \"设置\"\n"
"更多"

#, fuzzy
msgid "{count} item"
msgid_plural "{count} items"
msgstr[0] "{count} 项"
msgstr[1] "{count} 项"
"#;
        let parsed = parse_po(sample)?;
        let menu_entry = parsed
            .get(&PoKey {
                msgctxt: Some("menu".to_string()),
                msgid: "Open \"Settings\"".to_string(),
                msgid_plural: None,
            })
            .ok_or_else(|| "missing menu entry".to_string())?;
        assert!(!menu_entry.fuzzy);
        assert_eq!(
            menu_entry.msgstrs.get(&0).map(String::as_str),
            Some("打开 \"设置\"\n更多")
        );

        let plural_entry = parsed
            .get(&PoKey {
                msgctxt: None,
                msgid: "{count} item".to_string(),
                msgid_plural: Some("{count} items".to_string()),
            })
            .ok_or_else(|| "missing plural entry".to_string())?;
        assert!(plural_entry.fuzzy);
        assert_eq!(plural_entry.msgstrs.len(), 2);
        Ok(())
    }

    #[test]
    fn printf_and_windows_placeholder_checks() -> Result<(), String> {
        let printf_re =
            Regex::new(r"%(?:(\d+)\$)?(?:ll|l)?([@dufx])|%%").map_err(|e| e.to_string())?;
        assert_eq!(
            printf_signature(&printf_re, "100%% ready: %2$@ has %1$lld alerts"),
            vec!["@".to_string(), "d".to_string()]
        );

        let win_re = Regex::new(r"\{(\d+)(?::[^}]*)?\}").map_err(|e| e.to_string())?;
        assert_eq!(
            windows_placeholders(&win_re, "{1:N0} of {0} done"),
            vec!["0".to_string(), "1".to_string()]
        );
        Ok(())
    }
}
