//! Scoop bucket manifest generator for `forgecue` (desktop portable) and `forgecue-cli`.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use clap::Args;
use serde::Serialize;
use serde_json::ser::{PrettyFormatter, Serializer};

use crate::checksums::{
    non_empty_path, normalize_version, parse_bool_flag, parse_checksums_file, require_checksum,
};

#[derive(Debug, Args)]
pub(crate) struct ScoopArgs {
    #[arg(long)]
    pub version: String,

    #[arg(long, default_value = "")]
    pub checksums: String,

    #[arg(long, default_value = "")]
    pub output: String,

    #[arg(long, default_value = "0", action = clap::ArgAction::Set, value_parser = parse_bool_flag)]
    pub sample: bool,

    #[arg(long, default_value = "0", action = clap::ArgAction::Set, value_parser = parse_bool_flag)]
    pub dry_run: bool,

    #[arg(long, default_value = "KaranocaVe/forgecue")]
    pub repo: String,
}

#[derive(Debug, Serialize)]
struct ScoopArchEntry {
    url: String,
    hash: String,
}

#[derive(Debug, Serialize)]
struct ScoopArchitectures {
    #[serde(rename = "64bit")]
    x64: ScoopArchEntry,
    arm64: ScoopArchEntry,
}

#[derive(Debug, Serialize)]
struct ScoopCheckver {
    github: String,
}

#[derive(Debug, Serialize)]
struct ScoopAutoupdateUrl {
    url: String,
}

#[derive(Debug, Serialize)]
struct ScoopAutoupdateArch {
    #[serde(rename = "64bit")]
    x64: ScoopAutoupdateUrl,
    arm64: ScoopAutoupdateUrl,
}

#[derive(Debug, Serialize)]
struct ScoopAutoupdate {
    architecture: ScoopAutoupdateArch,
    hash: ScoopAutoupdateUrl,
}

#[derive(Debug, Serialize)]
struct ScoopDesktopManifest {
    version: String,
    description: &'static str,
    homepage: String,
    license: &'static str,
    notes: Vec<&'static str>,
    architecture: ScoopArchitectures,
    shortcuts: Vec<[&'static str; 2]>,
    checkver: ScoopCheckver,
    autoupdate: ScoopAutoupdate,
}

#[derive(Debug, Serialize)]
struct ScoopCliManifest {
    version: String,
    description: &'static str,
    homepage: String,
    license: &'static str,
    architecture: ScoopArchitectures,
    bin: &'static str,
    checkver: ScoopCheckver,
    autoupdate: ScoopAutoupdate,
}

pub(crate) fn run(args: &ScoopArgs) -> Result<(), String> {
    let ver = normalize_version(&args.version)?;
    let output = non_empty_path(&args.output);
    if !args.dry_run && output.is_none() {
        return Err("output is required unless dry_run=1".to_string());
    }

    let checksums_path = non_empty_path(&args.checksums);
    let use_sample = args.sample || (args.dry_run && checksums_path.is_none());
    if checksums_path.is_none() && !use_sample {
        return Err("checksums is required unless sample=1 or dry_run=1".to_string());
    }

    let checksums = match checksums_path {
        Some(path) => parse_checksums_file(path)?,
        None => BTreeMap::new(),
    };

    let files = build_manifests(&ver, &checksums, use_sample, &args.repo)?;

    if args.dry_run {
        let root = output.unwrap_or_else(|| Path::new("."));
        println!(
            "[dry-run] Validated {} Scoop manifests for v{ver}:",
            files.len()
        );
        for (rel_path, content) in &files {
            println!(
                "  - {} ({} lines)",
                root.join(rel_path).display(),
                content.lines().count()
            );
        }
        return Ok(());
    }

    let out_dir = output.ok_or_else(|| "output directory missing".to_string())?;
    fs::create_dir_all(out_dir)
        .map_err(|err| format!("failed to create {}: {err}", out_dir.display()))?;
    for (rel_path, content) in &files {
        let target = out_dir.join(rel_path);
        fs::write(&target, content)
            .map_err(|err| format!("failed to write {}: {err}", target.display()))?;
        println!("Wrote {}", target.display());
    }
    Ok(())
}

fn to_pretty_json_4<T: Serialize>(value: &T) -> Result<String, String> {
    let mut buf = Vec::new();
    let formatter = PrettyFormatter::with_indent(b"    ");
    let mut ser = Serializer::with_formatter(&mut buf, formatter);
    value
        .serialize(&mut ser)
        .map_err(|err| format!("failed to serialize Scoop JSON: {err}"))?;
    buf.push(b'\n');
    String::from_utf8(buf).map_err(|err| format!("Scoop JSON is not valid UTF-8: {err}"))
}

pub(crate) fn build_manifests(
    ver: &str,
    checksums: &BTreeMap<String, String>,
    use_sample: bool,
    repo: &str,
) -> Result<BTreeMap<PathBuf, String>, String> {
    let repo_url = format!("https://github.com/{repo}");
    let base_url = format!("{repo_url}/releases/download/v{ver}");

    let app_manifest = ScoopDesktopManifest {
        version: ver.to_string(),
        description: "Native Windows 11 developer notification inbox for Git forges, issue trackers, alerts, and feeds.",
        homepage: repo_url.clone(),
        license: "MIT",
        notes: vec![
            "Built-in Velopack auto-updates are automatically disabled for Scoop installations.",
            "Update ForgeCue using: scoop update forgecue",
        ],
        architecture: ScoopArchitectures {
            x64: ScoopArchEntry {
                url: format!("{base_url}/ForgeCue-win-x64-Portable.zip"),
                hash: require_checksum(
                    checksums,
                    "ForgeCue-win-x64-Portable.zip",
                    use_sample,
                    false,
                )?,
            },
            arm64: ScoopArchEntry {
                url: format!("{base_url}/ForgeCue-win-arm64-Portable.zip"),
                hash: require_checksum(
                    checksums,
                    "ForgeCue-win-arm64-Portable.zip",
                    use_sample,
                    false,
                )?,
            },
        },
        shortcuts: vec![["ForgeCue.exe", "ForgeCue"]],
        checkver: ScoopCheckver {
            github: repo_url.clone(),
        },
        autoupdate: ScoopAutoupdate {
            architecture: ScoopAutoupdateArch {
                x64: ScoopAutoupdateUrl {
                    url: format!(
                        "{repo_url}/releases/download/v$version/ForgeCue-win-x64-Portable.zip"
                    ),
                },
                arm64: ScoopAutoupdateUrl {
                    url: format!(
                        "{repo_url}/releases/download/v$version/ForgeCue-win-arm64-Portable.zip"
                    ),
                },
            },
            hash: ScoopAutoupdateUrl {
                url: "$baseurl/SHA256SUMS.txt".to_string(),
            },
        },
    };

    let cli_manifest = ScoopCliManifest {
        version: ver.to_string(),
        description: "Command-line interface for ForgeCue, the cross-platform Rust developer notification inbox.",
        homepage: repo_url.clone(),
        license: "MIT",
        architecture: ScoopArchitectures {
            x64: ScoopArchEntry {
                url: format!("{base_url}/forgecue-v{ver}-x86_64-pc-windows-msvc.zip"),
                hash: require_checksum(
                    checksums,
                    &format!("forgecue-v{ver}-x86_64-pc-windows-msvc.zip"),
                    use_sample,
                    false,
                )?,
            },
            arm64: ScoopArchEntry {
                url: format!("{base_url}/forgecue-v{ver}-aarch64-pc-windows-msvc.zip"),
                hash: require_checksum(
                    checksums,
                    &format!("forgecue-v{ver}-aarch64-pc-windows-msvc.zip"),
                    use_sample,
                    false,
                )?,
            },
        },
        bin: "forgecue.exe",
        checkver: ScoopCheckver {
            github: repo_url.clone(),
        },
        autoupdate: ScoopAutoupdate {
            architecture: ScoopAutoupdateArch {
                x64: ScoopAutoupdateUrl {
                    url: format!(
                        "{repo_url}/releases/download/v$version/forgecue-v$version-x86_64-pc-windows-msvc.zip"
                    ),
                },
                arm64: ScoopAutoupdateUrl {
                    url: format!(
                        "{repo_url}/releases/download/v$version/forgecue-v$version-aarch64-pc-windows-msvc.zip"
                    ),
                },
            },
            hash: ScoopAutoupdateUrl {
                url: "$baseurl/SHA256SUMS.txt".to_string(),
            },
        },
    };

    let mut files = BTreeMap::new();
    files.insert(
        PathBuf::from("forgecue.json"),
        to_pretty_json_4(&app_manifest)?,
    );
    files.insert(
        PathBuf::from("forgecue-cli.json"),
        to_pretty_json_4(&cli_manifest)?,
    );
    Ok(files)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;
    use tempfile::TempDir;

    #[test]
    fn generates_valid_scoop_json_with_lowercase_hashes() -> Result<(), String> {
        let tmp = TempDir::new().map_err(|e| e.to_string())?;
        let sums = tmp.path().join("SHA256SUMS.txt");
        let sha1 = "AA".repeat(32);
        let sha2 = "BB".repeat(32);
        let sha3 = "CC".repeat(32);
        let sha4 = "DD".repeat(32);
        fs::write(
            &sums,
            format!(
                "{sha1}  ForgeCue-win-x64-Portable.zip\n\
                 {sha2}  ForgeCue-win-arm64-Portable.zip\n\
                 {sha3}  forgecue-v0.6.4-x86_64-pc-windows-msvc.zip\n\
                 {sha4}  forgecue-v0.6.4-aarch64-pc-windows-msvc.zip\n"
            ),
        )
        .map_err(|e| e.to_string())?;

        let out_dir = tmp.path().join("scoop");
        run(&ScoopArgs {
            version: "0.6.4".to_string(),
            checksums: sums.display().to_string(),
            output: out_dir.display().to_string(),
            sample: false,
            dry_run: false,
            repo: "KaranocaVe/forgecue".to_string(),
        })?;

        let app: Value = serde_json::from_str(
            &fs::read_to_string(out_dir.join("forgecue.json")).map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;
        assert_eq!(app["version"], "0.6.4");
        assert_eq!(
            app["architecture"]["64bit"]["hash"],
            sha1.to_ascii_lowercase()
        );
        assert_eq!(
            app["architecture"]["arm64"]["hash"],
            sha2.to_ascii_lowercase()
        );

        let cli: Value = serde_json::from_str(
            &fs::read_to_string(out_dir.join("forgecue-cli.json")).map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;
        assert_eq!(cli["bin"], "forgecue.exe");
        assert_eq!(
            cli["architecture"]["64bit"]["hash"],
            sha3.to_ascii_lowercase()
        );
        assert_eq!(
            cli["architecture"]["arm64"]["hash"],
            sha4.to_ascii_lowercase()
        );
        Ok(())
    }

    #[test]
    fn sample_mode_generates_distinct_deterministic_hashes() -> Result<(), String> {
        let files = build_manifests("0.6.4", &BTreeMap::new(), true, "KaranocaVe/forgecue")?;
        let app: Value = serde_json::from_str(
            files
                .get(&PathBuf::from("forgecue.json"))
                .ok_or_else(|| "missing forgecue.json".to_string())?,
        )
        .map_err(|e| e.to_string())?;
        let h64 = app["architecture"]["64bit"]["hash"]
            .as_str()
            .ok_or_else(|| "missing 64bit hash".to_string())?;
        let harm = app["architecture"]["arm64"]["hash"]
            .as_str()
            .ok_or_else(|| "missing arm64 hash".to_string())?;
        assert_eq!(h64.len(), 64);
        assert_ne!(h64, harm);
        Ok(())
    }
}
