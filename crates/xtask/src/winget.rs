//! WinGet 1.12.0 multi-file manifest generator for `KaranocaVe.ForgeCue` and `KaranocaVe.ForgeCue.CLI`.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use clap::Args;

use crate::checksums::{
    non_empty_path, normalize_date, normalize_version, parse_bool_flag, parse_checksums_file,
    require_checksum,
};

const MANIFEST_VERSION: &str = "1.12.0";

#[derive(Debug, Args)]
pub(crate) struct WinGetArgs {
    #[arg(long)]
    pub version: String,

    #[arg(long, default_value = "")]
    pub checksums: String,

    #[arg(long, default_value = "")]
    pub output: String,

    #[arg(long, default_value = "")]
    pub release_date: String,

    #[arg(long, default_value = "0", action = clap::ArgAction::Set, value_parser = parse_bool_flag)]
    pub sample: bool,

    #[arg(long, default_value = "0", action = clap::ArgAction::Set, value_parser = parse_bool_flag)]
    pub dry_run: bool,

    #[arg(long, default_value = "KaranocaVe/forgecue")]
    pub repo: String,
}

pub(crate) fn run(args: &WinGetArgs) -> Result<(), String> {
    let ver = normalize_version(&args.version)?;
    let release_date = normalize_date(&args.release_date)?;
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

    let files = build_manifests(
        &ver,
        &checksums,
        release_date.as_deref(),
        use_sample,
        &args.repo,
    )?;

    if args.dry_run {
        let root = output.unwrap_or_else(|| Path::new("."));
        println!(
            "[dry-run] Validated {} WinGet {MANIFEST_VERSION} manifests for v{ver}:",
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
    for (rel_path, content) in &files {
        let target = out_dir.join(rel_path);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)
                .map_err(|err| format!("failed to create directory {}: {err}", parent.display()))?;
        }
        fs::write(&target, content)
            .map_err(|err| format!("failed to write {}: {err}", target.display()))?;
        println!("Wrote {}", target.display());
    }
    Ok(())
}

fn render_version_manifest(package_id: &str, ver: &str) -> String {
    format!(
        "# yaml-language-server: $schema=https://aka.ms/winget-manifest.version.{MANIFEST_VERSION}.schema.json\n\
PackageIdentifier: {package_id}\n\
PackageVersion: {ver}\n\
DefaultLocale: en-US\n\
ManifestType: version\n\
ManifestVersion: {MANIFEST_VERSION}\n"
    )
}

pub(crate) fn build_manifests(
    ver: &str,
    checksums: &BTreeMap<String, String>,
    release_date: Option<&str>,
    use_sample: bool,
    repo: &str,
) -> Result<BTreeMap<PathBuf, String>, String> {
    let base_url = format!("https://github.com/{repo}/releases/download/v{ver}");
    let repo_url = format!("https://github.com/{repo}");
    let owner = repo.split('/').next().unwrap_or(repo);
    let publisher_url = format!("https://github.com/{owner}");
    let release_date_line = release_date
        .map(|d| format!("ReleaseDate: {d}\n"))
        .unwrap_or_default();

    let app_x64_sha = require_checksum(checksums, "ForgeCue-win-x64-Setup.exe", use_sample, true)?;
    let app_arm64_sha =
        require_checksum(checksums, "ForgeCue-win-arm64-Setup.exe", use_sample, true)?;
    let cli_x64_sha = require_checksum(
        checksums,
        &format!("forgecue-v{ver}-x86_64-pc-windows-msvc.zip"),
        use_sample,
        true,
    )?;
    let cli_arm64_sha = require_checksum(
        checksums,
        &format!("forgecue-v{ver}-aarch64-pc-windows-msvc.zip"),
        use_sample,
        true,
    )?;

    let app_dir = PathBuf::from("manifests/k/KaranocaVe/ForgeCue").join(ver);
    let cli_dir = PathBuf::from("manifests/k/KaranocaVe/ForgeCue/CLI").join(ver);

    let mv = MANIFEST_VERSION;
    let mut files = BTreeMap::new();
    files.insert(
        app_dir.join("KaranocaVe.ForgeCue.yaml"),
        render_version_manifest("KaranocaVe.ForgeCue", ver),
    );
    files.insert(
        app_dir.join("KaranocaVe.ForgeCue.installer.yaml"),
        format!(
            r"# yaml-language-server: $schema=https://aka.ms/winget-manifest.installer.{mv}.schema.json
PackageIdentifier: KaranocaVe.ForgeCue
PackageVersion: {ver}
Platform:
  - Windows.Desktop
MinimumOSVersion: 10.0.19041.0
InstallerType: exe
Scope: user
InstallModes:
  - interactive
  - silent
  - silentWithProgress
InstallerSwitches:
  Silent: --silent
  SilentWithProgress: --silent
UpgradeBehavior: install
{release_date_line}AppsAndFeaturesEntries:
  - DisplayName: ForgeCue
    Publisher: KaranocaVe
Installers:
  - Architecture: x64
    InstallerUrl: {base_url}/ForgeCue-win-x64-Setup.exe
    InstallerSha256: {app_x64_sha}
  - Architecture: arm64
    InstallerUrl: {base_url}/ForgeCue-win-arm64-Setup.exe
    InstallerSha256: {app_arm64_sha}
ManifestType: installer
ManifestVersion: {mv}
"
        ),
    );
    files.insert(
        app_dir.join("KaranocaVe.ForgeCue.locale.en-US.yaml"),
        format!(
            r"# yaml-language-server: $schema=https://aka.ms/winget-manifest.defaultLocale.{mv}.schema.json
PackageIdentifier: KaranocaVe.ForgeCue
PackageVersion: {ver}
PackageLocale: en-US
Publisher: KaranocaVe
PublisherUrl: {publisher_url}
PublisherSupportUrl: {repo_url}/issues
PrivacyUrl: {repo_url}/blob/main/PRIVACY.md
Author: KaranocaVe
PackageName: ForgeCue
PackageUrl: {repo_url}
License: MIT
LicenseUrl: {repo_url}/blob/main/LICENSE
Copyright: Copyright (c) KaranocaVe
CopyrightUrl: {repo_url}/blob/main/LICENSE
ShortDescription: Native Windows 11 developer notification inbox for Git forges, issue trackers, alerts, and feeds.
Description: |-
  ForgeCue is an open-source, cross-platform Git forge notification client powered by a shared Rust Core with a truly native Windows 11 Fluent 2 / WinUI 3 interface.
  Aggregate pull requests, issues, code reviews, Sentry alerts, Linear tasks, Gotify/ntfy relays, and Atom/RSS feeds across 15 built-in providers without Electron overhead.
Moniker: forgecue
Tags:
  - bitbucket
  - developer-tools
  - feed
  - forge
  - gitea
  - github
  - gitlab
  - gotify
  - linear
  - notifications
  - rust
  - sentry
  - winui
ReleaseNotesUrl: {repo_url}/releases/tag/v{ver}
ManifestType: defaultLocale
ManifestVersion: {mv}
"
        ),
    );
    files.insert(
        app_dir.join("KaranocaVe.ForgeCue.locale.zh-CN.yaml"),
        format!(
            r"# yaml-language-server: $schema=https://aka.ms/winget-manifest.locale.{mv}.schema.json
PackageIdentifier: KaranocaVe.ForgeCue
PackageVersion: {ver}
PackageLocale: zh-CN
Publisher: KaranocaVe
PublisherUrl: {publisher_url}
PublisherSupportUrl: {repo_url}/issues
PrivacyUrl: {repo_url}/blob/main/PRIVACY.md
Author: KaranocaVe
PackageName: ForgeCue
PackageUrl: {repo_url}
License: MIT
LicenseUrl: {repo_url}/blob/main/LICENSE
ShortDescription: 基于共享 Rust 核心与原生 Windows 11 Fluent 2 界面的统一开发者通知收件箱。
Description: |-
  ForgeCue 是一款开源跨平台代码托管通知客户端，由共享 Rust 核心驱动并提供原生 Windows 11 Fluent 2 / WinUI 3 体验。
  在一个原生收件箱中聚合 GitHub、GitLab、Gitea、Linear、Sentry、Gotify、ntfy 与 Atom/RSS 订阅源等 15 种开发者通知来源，无需 Electron 运行时开销。
Tags:
  - 开发者工具
  - 通知
  - 代码托管
  - github
  - gitlab
  - gitea
  - rust
  - winui
ReleaseNotesUrl: {repo_url}/releases/tag/v{ver}
ManifestType: locale
ManifestVersion: {mv}
"
        ),
    );
    files.insert(
        cli_dir.join("KaranocaVe.ForgeCue.CLI.yaml"),
        render_version_manifest("KaranocaVe.ForgeCue.CLI", ver),
    );
    files.insert(
        cli_dir.join("KaranocaVe.ForgeCue.CLI.installer.yaml"),
        format!(
            r"# yaml-language-server: $schema=https://aka.ms/winget-manifest.installer.{mv}.schema.json
PackageIdentifier: KaranocaVe.ForgeCue.CLI
PackageVersion: {ver}
InstallerType: zip
NestedInstallerType: portable
NestedInstallerFiles:
  - RelativeFilePath: forgecue.exe
    PortableCommandAlias: forgecue
Scope: user
UpgradeBehavior: install
Commands:
  - forgecue
{release_date_line}Installers:
  - Architecture: x64
    InstallerUrl: {base_url}/forgecue-v{ver}-x86_64-pc-windows-msvc.zip
    InstallerSha256: {cli_x64_sha}
  - Architecture: arm64
    InstallerUrl: {base_url}/forgecue-v{ver}-aarch64-pc-windows-msvc.zip
    InstallerSha256: {cli_arm64_sha}
ManifestType: installer
ManifestVersion: {mv}
"
        ),
    );
    files.insert(
        cli_dir.join("KaranocaVe.ForgeCue.CLI.locale.en-US.yaml"),
        format!(
            r"# yaml-language-server: $schema=https://aka.ms/winget-manifest.defaultLocale.{mv}.schema.json
PackageIdentifier: KaranocaVe.ForgeCue.CLI
PackageVersion: {ver}
PackageLocale: en-US
Publisher: KaranocaVe
PublisherUrl: {publisher_url}
PublisherSupportUrl: {repo_url}/issues
PrivacyUrl: {repo_url}/blob/main/PRIVACY.md
Author: KaranocaVe
PackageName: ForgeCue CLI
PackageUrl: {repo_url}
License: MIT
LicenseUrl: {repo_url}/blob/main/LICENSE
Copyright: Copyright (c) KaranocaVe
CopyrightUrl: {repo_url}/blob/main/LICENSE
ShortDescription: Command-line interface for ForgeCue, the cross-platform Rust developer notification inbox.
Description: |-
  ForgeCue CLI (forgecue) provides headless synchronization, querying, filtering, account enrollment, and bulk notification actions across 15 developer notification providers.
  Built on the shared ForgeCue Rust Core with OS credential storage and strict portable JSON configuration validation.
Moniker: forgecue-cli
Tags:
  - cli
  - developer-tools
  - forge
  - gitea
  - github
  - gitlab
  - notifications
  - rust
ReleaseNotesUrl: {repo_url}/releases/tag/v{ver}
ManifestType: defaultLocale
ManifestVersion: {mv}
"
        ),
    );
    files.insert(
        cli_dir.join("KaranocaVe.ForgeCue.CLI.locale.zh-CN.yaml"),
        format!(
            r"# yaml-language-server: $schema=https://aka.ms/winget-manifest.locale.{mv}.schema.json
PackageIdentifier: KaranocaVe.ForgeCue.CLI
PackageVersion: {ver}
PackageLocale: zh-CN
Publisher: KaranocaVe
PublisherUrl: {publisher_url}
PublisherSupportUrl: {repo_url}/issues
PrivacyUrl: {repo_url}/blob/main/PRIVACY.md
Author: KaranocaVe
PackageName: ForgeCue CLI
PackageUrl: {repo_url}
License: MIT
LicenseUrl: {repo_url}/blob/main/LICENSE
ShortDescription: ForgeCue 跨平台 Rust 开发者通知收件箱命令行工具。
Description: |-
  ForgeCue CLI（forgecue）面向 15 种开发者通知源提供无头同步、查询筛选、账号接入与批量已读/完成操作。
  基于共享 ForgeCue Rust 核心构建，支持系统安全凭据库与严格的可移植 JSON 配置校验。
Tags:
  - 命令行
  - 开发者工具
  - 通知
  - github
  - gitlab
  - rust
ReleaseNotesUrl: {repo_url}/releases/tag/v{ver}
ManifestType: locale
ManifestVersion: {mv}
"
        ),
    );

    Ok(files)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;
    use yaml_rust2::YamlLoader;

    #[test]
    fn dry_run_generates_eight_valid_yaml_manifests() -> Result<(), String> {
        let files = build_manifests(
            "0.6.4",
            &BTreeMap::new(),
            Some("2026-12-29"),
            true,
            "KaranocaVe/forgecue",
        )?;
        assert_eq!(files.len(), 8);
        for (path, content) in &files {
            let docs = YamlLoader::load_from_str(content)
                .map_err(|err| format!("YAML error in {}: {err}", path.display()))?;
            assert_eq!(docs.len(), 1);
            assert!(docs[0].as_hash().is_some());
        }
        let installer = files
            .get(&PathBuf::from(
                "manifests/k/KaranocaVe/ForgeCue/0.6.4/KaranocaVe.ForgeCue.installer.yaml",
            ))
            .ok_or_else(|| "missing installer manifest".to_string())?;
        assert!(installer.contains("ReleaseDate: 2026-12-29"));
        assert!(installer.contains("DisplayName: ForgeCue"));
        assert!(installer.contains("Publisher: KaranocaVe"));
        assert!(!installer.contains("DisplayVersion:"));

        for locale_rel in [
            "manifests/k/KaranocaVe/ForgeCue/0.6.4/KaranocaVe.ForgeCue.locale.en-US.yaml",
            "manifests/k/KaranocaVe/ForgeCue/0.6.4/KaranocaVe.ForgeCue.locale.zh-CN.yaml",
            "manifests/k/KaranocaVe/ForgeCue/CLI/0.6.4/KaranocaVe.ForgeCue.CLI.locale.en-US.yaml",
            "manifests/k/KaranocaVe/ForgeCue/CLI/0.6.4/KaranocaVe.ForgeCue.CLI.locale.zh-CN.yaml",
        ] {
            let locale = files
                .get(&PathBuf::from(locale_rel))
                .ok_or_else(|| format!("missing locale manifest: {locale_rel}"))?;
            assert!(
                locale.contains(
                    "PrivacyUrl: https://github.com/KaranocaVe/forgecue/blob/main/PRIVACY.md"
                ),
                "missing PrivacyUrl in {locale_rel}"
            );
        }
        Ok(())
    }

    #[test]
    fn writes_manifests_with_uppercase_checksums_from_file() -> Result<(), String> {
        let tmp = TempDir::new().map_err(|e| e.to_string())?;
        let sums_path = tmp.path().join("SHA256SUMS.txt");
        let sha1 = "a1".repeat(32);
        let sha2 = "b2".repeat(32);
        let sha3 = "c3".repeat(32);
        let sha4 = "d4".repeat(32);
        let sums_content = format!(
            "{sha1}  ForgeCue-win-x64-Setup.exe\n\
             {sha2}  ForgeCue-win-arm64-Setup.exe\n\
             {sha3}  forgecue-v0.6.4-x86_64-pc-windows-msvc.zip\n\
             {sha4}  forgecue-v0.6.4-aarch64-pc-windows-msvc.zip\n"
        );
        fs::write(&sums_path, sums_content).map_err(|e| e.to_string())?;

        let out_dir = tmp.path().join("out");
        let args = WinGetArgs {
            version: "v0.6.4".to_string(),
            checksums: sums_path.display().to_string(),
            output: out_dir.display().to_string(),
            release_date: "2026-12-29".to_string(),
            sample: false,
            dry_run: false,
            repo: "KaranocaVe/forgecue".to_string(),
        };
        run(&args)?;

        let app_inst = fs::read_to_string(
            out_dir
                .join("manifests/k/KaranocaVe/ForgeCue/0.6.4/KaranocaVe.ForgeCue.installer.yaml"),
        )
        .map_err(|e| e.to_string())?;
        assert!(app_inst.contains(&format!("InstallerSha256: {}", sha1.to_ascii_uppercase())));
        assert!(app_inst.contains(&format!("InstallerSha256: {}", sha2.to_ascii_uppercase())));

        let cli_inst = fs::read_to_string(out_dir.join(
            "manifests/k/KaranocaVe/ForgeCue/CLI/0.6.4/KaranocaVe.ForgeCue.CLI.installer.yaml",
        ))
        .map_err(|e| e.to_string())?;
        assert!(cli_inst.contains(&format!("InstallerSha256: {}", sha3.to_ascii_uppercase())));
        assert!(cli_inst.contains(&format!("InstallerSha256: {}", sha4.to_ascii_uppercase())));
        Ok(())
    }

    #[test]
    fn fails_when_checksum_missing_without_sample() {
        let res = build_manifests(
            "0.6.4",
            &BTreeMap::new(),
            None,
            false,
            "KaranocaVe/forgecue",
        );
        assert!(res.is_err());
    }
}
