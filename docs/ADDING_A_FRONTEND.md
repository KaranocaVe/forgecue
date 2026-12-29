# Adding a New Native Frontend

ForgeCue is designed around **Shared Core, Native Frontends**. First-party desktop clients already ship for **macOS** (SwiftUI / Liquid Glass), **Windows 11** (WinUI 3 / Fluent 2), **Linux GNOME 48** (GTK 4.14 / Libadwaita 1.7), and **Linux KDE Plasma 6** (Qt 6.6 / Kirigami 6 / Breeze). Additional native frontends — such as iOS, Android, Terminal UI (TUI), or alternative desktop shells — attach to the exact same Rust Core without modifying Core business logic.

## Integration Options

1. **Rust frontends (CLI / TUI / GTK-rs):** Depend directly on the public `forgecue` Rust SDK crate (`Engine::builder()...`) with zero FFI boundary (see `apps/linux-gnome/` and `crates/forgecue-cli/`).
2. **Swift / Kotlin frontends (macOS / iOS / Android):** Consume `crates/forgecue-ffi` via UniFFI 0.33 (backed by `forgecue-bridge`, contract `0.7.0`; see `bindings/swift/` and `apps/macos/`).
3. **C# / C++ / C / Zig / Python frontends:** Consume the existing panic-free C99 ABI in `crates/forgecue-cabi` (`include/forgecue_cabi.h`, 75 exported symbols, contract `0.7.0`, backed by `forgecue-bridge`; see [ADR-0011](adr/0011-c-abi-for-windows-and-kde.md) and [ADR-0013](adr/0013-bridge-unification-and-xtask.md)) without writing a new Rust wrapper crate.

## Frontend Responsibilities Contract

A native frontend MUST own:
- **Presentation & Accessibility:** Native window/tray chrome, theming, high contrast, reduced motion, screen reader labels, keyboard navigation.
- **Localization:** Map Core's structured `ErrorKind`, `NotificationReason`, `SubjectType`, `SubjectState`, `Urgency`, `DoneSemantics`, and `InboxStatus` into localized UI strings.
- **OS Lifecycle Signals:** Forward sleep/wake (`notify_system_sleep`, `notify_system_wake`), network availability (`notify_network_change`), and window focus (`notify_window_focused`) to Core.
- **Desktop Alerts & Sound:** Observe `StateEvent::NewNotificationsArrived` (publish native OS alerts + sound per `config.platform` and account `delivery_policy`) and `StateEvent::NotificationsCleared` (dismiss read OS alerts).
- **Capability & Destructive Guardrails:** Gate action buttons on `ProviderDescriptor` / `AccountCapabilities` and `DoneSemantics`, confirming explicitly before destructive remote deletions (e.g., Gotify `DeleteRemote`).

A native frontend MUST NOT:
- Re-implement notification filtering, search qualifier parsing, sorting, grouping, deduplication, retry/backoff, or source API calls.
- Poll Core in a timer loop — subscribe via `subscribe_with_snapshot()` / `FfiEngine.subscribe(...)` / `forgecue_engine_subscribe(...)` and re-fetch `snapshot()` only on `ResyncRequired` or structural updates.
- Block the UI main thread awaiting FFI or C ABI calls.

## First-Party Reference Implementations

- **macOS (`apps/macos/` + `bindings/swift/`):** Swift 6 + SwiftUI over `ForgeCueFFI.xcframework` (UniFFI 0.33).
- **Windows 11 (`apps/windows/`):** .NET 8 C# + WinUI 3 over `forgecue_cabi.dll` (`[LibraryImport]` + `[UnmanagedCallersOnly]` in `ForgeCue.Core`).
- **Linux GNOME 48 (`apps/linux-gnome/`):** Rust GTK 4.14 + Libadwaita 1.7 directly over the `forgecue` crate (`#![forbid(unsafe_code)]`).
- **Linux KDE Plasma 6 (`apps/linux-kde/`):** C++20 + Qt 6.6 + QML + Kirigami 6 over `libforgecue_cabi.so` (`CoreBridge` + `QAbstractListModel`s).
