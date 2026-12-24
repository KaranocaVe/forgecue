#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
PROFILE="${FORGECUE_BUILD_PROFILE:-debug}"
TARGET_SUBDIR="debug"
CARGO_PROFILE_ARGS=()

if [[ "$PROFILE" == "release" ]]; then
  TARGET_SUBDIR="release"
  CARGO_PROFILE_ARGS=(--release)
fi

cd "$ROOT_DIR"

export MACOSX_DEPLOYMENT_TARGET="${MACOSX_DEPLOYMENT_TARGET:-15.0}"

echo "==> Building forgecue-ffi ($PROFILE, MACOSX_DEPLOYMENT_TARGET=$MACOSX_DEPLOYMENT_TARGET)..."
cargo build -p forgecue-ffi "${CARGO_PROFILE_ARGS[@]}"

LIB_DIR="$ROOT_DIR/target/$TARGET_SUBDIR"
STATIC_LIB="$LIB_DIR/libforgecue_ffi.a"
DYLIB="$LIB_DIR/libforgecue_ffi.dylib"

if [[ ! -f "$STATIC_LIB" ]]; then
  echo "error: static library not found at $STATIC_LIB" >&2
  exit 1
fi

TMP_GEN="$ROOT_DIR/target/uniffi-swift-gen"
rm -rf "$TMP_GEN"
mkdir -p "$TMP_GEN"

echo "==> Generating Swift bindings via uniffi-bindgen..."
cargo run -p forgecue-ffi --features bindgen-cli --bin uniffi-bindgen -- \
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

cp "$TMP_GEN"/*.swift "$GEN_SWIFT_DIR/"
cp "$TMP_GEN"/*.h "$HEADERS_DIR/"

# UniFFI generates a *.modulemap file; rename to module.modulemap for XCFramework/Clang.
MODULEMAP_SRC="$(find "$TMP_GEN" -maxdepth 1 -name '*.modulemap' | head -n 1)"
if [[ -z "$MODULEMAP_SRC" ]]; then
  echo "error: generated modulemap not found in $TMP_GEN" >&2
  exit 1
fi
cp "$MODULEMAP_SRC" "$HEADERS_DIR/module.modulemap"

XCODEBUILD="xcodebuild"
if ! xcodebuild -version >/dev/null 2>&1; then
  if [[ -d "/Applications/Xcode-27.3.0.app/Contents/Developer" ]]; then
    export DEVELOPER_DIR="/Applications/Xcode-27.3.0.app/Contents/Developer"
  elif [[ -d "/Applications/Xcode.app/Contents/Developer" ]]; then
    export DEVELOPER_DIR="/Applications/Xcode.app/Contents/Developer"
  fi
fi

echo "==> Packaging ForgeCueFFI.xcframework..."
"$XCODEBUILD" -create-xcframework \
  -library "$STATIC_LIB" \
  -headers "$HEADERS_DIR" \
  -output "$XCFRAMEWORK_OUT"

echo "==> Swift bindings and XCFramework ready at $SWIFT_PKG"
