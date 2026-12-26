#!/usr/bin/env python3
"""Generate WinGet (schema 1.28.0) multi-file manifests for ForgeCue and ForgeCue CLI.

Generates:
  - manifests/k/KaranocaVe/ForgeCue/<ver>/
      KaranocaVe.ForgeCue.yaml
      KaranocaVe.ForgeCue.installer.yaml
      KaranocaVe.ForgeCue.locale.en-US.yaml
      KaranocaVe.ForgeCue.locale.zh-CN.yaml
  - manifests/k/KaranocaVe/ForgeCue/CLI/<ver>/
      KaranocaVe.ForgeCue.CLI.yaml
      KaranocaVe.ForgeCue.CLI.installer.yaml
      KaranocaVe.ForgeCue.CLI.locale.en-US.yaml
      KaranocaVe.ForgeCue.CLI.locale.zh-CN.yaml
"""

from __future__ import annotations

import argparse
import hashlib
import re
import sys
from pathlib import Path

MANIFEST_VERSION = "1.28.0"
DEFAULT_REPO = "KaranocaVe/forgecue"
SHA256_RE = re.compile(r"^[0-9A-Fa-f]{64}$")
VERSION_RE = re.compile(r"^[0-9]+(\.[0-9]+){1,3}(-[0-9A-Za-z.-]+)?$")
DATE_RE = re.compile(r"^[0-9]{4}-[0-9]{2}-[0-9]{2}$")


def normalize_version(raw: str) -> str:
    ver = raw.strip()
    if ver.startswith(("v", "V")):
        ver = ver[1:]
    if not VERSION_RE.match(ver):
        raise ValueError(f"Invalid version string: {raw!r} (expected e.g. 0.6.0)")
    return ver


def parse_checksums(path: Path) -> dict[str, str]:
    checksums: dict[str, str] = {}
    for line_no, raw_line in enumerate(path.read_text(encoding="utf-8").splitlines(), start=1):
        line = raw_line.strip()
        if not line or line.startswith("#"):
            continue
        parts = line.split(maxsplit=1)
        if len(parts) != 2:
            raise ValueError(f"{path}:{line_no}: malformed checksum line: {raw_line!r}")
        digest, filename = parts[0].strip(), parts[1].strip()
        if filename.startswith("*"):
            filename = filename[1:]
        if not SHA256_RE.match(digest):
            raise ValueError(f"{path}:{line_no}: invalid SHA256 digest: {digest!r}")
        basename = Path(filename.replace("\\", "/")).name
        checksums[basename] = digest.upper()
    return checksums


def sample_sha256(seed: str) -> str:
    return hashlib.sha256(seed.encode("utf-8")).hexdigest().upper()


def require_checksum(checksums: dict[str, str], filename: str, use_sample: bool) -> str:
    if filename in checksums:
        return checksums[filename].upper()
    if use_sample:
        return sample_sha256(f"forgecue-sample:{filename}")
    raise KeyError(f"Missing required artifact in checksums file: {filename}")


def render_version_manifest(package_id: str, version: str) -> str:
    return (
        f"# yaml-language-server: $schema=https://aka.ms/winget-manifest.version.{MANIFEST_VERSION}.schema.json\n"
        "\n"
        f"PackageIdentifier: {package_id}\n"
        f"PackageVersion: {version}\n"
        "DefaultLocale: en-US\n"
        "ManifestType: version\n"
        f"ManifestVersion: {MANIFEST_VERSION}\n"
    )


def render_app_installer_manifest(
    version: str,
    repo: str,
    x64_sha256: str,
    arm64_sha256: str,
    release_date: str | None,
) -> str:
    base_url = f"https://github.com/{repo}/releases/download/v{version}"
    release_date_line = f"ReleaseDate: {release_date}\n" if release_date else ""
    return (
        f"# yaml-language-server: $schema=https://aka.ms/winget-manifest.installer.{MANIFEST_VERSION}.schema.json\n"
        "\n"
        "PackageIdentifier: KaranocaVe.ForgeCue\n"
        f"PackageVersion: {version}\n"
        "Platform:\n"
        "  - Windows.Desktop\n"
        "MinimumOSVersion: 10.0.19041.0\n"
        "InstallerType: exe\n"
        "Scope: user\n"
        "InstallModes:\n"
        "  - interactive\n"
        "  - silent\n"
        "  - silentWithProgress\n"
        "InstallerSwitches:\n"
        "  Silent: --silent\n"
        "  SilentWithProgress: --silent\n"
        "UpgradeBehavior: install\n"
        f"{release_date_line}"
        "AppsAndFeaturesEntries:\n"
        "  - DisplayName: ForgeCue\n"
        "    Publisher: KaranocaVe\n"
        f"    DisplayVersion: {version}\n"
        "Installers:\n"
        "  - Architecture: x64\n"
        f"    InstallerUrl: {base_url}/ForgeCue-win-x64-Setup.exe\n"
        f"    InstallerSha256: {x64_sha256}\n"
        "  - Architecture: arm64\n"
        f"    InstallerUrl: {base_url}/ForgeCue-win-arm64-Setup.exe\n"
        f"    InstallerSha256: {arm64_sha256}\n"
        "ManifestType: installer\n"
        f"ManifestVersion: {MANIFEST_VERSION}\n"
    )


def render_app_locale_en(version: str, repo: str) -> str:
    repo_url = f"https://github.com/{repo}"
    publisher_url = f"https://github.com/{repo.split('/', 1)[0]}"
    return (
        f"# yaml-language-server: $schema=https://aka.ms/winget-manifest.defaultLocale.{MANIFEST_VERSION}.schema.json\n"
        "\n"
        "PackageIdentifier: KaranocaVe.ForgeCue\n"
        f"PackageVersion: {version}\n"
        "PackageLocale: en-US\n"
        "Publisher: KaranocaVe\n"
        f"PublisherUrl: {publisher_url}\n"
        f"PublisherSupportUrl: {repo_url}/issues\n"
        "Author: KaranocaVe\n"
        "PackageName: ForgeCue\n"
        f"PackageUrl: {repo_url}\n"
        "License: MIT\n"
        f"LicenseUrl: {repo_url}/blob/main/LICENSE\n"
        "Copyright: Copyright (c) KaranocaVe\n"
        f"CopyrightUrl: {repo_url}/blob/main/LICENSE\n"
        "ShortDescription: Native Windows 11 developer notification inbox for Git forges, issue trackers, alerts, and feeds.\n"
        "Description: |-\n"
        "  ForgeCue is an open-source, cross-platform Git forge notification client powered by a shared Rust Core with a truly native Windows 11 Fluent 2 / WinUI 3 interface.\n"
        "  Aggregate pull requests, issues, code reviews, Sentry alerts, Linear tasks, Gotify/ntfy relays, and Atom/RSS feeds across 15 built-in providers without Electron overhead.\n"
        "Moniker: forgecue\n"
        "Tags:\n"
        "  - bitbucket\n"
        "  - developer-tools\n"
        "  - feed\n"
        "  - forge\n"
        "  - gitea\n"
        "  - github\n"
        "  - gitlab\n"
        "  - gotify\n"
        "  - linear\n"
        "  - notifications\n"
        "  - rust\n"
        "  - sentry\n"
        "  - winui\n"
        f"ReleaseNotesUrl: {repo_url}/releases/tag/v{version}\n"
        "ManifestType: defaultLocale\n"
        f"ManifestVersion: {MANIFEST_VERSION}\n"
    )


def render_app_locale_zh(version: str, repo: str) -> str:
    repo_url = f"https://github.com/{repo}"
    publisher_url = f"https://github.com/{repo.split('/', 1)[0]}"
    return (
        f"# yaml-language-server: $schema=https://aka.ms/winget-manifest.locale.{MANIFEST_VERSION}.schema.json\n"
        "\n"
        "PackageIdentifier: KaranocaVe.ForgeCue\n"
        f"PackageVersion: {version}\n"
        "PackageLocale: zh-CN\n"
        "Publisher: KaranocaVe\n"
        f"PublisherUrl: {publisher_url}\n"
        f"PublisherSupportUrl: {repo_url}/issues\n"
        "Author: KaranocaVe\n"
        "PackageName: ForgeCue\n"
        f"PackageUrl: {repo_url}\n"
        "License: MIT\n"
        f"LicenseUrl: {repo_url}/blob/main/LICENSE\n"
        "ShortDescription: 基于共享 Rust 核心与原生 Windows 11 Fluent 2 界面的统一开发者通知收件箱。\n"
        "Description: |-\n"
        "  ForgeCue 是一款开源跨平台代码托管通知客户端，由共享 Rust 核心驱动并提供原生 Windows 11 Fluent 2 / WinUI 3 体验。\n"
        "  在一个原生收件箱中聚合 GitHub、GitLab、Gitea、Linear、Sentry、Gotify、ntfy 与 Atom/RSS 订阅源等 15 种开发者通知来源，无需 Electron 运行时开销。\n"
        "Tags:\n"
        "  - 开发者工具\n"
        "  - 通知\n"
        "  - 代码托管\n"
        "  - github\n"
        "  - gitlab\n"
        "  - gitea\n"
        "  - rust\n"
        "  - winui\n"
        f"ReleaseNotesUrl: {repo_url}/releases/tag/v{version}\n"
        "ManifestType: locale\n"
        f"ManifestVersion: {MANIFEST_VERSION}\n"
    )


def render_cli_installer_manifest(
    version: str,
    repo: str,
    x64_sha256: str,
    arm64_sha256: str,
    release_date: str | None,
) -> str:
    base_url = f"https://github.com/{repo}/releases/download/v{version}"
    release_date_line = f"ReleaseDate: {release_date}\n" if release_date else ""
    return (
        f"# yaml-language-server: $schema=https://aka.ms/winget-manifest.installer.{MANIFEST_VERSION}.schema.json\n"
        "\n"
        "PackageIdentifier: KaranocaVe.ForgeCue.CLI\n"
        f"PackageVersion: {version}\n"
        "InstallerType: zip\n"
        "NestedInstallerType: portable\n"
        "NestedInstallerFiles:\n"
        "  - RelativeFilePath: forgecue.exe\n"
        "    PortableCommandAlias: forgecue\n"
        "Scope: user\n"
        "UpgradeBehavior: install\n"
        "Commands:\n"
        "  - forgecue\n"
        f"{release_date_line}"
        "Installers:\n"
        "  - Architecture: x64\n"
        f"    InstallerUrl: {base_url}/forgecue-v{version}-x86_64-pc-windows-msvc.zip\n"
        f"    InstallerSha256: {x64_sha256}\n"
        "  - Architecture: arm64\n"
        f"    InstallerUrl: {base_url}/forgecue-v{version}-aarch64-pc-windows-msvc.zip\n"
        f"    InstallerSha256: {arm64_sha256}\n"
        "ManifestType: installer\n"
        f"ManifestVersion: {MANIFEST_VERSION}\n"
    )


def render_cli_locale_en(version: str, repo: str) -> str:
    repo_url = f"https://github.com/{repo}"
    publisher_url = f"https://github.com/{repo.split('/', 1)[0]}"
    return (
        f"# yaml-language-server: $schema=https://aka.ms/winget-manifest.defaultLocale.{MANIFEST_VERSION}.schema.json\n"
        "\n"
        "PackageIdentifier: KaranocaVe.ForgeCue.CLI\n"
        f"PackageVersion: {version}\n"
        "PackageLocale: en-US\n"
        "Publisher: KaranocaVe\n"
        f"PublisherUrl: {publisher_url}\n"
        f"PublisherSupportUrl: {repo_url}/issues\n"
        "Author: KaranocaVe\n"
        "PackageName: ForgeCue CLI\n"
        f"PackageUrl: {repo_url}\n"
        "License: MIT\n"
        f"LicenseUrl: {repo_url}/blob/main/LICENSE\n"
        "Copyright: Copyright (c) KaranocaVe\n"
        f"CopyrightUrl: {repo_url}/blob/main/LICENSE\n"
        "ShortDescription: Command-line interface for ForgeCue, the cross-platform Rust developer notification inbox.\n"
        "Description: |-\n"
        "  ForgeCue CLI (forgecue) provides headless synchronization, querying, filtering, account enrollment, and bulk notification actions across 15 developer notification providers.\n"
        "  Built on the shared ForgeCue Rust Core with OS credential storage and strict portable JSON configuration validation.\n"
        "Moniker: forgecue-cli\n"
        "Tags:\n"
        "  - cli\n"
        "  - developer-tools\n"
        "  - forge\n"
        "  - gitea\n"
        "  - github\n"
        "  - gitlab\n"
        "  - notifications\n"
        "  - rust\n"
        f"ReleaseNotesUrl: {repo_url}/releases/tag/v{version}\n"
        "ManifestType: defaultLocale\n"
        f"ManifestVersion: {MANIFEST_VERSION}\n"
    )


def render_cli_locale_zh(version: str, repo: str) -> str:
    repo_url = f"https://github.com/{repo}"
    publisher_url = f"https://github.com/{repo.split('/', 1)[0]}"
    return (
        f"# yaml-language-server: $schema=https://aka.ms/winget-manifest.locale.{MANIFEST_VERSION}.schema.json\n"
        "\n"
        "PackageIdentifier: KaranocaVe.ForgeCue.CLI\n"
        f"PackageVersion: {version}\n"
        "PackageLocale: zh-CN\n"
        "Publisher: KaranocaVe\n"
        f"PublisherUrl: {publisher_url}\n"
        f"PublisherSupportUrl: {repo_url}/issues\n"
        "Author: KaranocaVe\n"
        "PackageName: ForgeCue CLI\n"
        f"PackageUrl: {repo_url}\n"
        "License: MIT\n"
        f"LicenseUrl: {repo_url}/blob/main/LICENSE\n"
        "ShortDescription: ForgeCue 跨平台 Rust 开发者通知收件箱命令行工具。\n"
        "Description: |-\n"
        "  ForgeCue CLI（forgecue）面向 15 种开发者通知源提供无头同步、查询筛选、账号接入与批量已读/完成操作。\n"
        "  基于共享 ForgeCue Rust 核心构建，支持系统安全凭据库与严格的可移植 JSON 配置校验。\n"
        "Tags:\n"
        "  - 命令行\n"
        "  - 开发者工具\n"
        "  - 通知\n"
        "  - github\n"
        "  - gitlab\n"
        "  - rust\n"
        f"ReleaseNotesUrl: {repo_url}/releases/tag/v{version}\n"
        "ManifestType: locale\n"
        f"ManifestVersion: {MANIFEST_VERSION}\n"
    )


def build_manifests(
    version: str,
    repo: str,
    checksums: dict[str, str],
    use_sample: bool,
    release_date: str | None,
) -> dict[Path, str]:
    app_x64_sha = require_checksum(checksums, "ForgeCue-win-x64-Setup.exe", use_sample)
    app_arm64_sha = require_checksum(checksums, "ForgeCue-win-arm64-Setup.exe", use_sample)
    cli_x64_sha = require_checksum(checksums, f"forgecue-v{version}-x86_64-pc-windows-msvc.zip", use_sample)
    cli_arm64_sha = require_checksum(checksums, f"forgecue-v{version}-aarch64-pc-windows-msvc.zip", use_sample)

    app_dir = Path("manifests/k/KaranocaVe/ForgeCue") / version
    cli_dir = Path("manifests/k/KaranocaVe/ForgeCue/CLI") / version

    return {
        app_dir / "KaranocaVe.ForgeCue.yaml": render_version_manifest("KaranocaVe.ForgeCue", version),
        app_dir / "KaranocaVe.ForgeCue.installer.yaml": render_app_installer_manifest(
            version, repo, app_x64_sha, app_arm64_sha, release_date
        ),
        app_dir / "KaranocaVe.ForgeCue.locale.en-US.yaml": render_app_locale_en(version, repo),
        app_dir / "KaranocaVe.ForgeCue.locale.zh-CN.yaml": render_app_locale_zh(version, repo),
        cli_dir / "KaranocaVe.ForgeCue.CLI.yaml": render_version_manifest("KaranocaVe.ForgeCue.CLI", version),
        cli_dir / "KaranocaVe.ForgeCue.CLI.installer.yaml": render_cli_installer_manifest(
            version, repo, cli_x64_sha, cli_arm64_sha, release_date
        ),
        cli_dir / "KaranocaVe.ForgeCue.CLI.locale.en-US.yaml": render_cli_locale_en(version, repo),
        cli_dir / "KaranocaVe.ForgeCue.CLI.locale.zh-CN.yaml": render_cli_locale_zh(version, repo),
    }


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(
        description="Generate WinGet 1.28.0 multi-file manifests for KaranocaVe.ForgeCue and KaranocaVe.ForgeCue.CLI."
    )
    parser.add_argument("--version", required=True, help="Release version (e.g. 0.6.0 or v0.6.0)")
    parser.add_argument("--checksums", type=Path, help="Path to SHA256SUMS.txt")
    parser.add_argument("--output", type=Path, help="Output root directory (creates manifests/... inside)")
    parser.add_argument("--repo", default=DEFAULT_REPO, help=f"GitHub owner/repo (default: {DEFAULT_REPO})")
    parser.add_argument("--release-date", help="Optional release date in YYYY-MM-DD format")
    parser.add_argument(
        "--sample",
        action="store_true",
        help="Synthesize deterministic SHA256 checksums for testing when --checksums is omitted",
    )
    parser.add_argument(
        "--dry-run",
        action="store_true",
        help="Generate and validate manifests in memory without writing files",
    )
    args = parser.parse_args(argv)

    version = normalize_version(args.version)

    if args.release_date and not DATE_RE.match(args.release_date):
        parser.error("--release-date must be formatted as YYYY-MM-DD")

    if not args.dry_run and args.output is None:
        parser.error("--output is required unless --dry-run is specified")

    use_sample = args.sample or (args.dry_run and args.checksums is None)
    if args.checksums is None and not use_sample:
        parser.error("--checksums is required unless --sample or --dry-run is specified")

    checksums = parse_checksums(args.checksums) if args.checksums is not None else {}
    files = build_manifests(version, args.repo, checksums, use_sample, args.release_date)

    if args.dry_run:
        root = args.output or Path(".")
        print(f"[dry-run] Validated {len(files)} WinGet {MANIFEST_VERSION} manifests for v{version}:")
        for rel_path, content in files.items():
            print(f"  - {root / rel_path} ({len(content.splitlines())} lines)")
        return 0

    assert args.output is not None
    for rel_path, content in files.items():
        target = args.output / rel_path
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_text(content, encoding="utf-8", newline="\n")
        print(f"Wrote {target}")

    return 0


if __name__ == "__main__":
    try:
        raise SystemExit(main())
    except Exception as exc:
        print(f"error: {exc}", file=sys.stderr)
        raise SystemExit(1)
