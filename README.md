<p align="center">
  <img src="assets/logo.png" width="128" height="128" alt="ForgeCue App Icon" />
</p>

<h1 align="center">ForgeCue</h1>

<p align="center">
  <strong>A cross-platform Git forge notification client powered by Rust, with truly native interfaces.</strong>
</p>

<p align="center">
  <a href="https://github.com/KaranocaVe/forgecue/actions/workflows/ci-rust.yml"><img src="https://github.com/KaranocaVe/forgecue/actions/workflows/ci-rust.yml/badge.svg" alt="CI: Rust Core" /></a>
  <a href="https://github.com/KaranocaVe/forgecue/actions/workflows/ci-macos.yml"><img src="https://github.com/KaranocaVe/forgecue/actions/workflows/ci-macos.yml/badge.svg" alt="CI: macOS" /></a>
  <a href="https://github.com/KaranocaVe/forgecue/actions/workflows/ci-windows.yml"><img src="https://github.com/KaranocaVe/forgecue/actions/workflows/ci-windows.yml/badge.svg" alt="CI: Windows 11" /></a>
  <a href="https://github.com/KaranocaVe/forgecue/actions/workflows/ci-linux-gui.yml"><img src="https://github.com/KaranocaVe/forgecue/actions/workflows/ci-linux-gui.yml/badge.svg" alt="CI: Linux GNOME & KDE" /></a>
  <a href="https://github.com/KaranocaVe/forgecue/actions/workflows/security.yml"><img src="https://github.com/KaranocaVe/forgecue/actions/workflows/security.yml/badge.svg" alt="Security Audit" /></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/License-MIT-blue.svg" alt="License: MIT" /></a>
  <img src="https://img.shields.io/badge/Rust-1.89%2B%20(Edition%202024)-orange.svg" alt="Rust 1.89+" />
</p>

<p align="center">
  <strong>English</strong> · <a href="README.zh-CN.md">简体中文</a>
</p>

---

**ForgeCue** is an open-source Git forge notification client and embeddable Rust SDK built around one architectural principle:

> **Shared Core, Native Frontends.**

Instead of bundling Chromium and Node.js inside Electron, ForgeCue implements all forge integrations, synchronization, caching, filtering, security, and state management once in a headless, cross-platform **Rust Core** (`forgecue`), and connects truly native operating-system frontends in-process: **SwiftUI / Liquid Glass on macOS**, **Fluent 2 / WinUI 3 on Windows 11**, **GTK 4 / Libadwaita on Linux GNOME**, and **Qt 6 / Kirigami 6 / Breeze on Linux KDE Plasma 6**.

## Screenshots (Truly Native Frontends)

### macOS (SwiftUI + Liquid Glass)
<p align="center">
  <img src="assets/screenshot-macos-window.png" width="96%" alt="ForgeCue macOS Native 3-Column Inbox Window (Dark Mode)" />
</p>
<p align="center">
  <img src="assets/screenshot-macos-inbox.png" width="38%" alt="ForgeCue macOS Native Menu Bar Inbox" />
  <img src="assets/screenshot-macos-settings.png" width="54%" alt="ForgeCue macOS Native Settings" />
</p>

### Windows 11 (Fluent 2 + WinUI 3 + Mica & DesktopAcrylic)
<p align="center">
  <img src="assets/screenshot-windows-light.png" width="66%" alt="ForgeCue Windows 11 Fluent 2 Light Mode" />
  <img src="assets/screenshot-windows-flyout.png" width="29%" alt="ForgeCue Windows 11 DesktopAcrylic Tray Flyout" />
</p>
<p align="center">
  <img src="assets/screenshot-windows-dark.png" width="96%" alt="ForgeCue Windows 11 Fluent 2 Dark Mode" />
</p>

### Linux GNOME (GTK 4 + Libadwaita) & KDE Plasma 6 (Qt 6 + Kirigami 6 + Breeze)
<p align="center">
  <img src="assets/screenshot-gnome-light.png" width="48%" alt="ForgeCue GNOME Libadwaita Light Mode" />
  <img src="assets/screenshot-gnome-dark.png" width="48%" alt="ForgeCue GNOME Libadwaita Dark Mode" />
</p>
<p align="center">
  <img src="assets/screenshot-kde-light.png" width="48%" alt="ForgeCue KDE Plasma 6 Breeze Light Mode" />
  <img src="assets/screenshot-kde-dark.png" width="48%" alt="ForgeCue KDE Plasma 6 Breeze Dark Mode" />
</p>

*Every screenshot above is captured from real running native clients driven end-to-end by the shared Rust Core (`forgecue`, `forgecue-ffi`, and `forgecue-cabi`).*

## Features

- **15 Built-in Notification Sources + Open Custom Adapters** — Full feature parity with upstream [Gitify](https://github.com/gitify-app/gitify) v8.4.0 (see [docs/FEATURE_PARITY.md](docs/FEATURE_PARITY.md)) plus 11 additional developer notification sources and open third-party adapter extensibility:
  - **Git Forges & Code Review:** GitHub (Cloud, Data Residency `*.ghe.com`, GHES with GraphQL enrichment & SSO detection), GitLab (Cloud & Self-Managed), Gitea / Forgejo / Codeberg, Bitbucket Cloud, Bitbucket Data Center, Gitee, GitCode, Hugging Face Hub, and Gerrit (Attention Set).
  - **Issue Trackers, Observability & Community:** Linear, Sentry (local inbox dismiss + explicit remote Resolve), and Discourse.
  - **Push Relays & Standard Feeds:** Gotify, ntfy (public or authenticated topics), and Atom / RSS / JSON Feeds.
  - **Custom Third-Party Adapters:** Register any custom source via `ForgeKind::custom("slug")` + `ForgeAdapter` + `forgecue::adapter_kit` without modifying Core.
- **Secure Authentication & OS Keychains** — Personal Access Tokens, GitHub OAuth Device Flow (with confidential `device_code` isolated inside Rust), Custom OAuth Apps, native GitHub CLI (`gh`) integration, public unauthenticated feeds/topics, fail-closed OS credential vaults with per-directory namespace isolation (macOS Keychain, Windows Credential Manager, Linux pure-Rust `zbus` Secret Service), cross-origin redirect auth stripping, custom root CA / proxy support (`HttpClientConfig`), and strict `rustls-platform-verifier` TLS.
- **Reliable Synchronization & Offline Persistence** — Conditional `ETag` / `If-Modified-Since` (HTTP 304) requests, `X-Poll-Interval` and `Retry-After` respect, SQLite WAL storage with atomic transactional migrations (`PRAGMA quick_check` corruption recovery), local read/dismiss watermarks, persistent enrichment caching, per-account credential generation epochs, and mutation-epoch race protection.
- **Complete Filtering, Grouping, Search & Actions** — All 8 Gitify portable filter dimensions plus multi-source facets (`source:`, `urgency:`, `InboxCategory`), generalized grouping (`Repository`, `Date`, `Account`, `SourceCategory`, `Urgency`), optional canonical URL deduplication, per-account delivery policies, single/repo/all bulk Mark as Read / Mark as Done, explicit Resolve, thread Unsubscribe, and shareable link resolution.
- **Embeddable Public Rust SDK (`forgecue`) & Standalone CLI (`forgecue-cli`)** — Headless, multi-instance `Engine` with granular Cargo feature flags (`default-features = false` supported), zero extra consumer crate dependencies, typed Command + State Snapshot + Bounded Event & Progress Stream APIs, strict JSON Schema config validation, and safe non-sensitive Gitify config import.
- **Native macOS Client (`apps/macos/`)** — Pure Swift 6 / SwiftUI (`MenuBarExtra`, 3-column `Window`, and native `Settings` scene) with minimal AppKit/Carbon system bridges, macOS 26+ native Liquid Glass with automatic macOS 15 material fallback, **Sparkle 2** Ed25519-verified in-app auto-updates, `UserNotifications`, `SMAppService` Launch at Login, Carbon global hotkeys, `NWPathMonitor`, sleep/wake recovery, VoiceOver / Reduce Motion / Reduce Transparency / Increase Contrast support, and `en` / `zh-Hans` localization.
- **Native Windows 11 Client (`apps/windows/`)** — .NET 8 C# / WinUI 3 (Windows App SDK 1.8) + Fluent 2 (`x64` & `arm64`) over `forgecue-cabi`, featuring an Outlook-style dual-sheet layout on `MicaBackdrop`, unified Reading Document detail pane, 15 Fluent vector `PathIcon` provider glyphs, 4-card visual theme selector, `DesktopAcrylicBackdrop` system tray flyout, **Velopack** in-app auto-updates (Setup installs; automatically disabled for Scoop/Chocolatey/portable builds), native Windows Toast notifications, power/network recovery, and `en-US` / `zh-CN` localization.
- **Native Linux GNOME 48 Client (`apps/linux-gnome/`)** — Rust GTK 4.16+ (4.14+ API floor) + Libadwaita 1.7+ (`io.forgecue.Gnome`) linking directly to the public `forgecue` Rust SDK with zero FFI and `#![forbid(unsafe_code)]`; features an adaptive 3-pane split layout, hierarchical Accounts tree, editorial unboxed reader, 15 symbolic provider SVGs, 3-card visual style picker, **Velopack** auto-updates for AppImage builds (automatically defers to APT/DNF/AUR/Nix/Flatpak), native `GNotification` & sleep/wake recovery, and `en` / `zh-CN` localization.
- **Native Linux KDE Plasma 6 Client (`apps/linux-kde/`)** — C++20 + Qt 6.6 + QML + Kirigami 6 + Breeze (`org.forgecue.kde`) over `forgecue-cabi`; features a resizable `SplitView` workspace, unified `View` reader, Dolphin-style `StatusBar` with zebra-striped compact multi-select rows, 15 monochrome Breeze provider SVGs, Plasma 6 visual theme picker, **Velopack** auto-updates for AppImage builds (automatically defers to APT/DNF/AUR/Nix/Flatpak), `KStatusNotifierItem` tray + `KNotification` desktop alerts, and `en` / `zh-CN` localization.

## Supported Platforms

| Component | macOS (`arm64` / `x86_64`) | Windows 11 (`arm64` / `x64`) | Linux (`x86_64` / `aarch64`) |
| --- | --- | --- | --- |
| Rust Core & Public SDK (`forgecue`) | Verified (CI + Local) | Verified (CI `windows-latest` & `windows-11-arm`) | Verified (CI `ubuntu-latest`, `debian:trixie`, `fedora:44`) |
| Standalone CLI (`forgecue`) | Release (`aarch64`, `x86_64`) + Homebrew | Release (`x86_64`, `aarch64`) + Scoop / WinGet / Chocolatey | Release (`x86_64`, `aarch64`) + APT / DNF / Nix / Homebrew / AUR |
| Language Bindings | UniFFI 0.33 (`ForgeCueFFI.xcframework`, `0.6.0`) | C99 ABI (`forgecue_cabi.dll`, `0.6.0`) | Direct Rust SDK (GNOME) & C99 ABI `libforgecue_cabi.so` (KDE, `0.6.0`) |
| Native Desktop GUI | **macOS 15+ SwiftUI / Liquid Glass** (Universal `.dmg`, Homebrew Cask, Sparkle 2) | **WinUI 3 / Fluent 2** (Velopack `Setup.exe`, `Portable.zip`, Scoop, WinGet, Chocolatey) | **GNOME 48 & KDE Plasma 6** (Signed APT/DNF repos, `.deb`/`.rpm`, Velopack AppImage, Nix Flake, AUR, Flatpak, `.tar.gz`) |

## Architecture Overview

```text
                             Native Frontends
     ┌───────────────┬────────────────┬─────────────────┬────────────────┐
     │               │                │                 │                │
   macOS        Windows 11       Linux GNOME     Linux KDE Plasma 6
SwiftUI/Glass  WinUI 3/Fluent 2  GTK4/Libadwaita  Qt6/Kirigami6/Breeze
     │               │                │                 │
     ▼               ▼                │                 ▼
UniFFI (Swift)   C99 ABI (C#)         │           C99 ABI (C++20)
     └───────────────┴────────┬───────┴─────────────────┘
                              │
                   Public Rust SDK (`forgecue`) ◀── Standalone CLI (`forgecue-cli`)
                              │
                  ┌───────────┴───────────┐
                  │    ForgeCue Core      │  (StateStore, Sync Engine, Scheduler, SQLite WAL)
                  └───────────┬───────────┘
            ┌─────────────────┼─────────────────┐
      Source Adapters    Hardened HTTP     Platform Traits
    (15 Built-In+Custom) (rustls/ETag)     (Keychain/Clock/Net)
```

See [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) and [docs/adr/](docs/adr/) for detailed design records.

## Installation

All pre-built binaries, `SHA256SUMS.txt`, Cargo dependency SBOMs, and GitHub build provenance attestations are published on [GitHub Releases](https://github.com/KaranocaVe/forgecue/releases). Official signed APT/RPM repositories and the macOS Sparkle update feed are hosted at the [ForgeCue Distribution Hub](https://karanocave.github.io/forgecue/).

### macOS (`arm64` + `x86_64` Universal, macOS 15+)

```bash
# Homebrew Tap (Recommended)
brew tap karanocave/forgecue
brew install --cask forgecue   # Native macOS app (auto_updates true, Liquid Glass on macOS 26+)
brew install forgecue-cli      # Standalone CLI + shell completions (macOS & Linux)
```

- **Direct download:** `ForgeCue-<ver>-macos.dmg` on [GitHub Releases](https://github.com/KaranocaVe/forgecue/releases).
- **Auto-updates & signing:** Ships with **Sparkle `2.11.1`** checking `https://karanocave.github.io/forgecue/macos/appcast.xml` with Ed25519 signature verification. `ForgeCue.app` is currently ad-hoc signed (`codesign --sign -`) with fixed bundle ID `io.forgecue.app` (preserving Keychain and Sparkle identity for future Developer ID + notarized releases). If Gatekeeper warns on first launch, drag `ForgeCue.app` to `/Applications` and run `xattr -dr com.apple.quarantine /Applications/ForgeCue.app` (or right-click → Open).

### Windows 11 (`x64` & `arm64`, Self-Contained WinUI 3 / Fluent 2)

- **Self-updating installer (Recommended):** Download `ForgeCue-win-x64-Setup.exe` or `ForgeCue-win-arm64-Setup.exe` from [GitHub Releases](https://github.com/KaranocaVe/forgecue/releases). Uses **Velopack** (`win-x64` / `win-arm64` channels) for per-user installation and in-app updates (no separate .NET or Windows App SDK install required).
- **Scoop:**
  ```powershell
  scoop bucket add forgecue https://github.com/KaranocaVe/scoop-forgecue
  scoop install forgecue/forgecue      # Portable desktop app (Velopack self-update auto-disabled)
  scoop install forgecue/forgecue-cli  # Standalone CLI
  ```
- **WinGet:**
  ```powershell
  winget install KaranocaVe.ForgeCue
  winget install KaranocaVe.ForgeCue.CLI
  ```
  *(WinGet manifest PR to `microsoft/winget-pkgs` is submitted with the `v0.6.0` release and subject to Microsoft review.)*
- **Chocolatey:** Package sources (`packaging/chocolatey/`, `scripts/generate-chocolatey.py`) are packed and tested in CI. Publication to the Chocolatey Community Repository (`choco install forgecue` / `forgecue-cli`) requires maintainer `CHOCOLATEY_API_KEY`; packages can also be packed and installed locally via `choco pack`.
- **Portable archive & CLI:** `ForgeCue-win-{x64,arm64}-Portable.zip` (Velopack self-update automatically disabled) and `forgecue-v<ver>-{x86_64,aarch64}-pc-windows-msvc.zip` on GitHub Releases. *(Unsigned builds may prompt Windows SmartScreen — choose More info → Run anyway.)*

### Linux (GNOME 48, KDE Plasma 6, and Standalone CLI)

The official APT and RPM repositories are signed with ForgeCue's Ed25519 GPG key (`7C88 E682 2FC4 5B63 E2BF C2DC C08B E346 D70B 9BF4`, hosted at `https://karanocave.github.io/forgecue/forgecue-archive-keyring.asc`).

- **Debian 13 (Trixie+) & Ubuntu (24.04+ CLI, 25.04 / 26.04+ GUI) — Official Signed APT Repository:**
  ```bash
  curl -fsSL https://karanocave.github.io/forgecue/apt/forgecue.gpg | sudo tee /usr/share/keyrings/forgecue-archive-keyring.gpg >/dev/null
  curl -fsSL https://karanocave.github.io/forgecue/apt/forgecue.sources | sudo tee /etc/apt/sources.list.d/forgecue.sources >/dev/null
  sudo apt update
  sudo apt install forgecue-cli    # or forgecue-gnome / forgecue-kde
  ```
- **Fedora 44+ — Official Signed DNF / RPM Repository:**
  ```bash
  sudo curl -fsSL https://karanocave.github.io/forgecue/rpm/forgecue.repo -o /etc/yum.repos.d/forgecue.repo
  sudo dnf install forgecue-cli    # or forgecue-gnome / forgecue-kde
  ```
- **Self-Updating AppImages (Velopack, `x86_64`):** Download `ForgeCueGnome-linux-gnome-x64.AppImage` or `ForgeCueKde-linux-kde-x64.AppImage` from [GitHub Releases](https://github.com/KaranocaVe/forgecue/releases). AppImage builds self-update via GitHub Releases (`linux-gnome-x64` / `linux-kde-x64`); DEB, RPM, AUR, Nix, and Flatpak installations automatically defer updates to their package manager.
- **Nix Flake (`x86_64-linux`, `aarch64-linux`):**
  ```bash
  nix run github:KaranocaVe/forgecue#forgecue-cli
  nix run github:KaranocaVe/forgecue#forgecue-gnome
  nix run github:KaranocaVe/forgecue#forgecue-kde
  ```
  *(Also exports `overlays.default` and `devShells.{default,gnome,kde}`.)*
- **Homebrew (Linux CLI, `x86_64` / `arm64`):** `brew tap karanocave/forgecue && brew install forgecue-cli`.
- **Arch Linux (AUR):** `scripts/generate-aur.sh` generates `PKGBUILD` + `.SRCINFO` for `forgecue-cli-bin`, `forgecue-gnome-bin`, and `forgecue-kde-bin` (built and linted in Arch CI). Automated publishing to `aur.archlinux.org` requires maintainer `AUR_SSH_PRIVATE_KEY`; packages can also be built locally with `makepkg`.
- **Flatpak / Flathub:** Flathub-ready manifests (`packaging/flatpak/io.github.karanocave.ForgeCue.Gnome.yml`, `io.github.karanocave.ForgeCue.Kde.yml`) and offline Cargo source generation (`scripts/generate-flatpak-sources.sh`) are in-tree for local `flatpak-builder` builds; Flathub listing is pending maintainer PR submission and `.well-known/org.flathub.VerifiedApps.txt` verification.
- **Direct packages & portable archives:** Individual `.deb` / `.rpm` packages and portable `.tar.gz` archives (`forgecue-v<ver>-<triple>.tar.gz`, `forgecue-gnome-<ver>-linux-x86_64.tar.gz`, `forgecue-kde-<ver>-linux-x86_64.tar.gz`) are attached to every GitHub Release.

## Quick Start (Build from Source)

### Prerequisites

- **Rust Core, C ABI & CLI (any OS, no GUI SDK required):** Rust `1.89+` (install via [rustup](https://rustup.rs/)).
- **macOS Native App:** macOS `15.0+` and Xcode (`xcodebuild` + Swift 6 toolchain).
- **Windows 11 Native App:** Windows 11 SDK (`10.0.26100.0`) and .NET 8 SDK.
- **Linux GNOME 48 Native App:** GTK 4.16+ (4.14+ API floor) and Libadwaita 1.7+ development headers.
- **Linux KDE Plasma 6 Native App:** Qt 6.6+, CMake 3.24+, Ninja, Extra CMake Modules, KDE Frameworks 6 (`Kirigami`, `KirigamiAddons`, `StatusNotifierItem`, `Notifications`, `ColorScheme`, `IconThemes`, `I18n`, `CoreAddons`, `Config`, `WindowSystem`), and Breeze (`qqc2-desktop-style`).
- **Optional task runner:** [`just`](https://github.com/casey/just).

### Build & Run the CLI

```bash
# Build the standalone CLI (depends only on the public `forgecue` SDK)
cargo build --release -p forgecue-cli

# Inspect status or validate portable configuration
./target/release/forgecue status --json
./target/release/forgecue --config-schema
./target/release/forgecue --config-check

# Add an account (prompts securely for a token without echoing, or use --token-stdin / --github-cli)
./target/release/forgecue accounts add --forge github --hostname github.com
./target/release/forgecue notifications refresh
./target/release/forgecue notifications list --unread-only
```

### Build the Native Desktop Apps from Source

**macOS (SwiftUI / Liquid Glass):**
```bash
# Build Rust FFI XCFramework, Swift app, and local ad-hoc signed dist/ForgeCue.app
./scripts/build-macos.sh

# Build a Universal Binary (Apple Silicon + Intel) and DMG
FORGECUE_UNIVERSAL=1 FORGECUE_CREATE_DMG=1 ./scripts/build-macos.sh

open dist/ForgeCue.app
```

**Windows 11 (WinUI 3 / Fluent 2 — substitute `x86_64-pc-windows-msvc` / `x64` / `win-x64` for x64):**
```powershell
cargo build --release -p forgecue-cabi --target aarch64-pc-windows-msvc
New-Item -ItemType Directory -Force apps/windows/native/win-arm64 | Out-Null
Copy-Item target/aarch64-pc-windows-msvc/release/forgecue_cabi.dll apps/windows/native/win-arm64/

dotnet publish apps/windows/ForgeCue.App/ForgeCue.App.csproj -c Release -p:Platform=ARM64 -r win-arm64 `
  -p:SelfContained=true -p:WindowsAppSDKSelfContained=true -o dist/ForgeCue-win-arm64
```

**Linux GNOME 48 (GTK 4 / Libadwaita):**
```bash
cargo build --manifest-path apps/linux-gnome/Cargo.toml --release
./apps/linux-gnome/target/release/forgecue-gnome
```

**Linux KDE Plasma 6 (Qt 6 / Kirigami 6 / Breeze):**
```bash
cargo build --release -p forgecue-cabi
cmake -S apps/linux-kde -B build-kde -G Ninja -DCMAKE_BUILD_TYPE=Release \
  -DFORGECUE_CABI_LIB_DIR="$PWD/target/release" \
  -DFORGECUE_CABI_INCLUDE_DIR="$PWD/crates/forgecue-cabi/include"
cmake --build build-kde
./build-kde/bin/forgecue-kde
```

See [docs/BUILD_AND_RELEASE.md](docs/BUILD_AND_RELEASE.md) for full packaging, test, and signing details.

## Public Rust SDK Example

Embed ForgeCue Core directly in a CLI, TUI, daemon, or native frontend:

```rust
use forgecue::{Engine, EngineConfig, NotificationQuery};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let engine = Engine::builder()
        .config(EngineConfig::ephemeral())
        .build()?;

    engine.start().await?;

    let snapshot = engine.snapshot();
    println!(
        "Accounts: {}, Unread: {}",
        snapshot.accounts.len(),
        snapshot.unread_count
    );

    let notifications = engine.notifications().query(&NotificationQuery::default());
    println!("Visible notifications: {}", notifications.len());

    engine.shutdown().await?;
    Ok(())
}
```

See runnable examples in [`crates/forgecue/examples/`](crates/forgecue/examples/) and API docs in [docs/CORE_API.md](docs/CORE_API.md).

## Measured Performance

Actual measurements collected on the same Apple Silicon machine (Apple M5, 32 GiB RAM, macOS 27.3, `rustc 1.99.1`, thin LTO + stripped release build) comparing **ForgeCue `0.1.0`** directly against installed **Gitify `v8.4.0` (`arm64`, Electron)** — full methodology, process breakdown, and caveats in [docs/BENCHMARKS.md](docs/BENCHMARKS.md):

| Metric | Gitify `v8.4.0` (Electron, `arm64`) | ForgeCue `0.1.0` (Native) | Delta |
| --- | ---: | ---: | --- |
| App bundle on disk (`arm64`) | 266.2 MB | **15.6 MB** (Universal: 31.7 MB) | **17.0× smaller** |
| Running process count | 5 processes | **1 process** | **5× fewer** |
| Idle physical memory (`footprint -p`) | 203.0 MB | **22.0 MB** | **9.2× lower** |
| Idle RSS (`ps -o rss`) | 275.8 MB | **63.5 MB** | **4.3× lower** |
| Idle CPU (`t = 3s`, `t = 6s`) | 0.0% | **0.0%** | Equivalent |
| CLI warm startup (`forgecue status --json`) | N/A | **7.84 ms** median | — |
| Filter + search over **5,000 notifications** | — | **633.9 µs** (Criterion) | — |
| SQLite WAL load **500 notifications** | — | **643.6 µs** (Criterion) | — |

## How ForgeCue Differs

| Aspect | ForgeCue | Electron-Based Clients (e.g., Gitify) |
| --- | --- | --- |
| Core Architecture | Headless embeddable Rust SDK + SQLite WAL | TypeScript/React coupled to Electron renderer |
| Desktop UI | Native SwiftUI / Liquid Glass (macOS), WinUI 3 / Fluent 2 (Windows 11), GTK 4 / Libadwaita (GNOME), Qt 6 / Kirigami 6 / Breeze (KDE Plasma 6) | Embedded Chromium web view |
| Process Footprint | Single native process (22 MB physical footprint on macOS) | Multi-process Chromium (Main + Renderer + GPU) |
| Caching & Network | Conditional `ETag`/304 + persisted SQLite enrichment cache | In-memory cache cleared on restart |
| Secret Storage | Native OS keychains (fail-closed) | Electron `safeStorage` ciphertext in `localStorage` |
| CLI & Third-Party SDK | First-class Rust SDK & standalone CLI | GUI-only |

## Roadmap

- **Current (`0.6.x`)**: Cross-platform Rust Core with 15 built-in notification sources + open custom `ForgeAdapter` support, Public Rust SDK with modular Cargo feature flags, standalone CLI across 6 targets, UniFFI Swift bindings & panic-free C99 ABI (`0.6.0`), all four first-party native desktop clients (**macOS SwiftUI / Liquid Glass**, **Windows 11 WinUI 3 / Fluent 2**, **Linux GNOME 48 GTK 4 / Libadwaita**, **Linux KDE Plasma 6 Qt 6 / Kirigami 6 / Breeze**), Gitify v8.4.0 feature parity, built-in auto-updates (**Sparkle 2** on macOS, **Velopack** on Windows and Linux AppImages), and full multi-channel distribution (Homebrew Tap, signed Ed25519 APT & RPM repositories on GitHub Pages, Nix Flake, Scoop, WinGet, Chocolatey, AUR, and Flatpak packaging).
- **Planned**: Developer ID signing + Apple notarization for macOS, Authenticode signing for Windows, completion of external registry listings (WinGet, Flathub, AUR, Chocolatey, crates.io), additional source adapters (e.g., Azure DevOps, SourceHut), and deeper OS integrations (Spotlight / Jump Lists / GNOME Search / KRunner).
- **Potential**: Native iOS & Android apps, terminal UI (TUI), optional headless sync daemon, third-party ecosystem integrations.

See [docs/ROADMAP.md](docs/ROADMAP.md) for details.

## Documentation

- [Architecture Overview](docs/ARCHITECTURE.md) & [ADRs](docs/adr/)
- [Gitify Feature Parity Matrix](docs/FEATURE_PARITY.md)
- [Public Rust SDK API](docs/CORE_API.md) · [Lifecycle](docs/CORE_LIFECYCLE.md) · [State & Events](docs/STATE_AND_EVENTS.md)
- [Data Model](docs/DATA_MODEL.md) · [Persistence](docs/PERSISTENCE.md) · [Authentication](docs/AUTHENTICATION.md) · [Security Model](docs/SECURITY_MODEL.md)
- [FFI Architecture](docs/FFI.md) · [Platform Abstraction](docs/PLATFORM_ABSTRACTION.md)
- [Adding a Forge Adapter](docs/ADDING_A_FORGE.md) · [Adding a Native Frontend](docs/ADDING_A_FRONTEND.md)
- [macOS Development](docs/MACOS_DEVELOPMENT.md) · [Build & Release](docs/BUILD_AND_RELEASE.md) · [Test Plan](docs/TEST_PLAN.md) · [Benchmarks](docs/BENCHMARKS.md)

## Contributing

Contributions are welcome — especially new forge adapters, platform frontends, and Core reliability tests. Read [CONTRIBUTING.md](CONTRIBUTING.md) and [AGENTS.md](AGENTS.md) to get started.

## License & Attribution

ForgeCue is licensed under the [MIT License](LICENSE).

ForgeCue's feature parity research and behavioral specification draw inspiration from **[Gitify](https://github.com/gitify-app/gitify)** (MIT License, Copyright © 2015–2024 Emmanouil Konstantinidis). ForgeCue is an independent, clean-room Rust, Swift, C#, and C++/QML project and is **not** affiliated with or endorsed by the official Gitify project. See [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) for full upstream attributions and notices.
