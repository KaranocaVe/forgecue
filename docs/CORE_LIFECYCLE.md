# Core Engine Lifecycle

## State Transitions

```text
  Engine::builder().build()
            │
            ▼
       [Created]  (config loaded, SQLite migrated, cached notifications hydrated;
            │      no background timers running yet)
            │ engine.start().await
            ▼
       [Running]  (single sync scheduler, 1h account metadata refresher,
            │      network monitor watcher spawned in owned JoinSet)
            │ engine.shutdown().await
            ▼
      [ShutDown]  (root CancellationToken cancelled, JoinSet drained,
                   new operations return ErrorKind::NotRunning)
```

## Concurrency & Shutdown Invariants

1. **Structured ownership:** All background loops live inside a single `tokio::task::JoinSet` owned by `CoreEngine`. No detached background tasks survive `shutdown()`.
2. **Idempotent start and shutdown:** Calling `start()` twice on a running engine is a no-op; calling `shutdown()` twice is a no-op.
3. **No task creation during shutdown:** Once `shut_down` flips to `true`, `start()`, syncs, account enrollment, and mutations reject with `ErrorKind::NotRunning`.
4. **System sleep / wake:**
   - `notify_system_sleep()` sets `is_paused = true` and suspends background polling immediately.
   - `notify_system_wake()` deduplicates bursts (e.g. `resume` + `unlock`) within a 30-second window, resumes polling, opens a 30-second recovery window, and wakes the scheduler immediately.
   - During the 30-second recovery window, if all accounts suffer page-1 transport failures, the scheduler fast-polls every 5 seconds and keeps `status == Loading` to suppress transient error flashes.
5. **Focus-triggered enrichment invalidation:** `notify_window_focused()` clears SQLite's enrichment cache at most once per `fetch_interval_ms` so changes that do not bump `updated_at` (labels, milestones, reactions) refresh when the user opens the inbox.
