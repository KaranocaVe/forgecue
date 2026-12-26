#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"

PACKAGE=""
VERSION=""
ARCH=""
INPUT=""
OUTPUT=""
RELEASE_NUM="1"

usage() {
  cat <<'EOF'
Usage: package-rpm.sh --package <cli|gnome|kde> --version <ver> --arch <x86_64|aarch64> --input <staged-dir-or-tarball> --output <out-dir> [--release <n>]

Builds a Fedora 44+ compatible RPM package (.rpm) for ForgeCue CLI, GNOME, or KDE
using the spec files in packaging/rpm/.

Options:
  --package   Package variant: cli, gnome, or kde (required)
  --version   Upstream version (e.g. 0.6.0 or v0.6.0; required)
  --arch      RPM architecture: x86_64 or aarch64 (required)
  --input     Path to staged directory, release .tar.gz tarball, or binary (required)
  --output    Output directory for the resulting .rpm file (required)
  --release   RPM release number (default: 1)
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
    --release) RELEASE_NUM="${2:-}"; shift 2 ;;
    -h|--help) usage; exit 0 ;;
    *) die "unknown argument: $1" ;;
  esac
done

[[ -n "$PACKAGE" ]] || die "--package is required (cli|gnome|kde)"
[[ -n "$VERSION" ]] || die "--version is required"
[[ -n "$ARCH" ]] || die "--arch is required (x86_64|aarch64)"
[[ -n "$INPUT" ]] || die "--input is required"
[[ -n "$OUTPUT" ]] || die "--output is required"
[[ -e "$INPUT" ]] || die "--input path does not exist: $INPUT"

case "$PACKAGE" in
  cli|gnome|kde) ;;
  *) die "invalid --package '$PACKAGE' (expected cli, gnome, or kde)" ;;
esac

case "$ARCH" in
  x86_64|aarch64) ;;
  *) die "invalid --arch '$ARCH' (expected x86_64 or aarch64)" ;;
esac

command -v rpmbuild >/dev/null 2>&1 || die "rpmbuild is required to build .rpm packages"

UPSTREAM_VER="${VERSION#v}"
# Convert SemVer prerelease hyphen (e.g. 0.6.0-rc.1) to RPM tilde (~).
RPM_VER="${UPSTREAM_VER//-/\~}"
PKG_NAME="forgecue-${PACKAGE}"
SPEC_FILE="$ROOT_DIR/packaging/rpm/${PKG_NAME}.spec"
[[ -f "$SPEC_FILE" ]] || die "spec file not found: $SPEC_FILE"

WORK_DIR="$(mktemp -d "${TMPDIR:-/tmp}/forgecue-rpm.XXXXXX")"
trap 'rm -rf "$WORK_DIR"' EXIT

RPM_TOP="$WORK_DIR/rpmbuild"
mkdir -p "$RPM_TOP"/{BUILD,BUILDROOT,RPMS,SOURCES,SPECS,SRPMS} "$OUTPUT"

# Normalize --input (tarball, directory, or raw binary) into a clean source tree.
SRC_IN="$WORK_DIR/input-unpacked"
mkdir -p "$SRC_IN"

if [[ -f "$INPUT" ]]; then
  case "$INPUT" in
    *.tar.gz|*.tgz|*.tar.xz|*.tar.bz2|*.tar)
      tar -xf "$INPUT" -C "$SRC_IN"
      # If archive contains a single top-level directory, descend into it.
      SUBDIRS=()
      while IFS= read -r entry; do
        SUBDIRS+=("$entry")
      done < <(find "$SRC_IN" -mindepth 1 -maxdepth 1)
      if [[ ${#SUBDIRS[@]} -eq 1 && -d "${SUBDIRS[0]}" ]]; then
        SRC_IN="${SUBDIRS[0]}"
      fi
      ;;
    *)
      SRC_IN="$INPUT"
      ;;
  esac
else
  SRC_IN="$INPUT"
fi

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

STAGE="$WORK_DIR/stage/${PKG_NAME}-${RPM_VER}"
mkdir -p "$STAGE"

install_file() {
  local mode="$1" src="$2" dst="$3"
  mkdir -p "$(dirname "$dst")"
  install -m "$mode" "$src" "$dst"
}

install_licenses() {
  local lic_src notices_src
  lic_src="$(find_first_file "$SRC_IN/LICENSE" "$ROOT_DIR/LICENSE" || true)"
  notices_src="$(find_first_file "$SRC_IN/THIRD_PARTY_NOTICES.md" "$ROOT_DIR/THIRD_PARTY_NOTICES.md" || true)"
  [[ -n "$lic_src" ]] || die "missing LICENSE file"
  [[ -n "$notices_src" ]] || die "missing THIRD_PARTY_NOTICES.md file"
  install_file 0644 "$lic_src" "$STAGE/LICENSE"
  install_file 0644 "$notices_src" "$STAGE/THIRD_PARTY_NOTICES.md"
}

case "$PACKAGE" in
  cli)
    if [[ -f "$SRC_IN" ]]; then
      BIN_SRC="$SRC_IN"
    else
      BIN_SRC="$(find_first_file \
        "$SRC_IN/usr/bin/forgecue" \
        "$SRC_IN/bin/forgecue" \
        "$SRC_IN/forgecue" || true)"
    fi
    [[ -n "$BIN_SRC" ]] || die "could not locate 'forgecue' binary in $INPUT"
    install_file 0755 "$BIN_SRC" "$STAGE/bin/forgecue"

    BASH_COMP="$(find_first_file \
      "$SRC_IN/usr/share/bash-completion/completions/forgecue" \
      "$SRC_IN/share/bash-completion/completions/forgecue" \
      "$SRC_IN/completions/forgecue.bash" || true)"
    ZSH_COMP="$(find_first_file \
      "$SRC_IN/usr/share/zsh/site-functions/_forgecue" \
      "$SRC_IN/share/zsh/site-functions/_forgecue" \
      "$SRC_IN/usr/share/zsh/vendor-completions/_forgecue" \
      "$SRC_IN/completions/_forgecue" || true)"
    FISH_COMP="$(find_first_file \
      "$SRC_IN/usr/share/fish/vendor_completions.d/forgecue.fish" \
      "$SRC_IN/share/fish/vendor_completions.d/forgecue.fish" \
      "$SRC_IN/completions/forgecue.fish" || true)"

    if [[ -n "$BASH_COMP" ]]; then
      install_file 0644 "$BASH_COMP" "$STAGE/share/bash-completion/completions/forgecue"
    else
      mkdir -p "$STAGE/share/bash-completion/completions"
      "$STAGE/bin/forgecue" completions bash > "$STAGE/share/bash-completion/completions/forgecue" \
        || die "failed to generate bash completion (for cross-arch builds, pre-stage completions in --input)"
    fi

    if [[ -n "$ZSH_COMP" ]]; then
      install_file 0644 "$ZSH_COMP" "$STAGE/share/zsh/site-functions/_forgecue"
    else
      mkdir -p "$STAGE/share/zsh/site-functions"
      "$STAGE/bin/forgecue" completions zsh > "$STAGE/share/zsh/site-functions/_forgecue" \
        || die "failed to generate zsh completion (for cross-arch builds, pre-stage completions in --input)"
    fi

    if [[ -n "$FISH_COMP" ]]; then
      install_file 0644 "$FISH_COMP" "$STAGE/share/fish/vendor_completions.d/forgecue.fish"
    else
      mkdir -p "$STAGE/share/fish/vendor_completions.d"
      "$STAGE/bin/forgecue" completions fish > "$STAGE/share/fish/vendor_completions.d/forgecue.fish" \
        || die "failed to generate fish completion (for cross-arch builds, pre-stage completions in --input)"
    fi
    ;;

  gnome)
    if [[ -f "$SRC_IN" ]]; then
      BIN_SRC="$SRC_IN"
    else
      BIN_SRC="$(find_first_file \
        "$SRC_IN/usr/bin/forgecue-gnome" \
        "$SRC_IN/bin/forgecue-gnome" \
        "$SRC_IN/forgecue-gnome" || true)"
    fi
    [[ -n "$BIN_SRC" ]] || die "could not locate 'forgecue-gnome' binary in $INPUT"

    DESKTOP_SRC="$(find_first_file \
      "$SRC_IN/usr/share/applications/io.forgecue.Gnome.desktop" \
      "$SRC_IN/share/applications/io.forgecue.Gnome.desktop" \
      "$ROOT_DIR/apps/linux-gnome/data/io.forgecue.Gnome.desktop" || true)"
    METAINFO_SRC="$(find_first_file \
      "$SRC_IN/usr/share/metainfo/io.forgecue.Gnome.metainfo.xml" \
      "$SRC_IN/share/metainfo/io.forgecue.Gnome.metainfo.xml" \
      "$ROOT_DIR/apps/linux-gnome/data/io.forgecue.Gnome.metainfo.xml" || true)"
    ICON_SRC="$(find_first_file \
      "$SRC_IN/usr/share/icons/hicolor/scalable/apps/io.forgecue.Gnome.svg" \
      "$SRC_IN/share/icons/hicolor/scalable/apps/io.forgecue.Gnome.svg" \
      "$ROOT_DIR/apps/linux-gnome/data/icons/hicolor/scalable/apps/io.forgecue.Gnome.svg" || true)"

    [[ -n "$DESKTOP_SRC" ]] || die "missing io.forgecue.Gnome.desktop"
    [[ -n "$METAINFO_SRC" ]] || die "missing io.forgecue.Gnome.metainfo.xml"
    [[ -n "$ICON_SRC" ]] || die "missing io.forgecue.Gnome.svg"

    install_file 0755 "$BIN_SRC" "$STAGE/bin/forgecue-gnome"
    install_file 0644 "$DESKTOP_SRC" "$STAGE/share/applications/io.forgecue.Gnome.desktop"
    install_file 0644 "$METAINFO_SRC" "$STAGE/share/metainfo/io.forgecue.Gnome.metainfo.xml"
    install_file 0644 "$ICON_SRC" "$STAGE/share/icons/hicolor/scalable/apps/io.forgecue.Gnome.svg"
    ;;

  kde)
    BIN_SRC="$(find_first_file \
      "$SRC_IN/usr/bin/forgecue-kde" \
      "$SRC_IN/bin/forgecue-kde" \
      "$SRC_IN/forgecue-kde" || true)"
    CABI_SRC="$(find_first_file \
      "$SRC_IN/usr/lib64/forgecue-kde/libforgecue_cabi.so" \
      "$SRC_IN/usr/lib/forgecue-kde/libforgecue_cabi.so" \
      "$SRC_IN/usr/lib64/libforgecue_cabi.so" \
      "$SRC_IN/usr/lib/libforgecue_cabi.so" \
      "$SRC_IN/lib64/libforgecue_cabi.so" \
      "$SRC_IN/lib/libforgecue_cabi.so" \
      "$ROOT_DIR/target/release/libforgecue_cabi.so" || true)"
    DESKTOP_SRC="$(find_first_file \
      "$SRC_IN/usr/share/applications/org.forgecue.kde.desktop" \
      "$SRC_IN/share/applications/org.forgecue.kde.desktop" \
      "$ROOT_DIR/apps/linux-kde/data/org.forgecue.kde.desktop" || true)"
    METAINFO_SRC="$(find_first_file \
      "$SRC_IN/usr/share/metainfo/org.forgecue.kde.metainfo.xml" \
      "$SRC_IN/share/metainfo/org.forgecue.kde.metainfo.xml" \
      "$ROOT_DIR/apps/linux-kde/data/org.forgecue.kde.metainfo.xml" || true)"
    NOTIFYRC_SRC="$(find_first_file \
      "$SRC_IN/usr/share/knotifications6/forgecue.notifyrc" \
      "$SRC_IN/share/knotifications6/forgecue.notifyrc" \
      "$ROOT_DIR/apps/linux-kde/data/forgecue.notifyrc" || true)"
    ICON_SRC="$(find_first_file \
      "$SRC_IN/usr/share/icons/hicolor/scalable/apps/org.forgecue.kde.svg" \
      "$SRC_IN/share/icons/hicolor/scalable/apps/org.forgecue.kde.svg" \
      "$ROOT_DIR/apps/linux-kde/data/icons/hicolor/scalable/apps/org.forgecue.kde.svg" || true)"

    [[ -n "$BIN_SRC" ]] || die "could not locate 'forgecue-kde' binary in $INPUT"
    [[ -n "$CABI_SRC" ]] || die "could not locate 'libforgecue_cabi.so' in $INPUT"
    [[ -n "$DESKTOP_SRC" ]] || die "missing org.forgecue.kde.desktop"
    [[ -n "$METAINFO_SRC" ]] || die "missing org.forgecue.kde.metainfo.xml"
    [[ -n "$NOTIFYRC_SRC" ]] || die "missing forgecue.notifyrc"
    [[ -n "$ICON_SRC" ]] || die "missing org.forgecue.kde.svg"

    install_file 0755 "$BIN_SRC" "$STAGE/bin/forgecue-kde"
    install_file 0755 "$CABI_SRC" "$STAGE/lib/libforgecue_cabi.so"
    install_file 0644 "$DESKTOP_SRC" "$STAGE/share/applications/org.forgecue.kde.desktop"
    install_file 0644 "$METAINFO_SRC" "$STAGE/share/metainfo/org.forgecue.kde.metainfo.xml"
    install_file 0644 "$NOTIFYRC_SRC" "$STAGE/share/knotifications6/forgecue.notifyrc"
    install_file 0644 "$ICON_SRC" "$STAGE/share/icons/hicolor/scalable/apps/org.forgecue.kde.svg"
    ;;
esac

install_licenses

TARBALL_NAME="${PKG_NAME}-${RPM_VER}.tar.gz"
tar -czf "$RPM_TOP/SOURCES/$TARBALL_NAME" -C "$WORK_DIR/stage" "${PKG_NAME}-${RPM_VER}"

echo "==> Building RPM for ${PKG_NAME} ${RPM_VER} (${ARCH})..."
rpmbuild -bb \
  --target "$ARCH" \
  --define "_topdir $RPM_TOP" \
  --define "version $RPM_VER" \
  --define "release_num $RELEASE_NUM" \
  --define "source_tarball $TARBALL_NAME" \
  "$SPEC_FILE"

BUILT_RPMS=()
while IFS= read -r rpm_path; do
  BUILT_RPMS+=("$rpm_path")
done < <(find "$RPM_TOP/RPMS" -type f -name '*.rpm' | sort)

[[ ${#BUILT_RPMS[@]} -gt 0 ]] || die "rpmbuild succeeded but produced no .rpm files"

for rpm_path in "${BUILT_RPMS[@]}"; do
  base="$(basename "$rpm_path")"
  cp -f "$rpm_path" "$OUTPUT/$base"
  echo "==> Built: $OUTPUT/$base"

  if command -v rpm >/dev/null 2>&1; then
    echo "--- RPM Requires ($base) ---"
    rpm -qp --requires "$OUTPUT/$base" || true
  fi

  if command -v rpmlint >/dev/null 2>&1; then
    echo "==> Running rpmlint on $OUTPUT/$base..."
    if ! rpmlint "$OUTPUT/$base"; then
      echo "warn: rpmlint reported findings for $OUTPUT/$base (review output above)" >&2
    fi
  else
    echo "note: rpmlint not installed; skipping rpmlint QA pass" >&2
  fi
done
