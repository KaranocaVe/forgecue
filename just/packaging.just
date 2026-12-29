# Multi-Channel Packaging (.deb, .rpm, Velopack AppImages, WinGet, Scoop, AUR, Flatpak)

# Build Debian/Ubuntu .deb package (package: cli|gnome|kde, arch: amd64|arm64)
[group('packaging')]
package-deb package version arch input output:
    #!/usr/bin/env bash
    set -euo pipefail

    ROOT_DIR="{{justfile_directory()}}"
    PACKAGE="{{package}}"
    VERSION="{{version}}"
    ARCH="{{arch}}"
    INPUT="{{input}}"
    OUTPUT="{{output}}"

    die() { echo "error: $*" >&2; exit 1; }

    [[ -e "$INPUT" ]] || die "input path does not exist: $INPUT"
    case "$PACKAGE" in
      cli|gnome|kde) ;;
      *) die "invalid package '$PACKAGE' (expected cli, gnome, or kde)" ;;
    esac
    case "$ARCH" in
      amd64|arm64) ;;
      *) die "invalid arch '$ARCH' (expected amd64 or arm64)" ;;
    esac
    command -v dpkg-deb >/dev/null 2>&1 || die "dpkg-deb is required to build .deb packages"

    UPSTREAM_VER="${VERSION#v}"
    DEB_VER="${UPSTREAM_VER//-/\~}"
    PKG_NAME="forgecue-${PACKAGE}"

    WORK_DIR="$(mktemp -d "${TMPDIR:-/tmp}/forgecue-deb.XXXXXX")"
    trap 'rm -rf "$WORK_DIR"' EXIT

    STAGE="$WORK_DIR/pkg"
    mkdir -p "$STAGE/DEBIAN" "$OUTPUT"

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

    install_file() {
      local mode="$1" src="$2" dst="$3"
      mkdir -p "$(dirname "$dst")"
      install -m "$mode" "$src" "$dst"
    }

    write_copyright() {
      local doc_dir="$STAGE/usr/share/doc/${PKG_NAME}"
      mkdir -p "$doc_dir"
      cat > "$doc_dir/copyright" <<'EOF'
    Format: https://www.debian.org/doc/packaging-manuals/copyright-format/1.0/
    Upstream-Name: ForgeCue
    Upstream-Contact: ForgeCue Contributors <https://github.com/KaranocaVe/forgecue/issues>
    Source: https://github.com/KaranocaVe/forgecue

    Files: *
    Copyright: 2026 ForgeCue Contributors
    License: MIT

    License: MIT
     Permission is hereby granted, free of charge, to any person obtaining a copy
     of this software and associated documentation files (the "Software"), to deal
     in the Software without restriction, including without limitation the rights
     to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
     copies of the Software, and to permit persons to whom the Software is
     furnished to do so, subject to the following conditions:
     .
     The above copyright notice and this permission notice shall be included in all
     copies or substantial portions of the Software.
     .
     THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
     IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
     FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
     AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
     LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
     OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
     SOFTWARE.
    EOF
      chmod 0644 "$doc_dir/copyright"

      local notices_src=""
      notices_src="$(find_first_file \
        "$INPUT/THIRD_PARTY_NOTICES.md" \
        "$INPUT/usr/share/doc/${PKG_NAME}/THIRD_PARTY_NOTICES.md" \
        "$ROOT_DIR/THIRD_PARTY_NOTICES.md" || true)"
      if [[ -n "$notices_src" ]]; then
        install_file 0644 "$notices_src" "$doc_dir/THIRD_PARTY_NOTICES.md"
      fi
    }

    merge_depends() {
      awk -F',' '
        {
          for (i = 1; i <= NF; i++) {
            dep = $i
            gsub(/^[[:space:]]+|[[:space:]]+$/, "", dep)
            if (dep == "") continue
            if (!(dep in seen)) {
              seen[dep] = 1
              out[++n] = dep
            }
          }
        }
        END {
          for (i = 1; i <= n; i++) {
            printf "%s%s", (i > 1 ? ", " : ""), out[i]
          }
        }
      ' <<< "$*"
    }

    ELF_TARGETS=()
    SHLIB_DIRS=()
    EXPLICIT_DEPENDS=""
    RECOMMENDS=""
    SECTION="utils"
    DESCRIPTION=""

    case "$PACKAGE" in
      cli)
        if [[ -f "$INPUT" ]]; then
          BIN_SRC="$INPUT"
        else
          BIN_SRC="$(find_first_file \
            "$INPUT/usr/bin/forgecue" \
            "$INPUT/bin/forgecue" \
            "$INPUT/forgecue" || true)"
        fi
        [[ -n "$BIN_SRC" ]] || die "could not locate 'forgecue' binary in $INPUT"

        install_file 0755 "$BIN_SRC" "$STAGE/usr/bin/forgecue"
        ELF_TARGETS+=("$STAGE/usr/bin/forgecue")

        BASH_COMP="$(find_first_file \
          "$INPUT/usr/share/bash-completion/completions/forgecue" \
          "$INPUT/share/bash-completion/completions/forgecue" \
          "$INPUT/completions/forgecue.bash" || true)"
        ZSH_COMP="$(find_first_file \
          "$INPUT/usr/share/zsh/vendor-completions/_forgecue" \
          "$INPUT/usr/share/zsh/site-functions/_forgecue" \
          "$INPUT/share/zsh/vendor-completions/_forgecue" \
          "$INPUT/completions/_forgecue" || true)"
        FISH_COMP="$(find_first_file \
          "$INPUT/usr/share/fish/vendor_completions.d/forgecue.fish" \
          "$INPUT/share/fish/vendor_completions.d/forgecue.fish" \
          "$INPUT/completions/forgecue.fish" || true)"

        if [[ -n "$BASH_COMP" ]]; then
          install_file 0644 "$BASH_COMP" "$STAGE/usr/share/bash-completion/completions/forgecue"
        elif "$STAGE/usr/bin/forgecue" completions bash > "$WORK_DIR/forgecue.bash" 2>/dev/null; then
          install_file 0644 "$WORK_DIR/forgecue.bash" "$STAGE/usr/share/bash-completion/completions/forgecue"
        else
          echo "warn: skipping bash completion generation (binary not executable on build host)" >&2
        fi

        if [[ -n "$ZSH_COMP" ]]; then
          install_file 0644 "$ZSH_COMP" "$STAGE/usr/share/zsh/vendor-completions/_forgecue"
        elif "$STAGE/usr/bin/forgecue" completions zsh > "$WORK_DIR/_forgecue" 2>/dev/null; then
          install_file 0644 "$WORK_DIR/_forgecue" "$STAGE/usr/share/zsh/vendor-completions/_forgecue"
        else
          echo "warn: skipping zsh completion generation (binary not executable on build host)" >&2
        fi

        if [[ -n "$FISH_COMP" ]]; then
          install_file 0644 "$FISH_COMP" "$STAGE/usr/share/fish/vendor_completions.d/forgecue.fish"
        elif "$STAGE/usr/bin/forgecue" completions fish > "$WORK_DIR/forgecue.fish" 2>/dev/null; then
          install_file 0644 "$WORK_DIR/forgecue.fish" "$STAGE/usr/share/fish/vendor_completions.d/forgecue.fish"
        else
          echo "warn: skipping fish completion generation (binary not executable on build host)" >&2
        fi

        SECTION="devel"
        EXPLICIT_DEPENDS="ca-certificates"
        RECOMMENDS=""
        DESCRIPTION="Unified multi-source developer notification CLI
     ForgeCue CLI aggregates pull request reviews, CI failures, issue mentions,
     observability alerts, push relays, and Atom/RSS feeds across 15+ sources
     into a fast scriptable command-line client with JSON output."
        ;;

      gnome)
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
        ICON_SRC="$(find_first_file \
          "$INPUT/usr/share/icons/hicolor/scalable/apps/io.forgecue.Gnome.svg" \
          "$INPUT/share/icons/hicolor/scalable/apps/io.forgecue.Gnome.svg" \
          "$ROOT_DIR/apps/linux-gnome/data/icons/hicolor/scalable/apps/io.forgecue.Gnome.svg" || true)"

        [[ -n "$DESKTOP_SRC" ]] || die "missing io.forgecue.Gnome.desktop"
        [[ -n "$METAINFO_SRC" ]] || die "missing io.forgecue.Gnome.metainfo.xml"
        [[ -n "$ICON_SRC" ]] || die "missing io.forgecue.Gnome.svg"

        install_file 0755 "$BIN_SRC" "$STAGE/usr/bin/forgecue-gnome"
        install_file 0644 "$DESKTOP_SRC" "$STAGE/usr/share/applications/io.forgecue.Gnome.desktop"
        install_file 0644 "$METAINFO_SRC" "$STAGE/usr/share/metainfo/io.forgecue.Gnome.metainfo.xml"
        install_file 0644 "$ICON_SRC" "$STAGE/usr/share/icons/hicolor/scalable/apps/io.forgecue.Gnome.svg"

        if [[ -d "$INPUT/usr/share/locale" ]]; then
          mkdir -p "$STAGE/usr/share/locale"
          cp -a "$INPUT/usr/share/locale/." "$STAGE/usr/share/locale/"
        elif [[ -d "$INPUT/share/locale" ]]; then
          mkdir -p "$STAGE/usr/share/locale"
          cp -a "$INPUT/share/locale/." "$STAGE/usr/share/locale/"
        else
          while IFS= read -r lang; do
            lang="${lang%%#*}"
            lang="$(printf '%s' "$lang" | tr -d '[:space:]')"
            [[ -z "$lang" ]] && continue
            mkdir -p "$STAGE/usr/share/locale/$lang/LC_MESSAGES"
            msgfmt --check -o "$STAGE/usr/share/locale/$lang/LC_MESSAGES/forgecue-gnome.mo" \
              "$ROOT_DIR/apps/linux-gnome/po/$lang.po"
          done < "$ROOT_DIR/apps/linux-gnome/po/LINGUAS"
        fi

        ELF_TARGETS+=("$STAGE/usr/bin/forgecue-gnome")
        SECTION="gnome"
        EXPLICIT_DEPENDS="ca-certificates, libadwaita-1-0 (>= 1.7), libgtk-4-1 (>= 4.16), adwaita-icon-theme, gsettings-desktop-schemas, hicolor-icon-theme"
        RECOMMENDS="gnome-keyring | libsecret-1-0, xdg-utils"
        DESCRIPTION="Native GNOME developer notification inbox (GTK 4 + Libadwaita)
     ForgeCue brings pull request reviews, CI failures, issue mentions, Sentry
     alerts, Gotify push messages, and Atom/RSS feeds together into a native
     adaptive GNOME desktop inbox built with GTK 4 and Libadwaita."
        ;;

      kde)
        BIN_SRC="$(find_first_file \
          "$INPUT/usr/bin/forgecue-kde" \
          "$INPUT/bin/forgecue-kde" \
          "$INPUT/forgecue-kde" || true)"
        CABI_SRC="$(find_first_file \
          "$INPUT/usr/lib/forgecue-kde/libforgecue_cabi.so" \
          "$INPUT/usr/lib/libforgecue_cabi.so" \
          "$INPUT/usr/lib64/libforgecue_cabi.so" \
          "$INPUT/lib/libforgecue_cabi.so" \
          "$INPUT/lib64/libforgecue_cabi.so" \
          "$ROOT_DIR/target/release/libforgecue_cabi.so" || true)"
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
        ICON_SRC="$(find_first_file \
          "$INPUT/usr/share/icons/hicolor/scalable/apps/org.forgecue.kde.svg" \
          "$INPUT/share/icons/hicolor/scalable/apps/org.forgecue.kde.svg" \
          "$ROOT_DIR/apps/linux-kde/data/icons/hicolor/scalable/apps/org.forgecue.kde.svg" || true)"

        [[ -n "$BIN_SRC" ]] || die "could not locate 'forgecue-kde' binary in $INPUT"
        [[ -n "$CABI_SRC" ]] || die "could not locate 'libforgecue_cabi.so' in $INPUT"
        [[ -n "$DESKTOP_SRC" ]] || die "missing org.forgecue.kde.desktop"
        [[ -n "$METAINFO_SRC" ]] || die "missing org.forgecue.kde.metainfo.xml"
        [[ -n "$NOTIFYRC_SRC" ]] || die "missing forgecue.notifyrc"
        [[ -n "$ICON_SRC" ]] || die "missing org.forgecue.kde.svg"

        install_file 0755 "$BIN_SRC" "$STAGE/usr/bin/forgecue-kde"

        if command -v patchelf >/dev/null 2>&1; then
          install_file 0644 "$CABI_SRC" "$STAGE/usr/lib/forgecue-kde/libforgecue_cabi.so"
          patchelf --set-rpath '$ORIGIN/../lib/forgecue-kde' "$STAGE/usr/bin/forgecue-kde"
          ELF_TARGETS+=("$STAGE/usr/bin/forgecue-kde" "$STAGE/usr/lib/forgecue-kde/libforgecue_cabi.so")
          SHLIB_DIRS+=("$STAGE/usr/lib/forgecue-kde" "$STAGE/usr/lib")
        else
          install_file 0644 "$CABI_SRC" "$STAGE/usr/lib/libforgecue_cabi.so"
          ELF_TARGETS+=("$STAGE/usr/bin/forgecue-kde" "$STAGE/usr/lib/libforgecue_cabi.so")
          SHLIB_DIRS+=("$STAGE/usr/lib")
        fi

        install_file 0644 "$DESKTOP_SRC" "$STAGE/usr/share/applications/org.forgecue.kde.desktop"
        install_file 0644 "$METAINFO_SRC" "$STAGE/usr/share/metainfo/org.forgecue.kde.metainfo.xml"
        install_file 0644 "$NOTIFYRC_SRC" "$STAGE/usr/share/knotifications6/forgecue.notifyrc"
        install_file 0644 "$ICON_SRC" "$STAGE/usr/share/icons/hicolor/scalable/apps/org.forgecue.kde.svg"

        if [[ -d "$INPUT/usr/share/locale" ]]; then
          mkdir -p "$STAGE/usr/share/locale"
          cp -a "$INPUT/usr/share/locale/." "$STAGE/usr/share/locale/"
        elif [[ -d "$INPUT/share/locale" ]]; then
          mkdir -p "$STAGE/usr/share/locale"
          cp -a "$INPUT/share/locale/." "$STAGE/usr/share/locale/"
        else
          for po_file in "$ROOT_DIR"/apps/linux-kde/po/*/forgecue-kde.po; do
            [[ -f "$po_file" ]] || continue
            lang="$(basename "$(dirname "$po_file")")"
            mkdir -p "$STAGE/usr/share/locale/$lang/LC_MESSAGES"
            msgfmt --check -o "$STAGE/usr/share/locale/$lang/LC_MESSAGES/forgecue-kde.mo" "$po_file"
          done
        fi

        SECTION="kde"
        EXPLICIT_DEPENDS="ca-certificates, libxcb-cursor0, qt6-svg-plugins, qml6-module-org-kde-kirigami, qml6-module-org-kde-kirigamiaddons-components, qml6-module-org-kde-kirigamiaddons-formcard, qml6-module-org-kde-kirigamiaddons-settings, qml6-module-org-kde-kirigamiaddons-delegates, qml6-module-org-kde-desktop, qml6-module-org-kde-breeze, qml6-module-qtquick-controls, qml6-module-qtquick-dialogs, qml6-module-qtquick-layouts, qml6-module-qtquick-templates, qml6-module-qtquick-window, kf6-breeze-icon-theme | breeze-icon-theme, hicolor-icon-theme"
        RECOMMENDS="kde-style-breeze, kwalletmanager | gnome-keyring, xdg-utils"
        DESCRIPTION="Native KDE Plasma 6 developer notification hub (Qt 6 + Kirigami 6)
     ForgeCue brings pull request reviews, CI failures, issue mentions, Sentry
     alerts, Gotify push messages, and Atom/RSS feeds together into a native
     KDE Plasma 6 desktop inbox built with Qt 6, Kirigami 6, and Breeze."
        ;;
    esac

    write_copyright

    SHLIBS_DEPENDS=""
    if command -v dpkg-shlibdeps >/dev/null 2>&1; then
      SHLIB_WORK="$WORK_DIR/shlib-work"
      mkdir -p "$SHLIB_WORK/debian"
      cat > "$SHLIB_WORK/debian/control" <<EOF
    Source: ${PKG_NAME}
    Maintainer: ForgeCue Contributors <forgecue-packages@users.noreply.github.com>

    Package: ${PKG_NAME}
    Architecture: ${ARCH}
    Description: ${PKG_NAME}
    EOF

      SHLIB_ARGS=(--ignore-missing-info -O)
      for d in "${SHLIB_DIRS[@]}"; do
        [[ -d "$d" ]] && SHLIB_ARGS+=("-l${d}")
      done

      echo "==> Computing ELF shared-library dependencies via dpkg-shlibdeps..."
      if SHLIB_OUT="$(cd "$SHLIB_WORK" && dpkg-shlibdeps "${SHLIB_ARGS[@]}" "${ELF_TARGETS[@]}")"; then
        SHLIBS_DEPENDS="$(sed -n 's/^shlibs:Depends=//p' <<< "$SHLIB_OUT")"
      else
        echo "warn: dpkg-shlibdeps failed (cross-arch or missing system libs); falling back to explicit Depends" >&2
      fi
    else
      echo "warn: dpkg-shlibdeps not found; using explicit fallback runtime Depends" >&2
      if [[ "$PACKAGE" == "cli" ]]; then
        SHLIBS_DEPENDS="libc6, libgcc-s1"
      fi
    fi

    COMBINED_DEPENDS="$(merge_depends "${SHLIBS_DEPENDS},${EXPLICIT_DEPENDS}")"
    INSTALLED_SIZE="$(du -sk --exclude=DEBIAN "$STAGE" 2>/dev/null | awk '{print $1}' || du -sk "$STAGE" | awk '{print $1}')"

    {
      printf 'Package: %s\n' "$PKG_NAME"
      printf 'Version: %s\n' "$DEB_VER"
      printf 'Section: %s\n' "$SECTION"
      printf 'Priority: optional\n'
      printf 'Architecture: %s\n' "$ARCH"
      printf 'Installed-Size: %s\n' "$INSTALLED_SIZE"
      [[ -n "$COMBINED_DEPENDS" ]] && printf 'Depends: %s\n' "$COMBINED_DEPENDS"
      [[ -n "$RECOMMENDS" ]] && printf 'Recommends: %s\n' "$RECOMMENDS"
      printf 'Maintainer: ForgeCue Contributors <forgecue-packages@users.noreply.github.com>\n'
      printf 'Homepage: https://github.com/KaranocaVe/forgecue\n'
      printf 'Description: %s\n' "$DESCRIPTION"
    } > "$STAGE/DEBIAN/control"

    chmod 0755 "$STAGE/DEBIAN"
    chmod 0644 "$STAGE/DEBIAN/control"

    OUT_DEB="${OUTPUT}/${PKG_NAME}_${DEB_VER}_${ARCH}.deb"
    echo "==> Building ${OUT_DEB}..."
    dpkg-deb --root-owner-group --build "$STAGE" "$OUT_DEB"
    echo "==> Package metadata:"
    dpkg-deb --info "$OUT_DEB"

    if command -v lintian >/dev/null 2>&1; then
      echo "==> Running lintian on ${OUT_DEB}..."
      lintian --no-tag-display-limit "$OUT_DEB" || echo "warn: lintian reported findings for ${OUT_DEB}" >&2
    fi
    echo "==> Successfully created ${OUT_DEB}"

# Build Fedora 44+ .rpm package (package: cli|gnome|kde, arch: x86_64|aarch64)
[group('packaging')]
package-rpm package version arch input output release_num="1":
    #!/usr/bin/env bash
    set -euo pipefail

    ROOT_DIR="{{justfile_directory()}}"
    PACKAGE="{{package}}"
    VERSION="{{version}}"
    ARCH="{{arch}}"
    INPUT="{{input}}"
    OUTPUT="{{output}}"
    RELEASE_NUM="{{release_num}}"

    die() { echo "error: $*" >&2; exit 1; }

    [[ -e "$INPUT" ]] || die "input path does not exist: $INPUT"
    case "$PACKAGE" in
      cli|gnome|kde) ;;
      *) die "invalid package '$PACKAGE' (expected cli, gnome, or kde)" ;;
    esac
    case "$ARCH" in
      x86_64|aarch64) ;;
      *) die "invalid arch '$ARCH' (expected x86_64 or aarch64)" ;;
    esac
    command -v rpmbuild >/dev/null 2>&1 || die "rpmbuild is required to build .rpm packages"

    UPSTREAM_VER="${VERSION#v}"
    RPM_VER="${UPSTREAM_VER//-/\~}"
    PKG_NAME="forgecue-${PACKAGE}"
    SPEC_FILE="$ROOT_DIR/packaging/rpm/${PKG_NAME}.spec"
    [[ -f "$SPEC_FILE" ]] || die "spec file not found: $SPEC_FILE"

    WORK_DIR="$(mktemp -d "${TMPDIR:-/tmp}/forgecue-rpm.XXXXXX")"
    trap 'rm -rf "$WORK_DIR"' EXIT

    RPM_TOP="$WORK_DIR/rpmbuild"
    mkdir -p "$RPM_TOP"/{BUILD,BUILDROOT,RPMS,SOURCES,SPECS,SRPMS} "$OUTPUT"

    SRC_IN="$WORK_DIR/input-unpacked"
    mkdir -p "$SRC_IN"
    if [[ -f "$INPUT" ]]; then
      case "$INPUT" in
        *.tar.gz|*.tgz|*.tar.xz|*.tar.bz2|*.tar)
          tar -xf "$INPUT" -C "$SRC_IN"
          SUBDIRS=()
          while IFS= read -r entry; do SUBDIRS+=("$entry"); done < <(find "$SRC_IN" -mindepth 1 -maxdepth 1)
          if [[ ${#SUBDIRS[@]} -eq 1 && -d "${SUBDIRS[0]}" ]]; then
            SRC_IN="${SUBDIRS[0]}"
          fi
          ;;
        *) SRC_IN="$INPUT" ;;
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
          BIN_SRC="$(find_first_file "$SRC_IN/usr/bin/forgecue" "$SRC_IN/bin/forgecue" "$SRC_IN/forgecue" || true)"
        fi
        [[ -n "$BIN_SRC" ]] || die "could not locate 'forgecue' binary in $INPUT"
        install_file 0755 "$BIN_SRC" "$STAGE/bin/forgecue"

        BASH_COMP="$(find_first_file "$SRC_IN/usr/share/bash-completion/completions/forgecue" "$SRC_IN/share/bash-completion/completions/forgecue" "$SRC_IN/completions/forgecue.bash" || true)"
        ZSH_COMP="$(find_first_file "$SRC_IN/usr/share/zsh/site-functions/_forgecue" "$SRC_IN/share/zsh/site-functions/_forgecue" "$SRC_IN/usr/share/zsh/vendor-completions/_forgecue" "$SRC_IN/completions/_forgecue" || true)"
        FISH_COMP="$(find_first_file "$SRC_IN/usr/share/fish/vendor_completions.d/forgecue.fish" "$SRC_IN/share/fish/vendor_completions.d/forgecue.fish" "$SRC_IN/completions/forgecue.fish" || true)"

        if [[ -n "$BASH_COMP" ]]; then
          install_file 0644 "$BASH_COMP" "$STAGE/share/bash-completion/completions/forgecue"
        else
          mkdir -p "$STAGE/share/bash-completion/completions"
          "$STAGE/bin/forgecue" completions bash > "$STAGE/share/bash-completion/completions/forgecue" \
            || die "failed to generate bash completion"
        fi
        if [[ -n "$ZSH_COMP" ]]; then
          install_file 0644 "$ZSH_COMP" "$STAGE/share/zsh/site-functions/_forgecue"
        else
          mkdir -p "$STAGE/share/zsh/site-functions"
          "$STAGE/bin/forgecue" completions zsh > "$STAGE/share/zsh/site-functions/_forgecue" \
            || die "failed to generate zsh completion"
        fi
        if [[ -n "$FISH_COMP" ]]; then
          install_file 0644 "$FISH_COMP" "$STAGE/share/fish/vendor_completions.d/forgecue.fish"
        else
          mkdir -p "$STAGE/share/fish/vendor_completions.d"
          "$STAGE/bin/forgecue" completions fish > "$STAGE/share/fish/vendor_completions.d/forgecue.fish" \
            || die "failed to generate fish completion"
        fi
        ;;

      gnome)
        if [[ -f "$SRC_IN" ]]; then
          BIN_SRC="$SRC_IN"
        else
          BIN_SRC="$(find_first_file "$SRC_IN/usr/bin/forgecue-gnome" "$SRC_IN/bin/forgecue-gnome" "$SRC_IN/forgecue-gnome" || true)"
        fi
        [[ -n "$BIN_SRC" ]] || die "could not locate 'forgecue-gnome' binary in $INPUT"

        DESKTOP_SRC="$(find_first_file "$SRC_IN/usr/share/applications/io.forgecue.Gnome.desktop" "$SRC_IN/share/applications/io.forgecue.Gnome.desktop" "$ROOT_DIR/apps/linux-gnome/data/io.forgecue.Gnome.desktop" || true)"
        METAINFO_SRC="$(find_first_file "$SRC_IN/usr/share/metainfo/io.forgecue.Gnome.metainfo.xml" "$SRC_IN/share/metainfo/io.forgecue.Gnome.metainfo.xml" "$ROOT_DIR/apps/linux-gnome/data/io.forgecue.Gnome.metainfo.xml" || true)"
        ICON_SRC="$(find_first_file "$SRC_IN/usr/share/icons/hicolor/scalable/apps/io.forgecue.Gnome.svg" "$SRC_IN/share/icons/hicolor/scalable/apps/io.forgecue.Gnome.svg" "$ROOT_DIR/apps/linux-gnome/data/icons/hicolor/scalable/apps/io.forgecue.Gnome.svg" || true)"

        [[ -n "$DESKTOP_SRC" ]] || die "missing io.forgecue.Gnome.desktop"
        [[ -n "$METAINFO_SRC" ]] || die "missing io.forgecue.Gnome.metainfo.xml"
        [[ -n "$ICON_SRC" ]] || die "missing io.forgecue.Gnome.svg"

        install_file 0755 "$BIN_SRC" "$STAGE/bin/forgecue-gnome"
        install_file 0644 "$DESKTOP_SRC" "$STAGE/share/applications/io.forgecue.Gnome.desktop"
        install_file 0644 "$METAINFO_SRC" "$STAGE/share/metainfo/io.forgecue.Gnome.metainfo.xml"
        install_file 0644 "$ICON_SRC" "$STAGE/share/icons/hicolor/scalable/apps/io.forgecue.Gnome.svg"
        if [[ -d "$SRC_IN/usr/share/locale" ]]; then
          mkdir -p "$STAGE/share/locale"
          cp -a "$SRC_IN/usr/share/locale/." "$STAGE/share/locale/"
        elif [[ -d "$SRC_IN/share/locale" ]]; then
          mkdir -p "$STAGE/share/locale"
          cp -a "$SRC_IN/share/locale/." "$STAGE/share/locale/"
        else
          while IFS= read -r lang; do
            lang="${lang%%#*}"
            lang="$(printf '%s' "$lang" | tr -d '[:space:]')"
            [[ -z "$lang" ]] && continue
            mkdir -p "$STAGE/share/locale/$lang/LC_MESSAGES"
            msgfmt --check -o "$STAGE/share/locale/$lang/LC_MESSAGES/forgecue-gnome.mo" \
              "$ROOT_DIR/apps/linux-gnome/po/$lang.po"
          done < "$ROOT_DIR/apps/linux-gnome/po/LINGUAS"
        fi
        ;;

      kde)
        BIN_SRC="$(find_first_file "$SRC_IN/usr/bin/forgecue-kde" "$SRC_IN/bin/forgecue-kde" "$SRC_IN/forgecue-kde" || true)"
        CABI_SRC="$(find_first_file \
          "$SRC_IN/usr/lib64/forgecue-kde/libforgecue_cabi.so" \
          "$SRC_IN/usr/lib/forgecue-kde/libforgecue_cabi.so" \
          "$SRC_IN/usr/lib64/libforgecue_cabi.so" \
          "$SRC_IN/usr/lib/libforgecue_cabi.so" \
          "$SRC_IN/lib64/libforgecue_cabi.so" \
          "$SRC_IN/lib/libforgecue_cabi.so" \
          "$ROOT_DIR/target/release/libforgecue_cabi.so" || true)"
        DESKTOP_SRC="$(find_first_file "$SRC_IN/usr/share/applications/org.forgecue.kde.desktop" "$SRC_IN/share/applications/org.forgecue.kde.desktop" "$ROOT_DIR/apps/linux-kde/data/org.forgecue.kde.desktop" || true)"
        METAINFO_SRC="$(find_first_file "$SRC_IN/usr/share/metainfo/org.forgecue.kde.metainfo.xml" "$SRC_IN/share/metainfo/org.forgecue.kde.metainfo.xml" "$ROOT_DIR/apps/linux-kde/data/org.forgecue.kde.metainfo.xml" || true)"
        NOTIFYRC_SRC="$(find_first_file "$SRC_IN/usr/share/knotifications6/forgecue.notifyrc" "$SRC_IN/share/knotifications6/forgecue.notifyrc" "$ROOT_DIR/apps/linux-kde/data/forgecue.notifyrc" || true)"
        ICON_SRC="$(find_first_file "$SRC_IN/usr/share/icons/hicolor/scalable/apps/org.forgecue.kde.svg" "$SRC_IN/share/icons/hicolor/scalable/apps/org.forgecue.kde.svg" "$ROOT_DIR/apps/linux-kde/data/icons/hicolor/scalable/apps/org.forgecue.kde.svg" || true)"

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
        if [[ -d "$SRC_IN/usr/share/locale" ]]; then
          mkdir -p "$STAGE/share/locale"
          cp -a "$SRC_IN/usr/share/locale/." "$STAGE/share/locale/"
        elif [[ -d "$SRC_IN/share/locale" ]]; then
          mkdir -p "$STAGE/share/locale"
          cp -a "$SRC_IN/share/locale/." "$STAGE/share/locale/"
        else
          for po_file in "$ROOT_DIR"/apps/linux-kde/po/*/forgecue-kde.po; do
            [[ -f "$po_file" ]] || continue
            lang="$(basename "$(dirname "$po_file")")"
            mkdir -p "$STAGE/share/locale/$lang/LC_MESSAGES"
            msgfmt --check -o "$STAGE/share/locale/$lang/LC_MESSAGES/forgecue-kde.mo" "$po_file"
          done
        fi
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
    while IFS= read -r rpm_path; do BUILT_RPMS+=("$rpm_path"); done < <(find "$RPM_TOP/RPMS" -type f -name '*.rpm' | sort)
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
        rpmlint "$OUTPUT/$base" || echo "warn: rpmlint reported findings for $OUTPUT/$base" >&2
      fi
    done

# Build self-updating Linux GNOME Velopack AppImage (debian:trixie)
[group('packaging')]
package-appimage-gnome version input output arch="x64" dry_run="0" keep_appdir="0":
    #!/usr/bin/env bash
    set -euo pipefail

    ROOT_DIR="{{justfile_directory()}}"
    VER="{{version}}"
    VER="${VER#v}"
    INPUT="{{input}}"
    OUT_DIR="{{output}}"
    ARCH="{{arch}}"
    DRY_RUN="{{dry_run}}"
    KEEP_APPDIR="{{keep_appdir}}"

    die() { echo "error: $*" >&2; exit 1; }

    [[ -e "$INPUT" ]] || die "input path does not exist: $INPUT"
    case "$ARCH" in
      x64|arm64) ;;
      *) die "invalid arch '$ARCH' (expected x64 or arm64)" ;;
    esac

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

    if [[ -f "$INPUT" ]]; then
      BIN_SRC="$INPUT"
    else
      BIN_SRC="$(find_first_file "$INPUT/usr/bin/forgecue-gnome" "$INPUT/bin/forgecue-gnome" "$INPUT/forgecue-gnome" || true)"
    fi
    [[ -n "$BIN_SRC" ]] || die "could not locate 'forgecue-gnome' binary in $INPUT"

    DESKTOP_SRC="$(find_first_file "$INPUT/usr/share/applications/io.forgecue.Gnome.desktop" "$INPUT/share/applications/io.forgecue.Gnome.desktop" "$ROOT_DIR/apps/linux-gnome/data/io.forgecue.Gnome.desktop" || true)"
    METAINFO_SRC="$(find_first_file "$INPUT/usr/share/metainfo/io.forgecue.Gnome.metainfo.xml" "$INPUT/share/metainfo/io.forgecue.Gnome.metainfo.xml" "$ROOT_DIR/apps/linux-gnome/data/io.forgecue.Gnome.metainfo.xml" || true)"
    ICON_SVG_SRC="$(find_first_file "$INPUT/usr/share/icons/hicolor/scalable/apps/io.forgecue.Gnome.svg" "$INPUT/share/icons/hicolor/scalable/apps/io.forgecue.Gnome.svg" "$ROOT_DIR/apps/linux-gnome/data/icons/hicolor/scalable/apps/io.forgecue.Gnome.svg" || true)"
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
    if [[ -d "$INPUT/usr/share/locale" ]]; then
      mkdir -p "$APPDIR/usr/share/locale"
      cp -a "$INPUT/usr/share/locale/." "$APPDIR/usr/share/locale/"
    elif [[ -d "$INPUT/share/locale" ]]; then
      mkdir -p "$APPDIR/usr/share/locale"
      cp -a "$INPUT/share/locale/." "$APPDIR/usr/share/locale/"
    else
      while IFS= read -r lang; do
        lang="${lang%%#*}"
        lang="$(printf '%s' "$lang" | tr -d '[:space:]')"
        [[ -z "$lang" ]] && continue
        mkdir -p "$APPDIR/usr/share/locale/$lang/LC_MESSAGES"
        msgfmt --check -o "$APPDIR/usr/share/locale/$lang/LC_MESSAGES/forgecue-gnome.mo" \
          "$ROOT_DIR/apps/linux-gnome/po/$lang.po"
      done < "$ROOT_DIR/apps/linux-gnome/po/LINGUAS"
    fi
    [[ -n "$LICENSE_SRC" ]] && install_file 0644 "$LICENSE_SRC" "$APPDIR/usr/share/licenses/forgecue-gnome/LICENSE"
    [[ -n "$NOTICES_SRC" ]] && install_file 0644 "$NOTICES_SRC" "$APPDIR/usr/share/licenses/forgecue-gnome/THIRD_PARTY_NOTICES.md"

    render_icon_png() {
      local svg="$1" png="$2"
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
      elif [[ -f "$ROOT_DIR/assets/logo.png" ]]; then
        cp "$ROOT_DIR/assets/logo.png" "$png"
      else
        die "unable to render PNG icon from $svg (install librsvg2-bin / rsvg-convert)"
      fi
    }

    render_icon_png "$ICON_SVG_SRC" "$APPDIR/io.forgecue.Gnome.png"
    install_file 0644 "$APPDIR/io.forgecue.Gnome.png" "$APPDIR/usr/share/icons/hicolor/256x256/apps/io.forgecue.Gnome.png"
    ln -sf "io.forgecue.Gnome.png" "$APPDIR/.DirIcon"

    is_excluded_lib() {
      case "$1" in
        linux-vdso.so*|ld-linux*.so*|libc.so*|libm.so*|libdl.so*|librt.so*|libpthread.so*|libresolv.so*|libutil.so*|libanl.so*) return 0 ;;
        libstdc++.so*|libgcc_s.so*) return 0 ;;
        libGL.so*|libGLX.so*|libGLdispatch.so*|libEGL.so*|libGLES*.so*|libOpenGL.so*|libdrm*.so*|libgbm*.so*|libvulkan*.so*) return 0 ;;
        libX11.so*|libX11-xcb.so*|libxcb.so*|libXau.so*|libXdmcp.so*|libXext.so*|libXfixes.so*|libXi.so*|libXrandr.so*|libXrender.so*|libXcursor.so*|libXdamage.so*|libXcomposite.so*|libXinerama.so*) return 0 ;;
        libwayland-client.so*|libwayland-cursor.so*|libwayland-egl.so*|libwayland-server.so*|libxkbcommon.so*) return 0 ;;
        libfontconfig.so*|libfreetype.so*|libharfbuzz.so*|libdbus-1.so*|libsystemd.so*|libudev.so*) return 0 ;;
        libasound.so*|libpipewire*.so*|libpulse*.so*|libz.so*|libexpat.so*|libuuid.so*) return 0 ;;
        libnss*.so*|libnsl.so*|libgpg-error.so*|libgmp.so*) return 0 ;;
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
        grep -Fxq -- "$current" "$seen_file" && continue
        printf '%s\n' "$current" >> "$seen_file"

        while IFS= read -r lib_path; do
          [[ -n "$lib_path" && -f "$lib_path" ]] || continue
          local base dest
          base="$(basename "$lib_path")"
          is_excluded_lib "$base" && continue
          dest="$APPDIR/usr/lib/$base"
          if [[ ! -f "$dest" ]]; then
            cp -L "$lib_path" "$dest"
            chmod 0755 "$dest"
            printf '%s\n' "$dest" >> "$queue_file"
          fi
        done < <(ldd "$current" 2>/dev/null | awk '/=> \// { print $3 }')
      done
    }

    EXTRA_ELF_TARGETS=()

    PIXBUF_LOADER_DIR=""
    for cand in \
      /usr/lib/x86_64-linux-gnu/gdk-pixbuf-2.0/2.10.0/loaders \
      /usr/lib/aarch64-linux-gnu/gdk-pixbuf-2.0/2.10.0/loaders \
      /usr/lib64/gdk-pixbuf-2.0/2.10.0/loaders \
      /usr/lib/gdk-pixbuf-2.0/2.10.0/loaders; do
      [[ -d "$cand" ]] && { PIXBUF_LOADER_DIR="$cand"; break; }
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
        [[ -n "$q" && -x "$q" ]] && { PIXBUF_QUERY="$q"; break; }
      done
      if [[ -n "$PIXBUF_QUERY" ]]; then
        "$PIXBUF_QUERY" "$APPDIR/usr/lib/gdk-pixbuf-2.0/loaders"/*.so \
          | sed "s|$APPDIR|@APPDIR@|g" \
          > "$APPDIR/usr/lib/gdk-pixbuf-2.0/loaders.cache.in"
      fi
    fi

    GIO_MOD_DIR=""
    for cand in \
      /usr/lib/x86_64-linux-gnu/gio/modules \
      /usr/lib/aarch64-linux-gnu/gio/modules \
      /usr/lib64/gio/modules \
      /usr/lib/gio/modules; do
      [[ -d "$cand" ]] && { GIO_MOD_DIR="$cand"; break; }
    done
    if [[ -n "$GIO_MOD_DIR" ]]; then
      mkdir -p "$APPDIR/usr/lib/gio/modules"
      cp -a "$GIO_MOD_DIR"/*.so "$APPDIR/usr/lib/gio/modules/" 2>/dev/null || true
      for mod_so in "$APPDIR/usr/lib/gio/modules"/*.so; do
        [[ -f "$mod_so" ]] && EXTRA_ELF_TARGETS+=("$mod_so")
      done
    fi

    if [[ -d /usr/share/glib-2.0/schemas ]]; then
      mkdir -p "$APPDIR/usr/share/glib-2.0/schemas"
      cp -a /usr/share/glib-2.0/schemas/*.xml "$APPDIR/usr/share/glib-2.0/schemas/" 2>/dev/null || true
      command -v glib-compile-schemas >/dev/null 2>&1 && glib-compile-schemas "$APPDIR/usr/share/glib-2.0/schemas"
    fi

    if [[ -d /usr/share/icons/Adwaita ]]; then
      mkdir -p "$APPDIR/usr/share/icons/Adwaita"
      cp -a /usr/share/icons/Adwaita/index.theme "$APPDIR/usr/share/icons/Adwaita/" 2>/dev/null || true
      for sub in symbolic scalable; do
        [[ -d "/usr/share/icons/Adwaita/$sub" ]] && cp -a "/usr/share/icons/Adwaita/$sub" "$APPDIR/usr/share/icons/Adwaita/"
      done
    fi

    bundle_elf_deps "$APPDIR/usr/bin/forgecue-gnome" "${EXTRA_ELF_TARGETS[@]}"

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
      printf '==> [dry-run] Would execute: vpk'; printf ' %q' "${VPK_ARGS[@]}"; printf '\n'
      exit 0
    fi

    command -v mksquashfs >/dev/null 2>&1 || die "mksquashfs (squashfs-tools) is required to build AppImages"
    command -v vpk >/dev/null 2>&1 || die "Velopack CLI 'vpk' not found in PATH"

    echo "==> Packing Velopack GNOME AppImage (channel=linux-gnome-${ARCH}, version=${VER})..."
    vpk "${VPK_ARGS[@]}"
    echo "==> Velopack GNOME AppImage output written to $OUT_DIR"

# Build self-updating Linux KDE Plasma 6 Velopack AppImage (debian:trixie)
[group('packaging')]
package-appimage-kde version input output arch="x64" dry_run="0" keep_appdir="0":
    #!/usr/bin/env bash
    set -euo pipefail

    ROOT_DIR="{{justfile_directory()}}"
    VER="{{version}}"
    VER="${VER#v}"
    INPUT="{{input}}"
    OUT_DIR="{{output}}"
    ARCH="{{arch}}"
    DRY_RUN="{{dry_run}}"
    KEEP_APPDIR="{{keep_appdir}}"

    die() { echo "error: $*" >&2; exit 1; }

    [[ -e "$INPUT" ]] || die "input path does not exist: $INPUT"
    case "$ARCH" in
      x64|arm64) ;;
      *) die "invalid arch '$ARCH' (expected x64 or arm64)" ;;
    esac

    WORK_DIR="$(mktemp -d "${TMPDIR:-/tmp}/forgecue-appimage-kde.XXXXXX")"
    trap 'rm -rf "$WORK_DIR"' EXIT

    APPDIR="$WORK_DIR/ForgeCueKde.AppDir"
    mkdir -p "$APPDIR/usr/bin" "$APPDIR/usr/lib/qt6/plugins" "$APPDIR/usr/lib/qt6/qml" "$APPDIR/usr/share" "$OUT_DIR"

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

    BIN_SRC="$(find_first_file "$INPUT/usr/bin/forgecue-kde" "$INPUT/bin/forgecue-kde" "$INPUT/forgecue-kde" || true)"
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

    DESKTOP_SRC="$(find_first_file "$INPUT/usr/share/applications/org.forgecue.kde.desktop" "$INPUT/share/applications/org.forgecue.kde.desktop" "$ROOT_DIR/apps/linux-kde/data/org.forgecue.kde.desktop" || true)"
    METAINFO_SRC="$(find_first_file "$INPUT/usr/share/metainfo/org.forgecue.kde.metainfo.xml" "$INPUT/share/metainfo/org.forgecue.kde.metainfo.xml" "$ROOT_DIR/apps/linux-kde/data/org.forgecue.kde.metainfo.xml" || true)"
    NOTIFYRC_SRC="$(find_first_file "$INPUT/usr/share/knotifications6/forgecue.notifyrc" "$INPUT/share/knotifications6/forgecue.notifyrc" "$ROOT_DIR/apps/linux-kde/data/forgecue.notifyrc" || true)"
    ICON_SVG_SRC="$(find_first_file "$INPUT/usr/share/icons/hicolor/scalable/apps/org.forgecue.kde.svg" "$INPUT/share/icons/hicolor/scalable/apps/org.forgecue.kde.svg" "$ROOT_DIR/apps/linux-kde/data/icons/hicolor/scalable/apps/org.forgecue.kde.svg" || true)"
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
    [[ -n "$VELOPACK_LIB_SRC" ]] && install_file 0755 "$VELOPACK_LIB_SRC" "$APPDIR/usr/lib/$(basename "$VELOPACK_LIB_SRC")"
    command -v patchelf >/dev/null 2>&1 && patchelf --set-rpath '$ORIGIN/../lib' "$APPDIR/usr/bin/forgecue-kde"

    install_file 0644 "$DESKTOP_SRC" "$APPDIR/org.forgecue.kde.desktop"
    install_file 0644 "$DESKTOP_SRC" "$APPDIR/usr/share/applications/org.forgecue.kde.desktop"
    install_file 0644 "$METAINFO_SRC" "$APPDIR/usr/share/metainfo/org.forgecue.kde.metainfo.xml"
    install_file 0644 "$NOTIFYRC_SRC" "$APPDIR/usr/share/knotifications6/forgecue.notifyrc"
    install_file 0644 "$ICON_SVG_SRC" "$APPDIR/usr/share/icons/hicolor/scalable/apps/org.forgecue.kde.svg"
    if [[ -d "$INPUT/usr/share/locale" ]]; then
      mkdir -p "$APPDIR/usr/share/locale"
      cp -a "$INPUT/usr/share/locale/." "$APPDIR/usr/share/locale/"
    elif [[ -d "$INPUT/share/locale" ]]; then
      mkdir -p "$APPDIR/usr/share/locale"
      cp -a "$INPUT/share/locale/." "$APPDIR/usr/share/locale/"
    else
      for po_file in "$ROOT_DIR"/apps/linux-kde/po/*/forgecue-kde.po; do
        [[ -f "$po_file" ]] || continue
        lang="$(basename "$(dirname "$po_file")")"
        mkdir -p "$APPDIR/usr/share/locale/$lang/LC_MESSAGES"
        msgfmt --check -o "$APPDIR/usr/share/locale/$lang/LC_MESSAGES/forgecue-kde.mo" "$po_file"
      done
    fi
    [[ -n "$LICENSE_SRC" ]] && install_file 0644 "$LICENSE_SRC" "$APPDIR/usr/share/licenses/forgecue-kde/LICENSE"
    [[ -n "$NOTICES_SRC" ]] && install_file 0644 "$NOTICES_SRC" "$APPDIR/usr/share/licenses/forgecue-kde/THIRD_PARTY_NOTICES.md"

    render_icon_png() {
      local svg="$1" png="$2"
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
      elif [[ -f "$ROOT_DIR/assets/logo.png" ]]; then
        cp "$ROOT_DIR/assets/logo.png" "$png"
      else
        die "unable to render PNG icon from $svg (install librsvg2-bin / rsvg-convert)"
      fi
    }

    render_icon_png "$ICON_SVG_SRC" "$APPDIR/org.forgecue.kde.png"
    install_file 0644 "$APPDIR/org.forgecue.kde.png" "$APPDIR/usr/share/icons/hicolor/256x256/apps/org.forgecue.kde.png"
    ln -sf "org.forgecue.kde.png" "$APPDIR/.DirIcon"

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
      for cand in /usr/lib/x86_64-linux-gnu/qt6/plugins /usr/lib/aarch64-linux-gnu/qt6/plugins /usr/lib64/qt6/plugins /usr/lib/qt6/plugins; do
        [[ -d "$cand" ]] && { QT6_PLUGINS_DIR="$cand"; break; }
      done
    fi
    if [[ -z "$QT6_QML_DIR" || ! -d "$QT6_QML_DIR" ]]; then
      for cand in /usr/lib/x86_64-linux-gnu/qt6/qml /usr/lib/aarch64-linux-gnu/qt6/qml /usr/lib64/qt6/qml /usr/lib/qt6/qml; do
        [[ -d "$cand" ]] && { QT6_QML_DIR="$cand"; break; }
      done
    fi

    if [[ -n "$QT6_PLUGINS_DIR" && -d "$QT6_PLUGINS_DIR" ]]; then
      for pdir in platforms styles platformthemes iconengines imageformats tls networkinformation wayland-shell-integration wayland-graphics-integration-client wayland-decoration-client kf6/kirigami; do
        if [[ -d "$QT6_PLUGINS_DIR/$pdir" ]]; then
          mkdir -p "$APPDIR/usr/lib/qt6/plugins/$(dirname "$pdir")"
          cp -a "$QT6_PLUGINS_DIR/$pdir" "$APPDIR/usr/lib/qt6/plugins/$pdir"
        fi
      done
    fi

    # Guard against iconless KDE AppImages caused by missing qt6-svg-plugins in the build host
    test -f "$APPDIR/usr/lib/qt6/plugins/imageformats/libqsvg.so" || {
      echo "error: missing Qt6 SVG imageformat plugin (libqsvg.so); install qt6-svg-plugins" >&2
      exit 1
    }
    test -f "$APPDIR/usr/lib/qt6/plugins/iconengines/libqsvgicon.so" || {
      echo "error: missing Qt6 SVG iconengine plugin (libqsvgicon.so); install qt6-svg-plugins" >&2
      exit 1
    }

    if [[ -d /usr/share/color-schemes ]]; then
      mkdir -p "$APPDIR/usr/share/color-schemes"
      for scheme in BreezeLight.colors BreezeDark.colors; do
        [[ -f "/usr/share/color-schemes/$scheme" ]] && cp -a "/usr/share/color-schemes/$scheme" "$APPDIR/usr/share/color-schemes/"
      done
    fi

    if [[ -n "$QT6_QML_DIR" && -d "$QT6_QML_DIR" ]]; then
      for qdir in QtCore QtQml QtQuick Qt5Compat org/kde/kirigami org/kde/kirigamiaddons org/kde/desktop org/kde/breeze org/kde/qqc2desktopstyle org/kde/kitemmodels org/kde/sonnet; do
        if [[ -d "$QT6_QML_DIR/$qdir" ]]; then
          mkdir -p "$APPDIR/usr/lib/qt6/qml/$(dirname "$qdir")"
          cp -a "$QT6_QML_DIR/$qdir" "$APPDIR/usr/lib/qt6/qml/$qdir"
        fi
      done
    fi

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

    is_excluded_lib() {
      case "$1" in
        linux-vdso.so*|ld-linux*.so*|libc.so*|libm.so*|libdl.so*|librt.so*|libpthread.so*|libresolv.so*|libutil.so*|libanl.so*) return 0 ;;
        libstdc++.so*|libgcc_s.so*) return 0 ;;
        libGL.so*|libGLX.so*|libGLdispatch.so*|libEGL.so*|libGLES*.so*|libOpenGL.so*|libdrm*.so*|libgbm*.so*|libvulkan*.so*) return 0 ;;
        libX11.so*|libX11-xcb.so*|libxcb.so*|libXau.so*|libXdmcp.so*|libXext.so*|libXfixes.so*|libXi.so*|libXrandr.so*|libXrender.so*|libXcursor.so*|libXdamage.so*|libXcomposite.so*|libXinerama.so*) return 0 ;;
        libwayland-client.so*|libwayland-cursor.so*|libwayland-egl.so*|libwayland-server.so*|libxkbcommon.so*) return 0 ;;
        libfontconfig.so*|libfreetype.so*|libharfbuzz.so*|libdbus-1.so*|libsystemd.so*|libudev.so*) return 0 ;;
        libasound.so*|libpipewire*.so*|libpulse*.so*|libz.so*|libexpat.so*|libuuid.so*) return 0 ;;
        libnss*.so*|libnsl.so*|libgpg-error.so*|libgmp.so*) return 0 ;;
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
        grep -Fxq -- "$current" "$seen_file" && continue
        printf '%s\n' "$current" >> "$seen_file"
        while IFS= read -r lib_path; do
          [[ -n "$lib_path" && -f "$lib_path" ]] || continue
          local base dest
          base="$(basename "$lib_path")"
          is_excluded_lib "$base" && continue
          dest="$APPDIR/usr/lib/$base"
          if [[ ! -f "$dest" ]]; then
            cp -L "$lib_path" "$dest"
            chmod 0755 "$dest"
            printf '%s\n' "$dest" >> "$queue_file"
          fi
        done < <(LD_LIBRARY_PATH="$APPDIR/usr/lib${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}" ldd "$current" 2>/dev/null | awk '/=> \// { print $3 }')
      done
    }

    ELF_SEEDS=("$APPDIR/usr/bin/forgecue-kde" "$APPDIR/usr/lib/libforgecue_cabi.so")
    [[ -n "$VELOPACK_LIB_SRC" ]] && ELF_SEEDS+=("$APPDIR/usr/lib/$(basename "$VELOPACK_LIB_SRC")")
    while IFS= read -r so_file; do ELF_SEEDS+=("$so_file"); done < <(find "$APPDIR/usr/lib/qt6" -type f -name '*.so*' 2>/dev/null)
    bundle_elf_deps "${ELF_SEEDS[@]}"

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
      printf '==> [dry-run] Would execute: vpk'; printf ' %q' "${VPK_ARGS[@]}"; printf '\n'
      exit 0
    fi

    command -v mksquashfs >/dev/null 2>&1 || die "mksquashfs (squashfs-tools) is required to build AppImages"
    command -v vpk >/dev/null 2>&1 || die "Velopack CLI 'vpk' not found in PATH"

    echo "==> Packing Velopack KDE AppImage (channel=linux-kde-${ARCH}, version=${VER})..."
    vpk "${VPK_ARGS[@]}"
    echo "==> Velopack KDE AppImage output written to $OUT_DIR"

# Generate WinGet 1.12.0 multi-file manifests for KaranocaVe.ForgeCue and KaranocaVe.ForgeCue.CLI
[group('packaging')]
generate-winget version checksums="" output="" release_date="" sample="0" dry_run="0" repo="KaranocaVe/forgecue":
    #!/usr/bin/env bash
    set -euo pipefail
    PYTHON=""
    for cand in python3 python; do
      if command -v "$cand" >/dev/null 2>&1 && "$cand" -c 'import sys; assert sys.version_info >= (3, 10)' >/dev/null 2>&1; then
        PYTHON="$cand"
        break
      fi
    done
    [[ -n "$PYTHON" ]] || { echo "error: Python 3.10+ is required" >&2; exit 1; }

    "$PYTHON" - \
      "{{version}}" \
      "{{checksums}}" \
      "{{output}}" \
      "{{release_date}}" \
      "{{sample}}" \
      "{{dry_run}}" \
      "{{repo}}" <<'PY'
    from __future__ import annotations

    import hashlib
    import re
    import sys
    from pathlib import Path

    MANIFEST_VERSION = "1.12.0"
    SHA256_RE = re.compile(r"^[0-9A-Fa-f]{64}$")
    VERSION_RE = re.compile(r"^[0-9]+(\.[0-9]+){1,3}(-[0-9A-Za-z.-]+)?$")
    DATE_RE = re.compile(r"^[0-9]{4}-[0-9]{2}-[0-9]{2}$")

    raw_ver, checksums_arg, output_arg, release_date_arg, sample_arg, dry_run_arg, repo = sys.argv[1:8]

    ver = raw_ver.strip()
    if ver.startswith(("v", "V")):
        ver = ver[1:]
    if not VERSION_RE.match(ver):
        raise SystemExit(f"error: Invalid version string: {raw_ver!r} (expected e.g. 0.6.1)")

    release_date = release_date_arg.strip() or None
    if release_date and not DATE_RE.match(release_date):
        raise SystemExit("error: release_date must be formatted as YYYY-MM-DD")

    dry_run = dry_run_arg == "1"
    output = Path(output_arg) if output_arg.strip() else None
    if not dry_run and output is None:
        raise SystemExit("error: output is required unless dry_run=1")

    checksums_path = Path(checksums_arg) if checksums_arg.strip() else None
    use_sample = (sample_arg == "1") or (dry_run and checksums_path is None)
    if checksums_path is None and not use_sample:
        raise SystemExit("error: checksums is required unless sample=1 or dry_run=1")

    checksums: dict[str, str] = {}
    if checksums_path is not None:
        for line_no, raw_line in enumerate(checksums_path.read_text(encoding="utf-8").splitlines(), start=1):
            line = raw_line.strip()
            if not line or line.startswith("#"):
                continue
            parts = line.split(maxsplit=1)
            if len(parts) != 2:
                raise SystemExit(f"error: {checksums_path}:{line_no}: malformed checksum line: {raw_line!r}")
            digest, filename = parts[0].strip(), parts[1].strip()
            if filename.startswith("*"):
                filename = filename[1:]
            if not SHA256_RE.match(digest):
                raise SystemExit(f"error: {checksums_path}:{line_no}: invalid SHA256 digest: {digest!r}")
            checksums[Path(filename.replace("\\", "/")).name] = digest.upper()

    def require_checksum(filename: str) -> str:
        if filename in checksums:
            return checksums[filename].upper()
        if use_sample:
            return hashlib.sha256(f"forgecue-sample:{filename}".encode("utf-8")).hexdigest().upper()
        raise SystemExit(f"error: Missing required artifact in checksums file: {filename}")

    def render_version(package_id: str) -> str:
        return (
            f"# yaml-language-server: $schema=https://aka.ms/winget-manifest.version.{MANIFEST_VERSION}.schema.json\n"
            f"PackageIdentifier: {package_id}\n"
            f"PackageVersion: {ver}\n"
            "DefaultLocale: en-US\n"
            "ManifestType: version\n"
            f"ManifestVersion: {MANIFEST_VERSION}\n"
        )

    base_url = f"https://github.com/{repo}/releases/download/v{ver}"
    repo_url = f"https://github.com/{repo}"
    publisher_url = f"https://github.com/{repo.split('/', 1)[0]}"
    release_date_line = f"ReleaseDate: {release_date}\n" if release_date else ""

    app_x64_sha = require_checksum("ForgeCue-win-x64-Setup.exe")
    app_arm64_sha = require_checksum("ForgeCue-win-arm64-Setup.exe")
    cli_x64_sha = require_checksum(f"forgecue-v{ver}-x86_64-pc-windows-msvc.zip")
    cli_arm64_sha = require_checksum(f"forgecue-v{ver}-aarch64-pc-windows-msvc.zip")

    app_dir = Path("manifests/k/KaranocaVe/ForgeCue") / ver
    cli_dir = Path("manifests/k/KaranocaVe/ForgeCue/CLI") / ver

    files = {
        app_dir / "KaranocaVe.ForgeCue.yaml": render_version("KaranocaVe.ForgeCue"),
        app_dir / "KaranocaVe.ForgeCue.installer.yaml": (
            f"# yaml-language-server: $schema=https://aka.ms/winget-manifest.installer.{MANIFEST_VERSION}.schema.json\n"
            "PackageIdentifier: KaranocaVe.ForgeCue\n"
            f"PackageVersion: {ver}\n"
            "Platform:\n  - Windows.Desktop\n"
            "MinimumOSVersion: 10.0.19041.0\n"
            "InstallerType: exe\nScope: user\n"
            "InstallModes:\n  - interactive\n  - silent\n  - silentWithProgress\n"
            "InstallerSwitches:\n  Silent: --silent\n  SilentWithProgress: --silent\n"
            "UpgradeBehavior: install\n"
            f"{release_date_line}"
            "AppsAndFeaturesEntries:\n  - DisplayName: ForgeCue\n    Publisher: KaranocaVe\n"
            f"    DisplayVersion: {ver}\n"
            "Installers:\n"
            "  - Architecture: x64\n"
            f"    InstallerUrl: {base_url}/ForgeCue-win-x64-Setup.exe\n"
            f"    InstallerSha256: {app_x64_sha}\n"
            "  - Architecture: arm64\n"
            f"    InstallerUrl: {base_url}/ForgeCue-win-arm64-Setup.exe\n"
            f"    InstallerSha256: {app_arm64_sha}\n"
            "ManifestType: installer\n"
            f"ManifestVersion: {MANIFEST_VERSION}\n"
        ),
        app_dir / "KaranocaVe.ForgeCue.locale.en-US.yaml": (
            f"# yaml-language-server: $schema=https://aka.ms/winget-manifest.defaultLocale.{MANIFEST_VERSION}.schema.json\n"
            "PackageIdentifier: KaranocaVe.ForgeCue\n"
            f"PackageVersion: {ver}\nPackageLocale: en-US\nPublisher: KaranocaVe\n"
            f"PublisherUrl: {publisher_url}\nPublisherSupportUrl: {repo_url}/issues\n"
            f"Author: KaranocaVe\nPackageName: ForgeCue\nPackageUrl: {repo_url}\n"
            f"License: MIT\nLicenseUrl: {repo_url}/blob/main/LICENSE\n"
            f"Copyright: Copyright (c) KaranocaVe\nCopyrightUrl: {repo_url}/blob/main/LICENSE\n"
            "ShortDescription: Native Windows 11 developer notification inbox for Git forges, issue trackers, alerts, and feeds.\n"
            "Description: |-\n"
            "  ForgeCue is an open-source, cross-platform Git forge notification client powered by a shared Rust Core with a truly native Windows 11 Fluent 2 / WinUI 3 interface.\n"
            "  Aggregate pull requests, issues, code reviews, Sentry alerts, Linear tasks, Gotify/ntfy relays, and Atom/RSS feeds across 15 built-in providers without Electron overhead.\n"
            "Moniker: forgecue\n"
            "Tags:\n  - bitbucket\n  - developer-tools\n  - feed\n  - forge\n  - gitea\n  - github\n  - gitlab\n  - gotify\n  - linear\n  - notifications\n  - rust\n  - sentry\n  - winui\n"
            f"ReleaseNotesUrl: {repo_url}/releases/tag/v{ver}\n"
            "ManifestType: defaultLocale\n"
            f"ManifestVersion: {MANIFEST_VERSION}\n"
        ),
        app_dir / "KaranocaVe.ForgeCue.locale.zh-CN.yaml": (
            f"# yaml-language-server: $schema=https://aka.ms/winget-manifest.locale.{MANIFEST_VERSION}.schema.json\n"
            "PackageIdentifier: KaranocaVe.ForgeCue\n"
            f"PackageVersion: {ver}\nPackageLocale: zh-CN\nPublisher: KaranocaVe\n"
            f"PublisherUrl: {publisher_url}\nPublisherSupportUrl: {repo_url}/issues\n"
            f"Author: KaranocaVe\nPackageName: ForgeCue\nPackageUrl: {repo_url}\n"
            f"License: MIT\nLicenseUrl: {repo_url}/blob/main/LICENSE\n"
            "ShortDescription: 基于共享 Rust 核心与原生 Windows 11 Fluent 2 界面的统一开发者通知收件箱。\n"
            "Description: |-\n"
            "  ForgeCue 是一款开源跨平台代码托管通知客户端，由共享 Rust 核心驱动并提供原生 Windows 11 Fluent 2 / WinUI 3 体验。\n"
            "  在一个原生收件箱中聚合 GitHub、GitLab、Gitea、Linear、Sentry、Gotify、ntfy 与 Atom/RSS 订阅源等 15 种开发者通知来源，无需 Electron 运行时开销。\n"
            "Tags:\n  - 开发者工具\n  - 通知\n  - 代码托管\n  - github\n  - gitlab\n  - gitea\n  - rust\n  - winui\n"
            f"ReleaseNotesUrl: {repo_url}/releases/tag/v{ver}\n"
            "ManifestType: locale\n"
            f"ManifestVersion: {MANIFEST_VERSION}\n"
        ),
        cli_dir / "KaranocaVe.ForgeCue.CLI.yaml": render_version("KaranocaVe.ForgeCue.CLI"),
        cli_dir / "KaranocaVe.ForgeCue.CLI.installer.yaml": (
            f"# yaml-language-server: $schema=https://aka.ms/winget-manifest.installer.{MANIFEST_VERSION}.schema.json\n"
            "PackageIdentifier: KaranocaVe.ForgeCue.CLI\n"
            f"PackageVersion: {ver}\nInstallerType: zip\nNestedInstallerType: portable\n"
            "NestedInstallerFiles:\n  - RelativeFilePath: forgecue.exe\n    PortableCommandAlias: forgecue\n"
            "Scope: user\nUpgradeBehavior: install\nCommands:\n  - forgecue\n"
            f"{release_date_line}"
            "Installers:\n"
            "  - Architecture: x64\n"
            f"    InstallerUrl: {base_url}/forgecue-v{ver}-x86_64-pc-windows-msvc.zip\n"
            f"    InstallerSha256: {cli_x64_sha}\n"
            "  - Architecture: arm64\n"
            f"    InstallerUrl: {base_url}/forgecue-v{ver}-aarch64-pc-windows-msvc.zip\n"
            f"    InstallerSha256: {cli_arm64_sha}\n"
            "ManifestType: installer\n"
            f"ManifestVersion: {MANIFEST_VERSION}\n"
        ),
        cli_dir / "KaranocaVe.ForgeCue.CLI.locale.en-US.yaml": (
            f"# yaml-language-server: $schema=https://aka.ms/winget-manifest.defaultLocale.{MANIFEST_VERSION}.schema.json\n"
            "PackageIdentifier: KaranocaVe.ForgeCue.CLI\n"
            f"PackageVersion: {ver}\nPackageLocale: en-US\nPublisher: KaranocaVe\n"
            f"PublisherUrl: {publisher_url}\nPublisherSupportUrl: {repo_url}/issues\n"
            f"Author: KaranocaVe\nPackageName: ForgeCue CLI\nPackageUrl: {repo_url}\n"
            f"License: MIT\nLicenseUrl: {repo_url}/blob/main/LICENSE\n"
            f"Copyright: Copyright (c) KaranocaVe\nCopyrightUrl: {repo_url}/blob/main/LICENSE\n"
            "ShortDescription: Command-line interface for ForgeCue, the cross-platform Rust developer notification inbox.\n"
            "Description: |-\n"
            "  ForgeCue CLI (forgecue) provides headless synchronization, querying, filtering, account enrollment, and bulk notification actions across 15 developer notification providers.\n"
            "  Built on the shared ForgeCue Rust Core with OS credential storage and strict portable JSON configuration validation.\n"
            "Moniker: forgecue-cli\n"
            "Tags:\n  - cli\n  - developer-tools\n  - forge\n  - gitea\n  - github\n  - gitlab\n  - notifications\n  - rust\n"
            f"ReleaseNotesUrl: {repo_url}/releases/tag/v{ver}\n"
            "ManifestType: defaultLocale\n"
            f"ManifestVersion: {MANIFEST_VERSION}\n"
        ),
        cli_dir / "KaranocaVe.ForgeCue.CLI.locale.zh-CN.yaml": (
            f"# yaml-language-server: $schema=https://aka.ms/winget-manifest.locale.{MANIFEST_VERSION}.schema.json\n"
            "PackageIdentifier: KaranocaVe.ForgeCue.CLI\n"
            f"PackageVersion: {ver}\nPackageLocale: zh-CN\nPublisher: KaranocaVe\n"
            f"PublisherUrl: {publisher_url}\nPublisherSupportUrl: {repo_url}/issues\n"
            f"Author: KaranocaVe\nPackageName: ForgeCue CLI\nPackageUrl: {repo_url}\n"
            f"License: MIT\nLicenseUrl: {repo_url}/blob/main/LICENSE\n"
            "ShortDescription: ForgeCue 跨平台 Rust 开发者通知收件箱命令行工具。\n"
            "Description: |-\n"
            "  ForgeCue CLI（forgecue）面向 15 种开发者通知源提供无头同步、查询筛选、账号接入与批量已读/完成操作。\n"
            "  基于共享 ForgeCue Rust 核心构建，支持系统安全凭据库与严格的可移植 JSON 配置校验。\n"
            "Tags:\n  - 命令行\n  - 开发者工具\n  - 通知\n  - github\n  - gitlab\n  - rust\n"
            f"ReleaseNotesUrl: {repo_url}/releases/tag/v{ver}\n"
            "ManifestType: locale\n"
            f"ManifestVersion: {MANIFEST_VERSION}\n"
        ),
    }

    if dry_run:
        root = output or Path(".")
        print(f"[dry-run] Validated {len(files)} WinGet {MANIFEST_VERSION} manifests for v{ver}:")
        for rel_path, content in files.items():
            print(f"  - {root / rel_path} ({len(content.splitlines())} lines)")
    else:
        assert output is not None
        for rel_path, content in files.items():
            target = output / rel_path
            target.parent.mkdir(parents=True, exist_ok=True)
            target.write_text(content, encoding="utf-8", newline="\n")
            print(f"Wrote {target}")
    PY

# Generate Scoop bucket manifests for forgecue (desktop portable) and forgecue-cli
[group('packaging')]
generate-scoop version checksums="" output="" sample="0" dry_run="0" repo="KaranocaVe/forgecue":
    #!/usr/bin/env bash
    set -euo pipefail
    PYTHON=""
    for cand in python3 python; do
      if command -v "$cand" >/dev/null 2>&1 && "$cand" -c 'import sys; assert sys.version_info >= (3, 10)' >/dev/null 2>&1; then
        PYTHON="$cand"
        break
      fi
    done
    [[ -n "$PYTHON" ]] || { echo "error: Python 3.10+ is required" >&2; exit 1; }

    "$PYTHON" - \
      "{{version}}" \
      "{{checksums}}" \
      "{{output}}" \
      "{{sample}}" \
      "{{dry_run}}" \
      "{{repo}}" <<'PY'
    from __future__ import annotations

    import hashlib
    import json
    import re
    import sys
    from pathlib import Path

    SHA256_RE = re.compile(r"^[0-9A-Fa-f]{64}$")
    VERSION_RE = re.compile(r"^[0-9]+(\.[0-9]+){1,3}(-[0-9A-Za-z.-]+)?$")

    raw_ver, checksums_arg, output_arg, sample_arg, dry_run_arg, repo = sys.argv[1:7]

    ver = raw_ver.strip()
    if ver.startswith(("v", "V")):
        ver = ver[1:]
    if not VERSION_RE.match(ver):
        raise SystemExit(f"error: Invalid version string: {raw_ver!r} (expected e.g. 0.6.1)")

    dry_run = dry_run_arg == "1"
    output = Path(output_arg) if output_arg.strip() else None
    if not dry_run and output is None:
        raise SystemExit("error: output is required unless dry_run=1")

    checksums_path = Path(checksums_arg) if checksums_arg.strip() else None
    use_sample = (sample_arg == "1") or (dry_run and checksums_path is None)
    if checksums_path is None and not use_sample:
        raise SystemExit("error: checksums is required unless sample=1 or dry_run=1")

    checksums: dict[str, str] = {}
    if checksums_path is not None:
        for line_no, raw_line in enumerate(checksums_path.read_text(encoding="utf-8").splitlines(), start=1):
            line = raw_line.strip()
            if not line or line.startswith("#"):
                continue
            parts = line.split(maxsplit=1)
            if len(parts) != 2:
                raise SystemExit(f"error: {checksums_path}:{line_no}: malformed checksum line: {raw_line!r}")
            digest, filename = parts[0].strip(), parts[1].strip()
            if filename.startswith("*"):
                filename = filename[1:]
            if not SHA256_RE.match(digest):
                raise SystemExit(f"error: {checksums_path}:{line_no}: invalid SHA256 digest: {digest!r}")
            checksums[Path(filename.replace("\\", "/")).name] = digest.lower()

    def require_checksum(filename: str) -> str:
        if filename in checksums:
            return checksums[filename].lower()
        if use_sample:
            return hashlib.sha256(f"forgecue-sample:{filename}".encode("utf-8")).hexdigest().lower()
        raise SystemExit(f"error: Missing required artifact in checksums file: {filename}")

    repo_url = f"https://github.com/{repo}"
    base_url = f"{repo_url}/releases/download/v{ver}"

    app_manifest = {
        "version": ver,
        "description": "Native Windows 11 developer notification inbox for Git forges, issue trackers, alerts, and feeds.",
        "homepage": repo_url,
        "license": "MIT",
        "notes": [
            "Built-in Velopack auto-updates are automatically disabled for Scoop installations.",
            "Update ForgeCue using: scoop update forgecue",
        ],
        "architecture": {
            "64bit": {
                "url": f"{base_url}/ForgeCue-win-x64-Portable.zip",
                "hash": require_checksum("ForgeCue-win-x64-Portable.zip"),
            },
            "arm64": {
                "url": f"{base_url}/ForgeCue-win-arm64-Portable.zip",
                "hash": require_checksum("ForgeCue-win-arm64-Portable.zip"),
            },
        },
        "shortcuts": [["ForgeCue.exe", "ForgeCue"]],
        "checkver": {"github": repo_url},
        "autoupdate": {
            "architecture": {
                "64bit": {"url": f"{repo_url}/releases/download/v$version/ForgeCue-win-x64-Portable.zip"},
                "arm64": {"url": f"{repo_url}/releases/download/v$version/ForgeCue-win-arm64-Portable.zip"},
            },
            "hash": {"url": "$baseurl/SHA256SUMS.txt"},
        },
    }

    cli_manifest = {
        "version": ver,
        "description": "Command-line interface for ForgeCue, the cross-platform Rust developer notification inbox.",
        "homepage": repo_url,
        "license": "MIT",
        "architecture": {
            "64bit": {
                "url": f"{base_url}/forgecue-v{ver}-x86_64-pc-windows-msvc.zip",
                "hash": require_checksum(f"forgecue-v{ver}-x86_64-pc-windows-msvc.zip"),
            },
            "arm64": {
                "url": f"{base_url}/forgecue-v{ver}-aarch64-pc-windows-msvc.zip",
                "hash": require_checksum(f"forgecue-v{ver}-aarch64-pc-windows-msvc.zip"),
            },
        },
        "bin": "forgecue.exe",
        "checkver": {"github": repo_url},
        "autoupdate": {
            "architecture": {
                "64bit": {"url": f"{repo_url}/releases/download/v$version/forgecue-v$version-x86_64-pc-windows-msvc.zip"},
                "arm64": {"url": f"{repo_url}/releases/download/v$version/forgecue-v$version-aarch64-pc-windows-msvc.zip"},
            },
            "hash": {"url": "$baseurl/SHA256SUMS.txt"},
        },
    }

    files = {
        Path("forgecue.json"): json.dumps(app_manifest, indent=4, ensure_ascii=False) + "\n",
        Path("forgecue-cli.json"): json.dumps(cli_manifest, indent=4, ensure_ascii=False) + "\n",
    }

    if dry_run:
        root = output or Path(".")
        print(f"[dry-run] Validated {len(files)} Scoop manifests for v{ver}:")
        for rel_path, content in files.items():
            print(f"  - {root / rel_path} ({len(content.splitlines())} lines)")
    else:
        assert output is not None
        output.mkdir(parents=True, exist_ok=True)
        for rel_path, content in files.items():
            target = output / rel_path
            target.write_text(content, encoding="utf-8", newline="\n")
            print(f"Wrote {target}")
    PY

# Generate Arch Linux AUR PKGBUILD and .SRCINFO files for cli/gnome/kde -bin packages
[group('packaging')]
generate-aur version checksums output pkgrel="1":
    #!/usr/bin/env bash
    set -euo pipefail

    VERSION="{{version}}"
    CHECKSUMS="{{checksums}}"
    OUTPUT="{{output}}"
    PKGREL="{{pkgrel}}"
    REPO_URL="https://github.com/KaranocaVe/forgecue"

    die() { echo "error: $*" >&2; exit 1; }
    [[ -f "$CHECKSUMS" ]] || die "checksums file not found: $CHECKSUMS"
    [[ "$PKGREL" =~ ^[0-9]+$ ]] || die "pkgrel must be a positive integer"

    UPSTREAM_VER="${VERSION#v}"
    TAG="v${UPSTREAM_VER}"
    PKGVER="${UPSTREAM_VER//-/.}"
    RELEASE_BASE="${REPO_URL}/releases/download/${TAG}"

    lookup_sha256() {
      local target="$1"
      awk -v f="$target" '
        NF >= 2 {
          name = $2
          sub(/^\*/, "", name)
          sub(/^\.\//, "", name)
          sub(/^.*\//, "", name)
          if (name == f) { print $1; exit 0 }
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

    # 1. forgecue-cli-bin
    CLI_X64_INFO="$(find_asset "forgecue-${TAG}-x86_64-unknown-linux-gnu.tar.gz" "forgecue-${UPSTREAM_VER}-x86_64-unknown-linux-gnu.tar.gz" || true)"
    [[ -n "$CLI_X64_INFO" ]] || die "missing x86_64 CLI tarball checksum in $CHECKSUMS"
    read -r CLI_X64_FILE CLI_X64_SHA <<< "$CLI_X64_INFO"
    CLI_ARM64_INFO="$(find_asset "forgecue-${TAG}-aarch64-unknown-linux-gnu.tar.gz" "forgecue-${UPSTREAM_VER}-aarch64-unknown-linux-gnu.tar.gz" || true)"
    CLI_ARM64_FILE=""; CLI_ARM64_SHA=""
    [[ -n "$CLI_ARM64_INFO" ]] && read -r CLI_ARM64_FILE CLI_ARM64_SHA <<< "$CLI_ARM64_INFO"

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
      [[ -n "$CLI_ARM64_FILE" ]] && echo "arch=('x86_64' 'aarch64')" || echo "arch=('x86_64')"
      cat <<EOF
    url='${REPO_URL}'
    license=('MIT')
    depends=('glibc' 'libgcc')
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
      printf 'pkgbase = forgecue-cli-bin\n'
      printf '\tpkgdesc = Unified multi-source developer notification CLI client (prebuilt binary)\n'
      printf '\tpkgver = %s\n\tpkgrel = %s\n\turl = %s\n\tarch = x86_64\n' "$PKGVER" "$PKGREL" "$REPO_URL"
      [[ -n "$CLI_ARM64_FILE" ]] && printf '\tarch = aarch64\n'
      printf '\tlicense = MIT\n\tdepends = glibc\n\tdepends = libgcc\n'
      printf '\toptdepends = libsecret: system keyring credential storage via Secret Service\n'
      printf '\tprovides = forgecue-cli\n\tconflicts = forgecue-cli\n\toptions = !strip\n\toptions = !debug\n'
      printf '\tsource_x86_64 = %s::%s/%s\n\tsha256sums_x86_64 = %s\n' "$CLI_X64_FILE" "$RELEASE_BASE" "$CLI_X64_FILE" "$CLI_X64_SHA"
      if [[ -n "$CLI_ARM64_FILE" ]]; then
        printf '\tsource_aarch64 = %s::%s/%s\n\tsha256sums_aarch64 = %s\n' "$CLI_ARM64_FILE" "$RELEASE_BASE" "$CLI_ARM64_FILE" "$CLI_ARM64_SHA"
      fi
      printf '\npkgname = forgecue-cli-bin\n'
    } > "$CLI_DIR/.SRCINFO"

    # 2. forgecue-gnome-bin
    GNOME_X64_INFO="$(find_asset "forgecue-gnome-${UPSTREAM_VER}-linux-x86_64.tar.gz" "forgecue-gnome-${TAG}-linux-x86_64.tar.gz" || true)"
    [[ -n "$GNOME_X64_INFO" ]] || die "missing x86_64 GNOME tarball checksum in $CHECKSUMS"
    read -r GNOME_X64_FILE GNOME_X64_SHA <<< "$GNOME_X64_INFO"
    GNOME_ARM64_INFO="$(find_asset "forgecue-gnome-${UPSTREAM_VER}-linux-aarch64.tar.gz" "forgecue-gnome-${TAG}-linux-aarch64.tar.gz" || true)"
    GNOME_ARM64_FILE=""; GNOME_ARM64_SHA=""
    [[ -n "$GNOME_ARM64_INFO" ]] && read -r GNOME_ARM64_FILE GNOME_ARM64_SHA <<< "$GNOME_ARM64_INFO"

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
      [[ -n "$GNOME_ARM64_FILE" ]] && echo "arch=('x86_64' 'aarch64')" || echo "arch=('x86_64')"
      cat <<EOF
    url='${REPO_URL}'
    license=('MIT')
    depends=(
      'glibc'
      'libgcc'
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
      if [[ -d share/locale ]]; then
        install -dm755 "${pkgdir}/usr/share/locale"
        cp -a share/locale/. "${pkgdir}/usr/share/locale/"
      fi
      install -Dm644 LICENSE "${pkgdir}/usr/share/licenses/${pkgname}/LICENSE"
      install -Dm644 THIRD_PARTY_NOTICES.md "${pkgdir}/usr/share/licenses/${pkgname}/THIRD_PARTY_NOTICES.md"
    }
    EOF
    } > "$GNOME_DIR/PKGBUILD"

    {
      printf 'pkgbase = forgecue-gnome-bin\n'
      printf '\tpkgdesc = Native GNOME (GTK 4 + Libadwaita) developer notification inbox (prebuilt binary)\n'
      printf '\tpkgver = %s\n\tpkgrel = %s\n\turl = %s\n\tarch = x86_64\n' "$PKGVER" "$PKGREL" "$REPO_URL"
      [[ -n "$GNOME_ARM64_FILE" ]] && printf '\tarch = aarch64\n'
      printf '\tlicense = MIT\n\tdepends = glibc\n\tdepends = libgcc\n\tdepends = glib2\n\tdepends = gtk4\n'
      printf '\tdepends = libadwaita\n\tdepends = adwaita-icon-theme\n\tdepends = gsettings-desktop-schemas\n\tdepends = hicolor-icon-theme\n'
      printf '\toptdepends = gnome-keyring: Secret Service credential storage\n'
      printf '\toptdepends = xdg-utils: open notification URLs in default browser\n'
      printf '\tprovides = forgecue-gnome\n\tconflicts = forgecue-gnome\n\toptions = !strip\n\toptions = !debug\n'
      printf '\tsource_x86_64 = %s::%s/%s\n\tsha256sums_x86_64 = %s\n' "$GNOME_X64_FILE" "$RELEASE_BASE" "$GNOME_X64_FILE" "$GNOME_X64_SHA"
      if [[ -n "$GNOME_ARM64_FILE" ]]; then
        printf '\tsource_aarch64 = %s::%s/%s\n\tsha256sums_aarch64 = %s\n' "$GNOME_ARM64_FILE" "$RELEASE_BASE" "$GNOME_ARM64_FILE" "$GNOME_ARM64_SHA"
      fi
      printf '\npkgname = forgecue-gnome-bin\n'
    } > "$GNOME_DIR/.SRCINFO"

    # 3. forgecue-kde-bin
    KDE_X64_INFO="$(find_asset "forgecue-kde-${UPSTREAM_VER}-linux-x86_64.tar.gz" "forgecue-kde-${TAG}-linux-x86_64.tar.gz" || true)"
    [[ -n "$KDE_X64_INFO" ]] || die "missing x86_64 KDE tarball checksum in $CHECKSUMS"
    read -r KDE_X64_FILE KDE_X64_SHA <<< "$KDE_X64_INFO"
    KDE_ARM64_INFO="$(find_asset "forgecue-kde-${UPSTREAM_VER}-linux-aarch64.tar.gz" "forgecue-kde-${TAG}-linux-aarch64.tar.gz" || true)"
    KDE_ARM64_FILE=""; KDE_ARM64_SHA=""
    [[ -n "$KDE_ARM64_INFO" ]] && read -r KDE_ARM64_FILE KDE_ARM64_SHA <<< "$KDE_ARM64_INFO"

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
      [[ -n "$KDE_ARM64_FILE" ]] && echo "arch=('x86_64' 'aarch64')" || echo "arch=('x86_64')"
      cat <<EOF
    url='${REPO_URL}'
    license=('MIT')
    depends=(
      'glibc'
      'libgcc'
      'libstdc++'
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
      if [[ -d share/locale ]]; then
        install -dm755 "${pkgdir}/usr/share/locale"
        cp -a share/locale/. "${pkgdir}/usr/share/locale/"
      fi
      install -Dm644 LICENSE "${pkgdir}/usr/share/licenses/${pkgname}/LICENSE"
      install -Dm644 THIRD_PARTY_NOTICES.md "${pkgdir}/usr/share/licenses/${pkgname}/THIRD_PARTY_NOTICES.md"
    }
    EOF
    } > "$KDE_DIR/PKGBUILD"

    {
      printf 'pkgbase = forgecue-kde-bin\n'
      printf '\tpkgdesc = Native KDE Plasma 6 (Qt 6 + Kirigami 6) developer notification hub (prebuilt binary)\n'
      printf '\tpkgver = %s\n\tpkgrel = %s\n\turl = %s\n\tarch = x86_64\n' "$PKGVER" "$PKGREL" "$REPO_URL"
      [[ -n "$KDE_ARM64_FILE" ]] && printf '\tarch = aarch64\n'
      printf '\tlicense = MIT\n\tdepends = glibc\n\tdepends = libgcc\n\tdepends = libstdc++\n\tdepends = qt6-base\n\tdepends = qt6-declarative\n'
      printf '\tdepends = qt6-svg\n\tdepends = kirigami\n\tdepends = kirigami-addons\n\tdepends = kstatusnotifieritem\n'
      printf '\tdepends = knotifications\n\tdepends = kwindowsystem\n\tdepends = kiconthemes\n\tdepends = kcolorscheme\n'
      printf '\tdepends = ki18n\n\tdepends = kcoreaddons\n\tdepends = kconfig\n\tdepends = qqc2-desktop-style\n'
      printf '\tdepends = breeze-icons\n\tdepends = hicolor-icon-theme\n'
      printf '\toptdepends = breeze: native Breeze QStyle integration\n'
      printf '\toptdepends = plasma-integration: KDE Plasma platform theme integration\n'
      printf '\toptdepends = kwallet: Secret Service credential storage\n'
      printf '\toptdepends = xdg-utils: open notification URLs in default browser\n'
      printf '\tprovides = forgecue-kde\n\tconflicts = forgecue-kde\n\toptions = !strip\n\toptions = !debug\n'
      printf '\tsource_x86_64 = %s::%s/%s\n\tsha256sums_x86_64 = %s\n' "$KDE_X64_FILE" "$RELEASE_BASE" "$KDE_X64_FILE" "$KDE_X64_SHA"
      if [[ -n "$KDE_ARM64_FILE" ]]; then
        printf '\tsource_aarch64 = %s::%s/%s\n\tsha256sums_aarch64 = %s\n' "$KDE_ARM64_FILE" "$RELEASE_BASE" "$KDE_ARM64_FILE" "$KDE_ARM64_SHA"
      fi
      printf '\npkgname = forgecue-kde-bin\n'
    } > "$KDE_DIR/.SRCINFO"

    echo "==> Generated AUR packages in $OUTPUT (forgecue-{cli,gnome,kde}-bin)"

# Generate offline Flatpak Cargo source JSON manifests in packaging/flatpak/ (mode: all|gnome|cabi)
[group('packaging')]
generate-flatpak-sources output_dir="packaging/flatpak" mode="all" generator="":
    #!/usr/bin/env bash
    set -euo pipefail

    ROOT_DIR="{{justfile_directory()}}"
    OUT_DIR="{{output_dir}}"
    MODE="{{mode}}"
    GENERATOR_PATH="{{generator}}"
    GENERATOR_COMMIT="9d86d336a39b9af38b86f114b6ce5820fe260f91"
    GENERATOR_SHA256="0a2db6be87d75910facef28ab46d4d6460802e8419ab850d0caa6a364d26b380"
    GENERATOR_URL="${FLATPAK_CARGO_GENERATOR_URL:-https://raw.githubusercontent.com/flatpak/flatpak-builder-tools/${GENERATOR_COMMIT}/cargo/flatpak-cargo-generator.py}"

    die() { echo "error: $*" >&2; exit 1; }
    command -v python3 >/dev/null 2>&1 || die "python3 is required"

    WORK_DIR="$(mktemp -d "${TMPDIR:-/tmp}/forgecue-flatpak-src.XXXXXX")"
    trap 'rm -rf "$WORK_DIR"' EXIT

    if [[ -z "$GENERATOR_PATH" ]]; then
      command -v curl >/dev/null 2>&1 || die "curl is required to download flatpak-cargo-generator.py"
      GENERATOR_PATH="$WORK_DIR/flatpak-cargo-generator.py"
      echo "==> Downloading SHA-256 verified flatpak-cargo-generator.py (${GENERATOR_COMMIT:0:12})..."
      curl -fsSL "$GENERATOR_URL" -o "$GENERATOR_PATH"
      if [[ -z "${FLATPAK_CARGO_GENERATOR_URL:-}" ]]; then
        echo "${GENERATOR_SHA256}  ${GENERATOR_PATH}" | sha256sum -c -
      fi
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
      "$PYTHON_BIN" -c 'import json, sys; data = json.load(open(sys.argv[1])); assert isinstance(data, list) and len(data) > 0, "empty source list"' "$1"
    }

    if [[ "$MODE" == "all" || "$MODE" == "gnome" ]]; then
      GNOME_LOCK="$ROOT_DIR/Cargo.lock"
      [[ -f "$GNOME_LOCK" ]] || die "missing $GNOME_LOCK"
      "$PYTHON_BIN" "$GENERATOR_PATH" "$GNOME_LOCK" -o "$OUT_DIR/cargo-sources-gnome.json"
      validate_json "$OUT_DIR/cargo-sources-gnome.json"
      echo "==> Wrote $OUT_DIR/cargo-sources-gnome.json"
    fi

    if [[ "$MODE" == "all" || "$MODE" == "cabi" ]]; then
      CABI_LOCK="$ROOT_DIR/Cargo.lock"
      [[ -f "$CABI_LOCK" ]] || die "missing $CABI_LOCK"
      "$PYTHON_BIN" "$GENERATOR_PATH" "$CABI_LOCK" -o "$OUT_DIR/cargo-sources-cabi.json"
      validate_json "$OUT_DIR/cargo-sources-cabi.json"
      echo "==> Wrote $OUT_DIR/cargo-sources-cabi.json"
    fi

# CI end-to-end verification: Debian 13 .deb + signed APT repo + apt-get install
[group('packaging')]
[private]
ci-deb-apt-verify:
    #!/usr/bin/env bash
    set -euo pipefail
    JUST_BIN="{{just_executable()}}"
    VER="$("$JUST_BIN" version)"

    cargo build --release --locked -p forgecue-cli -p forgecue-cabi
    "$JUST_BIN" build-gnome
    "$JUST_BIN" kde-build distro build-kde stage-kde 0

    mkdir -p /tmp/debs
    "$JUST_BIN" package-deb cli "$VER" amd64 target/release/forgecue /tmp/debs
    "$JUST_BIN" package-deb gnome "$VER" amd64 target/release/forgecue-gnome /tmp/debs
    "$JUST_BIN" package-deb kde "$VER" amd64 "$PWD/stage-kde" /tmp/debs
    ls -la /tmp/debs

    GNUPGHOME="$(mktemp -d)"
    export GNUPGHOME
    chmod 700 "$GNUPGHOME"
    gpg --batch --passphrase "" --quick-generate-key "ForgeCue CI Test <ci@example.invalid>" ed25519 sign 1y
    "$JUST_BIN" build-apt-repo /tmp/debs /tmp/apt-repo "" 3 "http://127.0.0.1:18080"

    python3 -m http.server 18080 --bind 127.0.0.1 --directory /tmp/apt-repo &
    SRV_PID=$!
    trap 'kill "$SRV_PID" 2>/dev/null || true; rm -rf "$GNUPGHOME"' EXIT
    sleep 1

    install -Dm644 /tmp/apt-repo/forgecue.gpg /usr/share/keyrings/forgecue-archive-keyring.gpg
    install -Dm644 /tmp/apt-repo/forgecue.sources /etc/apt/sources.list.d/forgecue.sources

    export DEBIAN_FRONTEND=noninteractive
    apt-get update
    apt-get install -y forgecue-cli forgecue-gnome forgecue-kde
    forgecue --version
    test -f /usr/share/bash-completion/completions/forgecue
    test -f /usr/share/zsh/vendor-completions/_forgecue
    test -f /usr/share/fish/vendor_completions.d/forgecue.fish
    for bin in /usr/bin/forgecue-gnome /usr/bin/forgecue-kde; do
      LDD_OUT="$(ldd "$bin")"
      if grep -Fq 'not found' <<< "$LDD_OUT"; then
        echo "error: unresolved shared library in $bin:" >&2
        echo "$LDD_OUT" >&2
        exit 1
      fi
    done
    test -f /usr/share/locale/ja/LC_MESSAGES/forgecue-gnome.mo
    test -f /usr/share/locale/ja/LC_MESSAGES/forgecue-kde.mo

# CI end-to-end verification: Fedora 44 .rpm + signed DNF repo + dnf install
[group('packaging')]
[private]
ci-rpm-dnf-verify:
    #!/usr/bin/env bash
    set -euo pipefail
    JUST_BIN="{{just_executable()}}"
    VER="$("$JUST_BIN" version)"

    cargo build --release --locked -p forgecue-cli -p forgecue-cabi
    "$JUST_BIN" build-gnome
    "$JUST_BIN" kde-build distro build-kde stage-kde 0

    mkdir -p /tmp/rpms
    "$JUST_BIN" package-rpm cli "$VER" x86_64 target/release/forgecue /tmp/rpms
    "$JUST_BIN" package-rpm gnome "$VER" x86_64 target/release/forgecue-gnome /tmp/rpms
    "$JUST_BIN" package-rpm kde "$VER" x86_64 "$PWD/stage-kde" /tmp/rpms
    ls -la /tmp/rpms

    GNUPGHOME="$(mktemp -d)"
    export GNUPGHOME
    chmod 700 "$GNUPGHOME"
    gpg --batch --passphrase "" --quick-generate-key "ForgeCue CI Test <ci@example.invalid>" ed25519 sign 1y
    "$JUST_BIN" build-rpm-repo /tmp/rpms /tmp/rpm-repo "" 3 "http://127.0.0.1:18081"

    python3 -m http.server 18081 --bind 127.0.0.1 --directory /tmp/rpm-repo &
    SRV_PID=$!
    trap 'kill "$SRV_PID" 2>/dev/null || true; rm -rf "$GNUPGHOME"' EXIT
    sleep 1

    install -Dm644 /tmp/rpm-repo/forgecue.repo /etc/yum.repos.d/forgecue.repo
    dnf -y makecache --repo=forgecue
    dnf -y install --repo=forgecue forgecue-cli forgecue-gnome forgecue-kde
    forgecue --version
    for bin in /usr/bin/forgecue-gnome /usr/bin/forgecue-kde; do
      LDD_OUT="$(ldd "$bin")"
      if grep -Fq 'not found' <<< "$LDD_OUT"; then
        echo "error: unresolved shared library in $bin:" >&2
        echo "$LDD_OUT" >&2
        exit 1
      fi
    done
    test -f /usr/share/locale/ja/LC_MESSAGES/forgecue-gnome.mo
    test -f /usr/share/locale/ja/LC_MESSAGES/forgecue-kde.mo

# CI end-to-end verification: Debian 13 Velopack Linux AppImages (GNOME & KDE)
[group('packaging')]
[private]
ci-appimage-verify:
    #!/usr/bin/env bash
    set -euo pipefail
    JUST_BIN="{{just_executable()}}"
    VER="$("$JUST_BIN" version)"

    "$JUST_BIN" build-cabi
    "$JUST_BIN" build-gnome
    "$JUST_BIN" kde-build velopack build-kde stage-kde 0

    "$JUST_BIN" package-appimage-gnome "$VER" target/release/forgecue-gnome /tmp/appimage-gnome
    "$JUST_BIN" package-appimage-kde "$VER" "$PWD/stage-kde" /tmp/appimage-kde

    ls -la /tmp/appimage-gnome /tmp/appimage-kde
    test -x /tmp/appimage-gnome/ForgeCueGnome-linux-gnome-x64.AppImage
    test -f /tmp/appimage-gnome/releases.linux-gnome-x64.json
    test -x /tmp/appimage-kde/ForgeCueKde-linux-kde-x64.AppImage
    test -f /tmp/appimage-kde/releases.linux-kde-x64.json

    mkdir -p /tmp/extract-gnome /tmp/extract-kde
    (cd /tmp/extract-gnome && /tmp/appimage-gnome/ForgeCueGnome-linux-gnome-x64.AppImage --appimage-extract >/dev/null)
    test -x /tmp/extract-gnome/squashfs-root/AppRun
    test -x /tmp/extract-gnome/squashfs-root/usr/bin/forgecue-gnome
    test -x /tmp/extract-gnome/squashfs-root/usr/bin/UpdateNix
    test -f /tmp/extract-gnome/squashfs-root/usr/bin/sq.version
    test -f /tmp/extract-gnome/squashfs-root/usr/share/locale/ja/LC_MESSAGES/forgecue-gnome.mo

    (cd /tmp/extract-kde && /tmp/appimage-kde/ForgeCueKde-linux-kde-x64.AppImage --appimage-extract >/dev/null)
    test -x /tmp/extract-kde/squashfs-root/AppRun
    test -x /tmp/extract-kde/squashfs-root/usr/bin/forgecue-kde
    test -x /tmp/extract-kde/squashfs-root/usr/bin/UpdateNix
    test -f /tmp/extract-kde/squashfs-root/usr/bin/sq.version
    test -f /tmp/extract-kde/squashfs-root/usr/lib/libforgecue_cabi.so
    test -f /tmp/extract-kde/squashfs-root/usr/lib/velopack_libc_linux_x64_gnu.so
    test -f /tmp/extract-kde/squashfs-root/usr/share/locale/ja/LC_MESSAGES/forgecue-kde.mo

# CI end-to-end verification: Arch Linux AUR PKGBUILD + .SRCINFO parity + makepkg + namcap
[group('packaging')]
[private]
ci-aur-verify:
    #!/usr/bin/env bash
    set -euo pipefail
    JUST_BIN="{{just_executable()}}"
    VER="$("$JUST_BIN" version)"
    STAGE="/tmp/aur-serve"
    mkdir -p "$STAGE"

    "$JUST_BIN" build-cli
    tar -czf "$STAGE/forgecue-v${VER}-x86_64-unknown-linux-gnu.tar.gz" \
      -C target/release forgecue -C "$PWD" LICENSE THIRD_PARTY_NOTICES.md

    mkdir -p "/tmp/dummy/forgecue-gnome-${VER}-linux-x86_64/bin" "/tmp/dummy/forgecue-kde-${VER}-linux-x86_64/bin"
    tar -czf "$STAGE/forgecue-gnome-${VER}-linux-x86_64.tar.gz" -C /tmp/dummy "forgecue-gnome-${VER}-linux-x86_64"
    tar -czf "$STAGE/forgecue-kde-${VER}-linux-x86_64.tar.gz" -C /tmp/dummy "forgecue-kde-${VER}-linux-x86_64"

    (cd "$STAGE" && sha256sum -- *.tar.gz > SHA256SUMS.txt)
    "$JUST_BIN" generate-aur "$VER" "$STAGE/SHA256SUMS.txt" /tmp/aur-out

    useradd -m builder
    chown -R builder:builder /tmp/aur-out

    for pkg in forgecue-cli-bin forgecue-gnome-bin forgecue-kde-bin; do
      echo "==> Checking .SRCINFO parity for $pkg"
      su - builder -c "cd /tmp/aur-out/$pkg && makepkg --printsrcinfo > /tmp/${pkg}.gen.SRCINFO"
      diff -u "/tmp/aur-out/$pkg/.SRCINFO" "/tmp/${pkg}.gen.SRCINFO"
    done

    python3 -m http.server 18083 --bind 127.0.0.1 --directory "$STAGE" &
    SRV_PID=$!
    trap 'kill "$SRV_PID" 2>/dev/null || true' EXIT
    sleep 1

    sed -i "s|https://github.com/KaranocaVe/forgecue/releases/download/v${VER}|http://127.0.0.1:18083|g" \
      /tmp/aur-out/forgecue-cli-bin/PKGBUILD
    su - builder -c "cd /tmp/aur-out/forgecue-cli-bin && makepkg -f --noconfirm"
    namcap /tmp/aur-out/forgecue-cli-bin/PKGBUILD
    namcap /tmp/aur-out/forgecue-cli-bin/forgecue-cli-bin-*.pkg.tar.zst

# CI verification: Flatpak manifests, offline Cargo sources & official Flathub flatpak-builder-lint
[group('packaging')]
[private]
ci-flatpak-verify: generate-flatpak-sources gnome-check-metadata kde-check-metadata
    #!/usr/bin/env bash
    set -euo pipefail
    python3 - <<'PY'
    import yaml
    for p in [
        "packaging/flatpak/io.github.karanocave.ForgeCue.Gnome.yml",
        "packaging/flatpak/io.github.karanocave.ForgeCue.Kde.yml",
    ]:
        doc = yaml.safe_load(open(p, encoding="utf-8"))
        assert doc["id"].startswith("io.github.karanocave.ForgeCue.")
        assert doc["modules"]
        print("YAML OK:", p, doc["id"], doc["runtime"], doc["runtime-version"])
    PY

    flatpak remote-add --user --if-not-exists flathub https://dl.flathub.org/repo/flathub.flatpakrepo
    flatpak install --user -y flathub org.flatpak.Builder
    flatpak run --command=flatpak-builder-lint org.flatpak.Builder manifest \
      packaging/flatpak/io.github.karanocave.ForgeCue.Gnome.yml
    flatpak run --command=flatpak-builder-lint org.flatpak.Builder manifest \
      packaging/flatpak/io.github.karanocave.ForgeCue.Kde.yml
    flatpak run --command=flatpak-builder-lint org.flatpak.Builder appstream \
      apps/linux-gnome/data/io.forgecue.Gnome.metainfo.xml
    flatpak run --command=flatpak-builder-lint org.flatpak.Builder appstream \
      apps/linux-kde/data/org.forgecue.kde.metainfo.xml
