//! Repository governance, cross-file version/contract drift checks, JSON/XML/YAML schema
//! validation, `shellcheck` enforcement over `.just` Bash recipes, `just --list`, `actionlint`,
//! and 12-language localization verification.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;

use regex::Regex;
use serde_json::Value as JsonValue;
use tempfile::NamedTempFile;
use walkdir::WalkDir;
use yaml_rust2::{Yaml, YamlLoader};

use crate::check_l10n::{self, command_available, is_ci};
use crate::xml_util::{parse_xml, validate_xml_file};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct BashRecipe {
    pub file: PathBuf,
    pub name: String,
    pub start_line: usize,
    pub script: String,
}

pub(crate) fn run(root: &Path) -> Result<(), String> {
    if root.join("scripts").exists() {
        return Err(
            "legacy scripts/ directory must not exist; use justfile / just/*.just and crates/xtask"
                .to_string(),
        );
    }

    let workspace_ver = parse_workspace_version(root)?;
    let extra_files_count = check_release_please_versions(root, &workspace_ver)?;
    check_readme_download_urls(root, &workspace_ver)?;
    check_json_files(root)?;
    check_windows_xml_files(root)?;
    check_yaml_and_github_templates(root)?;
    check_required_governance_files(root)?;
    check_stale_scripts_and_just_defaults(root)?;
    check_cross_file_drift(root)?;

    println!(
        "==> Repository governance & manifest checks passed (v{workspace_ver}, {extra_files_count} release-please files)"
    );

    check_just_bash_with_shellcheck(root)?;
    check_just_list(root)?;
    check_l10n::run(root)?;
    check_actionlint(root)?;
    Ok(())
}

fn parse_workspace_version(root: &Path) -> Result<String, String> {
    let cargo_toml_path = root.join("Cargo.toml");
    let raw = fs::read_to_string(&cargo_toml_path)
        .map_err(|err| format!("failed to read {}: {err}", cargo_toml_path.display()))?;
    let parsed: toml::Table = raw
        .parse()
        .map_err(|err| format!("invalid TOML in Cargo.toml: {err}"))?;
    parsed
        .get("workspace")
        .and_then(|w| w.get("package"))
        .and_then(|p| p.get("version"))
        .and_then(toml::Value::as_str)
        .map(ToString::to_string)
        .ok_or_else(|| "could not parse [workspace.package].version from Cargo.toml".to_string())
}

fn check_release_please_versions(root: &Path, workspace_ver: &str) -> Result<usize, String> {
    let manifest_raw = fs::read_to_string(root.join(".release-please-manifest.json"))
        .map_err(|err| format!("failed to read .release-please-manifest.json: {err}"))?;
    let manifest: JsonValue = serde_json::from_str(&manifest_raw)
        .map_err(|err| format!("invalid JSON in .release-please-manifest.json: {err}"))?;
    let manifest_ver = manifest.get(".").and_then(JsonValue::as_str);
    if manifest_ver != Some(workspace_ver) {
        return Err(format!(
            ".release-please-manifest.json ({manifest_ver:?}) != Cargo.toml ({workspace_ver:?})"
        ));
    }

    let cfg_raw = fs::read_to_string(root.join("release-please-config.json"))
        .map_err(|err| format!("failed to read release-please-config.json: {err}"))?;
    let cfg: JsonValue = serde_json::from_str(&cfg_raw)
        .map_err(|err| format!("invalid JSON in release-please-config.json: {err}"))?;
    let extra_files = cfg
        .get("packages")
        .and_then(|p| p.get("."))
        .and_then(|dot| dot.get("extra-files"))
        .and_then(JsonValue::as_array)
        .ok_or_else(|| {
            "release-please-config.json missing packages['.']['extra-files']".to_string()
        })?;

    let semver_re = Regex::new(r"\d+\.\d+\.\d+").map_err(|err| err.to_string())?;
    for item in extra_files {
        let rel = item
            .get("path")
            .and_then(JsonValue::as_str)
            .ok_or_else(|| "release-please extra-file entry missing string 'path'".to_string())?;
        let path = root.join(rel);
        if !path.is_file() {
            return Err(format!(
                "release-please extra-file missing: {}",
                path.display()
            ));
        }
        let text = fs::read_to_string(&path)
            .map_err(|err| format!("failed to read {}: {err}", path.display()))?;
        let mut in_block = false;
        let mut matched = 0usize;
        for line in text.lines() {
            if line.contains("x-release-please-start-version") {
                in_block = true;
                continue;
            }
            if line.contains("x-release-please-end") {
                in_block = false;
                continue;
            }
            if in_block || line.contains("x-release-please-version") {
                for m in semver_re.find_iter(line) {
                    matched += 1;
                    if m.as_str() != workspace_ver {
                        return Err(format!(
                            "release-please marker version mismatch in {rel}: found {:?}, expected {workspace_ver:?}",
                            m.as_str()
                        ));
                    }
                }
            }
        }
        if in_block {
            return Err(format!("unclosed x-release-please-start-version in {rel}"));
        }
        if matched == 0 {
            return Err(format!(
                "no semver matched by release-please marker in {rel}"
            ));
        }
    }

    Ok(extra_files.len())
}

fn check_readme_download_urls(root: &Path, workspace_ver: &str) -> Result<(), String> {
    let patterns: [(&str, usize); 7] = [
        (r"ForgeCue-(\d+\.\d+\.\d+)-macos\.dmg", 3),
        (r"forgecue-gnome_(\d+\.\d+\.\d+)_amd64\.deb", 2),
        (r"forgecue-gnome-(\d+\.\d+\.\d+)-1\.fc44\.x86_64\.rpm", 2),
        (r"forgecue-gnome-(\d+\.\d+\.\d+)-linux-x86_64\.tar\.gz", 1),
        (r"forgecue-kde_(\d+\.\d+\.\d+)_amd64\.deb", 1),
        (r"forgecue-kde-(\d+\.\d+\.\d+)-1\.fc44\.x86_64\.rpm", 1),
        (r"forgecue-kde-(\d+\.\d+\.\d+)-linux-x86_64\.tar\.gz", 1),
    ];

    for readme in ["README.md", "README.zh-CN.md"] {
        let text = fs::read_to_string(root.join(readme))
            .map_err(|err| format!("failed to read {readme}: {err}"))?;
        for (pat, min_count) in patterns {
            let re = Regex::new(pat).map_err(|err| err.to_string())?;
            let matches: Vec<&str> = re
                .captures_iter(&text)
                .filter_map(|c| c.get(1).map(|m| m.as_str()))
                .collect();
            if matches.len() < min_count {
                return Err(format!(
                    "{readme} expected >= {min_count} matches for {pat:?}, found {}",
                    matches.len()
                ));
            }
            for ver in matches {
                if ver != workspace_ver {
                    return Err(format!(
                        "{readme} download link version {ver:?} != workspace {workspace_ver:?} (pattern {pat:?})"
                    ));
                }
            }
        }
    }
    Ok(())
}

fn check_json_files(root: &Path) -> Result<(), String> {
    for rel in [
        "release-please-config.json",
        ".release-please-manifest.json",
        "skills-lock.json",
    ] {
        let path = root.join(rel);
        let raw =
            fs::read_to_string(&path).map_err(|err| format!("failed to read {rel}: {err}"))?;
        let _: JsonValue =
            serde_json::from_str(&raw).map_err(|err| format!("invalid JSON in {rel}: {err}"))?;
    }

    // Ensure stale static Scoop JSON templates stay deleted (manifests are generated via `just generate-scoop`).
    let scoop_dir = root.join("packaging/scoop");
    if scoop_dir.is_dir() {
        let entries = fs::read_dir(&scoop_dir)
            .map_err(|err| format!("failed to read {}: {err}", scoop_dir.display()))?;
        for entry_res in entries {
            let entry = entry_res.map_err(|err| err.to_string())?;
            if entry.path().extension().and_then(|s| s.to_str()) == Some("json") {
                return Err(format!(
                    "stale static Scoop manifest must not exist (use `just generate-scoop`): {}",
                    entry.path().display()
                ));
            }
        }
    }
    Ok(())
}

fn check_windows_xml_files(root: &Path) -> Result<(), String> {
    let mut xml_paths = vec![
        root.join("apps/windows/ForgeCue.App/ForgeCue.App.csproj"),
        root.join("apps/windows/ForgeCue.App/app.manifest"),
        root.join("apps/windows/ForgeCue.App/Views/SettingsPage.xaml"),
        root.join("apps/windows/ForgeCue.Core/ForgeCue.Core.csproj"),
        root.join("apps/windows/ForgeCue.Core.Tests/ForgeCue.Core.Tests.csproj"),
    ];
    let strings_root = root.join("apps/windows/ForgeCue.App/Strings");
    let mut resw_paths = Vec::new();
    for entry_res in WalkDir::new(&strings_root) {
        let entry = entry_res.map_err(|err| err.to_string())?;
        if entry.file_type().is_file() && entry.file_name() == "Resources.resw" {
            resw_paths.push(entry.into_path());
        }
    }
    resw_paths.sort();
    xml_paths.extend(resw_paths);

    for path in xml_paths {
        validate_xml_file(&path)?;
    }
    Ok(())
}

fn check_yaml_and_github_templates(root: &Path) -> Result<(), String> {
    let mut yaml_paths = Vec::new();
    for base in [root.join(".github"), root.join("packaging")] {
        if !base.is_dir() {
            continue;
        }
        for entry_res in WalkDir::new(&base) {
            let entry = entry_res.map_err(|err| err.to_string())?;
            if entry.file_type().is_file() {
                let ext = entry.path().extension().and_then(|s| s.to_str());
                if matches!(ext, Some("yml" | "yaml")) {
                    yaml_paths.push(entry.into_path());
                }
            }
        }
    }
    yaml_paths.sort();

    let mut parsed_yaml: BTreeMap<PathBuf, Yaml> = BTreeMap::new();
    for path in &yaml_paths {
        let raw = fs::read_to_string(path)
            .map_err(|err| format!("failed to read {}: {err}", path.display()))?;
        let docs = YamlLoader::load_from_str(&raw)
            .map_err(|err| format!("invalid YAML syntax in {}: {err}", path.display()))?;
        if docs.len() != 1 || docs[0].as_hash().is_none() {
            return Err(format!("invalid YAML mapping in {}", path.display()));
        }
        if let Some(doc) = docs.into_iter().next() {
            parsed_yaml.insert(path.clone(), doc);
        }
    }

    // Validate Issue Forms & config.yml
    let issue_dir = root.join(".github/ISSUE_TEMPLATE");
    for (path, doc) in &parsed_yaml {
        if path.parent() == Some(issue_dir.as_path())
            && path.extension().and_then(|s| s.to_str()) == Some("yml")
        {
            if path.file_name().and_then(|s| s.to_str()) == Some("config.yml") {
                validate_issue_config(path, doc)?;
            } else {
                for key in ["name", "description"] {
                    let ok = yaml_get(doc, key)
                        .and_then(Yaml::as_str)
                        .is_some_and(|s| !s.trim().is_empty());
                    if !ok {
                        return Err(format!(
                            "{} missing required string {key:?}",
                            path.display()
                        ));
                    }
                }
                validate_form_body(path, yaml_get(doc, "body"))?;
            }
        }
    }

    // Validate Discussion Category Forms
    let disc_dir = root.join(".github/DISCUSSION_TEMPLATE");
    if disc_dir.is_dir() {
        for (path, doc) in &parsed_yaml {
            if path.parent() == Some(disc_dir.as_path())
                && path.extension().and_then(|s| s.to_str()) == Some("yml")
            {
                for forbidden in ["name", "description"] {
                    if yaml_get(doc, forbidden).is_some() {
                        return Err(format!(
                            "{} must not set top-level {forbidden:?} in a GitHub Discussion form",
                            path.display()
                        ));
                    }
                }
                validate_form_body(path, yaml_get(doc, "body"))?;
            }
        }
    }

    // Validate .github/release.yml
    let rel_path = root.join(".github/release.yml");
    if let Some(doc) = parsed_yaml.get(&rel_path) {
        let cats = yaml_get(doc, "changelog")
            .and_then(|c| yaml_get(c, "categories"))
            .and_then(Yaml::as_vec)
            .filter(|v| !v.is_empty())
            .ok_or_else(|| {
                format!(
                    "{} must define non-empty changelog.categories",
                    rel_path.display()
                )
            })?;
        for (idx, cat) in cats.iter().enumerate() {
            let has_title = yaml_get(cat, "title").and_then(Yaml::as_str).is_some();
            let has_labels = yaml_get(cat, "labels").and_then(Yaml::as_vec).is_some();
            if !has_title || !has_labels {
                return Err(format!(
                    "{} changelog.categories[{idx}] requires 'title' and 'labels'",
                    rel_path.display()
                ));
            }
        }
    }

    Ok(())
}

fn yaml_get<'a>(doc: &'a Yaml, key: &str) -> Option<&'a Yaml> {
    doc.as_hash()?.get(&Yaml::String(key.to_string()))
}

fn validate_issue_config(path: &Path, doc: &Yaml) -> Result<(), String> {
    if yaml_get(doc, "blank_issues_enabled")
        .and_then(Yaml::as_bool)
        .is_none()
    {
        return Err(format!(
            "{} must define boolean 'blank_issues_enabled'",
            path.display()
        ));
    }
    if let Some(links) = yaml_get(doc, "contact_links") {
        let arr = links
            .as_vec()
            .ok_or_else(|| format!("{} contact_links must be a list", path.display()))?;
        for link in arr {
            if link.as_hash().is_none() {
                return Err(format!(
                    "{} contact_links entry must be a mapping",
                    path.display()
                ));
            }
            for key in ["name", "url", "about"] {
                let ok = yaml_get(link, key)
                    .and_then(Yaml::as_str)
                    .is_some_and(|s| !s.trim().is_empty());
                if !ok {
                    return Err(format!("{} contact_link missing {key:?}", path.display()));
                }
            }
        }
    }
    Ok(())
}

pub(crate) fn validate_form_body(path: &Path, body: Option<&Yaml>) -> Result<(), String> {
    let items = body
        .and_then(Yaml::as_vec)
        .filter(|v| !v.is_empty())
        .ok_or_else(|| format!("{} must define a non-empty 'body' list", path.display()))?;

    let mut seen_ids = BTreeSet::new();
    let mut non_md = 0usize;

    for (idx, item) in items.iter().enumerate() {
        if item.as_hash().is_none() {
            return Err(format!("{} body[{idx}] must be a mapping", path.display()));
        }
        let ftype = yaml_get(item, "type").and_then(Yaml::as_str).unwrap_or("");
        if !matches!(
            ftype,
            "markdown" | "input" | "textarea" | "dropdown" | "checkboxes"
        ) {
            return Err(format!(
                "{} body[{idx}] has invalid type {ftype:?}",
                path.display()
            ));
        }
        let attrs = yaml_get(item, "attributes")
            .filter(|a| a.as_hash().is_some())
            .ok_or_else(|| {
                format!(
                    "{} body[{idx}] missing 'attributes' mapping",
                    path.display()
                )
            })?;

        if ftype == "markdown" {
            let ok = yaml_get(attrs, "value")
                .and_then(Yaml::as_str)
                .is_some_and(|s| !s.trim().is_empty());
            if !ok {
                return Err(format!(
                    "{} body[{idx}] markdown missing non-empty 'value'",
                    path.display()
                ));
            }
        } else {
            non_md += 1;
            let fid = yaml_get(item, "id")
                .and_then(Yaml::as_str)
                .filter(|s| !s.trim().is_empty())
                .ok_or_else(|| format!("{} body[{idx}] ({ftype}) missing 'id'", path.display()))?;
            if !seen_ids.insert(fid.to_string()) {
                return Err(format!("{} duplicate field id {fid:?}", path.display()));
            }
            let has_label = yaml_get(attrs, "label")
                .and_then(Yaml::as_str)
                .is_some_and(|s| !s.trim().is_empty());
            if !has_label {
                return Err(format!(
                    "{} body[{idx}] ({fid}) missing 'label'",
                    path.display()
                ));
            }
            if matches!(ftype, "dropdown" | "checkboxes") {
                let has_opts = yaml_get(attrs, "options")
                    .and_then(Yaml::as_vec)
                    .is_some_and(|v| !v.is_empty());
                if !has_opts {
                    return Err(format!(
                        "{} body[{idx}] ({fid}) missing non-empty 'options'",
                        path.display()
                    ));
                }
            }
        }
    }

    if non_md == 0 {
        return Err(format!(
            "{} must contain at least one non-markdown field",
            path.display()
        ));
    }
    Ok(())
}

fn check_required_governance_files(root: &Path) -> Result<(), String> {
    for required in [
        "LICENSE",
        "THIRD_PARTY_NOTICES.md",
        "PRIVACY.md",
        "SECURITY.md",
        "CONTRIBUTING.md",
        "CODE_OF_CONDUCT.md",
        "GOVERNANCE.md",
        "SUPPORT.md",
        "CHANGELOG.md",
        ".editorconfig",
        ".gitattributes",
        ".github/CODEOWNERS",
        ".github/dependabot.yml",
        ".github/ISSUE_TEMPLATE/config.yml",
        ".github/PULL_REQUEST_TEMPLATE.md",
        ".github/release.yml",
        "packaging/scoop/README.md",
    ] {
        if !root.join(required).is_file() {
            return Err(format!("required governance file missing: {required}"));
        }
    }
    Ok(())
}

fn check_stale_scripts_and_just_defaults(root: &Path) -> Result<(), String> {
    let stale_script_re =
        Regex::new(r"(?:\./|\b)scripts/[a-z0-9_-]+\.(?:sh|py)\b").map_err(|e| e.to_string())?;
    let bad_just_default_re =
        Regex::new(r#"(?m)^[^\s#].*=\s*"[^"]*\{\{"#).map_err(|e| e.to_string())?;

    let mut paths = collect_just_files(root)?;
    for entry_res in WalkDir::new(root.join(".github")) {
        let entry = entry_res.map_err(|err| err.to_string())?;
        if entry.file_type().is_file()
            && matches!(
                entry.path().extension().and_then(|s| s.to_str()),
                Some("yml" | "yaml")
            )
        {
            paths.push(entry.into_path());
        }
    }

    for path in paths {
        let txt = fs::read_to_string(&path)
            .map_err(|err| format!("failed to read {}: {err}", path.display()))?;
        if stale_script_re.is_match(&txt) {
            return Err(format!(
                "stale scripts/ reference found in {}",
                path.display()
            ));
        }
        let is_just = path.extension().and_then(|s| s.to_str()) == Some("just")
            || path.file_name().and_then(|s| s.to_str()) == Some("justfile");
        if is_just && bad_just_default_re.is_match(&txt) {
            return Err(format!(
                "uninterpolated '{{{{...}}}}' in just parameter default in {}",
                path.display()
            ));
        }
    }
    Ok(())
}

fn check_cross_file_drift(root: &Path) -> Result<(), String> {
    check_velopack_version_parity(root)?;
    check_sparkle_version_parity(root)?;
    check_linux_gnome_workspace_inheritance(root)?;
    check_bridge_contract_version_parity(root)?;
    Ok(())
}

fn check_velopack_version_parity(root: &Path) -> Result<(), String> {
    let justfile_re =
        Regex::new(r#"export\s+VELOPACK_VERSION\s*:=\s*env\("VELOPACK_VERSION",\s*"([^"]+)"\)"#)
            .map_err(|e| e.to_string())?;
    let yml_re =
        Regex::new(r#"(?m)^\s*VELOPACK_VERSION:\s*"([^"]+)"\s*$"#).map_err(|e| e.to_string())?;

    let mut versions: Vec<(&str, String)> = Vec::new();
    versions.push((
        "justfile",
        capture_single(root, "justfile", &justfile_re, "VELOPACK_VERSION")?,
    ));
    for wf in [
        ".github/workflows/ci-windows.yml",
        ".github/workflows/ci-linux-gui.yml",
        ".github/workflows/ci-packaging.yml",
        ".github/workflows/release.yml",
    ] {
        versions.push((wf, capture_single(root, wf, &yml_re, "VELOPACK_VERSION")?));
    }

    let gnome_cargo_raw = fs::read_to_string(root.join("apps/linux-gnome/Cargo.toml"))
        .map_err(|err| format!("failed to read apps/linux-gnome/Cargo.toml: {err}"))?;
    let gnome_cargo: toml::Table = gnome_cargo_raw
        .parse()
        .map_err(|err| format!("invalid TOML in apps/linux-gnome/Cargo.toml: {err}"))?;
    let gnome_vpk = gnome_cargo
        .get("dependencies")
        .and_then(|d| d.get("velopack"))
        .and_then(|v| {
            v.as_str()
                .or_else(|| v.get("version").and_then(toml::Value::as_str))
        })
        .map(ToString::to_string)
        .ok_or_else(|| {
            "could not parse dependencies.velopack in apps/linux-gnome/Cargo.toml".to_string()
        })?;
    versions.push(("apps/linux-gnome/Cargo.toml", gnome_vpk));

    let csproj_raw = fs::read_to_string(root.join("apps/windows/ForgeCue.App/ForgeCue.App.csproj"))
        .map_err(|err| format!("failed to read ForgeCue.App.csproj: {err}"))?;
    let csproj_root = parse_xml(&csproj_raw)
        .map_err(|err| format!("invalid XML in ForgeCue.App.csproj: {err}"))?;
    let csproj_vpk = csproj_root
        .child_elements()
        .filter(|el| el.name == "ItemGroup")
        .flat_map(crate::xml_util::XmlElement::child_elements)
        .find(|el| el.name == "PackageReference" && el.attr("Include") == Some("Velopack"))
        .and_then(|el| el.attr("Version"))
        .map(ToString::to_string)
        .ok_or_else(|| {
            "could not find PackageReference Include=\"Velopack\" in apps/windows/ForgeCue.App/ForgeCue.App.csproj"
                .to_string()
        })?;
    versions.push(("apps/windows/ForgeCue.App/ForgeCue.App.csproj", csproj_vpk));

    let canonical = &versions[0].1;
    for (file, ver) in &versions[1..] {
        if ver != canonical {
            return Err(format!(
                "VELOPACK_VERSION drift detected: {file} has {ver:?} != justfile {canonical:?}"
            ));
        }
    }
    Ok(())
}

fn check_sparkle_version_parity(root: &Path) -> Result<(), String> {
    let swift_re = Regex::new(r#"sparkle-project/Sparkle",\s*exact:\s*"([^"]+)""#)
        .map_err(|e| e.to_string())?;
    let just_re = Regex::new(r#"(?m)^\s*SPARKLE_VERSION\s*:?=\s*"([^"]+)"\s*$"#)
        .map_err(|e| e.to_string())?;

    let swift_ver = capture_single(
        root,
        "apps/macos/Package.swift",
        &swift_re,
        "Sparkle exact version",
    )?;
    let just_ver = capture_single(root, "just/macos.just", &just_re, "SPARKLE_VERSION")?;
    if swift_ver != just_ver {
        return Err(format!(
            "SPARKLE_VERSION drift detected: apps/macos/Package.swift ({swift_ver:?}) != just/macos.just ({just_ver:?})"
        ));
    }
    Ok(())
}

fn check_linux_gnome_workspace_inheritance(root: &Path) -> Result<(), String> {
    let root_cargo_raw = fs::read_to_string(root.join("Cargo.toml"))
        .map_err(|err| format!("failed to read Cargo.toml: {err}"))?;
    let root_cargo: toml::Table = root_cargo_raw
        .parse()
        .map_err(|err| format!("invalid TOML in Cargo.toml: {err}"))?;

    let members = root_cargo
        .get("workspace")
        .and_then(|w| w.get("members"))
        .and_then(toml::Value::as_array)
        .ok_or_else(|| "Cargo.toml missing [workspace].members".to_string())?;
    if !members
        .iter()
        .any(|m| m.as_str() == Some("apps/linux-gnome"))
    {
        return Err("apps/linux-gnome must be a member of root Cargo.toml workspace".to_string());
    }
    if root_cargo
        .get("profile")
        .and_then(|p| p.get("release"))
        .is_none()
    {
        return Err("root Cargo.toml must define [profile.release]".to_string());
    }
    if root_cargo
        .get("workspace")
        .and_then(|w| w.get("lints"))
        .is_none()
    {
        return Err("root Cargo.toml must define [workspace.lints]".to_string());
    }

    let gnome_raw = fs::read_to_string(root.join("apps/linux-gnome/Cargo.toml"))
        .map_err(|err| format!("failed to read apps/linux-gnome/Cargo.toml: {err}"))?;
    let gnome_cargo: toml::Table = gnome_raw
        .parse()
        .map_err(|err| format!("invalid TOML in apps/linux-gnome/Cargo.toml: {err}"))?;

    let lints_inherited = gnome_cargo
        .get("lints")
        .and_then(|l| l.get("workspace"))
        .and_then(toml::Value::as_bool)
        == Some(true);
    if !lints_inherited {
        return Err("apps/linux-gnome/Cargo.toml must set `[lints] workspace = true`".to_string());
    }
    if gnome_cargo.get("profile").is_some() {
        return Err(
            "apps/linux-gnome/Cargo.toml must not define `[profile.*]` (must inherit root workspace `[profile.release]`)"
                .to_string(),
        );
    }

    let pkg = gnome_cargo
        .get("package")
        .ok_or_else(|| "apps/linux-gnome/Cargo.toml missing [package]".to_string())?;
    if pkg.get("publish").and_then(toml::Value::as_bool) != Some(false) {
        return Err("apps/linux-gnome/Cargo.toml must set `publish = false`".to_string());
    }
    for field in ["version", "edition", "license", "repository"] {
        let inherited = pkg
            .get(field)
            .and_then(|v| v.get("workspace"))
            .and_then(toml::Value::as_bool)
            == Some(true);
        if !inherited {
            return Err(format!(
                "apps/linux-gnome/Cargo.toml must inherit `{field}.workspace = true`"
            ));
        }
    }
    let root_deps = root_cargo
        .get("workspace")
        .and_then(|w| w.get("dependencies"))
        .and_then(toml::Value::as_table)
        .ok_or_else(|| "Cargo.toml missing [workspace.dependencies]".to_string())?;
    if let Some(gnome_deps) = gnome_cargo
        .get("dependencies")
        .and_then(toml::Value::as_table)
    {
        for (dep_name, dep_val) in gnome_deps {
            if root_deps.contains_key(dep_name) {
                let uses_ws = dep_val.get("workspace").and_then(toml::Value::as_bool) == Some(true);
                if !uses_ws {
                    return Err(format!(
                        "apps/linux-gnome/Cargo.toml dependency `{dep_name}` must inherit `workspace = true`"
                    ));
                }
            }
        }
    }
    Ok(())
}

fn check_bridge_contract_version_parity(root: &Path) -> Result<(), String> {
    let bridge_re = Regex::new(r#"pub\s+const\s+BRIDGE_CONTRACT_VERSION:\s*&str\s*=\s*"([^"]+)";"#)
        .map_err(|e| e.to_string())?;
    let cabi_re = Regex::new(r"Contract Version (\d+\.\d+\.\d+)").map_err(|e| e.to_string())?;
    let swift_hardcoded_re =
        Regex::new(r#"ffiContractVersion\s*=\s*"[^"]+""#).map_err(|e| e.to_string())?;

    let bridge_ver = capture_single(
        root,
        "crates/forgecue-bridge/src/lib.rs",
        &bridge_re,
        "BRIDGE_CONTRACT_VERSION",
    )?;
    let cabi_ver = capture_single(
        root,
        "crates/forgecue-cabi/include/forgecue_cabi.h",
        &cabi_re,
        "C99 ABI Contract Version",
    )?;
    if bridge_ver != cabi_ver {
        return Err(format!(
            "BRIDGE_CONTRACT_VERSION drift detected: crates/forgecue-bridge/src/lib.rs ({bridge_ver:?}) != crates/forgecue-cabi/include/forgecue_cabi.h ({cabi_ver:?})"
        ));
    }
    let metadata_swift =
        fs::read_to_string(root.join("bindings/swift/Sources/ForgeCueFFI/Metadata.swift"))
            .map_err(|err| format!("failed to read Metadata.swift: {err}"))?;
    if swift_hardcoded_re.is_match(&metadata_swift) {
        return Err(
            "bindings/swift/Sources/ForgeCueFFI/Metadata.swift must delegate to ForgeCueFFI.ffiContractVersion() instead of hardcoding a version string"
                .to_string(),
        );
    }
    Ok(())
}

fn capture_single(root: &Path, rel: &str, re: &Regex, label: &str) -> Result<String, String> {
    let path = root.join(rel);
    let text = fs::read_to_string(&path).map_err(|err| format!("failed to read {rel}: {err}"))?;
    re.captures(&text)
        .and_then(|c| c.get(1))
        .map(|m| m.as_str().to_string())
        .ok_or_else(|| format!("could not extract {label} from {rel}"))
}

fn collect_just_files(root: &Path) -> Result<Vec<PathBuf>, String> {
    let mut files = vec![root.join("justfile")];
    let just_dir = root.join("just");
    if just_dir.is_dir() {
        let mut sub = Vec::new();
        let entries = fs::read_dir(&just_dir)
            .map_err(|err| format!("failed to list {}: {err}", just_dir.display()))?;
        for entry_res in entries {
            let entry = entry_res.map_err(|err| err.to_string())?;
            if entry.path().extension().and_then(|s| s.to_str()) == Some("just") {
                sub.push(entry.path());
            }
        }
        sub.sort();
        files.extend(sub);
    }
    Ok(files)
}

/// Parse a `just` recipe header line (returns recipe name), ignoring variable assignments (`:=`)
/// and properly skipping colons inside quoted parameter defaults (e.g. `url="https://..."`).
fn parse_just_recipe_header(line: &str) -> Option<String> {
    let trimmed = line.trim_start();
    if trimmed.starts_with('#')
        || trimmed.starts_with('[')
        || trimmed.starts_with("set ")
        || trimmed.starts_with("import ")
        || trimmed.starts_with("export ")
        || trimmed.starts_with("alias ")
    {
        return None;
    }

    let rest = line.strip_prefix('@').unwrap_or(line);
    let mut name_end = 0usize;
    for (idx, ch) in rest.char_indices() {
        let valid = if idx == 0 {
            ch.is_ascii_alphabetic() || ch == '_'
        } else {
            ch.is_ascii_alphanumeric() || ch == '_' || ch == '-'
        };
        if valid {
            name_end = idx + ch.len_utf8();
        } else {
            break;
        }
    }
    if name_end == 0 {
        return None;
    }
    let name = &rest[..name_end];
    let after_name = &rest[name_end..];
    if !after_name.is_empty()
        && !after_name.starts_with(':')
        && !after_name.starts_with(' ')
        && !after_name.starts_with('\t')
    {
        return None;
    }

    // Scan after the recipe name outside quotes to find the header-terminating `:` (not `:=`).
    let mut in_single = false;
    let mut in_double = false;
    let mut escaped = false;
    let bytes = after_name.as_bytes();
    for (idx, &b) in bytes.iter().enumerate() {
        if escaped {
            escaped = false;
            continue;
        }
        if in_double && b == b'\\' {
            escaped = true;
            continue;
        }
        if !in_double && b == b'\'' {
            in_single = !in_single;
            continue;
        }
        if !in_single && b == b'"' {
            in_double = !in_double;
            continue;
        }
        if !in_single && !in_double {
            if b == b'#' {
                return None;
            }
            if b == b':' {
                if bytes.get(idx + 1) == Some(&b'=') {
                    return None;
                }
                return Some(name.to_string());
            }
        }
    }
    None
}

/// Extract every `#!/usr/bin/env bash` (or `#!/bin/bash`) recipe body from a `.just` file,
/// dedenting by the shebang line's leading whitespace and replacing `{{...}}` interpolations
/// with safe shell variable tokens (`${JUST_VAR}`).
pub(crate) fn extract_bash_recipes(file: &Path, content: &str) -> Result<Vec<BashRecipe>, String> {
    let interp_re = Regex::new(r"\{\{[^}]+\}\}").map_err(|e| e.to_string())?;

    let lines: Vec<&str> = content.lines().collect();
    let mut recipes = Vec::new();
    let mut i = 0usize;

    while i < lines.len() {
        let line = lines[i];
        if line.starts_with(' ') || line.starts_with('\t') || line.trim().is_empty() {
            i += 1;
            continue;
        }

        let Some(recipe_name) = parse_just_recipe_header(line) else {
            i += 1;
            continue;
        };
        i += 1;

        // Collect all indented lines (and intervening blank lines) belonging to this recipe body.
        let body_start = i;
        while i < lines.len() {
            let cur = lines[i];
            if cur.trim().is_empty() || cur.starts_with(' ') || cur.starts_with('\t') {
                i += 1;
            } else {
                break;
            }
        }

        let mut body_slice = &lines[body_start..i];
        while let Some(last) = body_slice.last() {
            if last.trim().is_empty() {
                body_slice = &body_slice[..body_slice.len() - 1];
            } else {
                break;
            }
        }

        let Some(first_non_blank_idx) = body_slice.iter().position(|l| !l.trim().is_empty()) else {
            continue;
        };
        let first_line = body_slice[first_non_blank_idx];
        let first_trimmed = first_line.trim();
        if first_trimmed != "#!/usr/bin/env bash" && first_trimmed != "#!/bin/bash" {
            continue;
        }

        let indent_len = first_line.len() - first_line.trim_start().len();
        let indent_prefix = &first_line[..indent_len];
        let start_line = body_start + first_non_blank_idx + 1;

        let mut dedented_lines = Vec::with_capacity(body_slice.len());
        let mut has_placeholder = false;

        for (offset, raw_line) in body_slice[first_non_blank_idx..].iter().enumerate() {
            let dedented = if raw_line.trim().is_empty() {
                ""
            } else if let Some(stripped) = raw_line.strip_prefix(indent_prefix) {
                stripped
            } else {
                raw_line.trim_start()
            };

            if offset > 0 && interp_re.is_match(dedented) {
                has_placeholder = true;
            }
            let sanitized = if offset == 0 {
                dedented.to_string()
            } else {
                interp_re
                    .replace_all(dedented, regex::NoExpand("${JUST_VAR}"))
                    .into_owned()
            };
            dedented_lines.push(sanitized);
        }

        if has_placeholder && !dedented_lines.is_empty() {
            dedented_lines.insert(
                1,
                "JUST_VAR=\"${JUST_VAR:-placeholder}\"; : \"$JUST_VAR\"".to_string(),
            );
        }

        let mut script = dedented_lines.join("\n");
        script.push('\n');
        recipes.push(BashRecipe {
            file: file.to_path_buf(),
            name: recipe_name,
            start_line,
            script,
        });
    }

    Ok(recipes)
}

fn check_just_bash_with_shellcheck(root: &Path) -> Result<(), String> {
    let just_files = collect_just_files(root)?;
    let mut recipes = Vec::new();
    for path in &just_files {
        let content = fs::read_to_string(path)
            .map_err(|err| format!("failed to read {}: {err}", path.display()))?;
        let rel = path.strip_prefix(root).unwrap_or(path);
        recipes.extend(extract_bash_recipes(rel, &content)?);
    }

    if !command_available("shellcheck") {
        if is_ci() {
            return Err("shellcheck is required in CI to lint .just Bash recipes".to_string());
        }
        println!(
            "==> Skipping shellcheck over {} .just Bash recipes (shellcheck not installed)",
            recipes.len()
        );
        return Ok(());
    }

    let mut failures = Vec::new();
    for recipe in &recipes {
        let mut tmp = NamedTempFile::new()
            .map_err(|err| format!("failed to create temp script for shellcheck: {err}"))?;
        tmp.write_all(recipe.script.as_bytes())
            .map_err(|err| format!("failed to write temp script: {err}"))?;
        tmp.flush()
            .map_err(|err| format!("failed to flush temp script: {err}"))?;

        let output = Command::new("shellcheck")
            .args(["-S", "warning", "--shell=bash"])
            .arg(tmp.path())
            .output()
            .map_err(|err| format!("failed to execute shellcheck: {err}"))?;
        if !output.status.success() {
            let stdout = String::from_utf8_lossy(&output.stdout);
            let stderr = String::from_utf8_lossy(&output.stderr);
            failures.push(format!(
                "--- {}:{} (line {}) ---\n{stdout}{stderr}",
                recipe.file.display(),
                recipe.name,
                recipe.start_line
            ));
        }
    }

    if !failures.is_empty() {
        return Err(format!(
            "shellcheck -S warning failed on {} .just Bash recipe(s):\n{}",
            failures.len(),
            failures.join("\n")
        ));
    }

    println!(
        "==> shellcheck -S warning passed on all {} .just Bash recipes",
        recipes.len()
    );
    Ok(())
}

fn check_just_list(root: &Path) -> Result<(), String> {
    let output = Command::new("just")
        .arg("--list")
        .current_dir(root)
        .output()
        .map_err(|err| format!("failed to execute `just --list`: {err}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!("`just --list` failed:\n{stderr}"));
    }
    Ok(())
}

fn check_actionlint(root: &Path) -> Result<(), String> {
    if !command_available("actionlint") {
        if is_ci() {
            return Err("actionlint is required in CI".to_string());
        }
        return Ok(());
    }
    println!("==> Running actionlint on .github/workflows...");
    let output = Command::new("actionlint")
        .current_dir(root)
        .output()
        .map_err(|err| format!("failed to run actionlint: {err}"))?;
    if !output.status.success() {
        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!("actionlint failed:\n{stdout}{stderr}"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_bash_recipes_and_sanitizes_just_interpolations() -> Result<(), String> {
        let sample = r#"
# Comment line
set shell := ["bash", "-euo", "pipefail", "-c"]
export VELOPACK_VERSION := env("VELOPACK_VERSION", "1.3.39-g8d2844f")

[group('core')]
simple-recipe:
    echo "not a shebang recipe"

[group('windows')]
[windows]
pwsh-recipe:
    #!/usr/bin/env pwsh
    Write-Host "ignored"

[group('linux')]
bash-recipe version="1.0.0" mode="distro":
    #!/usr/bin/env bash
    set -euo pipefail

    VER="{{version}}"
    if [[ "{{mode}}" == "velopack" ]]; then
      echo "$VER"
    fi

    cat <<'EOF'
    hello
    EOF

[group('other')]
plain-bash:
    #!/usr/bin/env bash
    set -euo pipefail
    echo "no interpolations"
"#;
        let extracted = extract_bash_recipes(Path::new("just/sample.just"), sample)?;
        assert_eq!(extracted.len(), 2);

        assert_eq!(extracted[0].name, "bash-recipe");
        assert!(
            extracted[0]
                .script
                .starts_with("#!/usr/bin/env bash\nJUST_VAR=")
        );
        assert!(extracted[0].script.contains("VER=\"${JUST_VAR}\""));
        assert!(
            extracted[0]
                .script
                .contains("if [[ \"${JUST_VAR}\" == \"velopack\" ]]; then")
        );
        assert!(extracted[0].script.contains("\nEOF\n"));
        assert!(!extracted[0].script.contains("{{"));

        assert_eq!(extracted[1].name, "plain-bash");
        assert!(!extracted[1].script.contains("JUST_VAR"));
        assert!(extracted[1].script.contains("echo \"no interpolations\""));
        Ok(())
    }

    #[test]
    fn rejects_invalid_github_form_schemas() -> Result<(), String> {
        let dup_id = YamlLoader::load_from_str(
            r"
body:
  - type: input
    id: same
    attributes:
      label: First
  - type: textarea
    id: same
    attributes:
      label: Second
",
        )
        .map_err(|e| e.to_string())?;
        assert!(validate_form_body(Path::new("bad.yml"), yaml_get(&dup_id[0], "body")).is_err());

        let md_only = YamlLoader::load_from_str(
            r"
body:
  - type: markdown
    attributes:
      value: Hello
",
        )
        .map_err(|e| e.to_string())?;
        assert!(validate_form_body(Path::new("md.yml"), yaml_get(&md_only[0], "body")).is_err());
        Ok(())
    }

    #[test]
    fn parses_recipe_headers_with_colons_in_quoted_defaults() {
        assert_eq!(
            parse_just_recipe_header(
                r#"generate-appcast version feed_url="https://example.invalid/appcast.xml":"#
            ),
            Some("generate-appcast".to_string())
        );
        assert_eq!(
            parse_just_recipe_header(r#"export VELOPACK_VERSION := env("V", "1.0")"#),
            None
        );
        assert_eq!(parse_just_recipe_header(r#"foo := "bar:baz""#), None);
    }

    #[test]
    fn detects_sparkle_and_bridge_contract_drift() -> Result<(), String> {
        let tmp = tempfile::TempDir::new().map_err(|e| e.to_string())?;
        let root = tmp.path();

        fs::create_dir_all(root.join("apps/macos")).map_err(|e| e.to_string())?;
        fs::create_dir_all(root.join("just")).map_err(|e| e.to_string())?;
        fs::write(
            root.join("apps/macos/Package.swift"),
            r#".package(url: "https://github.com/sparkle-project/Sparkle", exact: "2.11.1"),"#,
        )
        .map_err(|e| e.to_string())?;
        fs::write(
            root.join("just/macos.just"),
            "    SPARKLE_VERSION=\"2.10.0\"\n",
        )
        .map_err(|e| e.to_string())?;
        assert!(check_sparkle_version_parity(root).is_err());
        fs::write(
            root.join("just/macos.just"),
            "    SPARKLE_VERSION=\"2.11.1\"\n",
        )
        .map_err(|e| e.to_string())?;
        check_sparkle_version_parity(root)?;

        fs::create_dir_all(root.join("crates/forgecue-bridge/src")).map_err(|e| e.to_string())?;
        fs::create_dir_all(root.join("crates/forgecue-cabi/include")).map_err(|e| e.to_string())?;
        fs::create_dir_all(root.join("bindings/swift/Sources/ForgeCueFFI"))
            .map_err(|e| e.to_string())?;
        fs::write(
            root.join("crates/forgecue-bridge/src/lib.rs"),
            "pub const BRIDGE_CONTRACT_VERSION: &str = \"0.8.0\";\n",
        )
        .map_err(|e| e.to_string())?;
        fs::write(
            root.join("crates/forgecue-cabi/include/forgecue_cabi.h"),
            "/* ForgeCue C99 ABI (Contract Version 0.6.0) */\n",
        )
        .map_err(|e| e.to_string())?;
        fs::write(
            root.join("bindings/swift/Sources/ForgeCueFFI/Metadata.swift"),
            "public enum ForgeCueFFIMetadata { public static let ffiContractVersion = \"0.6.0\" }\n",
        )
        .map_err(|e| e.to_string())?;
        assert!(check_bridge_contract_version_parity(root).is_err());
        fs::write(
            root.join("crates/forgecue-cabi/include/forgecue_cabi.h"),
            "/* ForgeCue C99 ABI (Contract Version 0.8.0) */\n",
        )
        .map_err(|e| e.to_string())?;
        // Hardcoded Swift version string must still fail parity check.
        assert!(check_bridge_contract_version_parity(root).is_err());
        fs::write(
            root.join("bindings/swift/Sources/ForgeCueFFI/Metadata.swift"),
            "public enum ForgeCueFFIMetadata { public static var ffiContractVersion: String { ForgeCueFFI.ffiContractVersion() } }\n",
        )
        .map_err(|e| e.to_string())?;
        check_bridge_contract_version_parity(root)?;
        Ok(())
    }
}
