# State Ownership and Event Dispatch

ForgeCue Core implements a **Command + Immutable Snapshot + Revisioned Event** architecture (`crates/forgecue-core/src/state/`).

## Authoritative Ownership

- `StateStore` is the sole runtime owner of accounts, notification buckets, action failures, config state, and online/paused/loading/recovering flags.
- Every visible state change increments a monotonic `revision: u64` and dispatches its event to the non-blocking `broadcast` channel while still holding the write lock, guaranteeing strict FIFO revision order across concurrent writers.
- Internal `RwLock` guards are strictly synchronous and never held across `.await`.
- Read queries (`get_notification`, `query_notifications`, `query_groups`, `query_grouped_notifications`, `container_summaries`, `facet_counts`) read directly under a short shared lock without cloning the entire state snapshot. `container_summaries()` respects `local_account_filters` consistently with inbox queries.
- `EngineStateSnapshot` computes authoritative cross-source telemetry (`total_count`, `unread_count`, `badge_count` respecting per-account `include_in_badge` and `local_account_filters`, `urgent_unread_count`, `failed_account_count`, and `per_account_unread`), while `NewNotificationsArrived` filters arrivals through each account's effective `AccountDeliveryPolicy` (`notify_os`, `min_notify_urgency`).
- Transient account sync errors (`commit_account_error`) preserve previously cached notifications for that account instead of blanking the inbox during outages, while surfacing partial failures via `failed_account_count`.

## Race Protection

1. **Account credential generation (`credential_generation: u64`):** Removing or re-authenticating an account bumps or deletes its generation. Any in-flight sync holding an older generation is discarded at commit time without touching `StateStore` or SQLite.
2. **Thread mutation epoch (`mutation_epochs[(account_id, thread_id)]`):** Marking a notification read/done/unsubscribed increments a monotonic epoch. If a background sync started *before* the user action finishes afterward with the old list, those threads preserve the local post-mutation state instead of resurrecting.

## Three Distinct Event Channels

| Channel | Mechanism | Semantics |
| --- | --- | --- |
| Reliable state changes | Bounded `tokio::sync::broadcast` (default 256) wrapped in `EventSubscription` | Delivers `EventStreamItem::Event(StateEvent)`. Lagging consumers explicitly receive `EventStreamItem::ResyncRequired { latest_revision }` and refresh from `engine.snapshot()`. On shutdown, `EventSubscription` reliably drains and delivers `StateEvent::EngineStopped` before returning `None`. |
| Coalescing progress | `ProgressSubscription` wrapping `tokio::sync::watch<SyncProgress>` + shutdown signal | Latest-wins sync progress (`in_progress`, `completed_accounts`, `total_accounts`). Never causes backpressure; `changed()` returns `None` immediately on `Engine::shutdown()`. |
| Diagnostics | `tracing` events | Structured logs; never mixed with business events or containing secrets. |

## Race-Free Subscription Handshake

`engine.events().subscribe_with_snapshot()` subscribes to the broadcast channel **before** capturing `snapshot()`. The returned `EventSubscription` automatically filters out any event with `event.revision() <= snapshot.revision`, guaranteeing zero missed updates and zero duplicates across startup.
