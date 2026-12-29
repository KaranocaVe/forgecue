# macOS Swift FFI Bindings, Native App Build, Verification, Sparkle Appcast, and Notarization

# Build forgecue-ffi and generate deterministic Swift bindings + ForgeCueFFI.xcframework
[group('macos')]
swift-bindings profile=env("FORGECUE_BUILD_PROFILE", "debug") universal=env("FORGECUE_UNIVERSAL", "0"):
    #!/usr/bin/env bash
    set -euo pipefail
    shopt -s nullglob

    ROOT_DIR="{{justfile_directory()}}"
    PROFILE="{{profile}}"
    UNIVERSAL="{{universal}}"
    TARGET_SUBDIR="debug"
    CARGO_PROFILE_ARGS=()

    if [[ "$PROFILE" == "release" ]]; then
      TARGET_SUBDIR="release"
      CARGO_PROFILE_ARGS=(--release)
    fi

    cd "$ROOT_DIR"
    export MACOSX_DEPLOYMENT_TARGET="${MACOSX_DEPLOYMENT_TARGET:-15.0}"

    ensure_xcode() {
      if xcodebuild -version >/dev/null 2>&1; then
        return 0
      fi
      if [[ -d "/Applications/Xcode.app/Contents/Developer" ]]; then
        export DEVELOPER_DIR="/Applications/Xcode.app/Contents/Developer"
        return 0
      fi
      local candidates=(/Applications/Xcode*.app/Contents/Developer)
      if (( ${#candidates[@]} > 0 )); then
        export DEVELOPER_DIR="${candidates[${#candidates[@]}-1]}"
        return 0
      fi
      echo "error: xcodebuild not found; install Xcode or set DEVELOPER_DIR" >&2
      exit 1
    }

    if [[ "$UNIVERSAL" == "1" ]]; then
      echo "==> Building universal forgecue-ffi ($PROFILE, arm64 + x86_64, MACOSX_DEPLOYMENT_TARGET=$MACOSX_DEPLOYMENT_TARGET)..."
      cargo build --locked -p forgecue-ffi \
        --target aarch64-apple-darwin \
        --target x86_64-apple-darwin \
        ${CARGO_PROFILE_ARGS[@]+"${CARGO_PROFILE_ARGS[@]}"}

      UNIVERSAL_DIR="$ROOT_DIR/target/universal-$TARGET_SUBDIR"
      mkdir -p "$UNIVERSAL_DIR"
      STATIC_LIB="$UNIVERSAL_DIR/libforgecue_ffi.a"
      lipo -create \
        "$ROOT_DIR/target/aarch64-apple-darwin/$TARGET_SUBDIR/libforgecue_ffi.a" \
        "$ROOT_DIR/target/x86_64-apple-darwin/$TARGET_SUBDIR/libforgecue_ffi.a" \
        -output "$STATIC_LIB"

      if [[ "$(uname -m)" == "arm64" ]]; then
        DYLIB="$ROOT_DIR/target/aarch64-apple-darwin/$TARGET_SUBDIR/libforgecue_ffi.dylib"
      else
        DYLIB="$ROOT_DIR/target/x86_64-apple-darwin/$TARGET_SUBDIR/libforgecue_ffi.dylib"
      fi
    else
      echo "==> Building forgecue-ffi ($PROFILE, MACOSX_DEPLOYMENT_TARGET=$MACOSX_DEPLOYMENT_TARGET)..."
      cargo build --locked -p forgecue-ffi ${CARGO_PROFILE_ARGS[@]+"${CARGO_PROFILE_ARGS[@]}"}

      LIB_DIR="$ROOT_DIR/target/$TARGET_SUBDIR"
      STATIC_LIB="$LIB_DIR/libforgecue_ffi.a"
      DYLIB="$LIB_DIR/libforgecue_ffi.dylib"
    fi

    [[ -f "$STATIC_LIB" ]] || { echo "error: static library not found at $STATIC_LIB" >&2; exit 1; }

    TMP_GEN="$(mktemp -d "${TMPDIR:-/tmp}/forgecue-uniffi.XXXXXX")"
    trap 'rm -rf "$TMP_GEN"' EXIT

    echo "==> Generating Swift bindings via uniffi-bindgen..."
    cargo run --locked -p forgecue-ffi --features bindgen-cli --bin uniffi-bindgen \
      ${CARGO_PROFILE_ARGS[@]+"${CARGO_PROFILE_ARGS[@]}"} -- \
      generate \
      --library "$DYLIB" \
      --language swift \
      --out-dir "$TMP_GEN"

    SWIFT_PKG="$ROOT_DIR/bindings/swift"
    GEN_SWIFT_DIR="$SWIFT_PKG/Sources/ForgeCueFFI/Generated"
    HEADERS_DIR="$TMP_GEN/headers"
    XCFRAMEWORK_OUT="$SWIFT_PKG/Frameworks/ForgeCueFFI.xcframework"

    rm -rf "$GEN_SWIFT_DIR" "$HEADERS_DIR" "$XCFRAMEWORK_OUT"
    mkdir -p "$GEN_SWIFT_DIR" "$HEADERS_DIR" "$SWIFT_PKG/Frameworks"

    SWIFT_FILES=("$TMP_GEN"/*.swift)
    HEADER_FILES=("$TMP_GEN"/*.h)
    MODULEMAP_FILES=("$TMP_GEN"/*.modulemap)

    if (( ${#SWIFT_FILES[@]} == 0 || ${#MODULEMAP_FILES[@]} == 0 )); then
      echo "error: expected generated Swift bindings and modulemap in $TMP_GEN" >&2
      exit 1
    fi

    cp "${SWIFT_FILES[@]}" "$GEN_SWIFT_DIR/"
    if (( ${#HEADER_FILES[@]} > 0 )); then
      cp "${HEADER_FILES[@]}" "$HEADERS_DIR/"
    fi
    cp "${MODULEMAP_FILES[0]}" "$HEADERS_DIR/module.modulemap"

    ensure_xcode

    echo "==> Packaging ForgeCueFFI.xcframework..."
    xcodebuild -create-xcframework \
      -library "$STATIC_LIB" \
      -headers "$HEADERS_DIR" \
      -output "$XCFRAMEWORK_OUT"

    echo "==> Swift bindings and XCFramework ready at $SWIFT_PKG"

# Alias for swift-bindings
[group('macos')]
generate-bindings profile=env("FORGECUE_BUILD_PROFILE", "debug") universal=env("FORGECUE_UNIVERSAL", "0"):
    @"{{just_executable()}}" swift-bindings "{{profile}}" "{{universal}}"

# Test Swift bindings against Rust FFI (builds bindings automatically if absent)
[group('macos')]
test-ffi-swift:
    #!/usr/bin/env bash
    set -euo pipefail
    if [[ ! -d bindings/swift/Frameworks/ForgeCueFFI.xcframework ]]; then
      "{{just_executable()}}" swift-bindings debug 0
    fi
    swift test --package-path bindings/swift

# Test native macOS application (Swift Testing suite, warnings as errors)
[group('macos')]
test-macos:
    #!/usr/bin/env bash
    set -euo pipefail
    shopt -s nullglob
    if ! xcodebuild -version >/dev/null 2>&1; then
      if [[ -d "/Applications/Xcode.app/Contents/Developer" ]]; then
        export DEVELOPER_DIR="/Applications/Xcode.app/Contents/Developer"
      else
        XCODE_CANDIDATES=(/Applications/Xcode*.app/Contents/Developer)
        if (( ${#XCODE_CANDIDATES[@]} > 0 )); then
          export DEVELOPER_DIR="${XCODE_CANDIDATES[${#XCODE_CANDIDATES[@]}-1]}"
        fi
      fi
    fi
    if [[ ! -d bindings/swift/Frameworks/ForgeCueFFI.xcframework ]]; then
      "{{just_executable()}}" swift-bindings debug 0
    fi
    swift test --package-path apps/macos -Xswiftc -warnings-as-errors

# Build native macOS application bundle (dist/ForgeCue.app) and optional DMG
[group('macos')]
build-macos profile=env("FORGECUE_BUILD_PROFILE", "release") universal=env("FORGECUE_UNIVERSAL", "0") create_dmg=env("FORGECUE_CREATE_DMG", "0") version=env("FORGECUE_VERSION", "") skip_bindings="0":
    #!/usr/bin/env bash
    set -euo pipefail
    shopt -s nullglob

    ROOT_DIR="{{justfile_directory()}}"
    JUST_BIN="{{just_executable()}}"
    VERSION="{{version}}"
    VERSION="${VERSION#v}"
    if [[ -z "$VERSION" ]]; then
      VERSION="$("$JUST_BIN" version)"
    fi
    BUILD_PROFILE="{{profile}}"
    UNIVERSAL="{{universal}}"
    CREATE_DMG="{{create_dmg}}"
    SKIP_BINDINGS="{{skip_bindings}}"
    DEPLOY_TARGET="${MACOSX_DEPLOYMENT_TARGET:-15.0}"

    DISABLE_SPARKLE="${FORGECUE_DISABLE_SPARKLE:-0}"
    SPARKLE_FEED_URL="${FORGECUE_SPARKLE_FEED_URL:-https://karanocave.github.io/forgecue/macos/appcast.xml}"
    SPARKLE_ED_KEY="${FORGECUE_SPARKLE_ED_KEY:-uSVkv0tNnoaLzkfnQNAXbPAayMHpwTnIYNMFhzpEhA0=}"

    export MACOSX_DEPLOYMENT_TARGET="$DEPLOY_TARGET"

    if ! xcodebuild -version >/dev/null 2>&1; then
      if [[ -d "/Applications/Xcode.app/Contents/Developer" ]]; then
        export DEVELOPER_DIR="/Applications/Xcode.app/Contents/Developer"
      else
        XCODE_CANDIDATES=(/Applications/Xcode*.app/Contents/Developer)
        if (( ${#XCODE_CANDIDATES[@]} > 0 )); then
          export DEVELOPER_DIR="${XCODE_CANDIDATES[${#XCODE_CANDIDATES[@]}-1]}"
        else
          echo "error: xcodebuild not found; install Xcode or set DEVELOPER_DIR" >&2
          exit 1
        fi
      fi
    fi

    TMP_WORK="$(mktemp -d "${TMPDIR:-/tmp}/forgecue-build.XXXXXX")"
    trap 'rm -rf "$TMP_WORK"' EXIT

    if [[ "$SKIP_BINDINGS" == "1" && -d "$ROOT_DIR/bindings/swift/Frameworks/ForgeCueFFI.xcframework" ]]; then
      echo "==> Step 1: Reusing prebuilt ForgeCueFFI.xcframework (skip_bindings=1)..."
    else
      echo "==> Step 1: Build Rust FFI & XCFramework ($BUILD_PROFILE, universal=$UNIVERSAL, target=$DEPLOY_TARGET)..."
      MACOSX_DEPLOYMENT_TARGET="$DEPLOY_TARGET" "$JUST_BIN" swift-bindings "$BUILD_PROFILE" "$UNIVERSAL"
    fi

    echo "==> Step 2: Build native Swift macOS app ($BUILD_PROFILE, universal=$UNIVERSAL)..."
    cd "$ROOT_DIR/apps/macos"
    SDK_VERSION="$(xcrun --show-sdk-version)"
    echo "==> Linking against macOS SDK ${SDK_VERSION} (deployment target ${DEPLOY_TARGET})"
    SWIFT_CFG_ARGS=(
      -Xlinker -platform_version -Xlinker macos -Xlinker "$DEPLOY_TARGET" -Xlinker "$SDK_VERSION"
      -Xlinker -rpath -Xlinker @executable_path/../Frameworks
    )
    if [[ "$BUILD_PROFILE" == "release" ]]; then
      SWIFT_CFG_ARGS+=(-c release)
    fi

    if [[ "$UNIVERSAL" == "1" ]]; then
      UNIV_BIN_DIR="$TMP_WORK/swift-universal"
      mkdir -p "$UNIV_BIN_DIR"

      swift build ${SWIFT_CFG_ARGS[@]+"${SWIFT_CFG_ARGS[@]}"} --arch arm64
      ARM_BIN_DIR="$(swift build ${SWIFT_CFG_ARGS[@]+"${SWIFT_CFG_ARGS[@]}"} --arch arm64 --show-bin-path)"
      cp "$ARM_BIN_DIR/ForgeCue" "$UNIV_BIN_DIR/ForgeCue-arm64"
      if [[ -d "$ARM_BIN_DIR/ForgeCueMacOS_ForgeCueAppCore.bundle" ]]; then
        cp -R "$ARM_BIN_DIR/ForgeCueMacOS_ForgeCueAppCore.bundle" "$UNIV_BIN_DIR/"
      fi

      swift build ${SWIFT_CFG_ARGS[@]+"${SWIFT_CFG_ARGS[@]}"} --arch x86_64
      X86_BIN_DIR="$(swift build ${SWIFT_CFG_ARGS[@]+"${SWIFT_CFG_ARGS[@]}"} --arch x86_64 --show-bin-path)"
      cp "$X86_BIN_DIR/ForgeCue" "$UNIV_BIN_DIR/ForgeCue-x86_64"

      BIN_PATH="$UNIV_BIN_DIR/ForgeCue"
      lipo -create "$UNIV_BIN_DIR/ForgeCue-arm64" "$UNIV_BIN_DIR/ForgeCue-x86_64" -output "$BIN_PATH"
      RES_BUNDLE="$UNIV_BIN_DIR/ForgeCueMacOS_ForgeCueAppCore.bundle"
    else
      swift build ${SWIFT_CFG_ARGS[@]+"${SWIFT_CFG_ARGS[@]}"}
      BIN_DIR="$(swift build ${SWIFT_CFG_ARGS[@]+"${SWIFT_CFG_ARGS[@]}"} --show-bin-path)"
      BIN_PATH="$BIN_DIR/ForgeCue"
      RES_BUNDLE="$BIN_DIR/ForgeCueMacOS_ForgeCueAppCore.bundle"
    fi

    echo "==> Step 3: Assemble ForgeCue.app bundle (v${VERSION})..."
    DIST_DIR="$ROOT_DIR/dist"
    APP_BUNDLE="$DIST_DIR/ForgeCue.app"
    rm -rf "$APP_BUNDLE"
    mkdir -p "$APP_BUNDLE/Contents/MacOS" "$APP_BUNDLE/Contents/Resources" "$APP_BUNDLE/Contents/Frameworks"

    cp "$BIN_PATH" "$APP_BUNDLE/Contents/MacOS/ForgeCue"
    if [[ "$BUILD_PROFILE" == "release" ]]; then
      strip -x "$APP_BUNDLE/Contents/MacOS/ForgeCue" || true
    fi

    SPARKLE_FRAMEWORK="$(find "$ROOT_DIR/apps/macos/.build/artifacts" \
      -path '*/Sparkle.xcframework/macos-arm64_x86_64/Sparkle.framework' \
      -type d -print -quit 2>/dev/null || true)"
    if [[ -z "$SPARKLE_FRAMEWORK" || ! -d "$SPARKLE_FRAMEWORK" ]]; then
      echo "error: Sparkle.framework not found under $ROOT_DIR/apps/macos/.build/artifacts" >&2
      exit 1
    fi
    SPARKLE_EMBED="$APP_BUNDLE/Contents/Frameworks/Sparkle.framework"
    ditto "$SPARKLE_FRAMEWORK" "$SPARKLE_EMBED"
    echo "==> Embedded Sparkle.framework from $SPARKLE_FRAMEWORK"

    cp "$ROOT_DIR/LICENSE" "$APP_BUNDLE/Contents/Resources/LICENSE"
    cp "$ROOT_DIR/THIRD_PARTY_NOTICES.md" "$APP_BUNDLE/Contents/Resources/THIRD_PARTY_NOTICES.md"

    if [[ -d "$RES_BUNDLE" ]]; then
      cp -R "$RES_BUNDLE" "$APP_BUNDLE/Contents/Resources/"
    else
      echo "error: expected SwiftPM resource bundle not found at $RES_BUNDLE" >&2
      exit 1
    fi

    # Create top-level <lang>.lproj directories so AppKit standard macOS menus and dialogs localize natively.
    MACOS_LOCALIZATIONS=(en zh-Hans zh-Hant ja ko de fr es pt-BR ru it pl)
    for lang in "${MACOS_LOCALIZATIONS[@]}"; do
      mkdir -p "$APP_BUNDLE/Contents/Resources/${lang}.lproj"
    done

    ICON_COMPOSER_SRC="$ROOT_DIR/apps/macos/Assets/AppIcon.icon"
    XCASSETS_SRC="$ROOT_DIR/apps/macos/Assets/Assets.xcassets"
    TMP_ICON_PLIST="$TMP_WORK/icon.plist"

    if [[ -d "$ICON_COMPOSER_SRC" ]] && xcrun actool "$ICON_COMPOSER_SRC" \
      --compile "$APP_BUNDLE/Contents/Resources" \
      --platform macosx \
      --minimum-deployment-target "$DEPLOY_TARGET" \
      --app-icon AppIcon \
      --output-partial-info-plist "$TMP_ICON_PLIST" \
      --output-format human-readable-text >/dev/null 2>&1; then
      echo "==> Compiled layered macOS 26+ Liquid Glass AppIcon.icon -> Assets.car + AppIcon.icns"
    elif [[ -d "$XCASSETS_SRC" ]] && xcrun actool "$XCASSETS_SRC" \
      --compile "$APP_BUNDLE/Contents/Resources" \
      --platform macosx \
      --minimum-deployment-target "$DEPLOY_TARGET" \
      --app-icon AppIcon \
      --output-partial-info-plist "$TMP_ICON_PLIST" \
      --output-format human-readable-text >/dev/null 2>&1; then
      echo "==> Compiled Assets.xcassets -> Assets.car + AppIcon.icns (Xcode 16 compatible)"
    elif [[ -f "$ROOT_DIR/assets/ForgeCue.icns" ]]; then
      cp "$ROOT_DIR/assets/ForgeCue.icns" "$APP_BUNDLE/Contents/Resources/AppIcon.icns"
      echo "==> Copied fallback AppIcon.icns"
    fi

    SPARKLE_PLIST_BLOCK=""
    if [[ "$DISABLE_SPARKLE" != "1" ]]; then
      SPARKLE_PLIST_BLOCK="$(cat <<EOF
        <key>SUFeedURL</key>
        <string>${SPARKLE_FEED_URL}</string>
        <key>SUPublicEDKey</key>
        <string>${SPARKLE_ED_KEY}</string>
        <key>SUEnableAutomaticChecks</key>
        <true/>
        <key>SUAutomaticallyUpdate</key>
        <false/>
        <key>SUVerifyUpdateBeforeExtraction</key>
        <true/>
        <key>SUAllowsPackageUpdates</key>
        <false/>
    EOF
    )"
    fi

    cat > "$APP_BUNDLE/Contents/Info.plist" <<EOF
    <?xml version="1.0" encoding="UTF-8"?>
    <!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
    <plist version="1.0">
    <dict>
        <key>CFBundleDevelopmentRegion</key>
        <string>en</string>
        <key>CFBundleLocalizations</key>
        <array>
            <string>en</string>
            <string>zh-Hans</string>
            <string>zh-Hant</string>
            <string>ja</string>
            <string>ko</string>
            <string>de</string>
            <string>fr</string>
            <string>es</string>
            <string>pt-BR</string>
            <string>ru</string>
            <string>it</string>
            <string>pl</string>
        </array>
        <key>CFBundleDisplayName</key>
        <string>ForgeCue</string>
        <key>CFBundleExecutable</key>
        <string>ForgeCue</string>
        <key>CFBundleIconFile</key>
        <string>AppIcon</string>
        <key>CFBundleIconName</key>
        <string>AppIcon</string>
        <key>CFBundleIdentifier</key>
        <string>io.forgecue.app</string>
        <key>CFBundleInfoDictionaryVersion</key>
        <string>6.0</string>
        <key>CFBundleName</key>
        <string>ForgeCue</string>
        <key>CFBundlePackageType</key>
        <string>APPL</string>
        <key>CFBundleShortVersionString</key>
        <string>${VERSION}</string>
        <key>CFBundleVersion</key>
        <string>${VERSION}</string>
        <key>LSMinimumSystemVersion</key>
        <string>${DEPLOY_TARGET}</string>
        <key>LSUIElement</key>
        <true/>
        <key>NSUserNotificationAlertStyle</key>
        <string>banner</string>
        <key>NSPrincipalClass</key>
        <string>NSApplication</string>
        <key>NSHighResolutionCapable</key>
        <true/>
    ${SPARKLE_PLIST_BLOCK}
    </dict>
    </plist>
    EOF

    SPARKLE_VER="$SPARKLE_EMBED/Versions/B"
    [[ -d "$SPARKLE_VER" ]] || { echo "error: expected Sparkle.framework/Versions/B not found at $SPARKLE_VER" >&2; exit 1; }

    if [[ -n "${APPLE_CODESIGN_IDENTITY:-}" ]]; then
      echo "==> Signing inside-out with Developer ID identity: $APPLE_CODESIGN_IDENTITY"
      CODESIGN_BASE=(--force --options runtime --timestamp --sign "$APPLE_CODESIGN_IDENTITY")
    else
      echo "==> Signing inside-out with ad-hoc signature (set APPLE_CODESIGN_IDENTITY for Developer ID)"
      CODESIGN_BASE=(--force --sign -)
    fi

    codesign "${CODESIGN_BASE[@]}" "$SPARKLE_VER/XPCServices/Installer.xpc"
    codesign "${CODESIGN_BASE[@]}" --preserve-metadata=entitlements "$SPARKLE_VER/XPCServices/Downloader.xpc"
    codesign "${CODESIGN_BASE[@]}" "$SPARKLE_VER/Autoupdate"
    codesign "${CODESIGN_BASE[@]}" "$SPARKLE_VER/Updater.app"
    codesign "${CODESIGN_BASE[@]}" "$SPARKLE_EMBED"
    codesign "${CODESIGN_BASE[@]}" "$APP_BUNDLE"

    echo "==> Step 4: Verify Info.plist, rpath, and code signatures..."
    plutil -lint "$APP_BUNDLE/Contents/Info.plist"
    OTOOL_LOAD_CMDS="$(otool -l "$APP_BUNDLE/Contents/MacOS/ForgeCue")"
    if ! grep -Fq '@executable_path/../Frameworks' <<< "$OTOOL_LOAD_CMDS"; then
      echo "error: missing @executable_path/../Frameworks rpath in $APP_BUNDLE/Contents/MacOS/ForgeCue" >&2
      exit 1
    fi
    codesign --verify --strict "$SPARKLE_EMBED"
    codesign --verify --strict "$APP_BUNDLE"

    echo "==> Built native macOS bundle: $APP_BUNDLE"
    du -sh "$APP_BUNDLE"

    if [[ "$CREATE_DMG" == "1" ]]; then
      DMG_OUT="$DIST_DIR/ForgeCue-${VERSION}-macos.dmg"
      DMG_STAGE="$TMP_WORK/dmg-stage"
      rm -rf "$DMG_STAGE" "$DMG_OUT"
      mkdir -p "$DMG_STAGE"
      ditto "$APP_BUNDLE" "$DMG_STAGE/ForgeCue.app"
      ln -s /Applications "$DMG_STAGE/Applications"
      hdiutil create -volname "ForgeCue" -srcfolder "$DMG_STAGE" -ov -format UDZO "$DMG_OUT"
      if [[ -n "${APPLE_CODESIGN_IDENTITY:-}" ]]; then
        codesign --force --timestamp --sign "$APPLE_CODESIGN_IDENTITY" "$DMG_OUT"
      fi
      echo "==> Created DMG: $DMG_OUT"
    fi

# Verify built macOS ForgeCue.app bundle (and optionally mount-test a DMG)
[group('macos')]
verify-macos app="dist/ForgeCue.app" verify_dmg="0":
    #!/usr/bin/env bash
    set -euo pipefail

    APP="{{app}}"
    PLIST="$APP/Contents/Info.plist"

    plutil -lint "$PLIST"
    test "$(plutil -extract CFBundleIdentifier raw "$PLIST")" = "io.forgecue.app"
    test "$(plutil -extract SUFeedURL raw "$PLIST")" = "https://karanocave.github.io/forgecue/macos/appcast.xml"
    test "$(plutil -extract SUPublicEDKey raw "$PLIST")" = "uSVkv0tNnoaLzkfnQNAXbPAayMHpwTnIYNMFhzpEhA0="
    test -d "$APP/Contents/Frameworks/Sparkle.framework"
    OTOOL_LIBS="$(otool -L "$APP/Contents/MacOS/ForgeCue")"
    OTOOL_CMDS="$(otool -l "$APP/Contents/MacOS/ForgeCue")"
    grep -Fq '@rpath/Sparkle.framework/Versions/B/Sparkle' <<< "$OTOOL_LIBS"
    grep -Fq '@executable_path/../Frameworks' <<< "$OTOOL_CMDS"
    codesign --verify --deep --strict "$APP"
    test -f "$APP/Contents/Resources/LICENSE"
    test -f "$APP/Contents/Resources/THIRD_PARTY_NOTICES.md"
    test -d "$APP/Contents/Resources/ForgeCueMacOS_ForgeCueAppCore.bundle"

    LOC_XML="$(plutil -extract CFBundleLocalizations xml1 -o - "$PLIST")"
    for lang in en zh-Hans zh-Hant ja ko de fr es pt-BR ru it pl; do
      grep -Fq "<string>${lang}</string>" <<< "$LOC_XML"
      test -d "$APP/Contents/Resources/${lang}.lproj"
    done

    if strings "$APP/Contents/MacOS/ForgeCue" | grep -F 'could not load resource bundle' >/dev/null; then
      echo "error: binary embeds SwiftPM resource_bundle_accessor (crashes outside build dir)" >&2
      exit 1
    fi

    if [[ "{{verify_dmg}}" == "1" ]]; then
      DMG="$(ls dist/ForgeCue-*-macos.dmg | head -n 1)"
      test -f "$DMG"
      MOUNT_DIR="$(mktemp -d)"
      trap 'hdiutil detach "$MOUNT_DIR" -force >/dev/null 2>&1 || true; rm -rf "$MOUNT_DIR"' EXIT
      hdiutil attach "$DMG" -nobrowse -readonly -mountpoint "$MOUNT_DIR"
      test -d "$MOUNT_DIR/ForgeCue.app"
      test -L "$MOUNT_DIR/Applications"
      codesign --verify --deep --strict "$MOUNT_DIR/ForgeCue.app"
      hdiutil detach "$MOUNT_DIR"
    fi
    echo "==> Verified macOS app bundle cleanly: $APP"

# Generate or update Sparkle 2 macOS appcast.xml (reads SPARKLE_EDDSA_PRIVATE_KEY from env)
[group('macos')]
generate-appcast version dmg output existing="" sign_update_bin="" feed_url="https://karanocave.github.io/forgecue/macos/appcast.xml" min_system_version="15.0" max_items="10":
    #!/usr/bin/env bash
    set -euo pipefail

    ROOT_DIR="{{justfile_directory()}}"
    SPARKLE_VERSION="2.11.1"
    SPARKLE_SPM_ZIP_URL="https://github.com/sparkle-project/Sparkle/releases/download/${SPARKLE_VERSION}/Sparkle-for-Swift-Package-Manager.zip"
    SPARKLE_SPM_ZIP_SHA256="a2117a9371eae8058cee212525e16c0613b553ab068e66e70642e3b0a3ef9628"

    VERSION="{{version}}"
    VERSION="${VERSION#v}"
    DMG_PATH="{{dmg}}"
    OUTPUT_PATH="{{output}}"
    EXISTING_PATH="{{existing}}"
    SIGN_UPDATE_BIN="{{sign_update_bin}}"
    FEED_URL="{{feed_url}}"
    MIN_SYSTEM_VERSION="{{min_system_version}}"
    MAX_ITEMS="{{max_items}}"
    REPO="${GITHUB_REPOSITORY:-KaranocaVe/forgecue}"
    DOWNLOAD_URL="${FORGECUE_DOWNLOAD_URL:-https://github.com/${REPO}/releases/download/v${VERSION}/$(basename "$DMG_PATH")}"
    RELEASE_URL="${FORGECUE_RELEASE_URL:-https://github.com/${REPO}/releases/tag/v${VERSION}}"

    [[ -f "$DMG_PATH" ]] || { echo "error: DMG not found: $DMG_PATH" >&2; exit 1; }
    [[ -n "${SPARKLE_EDDSA_PRIVATE_KEY:-}" ]] || { echo "error: SPARKLE_EDDSA_PRIVATE_KEY environment variable is required" >&2; exit 1; }

    TMP_WORK="$(mktemp -d "${TMPDIR:-/tmp}/forgecue-appcast.XXXXXX")"
    trap 'rm -rf "$TMP_WORK"' EXIT

    resolve_sign_update() {
      if [[ -n "$SIGN_UPDATE_BIN" ]]; then
        [[ -x "$SIGN_UPDATE_BIN" ]] || { echo "error: sign_update_bin is not executable: $SIGN_UPDATE_BIN" >&2; exit 1; }
        return
      fi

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
        echo "error: automatic Sparkle sign_update download is only supported on macOS; pass sign_update_bin" >&2
        exit 1
      fi

      local zip_path="$TMP_WORK/Sparkle-${SPARKLE_VERSION}.zip"
      local extract_dir="$TMP_WORK/sparkle"
      echo "==> Downloading Sparkle ${SPARKLE_VERSION} tools for sign_update..." >&2
      curl -fsSL --retry 3 --retry-delay 2 "$SPARKLE_SPM_ZIP_URL" -o "$zip_path"

      local actual_sha256
      actual_sha256="$(shasum -a 256 "$zip_path" | awk '{print $1}')"
      if [[ "$actual_sha256" != "$SPARKLE_SPM_ZIP_SHA256" ]]; then
        echo "error: Sparkle ${SPARKLE_VERSION} archive SHA-256 mismatch (expected $SPARKLE_SPM_ZIP_SHA256, actual $actual_sha256)" >&2
        exit 1
      fi

      mkdir -p "$extract_dir"
      unzip -q "$zip_path" -d "$extract_dir"

      local extracted
      extracted="$(find "$extract_dir" -path '*/bin/sign_update' -type f -print -quit 2>/dev/null || true)"
      [[ -n "$extracted" ]] || { echo "error: bin/sign_update not found inside Sparkle archive" >&2; exit 1; }
      chmod +x "$extracted"
      SIGN_UPDATE_BIN="$extracted"
      echo "==> Verified SHA-256 and extracted Sparkle ${SPARKLE_VERSION} sign_update" >&2
    }

    resolve_sign_update

    echo "==> Signing $(basename "$DMG_PATH") with Sparkle EdDSA..."
    ED_SIGNATURE="$(printf '%s\n' "$SPARKLE_EDDSA_PRIVATE_KEY" | "$SIGN_UPDATE_BIN" -p --ed-key-file - "$DMG_PATH" | tr -d '\r\n[:space:]')"
    [[ -n "$ED_SIGNATURE" ]] || { echo "error: sign_update produced an empty EdDSA signature" >&2; exit 1; }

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
        return "{" + SPARKLE_NS + "}" + local

    try:
        sig_bytes = base64.b64decode(ed_signature, validate=True)
    except Exception as exc:
        raise SystemExit(f"error: invalid base64 EdDSA signature: {exc}")
    if len(sig_bytes) != 64:
        raise SystemExit(f"error: expected 64-byte Ed25519 signature, got {len(sig_bytes)} bytes")

    max_items = int(max_items_str)
    if max_items < 1:
        raise SystemExit("error: max_items must be >= 1")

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
        existing_channel = existing_tree.getroot().find("channel")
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
            ET.ElementTree(rss).write(fh, encoding="utf-8", xml_declaration=True)
            fh.write(b"\n")
        check_tree = ET.parse(tmp_out)
        check_items = check_tree.getroot().findall("./channel/item")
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

# Smoke-test Sparkle appcast generation with an ephemeral Ed25519 key (used in macOS CI)
[group('macos')]
ci-macos-appcast-smoke:
    #!/usr/bin/env bash
    set -euo pipefail
    DMG="$(ls dist/ForgeCue-*-macos.dmg | head -n 1)"
    VER="$(plutil -extract CFBundleShortVersionString raw dist/ForgeCue.app/Contents/Info.plist)"
    EPHEMERAL_SEED="$(openssl genpkey -algorithm ED25519 -outform DER 2>/dev/null | tail -c 32 | base64 | tr -d '\r\n')"
    APPCAST_OUT="$(mktemp -t forgecue-appcast).xml"
    trap 'rm -f "$APPCAST_OUT"' EXIT
    SPARKLE_EDDSA_PRIVATE_KEY="$EPHEMERAL_SEED" "{{just_executable()}}" generate-appcast "$VER" "$DMG" "$APPCAST_OUT"
    grep -Fq 'sparkle:edSignature=' "$APPCAST_OUT"
    grep -Fq "$(basename "$DMG")" "$APPCAST_OUT"
    echo "==> Verified ephemeral Sparkle Ed25519 appcast signing cleanly"

# Import Developer ID certificate into ephemeral keychain when Apple signing secrets are set
[group('macos')]
[private]
macos-import-signing-cert:
    #!/usr/bin/env bash
    set -euo pipefail
    if [[ -z "${APPLE_DEVELOPER_CERT_P12:-}" || -z "${APPLE_CODESIGN_IDENTITY:-}" ]]; then
      echo "Developer ID signing secrets not configured — using ad-hoc signing with fixed Bundle ID io.forgecue.app."
      [[ -n "${GITHUB_OUTPUT:-}" ]] && echo "signed=false" >> "$GITHUB_OUTPUT"
      exit 0
    fi
    umask 077
    KEYCHAIN_PATH="${RUNNER_TEMP:-/tmp}/forgecue-signing.keychain-db"
    KEYCHAIN_PASS="$(openssl rand -hex 24)"
    CERT_PATH="${RUNNER_TEMP:-/tmp}/developer-id.p12"
    printf '%s' "${APPLE_DEVELOPER_CERT_P12}" | base64 --decode > "$CERT_PATH"
    security create-keychain -p "$KEYCHAIN_PASS" "$KEYCHAIN_PATH"
    security set-keychain-settings -lut 21600 "$KEYCHAIN_PATH"
    security unlock-keychain -p "$KEYCHAIN_PASS" "$KEYCHAIN_PATH"
    security import "$CERT_PATH" -P "${APPLE_DEVELOPER_CERT_PASSWORD}" -A -t cert -f pkcs12 -k "$KEYCHAIN_PATH"
    security list-keychain -d user -s "$KEYCHAIN_PATH" login.keychain-db
    security set-key-partition-list -S apple-tool:,apple: -k "$KEYCHAIN_PASS" "$KEYCHAIN_PATH"
    rm -f "$CERT_PATH"
    [[ -n "${GITHUB_OUTPUT:-}" ]] && echo "signed=true" >> "$GITHUB_OUTPUT"

# Clean up ephemeral macOS signing keychain created by macos-import-signing-cert
[group('macos')]
[private]
macos-cleanup-signing-cert:
    #!/usr/bin/env bash
    set -euo pipefail
    KEYCHAIN_PATH="${RUNNER_TEMP:-/tmp}/forgecue-signing.keychain-db"
    if [[ -f "$KEYCHAIN_PATH" ]]; then
      security delete-keychain "$KEYCHAIN_PATH" || true
    fi

# Package DMG-only macOS release (notarizes & staples when Developer ID + Notary secrets are set)
[group('macos')]
[private]
macos-package-release-dmg tag signed="false":
    #!/usr/bin/env bash
    set -euo pipefail

    VER="{{tag}}"
    VER="${VER#v}"
    DMG_OUT="dist/ForgeCue-${VER}-macos.dmg"
    TMP_STAGE="$(mktemp -d "${TMPDIR:-/tmp}/forgecue-dmg-stage.XXXXXX")"
    KEY_PATH="${RUNNER_TEMP:-$TMP_STAGE}/notary_key.p8"
    TEMP_ZIP="${RUNNER_TEMP:-$TMP_STAGE}/ForgeCue-notary.zip"
    trap 'rm -rf "$TMP_STAGE" "$KEY_PATH" "$TEMP_ZIP"' EXIT

    rm -f "$DMG_OUT"

    create_dmg() {
      rm -rf "$TMP_STAGE/dmg" "$DMG_OUT"
      mkdir -p "$TMP_STAGE/dmg"
      ditto dist/ForgeCue.app "$TMP_STAGE/dmg/ForgeCue.app"
      ln -s /Applications "$TMP_STAGE/dmg/Applications"
      hdiutil create -volname "ForgeCue" -srcfolder "$TMP_STAGE/dmg" -ov -format UDZO "$DMG_OUT"
    }

    if [[ "{{signed}}" != "true" || -z "${APPLE_NOTARY_KEY_ID:-}" || -z "${APPLE_NOTARY_ISSUER_ID:-}" || -z "${APPLE_NOTARY_KEY_P8:-}" ]]; then
      echo "Notarization prerequisites not configured — packaging ad-hoc signed DMG."
      create_dmg
      if [[ "{{signed}}" == "true" ]]; then
        codesign --force --timestamp --sign "${APPLE_CODESIGN_IDENTITY}" "$DMG_OUT"
      fi
      if [[ -n "${GITHUB_OUTPUT:-}" ]]; then
        echo "notarized=false" >> "$GITHUB_OUTPUT"
      fi
      exit 0
    fi

    umask 077
    printf '%s' "${APPLE_NOTARY_KEY_P8}" > "$KEY_PATH"
    chmod 600 "$KEY_PATH"

    ditto -c -k --sequesterRsrc --keepParent dist/ForgeCue.app "$TEMP_ZIP"
    xcrun notarytool submit "$TEMP_ZIP" \
      --key "$KEY_PATH" \
      --key-id "${APPLE_NOTARY_KEY_ID}" \
      --issuer "${APPLE_NOTARY_ISSUER_ID}" \
      --wait
    xcrun stapler staple dist/ForgeCue.app

    create_dmg
    codesign --force --timestamp --sign "${APPLE_CODESIGN_IDENTITY}" "$DMG_OUT"
    xcrun notarytool submit "$DMG_OUT" \
      --key "$KEY_PATH" \
      --key-id "${APPLE_NOTARY_KEY_ID}" \
      --issuer "${APPLE_NOTARY_ISSUER_ID}" \
      --wait
    xcrun stapler staple "$DMG_OUT"
    if [[ -n "${GITHUB_OUTPUT:-}" ]]; then
      echo "notarized=true" >> "$GITHUB_OUTPUT"
    fi
