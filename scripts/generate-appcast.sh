#!/usr/bin/env bash
set -euo pipefail

# Generate or update ForgeCue's Sparkle 2 RSS appcast.xml for a macOS DMG release.
# Signs the DMG with Sparkle 2.11.1 `sign_update --ed-key-file -` reading the private EdDSA key
# from the SPARKLE_EDDSA_PRIVATE_KEY environment variable (never passed on the command line).

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"

SPARKLE_VERSION="2.11.1"
SPARKLE_SPM_ZIP_URL="https://github.com/sparkle-project/Sparkle/releases/download/${SPARKLE_VERSION}/Sparkle-for-Swift-Package-Manager.zip"
SPARKLE_SPM_ZIP_SHA256="a2117a9371eae8058cee212525e16c0613b553ab068e66e70642e3b0a3ef9628"

VERSION=""
DMG_PATH=""
DOWNLOAD_URL=""
RELEASE_URL=""
OUTPUT_PATH=""
EXISTING_PATH=""
SIGN_UPDATE_BIN=""
FEED_URL="https://karanocave.github.io/forgecue/macos/appcast.xml"
MIN_SYSTEM_VERSION="15.0"
MAX_ITEMS="10"

usage() {
  cat <<'EOF'
Usage: scripts/generate-appcast.sh [OPTIONS]

Required:
  --version <ver>           Release version (e.g. 0.6.0)
  --dmg <path>              Path to the built macOS .dmg file
  --download-url <url>      Public HTTPS download URL for the .dmg
  --release-url <url>       Public HTTPS URL to the release notes page
  --output <appcast.xml>    Destination path for the generated appcast.xml

Optional:
  --existing <appcast.xml>  Existing appcast.xml to merge prior items from
  --sign-update-bin <path>  Path to Sparkle's sign_update executable
  --feed-url <url>          Channel <link> URL (default: https://karanocave.github.io/forgecue/macos/appcast.xml)
  --min-system-version <v>  sparkle:minimumSystemVersion (default: 15.0)
  --max-items <n>           Maximum number of items to retain (default: 10)
  -h, --help                Show this help text

Environment:
  SPARKLE_EDDSA_PRIVATE_KEY Required base64 Ed25519 private key for Sparkle sign_update
EOF
}

while [[ $# -gt 0 ]]; do
  case "$1" in
    --version)
      VERSION="${2:-}"
      shift 2
      ;;
    --dmg)
      DMG_PATH="${2:-}"
      shift 2
      ;;
    --download-url)
      DOWNLOAD_URL="${2:-}"
      shift 2
      ;;
    --release-url)
      RELEASE_URL="${2:-}"
      shift 2
      ;;
    --output)
      OUTPUT_PATH="${2:-}"
      shift 2
      ;;
    --existing)
      EXISTING_PATH="${2:-}"
      shift 2
      ;;
    --sign-update-bin)
      SIGN_UPDATE_BIN="${2:-}"
      shift 2
      ;;
    --feed-url)
      FEED_URL="${2:-}"
      shift 2
      ;;
    --min-system-version)
      MIN_SYSTEM_VERSION="${2:-}"
      shift 2
      ;;
    --max-items)
      MAX_ITEMS="${2:-}"
      shift 2
      ;;
    -h|--help)
      usage
      exit 0
      ;;
    *)
      echo "error: unknown argument: $1" >&2
      usage >&2
      exit 1
      ;;
  esac
done

for required in VERSION DMG_PATH DOWNLOAD_URL RELEASE_URL OUTPUT_PATH; do
  if [[ -z "${!required}" ]]; then
    echo "error: missing required option for ${required}" >&2
    usage >&2
    exit 1
  fi
done

if [[ ! -f "$DMG_PATH" ]]; then
  echo "error: DMG not found: $DMG_PATH" >&2
  exit 1
fi

if [[ -z "${SPARKLE_EDDSA_PRIVATE_KEY:-}" ]]; then
  echo "error: SPARKLE_EDDSA_PRIVATE_KEY environment variable is required" >&2
  exit 1
fi

TMP_WORK="$(mktemp -d "${TMPDIR:-/tmp}/forgecue-appcast.XXXXXX")"
trap 'rm -rf "$TMP_WORK"' EXIT

resolve_sign_update() {
  if [[ -n "$SIGN_UPDATE_BIN" ]]; then
    if [[ ! -x "$SIGN_UPDATE_BIN" ]]; then
      echo "error: --sign-update-bin is not executable: $SIGN_UPDATE_BIN" >&2
      exit 1
    fi
    return
  fi

  # Prefer locally resolved Sparkle SwiftPM artifact when available
  if [[ -d "$ROOT_DIR/apps/macos/.build/artifacts" ]]; then
    local cached
    cached="$(find "$ROOT_DIR/apps/macos/.build/artifacts" -path '*/bin/sign_update' -type f -perm -u+x -print -quit 2>/dev/null || true)"
    if [[ -n "$cached" && -x "$cached" ]]; then
      SIGN_UPDATE_BIN="$cached"
      echo "==> Using cached Sparkle sign_update: $SIGN_UPDATE_BIN" >&2
      return
    fi
  fi

  if [[ "$(uname -s)" != "Darwin" ]]; then
    echo "error: automatic Sparkle sign_update download is only supported on macOS; pass --sign-update-bin" >&2
    exit 1
  fi

  local zip_path="$TMP_WORK/Sparkle-${SPARKLE_VERSION}.zip"
  local extract_dir="$TMP_WORK/sparkle"
  echo "==> Downloading Sparkle ${SPARKLE_VERSION} tools for sign_update..." >&2
  curl -fsSL --retry 3 --retry-delay 2 "$SPARKLE_SPM_ZIP_URL" -o "$zip_path"

  local actual_sha256
  actual_sha256="$(shasum -a 256 "$zip_path" | awk '{print $1}')"
  if [[ "$actual_sha256" != "$SPARKLE_SPM_ZIP_SHA256" ]]; then
    echo "error: Sparkle ${SPARKLE_VERSION} archive SHA-256 mismatch!" >&2
    echo "  expected: $SPARKLE_SPM_ZIP_SHA256" >&2
    echo "  actual:   $actual_sha256" >&2
    exit 1
  fi

  mkdir -p "$extract_dir"
  unzip -q "$zip_path" -d "$extract_dir"

  local extracted
  extracted="$(find "$extract_dir" -path '*/bin/sign_update' -type f -print -quit 2>/dev/null || true)"
  if [[ -z "$extracted" ]]; then
    echo "error: bin/sign_update not found inside Sparkle ${SPARKLE_VERSION} archive" >&2
    exit 1
  fi
  chmod +x "$extracted"
  SIGN_UPDATE_BIN="$extracted"
  echo "==> Verified SHA-256 and extracted Sparkle ${SPARKLE_VERSION} sign_update" >&2
}

resolve_sign_update

echo "==> Signing $(basename "$DMG_PATH") with Sparkle EdDSA..."
ED_SIGNATURE="$(printf '%s\n' "$SPARKLE_EDDSA_PRIVATE_KEY" | "$SIGN_UPDATE_BIN" -p --ed-key-file - "$DMG_PATH" | tr -d '\r\n[:space:]')"
if [[ -z "$ED_SIGNATURE" ]]; then
  echo "error: sign_update produced an empty EdDSA signature" >&2
  exit 1
fi

python3 - \
  "$VERSION" \
  "$DMG_PATH" \
  "$DOWNLOAD_URL" \
  "$RELEASE_URL" \
  "$OUTPUT_PATH" \
  "$EXISTING_PATH" \
  "$FEED_URL" \
  "$MIN_SYSTEM_VERSION" \
  "$MAX_ITEMS" \
  "$ED_SIGNATURE" <<'PY'
import base64
import copy
import datetime
import email.utils
import os
import sys
import tempfile
import xml.etree.ElementTree as ET

(
    version,
    dmg_path,
    download_url,
    release_url,
    output_path,
    existing_path,
    feed_url,
    min_system_version,
    max_items_str,
    ed_signature,
) = sys.argv[1:11]

SPARKLE_NS = "http://www.andymatuschak.org/xml-namespaces/sparkle"
DC_NS = "http://purl.org/dc/elements/1.1/"

ET.register_namespace("sparkle", SPARKLE_NS)
ET.register_namespace("dc", DC_NS)

def s_tag(local: str) -> str:
    return f"{{{SPARKLE_NS}}}{local}"

# Validate EdDSA signature is valid base64 encoding a 64-byte Ed25519 signature
try:
    sig_bytes = base64.b64decode(ed_signature, validate=True)
except Exception as exc:
    raise SystemExit(f"error: invalid base64 EdDSA signature: {exc}")
if len(sig_bytes) != 64:
    raise SystemExit(f"error: expected 64-byte Ed25519 signature, got {len(sig_bytes)} bytes")

max_items = int(max_items_str)
if max_items < 1:
    raise SystemExit("error: --max-items must be >= 1")

file_length = os.path.getsize(dmg_path)
if file_length <= 0:
    raise SystemExit(f"error: DMG file is empty: {dmg_path}")

pub_date = email.utils.format_datetime(datetime.datetime.now(datetime.timezone.utc))

rss = ET.Element("rss", {"version": "2.0"})
channel = ET.SubElement(rss, "channel")
ET.SubElement(channel, "title").text = "ForgeCue"
ET.SubElement(channel, "link").text = feed_url
ET.SubElement(channel, "description").text = "ForgeCue macOS release updates."
ET.SubElement(channel, "language").text = "en"

new_item = ET.SubElement(channel, "item")
ET.SubElement(new_item, "title").text = f"Version {version}"
ET.SubElement(new_item, "pubDate").text = pub_date
ET.SubElement(new_item, s_tag("version")).text = version
ET.SubElement(new_item, s_tag("shortVersionString")).text = version
ET.SubElement(new_item, s_tag("minimumSystemVersion")).text = min_system_version
ET.SubElement(new_item, s_tag("releaseNotesLink")).text = release_url
ET.SubElement(
    new_item,
    "enclosure",
    {
        "url": download_url,
        s_tag("edSignature"): ed_signature,
        "length": str(file_length),
        "type": "application/octet-stream",
    },
)

def extract_item_version(item_el: ET.Element) -> str | None:
    for tag in (s_tag("version"), s_tag("shortVersionString")):
        el = item_el.find(tag)
        if el is not None and el.text and el.text.strip():
            return el.text.strip()
    enc = item_el.find("enclosure")
    if enc is not None:
        for attr in (s_tag("version"), s_tag("shortVersionString")):
            val = enc.attrib.get(attr)
            if val and val.strip():
                return val.strip()
    return None

seen_versions = {version}
preserved = 0

if existing_path and os.path.isfile(existing_path) and os.path.getsize(existing_path) > 0:
    existing_tree = ET.parse(existing_path)
    existing_root = existing_tree.getroot()
    existing_channel = existing_root.find("channel")
    if existing_channel is not None:
        for old_item in existing_channel.findall("item"):
            if 1 + preserved >= max_items:
                break
            old_ver = extract_item_version(old_item)
            if old_ver is not None:
                if old_ver in seen_versions:
                    continue
                seen_versions.add(old_ver)
            channel.append(copy.deepcopy(old_item))
            preserved += 1

ET.indent(rss, space="  ")

out_dir = os.path.dirname(os.path.abspath(output_path))
os.makedirs(out_dir, exist_ok=True)
fd, tmp_out = tempfile.mkstemp(prefix=".appcast.", suffix=".xml", dir=out_dir)
try:
    with os.fdopen(fd, "wb") as fh:
        tree = ET.ElementTree(rss)
        tree.write(fh, encoding="utf-8", xml_declaration=True)
        fh.write(b"\n")
    # Validate generated XML is well-formed and contains the newly signed item
    check_tree = ET.parse(tmp_out)
    check_root = check_tree.getroot()
    check_items = check_root.findall("./channel/item")
    if not check_items:
        raise SystemExit("error: generated appcast contains no <item> elements")
    first_enc = check_items[0].find("enclosure")
    if first_enc is None or first_enc.attrib.get(s_tag("edSignature")) != ed_signature:
        raise SystemExit("error: generated appcast missing verified sparkle:edSignature attribute")
    if first_enc.attrib.get("length") != str(file_length):
        raise SystemExit("error: generated appcast enclosure length mismatch")
    os.replace(tmp_out, output_path)
finally:
    if os.path.exists(tmp_out):
        os.unlink(tmp_out)

print(f"==> Wrote verified Sparkle appcast ({len(check_items)} item(s)): {output_path}")
PY
