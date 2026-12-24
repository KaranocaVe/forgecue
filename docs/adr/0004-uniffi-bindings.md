# ADR-0004: UniFFI for Rust-to-Swift Bindings

- **Status:** Accepted
- **Date:** 2026-12-24

## Context

We need deterministic, maintainable, type-safe bindings between Rust async Core APIs and Swift 6 (`async/await`, `Sendable`, ARC) without manually maintaining fragile `extern "C"` boilerplate, while keeping doors open for future Kotlin/C#/C ABI frontends.

## Decision

Use **UniFFI 0.33** with proc-macro scaffolding (`#[uniffi::export(async_runtime = "tokio")]`, `#[uniffi::export(with_foreign)]`) packaged as a static library inside `ForgeCueFFI.xcframework` consumed by SwiftPM and Xcode, with an in-workspace `uniffi-bindgen` binary for deterministic code generation.

## Rationale

- First-class async/await bridging between Tokio futures and Swift concurrency.
- Foreign callback interfaces allow Rust background tasks to push state deltas/events without Swift polling.
- Clean structured error enums, automatic ARC <-> `Arc` reference counting, and zero manually written `unsafe` C shims in our codebase.
- Keeping `forgecue-ffi` as a thin adapter crate depending only on the public `forgecue` SDK ensures UniFFI constraints never pollute internal domain models.

## Consequences

- `forgecue-ffi` translates between SDK types and compact FFI DTOs rather than exposing raw internal types.
- `uniffi` carries an MPL-2.0 license, which is compatible with MIT and explicitly permitted in `deny.toml`.
- Binary FFI ABI compatibility is versioned explicitly and not guaranteed across minor `0.x` releases.
