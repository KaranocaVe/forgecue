# Linux Native Frontends (GNOME 48 GTK 4/Libadwaita, KDE Plasma 6 Qt 6/Kirigami 6) & Nix Flake

# Validate GNOME desktop & AppStream metadata
[group('linux')]
gnome-check-metadata:
    desktop-file-validate apps/linux-gnome/data/io.forgecue.Gnome.desktop
    appstreamcli validate --no-net apps/linux-gnome/data/io.forgecue.Gnome.metainfo.xml

# Format check, strict Clippy, and unit/integration tests for Linux GNOME frontend
[group('linux')]
test-gnome: gnome-check-metadata
    cargo fmt --all -- --check
    cargo clippy -p forgecue-gnome --all-targets -- -D warnings -W clippy::cognitive_complexity
    cargo test -p forgecue-gnome

# Build release GNOME binary (locked)
[group('linux')]
build-gnome:
    cargo build -p forgecue-gnome --release --locked

# Stage GNOME release directory (bin, desktop, metainfo, icon, licenses)
[group('linux')]
gnome-stage version stage_root="stage-gnome":
    #!/usr/bin/env bash
    set -euo pipefail
    VER="{{version}}"
    VER="${VER#v}"
    STAGE="{{stage_root}}/forgecue-gnome-${VER}-linux-x86_64"
    rm -rf "$STAGE"
    install -Dm755 target/release/forgecue-gnome "$STAGE/bin/forgecue-gnome"
    strip --strip-unneeded "$STAGE/bin/forgecue-gnome" || true
    install -Dm644 apps/linux-gnome/data/io.forgecue.Gnome.desktop "$STAGE/share/applications/io.forgecue.Gnome.desktop"
    install -Dm644 apps/linux-gnome/data/io.forgecue.Gnome.metainfo.xml "$STAGE/share/metainfo/io.forgecue.Gnome.metainfo.xml"
    install -Dm644 apps/linux-gnome/data/icons/hicolor/scalable/apps/io.forgecue.Gnome.svg "$STAGE/share/icons/hicolor/scalable/apps/io.forgecue.Gnome.svg"
    while IFS= read -r lang; do
      lang="${lang%%#*}"
      lang="$(printf '%s' "$lang" | tr -d '[:space:]')"
      [[ -z "$lang" ]] && continue
      mkdir -p "$STAGE/share/locale/$lang/LC_MESSAGES"
      msgfmt --check -o "$STAGE/share/locale/$lang/LC_MESSAGES/forgecue-gnome.mo" \
        "apps/linux-gnome/po/$lang.po"
    done < apps/linux-gnome/po/LINGUAS
    install -Dm644 LICENSE "$STAGE/LICENSE"
    install -Dm644 THIRD_PARTY_NOTICES.md "$STAGE/THIRD_PARTY_NOTICES.md"
    echo "==> Staged GNOME release tree at $STAGE"

# Validate KDE Plasma 6 desktop & AppStream metadata
[group('linux')]
kde-check-metadata:
    desktop-file-validate apps/linux-kde/data/org.forgecue.kde.desktop
    appstreamcli validate --no-net apps/linux-kde/data/org.forgecue.kde.metainfo.xml

# Download SHA-256 verified Velopack C library for Linux KDE AppImage builds
[group('linux')]
[private]
kde-fetch-velopack-libc dest="/tmp/velopack_libc":
    #!/usr/bin/env bash
    set -euo pipefail
    EXPECTED_SHA256="73c727362cc615d0423f434f949431818f7dbd85acadc7c301a58e5cdc2a3881"
    mkdir -p "{{dest}}"
    if [[ ! -f "{{dest}}/velopack_libc_linux_x64_gnu.so" ]]; then
      curl -fsSL "https://github.com/velopack/velopack/releases/download/${VELOPACK_VERSION}/velopack_libc_${VELOPACK_VERSION}.zip" \
        -o "{{dest}}/velopack_libc.zip"
      echo "${EXPECTED_SHA256}  {{dest}}/velopack_libc.zip" | sha256sum -c -
      unzip -qo "{{dest}}/velopack_libc.zip" -d "{{dest}}"
      rm -f "{{dest}}/velopack_libc.zip"
    fi

# Build, CTest, install-stage, and verify ELF linkage for KDE Plasma 6 (mode: distro | velopack)
[group('linux')]
kde-build mode="distro" build_dir="build-kde" stage_dir="stage-kde" run_tests="1":
    #!/usr/bin/env bash
    set -euo pipefail

    CMAKE_ARGS=(
      -S apps/linux-kde
      -B "{{build_dir}}"
      -G Ninja
      -DCMAKE_BUILD_TYPE=Release
      -DCMAKE_INSTALL_PREFIX=/usr
      -DCMAKE_INSTALL_LIBDIR=lib
      -DFORGECUE_CABI_LIB_DIR="$PWD/target/release"
      -DFORGECUE_CABI_INCLUDE_DIR="$PWD/crates/forgecue-cabi/include"
    )

    if [[ "{{mode}}" == "velopack" ]]; then
      "{{just_executable()}}" kde-fetch-velopack-libc /tmp/velopack_libc
      CMAKE_ARGS+=(-DFORGECUE_ENABLE_VELOPACK=ON -DVELOPACK_LIBC_DIR=/tmp/velopack_libc)
    else
      CMAKE_ARGS+=(-DFORGECUE_ENABLE_VELOPACK=OFF)
    fi

    if command -v ccache >/dev/null 2>&1; then
      export CCACHE_BASEDIR="$PWD"
      export CCACHE_NOHASHDIR=1
      CMAKE_ARGS+=(
        -DCMAKE_C_COMPILER_LAUNCHER=ccache
        -DCMAKE_CXX_COMPILER_LAUNCHER=ccache
      )
    fi

    if command -v mold >/dev/null 2>&1; then
      CMAKE_ARGS+=(
        -DCMAKE_EXE_LINKER_FLAGS=-fuse-ld=mold
        -DCMAKE_SHARED_LINKER_FLAGS=-fuse-ld=mold
      )
    fi

    if [[ "{{run_tests}}" != "1" ]]; then
      CMAKE_ARGS+=(-DBUILD_TESTING=OFF)
    fi

    cmake "${CMAKE_ARGS[@]}"
    cmake --build "{{build_dir}}"

    if [[ "{{run_tests}}" == "1" ]]; then
      if command -v dbus-run-session >/dev/null 2>&1 && command -v xvfb-run >/dev/null 2>&1; then
        dbus-run-session -- xvfb-run -a env QT_QPA_PLATFORM=offscreen \
          ctest --test-dir "{{build_dir}}" --output-on-failure -V
      else
        QT_QPA_PLATFORM=offscreen ctest --test-dir "{{build_dir}}" --output-on-failure -V
      fi
    fi

    if [[ -n "{{stage_dir}}" ]]; then
      rm -rf "{{stage_dir}}"
      DESTDIR="$PWD/{{stage_dir}}" cmake --install "{{build_dir}}"
      readelf -d "{{stage_dir}}/usr/bin/forgecue-kde" | grep -E 'RUNPATH|RPATH'
      test -f "{{stage_dir}}/usr/lib/libforgecue_cabi.so"
      test -f "{{stage_dir}}/usr/share/locale/zh_CN/LC_MESSAGES/forgecue-kde.mo"
      test -f "{{stage_dir}}/usr/share/locale/ja/LC_MESSAGES/forgecue-kde.mo"
      if [[ "{{mode}}" == "velopack" ]]; then
        test -f "{{stage_dir}}/usr/lib/velopack_libc_linux_x64_gnu.so"
      fi
      LDD_OUT="$(ldd "{{stage_dir}}/usr/bin/forgecue-kde")"
      if grep -q 'not found' <<< "$LDD_OUT"; then
        echo "ERROR: unresolved library in staged forgecue-kde ({{mode}} mode)" >&2
        printf '%s\n' "$LDD_OUT"
        exit 1
      fi
    fi

# Build and test Linux KDE Plasma 6 frontend (distro mode)
[group('linux')]
test-kde: build-cabi kde-check-metadata (kde-build "distro" "build-kde" "stage-kde" "1")

# Verify Nix flake checks and build CLI, GNOME, and/or KDE derivations (target: all | cli | gnome | kde)
[group('linux')]
nix-verify target="all":
    #!/usr/bin/env bash
    set -euo pipefail
    TARGET="{{target}}"
    NIX_BUILD_ARGS=(--no-eval-cache --print-build-logs --no-link)

    case "$TARGET" in
      all)
        nix flake check --no-build --no-eval-cache --print-build-logs
        if [[ -n "${CI:-}" ]]; then
          NIX_BUILD_ARGS+=(--max-jobs 2 --cores 2)
        fi
        nix build "${NIX_BUILD_ARGS[@]}" \
          .#checks.x86_64-linux.metadata-validation \
          .#forgecue-cli \
          .#forgecue-gnome \
          .#forgecue-kde
        CLI_OUT="$(nix path-info --no-eval-cache .#forgecue-cli)"
        GNOME_OUT="$(nix path-info --no-eval-cache .#forgecue-gnome)"
        KDE_OUT="$(nix path-info --no-eval-cache .#forgecue-kde)"
        "$CLI_OUT/bin/forgecue" --version
        test -x "$GNOME_OUT/bin/forgecue-gnome"
        test -x "$KDE_OUT/bin/forgecue-kde"
        ;;
      cli)
        nix flake check --no-build --no-eval-cache --print-build-logs
        nix build "${NIX_BUILD_ARGS[@]}" \
          .#checks.x86_64-linux.metadata-validation \
          .#forgecue-cli
        CLI_OUT="$(nix path-info --no-eval-cache .#forgecue-cli)"
        "$CLI_OUT/bin/forgecue" --version
        ;;
      gnome)
        nix build "${NIX_BUILD_ARGS[@]}" .#forgecue-gnome
        GNOME_OUT="$(nix path-info --no-eval-cache .#forgecue-gnome)"
        test -x "$GNOME_OUT/bin/forgecue-gnome"
        ;;
      kde)
        nix build "${NIX_BUILD_ARGS[@]}" .#forgecue-kde
        KDE_OUT="$(nix path-info --no-eval-cache .#forgecue-kde)"
        test -x "$KDE_OUT/bin/forgecue-kde"
        ;;
      *)
        echo "error: unknown nix-verify target '$TARGET' (expected: all | cli | gnome | kde)" >&2
        exit 1
        ;;
    esac
