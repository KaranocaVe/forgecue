# Build and Release Guide

## Building Components Independently

### Rust Core & SDK (No Xcode / GTK / Qt / Windows SDK Required)
```bash
cargo build -p forgecue --release
cargo test --workspace --exclude forgecue-ffi --exclude forgecue-benchmarks --exclude forgecue-gnome
```
*(Root `Cargo.toml` defines `default-members` excluding `apps/linux-gnome`, so plain `cargo test` works cleanly on hosts without GTK 4 while sharing a single unified `Cargo.lock` across the entire repository.)*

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
# Header: crates/forgecue-cabi/include/forgecue_cabi.h (75 exported symbols, contract 0.7.0)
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

`just build-macos` (`just/macos.just`) embeds `SUFeedURL` (`https://karanocave.github.io/forgecue/macos/appcast.xml`) and `SUPublicEDKey` (`uSVkv0tNnoaLzkfnQNAXbPAayMHpwTnIYNMFhzpEhA0=`) into `Info.plist` by default (`FORGECUE_DISABLE_SPARKLE=0`) unless `FORGECUE_DISABLE_SPARKLE=1` is set. Signing is strictly inside-out (`Installer.xpc`, `Downloader.xpc` with `--preserve-metadata=entitlements`, `Autoupdate`, `Updater.app`, `Sparkle.framework`, then `ForgeCue.app`) without `--deep`. When `APPLE_CODESIGN_IDENTITY` is unset, it uses ad-hoc signing (`codesign --force --sign -`) with fixed bundle identifier `io.forgecue.app`, allowing a future upgrade to Developer ID signing + Apple notarization without breaking macOS Keychain or Sparkle identity.

### Native Linux GNOME 48 Application (`apps/linux-gnome/`)
Requires GTK 4.16+ (4.14+ API floor), Libadwaita 1.7+, and Rust 1.92+ (required by `gtk4 0.11` / `glib 0.22`; Core/SDK/CLI retain MSRV 1.89). `apps/linux-gnome` is a member of the unified root Cargo workspace (single `Cargo.lock`, inheriting `[workspace.package]`, `[workspace.lints]`, and `[profile.release]`). In release CI, **`debian:trixie`** builds the portable `.tar.gz`, `.deb`, and Velopack AppImage, while **`fedora:44`** builds the `.rpm` (and runs GUI CI):
```bash
desktop-file-validate apps/linux-gnome/data/io.forgecue.Gnome.desktop
appstreamcli validate --no-net apps/linux-gnome/data/io.forgecue.Gnome.metainfo.xml
cargo test -p forgecue-gnome
cargo build -p forgecue-gnome --release --locked
# Output: target/release/forgecue-gnome
```
`apps/linux-gnome/Cargo.toml` links the Rust `velopack` (`1.3.39-g8d2844f`) crate under `#![forbid(unsafe_code)]`. Self-updates activate only when running inside a Velopack-packaged AppImage (`linux-gnome-x64` channel) and automatically defer to Flatpak, Nix, or the distribution package manager otherwise. The demo screenshot harness is gated behind `--features screenshot-demo` (off by default in production builds).

### Native Linux KDE Plasma 6 Application (`apps/linux-kde/`)
Requires Qt 6.6+, CMake 3.24+, Ninja, Extra CMake Modules, KF6 (`Kirigami`, `KirigamiAddons`, `StatusNotifierItem`, `Notifications`, `ColorScheme`, `IconThemes`, `I18n`, `CoreAddons`, `Config`, `WindowSystem`), and Breeze (`qqc2-desktop-style`). In release CI, **`debian:trixie`** builds the portable `.tar.gz`, `.deb`, and Velopack AppImage, while **`fedora:44`** builds the `.rpm` (and runs GUI CI):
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
For Velopack AppImage builds, pass `-DFORGECUE_ENABLE_VELOPACK=ON -DVELOPACK_LIBC_DIR=<path-to-velopack_libc>` (`1.3.39-g8d2844f`, channel `linux-kde-x64`). For source, `.deb`, `.rpm`, AUR, Nix, and Flatpak builds, Velopack is omitted cleanly (`-DFORGECUE_ENABLE_VELOPACK=OFF` or unset `VELOPACK_LIBC_DIR`). The demo screenshot harness is gated off by default (`-DFORGECUE_ENABLE_DEMO_HARNESS=OFF`).

### Native Windows 11 Application (`apps/windows/`)
Targets `net8.0-windows10.0.22621.0` (`WindowsPackageType=None`, self-contained) using **`Microsoft.WindowsAppSDK 2.7.2`**, **`Microsoft.Windows.SDK.BuildTools 10.0.28000.3231`**, and **`CommunityToolkit.WinUI.Controls.* 8.3.x`**; requires .NET 8 SDK (plus .NET 10 SDK for Velopack `vpk` CLI) and Rust 1.89+ (verified on `windows-latest` and `windows-11-arm` in `.github/workflows/ci-windows.yml`). The demo screenshot harness is gated off by default (`ForgeCueEnableDemoHarness=false`):
```powershell
# Example for ARM64 (substitute x86_64-pc-windows-msvc / x64 / win-x64 for x64)
cargo build -p forgecue-cabi --release --target aarch64-pc-windows-msvc
New-Item -ItemType Directory -Force apps/windows/native/win-arm64 | Out-Null
Copy-Item target/aarch64-pc-windows-msvc/release/forgecue_cabi.dll apps/windows/native/win-arm64/

dotnet test apps/windows/ForgeCue.Core.Tests/ForgeCue.Core.Tests.csproj -c Release -p:Platform=ARM64 -r win-arm64
dotnet publish apps/windows/ForgeCue.App/ForgeCue.App.csproj -c Release -p:Platform=ARM64 -r win-arm64 `
  -p:SelfContained=true -p:WindowsAppSDKSelfContained=true -o dist/ForgeCue-win-arm64

# Pack Velopack Setup.exe, Portable.zip, .nupkg, and releases.win-arm64.json (requires `dotnet tool install -g vpk`)
vpk pack --packId ForgeCue --packVersion <version> --packDir dist/ForgeCue-win-arm64 `
  --mainExe ForgeCue.exe --icon apps/windows/ForgeCue.App/Assets/ForgeCue.ico `
  --channel win-arm64 --runtime win-arm64 --outputDir dist/velopack-arm64
```

### Nix Flake (`flake.nix` + `flake.lock`)
Pinned with `flake.lock` for deterministic builds on `x86_64-linux` and `aarch64-linux` against the unified `Cargo.lock`, exposing `overlays.default`, `checks` (including AppStream/desktop validation), and development shells:
```bash
nix build .#forgecue-cli    # or .#forgecue-cabi, .#forgecue-gnome, .#forgecue-kde
nix run .#forgecue-cli -- --version
nix develop                 # Rust core shell (or .#gnome / .#kde)
nix flake check
```

## Versioning Policy

- **Workspace crates, CLI, and desktop apps** share unified `0.x` SemVer (`0.6.4` release line) while remaining structurally decoupled for independent versioning when needed.
- **FFI & C ABI Contracts** are tracked canonically via `forgecue_bridge::BRIDGE_CONTRACT_VERSION` (`ffi_contract_version()` and `forgecue_cabi_contract_version()`, currently `0.7.0`). Binary ABI compatibility is not promised across `0.x` minor bumps.

## Built-In Auto-Update Architecture

| Platform | Engine & Version | Feed / Source | Channel / Identity | External Package Manager Handling |
| --- | --- | --- | --- | --- |
| **macOS** | Sparkle `2.11.1` (MIT) | `https://karanocave.github.io/forgecue/macos/appcast.xml` | Bundle ID `io.forgecue.app`, Ed25519 `SUPublicEDKey` `uSVkv0tNnoaLzkfnQNAXbPAayMHpwTnIYNMFhzpEhA0=` | Homebrew Cask sets `auto_updates true`; Sparkle only activates inside bundled `.app` with feed/key configured. |
| **Windows 11** | Velopack `1.3.39-g8d2844f` (MIT) | GitHub Releases (`KaranocaVe/forgecue`) | `win-x64`, `win-arm64` (`Setup.exe` per-user install under `%LocalAppData%\ForgeCue`) | Automatically disabled for `Portable.zip` (`.portable`), Scoop (`\scoop\apps\`), and dev builds. |
| **Linux GNOME** | Velopack `1.3.39-g8d2844f` (MIT, Rust `velopack` crate) | GitHub Releases (`KaranocaVe/forgecue`) | `linux-gnome-x64` (`ForgeCueGnome-linux-gnome-x64.AppImage`) | Automatically detects and defers to Flatpak (`/.flatpak-info`), Nix (`/nix/store`), system packages (`/usr`), and portable `.tar.gz`. |
| **Linux KDE Plasma 6** | Velopack `1.3.39-g8d2844f` (MIT, C++20 `velopack_libc`) | GitHub Releases (`KaranocaVe/forgecue`) | `linux-kde-x64` (`ForgeCueKde-linux-kde-x64.AppImage`) | Omitted in source/distro builds; at runtime detects and defers to Flatpak, Nix, system packages, and portable `.tar.gz`. |

All desktop clients honor ForgeCue's portable `platform.automaticUpdates` (`disabled`, `default`, `enabled`) and `platform.showUpdateNotifications` preferences.

## Multi-Channel Packaging & Repository Reproduction

All build, packaging, repository signing, governance, and release tasks live in the modular [`justfile`](../justfile) + [`just/`](../just/) command plane (`just --list` for the complete grouped index) backed by the internal Rust automation crate [`crates/xtask`](../crates/xtask/) (`check-repo`, `check-l10n`, `generate-winget`, `generate-scoop`, `generate-aur`, `generate-appcast`, `release-notes`, `sync-release-pr`) alongside packaging metadata under [`packaging/`](../packaging/). There are no standalone helper scripts (`xtask check-repo` forbids any `scripts/` directory).

### 1. macOS Sparkle Appcast (`macos/appcast.xml`)
`just generate-appcast` (`just/macos.just` → `crates/xtask`) signs the Universal `.dmg` using Sparkle `2.11.1`'s `sign_update --ed-key-file -`, reading `SPARKLE_EDDSA_PRIVATE_KEY` from the environment via stdin (never on command-line arguments):
```bash
export SPARKLE_EDDSA_PRIVATE_KEY="<base64-ed25519-private-key>"
just generate-appcast <version> dist/ForgeCue-<version>-macos.dmg dist/appcast.xml gh-pages/macos/appcast.xml
```

### 2. Homebrew Tap (`KaranocaVe/homebrew-forgecue`)
- Cask `forgecue` (`auto_updates true`) downloads `ForgeCue-<ver>-macos.dmg` from GitHub Releases.
- Formula `forgecue-cli` supports macOS (`arm64`, `x86_64`) and Linux (`x86_64`, `aarch64`) with bash/zsh/fish completions.

### 3. Windows Package Managers (WinGet & Scoop)
Both generators (`just/packaging.just` → `crates/xtask`) consume release `SHA256SUMS.txt` (or support sample dry-run validation locally):
```bash
# WinGet 1.12.0 multi-file manifests for KaranocaVe.ForgeCue & KaranocaVe.ForgeCue.CLI
just generate-winget <version> release-artifacts/SHA256SUMS.txt dist/winget
# Dry-run schema check without SHA256SUMS.txt:
just generate-winget <version> "" "" "" 1 1

# Scoop manifests (forgecue.json using Portable.zip + forgecue-cli.json)
just generate-scoop <version> release-artifacts/SHA256SUMS.txt dist/scoop
```
See [packaging/winget/README.md](../packaging/winget/README.md) and [packaging/scoop/README.md](../packaging/scoop/README.md) for channel details.

### 4. Linux Native Packages (`.deb`, `.rpm`) & Signed Repositories (APT, DNF)
The official ForgeCue Ed25519 archive signing key (fingerprint `7C88 E682 2FC4 5B63 E2BF C2DC C08B E346 D70B 9BF4`, public key committed at [packaging/keys/forgecue-archive-keyring.asc](../packaging/keys/forgecue-archive-keyring.asc)) signs both the APT repository (`InRelease` / `Release.gpg`) and RPM packages + `repodata/repomd.xml.asc`.

```bash
# Build .deb packages (CLI on ubuntu:24.04 or debian:trixie; GNOME & KDE on debian:trixie)
just package-deb cli   <version> amd64 target/release/forgecue dist/deb
just package-deb gnome <version> amd64 stage-gnome/forgecue-gnome-<version>-linux-x86_64 dist/deb
just package-deb kde   <version> amd64 stage-kde/forgecue-kde-<version>-linux-x86_64 dist/deb

# Build .rpm packages (Fedora 44+)
just package-rpm cli   <version> x86_64 target/release/forgecue dist/rpm
just package-rpm gnome <version> x86_64 target/release/forgecue-gnome dist/rpm
just package-rpm kde   <version> x86_64 stage-kde dist/rpm

# Build signed APT repository (requires apt-utils, gpg; reads GPG_PRIVATE_KEY / GPG_PASSPHRASE)
just build-apt-repo dist/deb dist/site-apt gh-pages/apt 3

# Build signed RPM/DNF repository (requires rpm-sign, createrepo_c, gpg; reads GPG_PRIVATE_KEY / GPG_PASSPHRASE)
just build-rpm-repo dist/rpm dist/site-rpm gh-pages/rpm 3
```
See [packaging/deb/README.md](../packaging/deb/README.md) and [packaging/rpm/README.md](../packaging/rpm/README.md) for private `libforgecue_cabi.so` `RUNPATH` and `dpkg-shlibdeps` / RPM dependency notes.

### 5. Linux Self-Updating Velopack AppImages (`debian:trixie`)
Requires `squashfs-tools`, `zstd`, `librsvg2-bin`, `patchelf`, and `vpk` (`dotnet tool install -g vpk`):
```bash
just package-appimage-gnome <version> stage-gnome/forgecue-gnome-<version>-linux-x86_64 dist/appimage-gnome
just package-appimage-kde   <version> stage-kde/forgecue-kde-<version>-linux-x86_64 dist/appimage-kde
```
Pass `x64 1` (dry run) or `x64 1 1` (dry run + keep `.AppDir`) to assemble and verify `.AppDir` bundles without invoking `vpk`. See [packaging/appimage/README.md](../packaging/appimage/README.md).

### 6. Arch Linux (AUR) & Flatpak / Flathub
```bash
# Generate PKGBUILD + .SRCINFO for forgecue-cli-bin, forgecue-gnome-bin, forgecue-kde-bin
just generate-aur <version> release-artifacts/SHA256SUMS.txt dist/aur

# Generate offline Cargo source JSON manifests from the unified root Cargo.lock
just generate-flatpak-sources
# Build & lint with flatpak-builder against packaging/flatpak/io.github.karanocave.ForgeCue.{Gnome,Kde}.yml
```
See [packaging/aur/README.md](../packaging/aur/README.md) and [packaging/flatpak/README.md](../packaging/flatpak/README.md).

### 7. Unified GitHub Pages Distribution Hub (`https://karanocave.github.io/forgecue/`)
`just build-pages-site` (`just/release.just`) assembles `index.html`, `macos/appcast.xml`, `apt/`, `rpm/`, `forgecue-archive-keyring.asc`, `.nojekyll`, and `.well-known/org.flathub.VerifiedApps.txt` while preserving prior versions from an existing `gh-pages` tree:
```bash
just build-pages-site <version> dist/site gh-pages dist/site-apt dist/site-rpm dist/appcast.xml
```
After publishing to `gh-pages`, `just release-verify-pages <tag>` polls live GitHub Pages and cryptographically verifies the live keyring fingerprint, Sparkle `appcast.xml` XML + Ed25519 signature, APT `InRelease`/`Release.gpg` + `Packages.gz` (`amd64`/`arm64`), and RPM `repomd.xml.asc` (`x86_64`/`aarch64`). See [packaging/repos/README.md](../packaging/repos/README.md) for the exact `gh-pages` directory layout.

## CI Gate, CodeQL, Release Automation & GitHub Actions Secrets

Continuous integration is orchestrated through a single required branch-protection check:

- **Unified CI Gate (`.github/workflows/ci-gate.yml`):** Uses `dorny/paths-filter` to dispatch only affected suites (`ci-governance.yml`, `ci-rust.yml`, `ci-macos.yml`, `ci-windows.yml`, `ci-linux-gui.yml`, `ci-packaging.yml`, `security.yml`) while always running `ci-governance.yml` (`xtask check-repo`, `xtask check-l10n`, `shellcheck` over `.just` Bash recipes, `actionlint`, `zizmor`, and offline `lychee` Markdown link/anchor checks), then aggregates all statuses into one `CI Gate` check.
- **Static Security Analysis (`.github/workflows/codeql.yml`):** Multi-language CodeQL Advanced Setup covering `actions`, `rust`, `csharp`, and `c-cpp` (`build-mode: none`) on pushes/PRs to `main` and weekly Monday schedules.
- **Supply-Chain Hardening:** Every GitHub Action is pinned to a 40-char commit SHA; Dependabot enforces a 7-day `cooldown` across `cargo`, `nuget`, and `github-actions`; sensitive release signing & publishing jobs run inside the protected GitHub `release` Environment (`main` + `v*.*.*`).

Releases are automated end-to-end with **[Release Please](https://github.com/googleapis/release-please)** (`.github/workflows/release-please.yml`, `release-please-config.json`, `.release-please-manifest.json`), with all CI/CD workflows executing directly through `just` and `crates/xtask`:

1. **Conventional Commits on `main`** (`feat:`, `fix:`, `perf:`, etc.) automatically open and keep up to date a single Release PR (`chore(main): release X.Y.Z`) that updates `CHANGELOG.md`, `.release-please-manifest.json`, and all 11 multi-language version manifests marked with `x-release-please-version` (root `Cargo.toml` — inherited automatically by `apps/linux-gnome/Cargo.toml` — KDE CMake/C++, Windows `.csproj`/`app.manifest`/XAML/C#, and RPM `.spec`).
2. **Automatic unified `Cargo.lock` & README sync**: whenever a Release PR is opened or updated, `release-please.yml` runs `just release-sync-lockfiles` (`cargo update --workspace` against the single unified root `Cargo.lock` + `xtask sync-release-pr` for `README.md` / `README.zh-CN.md` download links) so `--locked` CI builds stay green.
3. **One-click release on merge**: merging the Release PR tags `vX.Y.Z`, creates a draft GitHub Release (`draft: true`), and automatically invokes `.github/workflows/release.yml` via `workflow_call` (or via `push: tags` if a custom `RELEASE_PLEASE_TOKEN` PAT is configured). Once all platform binaries pass the 34-asset completeness gate, `sha256sum -c` verification, and SLSA build provenance attestation, `release.yml` uploads every asset to the draft release, publishes atomically (`draft: false`), updates GitHub Pages (`appcast.xml`, APT, RPM), runs `just release-verify-pages`, and dispatches downstream package channels (failing loudly in the step summary if any configured channel fails).

Manual tag pushes (`v*.*.*`) and `workflow_dispatch` also remain supported directly by `.github/workflows/release.yml`. When re-dispatching `release.yml` against a newer hotfix `ref` for an unpublished draft whose `vX.Y.Z` tag already exists, retarget the unpublished tag with admin bypass first (`gh api --method PATCH repos/KaranocaVe/forgecue/git/refs/tags/<tag> -f sha=<sha> -F force=true`), as `Protect published release tags (v*)` blocks `GITHUB_TOKEN` from moving existing tags and `verify-release-ref` fails fast on mismatches. `.github/workflows/release.yml` produces:
- **macOS Universal App:** strictly `ForgeCue-<ver>-macos.dmg` (no `.app.zip`; ad-hoc signed inside-out with fixed bundle ID `io.forgecue.app`, or Developer ID signed + Apple notarized when Apple secrets are configured)
- **Windows 11 Native App (`x64` & `arm64`, self-contained .NET 8 / WinUI 3 + Velopack):** `ForgeCue-win-{x64,arm64}-Setup.exe`, `ForgeCue-win-{x64,arm64}-Portable.zip`, `.nupkg`, `RELEASES-win-{x64,arm64}`, and `releases.win-{x64,arm64}.json`
- **Linux Native Packages & AppImages:**
  - `.deb` packages (`forgecue-cli`, `forgecue-gnome`, `forgecue-kde`, built on `ubuntu:24.04` / `debian:trixie`) and signed APT repo (`https://karanocave.github.io/forgecue/apt/`)
  - `.rpm` packages (`forgecue-cli`, `forgecue-gnome`, `forgecue-kde`, built on `fedora:44`) and signed DNF/RPM repo (`https://karanocave.github.io/forgecue/rpm/`)
  - Self-updating Velopack AppImages (`ForgeCueGnome-linux-gnome-x64.AppImage`, `ForgeCueKde-linux-kde-x64.AppImage`, built on `debian:trixie`), `.nupkg`, and `releases.linux-{gnome,kde}-x64.json`
  - Portable tarballs (`forgecue-gnome-<ver>-linux-x86_64.tar.gz`, `forgecue-kde-<ver>-linux-x86_64.tar.gz`, built on `debian:trixie`)
- **Standalone CLI Binaries (6 targets):** `forgecue-v<ver>-{aarch64,x86_64}-apple-darwin.tar.gz`, `forgecue-v<ver>-{x86_64,aarch64}-unknown-linux-gnu.tar.gz`, and `forgecue-v<ver>-{x86_64,aarch64}-pc-windows-msvc.zip`
- **Verification & Provenance:** Pre-release 34-asset completeness gate + self-checked `SHA256SUMS.txt` (`sha256sum -c`), unified Cargo workspace dependency inventory (`cargo-metadata-sbom.json` covering all crates including `forgecue-gnome`), and GitHub SLSA build provenance attestation (SHA-pinned `actions/attest-build-provenance@v4`)

### GitHub Actions Secrets Matrix

Secrets are strictly opt-in and scoped to the protected **`release` GitHub Environment** (except `RELEASE_PLEASE_TOKEN`, which runs on `main` in `release-please.yml`) — signing and external publishing jobs run **only** when their corresponding secrets are configured and are never fabricated or spoofed:

| Secret(s) | Scope / Requirement | Purpose |
| --- | --- | --- |
| `RELEASE_PLEASE_TOKEN` | Repo — Optional (PAT) | Optional GitHub PAT for Release Please so Release PRs trigger standard CI workflows automatically; without it, default `GITHUB_TOKEN` still opens Release PRs and chains `release.yml` directly via `workflow_call`. |
| `SPARKLE_EDDSA_PRIVATE_KEY` | `release` Env — Required for macOS auto-update feed | Signs `ForgeCue-<ver>-macos.dmg` into `macos/appcast.xml` via Sparkle `sign_update` (matches `SUPublicEDKey`). |
| `GPG_PRIVATE_KEY` *(+ optional `GPG_PASSPHRASE`)* | `release` Env — Required for signed Linux APT/RPM repos | Signs APT `InRelease`/`Release.gpg` and RPM packages + `repomd.xml.asc` with Ed25519 key `7C88 E682 2FC4 5B63 E2BF C2DC C08B E346 D70B 9BF4`. |
| `HOMEBREW_TAP_TOKEN` | `release` Env — Recommended (external tap) | Dispatches `update-forgecue.yml` in `KaranocaVe/homebrew-forgecue` with the released tag (also acts as fallback token for Scoop Bucket dispatch when `SCOOP_BUCKET_TOKEN` is unset). |
| `SCOOP_BUCKET_TOKEN` | `release` Env — Optional (external bucket) | Dispatches `update-scoop.yml` in `KaranocaVe/scoop-forgecue` (falls back to `HOMEBREW_TAP_TOKEN` if unset). |
| `WINGET_PR_TOKEN` | `release` Env — Optional (WinGet PRs) | Authenticates SHA-256 verified Komac (`just release-submit-winget`) to open update PRs against `microsoft/winget-pkgs` for `KaranocaVe.ForgeCue` and `KaranocaVe.ForgeCue.CLI`. |
| `APPLE_CODESIGN_IDENTITY`, `APPLE_DEVELOPER_CERT_P12`, `APPLE_DEVELOPER_CERT_PASSWORD`, `APPLE_NOTARY_KEY_ID`, `APPLE_NOTARY_ISSUER_ID`, `APPLE_NOTARY_KEY_P8` | `release` Env — Optional (production macOS signing) | Replaces ad-hoc signing with Developer ID signing + Apple notarization & stapling. |
| `AUR_SSH_PRIVATE_KEY` | `release` Env — Optional (Arch User Repository) | Pushes generated `PKGBUILD` / `.SRCINFO` to `aur.archlinux.org` (`forgecue-{cli,gnome,kde}-bin`). |
| `FLATHUB_VERIFICATION_TOKEN` | `release` Env — Optional (Flathub verification) | Wired into both `release.yml` and `publish-pages.yml` (`just build-pages-site`) to populate `.well-known/org.flathub.VerifiedApps.txt` on `gh-pages` for Flathub app-ID ownership verification. |

*(Future crates.io publishing is not currently wired into `release.yml`; a `CARGO_REGISTRY_TOKEN` secret would only be introduced if/when automated crates.io publishing is explicitly enabled.)*
