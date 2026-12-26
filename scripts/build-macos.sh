#!/usr/bin/env bash
set -euo pipefail
shopt -s nullglob

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
DEFAULT_VERSION="$(awk -F'"' '/^version[[:space:]]*=[[:space:]]*"/ { print $2; exit }' "$ROOT_DIR/Cargo.toml")"
VERSION="${FORGECUE_VERSION:-${DEFAULT_VERSION:-0.6.1}}" # x-release-please-version
BUILD_PROFILE="${FORGECUE_BUILD_PROFILE:-release}"
UNIVERSAL="${FORGECUE_UNIVERSAL:-0}"
CREATE_DMG="${FORGECUE_CREATE_DMG:-0}"
DEPLOY_TARGET="${MACOSX_DEPLOYMENT_TARGET:-15.0}"

DISABLE_SPARKLE="${FORGECUE_DISABLE_SPARKLE:-0}"
SPARKLE_FEED_URL="${FORGECUE_SPARKLE_FEED_URL:-https://karanocave.github.io/forgecue/macos/appcast.xml}"
SPARKLE_ED_KEY="${FORGECUE_SPARKLE_ED_KEY:-uSVkv0tNnoaLzkfnQNAXbPAayMHpwTnIYNMFhzpEhA0=}"

export MACOSX_DEPLOYMENT_TARGET="$DEPLOY_TARGET"

# Resolve Xcode developer dir dynamically when default xcode-select points to CLT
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

echo "==> Step 1: Build Rust FFI & XCFramework ($BUILD_PROFILE, universal=$UNIVERSAL, target=$DEPLOY_TARGET)..."
FORGECUE_BUILD_PROFILE="$BUILD_PROFILE" \
  FORGECUE_UNIVERSAL="$UNIVERSAL" \
  MACOSX_DEPLOYMENT_TARGET="$DEPLOY_TARGET" \
  "$ROOT_DIR/scripts/generate-swift-bindings.sh"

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
  # Build each architecture separately and lipo-merge to avoid multi-arch XCBuild issues
  # with local binaryTarget XCFrameworks, copying each slice before building the next.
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

# Locate and embed Sparkle.framework cleanly preserving symlinks & framework structure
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

# Bundle license & third-party attribution notices (required for MIT / MPL-2.0 distribution)
cp "$ROOT_DIR/LICENSE" "$APP_BUNDLE/Contents/Resources/LICENSE"
cp "$ROOT_DIR/THIRD_PARTY_NOTICES.md" "$APP_BUNDLE/Contents/Resources/THIRD_PARTY_NOTICES.md"

# Copy SwiftPM resource bundle into standard Contents/Resources/ (resolved by L10n.resourceBundle)
if [[ -d "$RES_BUNDLE" ]]; then
  cp -R "$RES_BUNDLE" "$APP_BUNDLE/Contents/Resources/"
else
  echo "error: expected SwiftPM resource bundle not found at $RES_BUNDLE" >&2
  exit 1
fi

# Compile official Apple AppIcon (.icon Liquid Glass bundle on Xcode 26+, falling back to Assets.xcassets on Xcode 16)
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

# Sign inside-out cleanly (NO --deep, NO --requirements)
SPARKLE_VER="$SPARKLE_EMBED/Versions/B"
if [[ ! -d "$SPARKLE_VER" ]]; then
  echo "error: expected Sparkle.framework/Versions/B not found at $SPARKLE_VER" >&2
  exit 1
fi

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
if ! otool -l "$APP_BUNDLE/Contents/MacOS/ForgeCue" | grep -q '@executable_path/../Frameworks'; then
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
