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

    # 2b. Verify versioned direct download links in README.md and README.zh-CN.md match workspace_ver
    readme_url_patterns = [
        (r"ForgeCue-(\d+\.\d+\.\d+)-macos\.dmg", 3),
        (r"forgecue-gnome_(\d+\.\d+\.\d+)_amd64\.deb", 2),
        (r"forgecue-gnome-(\d+\.\d+\.\d+)-1\.fc44\.x86_64\.rpm", 2),
        (r"forgecue-gnome-(\d+\.\d+\.\d+)-linux-x86_64\.tar\.gz", 1),
        (r"forgecue-kde_(\d+\.\d+\.\d+)_amd64\.deb", 1),
        (r"forgecue-kde-(\d+\.\d+\.\d+)-1\.fc44\.x86_64\.rpm", 1),
        (r"forgecue-kde-(\d+\.\d+\.\d+)-linux-x86_64\.tar\.gz", 1),
    ]
    for rname in ("README.md", "README.zh-CN.md"):
        rtext = (root / rname).read_text(encoding="utf-8")
        for pat, min_count in readme_url_patterns:
            matches = re.findall(pat, rtext)
            if len(matches) < min_count:
                raise SystemExit(
                    f"error: {rname} expected >= {min_count} matches for {pat!r}, found {len(matches)}"
                )
            for ver in matches:
                if ver != workspace_ver:
                    raise SystemExit(
                        f"error: {rname} download link version {ver!r} != workspace {workspace_ver!r} (pattern {pat!r})"
                    )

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
    win_xml_files = [
        root / "apps/windows/ForgeCue.App/ForgeCue.App.csproj",
        root / "apps/windows/ForgeCue.App/app.manifest",
        root / "apps/windows/ForgeCue.App/Views/SettingsPage.xaml",
        root / "apps/windows/ForgeCue.Core/ForgeCue.Core.csproj",
        root / "apps/windows/ForgeCue.Core.Tests/ForgeCue.Core.Tests.csproj",
    ] + sorted((root / "apps/windows/ForgeCue.App/Strings").rglob("Resources.resw"))
    for xp in win_xml_files:
        ET.parse(xp)

    # 5. Validate YAML files and GitHub template schemas when PyYAML is available
    try:
        import yaml  # type: ignore

        yaml_paths = (
            sorted((root / ".github").rglob("*.yml"))
            + sorted((root / ".github").rglob("*.yaml"))
            + sorted((root / "packaging").rglob("*.yml"))
        )
        parsed_yaml = {}
        for yp in yaml_paths:
            data = yaml.safe_load(yp.read_text(encoding="utf-8"))
            if not isinstance(data, dict):
                raise SystemExit(f"error: invalid YAML mapping in {yp}")
            parsed_yaml[yp] = data

        valid_form_types = {"markdown", "input", "textarea", "dropdown", "checkboxes"}

        def validate_form_body(path: pathlib.Path, body: object) -> None:
            if not isinstance(body, list) or not body:
                raise SystemExit(f"error: {path} must define a non-empty 'body' list")
            seen_ids: set[str] = set()
            non_md = 0
            for idx, item in enumerate(body):
                if not isinstance(item, dict):
                    raise SystemExit(f"error: {path} body[{idx}] must be a mapping")
                ftype = item.get("type")
                if ftype not in valid_form_types:
                    raise SystemExit(f"error: {path} body[{idx}] has invalid type {ftype!r}")
                attrs = item.get("attributes")
                if not isinstance(attrs, dict):
                    raise SystemExit(f"error: {path} body[{idx}] missing 'attributes' mapping")
                if ftype == "markdown":
                    if not isinstance(attrs.get("value"), str) or not attrs["value"].strip():
                        raise SystemExit(f"error: {path} body[{idx}] markdown missing non-empty 'value'")
                else:
                    non_md += 1
                    fid = item.get("id")
                    if not isinstance(fid, str) or not fid.strip():
                        raise SystemExit(f"error: {path} body[{idx}] ({ftype}) missing 'id'")
                    if fid in seen_ids:
                        raise SystemExit(f"error: {path} duplicate field id {fid!r}")
                    seen_ids.add(fid)
                    if not isinstance(attrs.get("label"), str) or not attrs["label"].strip():
                        raise SystemExit(f"error: {path} body[{idx}] ({fid}) missing 'label'")
                    if ftype in {"dropdown", "checkboxes"}:
                        opts = attrs.get("options")
                        if not isinstance(opts, list) or not opts:
                            raise SystemExit(f"error: {path} body[{idx}] ({fid}) missing non-empty 'options'")
            if non_md == 0:
                raise SystemExit(f"error: {path} must contain at least one non-markdown field")

        # Validate Issue Forms & config.yml
        for yp in sorted((root / ".github/ISSUE_TEMPLATE").glob("*.yml")):
            data = parsed_yaml[yp]
            if yp.name == "config.yml":
                if not isinstance(data.get("blank_issues_enabled"), bool):
                    raise SystemExit(f"error: {yp} must define boolean 'blank_issues_enabled'")
                for link in data.get("contact_links", []):
                    if not isinstance(link, dict):
                        raise SystemExit(f"error: {yp} contact_links entry must be a mapping")
                    for key in ("name", "url", "about"):
                        if not isinstance(link.get(key), str) or not link[key].strip():
                            raise SystemExit(f"error: {yp} contact_link missing {key!r}")
            else:
                for key in ("name", "description"):
                    if not isinstance(data.get(key), str) or not data[key].strip():
                        raise SystemExit(f"error: {yp} missing required string {key!r}")
                validate_form_body(yp, data.get("body"))

        # Validate Discussion Category Forms (no root name/description per GitHub schema)
        disc_dir = root / ".github/DISCUSSION_TEMPLATE"
        if disc_dir.is_dir():
            for yp in sorted(disc_dir.glob("*.yml")):
                data = parsed_yaml[yp]
                for forbidden in ("name", "description"):
                    if forbidden in data:
                        raise SystemExit(
                            f"error: {yp} must not set top-level {forbidden!r} in a GitHub Discussion form"
                        )
                validate_form_body(yp, data.get("body"))

        # Validate .github/release.yml
        rel_path = root / ".github/release.yml"
        if rel_path.is_file():
            cats = (parsed_yaml[rel_path].get("changelog") or {}).get("categories")
            if not isinstance(cats, list) or not cats:
                raise SystemExit(f"error: {rel_path} must define non-empty changelog.categories")
            for idx, cat in enumerate(cats):
                if not isinstance(cat, dict) or not isinstance(cat.get("title"), str) or not isinstance(cat.get("labels"), list):
                    raise SystemExit(f"error: {rel_path} changelog.categories[{idx}] requires 'title' and 'labels'")
    except ImportError as exc:
        raise SystemExit(
            f"error: PyYAML is required for `just check-repo` YAML/template schema validation ({exc}); "
            "run via `uv run --with pyyaml just check-repo` or install python3-yaml"
        )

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
        ".github/ISSUE_TEMPLATE/config.yml",
        ".github/PULL_REQUEST_TEMPLATE.md",
        ".github/release.yml",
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

    # 9. Verify 12-language localization parity across macOS, Windows, GNOME, and KDE
    "{{just_executable()}}" check-l10n

    # 10. Run actionlint on GitHub workflows when installed
    if command -v actionlint >/dev/null 2>&1; then
      echo "==> Running actionlint on .github/workflows..."
      actionlint
    fi

# Validate native localization parity across macOS (.xcstrings), Windows (.resw), GNOME (.po), and KDE (.po) against Rust Core Language::ALL
[group('governance')]
check-l10n:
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
    from __future__ import annotations

    import json
    import pathlib
    import re
    import shutil
    import subprocess
    import tempfile
    import xml.etree.ElementTree as ET

    root = pathlib.Path(".")

    # 1. Extract canonical language metadata from Rust Core (`crates/forgecue-models/src/config/mod.rs`)
    cfg_src = (root / "crates/forgecue-models/src/config/mod.rs").read_text(encoding="utf-8")

    def extract_match_map(fn_name: str) -> dict[str, str]:
        pattern = (
            r"pub const fn "
            + re.escape(fn_name)
            + r"\(self\) -> &'static str \{(.*?)\n    \}"
        )
        m = re.search(pattern, cfg_src, re.S)
        if not m:
            raise SystemExit(f"error: could not parse Language::{fn_name} in config/mod.rs")
        return dict(re.findall(r"Self::(\w+)\s*=>\s*\"([^\"]+)\"", m.group(1)))

    all_m = re.search(r"pub const ALL:\s*&'static \[Self\]\s*=\s*&\[(.*?)\];", cfg_src, re.S)
    if not all_m:
        raise SystemExit("error: could not parse Language::ALL in config/mod.rs")
    variants = re.findall(r"Self::(\w+)", all_m.group(1))
    code_map = extract_match_map("code")
    posix_map = extract_match_map("posix_locale")
    win_map = extract_match_map("windows_tag")

    expected_codes = [code_map[v] for v in variants]
    expected_posix_non_en = [posix_map[v] for v in variants if code_map[v] != "en"]
    expected_win_tags = [win_map[v] for v in variants]

    if len(expected_codes) != 12:
        raise SystemExit(f"error: expected 12 canonical languages in Language::ALL, found {len(expected_codes)}")

    # 2. macOS Xcode String Catalog (`Localizable.xcstrings`) + `just/macos.just` CFBundleLocalizations
    xcstrings_path = root / "apps/macos/Sources/ForgeCueAppCore/Resources/Localizable.xcstrings"
    xc = json.loads(xcstrings_path.read_text(encoding="utf-8"))
    xc_strings = xc.get("strings", {})
    if not xc_strings:
        raise SystemExit("error: macOS Localizable.xcstrings has no strings")

    printf_re = re.compile(r"%(?:(\d+)\$)?(?:ll|l)?([@dufx])|%%")

    def printf_signature(text: str) -> list[str]:
        tokens = []
        for m in printf_re.finditer(text):
            if m.group(0) == "%%":
                continue
            tokens.append(m.group(2))
        return sorted(tokens)

    def collect_xc_texts(loc_obj: dict) -> list[str]:
        texts: list[str] = []
        su = loc_obj.get("stringUnit")
        if isinstance(su, dict) and "value" in su:
            texts.append(su["value"])
        pl = (loc_obj.get("variations") or {}).get("plural")
        if isinstance(pl, dict):
            for form_obj in pl.values():
                fsu = form_obj.get("stringUnit")
                if isinstance(fsu, dict) and "value" in fsu:
                    texts.append(fsu["value"])
        subs = loc_obj.get("substitutions")
        if isinstance(subs, dict):
            for sub_obj in subs.values():
                spl = (sub_obj.get("variations") or {}).get("plural")
                if isinstance(spl, dict):
                    for form_obj in spl.values():
                        fsu = form_obj.get("stringUnit")
                        if isinstance(fsu, dict) and "value" in fsu:
                            texts.append(fsu["value"])
        return texts

    for key, entry in xc_strings.items():
        locs = entry.get("localizations") or {}
        en_loc = locs.get("en")
        if not en_loc:
            raise SystemExit(f"error: macOS key {key!r} missing 'en'")
        en_has_subs = isinstance(en_loc.get("substitutions"), dict)
        en_su = (en_loc.get("stringUnit") or {}).get("value")
        en_sig = printf_signature(en_su) if isinstance(en_su, str) and not en_has_subs else None
        for code in expected_codes:
            loc = locs.get(code)
            if not loc:
                raise SystemExit(f"error: macOS key {key!r} missing language {code!r}")
            texts = collect_xc_texts(loc)
            if not texts or any(not t.strip() for t in texts):
                raise SystemExit(f"error: macOS key {key!r} has empty translation in {code!r}")
            if en_sig is not None and not isinstance(loc.get("substitutions"), dict):
                for t in texts:
                    if printf_signature(t) != en_sig:
                        raise SystemExit(
                            f"error: macOS printf specifier mismatch on {key!r} ({code}): {t!r} vs en {en_su!r}"
                        )
            pl = (loc.get("variations") or {}).get("plural")
            if isinstance(pl, dict) and code in ("ru", "pl"):
                missing_forms = {"one", "few", "many", "other"} - set(pl.keys())
                if missing_forms:
                    raise SystemExit(f"error: macOS Slavic plural {key!r} ({code}) missing forms {sorted(missing_forms)}")

    macos_just = (root / "just/macos.just").read_text(encoding="utf-8")
    for code in expected_codes:
        if f"<string>{code}</string>" not in macos_just:
            raise SystemExit(f"error: just/macos.just CFBundleLocalizations missing {code!r}")

    # 3. Windows 11 MRT Core (`apps/windows/ForgeCue.App/Strings/<tag>/Resources.resw`)
    win_strings_dir = root / "apps/windows/ForgeCue.App/Strings"
    actual_win_dirs = sorted(p.name for p in win_strings_dir.iterdir() if p.is_dir())
    if sorted(expected_win_tags) != actual_win_dirs:
        raise SystemExit(
            f"error: Windows Strings/ folders {actual_win_dirs} != expected Core windows_tag set {sorted(expected_win_tags)}"
        )

    def load_resw(path: pathlib.Path) -> dict[str, str]:
        tree = ET.parse(path)
        out: dict[str, str] = {}
        for el in tree.getroot().findall("data"):
            name = el.attrib.get("name")
            val_el = el.find("value")
            if not name or val_el is None or val_el.text is None or not val_el.text.strip():
                raise SystemExit(f"error: empty or malformed <data> entry {name!r} in {path}")
            if name in out:
                raise SystemExit(f"error: duplicate key {name!r} in {path}")
            out[name] = val_el.text
        return out

    win_fmt_re = re.compile(r"\{(\d+)(?::[^}]*)?\}")
    en_resw = load_resw(win_strings_dir / "en-US/Resources.resw")
    for tag in expected_win_tags:
        cur = load_resw(win_strings_dir / tag / "Resources.resw")
        if set(cur.keys()) != set(en_resw.keys()):
            missing = sorted(set(en_resw) - set(cur))
            extra = sorted(set(cur) - set(en_resw))
            raise SystemExit(f"error: Windows {tag} key mismatch (missing={missing[:5]}, extra={extra[:5]})")
        for k, en_v in en_resw.items():
            if sorted(win_fmt_re.findall(cur[k])) != sorted(win_fmt_re.findall(en_v)):
                raise SystemExit(f"error: Windows placeholder mismatch in {tag} key {k!r}: {cur[k]!r} vs {en_v!r}")

    # 4. Shared GNU gettext PO parser + validator for GNOME and KDE
    def unescape_po(s: str) -> str:
        return (
            s.replace(r"\\", "\x00")
            .replace(r'\"', '"')
            .replace(r"\n", "\n")
            .replace(r"\t", "\t")
            .replace(r"\r", "\r")
            .replace("\x00", "\\")
        )

    def parse_po(path: pathlib.Path) -> dict[tuple[str | None, str, str | None], tuple[dict[int, str], bool]]:
        entries: dict[tuple[str | None, str, str | None], tuple[dict[int, str], bool]] = {}
        msgctxt: str | None = None
        msgid: str | None = None
        msgid_plural: str | None = None
        msgstrs: dict[int, str] = {}
        fuzzy = False
        active: tuple[str, int | None] | None = None

        def flush() -> None:
            nonlocal msgctxt, msgid, msgid_plural, msgstrs, fuzzy, active
            if msgid is not None:
                entries[(msgctxt, msgid, msgid_plural)] = (dict(msgstrs), fuzzy)
            msgctxt = None
            msgid = None
            msgid_plural = None
            msgstrs = {}
            fuzzy = False
            active = None

        for raw in path.read_text(encoding="utf-8").splitlines():
            line = raw.strip()
            if not line:
                flush()
                continue
            if line.startswith("#,") and "fuzzy" in line:
                fuzzy = True
                continue
            if line.startswith("#"):
                continue
            m = re.match(r'^msgctxt\s+"(.*)"$', line)
            if m:
                msgctxt = unescape_po(m.group(1))
                active = ("msgctxt", None)
                continue
            m = re.match(r'^msgid\s+"(.*)"$', line)
            if m:
                msgid = unescape_po(m.group(1))
                active = ("msgid", None)
                continue
            m = re.match(r'^msgid_plural\s+"(.*)"$', line)
            if m:
                msgid_plural = unescape_po(m.group(1))
                active = ("msgid_plural", None)
                continue
            m = re.match(r'^msgstr\[(\d+)\]\s+"(.*)"$', line)
            if m:
                idx = int(m.group(1))
                msgstrs[idx] = unescape_po(m.group(2))
                active = ("msgstr", idx)
                continue
            m = re.match(r'^msgstr\s+"(.*)"$', line)
            if m:
                msgstrs[0] = unescape_po(m.group(1))
                active = ("msgstr", 0)
                continue
            m = re.match(r'^"(.*)"$', line)
            if m and active is not None:
                chunk = unescape_po(m.group(1))
                kind, idx = active
                if kind == "msgctxt":
                    msgctxt = (msgctxt or "") + chunk
                elif kind == "msgid":
                    msgid = (msgid or "") + chunk
                elif kind == "msgid_plural":
                    msgid_plural = (msgid_plural or "") + chunk
                elif kind == "msgstr" and idx is not None:
                    msgstrs[idx] = msgstrs.get(idx, "") + chunk
        flush()
        return entries

    msgfmt_bin = shutil.which("msgfmt")

    def verify_po_suite(
        label: str,
        pot_path: pathlib.Path,
        po_map: dict[str, pathlib.Path],
        placeholder_re: re.Pattern[str],
    ) -> int:
        pot = parse_po(pot_path)
        pot_keys = {k for k in pot if k != (None, "", None)}
        if not pot_keys:
            raise SystemExit(f"error: {label} POT template is empty: {pot_path}")
        if sorted(po_map.keys()) != sorted(expected_posix_non_en):
            raise SystemExit(
                f"error: {label} locales {sorted(po_map.keys())} != expected Core posix_locale set {sorted(expected_posix_non_en)}"
            )
        for locale, po_path in sorted(po_map.items()):
            if not po_path.is_file():
                raise SystemExit(f"error: {label} missing PO file: {po_path}")
            po = parse_po(po_path)
            po_keys = {k for k in po if k != (None, "", None)}
            if po_keys != pot_keys:
                missing = sorted(pot_keys - po_keys)[:3]
                extra = sorted(po_keys - pot_keys)[:3]
                raise SystemExit(f"error: {label} {locale} PO key mismatch (missing={missing}, extra={extra})")
            for key in pot_keys:
                msgstrs, is_fuzzy = po[key]
                if is_fuzzy:
                    raise SystemExit(f"error: {label} {locale} has fuzzy entry {key!r}")
                if not msgstrs or any(not v.strip() for v in msgstrs.values()):
                    raise SystemExit(f"error: {label} {locale} has empty translation for {key!r}")
                ref = key[2] if key[2] is not None else key[1]
                expected_ph = sorted(set(placeholder_re.findall(ref)))
                for idx, val in msgstrs.items():
                    actual_ph = sorted(set(placeholder_re.findall(val)))
                    if actual_ph != expected_ph:
                        raise SystemExit(
                            f"error: {label} {locale} placeholder mismatch on {key!r} form[{idx}]: {val!r} vs {ref!r}"
                        )
            if msgfmt_bin:
                with tempfile.TemporaryDirectory(prefix="forgecue-msgfmt-") as tmpd:
                    out_mo = str(pathlib.Path(tmpd) / "check.mo")
                    res = subprocess.run(
                        [msgfmt_bin, "--check", "--strict", "-o", out_mo, str(po_path)],
                        capture_output=True,
                        text=True,
                    )
                    if res.returncode != 0:
                        raise SystemExit(f"error: msgfmt failed on {po_path}:\n{res.stderr}{res.stdout}")
        return len(pot_keys)

    # 5. Linux GNOME (`apps/linux-gnome/po/`)
    gnome_po_dir = root / "apps/linux-gnome/po"
    linguas = [
        line.split("#", 1)[0].strip()
        for line in (gnome_po_dir / "LINGUAS").read_text(encoding="utf-8").splitlines()
        if line.split("#", 1)[0].strip()
    ]
    if linguas != expected_posix_non_en:
        raise SystemExit(f"error: GNOME po/LINGUAS {linguas} != expected {expected_posix_non_en}")
    gnome_count = verify_po_suite(
        "GNOME",
        gnome_po_dir / "forgecue-gnome.pot",
        {loc: gnome_po_dir / f"{loc}.po" for loc in linguas},
        re.compile(r"\{[a-zA-Z0-9_]+\}"),
    )

    # 6. Linux KDE (`apps/linux-kde/po/`)
    kde_po_dir = root / "apps/linux-kde/po"
    kde_locales = sorted(p.name for p in kde_po_dir.iterdir() if p.is_dir())
    kde_count = verify_po_suite(
        "KDE",
        kde_po_dir / "forgecue-kde.pot",
        {loc: kde_po_dir / loc / "forgecue-kde.po" for loc in kde_locales},
        re.compile(r"%[1-9]"),
    )

    msgfmt_note = "msgfmt --check --strict verified" if msgfmt_bin else "msgfmt not installed (skipped binary check)"
    print(
        f"==> Localization governance passed (12 languages: {', '.join(expected_codes)}; "
        f"macOS={len(xc_strings)}, Windows={len(en_resw)}, GNOME={gnome_count}, KDE={kde_count}; {msgfmt_note})"
    )
    PY

# Restore project-scoped agent skills from skills-lock.json (gitignored locally)
[group('governance')]
skills-install:
    npx skills install
