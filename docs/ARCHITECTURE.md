# ForgeCue Architecture

ForgeCue follows a **Shared Core, Native Frontends** architecture. All Git forge notification domain logic, synchronization, caching, filtering, persistence, authentication, and error handling live in a headless, cross-platform Rust Core exposed through a stable public Rust SDK (`forgecue`). Every operating system frontend consumes this Core in-process without duplicating business logic.

## System Topology

```text
                                 Native Frontends
     ┌──────────────────┬──────────────────┬──────────────────┬──────────────────┐
     │                  │                  │                  │                  │
   macOS           Windows 11         Linux GNOME       Linux KDE Plasma 6
SwiftUI/AppKit   WinUI 3/Fluent 2   GTK 4/Libadwaita   Qt 6/Kirigami 6/Breeze
     │                  │                  │                  │
     ▼                  ▼                  │                  ▼
forgecue-ffi       forgecue-cabi           │            forgecue-cabi
(UniFFI 0.33)      (C99 ABI 0.7.0)         │            (C99 ABI 0.7.0)
     │                  │                  │                  │
     └────────┬─────────┴──────────────────┼──────────────────┘
              ▼                            │
       forgecue-bridge                     │
   (Shared DTO / Runtime /                 │
    Query / Delivery 0.7.0)                │
              │                            │
              └─────────────┬──────────────┘
                            ▼
                  Public Core SDK API
                      (`forgecue`)  ◀── Standalone CLI (`forgecue-cli`)
                            │
                 ┌──────────┴──────────┐
                 │    ForgeCue Core    │
                 │   (`forgecue-core`) │
                 └──────────┬──────────┘
                            │
         ┌──────────────────┼──────────────────┐
         │                  │                  │
   Forge Adapters       Platform          Domain Models
(forgecue-adapters) (forgecue-platform) (forgecue-models) ◀── Automation (`xtask`)
         │                  │
         ▼                  ▼
    Forge APIs       OS Keychain / Dirs
```

## Workspace & Frontend Boundaries

All Rust crates — including the Linux GNOME native frontend (`apps/linux-gnome`) and internal workspace automation (`crates/xtask`) — live in a single unified root Cargo workspace (`Cargo.toml` / `Cargo.lock`), inheriting `[workspace.package]`, `[workspace.lints]`, and `[profile.release]`.

| Crate / App | Visibility | Responsibility |
| --- | --- | --- |
| `forgecue` | **Public SDK** | Minimal, documented facade (`#![forbid(unsafe_code)]`, decomposed into `api/`, `builder.rs`, `config.rs`, `engine.rs`) exposing `Engine`, `EngineBuilder`, `AccountsApi`, `NotificationsApi`, `ConfigApi`, `EventsApi`, `CapabilitiesApi`, and stable models/errors. Never leaks `rusqlite` or `reqwest`. |
| `forgecue-cli` | **Public Binary** | Standalone CLI client (`forgecue`) depending strictly on the public `forgecue` SDK. |
| `forgecue-bridge` | Internal (`publish = false`) | Shared DTO, projection, query, helper, delivery-planning, and Tokio runtime/observer bridge (`#![forbid(unsafe_code)]`, `#![deny(clippy::panic)]`, canonical `BRIDGE_CONTRACT_VERSION = "0.7.0"`). Depends strictly on `forgecue` — never on `forgecue-core` or `forgecue-adapters`. |
| `forgecue-ffi` | **Swift FFI Adapter** | Thin UniFFI 0.33 adapter crate depending strictly on `forgecue` + `forgecue-bridge` (zero `forgecue-adapters` dependency); packaged as `ForgeCueFFI.xcframework` for macOS SwiftPM/Xcode (`0.7.0`). |
| `forgecue-cabi` | **C99 ABI Adapter** | Panic-free C99 ABI (`cdylib`/`staticlib`, `include/forgecue_cabi.h`, 75 exported symbols, contract `0.7.0`) depending strictly on `forgecue` + `forgecue-bridge` (zero `forgecue-adapters` dependency), powering Windows C# (`[LibraryImport]`) and Linux KDE C++20 (`CoreBridge`). See [ADR-0011](adr/0011-c-abi-for-windows-and-kde.md) and [ADR-0013](adr/0013-bridge-unification-and-xtask.md). |
| `forgecue-core` | Internal | Stateful `Engine`, SQLite WAL persistence & migrations, configuration file service, sync scheduler, copy-on-write `StateStore`, and event bus. |
| `forgecue-adapters` | Internal | Shared HTTP transport (TLS strict, redirect auth stripping, SSRF guard, ETag/Last-Modified, Retry-After) + `ForgeAdapter` trait, `adapter_kit`, and 15 built-in source adapters (`git-forges`, `trackers`, `push-relays`, `feed`). |
| `forgecue-platform` | Internal | Cross-platform traits (`CredentialStore`, `AppPaths`, `Clock`, `UrlOpener`, `NetworkMonitor`) + OS Keychain/Credential Manager/Linux `secret-service` 6 and testable mocks. |
| `forgecue-models` | Internal (re-exported via SDK) | Pure, zero-IO domain models, errors, config schema, filtering, searching, sorting, grouping, CLDR plural rules, shortcut validation, and burst notification delivery planning. |
| `xtask` | Internal (`publish = false`) | Workspace automation binary (`crates/xtask`, `#![forbid(unsafe_code)]`) invoked via `just` for repository governance (`check-repo`), 12-language localization parity (`check-l10n`), WinGet/Scoop/AUR/Sparkle appcast generation, release notes composition, and Release Please PR syncing. See [ADR-0013](adr/0013-bridge-unification-and-xtask.md). |
| `apps/macos/` | **Native Frontend** | Pure Swift 6 / SwiftUI + minimal AppKit/Carbon menu bar & 3-column inbox app (macOS 15+, Liquid Glass on macOS 26+). |
| `apps/windows/` | **Native Frontend** | .NET 8 C# + WinUI 3 (`Microsoft.WindowsAppSDK` `2.7.2`) + Fluent 2 (`MicaBackdrop`, `DesktopAcrylicBackdrop` tray flyout, CommunityToolkit `8.3.x` `SettingsCard`) for `win-arm64` & `win-x64`. |
| `apps/linux-gnome/` | **Native Frontend** | Rust GTK 4.14 + Libadwaita 1.7 (`io.forgecue.Gnome`, member of the unified root Cargo workspace) linking directly against `forgecue` with zero FFI and `#![forbid(unsafe_code)]`. |
| `apps/linux-kde/` | **Native Frontend** | C++20 + Qt 6.6 + QML + Kirigami 6 + Kirigami Addons + Breeze (`org.forgecue.kde`) consuming `forgecue-cabi` via `CoreBridge` and reactive `QAbstractListModel`s. |

## Strict Layering Invariants

1. **Zero GUI coupling in Core:** Removing `apps/` and `bindings/` (and dropping `apps/linux-gnome` from `workspace.members`) does not affect building, testing, or running `forgecue` or `forgecue-cli`; `default-members` already excludes `apps/linux-gnome` so `cargo test` works on hosts without GTK 4.
2. **No business logic in bindings or GUIs:** `forgecue-bridge` centralizes shared DTOs, projections, query validation, helpers, and runtime/observer plumbing; `forgecue-ffi` and `forgecue-cabi` perform wire translation only; each native frontend owns presentation, OS integrations, and localization only.
3. **One-way dependencies:** `models <- platform <- adapters <- core <- forgecue <- {cli, linux-gnome, bridge <- {ffi, cabi}}`, and `models <- xtask`.
4. **No locks held across `.await`:** All state transitions mutate short-lived guarded state and release locks before performing I/O or awaiting channels.
5. **Structured concurrency:** Every background task is owned by a `JoinSet` bound to the engine's root `CancellationToken`; `engine.shutdown().await` joins all tasks cleanly.

## Related Documents

- [Core API Reference](CORE_API.md)
- [Core Lifecycle](CORE_LIFECYCLE.md)
- [State and Events](STATE_AND_EVENTS.md)
- [Data Model](DATA_MODEL.md)
- [Persistence](PERSISTENCE.md)
- [Authentication](AUTHENTICATION.md)
- [Security Model](SECURITY_MODEL.md)
- [FFI Architecture](FFI.md)
- [Platform Abstraction](PLATFORM_ABSTRACTION.md)
- [Architecture Decision Records](adr/)
