#!/usr/bin/env python3
"""Generate Scoop bucket manifests for ForgeCue (desktop portable) and ForgeCue CLI.

Generates:
  - <output>/forgecue.json
  - <output>/forgecue-cli.json
"""

from __future__ import annotations

import argparse
import hashlib
import json
import re
import sys
from pathlib import Path
from typing import Any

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
        checksums[basename] = digest.lower()
    return checksums


def sample_sha256(seed: str) -> str:
    return hashlib.sha256(seed.encode("utf-8")).hexdigest().lower()


def require_checksum(checksums: dict[str, str], filename: str, use_sample: bool) -> str:
    if filename in checksums:
        return checksums[filename].lower()
    if use_sample:
        return sample_sha256(f"forgecue-sample:{filename}")
    raise KeyError(f"Missing required artifact in checksums file: {filename}")


def build_app_manifest(version: str, repo: str, x64_sha: str, arm64_sha: str) -> dict[str, Any]:
    repo_url = f"https://github.com/{repo}"
    base_url = f"{repo_url}/releases/download/v{version}"
    return {
        "version": version,
        "description": "Native Windows 11 developer notification inbox for Git forges, issue trackers, alerts, and feeds.",
        "homepage": repo_url,
        "license": "MIT",
        "notes": [
            "Built-in Velopack auto-updates are automatically disabled for Scoop installations.",
            "Update ForgeCue using: scoop update forgecue",
        ],
        "architecture": {
            "64bit": {
                "url": f"{base_url}/ForgeCue-win-x64-Portable.zip",
                "hash": x64_sha,
            },
            "arm64": {
                "url": f"{base_url}/ForgeCue-win-arm64-Portable.zip",
                "hash": arm64_sha,
            },
        },
        "shortcuts": [
            [
                "ForgeCue.exe",
                "ForgeCue",
            ]
        ],
        "checkver": {
            "github": repo_url,
        },
        "autoupdate": {
            "architecture": {
                "64bit": {
                    "url": f"{repo_url}/releases/download/v$version/ForgeCue-win-x64-Portable.zip",
                },
                "arm64": {
                    "url": f"{repo_url}/releases/download/v$version/ForgeCue-win-arm64-Portable.zip",
                },
            },
            "hash": {
                "url": "$baseurl/SHA256SUMS.txt",
            },
        },
    }


def build_cli_manifest(version: str, repo: str, x64_sha: str, arm64_sha: str) -> dict[str, Any]:
    repo_url = f"https://github.com/{repo}"
    base_url = f"{repo_url}/releases/download/v{version}"
    return {
        "version": version,
        "description": "Command-line interface for ForgeCue, the cross-platform Rust developer notification inbox.",
        "homepage": repo_url,
        "license": "MIT",
        "architecture": {
            "64bit": {
                "url": f"{base_url}/forgecue-v{version}-x86_64-pc-windows-msvc.zip",
                "hash": x64_sha,
            },
            "arm64": {
                "url": f"{base_url}/forgecue-v{version}-aarch64-pc-windows-msvc.zip",
                "hash": arm64_sha,
            },
        },
        "bin": "forgecue.exe",
        "checkver": {
            "github": repo_url,
        },
        "autoupdate": {
            "architecture": {
                "64bit": {
                    "url": f"{repo_url}/releases/download/v$version/forgecue-v$version-x86_64-pc-windows-msvc.zip",
                },
                "arm64": {
                    "url": f"{repo_url}/releases/download/v$version/forgecue-v$version-aarch64-pc-windows-msvc.zip",
                },
            },
            "hash": {
                "url": "$baseurl/SHA256SUMS.txt",
            },
        },
    }


def build_manifests(
    version: str,
    repo: str,
    checksums: dict[str, str],
    use_sample: bool,
) -> dict[Path, str]:
    app_x64_sha = require_checksum(checksums, "ForgeCue-win-x64-Portable.zip", use_sample)
    app_arm64_sha = require_checksum(checksums, "ForgeCue-win-arm64-Portable.zip", use_sample)
    cli_x64_sha = require_checksum(checksums, f"forgecue-v{version}-x86_64-pc-windows-msvc.zip", use_sample)
    cli_arm64_sha = require_checksum(checksums, f"forgecue-v{version}-aarch64-pc-windows-msvc.zip", use_sample)

    app_manifest = build_app_manifest(version, repo, app_x64_sha, app_arm64_sha)
    cli_manifest = build_cli_manifest(version, repo, cli_x64_sha, cli_arm64_sha)

    return {
        Path("forgecue.json"): json.dumps(app_manifest, indent=4, ensure_ascii=False) + "\n",
        Path("forgecue-cli.json"): json.dumps(cli_manifest, indent=4, ensure_ascii=False) + "\n",
    }


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(
        description="Generate Scoop manifests for forgecue (desktop portable) and forgecue-cli."
    )
    parser.add_argument("--version", required=True, help="Release version (e.g. 0.6.0 or v0.6.0)")
    parser.add_argument("--checksums", type=Path, help="Path to SHA256SUMS.txt")
    parser.add_argument("--output", type=Path, help="Output directory for forgecue.json and forgecue-cli.json")
    parser.add_argument("--repo", default=DEFAULT_REPO, help=f"GitHub owner/repo (default: {DEFAULT_REPO})")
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

    if not args.dry_run and args.output is None:
        parser.error("--output is required unless --dry-run is specified")

    use_sample = args.sample or (args.dry_run and args.checksums is None)
    if args.checksums is None and not use_sample:
        parser.error("--checksums is required unless --sample or --dry-run is specified")

    checksums = parse_checksums(args.checksums) if args.checksums is not None else {}
    files = build_manifests(version, args.repo, checksums, use_sample)

    if args.dry_run:
        root = args.output or Path(".")
        print(f"[dry-run] Validated {len(files)} Scoop manifests for v{version}:")
        for rel_path, content in files.items():
            print(f"  - {root / rel_path} ({len(content.splitlines())} lines)")
        return 0

    assert args.output is not None
    args.output.mkdir(parents=True, exist_ok=True)
    for rel_path, content in files.items():
        target = args.output / rel_path
        target.write_text(content, encoding="utf-8", newline="\n")
        print(f"Wrote {target}")

    return 0


if __name__ == "__main__":
    try:
        raise SystemExit(main())
    except Exception as exc:
        print(f"error: {exc}", file=sys.stderr)
        raise SystemExit(1)
