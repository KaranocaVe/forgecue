# Build and Release Guide

## Building Components Independently

### Rust Core & SDK (No Xcode Required)
```bash
cargo build -p forgecue --release
cargo test --workspace --exclude forgecue-ffi --exclude forgecue-benchmarks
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
Outputs `dist/ForgeCue.app` (including `LICENSE` and `THIRD_PARTY_NOTICES.md` under `Contents/Resources/`, and `dist/ForgeCue-<version>-macos.dmg` when `FORGECUE_CREATE_DMG=1`). The script derives `<version>` directly from root `Cargo.toml`, detects the installed Xcode toolchain automatically, and links with the host macOS SDK while preserving `MACOSX_DEPLOYMENT_TARGET=15.0`.

## Versioning Policy

- **Workspace crates, CLI, and macOS app** initially share a unified `0.x` SemVer (`0.4.2`) for low maintenance overhead, while remaining structurally decoupled for independent versioning if required later.
- **FFI ABI Contract** is tracked separately via `ffi_contract_version()` (`0.6.0`). Binary ABI compatibility is not promised across `0.x` minor bumps; regenerated Swift bindings must match the compiled XCFramework from the same commit.

## Release Automation & Signing Requirements

GitHub Actions (`.github/workflows/release.yml`) triggers on `v*` Git tags and produces:
- macOS Universal `.app` archive & `.dmg`
- CLI binaries for macOS (arm64/x86_64), Linux (x86_64), and Windows (x86_64)
- `SHA256SUMS.txt` checksums and Cargo dependency inventory (`cargo-metadata-sbom.json`)

Optional production signing & publishing steps run **only** when their corresponding GitHub Secrets exist (never faked):
- **Developer ID Signing & Apple Notarization:** requires `APPLE_CODESIGN_IDENTITY`, `APPLE_DEVELOPER_CERT_P12`, `APPLE_DEVELOPER_CERT_PASSWORD`, `APPLE_NOTARY_KEY_ID`, `APPLE_NOTARY_ISSUER_ID`, and `APPLE_NOTARY_KEY_P8` (signs with hardened runtime, notarizes & staples `.app` before archiving, and notarizes & staples `.dmg`).
- **Sparkle 2 Appcast:** requires `SPARKLE_EDDSA_PRIVATE_KEY` and configured `SUFeedURL` / `SUPublicEDKey`.
- **crates.io Publishing:** requires explicit `CARGO_REGISTRY_TOKEN` and maintainer approval.
