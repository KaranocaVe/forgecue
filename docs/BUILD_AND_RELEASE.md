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

### Native Linux GNOME 48 Application (`apps/linux-gnome/`)
Requires GTK 4.14+, Libadwaita 1.7+, and Rust 1.89+ (verified on Fedora 42 in CI):
```bash
desktop-file-validate apps/linux-gnome/data/io.forgecue.Gnome.desktop
appstreamcli validate --no-net apps/linux-gnome/data/io.forgecue.Gnome.metainfo.xml
cargo test --manifest-path apps/linux-gnome/Cargo.toml
cargo build --manifest-path apps/linux-gnome/Cargo.toml --release --locked
# Output: apps/linux-gnome/target/release/forgecue-gnome
```

### Native Linux KDE Plasma 6 Application (`apps/linux-kde/`)
Requires Qt 6.6+, Extra CMake Modules, KF6 (`Kirigami`, `KirigamiAddons`, `StatusNotifierItem`, `Notifications`, `ColorScheme`, `IconThemes`, `I18n`, `CoreAddons`, `Config`, `WindowSystem`), and Breeze (`qqc2-desktop-style`, verified on Fedora 42 in CI):
```bash
desktop-file-validate apps/linux-kde/data/org.forgecue.kde.desktop
appstreamcli validate --no-net apps/linux-kde/data/org.forgecue.kde.metainfo.xml
cargo build -p forgecue-cabi --release --locked
cmake -S apps/linux-kde -B build-kde -G Ninja \
  -DCMAKE_BUILD_TYPE=Release \
  -DCMAKE_INSTALL_PREFIX=/usr \
  -DCMAKE_INSTALL_LIBDIR=lib \
  -DFORGECUE_CABI_LIB_DIR="$PWD/target/release" \
  -DFORGECUE_CABI_INCLUDE_DIR="$PWD/crates/forgecue-cabi/include"
cmake --build build-kde
QT_QPA_PLATFORM=offscreen ctest --test-dir build-kde --output-on-failure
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

- **Workspace crates, CLI, and desktop apps** share unified `0.x` SemVer (`0.5.1`) while remaining structurally decoupled for independent versioning when needed.
- **FFI & C ABI Contracts** are tracked explicitly via `ffi_contract_version()` and `forgecue_cabi_contract_version()` (`0.6.0`). Binary ABI compatibility is not promised across `0.x` minor bumps.

## Release Automation & Signing Requirements

GitHub Actions (`.github/workflows/release.yml`) triggers on `v*.*.*` Git tags and produces:
- **macOS Universal App:** `ForgeCue-<ver>-macos.dmg` and `ForgeCue-<ver>-macos-universal.app.zip` (filenames preserved for `KaranocaVe/homebrew-forgecue`)
- **Windows 11 Native App (self-contained .NET 8 / WinUI 3):** `ForgeCue-<ver>-windows-x64.zip` and `ForgeCue-<ver>-windows-arm64.zip`
- **Linux GNOME 48 Native App (`x86_64`, Fedora 42 build):** `forgecue-gnome-<ver>-linux-x86_64.tar.gz` (validated desktop/AppStream files, stripped binary, icon, `LICENSE`, `THIRD_PARTY_NOTICES.md`)
- **Linux KDE Plasma 6 Native App (`x86_64`, Fedora 42 build):** `forgecue-kde-<ver>-linux-x86_64.tar.gz` (validated desktop/AppStream files, stripped binary + bundled `lib/libforgecue_cabi.so` with verified `$ORIGIN/../lib` `RUNPATH` and `ldd` check, `forgecue.notifyrc`, icon, `LICENSE`, `THIRD_PARTY_NOTICES.md`)
- **Standalone CLI Binaries (6 targets):** macOS (`aarch64`, `x86_64`), Linux (`x86_64`, `aarch64`), and Windows (`x86_64`, `aarch64`)
- **Verification & Provenance:** `SHA256SUMS.txt`, dual Cargo dependency inventories (`cargo-metadata-sbom.json` and `cargo-metadata-gnome-sbom.json`), and GitHub build provenance attestation (`actions/attest-build-provenance@v2`)

Optional production signing & publishing steps run **only** when their corresponding GitHub Secrets exist (never faked):
- **Developer ID Signing & Apple Notarization:** requires `APPLE_CODESIGN_IDENTITY`, `APPLE_DEVELOPER_CERT_P12`, `APPLE_DEVELOPER_CERT_PASSWORD`, `APPLE_NOTARY_KEY_ID`, `APPLE_NOTARY_ISSUER_ID`, and `APPLE_NOTARY_KEY_P8`.
- **Automated Homebrew Tap Dispatch:** when `HOMEBREW_TAP_TOKEN` is configured, triggers `update-forgecue.yml` in `KaranocaVe/homebrew-forgecue` with the released tag (non-fatal if absent or transiently unreachable).
- **Sparkle 2 Appcast:** requires `SPARKLE_EDDSA_PRIVATE_KEY` and configured `SUFeedURL` / `SUPublicEDKey`.
- **crates.io Publishing:** requires explicit `CARGO_REGISTRY_TOKEN` and maintainer approval.
