# FFI Architecture (`forgecue-bridge`, `forgecue-ffi`, `forgecue-cabi`, & Direct Rust SDK)

ForgeCue embeds the Rust Core directly inside every native desktop frontend without local HTTP/WebSocket servers or background daemons, choosing the cleanest integration mechanism for each host language while unifying shared DTOs, runtime/observer plumbing, and helpers inside `crates/forgecue-bridge` (see [ADR-0004](adr/0004-uniffi-bindings.md), [ADR-0011](adr/0011-c-abi-for-windows-and-kde.md), and [ADR-0013](adr/0013-bridge-unification-and-xtask.md)):

| Frontend | Binding Layer | Transport / Ownership |
| --- | --- | --- |
| **macOS (Swift 6)** | `crates/forgecue-ffi` → `crates/forgecue-bridge` + `bindings/swift` | UniFFI 0.33 static `ForgeCueFFI.xcframework` (`0.7.0`, `Arc` ↔ ARC, `async/await`) |
| **Windows 11 (.NET 8 C#)** | `crates/forgecue-cabi` → `crates/forgecue-bridge` (`forgecue_cabi.dll`) | C99 ABI (`0.7.0`), `[LibraryImport]`, `[UnmanagedCallersOnly]`, `System.Text.Json` |
| **Linux KDE Plasma 6 (C++20 / Qt 6.6)** | `crates/forgecue-cabi` → `crates/forgecue-bridge` (`libforgecue_cabi.so`) | C99 ABI (`0.7.0`), `include/forgecue_cabi.h`, `CoreBridge` + `Qt::QueuedConnection` |
| **Linux GNOME 48 (Rust GTK 4.14 / Libadwaita 1.7)** | Direct `forgecue` crate | Zero FFI, `#![forbid(unsafe_code)]`, 2-thread Tokio runtime ↔ GLib main-loop bridge |

## Shared Bridge Core (`crates/forgecue-bridge`, Contract `0.7.0`)

`crates/forgecue-bridge` (`publish = false`, `#![forbid(unsafe_code)]`, `#![deny(clippy::panic)]`) is the single shared engine/DTO/helper layer powering both `forgecue-ffi` and `forgecue-cabi`:

- **Single canonical contract version:** `BRIDGE_CONTRACT_VERSION = "0.7.0"` (with compile-time byte-equality check against `BRIDGE_CONTRACT_VERSION_CSTR`), verified against `crates/forgecue-cabi/include/forgecue_cabi.h` by `just check-repo`.
- **Shared DTOs & pre-computed presentation helpers:** `BridgeNotification` carries Core-computed `display_container_name` and `display_actor_label` (eliminating duplicate host/loopback stripping and actor formatting across Swift, C#, and C++), and `BridgeProviderDescriptor` / `BridgeCapabilities` expose `is_destructive_done` and `is_safe_for_auto_done` so every client gates destructive remote deletions uniformly.
- **RFC 7396 configuration patching:** `patch_config_json` applies JSON Merge Patch semantics atomically against the active config (eliminating read-modify-write races and duplicated partial-update boilerplate in native Settings UIs).
- **Public-source enrollment:** `add_account_public` enrolls unauthenticated `CredentialRequirement::Optional` sources (public Atom/RSS/JSON feeds, public ntfy topics) identically across both bindings.
- **Pure cross-platform helpers:**
  - `plural_category(language_code, count)` — Core CLDR cardinal plural evaluation (`"one"`, `"few"`, `"many"`, `"other"`, including Slavic rules for Russian & Polish), powering Windows `.resw`, macOS, and GNOME.
  - `parse_and_normalize_shortcut` (`ffi_validate_shortcut` / `forgecue_validate_shortcut`) — canonical global hotkey parsing and validation.
  - `plan_notification_delivery` (`ffi_plan_notification_delivery` / `forgecue_plan_notification_delivery`) — Core `BurstNotificationPlanner` coalescing and withdrawal planning.
  - `supported_languages` / `resolve_language` — canonical 12-language metadata and BCP-47/POSIX locale matching.

## Shared Design Principles

1. **Strict SDK-only dependency (zero `forgecue-adapters` dependency):** Both `forgecue-ffi` and `forgecue-cabi` (`publish = false`) depend strictly on `forgecue` + `forgecue-bridge` — never on `forgecue-core`, `forgecue-adapters`, or SQLite internals. Even the ephemeral numeric-loopback `githubApiBaseOverride` test hook now flows cleanly through the public `EngineBuilder::with_github_api_base_override` API.
2. **Thin wire translation only:** All filtering, sorting, grouping, synchronization, retry, capability, shortcut validation, CLDR pluralization, delivery planning, and mutation semantics live in Rust Core and `forgecue-bridge`.
3. **Zero panics across FFI:** `#![deny(clippy::panic)]` is enforced across `forgecue-bridge`, `forgecue-ffi`, and `forgecue-cabi`. Every `forgecue-cabi` `#[unsafe(no_mangle)] pub extern "C"` entry point is additionally wrapped in `std::panic::catch_unwind`, rejects NULL pointers and invalid UTF-8 with structured `invalid_input` JSON errors, and documents every `unsafe` block (`#![deny(clippy::undocumented_unsafe_blocks)]`).
4. **Confidential secrets never cross FFI:** Both `FfiDeviceFlowSession` and `ForgeCueDeviceFlowSession` keep the confidential OAuth `device_code` strictly inside Rust memory. Hostnames carrying query tokens are isolated in `CredentialStore` and redacted via `redact_hostname_for_display`.
5. **Non-blocking async & ordered push events:** Foreign observer callbacks execute on Tokio's blocking pool in strict FIFO order per subscription so slow UI handlers never starve async I/O workers or deadlock shutdown.

## C99 ABI (`crates/forgecue-cabi`, Contract `0.7.0`)

- **Header:** [`crates/forgecue-cabi/include/forgecue_cabi.h`](../crates/forgecue-cabi/include/forgecue_cabi.h) (**75 exported symbols** covering 100% of `forgecue-ffi` `0.7.0`, including `forgecue_engine_add_account_public`, `forgecue_engine_patch_config_json`, `forgecue_engine_patch_config_json_async`, `forgecue_plural_category`, `forgecue_validate_shortcut`, and `forgecue_plan_notification_delivery`).
- **Private runtime lifecycle:** Each `ForgeCueEngine*` owns a bounded 2-thread Tokio runtime stored outside the task-shared `Arc<BridgeEngineInner>`, eliminating runtime-drop-in-worker panics and DLL unload races.
- **Leak-free memory model:**
  - Synchronous JSON results (`ForgeCueJsonResult`) transfer owned `char*` buffers freed via `forgecue_json_result_free`.
  - Asynchronous callbacks (`ForgeCueAsyncCallback`) receive **borrowed** `const char*` pointers valid for the callback duration so managed callers (`Marshal.PtrToStringUTF8` / `QString::fromUtf8`) can never leak async buffers.
  - Event subscriptions accept `on_event`, `on_progress`, `on_resync`, and `on_drop(user_data)`, which runs strictly once after all in-flight observer callbacks drain (allowing deterministic `GCHandle.Free()` in C# and `std::shared_ptr` cleanup in C++20).
- **Runtime library staging:** Windows 11 self-contained bundles co-locate `forgecue_cabi.dll` alongside `ForgeCue.exe`; Linux KDE Plasma 6 release tarballs bundle `lib/libforgecue_cabi.so` resolved via `$ORIGIN/../lib` `RUNPATH` (verified with `readelf -d` and `ldd` in release CI).

## UniFFI (`crates/forgecue-ffi`, Contract `0.7.0`)

- Generated deterministically via `just swift-bindings` (`just/macos.just`), producing `bindings/swift/Sources/ForgeCueFFI/Generated/forgecue_ffi.swift` and `bindings/swift/Frameworks/ForgeCueFFI.xcframework` consumed by `bindings/swift/Package.swift` without `unsafeFlags`.
- `FfiEngine`, `FfiSubscription`, `FfiCancelToken`, and `FfiDeviceFlowSession` bridge Rust `Arc<T>` cleanly to Swift ARC, exposing full `0.7.0` parity (`add_account_public`, `patch_config_json`, `ffi_plural_category`, `ffi_validate_shortcut`, `ffi_plan_notification_delivery`, `display_container_name`, `display_actor_label`, `is_destructive_done`, `is_safe_for_auto_done`).

## Cross-Layer Verification & Compatibility Policy

- **Full-surface & parity tests:** `crates/forgecue-cabi/tests/full_surface.rs` exercises all 75/75 exported C-ABI symbols across both happy and NULL/invalid-JSON paths; `crates/forgecue-ffi/tests/full_surface_and_parity.rs` drives `FfiEngine` and `forgecue-cabi` side-by-side against identical loopback fixtures and asserts identical `BRIDGE_CONTRACT_VERSION`, provider metadata, notification projections, helper outputs, and error semantics.
- **Independent contract versioning:** Both `ffi_contract_version()` and `forgecue_cabi_contract_version()` read `forgecue_bridge::BRIDGE_CONTRACT_VERSION` (currently `0.7.0`) and are versioned independently of Rust SDK source SemVer.
- During `0.x`, native frontend binaries and bindings must match the compiled Core library produced from the same commit.
