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
    @"{{just_executable()}}" _package-appimage gnome "{{version}}" "{{input}}" "{{output}}" "{{arch}}" "{{dry_run}}" "{{keep_appdir}}"

# Build self-updating Linux KDE Plasma 6 Velopack AppImage (debian:trixie)
[group('packaging')]
package-appimage-kde version input output arch="x64" dry_run="0" keep_appdir="0":
    @"{{just_executable()}}" _package-appimage kde "{{version}}" "{{input}}" "{{output}}" "{{arch}}" "{{dry_run}}" "{{keep_appdir}}"

# Shared Linux Velopack AppImage bundler for GNOME and KDE Plasma 6
[group('packaging')]
[private]
_package-appimage flavor version input output arch="x64" dry_run="0" keep_appdir="0":
    #!/usr/bin/env bash
    set -euo pipefail

    ROOT_DIR="{{justfile_directory()}}"
    FLAVOR="{{flavor}}"
    VER="{{version}}"
    VER="${VER#v}"
    INPUT="{{input}}"
    OUT_DIR="{{output}}"
    ARCH="{{arch}}"
    DRY_RUN="{{dry_run}}"
    KEEP_APPDIR="{{keep_appdir}}"

    die() { echo "error: $*" >&2; exit 1; }

    [[ -e "$INPUT" ]] || die "input path does not exist: $INPUT"
    case "$FLAVOR" in
      gnome|kde) ;;
      *) die "invalid AppImage flavor '$FLAVOR' (expected gnome or kde)" ;;
    esac
    case "$ARCH" in
      x64|arm64) ;;
      *) die "invalid arch '$ARCH' (expected x64 or arm64)" ;;
    esac

    WORK_DIR="$(mktemp -d "${TMPDIR:-/tmp}/forgecue-appimage-${FLAVOR}.XXXXXX")"
    trap 'rm -rf "$WORK_DIR"' EXIT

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

    LICENSE_SRC="$(find_first_file "$INPUT/LICENSE" "$ROOT_DIR/LICENSE" || true)"
    NOTICES_SRC="$(find_first_file "$INPUT/THIRD_PARTY_NOTICES.md" "$ROOT_DIR/THIRD_PARTY_NOTICES.md" || true)"
    mkdir -p "$OUT_DIR"

    REQUIRED_PATHS=()
    APPDIR_NAME=""
    VPK_ID=""
    VPK_EXE=""
    VPK_CHAN=""
    FLAVOR_LABEL=""

    if [[ "$FLAVOR" == "gnome" ]]; then
      APPDIR_NAME="ForgeCueGnome.AppDir"
      VPK_ID="ForgeCueGnome"
      VPK_EXE="forgecue-gnome"
      VPK_CHAN="linux-gnome-${ARCH}"
      FLAVOR_LABEL="GNOME"
      APPDIR="$WORK_DIR/$APPDIR_NAME"
      mkdir -p "$APPDIR/usr/bin" "$APPDIR/usr/lib" "$APPDIR/usr/share"

      if [[ -f "$INPUT" ]]; then
        BIN_SRC="$INPUT"
      else
        BIN_SRC="$(find_first_file "$INPUT/usr/bin/forgecue-gnome" "$INPUT/bin/forgecue-gnome" "$INPUT/forgecue-gnome" || true)"
      fi
      [[ -n "$BIN_SRC" ]] || die "could not locate 'forgecue-gnome' binary in $INPUT"

      DESKTOP_SRC="$(find_first_file "$INPUT/usr/share/applications/io.forgecue.Gnome.desktop" "$INPUT/share/applications/io.forgecue.Gnome.desktop" "$ROOT_DIR/apps/linux-gnome/data/io.forgecue.Gnome.desktop" || true)"
      METAINFO_SRC="$(find_first_file "$INPUT/usr/share/metainfo/io.forgecue.Gnome.metainfo.xml" "$INPUT/share/metainfo/io.forgecue.Gnome.metainfo.xml" "$ROOT_DIR/apps/linux-gnome/data/io.forgecue.Gnome.metainfo.xml" || true)"
      ICON_SVG_SRC="$(find_first_file "$INPUT/usr/share/icons/hicolor/scalable/apps/io.forgecue.Gnome.svg" "$INPUT/share/icons/hicolor/scalable/apps/io.forgecue.Gnome.svg" "$ROOT_DIR/apps/linux-gnome/data/icons/hicolor/scalable/apps/io.forgecue.Gnome.svg" || true)"
      [[ -n "$DESKTOP_SRC" ]] || die "missing io.forgecue.Gnome.desktop"
      [[ -n "$METAINFO_SRC" ]] || die "missing io.forgecue.Gnome.metainfo.xml"
      [[ -n "$ICON_SVG_SRC" ]] || die "missing io.forgecue.Gnome.svg"

      echo "==> Assembling ${APPDIR_NAME} (v${VER}, ${ARCH})..."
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

      render_icon_png "$ICON_SVG_SRC" "$APPDIR/io.forgecue.Gnome.png"
      install_file 0644 "$APPDIR/io.forgecue.Gnome.png" "$APPDIR/usr/share/icons/hicolor/256x256/apps/io.forgecue.Gnome.png"
      ln -sf "io.forgecue.Gnome.png" "$APPDIR/.DirIcon"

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

      REQUIRED_PATHS=(
        AppRun
        io.forgecue.Gnome.desktop
        io.forgecue.Gnome.png
        usr/bin/forgecue-gnome
        usr/share/applications/io.forgecue.Gnome.desktop
        usr/share/metainfo/io.forgecue.Gnome.metainfo.xml
        usr/share/icons/hicolor/scalable/apps/io.forgecue.Gnome.svg
      )
    else
      APPDIR_NAME="ForgeCueKde.AppDir"
      VPK_ID="ForgeCueKde"
      VPK_EXE="forgecue-kde"
      VPK_CHAN="linux-kde-${ARCH}"
      FLAVOR_LABEL="KDE"
      APPDIR="$WORK_DIR/$APPDIR_NAME"
      mkdir -p "$APPDIR/usr/bin" "$APPDIR/usr/lib/qt6/plugins" "$APPDIR/usr/lib/qt6/qml" "$APPDIR/usr/share"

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

      [[ -n "$BIN_SRC" ]] || die "could not locate 'forgecue-kde' binary in $INPUT"
      [[ -n "$CABI_SRC" ]] || die "could not locate 'libforgecue_cabi.so' in $INPUT"
      [[ -n "$DESKTOP_SRC" ]] || die "missing org.forgecue.kde.desktop"
      [[ -n "$METAINFO_SRC" ]] || die "missing org.forgecue.kde.metainfo.xml"
      [[ -n "$NOTIFYRC_SRC" ]] || die "missing forgecue.notifyrc"
      [[ -n "$ICON_SVG_SRC" ]] || die "missing org.forgecue.kde.svg"

      echo "==> Assembling ${APPDIR_NAME} (v${VER}, ${ARCH})..."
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

      REQUIRED_PATHS=(
        AppRun
        org.forgecue.kde.desktop
        org.forgecue.kde.png
        usr/bin/forgecue-kde
        usr/bin/qt.conf
        usr/lib/libforgecue_cabi.so
        usr/share/applications/org.forgecue.kde.desktop
        usr/share/metainfo/org.forgecue.kde.metainfo.xml
        usr/share/knotifications6/forgecue.notifyrc
        usr/share/icons/hicolor/scalable/apps/org.forgecue.kde.svg
      )
    fi

    for required in "${REQUIRED_PATHS[@]}"; do
      [[ -e "$APPDIR/$required" ]] || die "AppDir verification failed: missing $required"
    done

    if [[ "$KEEP_APPDIR" == "1" ]]; then
      rm -rf "${OUT_DIR:?}/${APPDIR_NAME}"
      cp -a "$APPDIR" "$OUT_DIR/$APPDIR_NAME"
    fi

    VPK_ARGS=(
      "[linux]" pack
      -u "$VPK_ID"
      -v "$VER"
      -p "$APPDIR"
      -e "$VPK_EXE"
      -r "linux-${ARCH}"
      -c "$VPK_CHAN"
      -o "$OUT_DIR"
      --packTitle "ForgeCue"
      --packAuthors "KaranocaVe"
    )

    if [[ "$DRY_RUN" == "1" ]]; then
      echo "==> [dry-run] ${APPDIR_NAME} verified cleanly."
      printf '==> [dry-run] Would execute: vpk'; printf ' %q' "${VPK_ARGS[@]}"; printf '\n'
      exit 0
    fi

    command -v mksquashfs >/dev/null 2>&1 || die "mksquashfs (squashfs-tools) is required to build AppImages"
    command -v vpk >/dev/null 2>&1 || die "Velopack CLI 'vpk' not found in PATH"

    echo "==> Packing Velopack ${FLAVOR_LABEL} AppImage (channel=${VPK_CHAN}, version=${VER})..."
    vpk "${VPK_ARGS[@]}"
    echo "==> Velopack ${FLAVOR_LABEL} AppImage output written to $OUT_DIR"

# Generate WinGet 1.12.0 multi-file manifests for KaranocaVe.ForgeCue and KaranocaVe.ForgeCue.CLI
[group('packaging')]
generate-winget version checksums="" output="" release_date="" sample="0" dry_run="0" repo="KaranocaVe/forgecue":
    cargo run --quiet --locked -p xtask -- generate-winget --version="{{version}}" --checksums="{{checksums}}" --output="{{output}}" --release-date="{{release_date}}" --sample="{{sample}}" --dry-run="{{dry_run}}" --repo="{{repo}}"

# Generate Scoop bucket manifests for forgecue (desktop portable) and forgecue-cli
[group('packaging')]
generate-scoop version checksums="" output="" sample="0" dry_run="0" repo="KaranocaVe/forgecue":
    cargo run --quiet --locked -p xtask -- generate-scoop --version="{{version}}" --checksums="{{checksums}}" --output="{{output}}" --sample="{{sample}}" --dry-run="{{dry_run}}" --repo="{{repo}}"

# Generate Arch Linux AUR PKGBUILD and .SRCINFO files for cli/gnome/kde -bin packages
[group('packaging')]
generate-aur version checksums output pkgrel="1":
    cargo run --quiet --locked -p xtask -- generate-aur --version="{{version}}" --checksums="{{checksums}}" --output="{{output}}" --pkgrel="{{pkgrel}}"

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
    "$JUST_BIN" kde-build distro build-kde stage-kde 1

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
