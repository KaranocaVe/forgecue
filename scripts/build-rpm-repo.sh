#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"

RPMS_DIR=""
OUT_DIR=""
EXISTING_DIR=""
KEEP_VERSIONS="3"
BASE_URL="https://karanocave.github.io/forgecue/rpm"
KEY_ID=""
KEYRING_ASC="$ROOT_DIR/packaging/keys/forgecue-archive-keyring.asc"
ARCHITECTURES=("x86_64" "aarch64")

usage() {
  cat <<'EOF'
Usage: build-rpm-repo.sh --rpms <dir> --output <rpm-dir> [options]

Signs RPM packages with rpmsign (Ed25519 + SHA-256), builds per-arch repodata
with createrepo_c, signs repodata/repomd.xml, exports RPM-GPG-KEY-forgecue,
and generates forgecue.repo for Fedora 44+ / DNF.

Signing key resolution:
  - If GPG_PRIVATE_KEY is set (raw ASCII armor or base64-encoded ASCII armor),
    it is imported into an ephemeral GNUPGHOME (using GPG_PASSPHRASE if set).
  - Otherwise uses the active GNUPGHOME / ~/.gnupg secret keyring.

Options:
  --rpms <dir>          Directory containing .rpm packages to publish (required)
  --output <rpm-dir>    Output directory for RPM repository root (required)
  --existing <dir>      Optional existing RPM repo directory whose packages are preserved
  --keep-versions <N>   Keep newest N versions per (package, arch) (default: 3)
  --base-url <url>      Public RPM repository base URL for forgecue.repo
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
    --rpms) RPMS_DIR="${2:-}"; shift 2 ;;
    --output) OUT_DIR="${2:-}"; shift 2 ;;
    --existing) EXISTING_DIR="${2:-}"; shift 2 ;;
    --keep-versions) KEEP_VERSIONS="${2:-}"; shift 2 ;;
    --base-url) BASE_URL="${2:-}"; shift 2 ;;
    --key-id) KEY_ID="${2:-}"; shift 2 ;;
    --keyring-asc) KEYRING_ASC="${2:-}"; shift 2 ;;
    -h|--help) usage; exit 0 ;;
    *) die "unknown argument: $1" ;;
  esac
done

[[ -n "$RPMS_DIR" ]] || die "--rpms is required"
[[ -n "$OUT_DIR" ]] || die "--output is required"
[[ -d "$RPMS_DIR" ]] || die "--rpms directory not found: $RPMS_DIR"
[[ "$KEEP_VERSIONS" =~ ^[0-9]+$ && "$KEEP_VERSIONS" -ge 1 ]] || die "--keep-versions must be >= 1"

command -v rpmsign >/dev/null 2>&1 || die "rpmsign (rpm-sign) is required"
command -v createrepo_c >/dev/null 2>&1 || die "createrepo_c is required"
command -v gpg >/dev/null 2>&1 || die "gpg is required"

WORK_DIR="$(mktemp -d "${TMPDIR:-/tmp}/forgecue-rpm-repo.XXXXXX")"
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

GPG_HOME_RESOLVED="${GNUPGHOME:-$HOME/.gnupg}"
echo "==> Using GPG signing key: $KEY_ID"

mkdir -p "$OUT_DIR"
for arch in "${ARCHITECTURES[@]}"; do
  mkdir -p "$OUT_DIR/$arch"
  if [[ -n "$EXISTING_DIR" && -d "$EXISTING_DIR/$arch" ]]; then
    echo "==> Preserving existing $arch RPMs from $EXISTING_DIR/$arch..."
    while IFS= read -r existing_rpm; do
      cp -n "$existing_rpm" "$OUT_DIR/$arch/" 2>/dev/null || cp -f "$existing_rpm" "$OUT_DIR/$arch/"
    done < <(find "$EXISTING_DIR/$arch" -maxdepth 1 -type f -name '*.rpm' | sort)
  fi
done

# Stage incoming RPMs into arch subdirectories
INCOMING_RPMS=()
while IFS= read -r rpm_file; do
  base="$(basename "$rpm_file")"
  arch=""
  if command -v rpm >/dev/null 2>&1; then
    arch="$(rpm -qp --qf '%{ARCH}' "$rpm_file" 2>/dev/null || true)"
  fi
  if [[ -z "$arch" ]]; then
    case "$base" in
      *.x86_64.rpm) arch="x86_64" ;;
      *.aarch64.rpm) arch="aarch64" ;;
      *) die "unable to determine architecture for RPM: $base" ;;
    esac
  fi
  mkdir -p "$OUT_DIR/$arch"
  cp -f "$rpm_file" "$OUT_DIR/$arch/$base"
  INCOMING_RPMS+=("$OUT_DIR/$arch/$base")
done < <(find "$RPMS_DIR" -type f -name '*.rpm' | sort)

echo "==> Staged ${#INCOMING_RPMS[@]} incoming RPM package(s)"

# Build non-interactive rpmsign options compatible with both RPM 6.x (Fedora 44+, %{1}/%{2} +
# _gpg_sign_cmd_extra_args) and RPM 4.x (%{__plaintext_filename}/%{__signature_filename}).
GPG_BIN="$(command -v gpg)"
PASS_OPT=""
if [[ -n "$PASS_FILE" ]]; then
  PASS_OPT="--passphrase-file ${PASS_FILE}"
fi

# Sign all incoming RPMs (and any unsigned preserved RPMs)
ALL_RPMS=()
for arch in "${ARCHITECTURES[@]}"; do
  while IFS= read -r rpm_file; do
    ALL_RPMS+=("$rpm_file")
  done < <(find "$OUT_DIR/$arch" -maxdepth 1 -type f -name '*.rpm' | sort)
done

if (( ${#ALL_RPMS[@]} > 0 )); then
  echo "==> Signing ${#ALL_RPMS[@]} RPM package(s) via rpmsign..."
  RPMSIGN_DEFINES=(
    --define "_gpg_path ${GPG_HOME_RESOLVED}"
    --define "_gpg_name ${KEY_ID}"
    --define "_gpg_digest_algo sha256"
    --define "__gpg ${GPG_BIN}"
  )
  if rpm --showrc 2>/dev/null | awk '/_gpg_sign_cmd_extra_args/ { found=1 } END { exit !found }'; then
    EXTRA_GPG_ARGS="--batch --yes --pinentry-mode loopback ${PASS_OPT}"
    RPMSIGN_DEFINES+=(--define "_gpg_sign_cmd_extra_args ${EXTRA_GPG_ARGS}")
  else
    GPG_SIGN_CMD="${GPG_BIN} --batch --yes --no-verbose --no-armor --pinentry-mode loopback ${PASS_OPT} --digest-algo SHA256 --no-secmem-warning -u \"%{_gpg_name}\" -sbo %{__signature_filename} %{__plaintext_filename}"
    RPMSIGN_DEFINES+=(--define "__gpg_sign_cmd ${GPG_SIGN_CMD}")
  fi
  rpmsign "${RPMSIGN_DEFINES[@]}" --addsign "${ALL_RPMS[@]}"
fi

# Prune old versions per (package name, arch), keeping the newest KEEP_VERSIONS
prune_arch_rpms() {
  local arch_dir="$1"
  local list_file="$WORK_DIR/rpm-list.tsv"
  : > "$list_file"

  while IFS= read -r rpm_file; do
    local name ver
    if command -v rpm >/dev/null 2>&1; then
      name="$(rpm -qp --qf '%{NAME}' "$rpm_file" 2>/dev/null || true)"
      ver="$(rpm -qp --qf '%{VERSION}-%{RELEASE}' "$rpm_file" 2>/dev/null || true)"
    fi
    if [[ -z "${name:-}" || -z "${ver:-}" ]]; then
      local base
      base="$(basename "$rpm_file" .rpm)"
      base="${base%.*}"
      name="${base%-*-*}"
      ver="${base#"${name}-"}"
    fi
    printf '%s\t%s\t%s\n' "$name" "$ver" "$rpm_file" >> "$list_file"
  done < <(find "$arch_dir" -maxdepth 1 -type f -name '*.rpm' | sort)

  [[ -s "$list_file" ]] || return 0

  while IFS= read -r pkg_name; do
    local count=0
    while IFS=$'\t' read -r _ _ path; do
      count=$((count + 1))
      if (( count > KEEP_VERSIONS )); then
        echo "==> Pruning old RPM: $(basename "$path")"
        rm -f "$path"
      fi
    done < <(awk -F'\t' -v p="$pkg_name" '$1 == p' "$list_file" | sort -t$'\t' -k2,2 -V -r)
  done < <(cut -f1 "$list_file" | sort -u)
}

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

# Export public key first so we can verify repomd.xml.asc signatures
if ! (gpg --export --armor "$KEY_ID" > "$OUT_DIR/RPM-GPG-KEY-forgecue" && [[ -s "$OUT_DIR/RPM-GPG-KEY-forgecue" ]]); then
  if [[ -f "$KEYRING_ASC" ]]; then
    cp -f "$KEYRING_ASC" "$OUT_DIR/RPM-GPG-KEY-forgecue"
  else
    die "failed to export public GPG key"
  fi
fi
gpg --dearmor --yes --output "$WORK_DIR/verify-keyring.gpg" "$OUT_DIR/RPM-GPG-KEY-forgecue"

# Generate repodata + sign repomd.xml per architecture
for arch in "${ARCHITECTURES[@]}"; do
  prune_arch_rpms "$OUT_DIR/$arch"
  echo "==> Running createrepo_c for ${arch}..."
  createrepo_c --update --checksum sha256 "$OUT_DIR/$arch"

  REPOMD="$OUT_DIR/$arch/repodata/repomd.xml"
  [[ -f "$REPOMD" ]] || die "expected repomd.xml not generated for $arch"
  rm -f "${REPOMD}.asc"
  gpg "${GPG_SIGN_ARGS[@]}" --armor --detach-sign --output "${REPOMD}.asc" "$REPOMD"
  gpg --batch --no-default-keyring --keyring "$WORK_DIR/verify-keyring.gpg" --verify "${REPOMD}.asc" "$REPOMD"
done

# Write DNF/YUM .repo file
cat > "$OUT_DIR/forgecue.repo" <<EOF
[forgecue]
name=ForgeCue Official RPM Repository
baseurl=${BASE_URL%/}/\$basearch/
enabled=1
gpgcheck=1
repo_gpgcheck=1
gpgkey=${BASE_URL%/}/RPM-GPG-KEY-forgecue
metadata_expire=6h
EOF

echo "==> Signed RPM repository built cleanly at $OUT_DIR"
