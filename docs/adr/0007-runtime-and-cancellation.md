# ADR-0007: Tokio Runtime Management and Structured Cancellation

- **Status:** Accepted
- **Date:** 2026-12-24

## Context

ForgeCue Core is consumed by:
- Async Rust applications & CLI (which already own a Tokio runtime), and
- Foreign native frontends like Swift via UniFFI (which do not own a Rust runtime).

Multiple independent `Engine` instances must also coexist cleanly (especially in automated tests), with deterministic shutdown and zero leaked tasks.

## Decision

1. **Core SDK (`forgecue`) is runtime-agnostic within Tokio:** `Engine` expects to run inside a Tokio runtime (supplied by caller in Rust, or managed by UniFFI's `async_runtime = "tokio"` in `forgecue-ffi`). It never relies on global static mutable engine state.
2. **Structured concurrency:** Every background task (periodic sync scheduler, periodic account metadata refresher, recovery timer) is spawned into an owned `tokio::task::JoinSet` gated by a root `CancellationToken`.
3. **Explicit cancellation:** Public async operations accept optional `CancellationToken` (or derive child tokens from the engine's root shutdown token). `engine.shutdown().await` cancels all child tokens, rejects new task creation, awaits task termination within bounded timeout, and flushes persistence cleanly.

## Consequences

- `Engine` instances can be created, started, stopped, and dropped concurrently in tests without cross-contamination.
- Swift consumers never block `MainActor` and never leak background Rust tasks after shutdown or deinit.
