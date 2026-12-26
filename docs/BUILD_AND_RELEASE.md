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
Requires macOS 15.0+, Xcode (Swift 6 toolchain), and [`just`](https://github.com/casey/just). `apps/macos/Package.swift` links **Sparkle `2.11.1`** and embeds `Sparkle.framework` inside `ForgeCue.app/Contents/Frameworks/`:
```bash
# Generates bindings/swift/Sources/ForgeCueFFI/Generated/forgecue_ffi.swift
# and packages bindings/swift/Frameworks/ForgeCueFFI.xcframework
just swift-bindings

# Build & verify dist/ForgeCue.app (ad-hoc signed inside-out with fixed Bundle ID io.forgecue.app)
just build-macos
just verify-macos

# Build Universal Binary (arm64 + x86_64) and DMG (dist/ForgeCue-<ver>-macos.dmg)
just build-macos release 1 1
```

`just build-macos` (`just/macos.just`) embeds `SUFeedURL` (`https://karanocave.github.io/forgecue/macos/appcast.xml`) and `SUPublicEDKey` (`uSVkv0tNnoaLzkfnQNAXbPAayMHpwTnIYNMFhzpEhA0=`) into `Info.plist` unless `FORGECUE_DISABLE_SPARKLE=1` is set. Signing is strictly inside-out (`Installer.xpc`, `Downloader.xpc` with `--preserve-metadata=entitlements`, `Autoupdate`, `Updater.app`, `Sparkle.framework`, then `ForgeCue.app`) without `--deep`. When `APPLE_CODESIGN_IDENTITY` is unset, it uses ad-hoc signing (`codesign --force --sign -`) with fixed bundle identifier `io.forgecue.app`, allowing a future upgrade to Developer ID signing + Apple notarization without breaking macOS Keychain or Sparkle identity.

### Native Linux GNOME 48 Application (`apps/linux-gnome/`)
Requires GTK 4.16+ (4.14+ API floor), Libadwaita 1.7+, and Rust 1.89+ (built on `debian:trixie` for `.deb` / AppImage and `fedora:44` for `.rpm` / portable tarball):
```bash
desktop-file-validate apps/linux-gnome/data/io.forgecue.Gnome.desktop
appstreamcli validate --no-net apps/linux-gnome/data/io.forgecue.Gnome.metainfo.xml
cargo test --manifest-path apps/linux-gnome/Cargo.toml
cargo build --manifest-path apps/linux-gnome/Cargo.toml --release --locked
# Output: apps/linux-gnome/target/release/forgecue-gnome
```
`apps/linux-gnome/Cargo.toml` links the Rust `velopack` (`1.3.39-g8d2844f`) crate under `#![forbid(unsafe_code)]`. Self-updates activate only when running inside a Velopack-packaged AppImage (`linux-gnome-x64` channel) and automatically defer to Flatpak, Nix, or the distribution package manager otherwise.

### Native Linux KDE Plasma 6 Application (`apps/linux-kde/`)
Requires Qt 6.6+, CMake 3.24+, Ninja, Extra CMake Modules, KF6 (`Kirigami`, `KirigamiAddons`, `StatusNotifierItem`, `Notifications`, `ColorScheme`, `IconThemes`, `I18n`, `CoreAddons`, `Config`, `WindowSystem`), and Breeze (`qqc2-desktop-style`):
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
For Velopack AppImage builds, pass `-DFORGECUE_ENABLE_VELOPACK=ON -DVELOPACK_LIBC_DIR=<path-to-velopack_libc>` (`1.3.39-g8d2844f`, channel `linux-kde-x64`). For source, `.deb`, `.rpm`, AUR, Nix, and Flatpak builds, Velopack is omitted cleanly (`-DFORGECUE_ENABLE_VELOPACK=OFF` or unset `VELOPACK_LIBC_DIR`).

### Native Windows 11 Application (`apps/windows/`)
Requires Windows 11 SDK (`10.0.26100.0`), .NET 8 SDK, and Rust 1.89+ (verified on `windows-latest` and `windows-11-arm` in `.github/workflows/ci-windows.yml`):
```powershell
# Example for ARM64 (substitute x86_64-pc-windows-msvc / x64 / win-x64 for x64)
cargo build -p forgecue-cabi --release --target aarch64-pc-windows-msvc
New-Item -ItemType Directory -Force apps/windows/native/win-arm64 | Out-Null
Copy-Item target/aarch64-pc-windows-msvc/release/forgecue_cabi.dll apps/windows/native/win-arm64/

dotnet test apps/windows/ForgeCue.Core.Tests/ForgeCue.Core.Tests.csproj -c Release -p:Platform=ARM64 -r win-arm64
dotnet publish apps/windows/ForgeCue.App/ForgeCue.App.csproj -c Release -p:Platform=ARM64 -r win-arm64 `
  -p:SelfContained=true -p:WindowsAppSDKSelfContained=true -o dist/ForgeCue-win-arm64

# Pack Velopack Setup.exe, Portable.zip, .nupkg, and releases.win-arm64.json (requires `dotnet tool install -g vpk`)
vpk pack --packId ForgeCue --packVersion 0.6.0 --packDir dist/ForgeCue-win-arm64 `
  --mainExe ForgeCue.exe --icon apps/windows/ForgeCue.App/Assets/ForgeCue.ico `
  --channel win-arm64 --runtime win-arm64 --outputDir dist/velopack-arm64
```

### Nix Flake (`flake.nix`)
Supports `x86_64-linux` and `aarch64-linux` with reproducible lockfile builds, `overlays.default`, `checks` (including AppStream/desktop validation), and development shells:
```bash
nix build .#forgecue-cli    # or .#forgecue-cabi, .#forgecue-gnome, .#forgecue-kde
nix run .#forgecue-cli -- --version
nix develop                 # Rust core shell (or .#gnome / .#kde)
nix flake check
```

## Versioning Policy

- **Workspace crates, CLI, and desktop apps** share unified `0.x` SemVer (`0.6.0` release line) while remaining structurally decoupled for independent versioning when needed.
- **FFI & C ABI Contracts** are tracked explicitly via `ffi_contract_version()` and `forgecue_cabi_contract_version()` (`0.6.0`). Binary ABI compatibility is not promised across `0.x` minor bumps.

## Built-In Auto-Update Architecture

| Platform | Engine & Version | Feed / Source | Channel / Identity | External Package Manager Handling |
| --- | --- | --- | --- | --- |
| **macOS** | Sparkle `2.11.1` (MIT) | `https://karanocave.github.io/forgecue/macos/appcast.xml` | Bundle ID `io.forgecue.app`, Ed25519 `SUPublicEDKey` `uSVkv0tNnoaLzkfnQNAXbPAayMHpwTnIYNMFhzpEhA0=` | Homebrew Cask sets `auto_updates true`; Sparkle only activates inside bundled `.app` with feed/key configured. |
| **Windows 11** | Velopack `1.3.39-g8d2844f` (MIT) | GitHub Releases (`KaranocaVe/forgecue`) | `win-x64`, `win-arm64` (`Setup.exe` per-user install under `%LocalAppData%\ForgeCue`) | Automatically disabled for `Portable.zip` (`.portable`), Scoop (`\scoop\apps\`), and dev builds. |
| **Linux GNOME** | Velopack `1.3.39-g8d2844f` (MIT, Rust `velopack` crate) | GitHub Releases (`KaranocaVe/forgecue`) | `linux-gnome-x64` (`ForgeCueGnome-linux-gnome-x64.AppImage`) | Automatically detects and defers to Flatpak (`/.flatpak-info`), Nix (`/nix/store`), system packages (`/usr`), and portable `.tar.gz`. |
| **Linux KDE Plasma 6** | Velopack `1.3.39-g8d2844f` (MIT, C++20 `velopack_libc`) | GitHub Releases (`KaranocaVe/forgecue`) | `linux-kde-x64` (`ForgeCueKde-linux-kde-x64.AppImage`) | Omitted in source/distro builds; at runtime detects and defers to Flatpak, Nix, system packages, and portable `.tar.gz`. |

All desktop clients honor ForgeCue's portable `platform.automaticUpdates` (`disabled`, `default`, `enabled`) and `platform.showUpdateNotifications` preferences.

## Multi-Channel Packaging & Repository Reproduction

All build, packaging, repository signing, and release tasks live in the modular [`justfile`](../justfile) + [`just/`](../just/) command plane (`just --list` for the complete grouped index) alongside packaging metadata under [`packaging/`](../packaging/). There are no standalone helper scripts.

### 1. macOS Sparkle Appcast (`macos/appcast.xml`)
`just generate-appcast` (`just/macos.just`) signs the Universal `.dmg` using Sparkle `2.11.1`'s `sign_update --ed-key-file -`, reading `SPARKLE_EDDSA_PRIVATE_KEY` from the environment via stdin (never on command-line arguments):
```bash
export SPARKLE_EDDSA_PRIVATE_KEY="<base64-ed25519-private-key>"
just generate-appcast 0.6.1 dist/ForgeCue-0.6.1-macos.dmg dist/appcast.xml gh-pages/macos/appcast.xml
```

### 2. Homebrew Tap (`KaranocaVe/homebrew-forgecue`)
- Cask `forgecue` (`auto_updates true`) downloads `ForgeCue-<ver>-macos.dmg` from GitHub Releases.
- Formula `forgecue-cli` supports macOS (`arm64`, `x86_64`) and Linux (`x86_64`, `aarch64`) with bash/zsh/fish completions.

### 3. Windows Package Managers (WinGet & Scoop)
Both generators (`just/packaging.just`) consume release `SHA256SUMS.txt` (or support sample dry-run validation locally):
```bash
# WinGet 1.12.0 multi-file manifests for KaranocaVe.ForgeCue & KaranocaVe.ForgeCue.CLI
just generate-winget 0.6.1 release-artifacts/SHA256SUMS.txt dist/winget
# Dry-run schema check without SHA256SUMS.txt:
just generate-winget 0.6.1 "" "" "" 1 1

# Scoop manifests (forgecue.json using Portable.zip + forgecue-cli.json)
just generate-scoop 0.6.1 release-artifacts/SHA256SUMS.txt dist/scoop
```
See [packaging/winget/README.md](../packaging/winget/README.md) and [packaging/scoop/](../packaging/scoop/) for channel details.

### 4. Linux Native Packages (`.deb`, `.rpm`) & Signed Repositories (APT, DNF)
The official ForgeCue Ed25519 archive signing key (fingerprint `7C88 E682 2FC4 5B63 E2BF C2DC C08B E346 D70B 9BF4`, public key committed at [packaging/keys/forgecue-archive-keyring.asc](../packaging/keys/forgecue-archive-keyring.asc)) signs both the APT repository (`InRelease` / `Release.gpg`) and RPM packages + `repodata/repomd.xml.asc`.

```bash
# Build .deb packages (CLI on ubuntu:24.04 or debian:trixie; GNOME & KDE on debian:trixie)
just package-deb cli   0.6.1 amd64 target/release/forgecue dist/deb
just package-deb gnome 0.6.1 amd64 stage-gnome/forgecue-gnome-0.6.1-linux-x86_64 dist/deb
just package-deb kde   0.6.1 amd64 stage-kde/forgecue-kde-0.6.1-linux-x86_64 dist/deb

# Build .rpm packages (Fedora 44+)
just package-rpm cli   0.6.1 x86_64 target/release/forgecue dist/rpm
just package-rpm gnome 0.6.1 x86_64 dist-gnome/forgecue-gnome-0.6.1-linux-x86_64.tar.gz dist/rpm
just package-rpm kde   0.6.1 x86_64 dist-kde/forgecue-kde-0.6.1-linux-x86_64.tar.gz dist/rpm

# Build signed APT repository (requires apt-utils, gpg; reads GPG_PRIVATE_KEY / GPG_PASSPHRASE)
just build-apt-repo dist/deb dist/site-apt gh-pages/apt 3

# Build signed RPM/DNF repository (requires rpm-sign, createrepo_c, gpg; reads GPG_PRIVATE_KEY / GPG_PASSPHRASE)
just build-rpm-repo dist/rpm dist/site-rpm gh-pages/rpm 3
```
See [packaging/deb/README.md](../packaging/deb/README.md) and [packaging/rpm/README.md](../packaging/rpm/README.md) for private `libforgecue_cabi.so` `RUNPATH` and `dpkg-shlibdeps` / RPM dependency notes.

### 5. Linux Self-Updating Velopack AppImages (`debian:trixie`)
Requires `squashfs-tools`, `zstd`, `librsvg2-bin`, `patchelf`, and `vpk` (`dotnet tool install -g vpk`):
```bash
just package-appimage-gnome 0.6.1 stage-gnome/forgecue-gnome-0.6.1-linux-x86_64 dist/appimage-gnome
just package-appimage-kde   0.6.1 stage-kde/forgecue-kde-0.6.1-linux-x86_64 dist/appimage-kde
```
Pass `dry_run=1` (and optionally `keep_appdir=1`) to assemble and verify `.AppDir` bundles without invoking `vpk`. See [packaging/appimage/README.md](../packaging/appimage/README.md).

### 6. Arch Linux (AUR) & Flatpak / Flathub
```bash
# Generate PKGBUILD + .SRCINFO for forgecue-cli-bin, forgecue-gnome-bin, forgecue-kde-bin
just generate-aur 0.6.1 release-artifacts/SHA256SUMS.txt dist/aur

# Generate offline Cargo source JSON manifests for Flatpak manifests
just generate-flatpak-sources
# Build & lint with flatpak-builder against packaging/flatpak/io.github.karanocave.ForgeCue.{Gnome,Kde}.yml
```
See [packaging/aur/README.md](../packaging/aur/README.md) and [packaging/flatpak/README.md](../packaging/flatpak/README.md).

### 7. Unified GitHub Pages Distribution Hub (`https://karanocave.github.io/forgecue/`)
`just build-pages-site` (`just/release.just`) assembles `index.html`, `macos/appcast.xml`, `apt/`, `rpm/`, `forgecue-archive-keyring.asc`, `.nojekyll`, and `.well-known/org.flathub.VerifiedApps.txt` while preserving prior versions from an existing `gh-pages` tree:
```bash
just build-pages-site 0.6.1 dist/site gh-pages dist/site-apt dist/site-rpm dist/appcast.xml
```
See [packaging/repos/README.md](../packaging/repos/README.md) for the exact `gh-pages` directory layout.

## Release Automation (Release Please) & GitHub Actions Secrets

Releases are automated end-to-end with **[Release Please](https://github.com/googleapis/release-please)** (`.github/workflows/release-please.yml`, `release-please-config.json`, `.release-please-manifest.json`), with all CI/CD workflows executing directly through `just`:

1. **Conventional Commits on `main`** (`feat:`, `fix:`, `perf:`, etc.) automatically open and keep up to date a single Release PR (`chore(main): release X.Y.Z`) that updates `CHANGELOG.md`, `.release-please-manifest.json`, and all 15 multi-language version manifests marked with `x-release-please-version` (Rust workspace, GNOME, KDE CMake/C++, Windows `.csproj`/`app.manifest`/XAML/C#/`.resw`, and RPM `.spec`).
2. **Automatic `Cargo.lock` sync**: whenever a Release PR is opened or updated, `release-please.yml` runs `just release-sync-lockfiles` (`cargo update --workspace --offline` on both the root workspace and `apps/linux-gnome/Cargo.toml`) so `--locked` CI builds stay green.
3. **One-click release on merge**: merging the Release PR tags `vX.Y.Z`, creates a draft GitHub Release (`draft: true`), and automatically invokes `.github/workflows/release.yml` via `workflow_call` (or via `push: tags` if a custom `RELEASE_PLEASE_TOKEN` PAT is configured). Once all platform binaries, checksums, and attestations succeed, `release.yml` uploads every asset, publishes the release (`draft: false`), updates GitHub Pages (`appcast.xml`, APT, RPM), and dispatches downstream package channels.

Manual tag pushes (`v*.*.*`) also remain supported directly by `.github/workflows/release.yml`, which produces:
- **macOS Universal App:** strictly `ForgeCue-<ver>-macos.dmg` (no `.app.zip`; ad-hoc signed inside-out with fixed bundle ID `io.forgecue.app`, or Developer ID signed + Apple notarized when Apple secrets are configured)
- **Windows 11 Native App (`x64` & `arm64`, self-contained .NET 8 / WinUI 3 + Velopack):** `ForgeCue-win-{x64,arm64}-Setup.exe`, `ForgeCue-win-{x64,arm64}-Portable.zip`, `.nupkg`, and `releases.win-{x64,arm64}.json`
- **Linux Native Packages & AppImages:**
  - `.deb` packages (`forgecue-cli`, `forgecue-gnome`, `forgecue-kde`) and signed APT repo (`https://karanocave.github.io/forgecue/apt/`)
  - `.rpm` packages (`forgecue-cli`, `forgecue-gnome`, `forgecue-kde`) and signed DNF/RPM repo (`https://karanocave.github.io/forgecue/rpm/`)
  - Self-updating Velopack AppImages (`ForgeCueGnome-linux-gnome-x64.AppImage`, `ForgeCueKde-linux-kde-x64.AppImage`) and `releases.linux-{gnome,kde}-x64.json`
  - Portable tarballs (`forgecue-gnome-<ver>-linux-x86_64.tar.gz`, `forgecue-kde-<ver>-linux-x86_64.tar.gz`)
- **Standalone CLI Binaries (6 targets):** `forgecue-v<ver>-{aarch64,x86_64}-apple-darwin.tar.gz`, `forgecue-v<ver>-{x86_64,aarch64}-unknown-linux-gnu.tar.gz`, and `forgecue-v<ver>-{x86_64,aarch64}-pc-windows-msvc.zip`
- **Verification & Provenance:** `SHA256SUMS.txt`, dual Cargo dependency inventories (`cargo-metadata-sbom.json` and `cargo-metadata-gnome-sbom.json`), and GitHub build provenance attestation (`actions/attest-build-provenance@v2`)

### GitHub Actions Secrets Matrix

Secrets are strictly opt-in — signing and external publishing jobs run **only** when their corresponding secrets are configured and are never fabricated or spoofed:

| Secret(s) | Requirement | Purpose |
| --- | --- | --- |
| `RELEASE_PLEASE_TOKEN` | Optional (PAT) | Optional GitHub PAT for Release Please so Release PRs trigger standard CI workflows automatically; without it, default `GITHUB_TOKEN` still opens Release PRs and chains `release.yml` directly via `workflow_call`. |
| `SPARKLE_EDDSA_PRIVATE_KEY` | Required for macOS auto-update feed | Signs `ForgeCue-<ver>-macos.dmg` into `macos/appcast.xml` via Sparkle `sign_update` (matches `SUPublicEDKey`). |
| `GPG_PRIVATE_KEY` *(+ optional `GPG_PASSPHRASE`)* | Required for signed Linux APT/RPM repos | Signs APT `InRelease`/`Release.gpg` and RPM packages + `repomd.xml.asc` with Ed25519 key `7C88 E682 2FC4 5B63 E2BF C2DC C08B E346 D70B 9BF4`. |
| `HOMEBREW_TAP_TOKEN` | Recommended (external tap) | Dispatches `update-forgecue.yml` in `KaranocaVe/homebrew-forgecue` with the released tag. |
| `SCOOP_BUCKET_TOKEN` | Recommended (external bucket) | Pushes updated `forgecue.json` & `forgecue-cli.json` to `KaranocaVe/scoop-forgecue`. |
| `APPLE_CODESIGN_IDENTITY`, `APPLE_DEVELOPER_CERT_P12`, `APPLE_DEVELOPER_CERT_PASSWORD`, `APPLE_NOTARY_KEY_ID`, `APPLE_NOTARY_ISSUER_ID`, `APPLE_NOTARY_KEY_P8` | Optional (production macOS signing) | Replaces ad-hoc signing with Developer ID signing + Apple notarization & stapling. |
| `AUR_SSH_PRIVATE_KEY` | Optional (Arch User Repository) | Pushes generated `PKGBUILD` / `.SRCINFO` to `aur.archlinux.org` (`forgecue-{cli,gnome,kde}-bin`). |
| `FLATHUB_VERIFICATION_TOKEN` | Optional (Flathub verification) | Populates `.well-known/org.flathub.VerifiedApps.txt` on `gh-pages` for Flathub app-ID ownership verification. |
| `CARGO_REGISTRY_TOKEN` | Optional (crates.io) | Publishes workspace crates to crates.io upon explicit maintainer approval. |
