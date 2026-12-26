#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"

VERSION=""
OUT_DIR=""
EXISTING_DIR=""
APT_DIR=""
RPM_DIR=""
APPCAST_FILE=""
FLATHUB_TOKEN=""
KEEP_VERSIONS="3"
TEMPLATE_FILE="$ROOT_DIR/packaging/repos/index.html.tmpl"
KEYRING_ASC="$ROOT_DIR/packaging/keys/forgecue-archive-keyring.asc"
REPO_URL="https://github.com/KaranocaVe/forgecue"
PAGES_URL="https://karanocave.github.io/forgecue"

usage() {
  cat <<'EOF'
Usage: build-pages-site.sh --version <ver> --output <site-dir> [options]

Assembles the unified ForgeCue GitHub Pages distribution root containing:
  - index.html               (rendered from packaging/repos/index.html.tmpl)
  - apt/                     (signed Debian/Ubuntu APT repository)
  - rpm/                     (signed Fedora/RPM DNF repository)
  - macos/appcast.xml        (Sparkle macOS update feed)
  - forgecue-archive-keyring.asc
  - .nojekyll                (required so .well-known/ is served verbatim)
  - .well-known/org.flathub.VerifiedApps.txt (preserved or written from --flathub-token)

Prior release packages from --existing (e.g. checked-out gh-pages branch) are
preserved while pruning older package versions beyond --keep-versions (default: 3).

Options:
  --version <ver>         Current release version (e.g. 0.6.0 or v0.6.0; required)
  --output <site-dir>     Output directory for assembled GitHub Pages tree (required)
  --existing <dir>        Existing gh-pages checkout to preserve prior feeds/packages
  --apt-dir <dir>         Updated signed APT repository directory to publish at apt/
  --rpm-dir <dir>         Updated signed RPM repository directory to publish at rpm/
  --appcast <file>        Updated macOS Sparkle appcast.xml to publish at macos/appcast.xml
  --flathub-token <val>   Flathub verification token string or file path for .well-known/
  --keep-versions <N>     Max versions retained per (package, arch) in apt/ and rpm/ (default: 3)
  --template <file>       HTML template path (default: packaging/repos/index.html.tmpl)
  -h, --help              Show this help message
EOF
}

die() {
  echo "error: $*" >&2
  exit 1
}

while [[ $# -gt 0 ]]; do
  case "$1" in
    --version) VERSION="${2:-}"; shift 2 ;;
    --output) OUT_DIR="${2:-}"; shift 2 ;;
    --existing) EXISTING_DIR="${2:-}"; shift 2 ;;
    --apt-dir) APT_DIR="${2:-}"; shift 2 ;;
    --rpm-dir) RPM_DIR="${2:-}"; shift 2 ;;
    --appcast) APPCAST_FILE="${2:-}"; shift 2 ;;
    --flathub-token) FLATHUB_TOKEN="${2:-}"; shift 2 ;;
    --keep-versions) KEEP_VERSIONS="${2:-}"; shift 2 ;;
    --template) TEMPLATE_FILE="${2:-}"; shift 2 ;;
    -h|--help) usage; exit 0 ;;
    *) die "unknown argument: $1" ;;
  esac
done

[[ -n "$VERSION" ]] || die "--version is required"
[[ -n "$OUT_DIR" ]] || die "--output is required"
[[ -f "$TEMPLATE_FILE" ]] || die "template file not found: $TEMPLATE_FILE"
[[ "$KEEP_VERSIONS" =~ ^[0-9]+$ && "$KEEP_VERSIONS" -ge 1 ]] || die "--keep-versions must be >= 1"

VER="${VERSION#v}"
UPDATED_AT="$(date -u '+%Y-%m-%d %H:%M UTC')"

# Resolve human-readable GPG fingerprint from packaging/keys/forgecue-archive-keyring.asc
GPG_FINGERPRINT="7C88 E682 2FC4 5B63 E2BF C2DC C08B E346 D70B 9BF4"
if [[ -f "$KEYRING_ASC" ]] && command -v gpg >/dev/null 2>&1; then
  RAW_FPR="$(gpg --show-keys --with-colons "$KEYRING_ASC" 2>/dev/null | awk -F: '$1 == "fpr" { print $10; exit }' || true)"
  if [[ -n "$RAW_FPR" && ${#RAW_FPR} -eq 40 ]]; then
    GPG_FINGERPRINT="$(sed -E 's/(.{4})/\1 /g; s/ $//' <<< "$RAW_FPR")"
  fi
fi

install_file() {
  local mode="$1" src="$2" dst="$3"
  mkdir -p "$(dirname "$dst")"
  install -m "$mode" "$src" "$dst"
}

mkdir -p "$OUT_DIR"

# 1. Preserve existing gh-pages artifacts (excluding .git metadata)
if [[ -n "$EXISTING_DIR" && -d "$EXISTING_DIR" ]]; then
  echo "==> Seeding from existing GitHub Pages tree: $EXISTING_DIR"
  for sub in apt rpm macos .well-known; do
    if [[ -d "$EXISTING_DIR/$sub" ]]; then
      rm -rf "${OUT_DIR:?}/$sub"
      cp -a "$EXISTING_DIR/$sub" "$OUT_DIR/$sub"
    fi
  done
  for extra in CNAME robots.txt; do
    if [[ -f "$EXISTING_DIR/$extra" ]]; then
      cp -f "$EXISTING_DIR/$extra" "$OUT_DIR/$extra"
    fi
  done
fi

# 2. Install updated APT repository
if [[ -n "$APT_DIR" ]]; then
  [[ -d "$APT_DIR" ]] || die "--apt-dir does not exist: $APT_DIR"
  echo "==> Installing APT repository -> $OUT_DIR/apt"
  rm -rf "$OUT_DIR/apt"
  mkdir -p "$OUT_DIR/apt"
  cp -a "$APT_DIR/." "$OUT_DIR/apt/"
fi

# 3. Install updated RPM repository
if [[ -n "$RPM_DIR" ]]; then
  [[ -d "$RPM_DIR" ]] || die "--rpm-dir does not exist: $RPM_DIR"
  echo "==> Installing RPM repository -> $OUT_DIR/rpm"
  rm -rf "$OUT_DIR/rpm"
  mkdir -p "$OUT_DIR/rpm"
  cp -a "$RPM_DIR/." "$OUT_DIR/rpm/"
fi

# 4. Install updated macOS Sparkle appcast.xml
if [[ -n "$APPCAST_FILE" ]]; then
  [[ -f "$APPCAST_FILE" ]] || die "--appcast file not found: $APPCAST_FILE"
  echo "==> Installing macOS Sparkle appcast -> $OUT_DIR/macos/appcast.xml"
  install_file 0644 "$APPCAST_FILE" "$OUT_DIR/macos/appcast.xml"
fi

# 5. Prune legacy package pools if they exceed KEEP_VERSIONS
# Note: Only prune unindexed pools when repos were NOT just freshly built with matching signed metadata;
# when --apt-dir / --rpm-dir are built via build-apt-repo.sh / build-rpm-repo.sh they are already pruned
# BEFORE signing so Release / repomd.xml checksums remain 100% consistent.
if [[ -z "$APT_DIR" && -d "$OUT_DIR/apt/pool/main" ]]; then
  while IFS= read -r pkg_dir; do
    for arch in amd64 arm64; do
      files=()
      while IFS= read -r f; do
        files+=("$f")
      done < <(find "$pkg_dir" -maxdepth 1 -type f -name "*_${arch}.deb" | sort -V -r)
      if (( ${#files[@]} > KEEP_VERSIONS )); then
        echo "warn: $pkg_dir has ${#files[@]} ${arch} .deb versions (> ${KEEP_VERSIONS}); rebuild APT metadata with build-apt-repo.sh --keep-versions ${KEEP_VERSIONS} to prune cleanly without breaking Release signatures" >&2
      fi
    done
  done < <(find "$OUT_DIR/apt/pool/main" -mindepth 2 -maxdepth 2 -type d | sort)
fi

if [[ -z "$RPM_DIR" && -d "$OUT_DIR/rpm" ]]; then
  for arch in x86_64 aarch64; do
    if [[ -d "$OUT_DIR/rpm/$arch" ]]; then
      rpm_count="$(find "$OUT_DIR/rpm/$arch" -maxdepth 1 -type f -name '*.rpm' | wc -l | tr -d ' ')"
      if (( rpm_count > KEEP_VERSIONS * 3 )); then
        echo "warn: $OUT_DIR/rpm/$arch contains $rpm_count RPMs; rebuild RPM metadata with build-rpm-repo.sh --keep-versions ${KEEP_VERSIONS} to prune cleanly without breaking repomd.xml signatures" >&2
      fi
    fi
  done
fi

# 6. Copy public GPG keyring at site root for direct inspection/download
if [[ -f "$KEYRING_ASC" ]]; then
  install_file 0644 "$KEYRING_ASC" "$OUT_DIR/forgecue-archive-keyring.asc"
fi

# 7. Flathub domain verification (.well-known/org.flathub.VerifiedApps.txt)
mkdir -p "$OUT_DIR/.well-known"
if [[ -n "$FLATHUB_TOKEN" ]]; then
  if [[ -f "$FLATHUB_TOKEN" ]]; then
    install_file 0644 "$FLATHUB_TOKEN" "$OUT_DIR/.well-known/org.flathub.VerifiedApps.txt"
  else
    printf '%s\n' "$FLATHUB_TOKEN" > "$OUT_DIR/.well-known/org.flathub.VerifiedApps.txt"
    chmod 0644 "$OUT_DIR/.well-known/org.flathub.VerifiedApps.txt"
  fi
  echo "==> Wrote $OUT_DIR/.well-known/org.flathub.VerifiedApps.txt"
elif [[ ! -f "$OUT_DIR/.well-known/org.flathub.VerifiedApps.txt" ]]; then
  cat > "$OUT_DIR/.well-known/README.txt" <<'EOF'
Place your Flathub domain verification token in:
  .well-known/org.flathub.VerifiedApps.txt
(or pass --flathub-token <token-or-file> to scripts/build-pages-site.sh).
EOF
fi

# 8. Disable Jekyll processing so .well-known/ and repository metadata are served verbatim
: > "$OUT_DIR/.nojekyll"

# 9. Render index.html from template
escape_sed() {
  printf '%s' "$1" | sed -e 's/[\/&]/\\&/g'
}

VER_ESC="$(escape_sed "$VER")"
UPDATED_ESC="$(escape_sed "$UPDATED_AT")"
FPR_ESC="$(escape_sed "$GPG_FINGERPRINT")"
REPO_ESC="$(escape_sed "$REPO_URL")"
PAGES_ESC="$(escape_sed "$PAGES_URL")"

sed \
  -e "s/{{VERSION}}/${VER_ESC}/g" \
  -e "s/{{UPDATED_AT}}/${UPDATED_ESC}/g" \
  -e "s/{{GPG_FINGERPRINT}}/${FPR_ESC}/g" \
  -e "s/{{REPO_URL}}/${REPO_ESC}/g" \
  -e "s/{{PAGES_URL}}/${PAGES_ESC}/g" \
  "$TEMPLATE_FILE" > "$OUT_DIR/index.html"

echo "==> Assembled GitHub Pages distribution site at $OUT_DIR (v${VER})"
ls -la "$OUT_DIR"
