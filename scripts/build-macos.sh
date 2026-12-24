#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
VERSION="${FORGECUE_VERSION:-0.1.0}"
BUILD_PROFILE="${FORGECUE_BUILD_PROFILE:-release}"
UNIVERSAL="${FORGECUE_UNIVERSAL:-0}"
CREATE_DMG="${FORGECUE_CREATE_DMG:-0}"

if ! xcodebuild -version >/dev/null 2>&1; then
  if [[ -d "/Applications/Xcode-27.3.0.app/Contents/Developer" ]]; then
    export DEVELOPER_DIR="/Applications/Xcode-27.3.0.app/Contents/Developer"
  elif [[ -d "/Applications/Xcode.app/Contents/Developer" ]]; then
    export DEVELOPER_DIR="/Applications/Xcode.app/Contents/Developer"
  fi
fi

echo "==> Step 1: Build Rust FFI & XCFramework ($BUILD_PROFILE, universal=$UNIVERSAL)..."
FORGECUE_BUILD_PROFILE="$BUILD_PROFILE" FORGECUE_UNIVERSAL="$UNIVERSAL" "$ROOT_DIR/scripts/generate-swift-bindings.sh"

echo "==> Step 2: Build native Swift macOS app ($BUILD_PROFILE, universal=$UNIVERSAL)..."
cd "$ROOT_DIR/apps/macos"
SWIFT_ARCH_ARGS=()
if [[ "$UNIVERSAL" == "1" ]]; then
  SWIFT_ARCH_ARGS=(--arch arm64 --arch x86_64)
fi
if [[ "$BUILD_PROFILE" == "release" ]]; then
  swift build -c release ${SWIFT_ARCH_ARGS[@]+"${SWIFT_ARCH_ARGS[@]}"}
  BIN_PATH="$(swift build -c release ${SWIFT_ARCH_ARGS[@]+"${SWIFT_ARCH_ARGS[@]}"} --show-bin-path)/ForgeCue"
else
  swift build ${SWIFT_ARCH_ARGS[@]+"${SWIFT_ARCH_ARGS[@]}"}
  BIN_PATH="$(swift build ${SWIFT_ARCH_ARGS[@]+"${SWIFT_ARCH_ARGS[@]}"} --show-bin-path)/ForgeCue"
fi

echo "==> Step 3: Assemble ForgeCue.app bundle..."
DIST_DIR="$ROOT_DIR/dist"
APP_BUNDLE="$DIST_DIR/ForgeCue.app"
rm -rf "$APP_BUNDLE"
mkdir -p "$APP_BUNDLE/Contents/MacOS" "$APP_BUNDLE/Contents/Resources"

cp "$BIN_PATH" "$APP_BUNDLE/Contents/MacOS/ForgeCue"
if [[ "$BUILD_PROFILE" == "release" ]]; then
  strip -x "$APP_BUNDLE/Contents/MacOS/ForgeCue" || true
fi

# Copy SwiftPM resource bundle if generated alongside executable
RES_BUNDLE="$(dirname "$BIN_PATH")/ForgeCueMacOS_ForgeCueAppCore.bundle"
if [[ -d "$RES_BUNDLE" ]]; then
  cp -R "$RES_BUNDLE" "$APP_BUNDLE/Contents/Resources/"
fi

if [[ -f "$ROOT_DIR/assets/ForgeCue.icns" ]]; then
  cp "$ROOT_DIR/assets/ForgeCue.icns" "$APP_BUNDLE/Contents/Resources/AppIcon.icns"
fi

cat > "$APP_BUNDLE/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleDevelopmentRegion</key>
    <string>en</string>
    <key>CFBundleDisplayName</key>
    <string>ForgeCue</string>
    <key>CFBundleExecutable</key>
    <string>ForgeCue</string>
    <key>CFBundleIconFile</key>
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
    <string>15.0</string>
    <key>LSUIElement</key>
    <true/>
    <key>NSPrincipalClass</key>
    <string>NSApplication</string>
    <key>NSUserNotificationAlertStyle</key>
    <string>alert</string>
    <key>NSHighResolutionCapable</key>
    <true/>
</dict>
</plist>
EOF

# Ad-hoc sign local bundle so macOS allows execution & UserNotifications testing
if [[ -n "${APPLE_CODESIGN_IDENTITY:-}" ]]; then
  echo "==> Signing with Developer ID identity: $APPLE_CODESIGN_IDENTITY"
  codesign --force --deep --options runtime --timestamp --sign "$APPLE_CODESIGN_IDENTITY" "$APP_BUNDLE"
else
  echo "==> Ad-hoc signing local bundle (set APPLE_CODESIGN_IDENTITY for Developer ID)"
  codesign --force --deep --sign - "$APP_BUNDLE"
fi

echo "==> Built native macOS bundle: $APP_BUNDLE"
du -sh "$APP_BUNDLE"

if [[ "$CREATE_DMG" == "1" ]]; then
  DMG_OUT="$DIST_DIR/ForgeCue-${VERSION}-macos.dmg"
  rm -f "$DMG_OUT"
  hdiutil create -volname "ForgeCue" -srcfolder "$APP_BUNDLE" -ov -format UDZO "$DMG_OUT"
  echo "==> Created DMG: $DMG_OUT"
fi
