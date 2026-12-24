# Build and Release Guide

## Building Components Independently

### Rust Core & SDK (No Xcode Required)
```bash
cargo build -p forgecue --release
cargo test --workspace --exclude forgecue-ffi
```

### Standalone CLI
```bash
cargo build -p forgecue-cli --release
# Output: target/release/forgecue
```

### Swift Bindings & XCFramework (macOS)
```bash
# Generates bindings/swift/Sources/ForgeCueFFI/Generated/forgecue_ffi.swift
# and packages bindings/swift/Frameworks/ForgeCueFFI.xcframework
MACOSX_DEPLOYMENT_TARGET=15.0 ./scripts/generate-swift-bindings.sh
```

For a macOS Universal Binary (`arm64` + `x86_64`), pass `FORGECUE_UNIVERSAL=1`:
```bash
FORGECUE_BUILD_PROFILE=release FORGECUE_UNIVERSAL=1 ./scripts/generate-swift-bindings.sh
```

### Native macOS Application Bundle & DMG
```bash
./scripts/build-macos.sh
```
Outputs `dist/ForgeCue.app` (and `dist/ForgeCue-<version>-macos.dmg` when `FORGECUE_CREATE_DMG=1`).

## Versioning Policy

- **Workspace crates, CLI, and macOS app** initially share a unified `0.x` SemVer (`0.1.0`) for low maintenance overhead, while remaining structurally decoupled for independent versioning if required later.
- **FFI ABI Contract** is tracked separately via `ffi_contract_version()` (`0.1.0`). Binary ABI compatibility is not promised across `0.x` minor bumps; regenerated Swift bindings must match the compiled XCFramework from the same commit.

## Release Automation & Signing Requirements

GitHub Actions (`.github/workflows/release.yml`) triggers on `v*` Git tags and produces:
- macOS Universal `.app` archive & `.dmg`
- CLI binaries for macOS (arm64/x86_64), Linux (x86_64), and Windows (x86_64)
- `SHA256SUMS.txt` checksums and CycloneDX SBOMs

Optional production signing & publishing steps run **only** when their corresponding GitHub Secrets exist (never faked):
- **Developer ID Signing & Apple Notarization:** requires `APPLE_DEVELOPER_CERT_P12`, `APPLE_DEVELOPER_CERT_PASSWORD`, `APPLE_ID`, `APPLE_TEAM_ID`, `APPLE_APP_SPECIFIC_PASSWORD`.
- **Sparkle 2 Appcast:** requires `SPARKLE_EDDSA_PRIVATE_KEY` and configured `SUFeedURL` / `SUPublicEDKey`.
- **crates.io Publishing:** requires explicit `CARGO_REGISTRY_TOKEN` and maintainer approval.
