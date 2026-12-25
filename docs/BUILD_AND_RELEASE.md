# Build and Release Guide

## Building Components Independently

### Rust Core & SDK (No Xcode / GTK / Qt / Windows SDK Required)
```bash
cargo build -p forgecue --release
cargo test --workspace --exclude forgecue-ffi --exclude forgecue-benchmarks
```

### Standalone CLI
```bash
cargo build -p forgecue-cli --release
# Output: target/release/forgecue
```

### Panic-Free C99 ABI (`forgecue-cabi`)
```bash
cargo build -p forgecue-cabi --release
cargo test -p forgecue-cabi
# Outputs target/release/{libforgecue_cabi.so,libforgecue_cabi.dylib,forgecue_cabi.dll}
# Header: crates/forgecue-cabi/include/forgecue_cabi.h
```

### Native macOS Application (`apps/macos/`)
```bash
# Generates bindings/swift/Sources/ForgeCueFFI/Generated/forgecue_ffi.swift
# and packages bindings/swift/Frameworks/ForgeCueFFI.xcframework
MACOSX_DEPLOYMENT_TARGET=15.0 ./scripts/generate-swift-bindings.sh

# Build dist/ForgeCue.app (set FORGECUE_UNIVERSAL=1 FORGECUE_CREATE_DMG=1 for Universal DMG)
./scripts/build-macos.sh
```

### Native Linux GNOME Application (`apps/linux-gnome/`)
Requires GTK 4.14+, Libadwaita 1.5+, and Rust 1.89+ (verified on Fedora 42 in CI):
```bash
cargo test --manifest-path apps/linux-gnome/Cargo.toml
cargo build --manifest-path apps/linux-gnome/Cargo.toml --release
# Output: apps/linux-gnome/target/release/forgecue-gnome
```

### Native Linux KDE Plasma 6 Application (`apps/linux-kde/`)
Requires Qt 6, Extra CMake Modules, KF6 (`Kirigami`, `KirigamiAddons`, `StatusNotifierItem`, `Notifications`, `ColorScheme`, `IconThemes`, `I18n`, `CoreAddons`, `Config`, `WindowSystem`), and Breeze (`qqc2-desktop-style`, verified on Fedora 42 in CI):
```bash
cargo build -p forgecue-cabi --release
cmake -S apps/linux-kde -B build-kde -G Ninja \
  -DCMAKE_BUILD_TYPE=Release \
  -DFORGECUE_CABI_LIB_DIR="$PWD/target/release" \
  -DFORGECUE_CABI_INCLUDE_DIR="$PWD/crates/forgecue-cabi/include"
cmake --build build-kde
ctest --test-dir build-kde --output-on-failure
```

### Native Windows 11 Application (`apps/windows/`)
Requires Windows 11 SDK (`10.0.26100.0`), .NET 8 SDK, and Rust 1.89+ (verified on `windows-11-arm` and `windows-latest` in `.github/workflows/ci-windows.yml`):
```powershell
# Example for ARM64 (substitute x86_64-pc-windows-msvc / x64 / win-x64 for x64)
cargo build -p forgecue-cabi --release --target aarch64-pc-windows-msvc
New-Item -ItemType Directory -Force apps/windows/native/win-arm64 | Out-Null
Copy-Item target/aarch64-pc-windows-msvc/release/forgecue_cabi.dll apps/windows/native/win-arm64/

dotnet test apps/windows/ForgeCue.Core.Tests/ForgeCue.Core.Tests.csproj -c Release -p:Platform=ARM64 -r win-arm64
dotnet publish apps/windows/ForgeCue.App/ForgeCue.App.csproj -c Release -p:Platform=ARM64 -r win-arm64 `
  -p:SelfContained=true -p:WindowsAppSDKSelfContained=true -o dist/ForgeCue-win-arm64
```

## Versioning Policy

- **Workspace crates, CLI, and desktop apps** share unified `0.x` SemVer (`0.4.2`) while remaining structurally decoupled for independent versioning when needed.
- **FFI & C ABI Contracts** are tracked explicitly via `ffi_contract_version()` and `forgecue_cabi_contract_version()` (`0.6.0`). Binary ABI compatibility is not promised across `0.x` minor bumps.

## Release Automation & Signing Requirements

GitHub Actions (`.github/workflows/release.yml`) triggers on `v*` Git tags and produces:
- macOS Universal `.app` archive & `.dmg`
- CLI binaries for macOS (arm64/x86_64), Linux (x86_64), and Windows (x86_64)
- `SHA256SUMS.txt` checksums and Cargo dependency inventory (`cargo-metadata-sbom.json`)

Optional production signing & publishing steps run **only** when their corresponding GitHub Secrets exist (never faked):
- **Developer ID Signing & Apple Notarization:** requires `APPLE_CODESIGN_IDENTITY`, `APPLE_DEVELOPER_CERT_P12`, `APPLE_DEVELOPER_CERT_PASSWORD`, `APPLE_NOTARY_KEY_ID`, `APPLE_NOTARY_ISSUER_ID`, and `APPLE_NOTARY_KEY_P8`.
- **Sparkle 2 Appcast:** requires `SPARKLE_EDDSA_PRIVATE_KEY` and configured `SUFeedURL` / `SUPublicEDKey`.
- **crates.io Publishing:** requires explicit `CARGO_REGISTRY_TOKEN` and maintainer approval.
