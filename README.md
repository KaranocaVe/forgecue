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
  <a href="https://github.com/KaranocaVe/forgecue/actions/workflows/security.yml"><img src="https://github.com/KaranocaVe/forgecue/actions/workflows/security.yml/badge.svg" alt="Security Audit" /></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/License-MIT-blue.svg" alt="License: MIT" /></a>
  <img src="https://img.shields.io/badge/Rust-1.89%2B%20(Edition%202024)-orange.svg" alt="Rust 1.89+" />
  <img src="https://img.shields.io/badge/macOS-15%2B%20(Liquid%20Glass%20on%2026%2B)-black.svg" alt="macOS 15+" />
</p>

<p align="center">
  <strong>English</strong> · <a href="README.zh-CN.md">简体中文</a>
</p>

---

**ForgeCue** is an open-source Git forge notification client and embeddable Rust SDK built around one architectural principle:

> **Shared Core, Native Frontends.**

Instead of bundling Chromium and Node.js inside Electron, ForgeCue implements all forge integrations, synchronization, caching, filtering, security, and state management once in a headless, cross-platform **Rust Core** (`forgecue`), and connects truly native operating-system frontends in-process over a thin UniFFI boundary.

## Screenshots (Native macOS App)

<p align="center">
  <img src="assets/screenshot-macos-window.png" width="96%" alt="ForgeCue macOS 27 Native 3-Column Inbox Window (Dark Mode)" />
</p>
<p align="center">
  <img src="assets/screenshot-macos-inbox.png" width="38%" alt="ForgeCue macOS Native Menu Bar Inbox" />
  <img src="assets/screenshot-macos-settings.png" width="54%" alt="ForgeCue macOS Native Settings" />
</p>

*Captured live from the running macOS 27 pure SwiftUI `ForgeCue.app` (`MainInboxView`, `MenuBarInboxView`, and `SettingsWindowView`) driven end-to-end by `ForgeCueFFI` and Rust Core.*

## Features

- **Multi-Forge & Self-Hosted Coverage** — Full feature parity with upstream [Gitify](https://github.com/gitify-app/gitify) v8.4.0 (see [docs/FEATURE_PARITY.md](docs/FEATURE_PARITY.md)):
  - **GitHub Cloud** (`github.com`), **GitHub Enterprise Cloud Data Residency** (`*.ghe.com`), and **GitHub Enterprise Server** (semver capability gating, GraphQL merged enrichment with adaptive 50→25 batch splitting, all 12 subject handlers, SSO header detection).
  - **GitLab Cloud & Self-Managed** (To-Dos API, 11 action mappings, token scope inspection, uniform HTTP error classification).
  - **Gitea, Forgejo & Codeberg** (flexible origin parser, Forgejo detection, direct `html_url`/`state` enrichment, bounded pagination).
  - **Bitbucket Cloud** (Atlassian GraphQL API, cursor pagination, native batch `MarkAsRead`, SSRF origin guards).
- **Secure Authentication & OS Keychains** — Personal Access Tokens, GitHub OAuth Device Flow & Custom OAuth Apps, native GitHub CLI (`gh`) integration, fail-closed OS credential vaults (macOS Keychain, Windows Credential Manager, Linux pure-Rust `zbus` Secret Service), cross-origin redirect auth stripping, and strict `rustls-platform-verifier` TLS.
- **Reliable Synchronization & Offline Persistence** — Conditional `ETag` / `If-Modified-Since` (HTTP 304) requests, `X-Poll-Interval` and `Retry-After` respect, SQLite WAL storage with versioned schema migrations (`PRAGMA quick_check` corruption recovery), persistent enrichment caching, per-account credential generation epochs, and mutation-epoch race protection.
- **Complete Filtering, Search & Actions** — All 8 Gitify portable filter dimensions (`org:`, `repo:`, `title:`, `author:`, `commenter:` include/exclude tokens, bot/user types, 14 subject types, 16 reasons, states, issue statuses, review request types) plus free-text search, repository/date grouping, single/repo/account/all bulk Mark as Read / Mark as Done / Unsubscribe, and shareable link resolution.
- **Embeddable Public Rust SDK (`forgecue`) & Standalone CLI (`forgecue-cli`)** — Headless, multi-instance `Engine` with typed Command + State Snapshot + Bounded Event Stream API, strict JSON Schema config validation, and safe non-sensitive Gitify config import.
- **Native macOS Client (`apps/macos/`)** — Pure Swift 6 / SwiftUI (`MenuBarExtra`, 3-column `Window`, and native `Settings` scene) with minimal AppKit/Carbon system bridges, macOS 26+ native Liquid Glass with automatic macOS 15 material fallback, `UserNotifications`, `SMAppService` Launch at Login, Carbon global hotkeys, `NWPathMonitor`, sleep/wake recovery, VoiceOver / Reduce Motion / Reduce Transparency / Increase Contrast support, and `en` / `zh-Hans` localization.

## Supported Platforms

| Component | macOS (`arm64` / `x86_64`) | Linux (`x86_64` / `aarch64`) | Windows (`x86_64`) |
| --- | --- | --- | --- |
| Rust Core & Public SDK (`forgecue`) | Verified (CI + Local) | Verified (CI + Docker) | Verified (CI `windows-latest` MSVC) |
| Standalone CLI (`forgecue`) | Verified (CI + Local) | Verified (CI + Docker) | Verified (CI `windows-latest` MSVC) |
| Swift Bindings (`ForgeCueFFI.xcframework`) | Verified (Universal `arm64+x86_64`) | N/A | N/A |
| Native Desktop GUI | **macOS 15+ (Verified in CI + Local)** | Planned (GTK / Qt) | Planned (WinUI 3) |

## Architecture Overview

```text
                        Native Frontends
             ┌─────────────┬─────────────┐
             │             │             │
          macOS         Windows        Linux
       SwiftUI/AppKit    WinUI 3      GTK / Qt
         CURRENT         FUTURE        FUTURE
             │             │             │
             └─────────────┼─────────────┘
                           │
                  UniFFI Thin Bindings
                           │
                 Public Rust SDK (`forgecue`) ◀── Standalone CLI (`forgecue-cli`)
                           │
               ┌───────────┴───────────┐
               │    ForgeCue Core      │  (StateStore, Sync Engine, Scheduler, SQLite WAL)
               └───────────┬───────────┘
         ┌─────────────────┼─────────────────┐
   Forge Adapters     Hardened HTTP     Platform Traits
 (GitHub/GL/GT/BB)   (rustls/ETag)     (Keychain/Clock/Net)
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

*(Pre-built ad-hoc signed macOS Universal DMGs and multi-platform CLI archives are published on [GitHub Releases](https://github.com/KaranocaVe/forgecue/releases). If macOS Gatekeeper warns on an ad-hoc signed build, run `xattr -cr /Applications/ForgeCue.app` or right-click → Open.)*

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

- **Current (`0.3.x`)**: Cross-platform Rust Core, Public Rust SDK, standalone CLI, UniFFI Swift bindings (`0.2.0`), pure SwiftUI macOS 15+/26+ Liquid Glass menu bar & 3-column inbox app, Homebrew tap (`karanocave/forgecue`), Gitify v8.4.0 feature parity, open-source engineering infrastructure.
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
