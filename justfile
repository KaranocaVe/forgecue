set shell := ["bash", "-euo", "pipefail", "-c"]
set windows-shell := ["pwsh", "-NoLogo", "-NoProfile", "-Command"]

export VELOPACK_VERSION := env("VELOPACK_VERSION", "1.3.39-g8d2844f")

import 'just/rust.just'
import 'just/macos.just'
import 'just/windows.just'
import 'just/linux.just'
import 'just/packaging.just'
import 'just/release.just'

# Show available recipes grouped by domain
default:
    @{{just_executable()}} --list --unsorted

# Print canonical workspace version from Cargo.toml (strips comments safely)
[group('governance')]
[unix]
version:
    @awk -F'"' '/^version[[:space:]]*=[[:space:]]*"/ { print $2; exit }' Cargo.toml

# Print canonical workspace version from Cargo.toml (Windows)
[group('governance')]
[windows]
version:
    @if ((Get-Content -Raw Cargo.toml) -match '(?m)^version\s*=\s*"([^"]+)"') { Write-Output $Matches[1] } else { throw "Could not determine workspace version from Cargo.toml" }

# Verify required local toolchains
[group('governance')]
[unix]
setup:
    rustc --version
    cargo --version
    {{just_executable()}} --version
    @if command -v swift >/dev/null 2>&1; then swift --version; else echo "swift not found (only needed for macOS bindings/app)"; fi
    @if command -v dotnet >/dev/null 2>&1; then dotnet --version; else echo "dotnet not found (only needed for Windows tests/Velopack)"; fi

# Verify required local toolchains (Windows)
[group('governance')]
[windows]
setup:
    rustc --version
    cargo --version
    just --version
    dotnet --version

# Validate repository governance, manifests, workflows, Release Please markers, and XML/JSON/YAML
[group('governance')]
check-repo:
    #!/usr/bin/env bash
    set -euo pipefail
    PYTHON=""
    for cand in python3 python; do
      if command -v "$cand" >/dev/null 2>&1 && "$cand" -c 'import sys; assert sys.version_info >= (3, 10)' >/dev/null 2>&1; then
        PYTHON="$cand"
        break
      fi
    done
    [[ -n "$PYTHON" ]] || { echo "error: Python 3.10+ is required" >&2; exit 1; }

    "$PYTHON" - <<'PY'
    import json
    import pathlib
    import re
    import sys
    import xml.etree.ElementTree as ET

    root = pathlib.Path(".")

    # 1. Verify zero legacy scripts/ directory remains
    if (root / "scripts").exists():
        raise SystemExit("error: legacy scripts/ directory must not exist; use justfile / just/*.just")

    # 2. Verify workspace version matches .release-please-manifest.json and all extra-files markers
    cargo_text = (root / "Cargo.toml").read_text(encoding="utf-8")
    m = re.search(r'(?m)^version\s*=\s*"([^"]+)"', cargo_text)
    if not m:
        raise SystemExit("error: could not parse workspace version from Cargo.toml")
    workspace_ver = m.group(1)

    manifest = json.loads((root / ".release-please-manifest.json").read_text(encoding="utf-8"))
    if manifest.get(".") != workspace_ver:
        raise SystemExit(
            f"error: .release-please-manifest.json ({manifest.get('.')!r}) != Cargo.toml ({workspace_ver!r})"
        )

    rp_cfg = json.loads((root / "release-please-config.json").read_text(encoding="utf-8"))
    extra_files = rp_cfg["packages"]["."]["extra-files"]
    for item in extra_files:
        p = root / item["path"]
        if not p.is_file():
            raise SystemExit(f"error: release-please extra-file missing: {p}")
        text = p.read_text(encoding="utf-8")
        lines = text.splitlines()
        in_block = False
        matched = 0
        for line in lines:
            if "x-release-please-start-version" in line:
                in_block = True
                continue
            if "x-release-please-end" in line:
                in_block = False
                continue
            if in_block or "x-release-please-version" in line:
                found = re.findall(r"\d+\.\d+\.\d+", line)
                matched += len(found)
                for ver in found:
                    if ver != workspace_ver:
                        raise SystemExit(
                            f"error: release-please marker version mismatch in {p}: found {ver!r}, expected {workspace_ver!r}"
                        )
        if in_block:
            raise SystemExit(f"error: unclosed x-release-please-start-version in {p}")
        if matched == 0:
            raise SystemExit(f"error: no semver matched by release-please marker in {p}")

    # 3. Validate JSON files
    for jp in [
        "release-please-config.json",
        ".release-please-manifest.json",
        "skills-lock.json",
        "packaging/scoop/forgecue.json",
        "packaging/scoop/forgecue-cli.json",
    ]:
        json.loads((root / jp).read_text(encoding="utf-8"))

    # 4. Validate Windows XML/XAML/RESW/CSPROJ files
    for xp in [
        "apps/windows/ForgeCue.App/ForgeCue.App.csproj",
        "apps/windows/ForgeCue.App/app.manifest",
        "apps/windows/ForgeCue.App/Strings/en-US/Resources.resw",
        "apps/windows/ForgeCue.App/Strings/zh-CN/Resources.resw",
        "apps/windows/ForgeCue.App/Views/SettingsPage.xaml",
        "apps/windows/ForgeCue.Core/ForgeCue.Core.csproj",
        "apps/windows/ForgeCue.Core.Tests/ForgeCue.Core.Tests.csproj",
    ]:
        ET.parse(root / xp)

    # 5. Validate YAML files when PyYAML is available
    try:
        import yaml  # type: ignore

        yaml_paths = (
            sorted((root / ".github").rglob("*.yml"))
            + sorted((root / ".github").rglob("*.yaml"))
            + sorted((root / "packaging").rglob("*.yml"))
        )
        for yp in yaml_paths:
            data = yaml.safe_load(yp.read_text(encoding="utf-8"))
            if not isinstance(data, dict):
                raise SystemExit(f"error: invalid YAML mapping in {yp}")
    except ImportError:
        pass

    # 6. Verify required open-source governance files exist
    for required in [
        "LICENSE",
        "THIRD_PARTY_NOTICES.md",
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
        ".github/PULL_REQUEST_TEMPLATE.md",
    ]:
        if not (root / required).is_file():
            raise SystemExit(f"error: required governance file missing: {required}")

    # 7. Ensure workflows and justfiles never reference deleted standalone scripts or uninterpolated param defaults
    stale_script_re = re.compile(r"(?:\./|\b)scripts/[a-z0-9_-]+\.(?:sh|py)\b")
    bad_just_default_re = re.compile(r'^[^\s#].*=\s*"[^"]*\{\{', re.MULTILINE)
    for check_path in (
        list((root / ".github").rglob("*.yml"))
        + list((root / "just").glob("*.just"))
        + [root / "justfile"]
    ):
        txt = check_path.read_text(encoding="utf-8")
        if stale_script_re.search(txt):
            raise SystemExit(f"error: stale scripts/ reference found in {check_path}")
        if check_path.suffix == ".just" or check_path.name == "justfile":
            if bad_just_default_re.search(txt):
                raise SystemExit(f"error: uninterpolated '{{{{...}}}}' in just parameter default in {check_path}")

    print(f"==> Repository governance & manifest checks passed (v{workspace_ver}, {len(extra_files)} release-please files)")
    PY

    # 8. Verify every just module parses cleanly
    "{{just_executable()}}" --list >/dev/null

    # 9. Run actionlint on GitHub workflows when installed
    if command -v actionlint >/dev/null 2>&1; then
      echo "==> Running actionlint on .github/workflows..."
      actionlint
    fi

# Restore project-scoped agent skills from skills-lock.json (gitignored locally)
[group('governance')]
skills-install:
    npx skills install
