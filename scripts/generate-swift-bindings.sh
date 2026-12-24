#!/usr/bin/env bash
set -euo pipefail
shopt -s nullglob

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
PROFILE="${FORGECUE_BUILD_PROFILE:-debug}"
UNIVERSAL="${FORGECUE_UNIVERSAL:-0}"
TARGET_SUBDIR="debug"
CARGO_PROFILE_ARGS=()

if [[ "$PROFILE" == "release" ]]; then
  TARGET_SUBDIR="release"
  CARGO_PROFILE_ARGS=(--release)
fi

cd "$ROOT_DIR"

export MACOSX_DEPLOYMENT_TARGET="${MACOSX_DEPLOYMENT_TARGET:-15.0}"

# Resolve xcodebuild cleanly without hardcoding a beta Xcode path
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
  cargo build -p forgecue-ffi --target aarch64-apple-darwin ${CARGO_PROFILE_ARGS[@]+"${CARGO_PROFILE_ARGS[@]}"}
  cargo build -p forgecue-ffi --target x86_64-apple-darwin ${CARGO_PROFILE_ARGS[@]+"${CARGO_PROFILE_ARGS[@]}"}

  UNIVERSAL_DIR="$ROOT_DIR/target/universal-$TARGET_SUBDIR"
  mkdir -p "$UNIVERSAL_DIR"
  STATIC_LIB="$UNIVERSAL_DIR/libforgecue_ffi.a"
  lipo -create \
    "$ROOT_DIR/target/aarch64-apple-darwin/$TARGET_SUBDIR/libforgecue_ffi.a" \
    "$ROOT_DIR/target/x86_64-apple-darwin/$TARGET_SUBDIR/libforgecue_ffi.a" \
    -output "$STATIC_LIB"

  HOST_ARCH="$(uname -m)"
  if [[ "$HOST_ARCH" == "arm64" ]]; then
    DYLIB="$ROOT_DIR/target/aarch64-apple-darwin/$TARGET_SUBDIR/libforgecue_ffi.dylib"
  else
    DYLIB="$ROOT_DIR/target/x86_64-apple-darwin/$TARGET_SUBDIR/libforgecue_ffi.dylib"
  fi
else
  echo "==> Building forgecue-ffi ($PROFILE, MACOSX_DEPLOYMENT_TARGET=$MACOSX_DEPLOYMENT_TARGET)..."
  cargo build -p forgecue-ffi ${CARGO_PROFILE_ARGS[@]+"${CARGO_PROFILE_ARGS[@]}"}

  LIB_DIR="$ROOT_DIR/target/$TARGET_SUBDIR"
  STATIC_LIB="$LIB_DIR/libforgecue_ffi.a"
  DYLIB="$LIB_DIR/libforgecue_ffi.dylib"
fi

if [[ ! -f "$STATIC_LIB" ]]; then
  echo "error: static library not found at $STATIC_LIB" >&2
  exit 1
fi

TMP_GEN="$(mktemp -d "${TMPDIR:-/tmp}/forgecue-uniffi.XXXXXX")"
trap 'rm -rf "$TMP_GEN"' EXIT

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
