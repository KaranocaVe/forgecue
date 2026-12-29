//! Helper for `just release-sync-lockfiles`: extracts Release Please PR branch and bumps README URLs.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use clap::Args;
use regex::Regex;
use serde_json::Value;

use crate::checksums::normalize_version;

#[derive(Debug, Args)]
pub(crate) struct SyncReleasePrArgs {
    /// Target repository checkout containing `.release-please-manifest.json` and `README*.md`.
    #[arg(long, default_value = ".")]
    pub dir: PathBuf,

    /// Print `headBranchName` extracted from the `PR_JSON` environment variable and exit.
    #[arg(long, default_value_t = false)]
    pub print_branch: bool,
}

pub(crate) fn run(args: &SyncReleasePrArgs) -> Result<(), String> {
    if args.print_branch {
        let raw = env::var("PR_JSON").unwrap_or_else(|_| "{}".to_string());
        if let Some(branch) = extract_pr_branch(&raw)? {
            println!("{branch}");
        }
        return Ok(());
    }

    sync_readme_urls(&args.dir)
}

pub(crate) fn extract_pr_branch(pr_json: &str) -> Result<Option<String>, String> {
    let trimmed = pr_json.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    let val: Value =
        serde_json::from_str(trimmed).map_err(|err| format!("invalid PR_JSON payload: {err}"))?;
    Ok(val
        .get("headBranchName")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string))
}

pub(crate) fn sync_readme_urls(dir: &Path) -> Result<(), String> {
    let manifest_path = dir.join(".release-please-manifest.json");
    let manifest_raw = fs::read_to_string(&manifest_path)
        .map_err(|err| format!("failed to read {}: {err}", manifest_path.display()))?;
    let manifest: Value = serde_json::from_str(&manifest_raw)
        .map_err(|err| format!("invalid JSON in {}: {err}", manifest_path.display()))?;
    let raw_ver = manifest
        .get(".")
        .and_then(Value::as_str)
        .ok_or_else(|| format!("missing \".\" version in {}", manifest_path.display()))?;
    let ver = normalize_version(raw_ver)?;

    for name in ["README.md", "README.zh-CN.md"] {
        let path = dir.join(name);
        let original = fs::read_to_string(&path)
            .map_err(|err| format!("failed to read {}: {err}", path.display()))?;
        let updated = rewrite_readme_version_urls(&original, &ver)?;
        if updated != original {
            fs::write(&path, updated)
                .map_err(|err| format!("failed to write {}: {err}", path.display()))?;
            println!("Updated versioned download links in {name} -> {ver}");
        }
    }
    Ok(())
}

pub(crate) fn rewrite_readme_version_urls(text: &str, ver: &str) -> Result<String, String> {
    let patterns: [(&str, String); 4] = [
        (
            r"ForgeCue-\d+\.\d+\.\d+-macos\.dmg",
            format!("ForgeCue-{ver}-macos.dmg"),
        ),
        (
            r"forgecue-(gnome|kde)_\d+\.\d+\.\d+_amd64\.deb",
            format!("forgecue-${{1}}_{ver}_amd64.deb"),
        ),
        (
            r"forgecue-(gnome|kde)-\d+\.\d+\.\d+-1\.fc44\.x86_64\.rpm",
            format!("forgecue-${{1}}-{ver}-1.fc44.x86_64.rpm"),
        ),
        (
            r"forgecue-(gnome|kde)-\d+\.\d+\.\d+-linux-x86_64\.tar\.gz",
            format!("forgecue-${{1}}-{ver}-linux-x86_64.tar.gz"),
        ),
    ];

    let mut current = text.to_string();
    for (pat, repl) in patterns {
        let re = Regex::new(pat).map_err(|err| format!("regex error for {pat}: {err}"))?;
        current = re.replace_all(&current, repl.as_str()).into_owned();
    }
    Ok(current)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_head_branch_name_from_pr_json() -> Result<(), String> {
        assert_eq!(
            extract_pr_branch(r#"{"headBranchName":"release-please--branches--main"}"#)?,
            Some("release-please--branches--main".to_string())
        );
        assert_eq!(extract_pr_branch("{}")?, None);
        assert_eq!(extract_pr_branch("")?, None);
        Ok(())
    }

    #[test]
    fn rewrites_all_versioned_download_urls() -> Result<(), String> {
        let input = "\
ForgeCue-0.6.4-macos.dmg
forgecue-gnome_0.6.4_amd64.deb
forgecue-kde_0.6.4_amd64.deb
forgecue-gnome-0.6.4-1.fc44.x86_64.rpm
forgecue-kde-0.6.4-1.fc44.x86_64.rpm
forgecue-gnome-0.6.4-linux-x86_64.tar.gz
forgecue-kde-0.6.4-linux-x86_64.tar.gz";
        let output = rewrite_readme_version_urls(input, "0.7.0")?;
        assert!(!output.contains("0.6.4"));
        assert!(output.contains("ForgeCue-0.7.0-macos.dmg"));
        assert!(output.contains("forgecue-gnome_0.7.0_amd64.deb"));
        assert!(output.contains("forgecue-kde_0.7.0_amd64.deb"));
        assert!(output.contains("forgecue-gnome-0.7.0-1.fc44.x86_64.rpm"));
        assert!(output.contains("forgecue-kde-0.7.0-1.fc44.x86_64.rpm"));
        assert!(output.contains("forgecue-gnome-0.7.0-linux-x86_64.tar.gz"));
        assert!(output.contains("forgecue-kde-0.7.0-linux-x86_64.tar.gz"));
        Ok(())
    }
}
