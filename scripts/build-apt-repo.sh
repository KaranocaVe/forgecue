#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"

DEBS_DIR=""
OUT_DIR=""
EXISTING_DIR=""
KEEP_VERSIONS="3"
SUITE="stable"
COMPONENT="main"
BASE_URL="https://karanocave.github.io/forgecue/apt"
KEY_ID=""
KEYRING_ASC="$ROOT_DIR/packaging/keys/forgecue-archive-keyring.asc"
ARCHITECTURES=("amd64" "arm64")

usage() {
  cat <<'EOF'
Usage: build-apt-repo.sh --debs <dir> --output <apt-dir> [options]

Builds a signed Debian/Ubuntu APT repository (deb822 + Ed25519/SHA-256 GPG)
compatible with Debian 13 (Trixie / Sequoia sqv) and Ubuntu 24.04 / 26.04+.

Signing key resolution:
  - If GPG_PRIVATE_KEY is set (raw ASCII armor or base64-encoded ASCII armor),
    it is imported into an ephemeral GNUPGHOME (using GPG_PASSPHRASE if set).
  - Otherwise uses the active GNUPGHOME / ~/.gnupg secret keyring.

Options:
  --debs <dir>          Directory containing .deb packages to publish (required)
  --output <apt-dir>    Output directory for APT repository root (required)
  --existing <dir>      Optional existing APT repo directory whose pool/ is preserved
  --keep-versions <N>   Keep newest N versions per (package, arch) (default: 3)
  --suite <name>        APT suite/codename (default: stable)
  --component <name>    APT component (default: main)
  --base-url <url>      Public APT repository URL for forgecue.sources
  --key-id <fpr>        Explicit GPG key fingerprint/ID for signing
  --keyring-asc <path>  Public keyring ASCII fallback (default: packaging/keys/forgecue-archive-keyring.asc)
  -h, --help            Show this help message
EOF
}

die() {
  echo "error: $*" >&2
  exit 1
}

while [[ $# -gt 0 ]]; do
  case "$1" in
    --debs) DEBS_DIR="${2:-}"; shift 2 ;;
    --output) OUT_DIR="${2:-}"; shift 2 ;;
    --existing) EXISTING_DIR="${2:-}"; shift 2 ;;
    --keep-versions) KEEP_VERSIONS="${2:-}"; shift 2 ;;
    --suite) SUITE="${2:-}"; shift 2 ;;
    --component) COMPONENT="${2:-}"; shift 2 ;;
    --base-url) BASE_URL="${2:-}"; shift 2 ;;
    --key-id) KEY_ID="${2:-}"; shift 2 ;;
    --keyring-asc) KEYRING_ASC="${2:-}"; shift 2 ;;
    -h|--help) usage; exit 0 ;;
    *) die "unknown argument: $1" ;;
  esac
done

[[ -n "$DEBS_DIR" ]] || die "--debs is required"
[[ -n "$OUT_DIR" ]] || die "--output is required"
[[ -d "$DEBS_DIR" ]] || die "--debs directory not found: $DEBS_DIR"
[[ "$KEEP_VERSIONS" =~ ^[0-9]+$ && "$KEEP_VERSIONS" -ge 1 ]] || die "--keep-versions must be >= 1"

command -v apt-ftparchive >/dev/null 2>&1 || die "apt-ftparchive (apt-utils) is required"
command -v gpg >/dev/null 2>&1 || die "gpg is required"
command -v gzip >/dev/null 2>&1 || die "gzip is required"

WORK_DIR="$(mktemp -d "${TMPDIR:-/tmp}/forgecue-apt-repo.XXXXXX")"
trap 'rm -rf "$WORK_DIR"' EXIT

PASS_FILE=""
if [[ -n "${GPG_PASSPHRASE:-}" ]]; then
  PASS_FILE="$WORK_DIR/gpg-passphrase"
  (
    umask 077
    printf '%s' "$GPG_PASSPHRASE" > "$PASS_FILE"
  )
  chmod 600 "$PASS_FILE"
fi

if [[ -n "${GPG_PRIVATE_KEY:-}" ]]; then
  export GNUPGHOME="$WORK_DIR/gnupg"
  mkdir -p "$GNUPGHOME"
  chmod 700 "$GNUPGHOME"
  printf 'allow-loopback-pinentry\n' > "$GNUPGHOME/gpg-agent.conf"

  KEY_IMPORT_FILE="$WORK_DIR/private-key.asc"
  if grep -q 'BEGIN PGP PRIVATE KEY BLOCK' <<< "$GPG_PRIVATE_KEY"; then
    printf '%s\n' "$GPG_PRIVATE_KEY" > "$KEY_IMPORT_FILE"
  else
    printf '%s' "$GPG_PRIVATE_KEY" | base64 --decode > "$KEY_IMPORT_FILE"
  fi
  chmod 600 "$KEY_IMPORT_FILE"

  GPG_IMPORT_ARGS=(--batch --yes --pinentry-mode loopback)
  if [[ -n "$PASS_FILE" ]]; then
    GPG_IMPORT_ARGS+=(--passphrase-file "$PASS_FILE")
  fi
  gpg "${GPG_IMPORT_ARGS[@]}" --import "$KEY_IMPORT_FILE"
  rm -f "$KEY_IMPORT_FILE"
fi

if [[ -z "$KEY_ID" ]]; then
  KEY_ID="$(gpg --list-secret-keys --with-colons 2>/dev/null | awk -F: '$1 == "fpr" { print $10; exit }')"
fi
[[ -n "$KEY_ID" ]] || die "no GPG secret key available (set GPG_PRIVATE_KEY or import a key into GNUPGHOME)"

echo "==> Using GPG signing key: $KEY_ID"

mkdir -p "$OUT_DIR/pool/${COMPONENT}/f"

# Preserve existing pool packages if supplied
if [[ -n "$EXISTING_DIR" && -d "$EXISTING_DIR/pool" ]]; then
  echo "==> Merging existing APT pool from $EXISTING_DIR/pool..."
  cp -an "$EXISTING_DIR/pool/." "$OUT_DIR/pool/" 2>/dev/null || cp -a "$EXISTING_DIR/pool/." "$OUT_DIR/pool/"
fi

# Copy incoming .deb files into pool/main/f/<pkg>/
DEB_COUNT=0
while IFS= read -r deb_file; do
  base="$(basename "$deb_file")"
  pkg_name=""
  if command -v dpkg-deb >/dev/null 2>&1; then
    pkg_name="$(dpkg-deb -f "$deb_file" Package 2>/dev/null || true)"
  fi
  if [[ -z "$pkg_name" ]]; then
    pkg_name="${base%%_*}"
  fi
  first_letter="${pkg_name:0:1}"
  dest_dir="$OUT_DIR/pool/${COMPONENT}/${first_letter}/${pkg_name}"
  mkdir -p "$dest_dir"
  cp -f "$deb_file" "$dest_dir/$base"
  DEB_COUNT=$((DEB_COUNT + 1))
done < <(find "$DEBS_DIR" -type f -name '*.deb' | sort)

echo "==> Staged $DEB_COUNT incoming .deb package(s) into $OUT_DIR/pool/${COMPONENT}/"

# Prune older versions per (package, arch), keeping the newest KEEP_VERSIONS
prune_pool() {
  local pkg_dir arch
  while IFS= read -r pkg_dir; do
    for arch in "${ARCHITECTURES[@]}"; do
      local files=()
      while IFS= read -r f; do
        files+=("$f")
      done < <(find "$pkg_dir" -maxdepth 1 -type f -name "*_${arch}.deb" | sort -V -r)
      if (( ${#files[@]} > KEEP_VERSIONS )); then
        local idx
        for (( idx = KEEP_VERSIONS; idx < ${#files[@]}; idx++ )); do
          echo "==> Pruning old .deb: $(basename "${files[$idx]}")"
          rm -f "${files[$idx]}"
        done
      fi
    done
  done < <(find "$OUT_DIR/pool/${COMPONENT}" -mindepth 2 -maxdepth 2 -type d | sort)
}

prune_pool

# Generate Packages and Packages.gz per architecture
DIST_DIR="$OUT_DIR/dists/${SUITE}"
rm -rf "$DIST_DIR"

for arch in "${ARCHITECTURES[@]}"; do
  BIN_DIR="$DIST_DIR/${COMPONENT}/binary-${arch}"
  mkdir -p "$BIN_DIR"
  (
    cd "$OUT_DIR"
    apt-ftparchive --arch "$arch" packages "pool/${COMPONENT}" \
      > "dists/${SUITE}/${COMPONENT}/binary-${arch}/Packages"
  )
  gzip -9 -k -f "$BIN_DIR/Packages"
  if command -v xz >/dev/null 2>&1; then
    xz -9 -k -f "$BIN_DIR/Packages"
  fi

  cat > "$BIN_DIR/Release" <<EOF
Archive: ${SUITE}
Component: ${COMPONENT}
Origin: ForgeCue
Label: ForgeCue
Architecture: ${arch}
EOF
done

# Generate top-level Release file
echo "==> Generating $DIST_DIR/Release..."
(
  cd "$DIST_DIR"
  apt-ftparchive \
    -o "APT::FTPArchive::Release::Origin=ForgeCue" \
    -o "APT::FTPArchive::Release::Label=ForgeCue" \
    -o "APT::FTPArchive::Release::Suite=${SUITE}" \
    -o "APT::FTPArchive::Release::Codename=${SUITE}" \
    -o "APT::FTPArchive::Release::Architectures=${ARCHITECTURES[*]}" \
    -o "APT::FTPArchive::Release::Components=${COMPONENT}" \
    -o "APT::FTPArchive::Release::Description=ForgeCue Official APT Repository (CLI, GNOME, KDE)" \
    release . > "$WORK_DIR/Release"
)
mv "$WORK_DIR/Release" "$DIST_DIR/Release"

# Sign Release -> Release.gpg (detached) and InRelease (clearsigned) using SHA-256
GPG_SIGN_ARGS=(
  --batch
  --yes
  --digest-algo SHA256
  --pinentry-mode loopback
  --local-user "$KEY_ID"
)
if [[ -n "$PASS_FILE" ]]; then
  GPG_SIGN_ARGS+=(--passphrase-file "$PASS_FILE")
fi

echo "==> Signing Release.gpg and InRelease..."
gpg "${GPG_SIGN_ARGS[@]}" --armor --detach-sign --output "$DIST_DIR/Release.gpg" "$DIST_DIR/Release"
gpg "${GPG_SIGN_ARGS[@]}" --clearsign --output "$DIST_DIR/InRelease" "$DIST_DIR/Release"

# Export public key (ASCII + binary keyring)
if gpg --export --armor "$KEY_ID" > "$OUT_DIR/forgecue.asc" && [[ -s "$OUT_DIR/forgecue.asc" ]]; then
  gpg --dearmor --yes --output "$OUT_DIR/forgecue.gpg" "$OUT_DIR/forgecue.asc"
elif [[ -f "$KEYRING_ASC" ]]; then
  cp -f "$KEYRING_ASC" "$OUT_DIR/forgecue.asc"
  gpg --dearmor --yes --output "$OUT_DIR/forgecue.gpg" "$OUT_DIR/forgecue.asc"
else
  die "failed to export public GPG key"
fi

# Generate deb822 repository configuration file
cat > "$OUT_DIR/forgecue.sources" <<EOF
Types: deb
URIs: ${BASE_URL%/}
Suites: ${SUITE}
Components: ${COMPONENT}
Architectures: ${ARCHITECTURES[*]}
Signed-By: /usr/share/keyrings/forgecue-archive-keyring.gpg
EOF

# Verify signatures against exported keyring
echo "==> Verifying Release signatures..."
gpg --batch --no-default-keyring --keyring "$OUT_DIR/forgecue.gpg" --verify "$DIST_DIR/Release.gpg" "$DIST_DIR/Release"
gpg --batch --no-default-keyring --keyring "$OUT_DIR/forgecue.gpg" --verify "$DIST_DIR/InRelease"

echo "==> Signed APT repository built cleanly at $OUT_DIR"
