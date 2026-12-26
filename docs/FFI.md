# FFI Architecture (`forgecue-ffi`, `forgecue-cabi`, & Direct Rust SDK)

ForgeCue embeds the Rust Core directly inside every native desktop frontend without local HTTP/WebSocket servers or background daemons, choosing the cleanest integration mechanism for each host language (see [ADR-0004](adr/0004-uniffi-bindings.md) and [ADR-0011](adr/0011-c-abi-for-windows-and-kde.md)):

| Frontend | Binding Layer | Transport / Ownership |
| --- | --- | --- |
| **macOS (Swift 6)** | `crates/forgecue-ffi` + `bindings/swift` | UniFFI 0.33 static `ForgeCueFFI.xcframework` (`Arc` ↔ ARC, `async/await`) |
| **Windows 11 (.NET 8 C#)** | `crates/forgecue-cabi` (`forgecue_cabi.dll`) | C99 ABI (`0.6.0`), `[LibraryImport]`, `[UnmanagedCallersOnly]`, `System.Text.Json` |
| **Linux KDE Plasma 6 (C++20 / Qt 6.6)** | `crates/forgecue-cabi` (`libforgecue_cabi.so`) | C99 ABI (`0.6.0`), `include/forgecue_cabi.h`, `CoreBridge` + `Qt::QueuedConnection` |
| **Linux GNOME 48 (Rust GTK 4.14 / Libadwaita 1.7)** | Direct `forgecue` crate | Zero FFI, `#![forbid(unsafe_code)]`, 2-thread Tokio runtime ↔ GLib main-loop bridge |

## Shared Design Principles

1. **SDK-only dependency:** Both `forgecue-ffi` and `forgecue-cabi` (`publish = false`) depend strictly on the public `forgecue` crate — never on `forgecue-core`, `forgecue-adapters`, or SQLite internals.
2. **Thin translation only:** All filtering, sorting, grouping, synchronization, retry, capability, and mutation semantics live in Rust Core.
3. **Zero panics across FFI:** `#![deny(clippy::panic)]` is enforced across both FFI crates. Every `forgecue-cabi` `#[unsafe(no_mangle)] pub extern "C"` entry point is additionally wrapped in `std::panic::catch_unwind`, rejects NULL pointers with structured `invalid_input` JSON errors, and documents every `unsafe` block (`#![deny(clippy::undocumented_unsafe_blocks)]`).
4. **Confidential secrets never cross FFI:** Both `FfiDeviceFlowSession` and `ForgeCueDeviceFlowSession` keep the confidential OAuth `device_code` strictly inside Rust memory. Hostnames carrying query tokens are redacted via `redact_hostname_for_display`.
5. **Non-blocking async & ordered push events:** Foreign observer callbacks execute on Tokio's blocking pool in strict FIFO order per subscription so slow UI handlers never starve async I/O workers or deadlock shutdown.

## C99 ABI (`crates/forgecue-cabi`, Contract `0.6.0`)

- **Header:** [`crates/forgecue-cabi/include/forgecue_cabi.h`](../crates/forgecue-cabi/include/forgecue_cabi.h) (64 exported symbols covering 100% of `forgecue-ffi` `0.6.0` plus `forgecue_engine_add_account_public`).
- **Private runtime lifecycle:** Each `ForgeCueEngine*` owns a bounded 2-thread Tokio runtime stored outside the task-shared `Arc<EngineInner>`, eliminating runtime-drop-in-worker panics and DLL unload races.
- **Leak-free memory model:**
  - Synchronous JSON results (`ForgeCueJsonResult`) transfer owned `char*` buffers freed via `forgecue_json_result_free`.
  - Asynchronous callbacks (`ForgeCueAsyncCallback`) receive **borrowed** `const char*` pointers valid for the callback duration so managed callers (`Marshal.PtrToStringUTF8` / `QString::fromUtf8`) can never leak async buffers.
  - Event subscriptions accept `on_event`, `on_progress`, `on_resync`, and `on_drop(user_data)`, which runs strictly once after all in-flight observer callbacks drain (allowing deterministic `GCHandle.Free()` in C# and `std::shared_ptr` cleanup in C++20).

- **Runtime library staging:** Windows 11 self-contained bundles co-locate `forgecue_cabi.dll` alongside `ForgeCue.exe`; Linux KDE Plasma 6 release tarballs bundle `lib/libforgecue_cabi.so` resolved via `$ORIGIN/../lib` `RUNPATH` (verified with `readelf -d` and `ldd` in release CI).

## UniFFI (`crates/forgecue-ffi`, Contract `0.6.0`)

- Generated deterministically via `just swift-bindings` (`just/macos.just`), producing `bindings/swift/Sources/ForgeCueFFI/Generated/forgecue_ffi.swift` and `bindings/swift/Frameworks/ForgeCueFFI.xcframework` consumed by `bindings/swift/Package.swift` without `unsafeFlags`.
- `FfiEngine`, `FfiSubscription`, `FfiCancelToken`, and `FfiDeviceFlowSession` bridge Rust `Arc<T>` cleanly to Swift ARC.

## Compatibility Policy

- Both `ffi_contract_version()` and `forgecue_cabi_contract_version()` are currently `0.6.0` and versioned independently of Rust SDK source SemVer.
- During `0.x`, native frontend binaries and bindings must match the compiled Core library produced from the same commit.
