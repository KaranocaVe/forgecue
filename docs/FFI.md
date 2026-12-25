# FFI Architecture (`forgecue-ffi` & `bindings/swift`)

ForgeCue embeds the Rust Core directly inside native frontends via **UniFFI 0.33**, eliminating local HTTP/WebSocket servers and background daemons while keeping `forgecue-ffi` as a strictly thin translation layer.

## Design Principles

1. **SDK-only dependency:** `forgecue-ffi` (`publish = false`) depends solely on the public `forgecue` crate (plus `uniffi`, `tokio`, `serde`, `serde_json`, `thiserror`, `tracing`) — never on `forgecue-core`, `forgecue-adapters`, `tokio-util`, `chrono`, `url`, or SQLite internals.
2. **Thin translation only:** All filtering, sorting, grouping, synchronization, retry, and mutation semantics live in Rust Core. FFI converts domain values into compact UniFFI records/enums.
3. **Zero panics across FFI:** `#![deny(clippy::panic)]` is enforced at crate level. Errors are translated into the structured `FfiError` enum; JSON encoders are fallible; production code forbids `unwrap()` and unguarded indexing.
4. **Confidential secrets never cross FFI:** `FfiDeviceFlowSession` is an opaque `#[derive(uniffi::Object)]` handle whose confidential `device_code` stays strictly inside Rust memory (only `hostname()`, `client_id()`, `user_code()`, `verification_uri()`, `interval_secs()`, and `expires_at_iso()` are readable from foreign code). Account hostnames carrying query tokens are redacted via `redact_hostname_for_display`.
5. **Non-blocking async bridge:** Exported async methods use `#[uniffi::export(async_runtime = "tokio")]`, bridging Tokio futures onto Swift `async`/`await` without ever blocking Swift's `@MainActor`. Foreign Swift observer callbacks are dispatched via `tokio::task::spawn_blocking` so slow UI observers can never starve Tokio runtime workers.
6. **Explicit cooperative cancellation:** Long-running operations accept an `FfiCancelToken` wrapping `forgecue::CancellationToken`.
7. **Push events & strict Core-side queries:** Swift registers an `FfiEventObserver` foreign callback interface driven by `EventSubscription` and `ProgressSubscription` (backpressure and lag trigger `on_resync_required(latest_revision)`, and shutdown terminates both loops cleanly). All filtering, category, reason, forge, source category, urgency, repository, deduplication, grouping, and search queries execute inside Rust Core via `FfiQueryParams` (strictly validating enum/slug values and returning `FfiError::InvalidInput` on unknown values rather than silently widening queries), returning typed `FfiNotification`, `FfiNotificationGroup`, `FfiContainerSummary`, and `FfiFacetCounts` (including `accounts` counts) records with `updated_at_epoch_ms` timestamps.
8. **Deterministic generation and XCFramework packaging:** `./scripts/generate-swift-bindings.sh` builds `libforgecue_ffi.a`, runs the in-workspace `uniffi-bindgen` binary, and packages `bindings/swift/Frameworks/ForgeCueFFI.xcframework` consumed by `bindings/swift/Package.swift` without `unsafeFlags`.

## Ownership & Memory Management

- Rust objects exported via `#[derive(uniffi::Object)]` (`FfiEngine`, `FfiSubscription`, `FfiCancelToken`, `FfiDeviceFlowSession`) are reference-counted (`Arc<T>`).
- Swift wrapper classes hold an opaque pointer managed by ARC and release the Rust `Arc` in `deinit`.
- Subscriptions (`FfiSubscription`) cancel their background listener task on `unsubscribe()` **and** in `Drop`, preventing leaked tasks or retain cycles if the Swift holder is deallocated.
- `FfiEngine` triggers non-blocking `request_shutdown()` in `Drop` as a safety net alongside explicit `await engine.shutdown()`, ensuring background tasks terminate even if a caller forgets to await shutdown.
- `Engine::shutdown()` cancels the root `CancellationToken` and joins all background tasks before returning.

## Compatibility Policy

- Binary FFI ABI compatibility is versioned independently via `ffi_contract_version()` (currently `0.6.0`).
- `FfiEngine::list_providers()` exposes self-describing `FfiProviderDescriptor` records (category, `read_state_ownership`, `done_semantics`, `supports_remote_resolve`, `credential_requirement`, default/placeholder hostnames, and capability flags) so native frontends drive enrollment forms, destructive-action guardrails, and menus directly from Core without hardcoding provider lists.
- `FfiAccount` exposes `method_slug` alongside display labels for clean frontend localization, `FfiStateSnapshot` exposes `per_account_unread`, and `FfiEngine` exposes `set_account_delivery_policy` + `reset_account_delivery_policy`.
- Generalized Core aggregation and safety primitives (`query_groups`, `container_summaries`, `resolve_notifications`, and `set_account_delivery_policy` / `reset_account_delivery_policy`) keep every native frontend free of duplicated grouping, badge counting, or delivery-policy business logic.
- `FfiAccountWebUrls` uses optional URL fields so non-Git sources cleanly omit inapplicable views.
- During `0.x`, regenerated Swift bindings must always match the compiled `ForgeCueFFI.xcframework` produced from the same commit.

## Extending to Other Languages

Because `forgecue-ffi` uses standard UniFFI proc-macros, future frontends can generate bindings for Kotlin (Android/JVM) or C# (`uniffi-bindgen-cs` for Windows WinUI 3), or add a minimal `extern "C"` facade if needed, without altering Core.
