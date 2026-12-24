# Adding a New Native Frontend

ForgeCue is designed so Windows (WinUI 3), Linux (GTK 4 / Qt), iOS, Android, or TUI clients can attach to the exact same Rust Core without modifying Core business logic.

## Integration Options

1. **Rust frontends (CLI / TUI / GTK-rs):** Depend directly on the `forgecue` public SDK crate (`Engine::builder()...`).
2. **Swift / Kotlin / C# frontends:** Consume `forgecue-ffi` via UniFFI (`uniffi-bindgen generate --language <swift|kotlin>` or `uniffi-bindgen-cs` for WinUI 3 / C#).
3. **C / C++ frontends (Qt / GTK C):** Add a thin `extern "C"` wrapper crate depending solely on `forgecue`.

## Frontend Responsibilities Contract

A native frontend MUST own:
- **Presentation & Accessibility:** Native window/tray chrome, theming, high contrast, reduced motion, screen reader labels, keyboard navigation.
- **Localization:** Map Core's structured `ErrorKind`, `NotificationReason`, `SubjectType`, `SubjectState`, and `InboxStatus` into localized UI strings.
- **OS Lifecycle Signals:** Forward sleep/wake (`notify_system_sleep`, `notify_system_wake`), network availability (`notify_network_change`), and window focus (`notify_window_focused`) to Core.
- **Desktop Alerts & Sound:** Observe `StateEvent::NewNotificationsArrived` (publish native OS alerts + sound per `config.platform`) and `StateEvent::NotificationsCleared` (dismiss read OS alerts).

A native frontend MUST NOT:
- Re-implement notification filtering, search qualifier parsing, sorting, grouping, deduplication, retry/backoff, or Git forge API calls.
- Poll Core in a timer loop — subscribe via `subscribe_with_snapshot()` / `FfiEngine.subscribe(...)` and re-fetch `snapshot()` only on `ResyncRequired` or structural updates.
- Block the UI main thread awaiting FFI calls.

## Reference Implementation

Study `bindings/swift/` and `apps/macos/` for a complete native SwiftUI + AppKit integration over `ForgeCueFFI.xcframework`.
