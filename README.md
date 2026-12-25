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
- **Native macOS Client (`apps/macos/`)** — Pure Swift 6 / SwiftUI (`MenuBarExtra`, 3-column `Window`, and native `Settings` scene) with minimal AppKit/Carbon system bridges, macOS 26+ native Liquid Glass with automatic macOS 15 material fallback, `UserNotifications`, `SMAppService` Launch at Login, Carbon global hotkeys, `NWPathMonitor`, sleep/wake recovery, VoiceOver / Reduce Motion / Reduce Transparency / Increase Contrast support, and `en` / `zh-Hans` localization.

## Supported Platforms

| Component | macOS (`arm64` / `x86_64`) | Windows 11 (`arm64` / `x64`) | Linux (`x86_64` / `aarch64`) |
| --- | --- | --- | --- |
| Rust Core & Public SDK (`forgecue`) | Verified (CI + Local) | Verified (CI `windows-latest` & `windows-11-arm`) | Verified (CI `ubuntu-latest` + `fedora:42`) |
| Standalone CLI (`forgecue`) | Verified (CI + Local) | Verified (CI) | Verified (CI) |
| Language Bindings | UniFFI 0.33 (`ForgeCueFFI.xcframework`) | C99 ABI (`forgecue_cabi.dll`, `0.6.0`) | Direct Rust SDK (GNOME) & C99 ABI `libforgecue_cabi.so` (KDE) |
| Native Desktop GUI | **macOS 15+ SwiftUI / Liquid Glass (Verified)** | **WinUI 3 / Fluent 2 (Verified CI + ARM64 VM)** | **GNOME GTK 4 / Libadwaita & KDE Plasma 6 Kirigami 6 (Verified CI + Docker)** |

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

## Quick Start

### Install via Homebrew (Recommended)

```bash
brew tap karanocave/forgecue

# Native macOS App (Universal arm64 + x86_64, macOS 15+, Liquid Glass on macOS 26+)
brew install --cask forgecue

# Standalone CLI + shell completions (macOS & Linux)
brew install forgecue-cli
```

*(Because `ForgeCue.app` is currently ad-hoc signed, if macOS Gatekeeper warns on first launch, run `xattr -dr com.apple.quarantine /Applications/ForgeCue.app` or right-click → Open.)*

### Prerequisites (Build from Source)

- **Rust Core & CLI (any OS, no Xcode required):** Rust `1.89+` (install via [rustup](https://rustup.rs/)).
- **macOS Native App:** macOS `15.0+` and Xcode (`xcodebuild` + Swift 6 toolchain).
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

### Build the Native macOS App

```bash
# Build Rust FFI XCFramework, Swift app, and local ad-hoc signed dist/ForgeCue.app
./scripts/build-macos.sh

# Build a Universal Binary (Apple Silicon + Intel) and DMG
FORGECUE_UNIVERSAL=1 FORGECUE_CREATE_DMG=1 ./scripts/build-macos.sh

# Launch the menu bar app
open dist/ForgeCue.app
```

*(Pre-built ad-hoc signed macOS Universal DMGs and multi-platform CLI archives are published on [GitHub Releases](https://github.com/KaranocaVe/forgecue/releases). If macOS Gatekeeper warns on an ad-hoc signed build, run `xattr -dr com.apple.quarantine /Applications/ForgeCue.app` or right-click → Open.)*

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
| Desktop UI | Native SwiftUI (macOS 26+ Liquid Glass) | Embedded Chromium web view |
| Process Footprint | Single native process (22 MB physical footprint) | Multi-process Chromium (Main + Renderer + GPU) |
| Caching & Network | Conditional `ETag`/304 + persisted SQLite enrichment cache | In-memory cache cleared on restart |
| Secret Storage | Native OS keychains (fail-closed) | Electron `safeStorage` ciphertext in `localStorage` |
| CLI & Third-Party SDK | First-class Rust SDK & standalone CLI | GUI-only |

## Roadmap

- **Current (`0.4.x`)**: Cross-platform Rust Core with 15 built-in notification sources + open custom `ForgeAdapter` support, Public Rust SDK with modular Cargo feature flags, standalone CLI, UniFFI Swift bindings (`0.6.0`), pure SwiftUI macOS 15+/26+ Liquid Glass menu bar & 3-column inbox app, Homebrew tap (`karanocave/forgecue`), Gitify v8.4.0 feature parity, open-source engineering infrastructure.
- **Planned**: Native Windows GUI (WinUI 3), native Linux GUI (GTK / Qt), additional forge adapters (e.g., Azure DevOps, SourceHut), signed/notarized releases + Homebrew/crates.io distribution, Sparkle 2 auto-update feed.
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

ForgeCue's feature parity research and behavioral specification draw inspiration from **[Gitify](https://github.com/gitify-app/gitify)** (MIT License, Copyright © 2015–2024 Emmanouil Konstantinidis). ForgeCue is an independent, clean-room Rust and Swift project and is **not** affiliated with or endorsed by the official Gitify project. See [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) for full upstream attributions and notices.
