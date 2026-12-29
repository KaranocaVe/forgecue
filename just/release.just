# Signed APT/RPM Repositories, Unified GitHub Pages Distribution Hub, and Release Pipeline Recipes

# Build Ed25519-signed Debian/Ubuntu APT repository
[group('release')]
build-apt-repo debs output existing="" keep_versions="3" base_url="https://karanocave.github.io/forgecue/apt" suite="stable" component="main" key_id="":
    #!/usr/bin/env bash
    set -euo pipefail

    ROOT_DIR="{{justfile_directory()}}"
    DEBS_DIR="{{debs}}"
    OUT_DIR="{{output}}"
    EXISTING_DIR="{{existing}}"
    KEEP_VERSIONS="{{keep_versions}}"
    BASE_URL="{{base_url}}"
    SUITE="{{suite}}"
    COMPONENT="{{component}}"
    KEY_ID="{{key_id}}"
    KEYRING_ASC="$ROOT_DIR/packaging/keys/forgecue-archive-keyring.asc"
    ARCHITECTURES=("amd64" "arm64")

    die() { echo "error: $*" >&2; exit 1; }
    [[ -d "$DEBS_DIR" ]] || die "debs directory not found: $DEBS_DIR"
    [[ "$KEEP_VERSIONS" =~ ^[0-9]+$ && "$KEEP_VERSIONS" -ge 1 ]] || die "keep_versions must be >= 1"
    command -v apt-ftparchive >/dev/null 2>&1 || die "apt-ftparchive (apt-utils) is required"
    command -v gpg >/dev/null 2>&1 || die "gpg is required"
    command -v gzip >/dev/null 2>&1 || die "gzip is required"

    WORK_DIR="$(mktemp -d "${TMPDIR:-/tmp}/forgecue-apt-repo.XXXXXX")"
    trap 'rm -rf "$WORK_DIR"' EXIT

    PASS_FILE=""
    if [[ -n "${GPG_PASSPHRASE:-}" ]]; then
      PASS_FILE="$WORK_DIR/gpg-passphrase"
      (umask 077; printf '%s' "$GPG_PASSPHRASE" > "$PASS_FILE")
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
      [[ -n "$PASS_FILE" ]] && GPG_IMPORT_ARGS+=(--passphrase-file "$PASS_FILE")
      gpg "${GPG_IMPORT_ARGS[@]}" --import "$KEY_IMPORT_FILE"
      rm -f "$KEY_IMPORT_FILE"
    fi

    if [[ -z "$KEY_ID" ]]; then
      KEY_ID="$(gpg --list-secret-keys --with-colons 2>/dev/null | awk -F: '$1 == "fpr" { print $10; exit }')"
    fi
    [[ -n "$KEY_ID" ]] || die "no GPG secret key available (set GPG_PRIVATE_KEY or import a key into GNUPGHOME)"
    echo "==> Using GPG signing key: $KEY_ID"

    mkdir -p "$OUT_DIR/pool/${COMPONENT}/f"
    if [[ -n "$EXISTING_DIR" && -d "$EXISTING_DIR/pool" ]]; then
      echo "==> Merging existing APT pool from $EXISTING_DIR/pool..."
      cp -an "$EXISTING_DIR/pool/." "$OUT_DIR/pool/" 2>/dev/null || cp -a "$EXISTING_DIR/pool/." "$OUT_DIR/pool/"
    fi

    DEB_COUNT=0
    while IFS= read -r deb_file; do
      base="$(basename "$deb_file")"
      pkg_name=""
      command -v dpkg-deb >/dev/null 2>&1 && pkg_name="$(dpkg-deb -f "$deb_file" Package 2>/dev/null || true)"
      [[ -z "$pkg_name" ]] && pkg_name="${base%%_*}"
      dest_dir="$OUT_DIR/pool/${COMPONENT}/${pkg_name:0:1}/${pkg_name}"
      mkdir -p "$dest_dir"
      cp -f "$deb_file" "$dest_dir/$base"
      DEB_COUNT=$((DEB_COUNT + 1))
    done < <(find "$DEBS_DIR" -type f -name '*.deb' | sort)
    echo "==> Staged $DEB_COUNT incoming .deb package(s) into $OUT_DIR/pool/${COMPONENT}/"

    while IFS= read -r pkg_dir; do
      for arch in "${ARCHITECTURES[@]}"; do
        files=()
        while IFS= read -r f; do files+=("$f"); done < <(find "$pkg_dir" -maxdepth 1 -type f -name "*_${arch}.deb" | sort -V -r)
        if (( ${#files[@]} > KEEP_VERSIONS )); then
          for (( idx = KEEP_VERSIONS; idx < ${#files[@]}; idx++ )); do
            echo "==> Pruning old .deb: $(basename "${files[$idx]}")"
            rm -f "${files[$idx]}"
          done
        fi
      done
    done < <(find "$OUT_DIR/pool/${COMPONENT}" -mindepth 2 -maxdepth 2 -type d | sort)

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
      command -v xz >/dev/null 2>&1 && xz -9 -k -f "$BIN_DIR/Packages"

      cat > "$BIN_DIR/Release" <<EOF
    Archive: ${SUITE}
    Component: ${COMPONENT}
    Origin: ForgeCue
    Label: ForgeCue
    Architecture: ${arch}
    EOF
    done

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

    GPG_SIGN_ARGS=(--batch --yes --digest-algo SHA256 --pinentry-mode loopback --local-user "$KEY_ID")
    [[ -n "$PASS_FILE" ]] && GPG_SIGN_ARGS+=(--passphrase-file "$PASS_FILE")

    echo "==> Signing Release.gpg and InRelease..."
    gpg "${GPG_SIGN_ARGS[@]}" --armor --detach-sign --output "$DIST_DIR/Release.gpg" "$DIST_DIR/Release"
    gpg "${GPG_SIGN_ARGS[@]}" --clearsign --output "$DIST_DIR/InRelease" "$DIST_DIR/Release"

    if gpg --export --armor "$KEY_ID" > "$OUT_DIR/forgecue.asc" && [[ -s "$OUT_DIR/forgecue.asc" ]]; then
      gpg --dearmor --yes --output "$OUT_DIR/forgecue.gpg" "$OUT_DIR/forgecue.asc"
    elif [[ -f "$KEYRING_ASC" ]]; then
      cp -f "$KEYRING_ASC" "$OUT_DIR/forgecue.asc"
      gpg --dearmor --yes --output "$OUT_DIR/forgecue.gpg" "$OUT_DIR/forgecue.asc"
    else
      die "failed to export public GPG key"
    fi

    cat > "$OUT_DIR/forgecue.sources" <<EOF
    Types: deb
    URIs: ${BASE_URL%/}
    Suites: ${SUITE}
    Components: ${COMPONENT}
    Signed-By: /usr/share/keyrings/forgecue-archive-keyring.gpg
    EOF

    echo "==> Verifying Release signatures..."
    gpg --batch --no-default-keyring --keyring "$OUT_DIR/forgecue.gpg" --verify "$DIST_DIR/Release.gpg" "$DIST_DIR/Release"
    gpg --batch --no-default-keyring --keyring "$OUT_DIR/forgecue.gpg" --verify "$DIST_DIR/InRelease"
    echo "==> Signed APT repository built cleanly at $OUT_DIR"

# Build Ed25519-signed Fedora/RPM DNF repository
[group('release')]
build-rpm-repo rpms output existing="" keep_versions="3" base_url="https://karanocave.github.io/forgecue/rpm" key_id="":
    #!/usr/bin/env bash
    set -euo pipefail

    ROOT_DIR="{{justfile_directory()}}"
    RPMS_DIR="{{rpms}}"
    OUT_DIR="{{output}}"
    EXISTING_DIR="{{existing}}"
    KEEP_VERSIONS="{{keep_versions}}"
    BASE_URL="{{base_url}}"
    KEY_ID="{{key_id}}"
    KEYRING_ASC="$ROOT_DIR/packaging/keys/forgecue-archive-keyring.asc"
    ARCHITECTURES=("x86_64" "aarch64")

    die() { echo "error: $*" >&2; exit 1; }
    [[ -d "$RPMS_DIR" ]] || die "rpms directory not found: $RPMS_DIR"
    [[ "$KEEP_VERSIONS" =~ ^[0-9]+$ && "$KEEP_VERSIONS" -ge 1 ]] || die "keep_versions must be >= 1"
    command -v rpmsign >/dev/null 2>&1 || die "rpmsign (rpm-sign) is required"
    command -v createrepo_c >/dev/null 2>&1 || die "createrepo_c is required"
    command -v gpg >/dev/null 2>&1 || die "gpg is required"

    WORK_DIR="$(mktemp -d "${TMPDIR:-/tmp}/forgecue-rpm-repo.XXXXXX")"
    trap 'rm -rf "$WORK_DIR"' EXIT

    PASS_FILE=""
    if [[ -n "${GPG_PASSPHRASE:-}" ]]; then
      PASS_FILE="$WORK_DIR/gpg-passphrase"
      (umask 077; printf '%s' "$GPG_PASSPHRASE" > "$PASS_FILE")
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
      [[ -n "$PASS_FILE" ]] && GPG_IMPORT_ARGS+=(--passphrase-file "$PASS_FILE")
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

    INCOMING_RPMS=()
    while IFS= read -r rpm_file; do
      base="$(basename "$rpm_file")"
      arch=""
      command -v rpm >/dev/null 2>&1 && arch="$(rpm -qp --qf '%{ARCH}' "$rpm_file" 2>/dev/null || true)"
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

    GPG_BIN="$(command -v gpg)"
    PASS_OPT=""
    [[ -n "$PASS_FILE" ]] && PASS_OPT="--passphrase-file ${PASS_FILE}"

    ALL_RPMS=()
    for arch in "${ARCHITECTURES[@]}"; do
      while IFS= read -r rpm_file; do ALL_RPMS+=("$rpm_file"); done < <(find "$OUT_DIR/$arch" -maxdepth 1 -type f -name '*.rpm' | sort)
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

    prune_arch_rpms() {
      local arch_dir="$1"
      local list_file="$WORK_DIR/rpm-list.tsv"
      : > "$list_file"
      while IFS= read -r rpm_file; do
        local name="" ver=""
        if command -v rpm >/dev/null 2>&1; then
          name="$(rpm -qp --qf '%{NAME}' "$rpm_file" 2>/dev/null || true)"
          ver="$(rpm -qp --qf '%{VERSION}-%{RELEASE}' "$rpm_file" 2>/dev/null || true)"
        fi
        if [[ -z "$name" || -z "$ver" ]]; then
          local base; base="$(basename "$rpm_file" .rpm)"; base="${base%.*}"
          name="${base%-*-*}"; ver="${base#"${name}-"}"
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

    GPG_SIGN_ARGS=(--batch --yes --digest-algo SHA256 --pinentry-mode loopback --local-user "$KEY_ID")
    [[ -n "$PASS_FILE" ]] && GPG_SIGN_ARGS+=(--passphrase-file "$PASS_FILE")

    if ! (gpg --export --armor "$KEY_ID" > "$OUT_DIR/RPM-GPG-KEY-forgecue" && [[ -s "$OUT_DIR/RPM-GPG-KEY-forgecue" ]]); then
      [[ -f "$KEYRING_ASC" ]] || die "failed to export public GPG key"
      cp -f "$KEYRING_ASC" "$OUT_DIR/RPM-GPG-KEY-forgecue"
    fi
    gpg --dearmor --yes --output "$WORK_DIR/verify-keyring.gpg" "$OUT_DIR/RPM-GPG-KEY-forgecue"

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

# Build signed RPM repository inside an ephemeral Fedora 44 Docker container (from Ubuntu/macOS host)
[group('release')]
build-rpm-repo-docker rpms output existing="" keep_versions="3":
    #!/usr/bin/env bash
    set -euo pipefail
    mkdir -p "{{output}}"
    docker run --rm \
      -e GPG_PRIVATE_KEY \
      -e GPG_PASSPHRASE \
      -v "$PWD:/work" \
      -w /work \
      fedora:44 \
      bash -euo pipefail -c '
        dnf -y install --setopt=install_weak_deps=False just rpm-sign createrepo_c gnupg2 findutils
        just build-rpm-repo "$1" "$2" "$3" "$4"
        chmod -R a+rX "$2"
      ' _ "{{rpms}}" "{{output}}" "{{existing}}" "{{keep_versions}}"
    if command -v sudo >/dev/null 2>&1 && [[ "$(uname -s)" == "Linux" ]]; then
      sudo chown -R "$(id -u):$(id -g)" "{{output}}"
    fi

# Assemble unified GitHub Pages distribution root (APT, RPM, Sparkle appcast, keyring, index.html)
[group('release')]
build-pages-site version output existing="" apt_dir="" rpm_dir="" appcast="" flathub_token="" keep_versions="3":
    #!/usr/bin/env bash
    set -euo pipefail

    ROOT_DIR="{{justfile_directory()}}"
    VER="{{version}}"
    VER="${VER#v}"
    OUT_DIR="{{output}}"
    EXISTING_DIR="{{existing}}"
    APT_DIR="{{apt_dir}}"
    RPM_DIR="{{rpm_dir}}"
    APPCAST_FILE="{{appcast}}"
    FLATHUB_TOKEN="{{flathub_token}}"
    KEEP_VERSIONS="{{keep_versions}}"
    TEMPLATE_FILE="$ROOT_DIR/packaging/repos/index.html.tmpl"
    KEYRING_ASC="$ROOT_DIR/packaging/keys/forgecue-archive-keyring.asc"
    REPO_URL="https://github.com/KaranocaVe/forgecue"
    PAGES_URL="https://karanocave.github.io/forgecue"

    die() { echo "error: $*" >&2; exit 1; }
    [[ -f "$TEMPLATE_FILE" ]] || die "template file not found: $TEMPLATE_FILE"
    [[ "$KEEP_VERSIONS" =~ ^[0-9]+$ && "$KEEP_VERSIONS" -ge 1 ]] || die "keep_versions must be >= 1"

    UPDATED_AT="$(date -u '+%Y-%m-%d %H:%M UTC')"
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

    if [[ -n "$EXISTING_DIR" && -d "$EXISTING_DIR" ]]; then
      echo "==> Seeding from existing GitHub Pages tree: $EXISTING_DIR"
      for sub in apt rpm macos .well-known; do
        if [[ -d "$EXISTING_DIR/$sub" ]]; then
          rm -rf "${OUT_DIR:?}/$sub"
          cp -a "$EXISTING_DIR/$sub" "$OUT_DIR/$sub"
        fi
      done
      for extra in CNAME robots.txt; do
        [[ -f "$EXISTING_DIR/$extra" ]] && cp -f "$EXISTING_DIR/$extra" "$OUT_DIR/$extra"
      done
    fi

    if [[ -n "$APT_DIR" ]]; then
      [[ -d "$APT_DIR" ]] || die "apt_dir does not exist: $APT_DIR"
      rm -rf "$OUT_DIR/apt" && mkdir -p "$OUT_DIR/apt"
      cp -a "$APT_DIR/." "$OUT_DIR/apt/"
    fi

    if [[ -n "$RPM_DIR" ]]; then
      [[ -d "$RPM_DIR" ]] || die "rpm_dir does not exist: $RPM_DIR"
      rm -rf "$OUT_DIR/rpm" && mkdir -p "$OUT_DIR/rpm"
      cp -a "$RPM_DIR/." "$OUT_DIR/rpm/"
    fi

    if [[ -n "$APPCAST_FILE" ]]; then
      [[ -f "$APPCAST_FILE" ]] || die "appcast file not found: $APPCAST_FILE"
      install_file 0644 "$APPCAST_FILE" "$OUT_DIR/macos/appcast.xml"
    fi

    [[ -f "$KEYRING_ASC" ]] && install_file 0644 "$KEYRING_ASC" "$OUT_DIR/forgecue-archive-keyring.asc"

    mkdir -p "$OUT_DIR/.well-known"
    if [[ -n "$FLATHUB_TOKEN" ]]; then
      if [[ -f "$FLATHUB_TOKEN" ]]; then
        install_file 0644 "$FLATHUB_TOKEN" "$OUT_DIR/.well-known/org.flathub.VerifiedApps.txt"
      else
        printf '%s\n' "$FLATHUB_TOKEN" > "$OUT_DIR/.well-known/org.flathub.VerifiedApps.txt"
        chmod 0644 "$OUT_DIR/.well-known/org.flathub.VerifiedApps.txt"
      fi
    elif [[ ! -f "$OUT_DIR/.well-known/org.flathub.VerifiedApps.txt" ]]; then
      cat > "$OUT_DIR/.well-known/README.txt" <<'EOF'
    Place your Flathub domain verification token in:
      .well-known/org.flathub.VerifiedApps.txt
    (or pass flathub_token to `just build-pages-site`).
    EOF
    fi

    : > "$OUT_DIR/.nojekyll"

    escape_sed() { printf '%s' "$1" | sed -e 's/[\/&]/\\&/g'; }
    VER_ESC="$(escape_sed "$VER")"
    UPDATED_ESC="$(escape_sed "$UPDATED_AT")"
    FPR_ESC="$(escape_sed "$GPG_FINGERPRINT")"
    REPO_ESC="$(escape_sed "$REPO_URL")"
    PAGES_ESC="$(escape_sed "$PAGES_URL")"

    OPEN='{'
    OPEN="${OPEN}${OPEN}"
    CLOSE='}'
    CLOSE="${CLOSE}${CLOSE}"
    sed \
      -e "s/${OPEN}VERSION${CLOSE}/${VER_ESC}/g" \
      -e "s/${OPEN}UPDATED_AT${CLOSE}/${UPDATED_ESC}/g" \
      -e "s/${OPEN}GPG_FINGERPRINT${CLOSE}/${FPR_ESC}/g" \
      -e "s/${OPEN}REPO_URL${CLOSE}/${REPO_ESC}/g" \
      -e "s/${OPEN}PAGES_URL${CLOSE}/${PAGES_ESC}/g" \
      "$TEMPLATE_FILE" > "$OUT_DIR/index.html"

    echo "==> Assembled GitHub Pages distribution site at $OUT_DIR (v${VER})"
    ls -la "$OUT_DIR"

# Package release CLI archive + optional Linux .deb (Unix)
[group('release')]
[unix]
[private]
release-package-cli target tag deb_arch="":
    #!/usr/bin/env bash
    set -euo pipefail
    JUST_BIN="{{just_executable()}}"
    mkdir -p dist-cli
    if [[ "$(uname -s)" == "Darwin" ]] && command -v codesign >/dev/null 2>&1; then
      codesign --force --sign - "target/{{target}}/release/forgecue"
    fi
    tar -czf "dist-cli/forgecue-{{tag}}-{{target}}.tar.gz" \
      -C "target/{{target}}/release" "forgecue" \
      -C "$PWD" LICENSE THIRD_PARTY_NOTICES.md
    if [[ -n "{{deb_arch}}" ]]; then
      VER="{{tag}}"
      VER="${VER#v}"
      mkdir -p dist-deb
      "$JUST_BIN" package-deb cli "$VER" "{{deb_arch}}" "target/{{target}}/release/forgecue" dist-deb
      cp dist-deb/*.deb dist-cli/
    fi

# Package release CLI archive (Windows)
[group('release')]
[windows]
[extension('.ps1')]
[private]
release-package-cli target tag deb_arch="":
    #!/usr/bin/env pwsh
    $ErrorActionPreference = "Stop"
    New-Item -ItemType Directory -Force dist-cli | Out-Null
    Compress-Archive -Force -Path "target/{{target}}/release/forgecue.exe", "LICENSE", "THIRD_PARTY_NOTICES.md" -DestinationPath "dist-cli/forgecue-{{tag}}-{{target}}.zip"

# Build, test, and package Linux GNOME release artifacts (.tar.gz, .deb, Velopack AppImage + deltas)
[group('release')]
[private]
release-package-linux-gnome tag: gnome-check-metadata
    #!/usr/bin/env bash
    set -euo pipefail
    JUST_BIN="{{just_executable()}}"
    VER="{{tag}}"
    VER="${VER#v}"

    cargo test -p forgecue-gnome --release --locked
    "$JUST_BIN" build-gnome
    "$JUST_BIN" gnome-stage "$VER" stage-gnome
    STAGE="$PWD/stage-gnome/forgecue-gnome-${VER}-linux-x86_64"

    mkdir -p dist-gnome dist-deb dist-vpk
    tar -czf "dist-gnome/forgecue-gnome-${VER}-linux-x86_64.tar.gz" \
      -C "$PWD/stage-gnome" "forgecue-gnome-${VER}-linux-x86_64"

    "$JUST_BIN" package-deb gnome "$VER" amd64 "$STAGE" dist-deb
    cp dist-deb/*.deb dist-gnome/

    vpk download github --repoUrl "https://github.com/KaranocaVe/forgecue" --token "$GH_TOKEN" \
      -c linux-gnome-x64 -o dist-vpk || true
    "$JUST_BIN" package-appimage-gnome "$VER" "$STAGE" dist-vpk
    find dist-vpk -maxdepth 1 -name '*.nupkg' ! -name "ForgeCueGnome-${VER}-*" -delete
    cp dist-vpk/ForgeCueGnome-linux-gnome-x64.AppImage dist-gnome/
    cp dist-vpk/ForgeCueGnome-*.nupkg dist-gnome/
    cp dist-vpk/releases.linux-gnome-x64.json dist-gnome/
    [[ -f dist-vpk/assets.linux-gnome-x64.json ]] && cp dist-vpk/assets.linux-gnome-x64.json dist-gnome/ || true

# Build, test, and package Linux KDE Plasma 6 release artifacts (.tar.gz, .deb, Velopack AppImage + deltas)
[group('release')]
[private]
release-package-linux-kde tag: kde-check-metadata build-cabi
    #!/usr/bin/env bash
    set -euo pipefail
    JUST_BIN="{{just_executable()}}"
    VER="{{tag}}"
    VER="${VER#v}"

    # 1. Distro / tar.gz / .deb build (Velopack OFF)
    "$JUST_BIN" kde-build distro build-kde-distro stage-kde-destdir 1
    STAGE="$PWD/stage-kde/forgecue-kde-${VER}-linux-x86_64"
    rm -rf "$STAGE" && mkdir -p "$PWD/stage-kde"
    mv stage-kde-destdir/usr "$STAGE"
    install -Dm644 LICENSE "$STAGE/LICENSE"
    install -Dm644 THIRD_PARTY_NOTICES.md "$STAGE/THIRD_PARTY_NOTICES.md"
    strip --strip-unneeded "$STAGE/bin/forgecue-kde" "$STAGE/lib/libforgecue_cabi.so"
    patchelf --set-rpath '$ORIGIN/../lib' "$STAGE/bin/forgecue-kde"
    LDD_OUT="$(ldd "$STAGE/bin/forgecue-kde")"
    if grep -Fq 'not found' <<< "$LDD_OUT"; then
      echo "error: unresolved shared library in $STAGE/bin/forgecue-kde:" >&2
      echo "$LDD_OUT" >&2
      exit 1
    fi

    mkdir -p dist-kde dist-deb dist-vpk
    tar -czf "dist-kde/forgecue-kde-${VER}-linux-x86_64.tar.gz" \
      -C "$PWD/stage-kde" "forgecue-kde-${VER}-linux-x86_64"

    "$JUST_BIN" package-deb kde "$VER" amd64 "$STAGE" dist-deb
    cp dist-deb/*.deb dist-kde/

    # 2. Velopack AppImage build (Velopack ON)
    "$JUST_BIN" kde-build velopack build-kde-vpk stage-kde-vpk 1
    vpk download github --repoUrl "https://github.com/KaranocaVe/forgecue" --token "$GH_TOKEN" \
      -c linux-kde-x64 -o dist-vpk || true
    "$JUST_BIN" package-appimage-kde "$VER" "$PWD/stage-kde-vpk" dist-vpk
    find dist-vpk -maxdepth 1 -name '*.nupkg' ! -name "ForgeCueKde-${VER}-*" -delete
    cp dist-vpk/ForgeCueKde-linux-kde-x64.AppImage dist-kde/
    cp dist-vpk/ForgeCueKde-*.nupkg dist-kde/
    cp dist-vpk/releases.linux-kde-x64.json dist-kde/
    [[ -f dist-vpk/assets.linux-kde-x64.json ]] && cp dist-vpk/assets.linux-kde-x64.json dist-kde/ || true

# Fetch live appcast (if present) and sign a release DMG into Sparkle appcast.xml
[group('release')]
[private]
release-sign-appcast tag dmg output="dist-pages/appcast.xml":
    #!/usr/bin/env bash
    set -euo pipefail
    [[ -n "${SPARKLE_EDDSA_PRIVATE_KEY:-}" ]] || { echo "error: SPARKLE_EDDSA_PRIVATE_KEY secret is required" >&2; exit 1; }
    VER="{{tag}}"
    VER="${VER#v}"
    EXISTING_APPCAST="${RUNNER_TEMP:-/tmp}/existing-appcast.xml"
    EXISTING_ARG=""
    if curl -fsSL "https://karanocave.github.io/forgecue/macos/appcast.xml" -o "$EXISTING_APPCAST" 2>/dev/null; then
      EXISTING_ARG="$EXISTING_APPCAST"
    fi
    mkdir -p "$(dirname "{{output}}")"
    "{{just_executable()}}" generate-appcast "$VER" "{{dmg}}" "{{output}}" "$EXISTING_ARG"

# Enforce DMG-only contract + full asset completeness matrix, compute & verify SHA256SUMS + dual SBOMs, and generate WinGet/Scoop/AUR manifests
[group('release')]
[private]
release-assemble tag artifacts_dir="release-artifacts" manifests_dir="generated-manifests":
    #!/usr/bin/env bash
    set -euo pipefail
    JUST_BIN="{{just_executable()}}"
    VER="{{tag}}"
    VER="${VER#v}"
    RELEASE_DATE="$(date -u +%Y-%m-%d)"

    if ls "{{artifacts_dir}}"/*.app.zip 2>/dev/null; then
      echo "error: .app.zip must NOT be attached to GitHub Release (DMG-only policy)" >&2
      exit 1
    fi
    if ls "{{artifacts_dir}}"/*appcast* 2>/dev/null; then
      echo "error: appcast.xml must be published to GitHub Pages, NOT attached to GitHub Release" >&2
      exit 1
    fi

    cargo metadata --format-version 1 --locked > "{{artifacts_dir}}/cargo-metadata-sbom.json"

    # Verify full pre-release artifact completeness matrix BEFORE uploading / locking Immutable Release
    REQUIRED_ASSETS=(
      # macOS universal DMG
      "ForgeCue-${VER}-macos.dmg"
      # Windows x64 & arm64 Velopack installers, portables, full packages & channel feeds
      "ForgeCue-win-x64-Setup.exe"
      "ForgeCue-win-x64-Portable.zip"
      "ForgeCue-${VER}-win-x64-full.nupkg"
      "releases.win-x64.json"
      "RELEASES-win-x64"
      "ForgeCue-win-arm64-Setup.exe"
      "ForgeCue-win-arm64-Portable.zip"
      "ForgeCue-${VER}-win-arm64-full.nupkg"
      "releases.win-arm64.json"
      "RELEASES-win-arm64"
      # Linux GNOME (.tar.gz, .deb, .rpm, Velopack AppImage, full nupkg & feed)
      "forgecue-gnome-${VER}-linux-x86_64.tar.gz"
      "forgecue-gnome_${VER}_amd64.deb"
      "forgecue-gnome-${VER}-1.fc44.x86_64.rpm"
      "ForgeCueGnome-linux-gnome-x64.AppImage"
      "ForgeCueGnome-${VER}-linux-gnome-x64-full.nupkg"
      "releases.linux-gnome-x64.json"
      # Linux KDE Plasma 6 (.tar.gz, .deb, .rpm, Velopack AppImage, full nupkg & feed)
      "forgecue-kde-${VER}-linux-x86_64.tar.gz"
      "forgecue-kde_${VER}_amd64.deb"
      "forgecue-kde-${VER}-1.fc44.x86_64.rpm"
      "ForgeCueKde-linux-kde-x64.AppImage"
      "ForgeCueKde-${VER}-linux-kde-x64-full.nupkg"
      "releases.linux-kde-x64.json"
      # 6-platform CLI archives + Linux .deb/.rpm
      "forgecue-v${VER}-aarch64-apple-darwin.tar.gz"
      "forgecue-v${VER}-x86_64-apple-darwin.tar.gz"
      "forgecue-v${VER}-x86_64-unknown-linux-gnu.tar.gz"
      "forgecue-v${VER}-aarch64-unknown-linux-gnu.tar.gz"
      "forgecue-v${VER}-x86_64-pc-windows-msvc.zip"
      "forgecue-v${VER}-aarch64-pc-windows-msvc.zip"
      "forgecue-cli_${VER}_amd64.deb"
      "forgecue-cli_${VER}_arm64.deb"
      "forgecue-cli-${VER}-1.fc44.x86_64.rpm"
      "forgecue-cli-${VER}-1.fc44.aarch64.rpm"
      # Cargo metadata SBOM (unified workspace including GNOME app)
      "cargo-metadata-sbom.json"
    )
    MISSING=()
    for asset in "${REQUIRED_ASSETS[@]}"; do
      if [[ ! -s "{{artifacts_dir}}/${asset}" ]]; then
        MISSING+=("${asset}")
      fi
    done
    if (( ${#MISSING[@]} > 0 )); then
      echo "error: release-artifacts is missing or empty for ${#MISSING[@]} required asset(s):" >&2
      printf '  - %s\n' "${MISSING[@]}" >&2
      exit 1
    fi
    echo "==> Verified all ${#REQUIRED_ASSETS[@]} required release assets are present and non-empty"

    (
      cd "{{artifacts_dir}}"
      rm -f SHA256SUMS.txt
      LC_ALL=C sha256sum -- * > ../SHA256SUMS.txt
      mv ../SHA256SUMS.txt SHA256SUMS.txt
      sha256sum -c --quiet SHA256SUMS.txt
    )
    echo "==> Verified SHA256SUMS.txt integrity ($(wc -l < "{{artifacts_dir}}/SHA256SUMS.txt") entries)"

    "$JUST_BIN" generate-winget "$VER" "{{artifacts_dir}}/SHA256SUMS.txt" "{{manifests_dir}}/winget" "$RELEASE_DATE" 0 0
    "$JUST_BIN" generate-scoop "$VER" "{{artifacts_dir}}/SHA256SUMS.txt" "{{manifests_dir}}/scoop" 0 0
    "$JUST_BIN" generate-aur "$VER" "{{artifacts_dir}}/SHA256SUMS.txt" "{{manifests_dir}}/aur"
    ls -la "{{artifacts_dir}}"

# Compose truthful GitHub Release notes (combines CHANGELOG.md section with download/signing matrix)
[group('release')]
[private]
release-notes tag notarized="false":
    #!/usr/bin/env bash
    set -euo pipefail
    TAG="{{tag}}"
    VER="${TAG#v}"
    CHANGELOG_SECTION="$(python3 - "$VER" <<'PY'
    import re, sys
    ver = re.escape(sys.argv[1])
    try:
        text = open("CHANGELOG.md", encoding="utf-8").read()
    except FileNotFoundError:
        sys.exit(0)
    m = re.search(rf"(?ms)^##\s+(?:\[v?{ver}\]|v?{ver})(?=[\s(\]—-]|$)[^\n]*\n(.*?)(?=^##\s+|\Z)", text)
    if m:
        body = m.group(1).strip()
        if body:
            print(body)
    PY
    )"

    if [[ "{{notarized}}" == "true" ]]; then
      SIGN_NOTE="This macOS release is **Developer ID signed and Apple notarized**."
    else
      SIGN_NOTE="This macOS release is **ad-hoc signed** (\`codesign --sign -\`) with fixed Bundle ID \`io.forgecue.app\`, and auto-updates via **Sparkle 2** (Ed25519-verified \`appcast.xml\`). On first launch, drag \`ForgeCue.app\` to \`/Applications\` and run \`xattr -dr com.apple.quarantine /Applications/ForgeCue.app\` (or right-click → Open)."
    fi

    render_body() {
      echo "### ForgeCue ${TAG}"
      if [[ -n "${CHANGELOG_SECTION}" ]]; then
        echo ""
        printf '%s\n' "${CHANGELOG_SECTION}"
      fi
      echo ""
      echo "#### macOS (Universal \`arm64\` + \`x86_64\`, macOS 15+, Liquid Glass on macOS 26+)"
      echo "- **Direct Download (DMG only)**: \`ForgeCue-${VER}-macos.dmg\` — built-in **Sparkle 2** auto-updater via [\`appcast.xml\`](https://karanocave.github.io/forgecue/macos/appcast.xml)"
      echo "- **Homebrew**:"
      echo "  \`\`\`bash"
      echo "  brew tap karanocave/forgecue"
      echo "  brew install --cask forgecue"
      echo "  brew install forgecue-cli"
      echo "  \`\`\`"
      echo "  > **Signing status:** ${SIGN_NOTE}"
      echo ""
      echo "#### Windows 11 (\`x64\` & \`arm64\`, WinUI 3 / Fluent 2)"
      echo "- **Installer (Velopack auto-updating)**: \`ForgeCue-win-x64-Setup.exe\`, \`ForgeCue-win-arm64-Setup.exe\`"
      echo "- **Portable**: \`ForgeCue-win-x64-Portable.zip\`, \`ForgeCue-win-arm64-Portable.zip\`"
      echo "- **Scoop**: \`scoop bucket add forgecue https://github.com/KaranocaVe/scoop-forgecue && scoop install forgecue/forgecue\`"
      echo "- **WinGet**: \`winget install KaranocaVe.ForgeCue\` / \`winget install KaranocaVe.ForgeCue.CLI\` (subject to \`microsoft/winget-pkgs\` review)"
      echo "  > **Signing status:** Windows executables are currently **unsigned** (no Authenticode certificate). If Windows Defender SmartScreen prompts on first launch, choose *More info → Run anyway*."
      echo ""
      echo "#### Linux (GNOME 48 GTK 4 / Libadwaita 1.7+, KDE Plasma 6 Qt 6 / Kirigami 6, & CLI)"
      echo "- **Official Signed APT & RPM/DNF Repositories**: [https://karanocave.github.io/forgecue/](https://karanocave.github.io/forgecue/) (Ed25519 GPG key fingerprint \`7C88 E682 2FC4 5B63 E2BF C2DC C08B E346 D70B 9BF4\`)"
      echo "- **Direct Packages**: \`.deb\` (Debian 13+ / Ubuntu 26.04+ GUI, Ubuntu 24.04+ CLI) and \`.rpm\` (Fedora 44+)"
      echo "- **Self-Updating Velopack AppImages**: \`ForgeCueGnome-linux-gnome-x64.AppImage\`, \`ForgeCueKde-linux-kde-x64.AppImage\`"
      echo "- **Nix Flake**: \`nix run github:KaranocaVe/forgecue#forgecue-cli\` (\`#forgecue-gnome\`, \`#forgecue-kde\`)"
      echo "- **Portable Archives**: \`forgecue-${TAG}-*.tar.gz\`, \`forgecue-gnome-${VER}-linux-x86_64.tar.gz\`, \`forgecue-kde-${VER}-linux-x86_64.tar.gz\`"
      echo ""
      echo "#### Verification"
      echo "- Checksums in \`SHA256SUMS.txt\`, unified Cargo dependency inventory in \`cargo-metadata-sbom.json\`, and GitHub build provenance attestation attached."
    }

    if [[ -n "${GITHUB_OUTPUT:-}" ]]; then
      {
        echo "body<<EOF"
        render_body
        echo "EOF"
      } >> "$GITHUB_OUTPUT"
    else
      render_body
    fi

# Commit and push assembled GitHub Pages site to the gh-pages branch
[group('release')]
[private]
release-publish-gh-pages tag site_dir="site-out" existing_dir="existing-pages":
    #!/usr/bin/env bash
    set -euo pipefail
    cd "{{existing_dir}}"
    git config user.name "github-actions[bot]"
    git config user.email "41898282+github-actions[bot]@users.noreply.github.com"
    find . -mindepth 1 -maxdepth 1 ! -name '.git' -exec rm -rf {} +
    cp -a "../{{site_dir}}/." .
    git add -A
    if git diff --cached --quiet; then
      echo "No changes to gh-pages."
      exit 0
    fi
    git commit -m "chore(pages): publish ForgeCue {{tag}} (appcast, APT, RPM)"
    if [[ -n "${GH_TOKEN:-}" && -n "${GITHUB_REPOSITORY:-}" ]]; then
      git push "https://x-access-token:${GH_TOKEN}@github.com/${GITHUB_REPOSITORY}.git" HEAD:gh-pages
    else
      git push origin gh-pages
    fi

# Poll live GitHub Pages and verify Sparkle appcast, keyring, and GPG-signed APT/RPM metadata
[group('release')]
release-verify-pages tag base_url="https://karanocave.github.io/forgecue" timeout_seconds="240":
    #!/usr/bin/env bash
    set -euo pipefail
    ROOT_DIR="{{justfile_directory()}}"
    VER="{{tag}}"
    VER="${VER#v}"
    BASE_URL="{{base_url}}"
    BASE_URL="${BASE_URL%/}"
    TIMEOUT="{{timeout_seconds}}"
    KEYRING_ASC="$ROOT_DIR/packaging/keys/forgecue-archive-keyring.asc"

    die() { echo "error: $*" >&2; exit 1; }
    command -v curl >/dev/null 2>&1 || die "curl is required"
    command -v gpg >/dev/null 2>&1 || die "gpg is required"
    command -v python3 >/dev/null 2>&1 || die "python3 is required"
    [[ -f "$KEYRING_ASC" ]] || die "archive keyring missing: $KEYRING_ASC"

    WORK_DIR="$(mktemp -d "${TMPDIR:-/tmp}/forgecue-verify-pages.XXXXXX")"
    trap 'rm -rf "$WORK_DIR"' EXIT

    # Wait for GitHub Pages deployment to serve the new release version in appcast.xml
    DEADLINE=$(( $(date +%s) + TIMEOUT ))
    READY=0
    while (( $(date +%s) <= DEADLINE )); do
      STAMP="$(date +%s)"
      if curl -fsSL -H "Cache-Control: no-cache" "${BASE_URL}/macos/appcast.xml?t=${STAMP}" -o "$WORK_DIR/appcast.xml" 2>/dev/null; then
        if grep -Fq "<sparkle:shortVersionString>${VER}</sparkle:shortVersionString>" "$WORK_DIR/appcast.xml"; then
          READY=1
          break
        fi
      fi
      echo "==> Waiting for GitHub Pages to serve v${VER}..."
      sleep 10
    done
    [[ "$READY" == "1" ]] || die "timed out after ${TIMEOUT}s waiting for ${BASE_URL}/macos/appcast.xml to publish v${VER}"

    # 1. Verify Sparkle 2 appcast XML structure, DMG enclosure URL, length, and Ed25519 signature
    python3 - "$WORK_DIR/appcast.xml" "$VER" <<'PY'
    import sys, xml.etree.ElementTree as ET
    appcast_path, ver = sys.argv[1], sys.argv[2]
    ns = {"sparkle": "http://www.andymatuschak.org/xml-namespaces/sparkle"}
    root = ET.parse(appcast_path).getroot()
    items = root.findall("./channel/item")
    matched = None
    for item in items:
        sv = item.findtext("sparkle:shortVersionString", default="", namespaces=ns)
        if sv == ver:
            matched = item
            break
    if matched is None:
        raise SystemExit(f"error: appcast.xml missing item for version {ver}")
    enc = matched.find("enclosure")
    if enc is None:
        raise SystemExit(f"error: appcast.xml item {ver} missing <enclosure>")
    url = enc.attrib.get("url", "")
    sig = enc.attrib.get("{" + ns["sparkle"] + "}edSignature", "")
    length = int(enc.attrib.get("length", "0") or "0")
    expected_dmg = f"ForgeCue-{ver}-macos.dmg"
    if expected_dmg not in url:
        raise SystemExit(f"error: appcast enclosure URL {url!r} does not reference {expected_dmg!r}")
    if len(sig) < 40:
        raise SystemExit(f"error: appcast enclosure missing valid sparkle:edSignature")
    if length <= 0:
        raise SystemExit(f"error: appcast enclosure length must be > 0, got {length}")
    print(f"==> Verified Sparkle appcast.xml (v{ver}, {length} bytes, Ed25519 signature present)")
    PY

    # 2. Verify landing page serves the current version
    curl -fsSL -H "Cache-Control: no-cache" "${BASE_URL}/index.html?t=$(date +%s)" -o "$WORK_DIR/index.html"
    grep -Fq "v${VER}" "$WORK_DIR/index.html" || die "index.html does not mention v${VER}"
    echo "==> Verified live Pages landing page mentions v${VER}"

    # 3. Verify live public GPG keyring matches bundled repository key
    curl -fsSL "${BASE_URL}/forgecue-archive-keyring.asc" -o "$WORK_DIR/live-keyring.asc"
    EXPECTED_FPR="$(gpg --show-keys --with-colons "$KEYRING_ASC" | awk -F: '$1 == "fpr" { print $10; exit }')"
    LIVE_FPR="$(gpg --show-keys --with-colons "$WORK_DIR/live-keyring.asc" | awk -F: '$1 == "fpr" { print $10; exit }')"
    [[ -n "$EXPECTED_FPR" && "$EXPECTED_FPR" == "$LIVE_FPR" ]] || die "live GPG keyring fingerprint ($LIVE_FPR) != bundled ($EXPECTED_FPR)"
    gpg --dearmor --yes --output "$WORK_DIR/verify.gpg" "$WORK_DIR/live-keyring.asc"
    echo "==> Verified live GPG keyring fingerprint ($LIVE_FPR)"

    verify_sig() {
      if command -v gpgv >/dev/null 2>&1; then
        gpgv --keyring "$WORK_DIR/verify.gpg" "$@"
      else
        gpg --batch --no-default-keyring --keyring "$WORK_DIR/verify.gpg" --verify "$@"
      fi
    }

    # 4. Verify live APT repository signatures & published packages for amd64 and arm64
    curl -fsSL "${BASE_URL}/apt/dists/stable/Release" -o "$WORK_DIR/apt-Release"
    curl -fsSL "${BASE_URL}/apt/dists/stable/Release.gpg" -o "$WORK_DIR/apt-Release.gpg"
    curl -fsSL "${BASE_URL}/apt/dists/stable/InRelease" -o "$WORK_DIR/apt-InRelease"
    verify_sig "$WORK_DIR/apt-Release.gpg" "$WORK_DIR/apt-Release"
    verify_sig "$WORK_DIR/apt-InRelease"
    for arch in amd64 arm64; do
      curl -fsSL "${BASE_URL}/apt/dists/stable/main/binary-${arch}/Packages.gz" -o "$WORK_DIR/apt-Packages-${arch}.gz"
      gzip -dc "$WORK_DIR/apt-Packages-${arch}.gz" > "$WORK_DIR/apt-Packages-${arch}"
      grep -Eq "^Version: ${VER}$" "$WORK_DIR/apt-Packages-${arch}" \
        || die "live APT binary-${arch}/Packages.gz missing Version: ${VER}"
    done
    echo "==> Verified live APT repository signatures (Release.gpg, InRelease) and v${VER} packages (amd64, arm64)"

    # 5. Verify live RPM repository signatures for x86_64 and aarch64
    for arch in x86_64 aarch64; do
      curl -fsSL "${BASE_URL}/rpm/${arch}/repodata/repomd.xml" -o "$WORK_DIR/rpm-${arch}-repomd.xml"
      curl -fsSL "${BASE_URL}/rpm/${arch}/repodata/repomd.xml.asc" -o "$WORK_DIR/rpm-${arch}-repomd.xml.asc"
      verify_sig "$WORK_DIR/rpm-${arch}-repomd.xml.asc" "$WORK_DIR/rpm-${arch}-repomd.xml"
    done
    echo "==> Verified live RPM repository signatures (x86_64, aarch64)"
    echo "==> Post-release live GitHub Pages smoke verification PASSED for v${VER}"

# Sync both Cargo.lock files and versioned README download URLs onto an open Release Please PR branch
[group('release')]
[private]
release-sync-lockfiles:
    #!/usr/bin/env bash
    set -euo pipefail
    PR_BRANCH="$(python3 -c 'import json, os; print(json.loads(os.environ.get("PR_JSON", "{}")).get("headBranchName", ""))')"
    if [[ -z "$PR_BRANCH" ]]; then
      echo "No Release Please PR branch found; skipping release PR sync."
      exit 0
    fi
    echo "Checking out Release Please PR branch: $PR_BRANCH"
    rm -rf pr-repo
    git clone --depth=1 --branch "$PR_BRANCH" "https://x-access-token:${GH_TOKEN}@github.com/${GITHUB_REPOSITORY}.git" pr-repo
    cd pr-repo
    cargo update --workspace
    python3 - <<'PY'
    import json, pathlib, re

    ver = json.loads(pathlib.Path(".release-please-manifest.json").read_text(encoding="utf-8"))["."]
    patterns = [
        (r"ForgeCue-\d+\.\d+\.\d+-macos\.dmg", f"ForgeCue-{ver}-macos.dmg"),
        (r"forgecue-(gnome|kde)_\d+\.\d+\.\d+_amd64\.deb", rf"forgecue-\1_{ver}_amd64.deb"),
        (r"forgecue-(gnome|kde)-\d+\.\d+\.\d+-1\.fc44\.x86_64\.rpm", rf"forgecue-\1-{ver}-1.fc44.x86_64.rpm"),
        (r"forgecue-(gnome|kde)-\d+\.\d+\.\d+-linux-x86_64\.tar\.gz", rf"forgecue-\1-{ver}-linux-x86_64.tar.gz"),
    ]
    for name in ("README.md", "README.zh-CN.md"):
        p = pathlib.Path(name)
        text = p.read_text(encoding="utf-8")
        updated = text
        for pat, repl in patterns:
            updated = re.sub(pat, repl, updated)
        if updated != text:
            p.write_text(updated, encoding="utf-8")
            print(f"Updated versioned download links in {name} -> {ver}")
    PY
    if git diff --quiet Cargo.lock README.md README.zh-CN.md; then
      echo "Cargo.lock and README download links are already in sync."
      exit 0
    fi
    git config user.name "github-actions[bot]"
    git config user.email "41898282+github-actions[bot]@users.noreply.github.com"
    git add Cargo.lock README.md README.zh-CN.md
    git commit -m "chore(release): sync Cargo.lock and README download URLs"
    git push origin "$PR_BRANCH"

# Publish generated AUR PKGBUILD/.SRCINFO packages (requires AUR_SSH_PRIVATE_KEY)
[group('release')]
[private]
release-publish-aur tag aur_dir="generated-manifests/aur":
    #!/usr/bin/env bash
    set -euo pipefail
    umask 077
    mkdir -p ~/.ssh
    printf '%s\n' "$AUR_SSH_PRIVATE_KEY" > ~/.ssh/aur_ed25519
    ssh-keyscan -H aur.archlinux.org >> ~/.ssh/known_hosts
    export GIT_SSH_COMMAND="ssh -i $HOME/.ssh/aur_ed25519 -o StrictHostKeyChecking=yes"
    for pkg in forgecue-cli-bin forgecue-gnome-bin forgecue-kde-bin; do
      rm -rf "/tmp/aur-${pkg}"
      git clone "ssh://aur@aur.archlinux.org/${pkg}.git" "/tmp/aur-${pkg}"
      cp "{{aur_dir}}/${pkg}/PKGBUILD" "{{aur_dir}}/${pkg}/.SRCINFO" "/tmp/aur-${pkg}/"
      (
        cd "/tmp/aur-${pkg}"
        git config user.name "ForgeCue Release Bot"
        git config user.email "forgecue-packages@users.noreply.github.com"
        git add PKGBUILD .SRCINFO
        if ! git diff --cached --quiet; then
          git commit -m "Update ${pkg} to {{tag}}"
          git push origin master
        fi
      )
    done

# Submit WinGet update PRs via SHA-256 verified Komac (requires GITHUB_TOKEN / WINGET_PR_TOKEN)
[group('release')]
[private]
release-submit-winget tag:
    #!/usr/bin/env bash
    set -euo pipefail
    VER="{{tag}}"
    VER="${VER#v}"
    BASE="https://github.com/KaranocaVe/forgecue/releases/download/{{tag}}"
    KOMAC_TAG="v2.17.2"
    KOMAC_ARCHIVE="komac-2.17.2-x86_64-unknown-linux-gnu.tar.gz"
    KOMAC_SHA256="b03b020eec98acfb0b53e284a6e21815b884be33de6785b97e7a120f0e748966"
    WORK_DIR="$(mktemp -d "${TMPDIR:-/tmp}/forgecue-komac.XXXXXX")"
    trap 'rm -rf "$WORK_DIR"' EXIT
    curl -fsSL "https://github.com/russellbanks/Komac/releases/download/${KOMAC_TAG}/${KOMAC_ARCHIVE}" \
      -o "$WORK_DIR/$KOMAC_ARCHIVE"
    echo "${KOMAC_SHA256}  $WORK_DIR/$KOMAC_ARCHIVE" | sha256sum -c -
    tar -xzf "$WORK_DIR/$KOMAC_ARCHIVE" -C "$WORK_DIR"
    KOMAC_BIN="$(find "$WORK_DIR" -type f -name komac | head -n 1)"
    chmod +x "$KOMAC_BIN"
    "$KOMAC_BIN" update KaranocaVe.ForgeCue \
      --version "$VER" \
      --urls "${BASE}/ForgeCue-win-x64-Setup.exe" "${BASE}/ForgeCue-win-arm64-Setup.exe" \
      --submit
    "$KOMAC_BIN" update KaranocaVe.ForgeCue.CLI \
      --version "$VER" \
      --urls "${BASE}/forgecue-{{tag}}-x86_64-pc-windows-msvc.zip" "${BASE}/forgecue-{{tag}}-aarch64-pc-windows-msvc.zip" \
      --submit
