# ADR-0011: Panic-Free C99 ABI (`forgecue-cabi`) for Windows (WinUI 3) and Linux KDE (Qt 6 / Kirigami)

- **Status:** Accepted (Updated 2026-12-29; see also [ADR-0013](0013-bridge-unification-and-xtask.md))
- **Date:** 2026-12-25

## Context

ForgeCue follows the **Shared Core, Native Frontends** architecture. After shipping the macOS native frontend using Swift + UniFFI 0.33 (`crates/forgecue-ffi`, see ADR-0004), we are adding three first-party desktop frontends:

1. **Linux GNOME (`apps/linux-gnome/`)** — Rust (`gtk4-rs` + `libadwaita-rs`), which links directly against the public `forgecue` Rust SDK crate in-process with zero FFI boundary and `#![forbid(unsafe_code)]`.
2. **Windows 11 (`apps/windows/`)** — .NET 8 C# + WinUI 3 (Windows App SDK), requiring in-process calls into Rust Core for both `win-x64` and `win-arm64`.
3. **Linux KDE Plasma 6 (`apps/linux-kde/`)** — C++20 + Qt 6 + QML + Kirigami 6, requiring in-process calls into Rust Core and reactive bridging into `QAbstractListModel`.

We evaluated reusing third-party UniFFI generators (`uniffi-bindgen-cs` and `uniffi-bindgen-cpp`) and `cxx-qt`:

- `NordSecurity/uniffi-bindgen-cs` currently tracks UniFFI 0.32 (`UNIFFI_CONTRACT_VERSION = 30`), whereas ForgeCue depends on UniFFI 0.33 (`contract = 33`, `uniffi-bindgen-cs` PR #198 still unmerged). Downgrading `forgecue-ffi` would break Swift 6 concurrency fixes in UniFFI 0.33.
- `NordSecurity/uniffi-bindgen-cpp` does not support `async fn` exports, which make up the majority of ForgeCue's network and lifecycle API.
- `cxx-qt` couples CMake and Cargo builds tightly while still requiring manual Tokio-to-Qt event-loop bridging and C++ wrappers for KDE Frameworks (`KF6::StatusNotifierItem`, `KF6::Notifications`, `KF6::ColorScheme`).

## Decision

Introduce a thin, dedicated workspace crate **`crates/forgecue-cabi`** (`cdylib` + `staticlib` + `rlib`) with a hand-maintained, versioned C99 header (`crates/forgecue-cabi/include/forgecue_cabi.h`, **75 exported symbols**) delegating to the shared **`crates/forgecue-bridge`** crate ([ADR-0013](0013-bridge-unification-and-xtask.md)) to power both the Windows C# (`[LibraryImport]`) and Linux KDE C++20 (`CoreBridge`) frontends. Keep `crates/forgecue-ffi` (UniFFI 0.33, also delegating to `forgecue-bridge`) exclusively for macOS Swift bindings, and consume `forgecue` directly in Rust for GNOME.

### Contract & Safety Guarantees

1. **Strict public SDK boundary (zero `forgecue-adapters` dependency):** `forgecue-cabi` depends strictly on `forgecue` + `forgecue-bridge` — zero direct dependency on `forgecue-core` or `forgecue-adapters` and zero duplicated business logic. The ephemeral-only (`inMemoryStorage && inMemoryCredentials`), numeric-loopback-only (`http://127.0.0.1:<port>/` or `http://[::1]:<port>/`) `githubApiBaseOverride` startup field now flows cleanly through the public `EngineBuilder::with_github_api_base_override` API (removing the earlier `forgecue-adapters` exception completely), allowing non-Rust frontends to run full real-engine GitHub GraphQL enrichment tests and visual QA harnesses without mocking core logic.
2. **Zero panics across FFI:** `#![deny(clippy::panic)]` and `std::panic::catch_unwind` guard every `#[unsafe(no_mangle)] pub extern "C"` entry point. Null pointers and invalid UTF-8 return structured JSON errors instead of UB.
3. **Self-contained async runtime:** Each `ForgeCueEngine` handle owns a bounded 2-thread Tokio runtime stored outside the task-shared `Arc<BridgeEngineInner>`, cleanly shut down on `forgecue_engine_free`, avoiding global runtime races on DLL unload.
4. **Leak-free ownership:**
   - Synchronous calls return `ForgeCueJsonResult` (`ok`, `data`, `error`), released via `forgecue_json_result_free`.
   - Asynchronous calls invoke a C function pointer `(user_data, ok, data_json, error_json)` with **borrowed** UTF-8 JSON strings valid for the callback duration — callers copy into managed `string`/`QString` and can never leak async buffers.
   - Subscriptions accept `on_event`, `on_progress`, `on_resync`, and a mandatory-safe `on_drop(user_data)` finalizer executed once after all observer tasks drain, eliminating dangling pointers and GC handle leaks on teardown.
5. **Confidentiality:** OAuth Device Flow `device_code` stays encapsulated inside an opaque `ForgeCueDeviceFlowSession*` handle and never crosses the C ABI.
6. **JSON DTO schema (`camelCase`, contract `0.7.0`, 75 symbols):** Exact 100% semantic parity with `forgecue-ffi` (`0.7.0`), verified mechanically by `crates/forgecue-cabi/tests/full_surface.rs` (all 75 symbols) and `crates/forgecue-ffi/tests/full_surface_and_parity.rs` (side-by-side FFI ↔ C-ABI parity), including `add_account_public`, RFC 7396 `patch_config_json`, `is_destructive_done`/`is_safe_for_auto_done`, `display_container_name`/`display_actor_label`, `plural_category`, `validate_shortcut`, and `plan_notification_delivery`.

## Consequences

- One single C99 ABI binary (`forgecue_cabi.dll` / `libforgecue_cabi.so`) serves Windows (`x64` & `ARM64`), KDE Plasma 6 (`x86_64` & `aarch64`), and any future C/C++/C#/Python/Zig frontend without third-party bindgen version lag.
- JSON serialization adds negligible microsecond overhead compared to network I/O and keeps ABI stability resilient to additive DTO fields.
- C# (`ForgeCue.Core`) and C++20 (`CoreBridge`) remain small, auditable, zero-logic adapter layers tested directly against the compiled `forgecue_cabi` library.
