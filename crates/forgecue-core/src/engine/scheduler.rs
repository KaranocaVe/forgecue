//! Weak-referenced background sync, periodic metadata refresh, and network monitor tasks.

use std::sync::{Arc, Weak};
use std::time::Duration;

use forgecue_models::AccountId;
use tokio::sync::{Notify, watch};
use tokio_util::sync::CancellationToken;
use tracing::warn;

use super::{
    ACCOUNT_REFRESH_INTERVAL, CoreEngine, RECOVERY_POLL_INTERVAL, RECOVERY_WINDOW, SchedulerWake,
};

impl CoreEngine {
    pub(super) fn record_poll_interval(&self, account_id: &AccountId, secs: Option<u64>) {
        if let Some(s) = secs
            && s > 0
            && let Ok(mut p) = self.power.lock()
        {
            p.server_poll_intervals.insert(account_id.clone(), s);
        }
    }

    pub(super) fn evaluate_recovery_state(&self) -> bool {
        let now = self.clock.now();
        let Ok(mut p) = self.power.lock() else {
            return false;
        };
        let Some(since) = p.recovering_since else {
            return false;
        };
        let elapsed = now
            .signed_duration_since(since)
            .to_std()
            .unwrap_or(RECOVERY_WINDOW);
        if elapsed >= RECOVERY_WINDOW || !self.state.all_accounts_lost_connection() {
            p.recovering_since = None;
            false
        } else {
            true
        }
    }

    pub(super) fn effective_poll_interval(&self) -> Duration {
        let user_ms = self.state.config().settings.fetch_interval_ms;
        let now = self.clock.now();
        if let Ok(p) = self.power.lock() {
            if let Some(since) = p.recovering_since {
                let elapsed = now
                    .signed_duration_since(since)
                    .to_std()
                    .unwrap_or(RECOVERY_WINDOW);
                if elapsed + RECOVERY_POLL_INTERVAL < RECOVERY_WINDOW
                    && self.state.all_accounts_lost_connection()
                {
                    return RECOVERY_POLL_INTERVAL;
                }
            }
            let max_server_ms = p
                .server_poll_intervals
                .values()
                .copied()
                .max()
                .unwrap_or(0)
                .saturating_mul(1000);
            return Duration::from_millis(user_ms.max(max_server_ms));
        }
        Duration::from_millis(user_ms)
    }
}

/// Outcome of a single scheduler wait step.
enum SchedulerStep {
    /// Exit the scheduler loop (cancelled or engine dropped).
    Stop,
    /// Re-evaluate scheduler flags and loop without syncing.
    Continue,
    /// Run a sync cycle (`force_refresh = bool`).
    Sync(bool),
}

async fn run_paused_or_offline_step(
    weak: &Weak<CoreEngine>,
    cancel: &CancellationToken,
    notify: &Notify,
) -> SchedulerStep {
    tokio::select! {
        () = cancel.cancelled() => return SchedulerStep::Stop,
        () = notify.notified() => {}
    }
    if cancel.is_cancelled() {
        return SchedulerStep::Stop;
    }
    let Some(engine) = weak.upgrade() else {
        return SchedulerStep::Stop;
    };
    let (paused, online, has_accounts) = engine.state.scheduler_flags();
    if paused || !online {
        return SchedulerStep::Continue;
    }
    let force = match engine.take_scheduler_wake() {
        Some(SchedulerWake::SyncForceOnce) => true,
        Some(SchedulerWake::SyncNormal) | None => false,
        Some(SchedulerWake::RescheduleOnly) => return SchedulerStep::Continue,
    };
    if has_accounts {
        SchedulerStep::Sync(force)
    } else {
        SchedulerStep::Continue
    }
}

async fn run_active_poll_step(
    weak: &Weak<CoreEngine>,
    cancel: &CancellationToken,
    notify: &Notify,
    wait: Duration,
) -> SchedulerStep {
    let woke_by_timer = tokio::select! {
        () = cancel.cancelled() => return SchedulerStep::Stop,
        () = notify.notified() => false,
        () = tokio::time::sleep(wait) => true,
    };
    if cancel.is_cancelled() {
        return SchedulerStep::Stop;
    }
    let Some(engine) = weak.upgrade() else {
        return SchedulerStep::Stop;
    };
    let (paused, online, has_accounts) = engine.state.scheduler_flags();
    if paused || !online {
        return SchedulerStep::Continue;
    }
    let wake = engine.take_scheduler_wake();
    let force = if woke_by_timer {
        matches!(wake, Some(SchedulerWake::SyncForceOnce))
    } else {
        match wake {
            Some(SchedulerWake::SyncForceOnce) => true,
            Some(SchedulerWake::SyncNormal) => false,
            Some(SchedulerWake::RescheduleOnly) | None => return SchedulerStep::Continue,
        }
    };
    if has_accounts {
        SchedulerStep::Sync(force)
    } else {
        SchedulerStep::Continue
    }
}

pub(super) async fn run_sync_scheduler(
    weak: Weak<CoreEngine>,
    cancel: CancellationToken,
    notify: Arc<Notify>,
) {
    // Trigger initial sync immediately upon start if accounts exist, online, and not paused
    if let Some(engine) = weak.upgrade() {
        let (is_paused, is_online, has_accounts) = engine.state.scheduler_flags();
        if !is_paused && is_online && has_accounts && !cancel.is_cancelled() {
            let force = matches!(
                engine.take_scheduler_wake(),
                Some(SchedulerWake::SyncForceOnce)
            );
            let _ = engine.sync_all(force, Some(&cancel)).await;
        }
    } else {
        return;
    }

    loop {
        if cancel.is_cancelled() {
            break;
        }
        let Some(engine) = weak.upgrade() else {
            break;
        };
        let (is_paused, is_online, _) = engine.state.scheduler_flags();
        let step = if is_paused || !is_online {
            drop(engine);
            run_paused_or_offline_step(&weak, &cancel, &notify).await
        } else {
            let wait = engine.effective_poll_interval();
            drop(engine);
            run_active_poll_step(&weak, &cancel, &notify, wait).await
        };

        match step {
            SchedulerStep::Stop => break,
            SchedulerStep::Continue => {}
            SchedulerStep::Sync(force) => {
                if let Some(engine) = weak.upgrade() {
                    let _ = engine.sync_all(force, Some(&cancel)).await;
                } else {
                    break;
                }
            }
        }
    }
}

pub(super) async fn run_account_refresh_scheduler(
    weak: Weak<CoreEngine>,
    cancel: CancellationToken,
) {
    loop {
        tokio::select! {
            () = cancel.cancelled() => break,
            () = tokio::time::sleep(ACCOUNT_REFRESH_INTERVAL) => {}
        }
        if cancel.is_cancelled() {
            break;
        }
        let Some(engine) = weak.upgrade() else {
            break;
        };
        let (is_paused, is_online, _) = engine.state.scheduler_flags();
        if is_paused || !is_online {
            continue;
        }
        let accounts = engine.state.accounts();
        for acct in accounts {
            if cancel.is_cancelled() {
                break;
            }
            if let Err(err) = engine.refresh_account_metadata(&acct.id, None).await {
                warn!(account = %acct.id, error = %err, "periodic account refresh failed");
            }
        }
    }
}

pub(super) async fn watch_network_changes(
    weak: Weak<CoreEngine>,
    cancel: CancellationToken,
    mut rx: watch::Receiver<bool>,
) {
    loop {
        tokio::select! {
            () = cancel.cancelled() => break,
            changed = rx.changed() => {
                if changed.is_err() {
                    break;
                }
                let Some(engine) = weak.upgrade() else {
                    break;
                };
                let online = *rx.borrow();
                // Skip if `notify_network_change` already applied this transition synchronously
                if engine.state.is_online() == online {
                    continue;
                }
                if let Ok(mut p) = engine.power.lock() {
                    p.recovering_since = online.then(|| engine.clock.now());
                }
                engine.state.set_flags(Some(online), None, None, Some(online));
                if online {
                    engine.wake_scheduler(SchedulerWake::SyncNormal);
                } else {
                    engine.scheduler_notify.notify_one();
                }
            }
        }
    }
}
