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
Usage: package-appimage-gnome.sh --version <ver> --input <staged-dir-or-binary> --output <out-dir> [options]

Assembles ForgeCueGnome.AppDir (with bundled GTK 4 / Libadwaita / Adwaita icons /
GSettings schemas / GdkPixbuf loaders / custom AppRun) and packs a self-updating
Velopack Linux AppImage via `vpk [linux] pack` on channel `linux-gnome-<arch>`.

Must be built on debian:trixie (GTK 4.18+, Libadwaita 1.7+).

Options:
  --version <ver>    Release version (e.g. 0.6.0 or v0.6.0; required)
  --input <path>     Staged GNOME directory or compiled forgecue-gnome binary (required)
  --output <dir>     Output directory for Velopack AppImage + releases JSON (required)
  --arch <x64|arm64> Target architecture (default: x64)
  --dry-run          Build and verify ForgeCueGnome.AppDir without invoking vpk
  --keep-appdir      Copy assembled ForgeCueGnome.AppDir into --output for inspection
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
WORK_DIR="$(mktemp -d "${TMPDIR:-/tmp}/forgecue-appimage-gnome.XXXXXX")"
trap 'rm -rf "$WORK_DIR"' EXIT

APPDIR="$WORK_DIR/ForgeCueGnome.AppDir"
mkdir -p "$APPDIR/usr/bin" "$APPDIR/usr/lib" "$APPDIR/usr/share" "$OUT_DIR"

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

# Resolve staged inputs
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
ICON_SVG_SRC="$(find_first_file \
  "$INPUT/usr/share/icons/hicolor/scalable/apps/io.forgecue.Gnome.svg" \
  "$INPUT/share/icons/hicolor/scalable/apps/io.forgecue.Gnome.svg" \
  "$ROOT_DIR/apps/linux-gnome/data/icons/hicolor/scalable/apps/io.forgecue.Gnome.svg" || true)"
LICENSE_SRC="$(find_first_file "$INPUT/LICENSE" "$ROOT_DIR/LICENSE" || true)"
NOTICES_SRC="$(find_first_file "$INPUT/THIRD_PARTY_NOTICES.md" "$ROOT_DIR/THIRD_PARTY_NOTICES.md" || true)"

[[ -n "$DESKTOP_SRC" ]] || die "missing io.forgecue.Gnome.desktop"
[[ -n "$METAINFO_SRC" ]] || die "missing io.forgecue.Gnome.metainfo.xml"
[[ -n "$ICON_SVG_SRC" ]] || die "missing io.forgecue.Gnome.svg"

install_file() {
  local mode="$1" src="$2" dst="$3"
  mkdir -p "$(dirname "$dst")"
  install -m "$mode" "$src" "$dst"
}

echo "==> Assembling ForgeCueGnome.AppDir (v${VER}, ${ARCH})..."
install_file 0755 "$BIN_SRC" "$APPDIR/usr/bin/forgecue-gnome"
install_file 0644 "$DESKTOP_SRC" "$APPDIR/io.forgecue.Gnome.desktop"
install_file 0644 "$DESKTOP_SRC" "$APPDIR/usr/share/applications/io.forgecue.Gnome.desktop"
install_file 0644 "$METAINFO_SRC" "$APPDIR/usr/share/metainfo/io.forgecue.Gnome.metainfo.xml"
install_file 0644 "$ICON_SVG_SRC" "$APPDIR/usr/share/icons/hicolor/scalable/apps/io.forgecue.Gnome.svg"
if [[ -n "$LICENSE_SRC" ]]; then
  install_file 0644 "$LICENSE_SRC" "$APPDIR/usr/share/licenses/forgecue-gnome/LICENSE"
fi
if [[ -n "$NOTICES_SRC" ]]; then
  install_file 0644 "$NOTICES_SRC" "$APPDIR/usr/share/licenses/forgecue-gnome/THIRD_PARTY_NOTICES.md"
fi

# Render 256x256 PNG icon from SVG (required by AppImage / Velopack desktop integration).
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

render_icon_png "$ICON_SVG_SRC" "$APPDIR/io.forgecue.Gnome.png"
install_file 0644 "$APPDIR/io.forgecue.Gnome.png" "$APPDIR/usr/share/icons/hicolor/256x256/apps/io.forgecue.Gnome.png"
ln -sf "io.forgecue.Gnome.png" "$APPDIR/.DirIcon"

# AppImage host-ABI exclusion list: never bundle glibc, C++ runtime, OpenGL/Vulkan/Mesa, or X11/Wayland host ABI libs.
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
    done < <(ldd "$current" 2>/dev/null | awk '/=> \// { print $3 }')
  done
}

# Bundle GTK 4 / Libadwaita / GdkPixbuf / GIO runtime assets when present on Linux build host.
EXTRA_ELF_TARGETS=()

# 1. GdkPixbuf loaders + relocatable loaders.cache template
PIXBUF_LOADER_DIR=""
for cand in \
  /usr/lib/x86_64-linux-gnu/gdk-pixbuf-2.0/2.10.0/loaders \
  /usr/lib/aarch64-linux-gnu/gdk-pixbuf-2.0/2.10.0/loaders \
  /usr/lib64/gdk-pixbuf-2.0/2.10.0/loaders \
  /usr/lib/gdk-pixbuf-2.0/2.10.0/loaders; do
  if [[ -d "$cand" ]]; then
    PIXBUF_LOADER_DIR="$cand"
    break
  fi
done

if [[ -n "$PIXBUF_LOADER_DIR" ]]; then
  mkdir -p "$APPDIR/usr/lib/gdk-pixbuf-2.0/loaders"
  cp -a "$PIXBUF_LOADER_DIR"/*.so "$APPDIR/usr/lib/gdk-pixbuf-2.0/loaders/" 2>/dev/null || true
  for loader_so in "$APPDIR/usr/lib/gdk-pixbuf-2.0/loaders"/*.so; do
    [[ -f "$loader_so" ]] && EXTRA_ELF_TARGETS+=("$loader_so")
  done

  PIXBUF_QUERY=""
  for q in \
    "$(command -v gdk-pixbuf-query-loaders || true)" \
    /usr/lib/x86_64-linux-gnu/gdk-pixbuf-2.0/gdk-pixbuf-query-loaders \
    /usr/lib/aarch64-linux-gnu/gdk-pixbuf-2.0/gdk-pixbuf-query-loaders \
    /usr/bin/gdk-pixbuf-query-loaders-64; do
    if [[ -n "$q" && -x "$q" ]]; then
      PIXBUF_QUERY="$q"
      break
    fi
  done
  if [[ -n "$PIXBUF_QUERY" ]]; then
    "$PIXBUF_QUERY" "$APPDIR/usr/lib/gdk-pixbuf-2.0/loaders"/*.so \
      | sed "s|$APPDIR|@APPDIR@|g" \
      > "$APPDIR/usr/lib/gdk-pixbuf-2.0/loaders.cache.in"
  fi
fi

# 2. GIO modules (e.g. dconfsettings, gnutls)
GIO_MOD_DIR=""
for cand in \
  /usr/lib/x86_64-linux-gnu/gio/modules \
  /usr/lib/aarch64-linux-gnu/gio/modules \
  /usr/lib64/gio/modules \
  /usr/lib/gio/modules; do
  if [[ -d "$cand" ]]; then
    GIO_MOD_DIR="$cand"
    break
  fi
done
if [[ -n "$GIO_MOD_DIR" ]]; then
  mkdir -p "$APPDIR/usr/lib/gio/modules"
  cp -a "$GIO_MOD_DIR"/*.so "$APPDIR/usr/lib/gio/modules/" 2>/dev/null || true
  for mod_so in "$APPDIR/usr/lib/gio/modules"/*.so; do
    [[ -f "$mod_so" ]] && EXTRA_ELF_TARGETS+=("$mod_so")
  done
fi

# 3. GSettings schemas (GTK 4 + gsettings-desktop-schemas)
if [[ -d /usr/share/glib-2.0/schemas ]]; then
  mkdir -p "$APPDIR/usr/share/glib-2.0/schemas"
  cp -a /usr/share/glib-2.0/schemas/*.xml "$APPDIR/usr/share/glib-2.0/schemas/" 2>/dev/null || true
  if command -v glib-compile-schemas >/dev/null 2>&1; then
    glib-compile-schemas "$APPDIR/usr/share/glib-2.0/schemas"
  fi
fi

# 4. Adwaita icon theme
if [[ -d /usr/share/icons/Adwaita ]]; then
  mkdir -p "$APPDIR/usr/share/icons/Adwaita"
  cp -a /usr/share/icons/Adwaita/index.theme "$APPDIR/usr/share/icons/Adwaita/" 2>/dev/null || true
  for sub in symbolic scalable; do
    if [[ -d "/usr/share/icons/Adwaita/$sub" ]]; then
      cp -a "/usr/share/icons/Adwaita/$sub" "$APPDIR/usr/share/icons/Adwaita/"
    fi
  done
fi

# 5. Bundle shared libraries recursively for binary + pixbuf loaders + GIO modules
bundle_elf_deps "$APPDIR/usr/bin/forgecue-gnome" "${EXTRA_ELF_TARGETS[@]}"

# Generate relocatable AppRun launcher
cat > "$APPDIR/AppRun" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail

HERE="$(dirname "$(readlink -f "$0")")"

export PATH="${HERE}/usr/bin:${PATH}"
export LD_LIBRARY_PATH="${HERE}/usr/lib${LD_LIBRARY_PATH:+:${LD_LIBRARY_PATH}}"
export XDG_DATA_DIRS="${HERE}/usr/share:${XDG_DATA_DIRS:-/usr/local/share:/usr/share}"
export GSETTINGS_SCHEMA_DIR="${HERE}/usr/share/glib-2.0/schemas${GSETTINGS_SCHEMA_DIR:+:${GSETTINGS_SCHEMA_DIR}}"
export GTK_USE_PORTAL="${GTK_USE_PORTAL:-1}"

if [[ -d "${HERE}/usr/lib/gio/modules" ]] && compgen -G "${HERE}/usr/lib/gio/modules/*.so" >/dev/null; then
  export GIO_MODULE_DIR="${HERE}/usr/lib/gio/modules"
fi

PIXBUF_CACHE=""
if [[ -f "${HERE}/usr/lib/gdk-pixbuf-2.0/loaders.cache.in" ]]; then
  CACHE_BASE="${XDG_RUNTIME_DIR:-/tmp}"
  PIXBUF_CACHE="${CACHE_BASE}/forgecue-gnome-pixbuf-$$.cache"
  sed "s|@APPDIR@|${HERE}|g" "${HERE}/usr/lib/gdk-pixbuf-2.0/loaders.cache.in" > "$PIXBUF_CACHE"
  export GDK_PIXBUF_MODULE_FILE="$PIXBUF_CACHE"
  trap 'rm -f "$PIXBUF_CACHE"' EXIT
fi

"${HERE}/usr/bin/forgecue-gnome" "$@"
EOF
chmod 0755 "$APPDIR/AppRun"

# Verify AppDir structure
for required in \
  AppRun \
  io.forgecue.Gnome.desktop \
  io.forgecue.Gnome.png \
  usr/bin/forgecue-gnome \
  usr/share/applications/io.forgecue.Gnome.desktop \
  usr/share/metainfo/io.forgecue.Gnome.metainfo.xml \
  usr/share/icons/hicolor/scalable/apps/io.forgecue.Gnome.svg; do
  [[ -e "$APPDIR/$required" ]] || die "AppDir verification failed: missing $required"
done

if [[ "$KEEP_APPDIR" == "1" ]]; then
  rm -rf "$OUT_DIR/ForgeCueGnome.AppDir"
  cp -a "$APPDIR" "$OUT_DIR/ForgeCueGnome.AppDir"
  echo "==> Preserved AppDir at $OUT_DIR/ForgeCueGnome.AppDir"
fi

VPK_ARGS=(
  "[linux]" pack
  -u ForgeCueGnome
  -v "$VER"
  -p "$APPDIR"
  -e forgecue-gnome
  -r "linux-${ARCH}"
  -c "linux-gnome-${ARCH}"
  -o "$OUT_DIR"
  --packTitle "ForgeCue"
  --packAuthors "KaranocaVe"
)

if [[ "$DRY_RUN" == "1" ]]; then
  echo "==> [dry-run] ForgeCueGnome.AppDir verified cleanly."
  printf '==> [dry-run] Would execute: vpk'
  printf ' %q' "${VPK_ARGS[@]}"
  printf '\n'
  exit 0
fi

command -v mksquashfs >/dev/null 2>&1 || die "mksquashfs (squashfs-tools) is required to build AppImages"
command -v vpk >/dev/null 2>&1 || die "Velopack CLI 'vpk' not found in PATH (install via: dotnet tool install -g vpk)"

echo "==> Packing Velopack GNOME AppImage (channel=linux-gnome-${ARCH}, version=${VER})..."
vpk "${VPK_ARGS[@]}"
echo "==> Velopack GNOME AppImage output written to $OUT_DIR"
