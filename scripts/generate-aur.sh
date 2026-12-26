#!/usr/bin/env bash
set -euo pipefail

VERSION=""
CHECKSUMS=""
OUTPUT=""
PKGREL="1"
REPO_URL="https://github.com/KaranocaVe/forgecue"

usage() {
  cat <<'EOF'
Usage: generate-aur.sh --version <ver> --checksums <SHA256SUMS.txt> --output <dir> [--pkgrel <n>]

Generates Arch Linux AUR PKGBUILD and .SRCINFO files for:
  - forgecue-cli-bin
  - forgecue-gnome-bin
  - forgecue-kde-bin

Options:
  --version    Upstream release version (e.g. 0.6.0 or v0.6.0; required)
  --checksums  Path to release SHA256SUMS.txt (required)
  --output     Output directory where package subdirectories will be written (required)
  --pkgrel     Arch PKGBUILD pkgrel integer (default: 1)
  -h, --help   Show this help message
EOF
}

die() {
  echo "error: $*" >&2
  exit 1
}

while [[ $# -gt 0 ]]; do
  case "$1" in
    --version) VERSION="${2:-}"; shift 2 ;;
    --checksums) CHECKSUMS="${2:-}"; shift 2 ;;
    --output) OUTPUT="${2:-}"; shift 2 ;;
    --pkgrel) PKGREL="${2:-}"; shift 2 ;;
    -h|--help) usage; exit 0 ;;
    *) die "unknown argument: $1" ;;
  esac
done

[[ -n "$VERSION" ]] || die "--version is required"
[[ -n "$CHECKSUMS" ]] || die "--checksums is required"
[[ -n "$OUTPUT" ]] || die "--output is required"
[[ -f "$CHECKSUMS" ]] || die "checksums file not found: $CHECKSUMS"
[[ "$PKGREL" =~ ^[0-9]+$ ]] || die "--pkgrel must be a positive integer"

UPSTREAM_VER="${VERSION#v}"
TAG="v${UPSTREAM_VER}"
# Arch pkgver cannot contain hyphens; replace '-' with '.' while keeping _upstream_ver for URLs.
PKGVER="${UPSTREAM_VER//-/.}"
RELEASE_BASE="${REPO_URL}/releases/download/${TAG}"

# Look up a sha256 checksum in SHA256SUMS.txt by filename (supports optional leading './' or '*').
lookup_sha256() {
  local target="$1"
  awk -v f="$target" '
    NF >= 2 {
      name = $2
      sub(/^\*/, "", name)
      sub(/^\.\//, "", name)
      sub(/^.*\//, "", name)
      if (name == f) {
        print $1
        exit 0
      }
    }
  ' "$CHECKSUMS"
}

find_asset() {
  local candidate sha
  for candidate in "$@"; do
    sha="$(lookup_sha256 "$candidate")"
    if [[ -n "$sha" ]]; then
      [[ "$sha" =~ ^[0-9a-fA-F]{64}$ ]] || die "invalid SHA-256 '$sha' for $candidate"
      printf '%s %s\n' "$candidate" "$sha"
      return 0
    fi
  done
  return 1
}

mkdir -p "$OUTPUT"

# ---------------------------------------------------------------------------
# 1. forgecue-cli-bin
# ---------------------------------------------------------------------------
CLI_X64_INFO="$(find_asset \
  "forgecue-${TAG}-x86_64-unknown-linux-gnu.tar.gz" \
  "forgecue-${UPSTREAM_VER}-x86_64-unknown-linux-gnu.tar.gz" || true)"
[[ -n "$CLI_X64_INFO" ]] || die "missing x86_64 CLI tarball checksum in $CHECKSUMS"
read -r CLI_X64_FILE CLI_X64_SHA <<< "$CLI_X64_INFO"

CLI_ARM64_INFO="$(find_asset \
  "forgecue-${TAG}-aarch64-unknown-linux-gnu.tar.gz" \
  "forgecue-${UPSTREAM_VER}-aarch64-unknown-linux-gnu.tar.gz" || true)"
CLI_ARM64_FILE=""
CLI_ARM64_SHA=""
if [[ -n "$CLI_ARM64_INFO" ]]; then
  read -r CLI_ARM64_FILE CLI_ARM64_SHA <<< "$CLI_ARM64_INFO"
fi

CLI_DIR="$OUTPUT/forgecue-cli-bin"
mkdir -p "$CLI_DIR"

{
  cat <<EOF
# Maintainer: ForgeCue Contributors <forgecue-packages@users.noreply.github.com>
pkgname=forgecue-cli-bin
_upstream_ver=${UPSTREAM_VER}
pkgver=${PKGVER}
pkgrel=${PKGREL}
pkgdesc='Unified multi-source developer notification CLI client (prebuilt binary)'
EOF
  if [[ -n "$CLI_ARM64_FILE" ]]; then
    echo "arch=('x86_64' 'aarch64')"
  else
    echo "arch=('x86_64')"
  fi
  cat <<EOF
url='${REPO_URL}'
license=('MIT')
depends=('glibc' 'gcc-libs')
optdepends=('libsecret: system keyring credential storage via Secret Service')
provides=('forgecue-cli')
conflicts=('forgecue-cli')
options=('!strip' '!debug')
source_x86_64=("${CLI_X64_FILE}::${RELEASE_BASE}/${CLI_X64_FILE}")
sha256sums_x86_64=('${CLI_X64_SHA}')
EOF
  if [[ -n "$CLI_ARM64_FILE" ]]; then
    echo "source_aarch64=(\"${CLI_ARM64_FILE}::${RELEASE_BASE}/${CLI_ARM64_FILE}\")"
    echo "sha256sums_aarch64=('${CLI_ARM64_SHA}')"
  fi
  cat <<'EOF'

package() {
  cd "${srcdir}"
  install -Dm755 forgecue "${pkgdir}/usr/bin/forgecue"

  install -dm755 \
    "${pkgdir}/usr/share/bash-completion/completions" \
    "${pkgdir}/usr/share/zsh/site-functions" \
    "${pkgdir}/usr/share/fish/vendor_completions.d"
  ./forgecue completions bash > "${pkgdir}/usr/share/bash-completion/completions/forgecue"
  ./forgecue completions zsh > "${pkgdir}/usr/share/zsh/site-functions/_forgecue"
  ./forgecue completions fish > "${pkgdir}/usr/share/fish/vendor_completions.d/forgecue.fish"

  install -Dm644 LICENSE "${pkgdir}/usr/share/licenses/${pkgname}/LICENSE"
  install -Dm644 THIRD_PARTY_NOTICES.md "${pkgdir}/usr/share/licenses/${pkgname}/THIRD_PARTY_NOTICES.md"
}
EOF
} > "$CLI_DIR/PKGBUILD"

{
  cat <<EOF
pkgbase = forgecue-cli-bin
	pkgdesc = Unified multi-source developer notification CLI client (prebuilt binary)
	pkgver = ${PKGVER}
	pkgrel = ${PKGREL}
	url = ${REPO_URL}
	arch = x86_64
EOF
  if [[ -n "$CLI_ARM64_FILE" ]]; then
    printf '\tarch = aarch64\n'
  fi
  cat <<EOF
	license = MIT
	depends = glibc
	depends = gcc-libs
	optdepends = libsecret: system keyring credential storage via Secret Service
	provides = forgecue-cli
	conflicts = forgecue-cli
	options = !strip
	options = !debug
	source_x86_64 = ${CLI_X64_FILE}::${RELEASE_BASE}/${CLI_X64_FILE}
	sha256sums_x86_64 = ${CLI_X64_SHA}
EOF
  if [[ -n "$CLI_ARM64_FILE" ]]; then
    printf '\tsource_aarch64 = %s::%s/%s\n' "$CLI_ARM64_FILE" "$RELEASE_BASE" "$CLI_ARM64_FILE"
    printf '\tsha256sums_aarch64 = %s\n' "$CLI_ARM64_SHA"
  fi
  printf '\npkgname = forgecue-cli-bin\n'
} > "$CLI_DIR/.SRCINFO"

# ---------------------------------------------------------------------------
# 2. forgecue-gnome-bin
# ---------------------------------------------------------------------------
GNOME_X64_INFO="$(find_asset \
  "forgecue-gnome-${UPSTREAM_VER}-linux-x86_64.tar.gz" \
  "forgecue-gnome-${TAG}-linux-x86_64.tar.gz" || true)"
[[ -n "$GNOME_X64_INFO" ]] || die "missing x86_64 GNOME tarball checksum in $CHECKSUMS"
read -r GNOME_X64_FILE GNOME_X64_SHA <<< "$GNOME_X64_INFO"

GNOME_ARM64_INFO="$(find_asset \
  "forgecue-gnome-${UPSTREAM_VER}-linux-aarch64.tar.gz" \
  "forgecue-gnome-${TAG}-linux-aarch64.tar.gz" || true)"
GNOME_ARM64_FILE=""
GNOME_ARM64_SHA=""
if [[ -n "$GNOME_ARM64_INFO" ]]; then
  read -r GNOME_ARM64_FILE GNOME_ARM64_SHA <<< "$GNOME_ARM64_INFO"
fi

GNOME_DIR="$OUTPUT/forgecue-gnome-bin"
mkdir -p "$GNOME_DIR"

{
  cat <<EOF
# Maintainer: ForgeCue Contributors <forgecue-packages@users.noreply.github.com>
pkgname=forgecue-gnome-bin
_upstream_ver=${UPSTREAM_VER}
pkgver=${PKGVER}
pkgrel=${PKGREL}
pkgdesc='Native GNOME (GTK 4 + Libadwaita) developer notification inbox (prebuilt binary)'
EOF
  if [[ -n "$GNOME_ARM64_FILE" ]]; then
    echo "arch=('x86_64' 'aarch64')"
  else
    echo "arch=('x86_64')"
  fi
  cat <<EOF
url='${REPO_URL}'
license=('MIT')
depends=(
  'glibc'
  'gcc-libs'
  'glib2'
  'gtk4'
  'libadwaita'
  'adwaita-icon-theme'
  'gsettings-desktop-schemas'
  'hicolor-icon-theme'
)
optdepends=(
  'gnome-keyring: Secret Service credential storage'
  'xdg-utils: open notification URLs in default browser'
)
provides=('forgecue-gnome')
conflicts=('forgecue-gnome')
options=('!strip' '!debug')
source_x86_64=("${GNOME_X64_FILE}::${RELEASE_BASE}/${GNOME_X64_FILE}")
sha256sums_x86_64=('${GNOME_X64_SHA}')
EOF
  if [[ -n "$GNOME_ARM64_FILE" ]]; then
    echo "source_aarch64=(\"${GNOME_ARM64_FILE}::${RELEASE_BASE}/${GNOME_ARM64_FILE}\")"
    echo "sha256sums_aarch64=('${GNOME_ARM64_SHA}')"
  fi
  cat <<'EOF'

package() {
  cd "${srcdir}/forgecue-gnome-${_upstream_ver}-linux-${CARCH}"
  install -Dm755 bin/forgecue-gnome "${pkgdir}/usr/bin/forgecue-gnome"
  install -Dm644 share/applications/io.forgecue.Gnome.desktop \
    "${pkgdir}/usr/share/applications/io.forgecue.Gnome.desktop"
  install -Dm644 share/metainfo/io.forgecue.Gnome.metainfo.xml \
    "${pkgdir}/usr/share/metainfo/io.forgecue.Gnome.metainfo.xml"
  install -Dm644 share/icons/hicolor/scalable/apps/io.forgecue.Gnome.svg \
    "${pkgdir}/usr/share/icons/hicolor/scalable/apps/io.forgecue.Gnome.svg"
  install -Dm644 LICENSE "${pkgdir}/usr/share/licenses/${pkgname}/LICENSE"
  install -Dm644 THIRD_PARTY_NOTICES.md "${pkgdir}/usr/share/licenses/${pkgname}/THIRD_PARTY_NOTICES.md"
}
EOF
} > "$GNOME_DIR/PKGBUILD"

{
  cat <<EOF
pkgbase = forgecue-gnome-bin
	pkgdesc = Native GNOME (GTK 4 + Libadwaita) developer notification inbox (prebuilt binary)
	pkgver = ${PKGVER}
	pkgrel = ${PKGREL}
	url = ${REPO_URL}
	arch = x86_64
EOF
  if [[ -n "$GNOME_ARM64_FILE" ]]; then
    printf '\tarch = aarch64\n'
  fi
  cat <<EOF
	license = MIT
	depends = glibc
	depends = gcc-libs
	depends = glib2
	depends = gtk4
	depends = libadwaita
	depends = adwaita-icon-theme
	depends = gsettings-desktop-schemas
	depends = hicolor-icon-theme
	optdepends = gnome-keyring: Secret Service credential storage
	optdepends = xdg-utils: open notification URLs in default browser
	provides = forgecue-gnome
	conflicts = forgecue-gnome
	options = !strip
	options = !debug
	source_x86_64 = ${GNOME_X64_FILE}::${RELEASE_BASE}/${GNOME_X64_FILE}
	sha256sums_x86_64 = ${GNOME_X64_SHA}
EOF
  if [[ -n "$GNOME_ARM64_FILE" ]]; then
    printf '\tsource_aarch64 = %s::%s/%s\n' "$GNOME_ARM64_FILE" "$RELEASE_BASE" "$GNOME_ARM64_FILE"
    printf '\tsha256sums_aarch64 = %s\n' "$GNOME_ARM64_SHA"
  fi
  printf '\npkgname = forgecue-gnome-bin\n'
} > "$GNOME_DIR/.SRCINFO"

# ---------------------------------------------------------------------------
# 3. forgecue-kde-bin
# ---------------------------------------------------------------------------
KDE_X64_INFO="$(find_asset \
  "forgecue-kde-${UPSTREAM_VER}-linux-x86_64.tar.gz" \
  "forgecue-kde-${TAG}-linux-x86_64.tar.gz" || true)"
[[ -n "$KDE_X64_INFO" ]] || die "missing x86_64 KDE tarball checksum in $CHECKSUMS"
read -r KDE_X64_FILE KDE_X64_SHA <<< "$KDE_X64_INFO"

KDE_ARM64_INFO="$(find_asset \
  "forgecue-kde-${UPSTREAM_VER}-linux-aarch64.tar.gz" \
  "forgecue-kde-${TAG}-linux-aarch64.tar.gz" || true)"
KDE_ARM64_FILE=""
KDE_ARM64_SHA=""
if [[ -n "$KDE_ARM64_INFO" ]]; then
  read -r KDE_ARM64_FILE KDE_ARM64_SHA <<< "$KDE_ARM64_INFO"
fi

KDE_DIR="$OUTPUT/forgecue-kde-bin"
mkdir -p "$KDE_DIR"

{
  cat <<EOF
# Maintainer: ForgeCue Contributors <forgecue-packages@users.noreply.github.com>
pkgname=forgecue-kde-bin
_upstream_ver=${UPSTREAM_VER}
pkgver=${PKGVER}
pkgrel=${PKGREL}
pkgdesc='Native KDE Plasma 6 (Qt 6 + Kirigami 6) developer notification hub (prebuilt binary)'
EOF
  if [[ -n "$KDE_ARM64_FILE" ]]; then
    echo "arch=('x86_64' 'aarch64')"
  else
    echo "arch=('x86_64')"
  fi
  cat <<EOF
url='${REPO_URL}'
license=('MIT')
depends=(
  'glibc'
  'gcc-libs'
  'qt6-base'
  'qt6-declarative'
  'qt6-svg'
  'kirigami'
  'kirigami-addons'
  'kstatusnotifieritem'
  'knotifications'
  'kwindowsystem'
  'kiconthemes'
  'kcolorscheme'
  'ki18n'
  'kcoreaddons'
  'kconfig'
  'qqc2-desktop-style'
  'breeze-icons'
  'hicolor-icon-theme'
)
optdepends=(
  'breeze: native Breeze QStyle integration'
  'plasma-integration: KDE Plasma platform theme integration'
  'kwallet: Secret Service credential storage'
  'xdg-utils: open notification URLs in default browser'
)
provides=('forgecue-kde')
conflicts=('forgecue-kde')
options=('!strip' '!debug')
source_x86_64=("${KDE_X64_FILE}::${RELEASE_BASE}/${KDE_X64_FILE}")
sha256sums_x86_64=('${KDE_X64_SHA}')
EOF
  if [[ -n "$KDE_ARM64_FILE" ]]; then
    echo "source_aarch64=(\"${KDE_ARM64_FILE}::${RELEASE_BASE}/${KDE_ARM64_FILE}\")"
    echo "sha256sums_aarch64=('${KDE_ARM64_SHA}')"
  fi
  cat <<'EOF'

package() {
  cd "${srcdir}/forgecue-kde-${_upstream_ver}-linux-${CARCH}"
  install -Dm755 bin/forgecue-kde "${pkgdir}/usr/bin/forgecue-kde"
  install -Dm755 lib/libforgecue_cabi.so "${pkgdir}/usr/lib/libforgecue_cabi.so"
  install -Dm644 share/applications/org.forgecue.kde.desktop \
    "${pkgdir}/usr/share/applications/org.forgecue.kde.desktop"
  install -Dm644 share/metainfo/org.forgecue.kde.metainfo.xml \
    "${pkgdir}/usr/share/metainfo/org.forgecue.kde.metainfo.xml"
  install -Dm644 share/knotifications6/forgecue.notifyrc \
    "${pkgdir}/usr/share/knotifications6/forgecue.notifyrc"
  install -Dm644 share/icons/hicolor/scalable/apps/org.forgecue.kde.svg \
    "${pkgdir}/usr/share/icons/hicolor/scalable/apps/org.forgecue.kde.svg"
  install -Dm644 LICENSE "${pkgdir}/usr/share/licenses/${pkgname}/LICENSE"
  install -Dm644 THIRD_PARTY_NOTICES.md "${pkgdir}/usr/share/licenses/${pkgname}/THIRD_PARTY_NOTICES.md"
}
EOF
} > "$KDE_DIR/PKGBUILD"

{
  cat <<EOF
pkgbase = forgecue-kde-bin
	pkgdesc = Native KDE Plasma 6 (Qt 6 + Kirigami 6) developer notification hub (prebuilt binary)
	pkgver = ${PKGVER}
	pkgrel = ${PKGREL}
	url = ${REPO_URL}
	arch = x86_64
EOF
  if [[ -n "$KDE_ARM64_FILE" ]]; then
    printf '\tarch = aarch64\n'
  fi
  cat <<EOF
	license = MIT
	depends = glibc
	depends = gcc-libs
	depends = qt6-base
	depends = qt6-declarative
	depends = qt6-svg
	depends = kirigami
	depends = kirigami-addons
	depends = kstatusnotifieritem
	depends = knotifications
	depends = kwindowsystem
	depends = kiconthemes
	depends = kcolorscheme
	depends = ki18n
	depends = kcoreaddons
	depends = kconfig
	depends = qqc2-desktop-style
	depends = breeze-icons
	depends = hicolor-icon-theme
	optdepends = breeze: native Breeze QStyle integration
	optdepends = plasma-integration: KDE Plasma platform theme integration
	optdepends = kwallet: Secret Service credential storage
	optdepends = xdg-utils: open notification URLs in default browser
	provides = forgecue-kde
	conflicts = forgecue-kde
	options = !strip
	options = !debug
	source_x86_64 = ${KDE_X64_FILE}::${RELEASE_BASE}/${KDE_X64_FILE}
	sha256sums_x86_64 = ${KDE_X64_SHA}
EOF
  if [[ -n "$KDE_ARM64_FILE" ]]; then
    printf '\tsource_aarch64 = %s::%s/%s\n' "$KDE_ARM64_FILE" "$RELEASE_BASE" "$KDE_ARM64_FILE"
    printf '\tsha256sums_aarch64 = %s\n' "$KDE_ARM64_SHA"
  fi
  printf '\npkgname = forgecue-kde-bin\n'
} > "$KDE_DIR/.SRCINFO"

echo "==> Generated AUR packages in $OUTPUT:"
for pkg in forgecue-cli-bin forgecue-gnome-bin forgecue-kde-bin; do
  echo "  - $OUTPUT/$pkg/{PKGBUILD,.SRCINFO}"
done
