#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"

VERSION=""
INPUT=""
OUT_DIR=""
ARCH="x64"
DRY_RUN=0
KEEP_APPDIR=0

usage() {
  cat <<'EOF'
Usage: package-appimage-kde.sh --version <ver> --input <staged-dir> --output <out-dir> [options]

Assembles ForgeCueKde.AppDir (with forgecue-kde, libforgecue_cabi.so, optional
velopack_libc shared lib, bundled Qt 6 / KF6 / Kirigami 6 / Kirigami Addons /
Breeze libraries, plugins, QML modules, and custom AppRun) and packs a
self-updating Velopack Linux AppImage via `vpk [linux] pack` on channel
`linux-kde-<arch>`.

Must be built on debian:trixie (Qt 6.8+, Kirigami 6.13+, Kirigami Addons 1.7+).

Options:
  --version <ver>    Release version (e.g. 0.6.0 or v0.6.0; required)
  --input <path>     Staged KDE directory containing bin/forgecue-kde and lib/libforgecue_cabi.so (required)
  --output <dir>     Output directory for Velopack AppImage + releases JSON (required)
  --arch <x64|arm64> Target architecture (default: x64)
  --dry-run          Build and verify ForgeCueKde.AppDir without invoking vpk
  --keep-appdir      Copy assembled ForgeCueKde.AppDir into --output for inspection
  -h, --help         Show this help message
EOF
}

die() {
  echo "error: $*" >&2
  exit 1
}

while [[ $# -gt 0 ]]; do
  case "$1" in
    --version) VERSION="${2:-}"; shift 2 ;;
    --input) INPUT="${2:-}"; shift 2 ;;
    --output) OUT_DIR="${2:-}"; shift 2 ;;
    --arch) ARCH="${2:-}"; shift 2 ;;
    --dry-run) DRY_RUN=1; shift ;;
    --keep-appdir) KEEP_APPDIR=1; shift ;;
    -h|--help) usage; exit 0 ;;
    *) die "unknown argument: $1" ;;
  esac
done

[[ -n "$VERSION" ]] || die "--version is required"
[[ -n "$INPUT" ]] || die "--input is required"
[[ -n "$OUT_DIR" ]] || die "--output is required"
[[ -e "$INPUT" ]] || die "--input path does not exist: $INPUT"

case "$ARCH" in
  x64|arm64) ;;
  *) die "invalid --arch '$ARCH' (expected x64 or arm64)" ;;
esac

VER="${VERSION#v}"
WORK_DIR="$(mktemp -d "${TMPDIR:-/tmp}/forgecue-appimage-kde.XXXXXX")"
trap 'rm -rf "$WORK_DIR"' EXIT

APPDIR="$WORK_DIR/ForgeCueKde.AppDir"
mkdir -p \
  "$APPDIR/usr/bin" \
  "$APPDIR/usr/lib/qt6/plugins" \
  "$APPDIR/usr/lib/qt6/qml" \
  "$APPDIR/usr/share" \
  "$OUT_DIR"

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

BIN_SRC="$(find_first_file \
  "$INPUT/usr/bin/forgecue-kde" \
  "$INPUT/bin/forgecue-kde" \
  "$INPUT/forgecue-kde" || true)"
CABI_SRC="$(find_first_file \
  "$INPUT/usr/lib/forgecue-kde/libforgecue_cabi.so" \
  "$INPUT/usr/lib64/forgecue-kde/libforgecue_cabi.so" \
  "$INPUT/usr/lib/libforgecue_cabi.so" \
  "$INPUT/usr/lib64/libforgecue_cabi.so" \
  "$INPUT/lib/libforgecue_cabi.so" \
  "$INPUT/lib64/libforgecue_cabi.so" \
  "$ROOT_DIR/target/release/libforgecue_cabi.so" || true)"
VELOPACK_LIB_NAME="velopack_libc_linux_${ARCH}_gnu.so"
VELOPACK_LIB_SRC="$(find_first_file \
  "$INPUT/usr/lib/${VELOPACK_LIB_NAME}" \
  "$INPUT/lib/${VELOPACK_LIB_NAME}" \
  "$INPUT/${VELOPACK_LIB_NAME}" \
  "$INPUT/usr/lib/velopack_libc_linux_x64_gnu.so" \
  "$INPUT/lib/velopack_libc_linux_x64_gnu.so" \
  "$INPUT/velopack_libc_linux_x64_gnu.so" || true)"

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
ICON_SVG_SRC="$(find_first_file \
  "$INPUT/usr/share/icons/hicolor/scalable/apps/org.forgecue.kde.svg" \
  "$INPUT/share/icons/hicolor/scalable/apps/org.forgecue.kde.svg" \
  "$ROOT_DIR/apps/linux-kde/data/icons/hicolor/scalable/apps/org.forgecue.kde.svg" || true)"
LICENSE_SRC="$(find_first_file "$INPUT/LICENSE" "$ROOT_DIR/LICENSE" || true)"
NOTICES_SRC="$(find_first_file "$INPUT/THIRD_PARTY_NOTICES.md" "$ROOT_DIR/THIRD_PARTY_NOTICES.md" || true)"

[[ -n "$BIN_SRC" ]] || die "could not locate 'forgecue-kde' binary in $INPUT"
[[ -n "$CABI_SRC" ]] || die "could not locate 'libforgecue_cabi.so' in $INPUT"
[[ -n "$DESKTOP_SRC" ]] || die "missing org.forgecue.kde.desktop"
[[ -n "$METAINFO_SRC" ]] || die "missing org.forgecue.kde.metainfo.xml"
[[ -n "$NOTIFYRC_SRC" ]] || die "missing forgecue.notifyrc"
[[ -n "$ICON_SVG_SRC" ]] || die "missing org.forgecue.kde.svg"

install_file() {
  local mode="$1" src="$2" dst="$3"
  mkdir -p "$(dirname "$dst")"
  install -m "$mode" "$src" "$dst"
}

echo "==> Assembling ForgeCueKde.AppDir (v${VER}, ${ARCH})..."
install_file 0755 "$BIN_SRC" "$APPDIR/usr/bin/forgecue-kde"
install_file 0755 "$CABI_SRC" "$APPDIR/usr/lib/libforgecue_cabi.so"
if [[ -n "$VELOPACK_LIB_SRC" ]]; then
  install_file 0755 "$VELOPACK_LIB_SRC" "$APPDIR/usr/lib/$(basename "$VELOPACK_LIB_SRC")"
fi

if command -v patchelf >/dev/null 2>&1; then
  patchelf --set-rpath '$ORIGIN/../lib' "$APPDIR/usr/bin/forgecue-kde"
fi

install_file 0644 "$DESKTOP_SRC" "$APPDIR/org.forgecue.kde.desktop"
install_file 0644 "$DESKTOP_SRC" "$APPDIR/usr/share/applications/org.forgecue.kde.desktop"
install_file 0644 "$METAINFO_SRC" "$APPDIR/usr/share/metainfo/org.forgecue.kde.metainfo.xml"
install_file 0644 "$NOTIFYRC_SRC" "$APPDIR/usr/share/knotifications6/forgecue.notifyrc"
install_file 0644 "$ICON_SVG_SRC" "$APPDIR/usr/share/icons/hicolor/scalable/apps/org.forgecue.kde.svg"
if [[ -n "$LICENSE_SRC" ]]; then
  install_file 0644 "$LICENSE_SRC" "$APPDIR/usr/share/licenses/forgecue-kde/LICENSE"
fi
if [[ -n "$NOTICES_SRC" ]]; then
  install_file 0644 "$NOTICES_SRC" "$APPDIR/usr/share/licenses/forgecue-kde/THIRD_PARTY_NOTICES.md"
fi

render_icon_png() {
  local svg="$1"
  local png="$2"
  if command -v rsvg-convert >/dev/null 2>&1; then
    rsvg-convert -w 256 -h 256 "$svg" -o "$png"
  elif command -v inkscape >/dev/null 2>&1; then
    inkscape --export-type=png --export-width=256 --export-height=256 --export-filename="$png" "$svg" >/dev/null 2>&1
  elif command -v magick >/dev/null 2>&1; then
    magick -background none -density 256 "$svg" -resize 256x256 "$png"
  elif command -v convert >/dev/null 2>&1; then
    convert -background none -density 256 "$svg" -resize 256x256 "$png"
  elif command -v python3 >/dev/null 2>&1 && python3 -c "import cairosvg" >/dev/null 2>&1; then
    python3 -c 'import cairosvg, sys; cairosvg.svg2png(url=sys.argv[1], write_to=sys.argv[2], output_width=256, output_height=256)' "$svg" "$png"
  elif [[ -f "$ROOT_DIR/assets/logo.png" ]] && command -v python3 >/dev/null 2>&1 && python3 -c "from PIL import Image" >/dev/null 2>&1; then
    python3 -c 'from PIL import Image; import sys; Image.open(sys.argv[1]).resize((256, 256), Image.LANCZOS).save(sys.argv[2])' "$ROOT_DIR/assets/logo.png" "$png"
  elif [[ -f "$ROOT_DIR/assets/logo.png" ]]; then
    cp "$ROOT_DIR/assets/logo.png" "$png"
  else
    die "unable to render PNG icon from $svg (install librsvg2-bin / rsvg-convert, inkscape, or imagemagick)"
  fi
}

render_icon_png "$ICON_SVG_SRC" "$APPDIR/org.forgecue.kde.png"
install_file 0644 "$APPDIR/org.forgecue.kde.png" "$APPDIR/usr/share/icons/hicolor/256x256/apps/org.forgecue.kde.png"
ln -sf "org.forgecue.kde.png" "$APPDIR/.DirIcon"

# Discover system Qt 6 plugin and QML directories (Debian multiarch, Fedora, Arch).
QT6_PLUGINS_DIR=""
QT6_QML_DIR=""
if command -v qtpaths6 >/dev/null 2>&1; then
  QT6_PLUGINS_DIR="$(qtpaths6 --plugin-dir 2>/dev/null || true)"
  QT6_QML_DIR="$(qtpaths6 --query QT_INSTALL_QML 2>/dev/null || true)"
elif command -v qmake6 >/dev/null 2>&1; then
  QT6_PLUGINS_DIR="$(qmake6 -query QT_INSTALL_PLUGINS 2>/dev/null || true)"
  QT6_QML_DIR="$(qmake6 -query QT_INSTALL_QML 2>/dev/null || true)"
fi

if [[ -z "$QT6_PLUGINS_DIR" || ! -d "$QT6_PLUGINS_DIR" ]]; then
  for cand in \
    /usr/lib/x86_64-linux-gnu/qt6/plugins \
    /usr/lib/aarch64-linux-gnu/qt6/plugins \
    /usr/lib64/qt6/plugins \
    /usr/lib/qt6/plugins; do
    if [[ -d "$cand" ]]; then
      QT6_PLUGINS_DIR="$cand"
      break
    fi
  done
fi

if [[ -z "$QT6_QML_DIR" || ! -d "$QT6_QML_DIR" ]]; then
  for cand in \
    /usr/lib/x86_64-linux-gnu/qt6/qml \
    /usr/lib/aarch64-linux-gnu/qt6/qml \
    /usr/lib64/qt6/qml \
    /usr/lib/qt6/qml; do
    if [[ -d "$cand" ]]; then
      QT6_QML_DIR="$cand"
      break
    fi
  done
fi

# Copy essential Qt 6 / KF6 plugins
if [[ -n "$QT6_PLUGINS_DIR" && -d "$QT6_PLUGINS_DIR" ]]; then
  for pdir in \
    platforms \
    styles \
    platformthemes \
    iconengines \
    imageformats \
    tls \
    networkinformation \
    wayland-shell-integration \
    wayland-graphics-integration-client \
    wayland-decoration-client \
    kf6/kirigami; do
    if [[ -d "$QT6_PLUGINS_DIR/$pdir" ]]; then
      mkdir -p "$APPDIR/usr/lib/qt6/plugins/$(dirname "$pdir")"
      cp -a "$QT6_PLUGINS_DIR/$pdir" "$APPDIR/usr/lib/qt6/plugins/$pdir"
    fi
  done
fi

# Copy essential Qt 6 / Kirigami 6 / Kirigami Addons / Breeze QML modules
if [[ -n "$QT6_QML_DIR" && -d "$QT6_QML_DIR" ]]; then
  for qdir in \
    QtCore \
    QtQml \
    QtQuick \
    Qt5Compat \
    org/kde/kirigami \
    org/kde/kirigamiaddons \
    org/kde/desktop \
    org/kde/breeze \
    org/kde/qqc2desktopstyle \
    org/kde/kitemmodels \
    org/kde/sonnet; do
    if [[ -d "$QT6_QML_DIR/$qdir" ]]; then
      mkdir -p "$APPDIR/usr/lib/qt6/qml/$(dirname "$qdir")"
      cp -a "$QT6_QML_DIR/$qdir" "$APPDIR/usr/lib/qt6/qml/$qdir"
    fi
  done
fi

# Bundle Breeze icon themes (light + dark) if installed on build host
for theme in breeze breeze-dark; do
  if [[ -d "/usr/share/icons/$theme" ]]; then
    mkdir -p "$APPDIR/usr/share/icons"
    cp -a "/usr/share/icons/$theme" "$APPDIR/usr/share/icons/"
  fi
done

cat > "$APPDIR/usr/bin/qt.conf" <<'EOF'
[Paths]
Prefix = ../lib/qt6
Plugins = plugins
QmlImports = qml
EOF

# AppImage host-ABI exclusion list
is_excluded_lib() {
  local base="$1"
  case "$base" in
    linux-vdso.so*|ld-linux*.so*|libc.so*|libm.so*|libdl.so*|librt.so*|libpthread.so*|libresolv.so*|libutil.so*|libanl.so*) return 0 ;;
    libstdc++.so*|libgcc_s.so*|libatomic.so*) return 0 ;;
    libGL.so*|libGLX.so*|libGLdispatch.so*|libEGL.so*|libGLES*.so*|libOpenGL.so*|libdrm*.so*|libgbm*.so*|libvulkan*.so*) return 0 ;;
    libX11*.so*|libxcb*.so*|libXau.so*|libXdmcp.so*|libXext.so*|libXfixes.so*|libXi.so*|libXrandr.so*|libXrender.so*|libXcursor.so*|libXdamage.so*|libXcomposite.so*|libXinerama.so*) return 0 ;;
    libwayland-client.so*|libwayland-cursor.so*|libwayland-egl.so*|libwayland-server.so*|libxkbcommon*.so*) return 0 ;;
    libfontconfig.so*|libfreetype.so*|libharfbuzz.so*|libdbus-1.so*|libsystemd.so*|libudev.so*) return 0 ;;
    libasound.so*|libpipewire*.so*|libpulse*.so*|libz.so*|libexpat.so*|libuuid.so*) return 0 ;;
    libnss*.so*|libnsl.so*|libkrb5*.so*|libk5crypto.so*|libgssapi_krb5.so*|libcom_err.so*|libkeyutils.so*|libgpg-error.so*|libgmp.so*) return 0 ;;
    *) return 1 ;;
  esac
}

bundle_elf_deps() {
  command -v ldd >/dev/null 2>&1 || return 0
  local queue_file="$WORK_DIR/ldd-queue.txt"
  local seen_file="$WORK_DIR/ldd-seen.txt"
  : > "$queue_file"
  : > "$seen_file"

  local target
  for target in "$@"; do
    [[ -f "$target" ]] && printf '%s\n' "$target" >> "$queue_file"
  done

  while [[ -s "$queue_file" ]]; do
    local current
    current="$(head -n 1 "$queue_file")"
    tail -n +2 "$queue_file" > "$queue_file.next"
    mv "$queue_file.next" "$queue_file"

    if grep -Fxq -- "$current" "$seen_file"; then
      continue
    fi
    printf '%s\n' "$current" >> "$seen_file"

    while IFS= read -r lib_path; do
      [[ -n "$lib_path" && -f "$lib_path" ]] || continue
      local base
      base="$(basename "$lib_path")"
      if is_excluded_lib "$base"; then
        continue
      fi
      local dest="$APPDIR/usr/lib/$base"
      if [[ ! -f "$dest" ]]; then
        cp -L "$lib_path" "$dest"
        chmod 0755 "$dest"
        printf '%s\n' "$dest" >> "$queue_file"
      fi
    done < <(LD_LIBRARY_PATH="$APPDIR/usr/lib${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}" ldd "$current" 2>/dev/null | awk '/=> \// { print $3 }')
  done
}

ELF_SEEDS=(
  "$APPDIR/usr/bin/forgecue-kde"
  "$APPDIR/usr/lib/libforgecue_cabi.so"
)
if [[ -n "$VELOPACK_LIB_SRC" ]]; then
  ELF_SEEDS+=("$APPDIR/usr/lib/$(basename "$VELOPACK_LIB_SRC")")
fi
while IFS= read -r so_file; do
  ELF_SEEDS+=("$so_file")
done < <(find "$APPDIR/usr/lib/qt6" -type f -name '*.so*' 2>/dev/null)

bundle_elf_deps "${ELF_SEEDS[@]}"

# Generate relocatable AppRun launcher
cat > "$APPDIR/AppRun" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail

HERE="$(dirname "$(readlink -f "$0")")"

export PATH="${HERE}/usr/bin:${PATH}"
export LD_LIBRARY_PATH="${HERE}/usr/lib${LD_LIBRARY_PATH:+:${LD_LIBRARY_PATH}}"
export QT_PLUGIN_PATH="${HERE}/usr/lib/qt6/plugins${QT_PLUGIN_PATH:+:${QT_PLUGIN_PATH}}"
export QML2_IMPORT_PATH="${HERE}/usr/lib/qt6/qml${QML2_IMPORT_PATH:+:${QML2_IMPORT_PATH}}"
export QML_IMPORT_PATH="${HERE}/usr/lib/qt6/qml${QML_IMPORT_PATH:+:${QML_IMPORT_PATH}}"
export XDG_DATA_DIRS="${HERE}/usr/share:${XDG_DATA_DIRS:-/usr/local/share:/usr/share}"
export QT_QUICK_CONTROLS_STYLE="${QT_QUICK_CONTROLS_STYLE:-org.kde.desktop}"

exec "${HERE}/usr/bin/forgecue-kde" "$@"
EOF
chmod 0755 "$APPDIR/AppRun"

# Verify AppDir structure
for required in \
  AppRun \
  org.forgecue.kde.desktop \
  org.forgecue.kde.png \
  usr/bin/forgecue-kde \
  usr/bin/qt.conf \
  usr/lib/libforgecue_cabi.so \
  usr/share/applications/org.forgecue.kde.desktop \
  usr/share/metainfo/org.forgecue.kde.metainfo.xml \
  usr/share/knotifications6/forgecue.notifyrc \
  usr/share/icons/hicolor/scalable/apps/org.forgecue.kde.svg; do
  [[ -e "$APPDIR/$required" ]] || die "AppDir verification failed: missing $required"
done

if [[ "$KEEP_APPDIR" == "1" ]]; then
  rm -rf "$OUT_DIR/ForgeCueKde.AppDir"
  cp -a "$APPDIR" "$OUT_DIR/ForgeCueKde.AppDir"
  echo "==> Preserved AppDir at $OUT_DIR/ForgeCueKde.AppDir"
fi

VPK_ARGS=(
  "[linux]" pack
  -u ForgeCueKde
  -v "$VER"
  -p "$APPDIR"
  -e forgecue-kde
  -r "linux-${ARCH}"
  -c "linux-kde-${ARCH}"
  -o "$OUT_DIR"
  --packTitle "ForgeCue"
  --packAuthors "KaranocaVe"
)

if [[ "$DRY_RUN" == "1" ]]; then
  echo "==> [dry-run] ForgeCueKde.AppDir verified cleanly."
  printf '==> [dry-run] Would execute: vpk'
  printf ' %q' "${VPK_ARGS[@]}"
  printf '\n'
  exit 0
fi

command -v mksquashfs >/dev/null 2>&1 || die "mksquashfs (squashfs-tools) is required to build AppImages"
command -v vpk >/dev/null 2>&1 || die "Velopack CLI 'vpk' not found in PATH (install via: dotnet tool install -g vpk)"

echo "==> Packing Velopack KDE AppImage (channel=linux-kde-${ARCH}, version=${VER})..."
vpk "${VPK_ARGS[@]}"
echo "==> Velopack KDE AppImage output written to $OUT_DIR"
