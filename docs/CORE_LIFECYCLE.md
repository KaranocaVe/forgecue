# Core Engine Lifecycle

## State Transitions (`LifecycleState`)

```text
  Engine::builder().build()
            │
            ▼
       [Created]  (config loaded, SQLite WAL migrated in single IMMEDIATE tx,
            │      cached notifications hydrated; no background timers running yet)
            │ engine.start().await
            ▼
       [Running]  (single sync scheduler, 1h account metadata refresher,
            │      network monitor watcher spawned in owned JoinSet)
            │ engine.shutdown().await  (or request_shutdown())
            ▼
      [ShutDown]  (root CancellationToken cancelled, JoinSet drained with bounded grace,
                   EngineStopped emitted, subscriber shutdown signalled;
                   new operations return ErrorKind::NotRunning)
```

Each `Engine` instance is strictly single-use: once shut down, `start()` returns `ErrorKind::NotRunning`. Construct a new `Engine` via `Engine::builder()` to restart.

## Concurrency & Shutdown Invariants

1. **Structured ownership:** All background loops live inside a single `tokio::task::JoinSet` owned by `CoreEngine`. `shutdown()` drains the `JoinSet` with a bounded 5-second grace period before aborting any stalled task, guaranteeing shutdown never hangs indefinitely.
2. **Idempotent start and shutdown:** Calling `start()` twice on a running engine is a no-op; calling `shutdown()` twice is a no-op. `start()` and `shutdown()` synchronize through a single `lifecycle_lock` so concurrent `request_shutdown()` and `start()` calls cannot race or spawn orphan tasks.
3. **Guaranteed `EngineStopped` delivery:** `shutdown()` emits `StateEvent::EngineStopped` *before* signalling subscriber teardown (`subscribers_shutdown`), and `EventSubscription::recv()` drains any buffered events prior to returning `None`. `ProgressSubscription::changed()` also observes `subscribers_shutdown` and returns `None` immediately on shutdown.
4. **No mutations after shutdown:** Once shut down, `start()`, syncs, account enrollment (including `add_public` and `discover_github_cli_accounts`), config writes/imports/resets, and notification mutations reject with `ErrorKind::NotRunning`; infallible `config().reload()` returns cached state without mutating `StateStore`.
5. **Serialization & race guards:**
   - `config_lock` serializes all configuration writes (`update`, `modify`, `reload`, `import_gitify`, resets) to prevent lost updates.
   - `account_write_lock` serializes account enrollment, metadata refresh, primary reordering, removal, and `full_reset`, persisting SQLite before updating in-memory state so concurrent removals cannot wipe re-enrolled credentials.
   - Per-account `persistence_locks` serialize SQLite notification writes between sync completions and action mutations.
   - Single-mutex `in_flight_syncs` with a level-triggered `tokio::sync::watch` channel coalesces concurrent per-account syncs while guaranteeing a forced refresh waits for the forced rerun to finish before returning.
6. **System sleep / wake:**
   - `notify_system_sleep()` sets `is_paused = true` and suspends background polling immediately.
   - `notify_system_wake()` deduplicates bursts (e.g. `resume` + `unlock`) within a 30-second window, resumes polling, opens a 30-second recovery window, and wakes the scheduler immediately.
   - During the 30-second recovery window, if all accounts suffer page-1 transport failures, the scheduler fast-polls every 5 seconds and keeps `status == Loading` to suppress transient error flashes.
7. **Focus-triggered enrichment invalidation:** `notify_window_focused()` clears SQLite's enrichment cache at most once per `fetch_interval_ms` so changes that do not bump `updated_at` (labels, milestones, reactions) refresh when the user opens the inbox.
