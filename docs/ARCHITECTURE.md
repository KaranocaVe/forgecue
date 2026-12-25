# ForgeCue Architecture

ForgeCue follows a **Shared Core, Native Frontends** architecture. All Git forge notification domain logic, synchronization, caching, filtering, persistence, authentication, and error handling live in a headless, cross-platform Rust Core exposed through a stable public Rust SDK (`forgecue`). Native desktop and mobile frontends consume this Core in-process via thin language bindings.

## System Topology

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
                  Language Bindings
                   (forgecue-ffi)
                           │
                 Public Core SDK API
                     (forgecue)
                           │
                ┌─────────────────────┐
                │    ForgeCue Core    │
                │   (forgecue-core)   │
                └─────────────────────┘
                           │
        ┌──────────────────┼──────────────────┐
        │                  │                  │
  Forge Adapters       Platform          Domain Models
(forgecue-adapters) (forgecue-platform) (forgecue-models)
        │                  │
        ▼                  ▼
   Forge APIs       OS Keychain / Dirs
```

## Workspace Crate Boundaries

| Crate | Visibility | Responsibility |
| --- | --- | --- |
| `forgecue` | **Public SDK** | Minimal, documented facade exposing `Engine`, `EngineBuilder`, `AccountsApi`, `NotificationsApi`, `ConfigApi`, `EventsApi`, `CapabilitiesApi`, and stable models/errors. Never leaks `rusqlite` or `reqwest`. |
| `forgecue-cli` | **Public Binary** | Standalone CLI client (`forgecue`) depending strictly on the public `forgecue` SDK. |
| `forgecue-ffi` | **FFI Adapter** | Thin UniFFI 0.33 adapter crate depending strictly on `forgecue`; packaged as `ForgeCueFFI.xcframework` for SwiftPM/Xcode. |
| `forgecue-core` | Internal | Stateful `Engine`, SQLite WAL persistence & migrations, configuration file service, sync scheduler, state owner, and event bus. |
| `forgecue-adapters` | Internal | Shared HTTP transport (TLS strict, redirect auth stripping, SSRF guard, ETag/Last-Modified, Retry-After) + `ForgeAdapter` trait, `adapter_kit`, and 15 built-in source adapters (`git-forges`, `trackers`, `push-relays`, `feed`). |
| `forgecue-platform` | Internal | Cross-platform traits (`CredentialStore`, `AppPaths`, `Clock`, `UrlOpener`, `NetworkMonitor`) + OS Keychain/Credential Manager/Secret Service and testable mocks. |
| `forgecue-models` | Internal (re-exported via SDK) | Pure, zero-IO domain models, errors, config schema, filtering, searching, sorting, and grouping. |

## Strict Layering Invariants

1. **Zero GUI coupling in Core:** Removing `apps/macos/` and `bindings/swift/` does not affect building, testing, or running `forgecue` or `forgecue-cli`.
2. **No business logic in FFI or Swift:** `forgecue-ffi` performs type translation only; `apps/macos/` owns presentation, macOS system integrations, and localization only.
3. **One-way dependencies:** `models <- platform <- adapters <- core <- forgecue <- {cli, ffi}`.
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
