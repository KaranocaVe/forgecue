# ADR-0005: Command + State Snapshot + Revisioned Event Architecture

- **Status:** Accepted
- **Date:** 2026-12-24

## Context

Native GUIs and CLI tools must observe notification updates, sync state, account errors, and action failures without high-frequency polling, race conditions during subscription setup, or unbounded memory growth for slow consumers.

## Decision

Adopt a **Command + Immutable State Snapshot + Monotonic Revisioned Event** architecture:

1. **Single state owner:** All state transitions mutate a single authoritative in-memory store backed by SQLite, advancing a monotonic `revision: u64`. Locks are strictly short-lived and never held across `.await`.
2. **Epoch guards against stale responses:** Each account carries a `credential_generation: u64`, and each thread carries a `mutation_epoch: u64`. In-flight sync responses carrying an older generation or predating a local user mutation cannot overwrite newer state.
3. **Three distinct event channels:**
   - **Reliable state-change stream** (bounded `tokio::sync::broadcast`, default capacity 256): carries revisioned `StateEvent`s (`EngineStarted`, `EngineStopped`, `AccountsChanged`, `NotificationsUpdated`, `NewNotificationsArrived`, `NotificationsCleared`, `ConfigChanged`, `StatusChanged`, `ActionFailed`). If a slow consumer lags, it receives `EventStreamItem::ResyncRequired { latest_revision }` and fetches a fresh snapshot.
   - **Coalescing progress stream** (`tokio::sync::watch`): latest-wins `SyncProgress` (syncing/idle/account counts) so rapid progress ticks never cause backpressure or queue overflow.
   - **Diagnostic logs:** Emitted via `tracing` (never conflated with state events).
4. **Race-free subscription handshake:** `subscribe_with_snapshot()` subscribes to the broadcast channel *before* capturing the state snapshot (at `snapshot.revision`), allowing consumers to ignore any queued event with `event.revision <= snapshot.revision`.

## Consequences

- Zero polling required from macOS GUI or future frontends.
- Backpressure is explicit and bounded; slow UI threads recover deterministically via snapshot resync.
- Subscription creation has no missed-event gap between initial load and live updates.
