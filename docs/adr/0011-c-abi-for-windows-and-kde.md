# ADR-0011: Panic-Free C99 ABI (`forgecue-cabi`) for Windows (WinUI 3) and Linux KDE (Qt 6 / Kirigami)

- **Status:** Accepted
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

Introduce a thin, dedicated workspace crate **`crates/forgecue-cabi`** (`cdylib` + `staticlib` + `rlib`) with a hand-maintained, versioned C99 header (`crates/forgecue-cabi/include/forgecue_cabi.h`) to power both the Windows C# (`[LibraryImport]`) and Linux KDE C++20 (`CoreBridge`) frontends. Keep `crates/forgecue-ffi` (UniFFI 0.33) exclusively for macOS Swift bindings, and consume `forgecue` directly in Rust for GNOME.

### Contract & Safety Guarantees

1. **Public SDK boundary:** `forgecue-cabi` drives all business operations exclusively through the public `forgecue` SDK crate — zero duplicated business logic. The sole exception is an ephemeral-only (`inMemoryStorage && inMemoryCredentials`), numeric-loopback-only (`http://127.0.0.1:<port>/` or `http://[::1]:<port>/`) `githubApiBaseOverride` startup field wired via `EngineBuilder::with_adapter_factory` to `forgecue_adapters::GitHubAdapter::with_base_url_override` so non-Rust frontends can run full real-engine GitHub GraphQL enrichment tests and visual QA harnesses without mocking core logic.
2. **Zero panics across FFI:** `#![deny(clippy::panic)]` and `std::panic::catch_unwind` guard every `#[unsafe(no_mangle)] pub extern "C"` entry point. Null pointers return structured JSON errors instead of UB.
3. **Self-contained async runtime:** Each `ForgeCueEngine` handle owns a bounded 2-thread Tokio runtime, cleanly shut down on `forgecue_engine_free`, avoiding global runtime races on DLL unload.
4. **Leak-free ownership:**
   - Synchronous calls return `ForgeCueJsonResult` (`ok`, `data`, `error`), released via `forgecue_json_result_free`.
   - Asynchronous calls invoke a C function pointer `(user_data, ok, data_json, error_json)` with **borrowed** UTF-8 JSON strings valid for the callback duration — callers copy into managed `string`/`QString` and can never leak async buffers.
   - Subscriptions accept `on_event`, `on_progress`, `on_resync`, and a mandatory-safe `on_drop(user_data)` finalizer executed once after all observer tasks drain, eliminating dangling pointers and GC handle leaks on teardown.
5. **Confidentiality:** OAuth Device Flow `device_code` stays encapsulated inside an opaque `ForgeCueDeviceFlowSession*` handle and never crosses the C ABI.
6. **JSON DTO schema (`camelCase`, contract `0.6.0`):** Exact semantic parity with `forgecue-ffi` (`0.6.0`), plus `add_account_public` for unauthenticated sources (Atom/RSS/JSON feeds, public ntfy topics).

## Consequences

- One single C99 ABI binary (`forgecue_cabi.dll` / `libforgecue_cabi.so`) serves Windows (`x64` & `ARM64`), KDE Plasma 6 (`x86_64` & `aarch64`), and any future C/C++/C#/Python/Zig frontend without third-party bindgen version lag.
- JSON serialization adds negligible microsecond overhead compared to network I/O and keeps ABI stability resilient to additive DTO fields.
- C# (`ForgeCue.Core`) and C++20 (`CoreBridge`) remain small, auditable, zero-logic adapter layers tested directly against the compiled `forgecue_cabi` library.
