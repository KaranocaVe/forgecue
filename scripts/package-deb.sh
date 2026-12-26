#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"

PACKAGE=""
VERSION=""
ARCH=""
INPUT=""
OUTPUT=""

usage() {
  cat <<'EOF'
Usage: package-deb.sh --package <cli|gnome|kde> --version <ver> --arch <amd64|arm64> --input <staged-dir-or-binary> --output <out-dir>

Builds a standards-compliant Debian package (.deb) for ForgeCue CLI, GNOME, or KDE.
  - GNOME & KDE must be built on debian:trixie (GTK 4.18+, Libadwaita 1.7+, Qt 6.8+, Kirigami 6.13+).
  - CLI may be built on ubuntu:24.04 or debian:trixie for wider glibc compatibility.

Options:
  --package   Package variant: cli, gnome, or kde (required)
  --version   Upstream version (e.g. 0.6.0 or v0.6.0; required)
  --arch      Debian architecture: amd64 or arm64 (required)
  --input     Path to staged install directory or compiled binary (required)
  --output    Output directory for the resulting .deb file (required)
  -h, --help  Show this help message
EOF
}

die() {
  echo "error: $*" >&2
  exit 1
}

while [[ $# -gt 0 ]]; do
  case "$1" in
    --package) PACKAGE="${2:-}"; shift 2 ;;
    --version) VERSION="${2:-}"; shift 2 ;;
    --arch) ARCH="${2:-}"; shift 2 ;;
    --input) INPUT="${2:-}"; shift 2 ;;
    --output) OUTPUT="${2:-}"; shift 2 ;;
    -h|--help) usage; exit 0 ;;
    *) die "unknown argument: $1" ;;
  esac
done

[[ -n "$PACKAGE" ]] || die "--package is required (cli|gnome|kde)"
[[ -n "$VERSION" ]] || die "--version is required"
[[ -n "$ARCH" ]] || die "--arch is required (amd64|arm64)"
[[ -n "$INPUT" ]] || die "--input is required"
[[ -n "$OUTPUT" ]] || die "--output is required"
[[ -e "$INPUT" ]] || die "--input path does not exist: $INPUT"

case "$PACKAGE" in
  cli|gnome|kde) ;;
  *) die "invalid --package '$PACKAGE' (expected cli, gnome, or kde)" ;;
esac

case "$ARCH" in
  amd64|arm64) ;;
  *) die "invalid --arch '$ARCH' (expected amd64 or arm64)" ;;
esac

command -v dpkg-deb >/dev/null 2>&1 || die "dpkg-deb is required to build .deb packages"

UPSTREAM_VER="${VERSION#v}"
# Convert SemVer prerelease hyphen (e.g. 0.6.0-rc.1) to Debian tilde so prereleases sort before final release.
DEB_VER="${UPSTREAM_VER//-/\~}"
PKG_NAME="forgecue-${PACKAGE}"

WORK_DIR="$(mktemp -d "${TMPDIR:-/tmp}/forgecue-deb.XXXXXX")"
trap 'rm -rf "$WORK_DIR"' EXIT

STAGE="$WORK_DIR/pkg"
mkdir -p "$STAGE/DEBIAN" "$OUTPUT"

# Helper: find a file across staged directory layouts (root, bin/, usr/bin/, etc.)
find_first_file() {
  local candidate
  for candidate in "$@"; do
    if [[ -f "$candidate" ]]; then
      printf '%s\n' "$candidate"
      return 0
    fi
  done
  return 1
}

install_file() {
  local mode="$1" src="$2" dst="$3"
  mkdir -p "$(dirname "$dst")"
  install -m "$mode" "$src" "$dst"
}

write_copyright() {
  local doc_dir="$STAGE/usr/share/doc/${PKG_NAME}"
  mkdir -p "$doc_dir"
  cat > "$doc_dir/copyright" <<'EOF'
Format: https://www.debian.org/doc/packaging-manuals/copyright-format/1.0/
Upstream-Name: ForgeCue
Upstream-Contact: ForgeCue Contributors <https://github.com/KaranocaVe/forgecue/issues>
Source: https://github.com/KaranocaVe/forgecue

Files: *
Copyright: 2026 ForgeCue Contributors
License: MIT

License: MIT
 Permission is hereby granted, free of charge, to any person obtaining a copy
 of this software and associated documentation files (the "Software"), to deal
 in the Software without restriction, including without limitation the rights
 to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
 copies of the Software, and to permit persons to whom the Software is
 furnished to do so, subject to the following conditions:
 .
 The above copyright notice and this permission notice shall be included in all
 copies or substantial portions of the Software.
 .
 THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
 IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
 FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
 AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
 LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
 OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
 SOFTWARE.
EOF
  chmod 0644 "$doc_dir/copyright"

  local notices_src=""
  notices_src="$(find_first_file \
    "$INPUT/THIRD_PARTY_NOTICES.md" \
    "$INPUT/usr/share/doc/${PKG_NAME}/THIRD_PARTY_NOTICES.md" \
    "$ROOT_DIR/THIRD_PARTY_NOTICES.md" || true)"
  if [[ -n "$notices_src" ]]; then
    install_file 0644 "$notices_src" "$doc_dir/THIRD_PARTY_NOTICES.md"
  fi
}

# Deduplicate comma-separated dependency lists while preserving order.
merge_depends() {
  awk -F',' '
    {
      for (i = 1; i <= NF; i++) {
        dep = $i
        gsub(/^[[:space:]]+|[[:space:]]+$/, "", dep)
        if (dep == "") continue
        if (!(dep in seen)) {
          seen[dep] = 1
          out[++n] = dep
        }
      }
    }
    END {
      for (i = 1; i <= n; i++) {
        printf "%s%s", (i > 1 ? ", " : ""), out[i]
      }
    }
  ' <<< "$*"
}

ELF_TARGETS=()
SHLIB_DIRS=()
EXPLICIT_DEPENDS=""
RECOMMENDS=""
SECTION="utils"
DESCRIPTION=""

case "$PACKAGE" in
  cli)
    BIN_SRC=""
    if [[ -f "$INPUT" ]]; then
      BIN_SRC="$INPUT"
    else
      BIN_SRC="$(find_first_file \
        "$INPUT/usr/bin/forgecue" \
        "$INPUT/bin/forgecue" \
        "$INPUT/forgecue" || true)"
    fi
    [[ -n "$BIN_SRC" ]] || die "could not locate 'forgecue' binary in $INPUT"

    install_file 0755 "$BIN_SRC" "$STAGE/usr/bin/forgecue"
    ELF_TARGETS+=("$STAGE/usr/bin/forgecue")

    # Install pre-generated shell completions if provided, or generate natively when executable on host.
    BASH_COMP="$(find_first_file \
      "$INPUT/usr/share/bash-completion/completions/forgecue" \
      "$INPUT/share/bash-completion/completions/forgecue" \
      "$INPUT/completions/forgecue.bash" || true)"
    ZSH_COMP="$(find_first_file \
      "$INPUT/usr/share/zsh/vendor-completions/_forgecue" \
      "$INPUT/usr/share/zsh/site-functions/_forgecue" \
      "$INPUT/share/zsh/vendor-completions/_forgecue" \
      "$INPUT/completions/_forgecue" || true)"
    FISH_COMP="$(find_first_file \
      "$INPUT/usr/share/fish/vendor_completions.d/forgecue.fish" \
      "$INPUT/share/fish/vendor_completions.d/forgecue.fish" \
      "$INPUT/completions/forgecue.fish" || true)"

    if [[ -n "$BASH_COMP" ]]; then
      install_file 0644 "$BASH_COMP" "$STAGE/usr/share/bash-completion/completions/forgecue"
    elif "$STAGE/usr/bin/forgecue" completions bash > "$WORK_DIR/forgecue.bash" 2>/dev/null; then
      install_file 0644 "$WORK_DIR/forgecue.bash" "$STAGE/usr/share/bash-completion/completions/forgecue"
    else
      echo "warn: skipping bash completion generation (binary not executable on build host)" >&2
    fi

    if [[ -n "$ZSH_COMP" ]]; then
      install_file 0644 "$ZSH_COMP" "$STAGE/usr/share/zsh/vendor-completions/_forgecue"
    elif "$STAGE/usr/bin/forgecue" completions zsh > "$WORK_DIR/_forgecue" 2>/dev/null; then
      install_file 0644 "$WORK_DIR/_forgecue" "$STAGE/usr/share/zsh/vendor-completions/_forgecue"
    else
      echo "warn: skipping zsh completion generation (binary not executable on build host)" >&2
    fi

    if [[ -n "$FISH_COMP" ]]; then
      install_file 0644 "$FISH_COMP" "$STAGE/usr/share/fish/vendor_completions.d/forgecue.fish"
    elif "$STAGE/usr/bin/forgecue" completions fish > "$WORK_DIR/forgecue.fish" 2>/dev/null; then
      install_file 0644 "$WORK_DIR/forgecue.fish" "$STAGE/usr/share/fish/vendor_completions.d/forgecue.fish"
    else
      echo "warn: skipping fish completion generation (binary not executable on build host)" >&2
    fi

    SECTION="devel"
    RECOMMENDS="ca-certificates"
    DESCRIPTION="Unified multi-source developer notification CLI
 ForgeCue CLI aggregates pull request reviews, CI failures, issue mentions,
 observability alerts, push relays, and Atom/RSS feeds across 15+ sources
 into a fast scriptable command-line client with JSON output."
    ;;

  gnome)
    BIN_SRC=""
    if [[ -f "$INPUT" ]]; then
      BIN_SRC="$INPUT"
    else
      BIN_SRC="$(find_first_file \
        "$INPUT/usr/bin/forgecue-gnome" \
        "$INPUT/bin/forgecue-gnome" \
        "$INPUT/forgecue-gnome" || true)"
    fi
    [[ -n "$BIN_SRC" ]] || die "could not locate 'forgecue-gnome' binary in $INPUT"

    DESKTOP_SRC="$(find_first_file \
      "$INPUT/usr/share/applications/io.forgecue.Gnome.desktop" \
      "$INPUT/share/applications/io.forgecue.Gnome.desktop" \
      "$ROOT_DIR/apps/linux-gnome/data/io.forgecue.Gnome.desktop" || true)"
    METAINFO_SRC="$(find_first_file \
      "$INPUT/usr/share/metainfo/io.forgecue.Gnome.metainfo.xml" \
      "$INPUT/share/metainfo/io.forgecue.Gnome.metainfo.xml" \
      "$ROOT_DIR/apps/linux-gnome/data/io.forgecue.Gnome.metainfo.xml" || true)"
    ICON_SRC="$(find_first_file \
      "$INPUT/usr/share/icons/hicolor/scalable/apps/io.forgecue.Gnome.svg" \
      "$INPUT/share/icons/hicolor/scalable/apps/io.forgecue.Gnome.svg" \
      "$ROOT_DIR/apps/linux-gnome/data/icons/hicolor/scalable/apps/io.forgecue.Gnome.svg" || true)"

    [[ -n "$DESKTOP_SRC" ]] || die "missing io.forgecue.Gnome.desktop"
    [[ -n "$METAINFO_SRC" ]] || die "missing io.forgecue.Gnome.metainfo.xml"
    [[ -n "$ICON_SRC" ]] || die "missing io.forgecue.Gnome.svg"

    install_file 0755 "$BIN_SRC" "$STAGE/usr/bin/forgecue-gnome"
    install_file 0644 "$DESKTOP_SRC" "$STAGE/usr/share/applications/io.forgecue.Gnome.desktop"
    install_file 0644 "$METAINFO_SRC" "$STAGE/usr/share/metainfo/io.forgecue.Gnome.metainfo.xml"
    install_file 0644 "$ICON_SRC" "$STAGE/usr/share/icons/hicolor/scalable/apps/io.forgecue.Gnome.svg"

    ELF_TARGETS+=("$STAGE/usr/bin/forgecue-gnome")
    SECTION="gnome"
    EXPLICIT_DEPENDS="libadwaita-1-0 (>= 1.7), libgtk-4-1 (>= 4.16), adwaita-icon-theme, gsettings-desktop-schemas, hicolor-icon-theme"
    RECOMMENDS="gnome-keyring | libsecret-1-0, xdg-utils"
    DESCRIPTION="Native GNOME developer notification inbox (GTK 4 + Libadwaita)
 ForgeCue brings pull request reviews, CI failures, issue mentions, Sentry
 alerts, Gotify push messages, and Atom/RSS feeds together into a native
 adaptive GNOME desktop inbox built with GTK 4 and Libadwaita."
    ;;

  kde)
    BIN_SRC="$(find_first_file \
      "$INPUT/usr/bin/forgecue-kde" \
      "$INPUT/bin/forgecue-kde" \
      "$INPUT/forgecue-kde" || true)"
    CABI_SRC="$(find_first_file \
      "$INPUT/usr/lib/forgecue-kde/libforgecue_cabi.so" \
      "$INPUT/usr/lib/libforgecue_cabi.so" \
      "$INPUT/usr/lib64/libforgecue_cabi.so" \
      "$INPUT/lib/libforgecue_cabi.so" \
      "$INPUT/lib64/libforgecue_cabi.so" \
      "$ROOT_DIR/target/release/libforgecue_cabi.so" || true)"
    DESKTOP_SRC="$(find_first_file \
      "$INPUT/usr/share/applications/org.forgecue.kde.desktop" \
      "$INPUT/share/applications/org.forgecue.kde.desktop" \
      "$ROOT_DIR/apps/linux-kde/data/org.forgecue.kde.desktop" || true)"
    METAINFO_SRC="$(find_first_file \
      "$INPUT/usr/share/metainfo/org.forgecue.kde.metainfo.xml" \
      "$INPUT/share/metainfo/org.forgecue.kde.metainfo.xml" \
      "$ROOT_DIR/apps/linux-kde/data/org.forgecue.kde.metainfo.xml" || true)"
    NOTIFYRC_SRC="$(find_first_file \
      "$INPUT/usr/share/knotifications6/forgecue.notifyrc" \
      "$INPUT/share/knotifications6/forgecue.notifyrc" \
      "$ROOT_DIR/apps/linux-kde/data/forgecue.notifyrc" || true)"
    ICON_SRC="$(find_first_file \
      "$INPUT/usr/share/icons/hicolor/scalable/apps/org.forgecue.kde.svg" \
      "$INPUT/share/icons/hicolor/scalable/apps/org.forgecue.kde.svg" \
      "$ROOT_DIR/apps/linux-kde/data/icons/hicolor/scalable/apps/org.forgecue.kde.svg" || true)"

    [[ -n "$BIN_SRC" ]] || die "could not locate 'forgecue-kde' binary in $INPUT"
    [[ -n "$CABI_SRC" ]] || die "could not locate 'libforgecue_cabi.so' in $INPUT"
    [[ -n "$DESKTOP_SRC" ]] || die "missing org.forgecue.kde.desktop"
    [[ -n "$METAINFO_SRC" ]] || die "missing org.forgecue.kde.metainfo.xml"
    [[ -n "$NOTIFYRC_SRC" ]] || die "missing forgecue.notifyrc"
    [[ -n "$ICON_SRC" ]] || die "missing org.forgecue.kde.svg"

    install_file 0755 "$BIN_SRC" "$STAGE/usr/bin/forgecue-kde"

    # Bundle private soname-less libforgecue_cabi.so in /usr/lib/forgecue-kde when patchelf is
    # available to comply with Debian Policy 10.2; otherwise place in /usr/lib matching CMake RPATH.
    if command -v patchelf >/dev/null 2>&1; then
      install_file 0644 "$CABI_SRC" "$STAGE/usr/lib/forgecue-kde/libforgecue_cabi.so"
      patchelf --set-rpath '$ORIGIN/../lib/forgecue-kde' "$STAGE/usr/bin/forgecue-kde"
      ELF_TARGETS+=("$STAGE/usr/bin/forgecue-kde" "$STAGE/usr/lib/forgecue-kde/libforgecue_cabi.so")
      SHLIB_DIRS+=("$STAGE/usr/lib/forgecue-kde" "$STAGE/usr/lib")
    else
      install_file 0644 "$CABI_SRC" "$STAGE/usr/lib/libforgecue_cabi.so"
      ELF_TARGETS+=("$STAGE/usr/bin/forgecue-kde" "$STAGE/usr/lib/libforgecue_cabi.so")
      SHLIB_DIRS+=("$STAGE/usr/lib")
    fi

    install_file 0644 "$DESKTOP_SRC" "$STAGE/usr/share/applications/org.forgecue.kde.desktop"
    install_file 0644 "$METAINFO_SRC" "$STAGE/usr/share/metainfo/org.forgecue.kde.metainfo.xml"
    install_file 0644 "$NOTIFYRC_SRC" "$STAGE/usr/share/knotifications6/forgecue.notifyrc"
    install_file 0644 "$ICON_SRC" "$STAGE/usr/share/icons/hicolor/scalable/apps/org.forgecue.kde.svg"

    SECTION="kde"
    EXPLICIT_DEPENDS="qml6-module-org-kde-kirigami, qml6-module-org-kde-kirigamiaddons-components, qml6-module-org-kde-kirigamiaddons-formcard, qml6-module-org-kde-kirigamiaddons-settings, qml6-module-org-kde-kirigamiaddons-delegates, qml6-module-org-kde-desktop, qml6-module-org-kde-breeze, qml6-module-qtquick-controls, qml6-module-qtquick-layouts, qml6-module-qtquick-templates, qml6-module-qtquick-window, kf6-breeze-icon-theme | breeze-icon-theme, hicolor-icon-theme"
    RECOMMENDS="kwalletmanager | gnome-keyring, xdg-utils"
    DESCRIPTION="Native KDE Plasma 6 developer notification hub (Qt 6 + Kirigami 6)
 ForgeCue brings pull request reviews, CI failures, issue mentions, Sentry
 alerts, Gotify push messages, and Atom/RSS feeds together into a native
 KDE Plasma 6 desktop inbox built with Qt 6, Kirigami 6, and Breeze."
    ;;
esac

write_copyright

# Compute exact shared-library dependencies via dpkg-shlibdeps when available.
SHLIBS_DEPENDS=""
if command -v dpkg-shlibdeps >/dev/null 2>&1; then
  SHLIB_WORK="$WORK_DIR/shlib-work"
  mkdir -p "$SHLIB_WORK/debian"
  cat > "$SHLIB_WORK/debian/control" <<EOF
Source: ${PKG_NAME}
Maintainer: ForgeCue Contributors <forgecue-packages@users.noreply.github.com>

Package: ${PKG_NAME}
Architecture: ${ARCH}
Description: ${PKG_NAME}
EOF

  SHLIB_ARGS=(--ignore-missing-info -O)
  for d in "${SHLIB_DIRS[@]}"; do
    if [[ -d "$d" ]]; then
      SHLIB_ARGS+=("-l${d}")
    fi
  done

  echo "==> Computing ELF shared-library dependencies via dpkg-shlibdeps..."
  if SHLIB_OUT="$(cd "$SHLIB_WORK" && dpkg-shlibdeps "${SHLIB_ARGS[@]}" "${ELF_TARGETS[@]}")"; then
    SHLIBS_DEPENDS="$(sed -n 's/^shlibs:Depends=//p' <<< "$SHLIB_OUT")"
  else
    echo "warn: dpkg-shlibdeps failed (cross-arch or missing system libs); falling back to explicit Depends" >&2
  fi
else
  echo "warn: dpkg-shlibdeps not found; using explicit fallback runtime Depends" >&2
  if [[ "$PACKAGE" == "cli" ]]; then
    SHLIBS_DEPENDS="libc6, libgcc-s1"
  fi
fi

COMBINED_DEPENDS="$(merge_depends "${SHLIBS_DEPENDS},${EXPLICIT_DEPENDS}")"
INSTALLED_SIZE="$(du -sk --exclude=DEBIAN "$STAGE" 2>/dev/null | awk '{print $1}' || du -sk "$STAGE" | awk '{print $1}')"

{
  printf 'Package: %s\n' "$PKG_NAME"
  printf 'Version: %s\n' "$DEB_VER"
  printf 'Section: %s\n' "$SECTION"
  printf 'Priority: optional\n'
  printf 'Architecture: %s\n' "$ARCH"
  printf 'Installed-Size: %s\n' "$INSTALLED_SIZE"
  if [[ -n "$COMBINED_DEPENDS" ]]; then
    printf 'Depends: %s\n' "$COMBINED_DEPENDS"
  fi
  if [[ -n "$RECOMMENDS" ]]; then
    printf 'Recommends: %s\n' "$RECOMMENDS"
  fi
  printf 'Maintainer: ForgeCue Contributors <forgecue-packages@users.noreply.github.com>\n'
  printf 'Homepage: https://github.com/KaranocaVe/forgecue\n'
  printf 'Description: %s\n' "$DESCRIPTION"
} > "$STAGE/DEBIAN/control"

chmod 0755 "$STAGE/DEBIAN"
chmod 0644 "$STAGE/DEBIAN/control"

OUT_DEB="${OUTPUT}/${PKG_NAME}_${DEB_VER}_${ARCH}.deb"
echo "==> Building ${OUT_DEB}..."
dpkg-deb --root-owner-group --build "$STAGE" "$OUT_DEB"

echo "==> Package metadata:"
dpkg-deb --info "$OUT_DEB"

if command -v lintian >/dev/null 2>&1; then
  echo "==> Running lintian on ${OUT_DEB}..."
  if ! lintian --no-tag-display-limit "$OUT_DEB"; then
    echo "warn: lintian reported findings for ${OUT_DEB} (review output above)" >&2
  fi
else
  echo "note: lintian not installed; skipping lintian QA pass" >&2
fi

echo "==> Successfully created ${OUT_DEB}"
