#!/usr/bin/env python3
"""Generate ready-to-pack Chocolatey package sources for ForgeCue and ForgeCue CLI.

Generates:
  - <output>/forgecue/
      forgecue.nuspec
      tools/chocolateyinstall.ps1
      tools/chocolateyuninstall.ps1
  - <output>/forgecue-cli/
      forgecue-cli.nuspec
      tools/chocolateyinstall.ps1
"""

from __future__ import annotations

import argparse
import hashlib
import re
import sys
from pathlib import Path
from xml.sax.saxutils import escape as xml_escape

DEFAULT_REPO = "KaranocaVe/forgecue"
SHA256_RE = re.compile(r"^[0-9A-Fa-f]{64}$")
VERSION_RE = re.compile(r"^[0-9]+(\.[0-9]+){1,3}(-[0-9A-Za-z.-]+)?$")


def normalize_version(raw: str) -> str:
    ver = raw.strip()
    if ver.startswith(("v", "V")):
        ver = ver[1:]
    if not VERSION_RE.match(ver):
        raise ValueError(f"Invalid version string: {raw!r} (expected e.g. 0.6.0)")
    return ver


def to_choco_version(semver: str) -> str:
    """Convert SemVer prerelease dots (e.g. 0.6.0-rc.1) into NuGet 2.x-safe form (0.6.0-rc1)."""
    if "-" not in semver:
        return semver
    base, prerelease = semver.split("-", 1)
    safe_pre = re.sub(r"[^0-9A-Za-z-]", "", prerelease)
    return f"{base}-{safe_pre}" if safe_pre else base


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


def render_app_nuspec(version: str, choco_version: str, repo: str) -> str:
    repo_url = f"https://github.com/{repo}"
    tag_url = f"{repo_url}/releases/tag/v{version}"
    icon_url = f"https://raw.githubusercontent.com/{repo}/v{version}/assets/logo.png"
    description = (
        "ForgeCue is an open-source, cross-platform Git forge notification client powered by a shared Rust Core "
        "with a truly native Windows 11 Fluent 2 / WinUI 3 interface.\n\n"
        "Aggregate pull requests, issues, code reviews, Sentry alerts, Linear tasks, Gotify/ntfy relays, and "
        "Atom/RSS feeds across 15 built-in providers without Electron overhead.\n\n"
        "This Chocolatey package installs the self-contained Velopack portable distribution and creates a "
        "Start Menu shortcut. Built-in self-updates are automatically disabled so upgrades stay managed cleanly "
        "via `choco upgrade forgecue`."
    )
    return (
        '<?xml version="1.0" encoding="utf-8"?>\n'
        '<package xmlns="http://schemas.microsoft.com/packaging/2015/06/nuspec.xsd">\n'
        "  <metadata>\n"
        "    <id>forgecue</id>\n"
        f"    <version>{xml_escape(choco_version)}</version>\n"
        f"    <packageSourceUrl>{xml_escape(repo_url)}/tree/main/packaging/chocolatey</packageSourceUrl>\n"
        "    <owners>KaranocaVe</owners>\n"
        "    <title>ForgeCue</title>\n"
        "    <authors>KaranocaVe</authors>\n"
        f"    <projectUrl>{xml_escape(repo_url)}</projectUrl>\n"
        f"    <iconUrl>{xml_escape(icon_url)}</iconUrl>\n"
        "    <copyright>Copyright (c) KaranocaVe</copyright>\n"
        f"    <licenseUrl>{xml_escape(repo_url)}/blob/main/LICENSE</licenseUrl>\n"
        "    <requireLicenseAcceptance>false</requireLicenseAcceptance>\n"
        f"    <projectSourceUrl>{xml_escape(repo_url)}</projectSourceUrl>\n"
        f"    <docsUrl>{xml_escape(repo_url)}#readme</docsUrl>\n"
        f"    <bugTrackerUrl>{xml_escape(repo_url)}/issues</bugTrackerUrl>\n"
        "    <tags>forgecue github gitlab gitea linear sentry gotify ntfy notifications rust winui desktop</tags>\n"
        "    <summary>Native Windows 11 developer notification inbox for Git forges, issue trackers, alerts, and feeds.</summary>\n"
        f"    <description>{xml_escape(description)}</description>\n"
        f"    <releaseNotes>{xml_escape(tag_url)}</releaseNotes>\n"
        "  </metadata>\n"
        "  <files>\n"
        '    <file src="tools\\**" target="tools" />\n'
        "  </files>\n"
        "</package>\n"
    )


def render_app_install_ps1(version: str, repo: str, x64_sha256: str) -> str:
    url = f"https://github.com/{repo}/releases/download/v{version}/ForgeCue-win-x64-Portable.zip"
    return (
        "$ErrorActionPreference = 'Stop'\n"
        "\n"
        "$toolsDir = Split-Path -Parent $MyInvocation.MyCommand.Definition\n"
        "$appDir = Join-Path $toolsDir 'app'\n"
        "\n"
        "$packageArgs = @{\n"
        "    PackageName    = $env:ChocolateyPackageName\n"
        "    UnzipLocation  = $appDir\n"
        f"    Url64bit       = '{url}'\n"
        f"    Checksum64     = '{x64_sha256}'\n"
        "    ChecksumType64 = 'sha256'\n"
        "}\n"
        "\n"
        "Install-ChocolateyZipPackage @packageArgs\n"
        "\n"
        "# Prevent Chocolatey from auto-shimming Update.exe or the GUI ForgeCue.exe onto PATH\n"
        "# (which would otherwise collide with the standalone forgecue-cli package's forgecue.exe shim).\n"
        "Get-ChildItem -Path $appDir -Filter '*.exe' -Recurse | ForEach-Object {\n"
        "    New-Item -ItemType File -Path \"$($_.FullName).ignore\" -Force | Out-Null\n"
        "}\n"
        "\n"
        "$targetPath = Join-Path $appDir 'ForgeCue.exe'\n"
        "if (-not (Test-Path -LiteralPath $targetPath)) {\n"
        "    throw \"Expected ForgeCue executable not found at '$targetPath'.\"\n"
        "}\n"
        "\n"
        "$programsDir = if (Test-ProcessAdminRights) {\n"
        "    [Environment]::GetFolderPath('CommonPrograms')\n"
        "} else {\n"
        "    [Environment]::GetFolderPath('Programs')\n"
        "}\n"
        "\n"
        "$shortcutPath = Join-Path $programsDir 'ForgeCue.lnk'\n"
        "Install-ChocolateyShortcut `\n"
        "    -ShortcutFilePath $shortcutPath `\n"
        "    -TargetPath $targetPath `\n"
        "    -WorkingDirectory $appDir `\n"
        "    -Description 'ForgeCue — Native Windows 11 Developer Notification Inbox'\n"
    )


def render_app_uninstall_ps1() -> str:
    return (
        "$ErrorActionPreference = 'Stop'\n"
        "\n"
        "$shortcutDirs = @(\n"
        "    [Environment]::GetFolderPath('CommonPrograms'),\n"
        "    [Environment]::GetFolderPath('Programs')\n"
        ") | Where-Object { -not [string]::IsNullOrWhiteSpace($_) } | Select-Object -Unique\n"
        "\n"
        "foreach ($dir in $shortcutDirs) {\n"
        "    $shortcutPath = Join-Path $dir 'ForgeCue.lnk'\n"
        "    if (Test-Path -LiteralPath $shortcutPath) {\n"
        "        Remove-Item -LiteralPath $shortcutPath -Force\n"
        "    }\n"
        "}\n"
    )


def render_cli_nuspec(version: str, choco_version: str, repo: str) -> str:
    repo_url = f"https://github.com/{repo}"
    tag_url = f"{repo_url}/releases/tag/v{version}"
    icon_url = f"https://raw.githubusercontent.com/{repo}/v{version}/assets/logo.png"
    description = (
        "ForgeCue CLI (`forgecue`) provides headless synchronization, querying, filtering, account enrollment, "
        "and bulk notification actions across 15 developer notification providers.\n\n"
        "Built on the shared ForgeCue Rust Core with OS credential storage and strict portable JSON "
        "configuration validation. Chocolatey automatically shims `forgecue.exe` onto your PATH."
    )
    return (
        '<?xml version="1.0" encoding="utf-8"?>\n'
        '<package xmlns="http://schemas.microsoft.com/packaging/2015/06/nuspec.xsd">\n'
        "  <metadata>\n"
        "    <id>forgecue-cli</id>\n"
        f"    <version>{xml_escape(choco_version)}</version>\n"
        f"    <packageSourceUrl>{xml_escape(repo_url)}/tree/main/packaging/chocolatey</packageSourceUrl>\n"
        "    <owners>KaranocaVe</owners>\n"
        "    <title>ForgeCue CLI</title>\n"
        "    <authors>KaranocaVe</authors>\n"
        f"    <projectUrl>{xml_escape(repo_url)}</projectUrl>\n"
        f"    <iconUrl>{xml_escape(icon_url)}</iconUrl>\n"
        "    <copyright>Copyright (c) KaranocaVe</copyright>\n"
        f"    <licenseUrl>{xml_escape(repo_url)}/blob/main/LICENSE</licenseUrl>\n"
        "    <requireLicenseAcceptance>false</requireLicenseAcceptance>\n"
        f"    <projectSourceUrl>{xml_escape(repo_url)}</projectSourceUrl>\n"
        f"    <docsUrl>{xml_escape(repo_url)}#readme</docsUrl>\n"
        f"    <bugTrackerUrl>{xml_escape(repo_url)}/issues</bugTrackerUrl>\n"
        "    <tags>forgecue cli github gitlab gitea linear sentry notifications rust</tags>\n"
        "    <summary>Command-line interface for ForgeCue, the cross-platform Rust developer notification inbox.</summary>\n"
        f"    <description>{xml_escape(description)}</description>\n"
        f"    <releaseNotes>{xml_escape(tag_url)}</releaseNotes>\n"
        "  </metadata>\n"
        "  <files>\n"
        '    <file src="tools\\**" target="tools" />\n'
        "  </files>\n"
        "</package>\n"
    )


def render_cli_install_ps1(version: str, repo: str, x64_sha256: str) -> str:
    url = f"https://github.com/{repo}/releases/download/v{version}/forgecue-v{version}-x86_64-pc-windows-msvc.zip"
    return (
        "$ErrorActionPreference = 'Stop'\n"
        "\n"
        "$toolsDir = Split-Path -Parent $MyInvocation.MyCommand.Definition\n"
        "\n"
        "$packageArgs = @{\n"
        "    PackageName    = $env:ChocolateyPackageName\n"
        "    UnzipLocation  = $toolsDir\n"
        f"    Url64bit       = '{url}'\n"
        f"    Checksum64     = '{x64_sha256}'\n"
        "    ChecksumType64 = 'sha256'\n"
        "}\n"
        "\n"
        "Install-ChocolateyZipPackage @packageArgs\n"
    )


def build_packages(
    version: str,
    repo: str,
    checksums: dict[str, str],
    use_sample: bool,
) -> dict[Path, str]:
    app_x64_sha = require_checksum(checksums, "ForgeCue-win-x64-Portable.zip", use_sample)
    cli_x64_sha = require_checksum(checksums, f"forgecue-v{version}-x86_64-pc-windows-msvc.zip", use_sample)
    choco_version = to_choco_version(version)

    return {
        Path("forgecue/forgecue.nuspec"): render_app_nuspec(version, choco_version, repo),
        Path("forgecue/tools/chocolateyinstall.ps1"): render_app_install_ps1(version, repo, app_x64_sha),
        Path("forgecue/tools/chocolateyuninstall.ps1"): render_app_uninstall_ps1(),
        Path("forgecue-cli/forgecue-cli.nuspec"): render_cli_nuspec(version, choco_version, repo),
        Path("forgecue-cli/tools/chocolateyinstall.ps1"): render_cli_install_ps1(version, repo, cli_x64_sha),
    }


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(
        description="Generate ready-to-pack Chocolatey sources for forgecue and forgecue-cli."
    )
    parser.add_argument("--version", required=True, help="Release version (e.g. 0.6.0 or v0.6.0)")
    parser.add_argument("--checksums", type=Path, help="Path to SHA256SUMS.txt")
    parser.add_argument("--output", type=Path, help="Output directory (creates forgecue/ and forgecue-cli/ inside)")
    parser.add_argument("--repo", default=DEFAULT_REPO, help=f"GitHub owner/repo (default: {DEFAULT_REPO})")
    parser.add_argument(
        "--sample",
        action="store_true",
        help="Synthesize deterministic SHA256 checksums for testing when --checksums is omitted",
    )
    parser.add_argument(
        "--dry-run",
        action="store_true",
        help="Generate and validate package files in memory without writing files",
    )
    args = parser.parse_args(argv)

    version = normalize_version(args.version)

    if not args.dry_run and args.output is None:
        parser.error("--output is required unless --dry-run is specified")

    use_sample = args.sample or (args.dry_run and args.checksums is None)
    if args.checksums is None and not use_sample:
        parser.error("--checksums is required unless --sample or --dry-run is specified")

    checksums = parse_checksums(args.checksums) if args.checksums is not None else {}
    files = build_packages(version, args.repo, checksums, use_sample)

    if args.dry_run:
        root = args.output or Path(".")
        print(f"[dry-run] Validated {len(files)} Chocolatey package files for v{version}:")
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
