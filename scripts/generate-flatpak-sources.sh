#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
OUT_DIR="$ROOT_DIR/packaging/flatpak"
GENERATOR_PATH=""
GENERATOR_URL="${FLATPAK_CARGO_GENERATOR_URL:-https://raw.githubusercontent.com/flatpak/flatpak-builder-tools/master/cargo/flatpak-cargo-generator.py}"
GEN_GNOME=1
GEN_CABI=1

usage() {
  cat <<'EOF'
Usage: generate-flatpak-sources.sh [--output-dir <dir>] [--generator <path>] [--gnome-only | --cabi-only]

Generates offline Flatpak Cargo source JSON manifests using the official
flatpak/flatpak-builder-tools flatpak-cargo-generator.py:
  - cargo-sources-gnome.json  (from apps/linux-gnome/Cargo.lock)
  - cargo-sources-cabi.json   (from Cargo.lock)

Options:
  --output-dir <dir>   Output directory (default: packaging/flatpak)
  --generator <path>   Path to a local flatpak-cargo-generator.py (skips download)
  --gnome-only         Only generate cargo-sources-gnome.json
  --cabi-only          Only generate cargo-sources-cabi.json
  -h, --help           Show this help message
EOF
}

die() {
  echo "error: $*" >&2
  exit 1
}

while [[ $# -gt 0 ]]; do
  case "$1" in
    --output-dir) OUT_DIR="${2:-}"; shift 2 ;;
    --generator) GENERATOR_PATH="${2:-}"; shift 2 ;;
    --gnome-only) GEN_GNOME=1; GEN_CABI=0; shift ;;
    --cabi-only) GEN_GNOME=0; GEN_CABI=1; shift ;;
    -h|--help) usage; exit 0 ;;
    *) die "unknown argument: $1" ;;
  esac
done

command -v python3 >/dev/null 2>&1 || die "python3 is required"

WORK_DIR="$(mktemp -d "${TMPDIR:-/tmp}/forgecue-flatpak-src.XXXXXX")"
trap 'rm -rf "$WORK_DIR"' EXIT

if [[ -z "$GENERATOR_PATH" ]]; then
  command -v curl >/dev/null 2>&1 || die "curl is required to download flatpak-cargo-generator.py (or pass --generator <path>)"
  GENERATOR_PATH="$WORK_DIR/flatpak-cargo-generator.py"
  echo "==> Downloading flatpak-cargo-generator.py from flatpak/flatpak-builder-tools..."
  curl -fsSL "$GENERATOR_URL" -o "$GENERATOR_PATH"
else
  [[ -f "$GENERATOR_PATH" ]] || die "generator script not found: $GENERATOR_PATH"
fi

PYTHON_BIN="python3"
if ! python3 -c "import aiohttp, tomlkit" >/dev/null 2>&1; then
  echo "==> Installing aiohttp and tomlkit into ephemeral Python venv..."
  python3 -m venv "$WORK_DIR/venv"
  "$WORK_DIR/venv/bin/pip" install --quiet --disable-pip-version-check aiohttp tomlkit
  PYTHON_BIN="$WORK_DIR/venv/bin/python3"
fi

mkdir -p "$OUT_DIR"

validate_json() {
  local file="$1"
  "$PYTHON_BIN" -c 'import json, sys; data = json.load(open(sys.argv[1])); assert isinstance(data, list) and len(data) > 0, "empty source list"' "$file"
}

if [[ "$GEN_GNOME" == "1" ]]; then
  GNOME_LOCK="$ROOT_DIR/apps/linux-gnome/Cargo.lock"
  [[ -f "$GNOME_LOCK" ]] || die "missing $GNOME_LOCK"
  GNOME_OUT="$OUT_DIR/cargo-sources-gnome.json"
  echo "==> Generating $GNOME_OUT from $GNOME_LOCK..."
  "$PYTHON_BIN" "$GENERATOR_PATH" "$GNOME_LOCK" -o "$GNOME_OUT"
  validate_json "$GNOME_OUT"
  echo "==> Wrote $GNOME_OUT"
fi

if [[ "$GEN_CABI" == "1" ]]; then
  CABI_LOCK="$ROOT_DIR/Cargo.lock"
  [[ -f "$CABI_LOCK" ]] || die "missing $CABI_LOCK"
  CABI_OUT="$OUT_DIR/cargo-sources-cabi.json"
  echo "==> Generating $CABI_OUT from $CABI_LOCK..."
  "$PYTHON_BIN" "$GENERATOR_PATH" "$CABI_LOCK" -o "$CABI_OUT"
  validate_json "$CABI_OUT"
  echo "==> Wrote $CABI_OUT"
fi
