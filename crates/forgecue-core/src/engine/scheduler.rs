//! Weak-referenced background sync (with independent per-account poll deadlines),
//! periodic metadata refresh, and network monitor tasks.

use std::sync::{Arc, Weak};
use std::time::Duration;

use chrono::{DateTime, Utc};
use forgecue_models::{AccountId, CoreError};
use tokio::sync::{Notify, watch};
use tokio_util::sync::CancellationToken;
use tracing::warn;

use super::{
    ACCOUNT_REFRESH_INTERVAL, CoreEngine, LifecycleState, PowerRecoveryState,
    RECOVERY_POLL_INTERVAL, RECOVERY_WINDOW, SchedulerWake,
};
use crate::storage::Storage;

impl CoreEngine {
    fn account_poll_interval_from_state(
        account_id: &AccountId,
        user_ms: u64,
        p: &PowerRecoveryState,
    ) -> Duration {
        let server_ms = p
            .server_poll_intervals
            .get(account_id)
            .copied()
            .unwrap_or(0)
            .saturating_mul(1000);
        Duration::from_millis(user_ms.max(server_ms))
    }

    pub(super) fn record_poll_interval(&self, account_id: &AccountId, secs: Option<u64>) {
        if let Some(s) = secs
            && s > 0
        {
            self.lock_power()
                .server_poll_intervals
                .insert(account_id.clone(), s);
        }
    }

    /// Record the next per-account poll deadline after a sync attempt completes or skips due
    /// to an active rate-limit window. Independent per-account deadlines ensure one slow
    /// `X-Poll-Interval` server never starves other enrolled accounts.
    pub(super) fn schedule_next_poll_for_account(
        &self,
        account_id: &AccountId,
        now: DateTime<Utc>,
        rate_limit_reset_at: Option<DateTime<Utc>>,
    ) {
        let user_ms = self.state.config().settings.fetch_interval_ms;
        let mut p = self.lock_power();
        let interval = Self::account_poll_interval_from_state(account_id, user_ms, &p);
        let delta =
            chrono::Duration::from_std(interval).unwrap_or_else(|_| chrono::Duration::seconds(60));
        let mut due_at = now + delta;
        if let Some(reset_at) = rate_limit_reset_at
            && reset_at > due_at
        {
            due_at = reset_at;
        }
        p.last_poll_at.insert(account_id.clone(), now);
        p.next_poll_at.insert(account_id.clone(), due_at);
    }

    /// Ensure `account_id` has a strictly future poll deadline (scheduling one if missing or
    /// already elapsed). Used as a defensive invariant at the exit of every non-cancelled sync.
    pub(super) fn ensure_future_poll_deadline(&self, account_id: &AccountId) {
        let now = self.clock.now();
        let needs_deadline = {
            let p = self.lock_power();
            p.next_poll_at.get(account_id).is_none_or(|&due| due <= now)
        };
        if needs_deadline {
            self.schedule_next_poll_for_account(account_id, now, None);
        }
    }

    /// Recompute per-account deadlines when the user changes `settings.fetch_interval_ms`.
    pub(super) fn reschedule_all_poll_deadlines(&self, new_user_ms: u64) {
        let mut p = self.lock_power();
        let last_polls: Vec<(AccountId, DateTime<Utc>)> = p
            .last_poll_at
            .iter()
            .map(|(k, v)| (k.clone(), *v))
            .collect();
        for (aid, last) in last_polls {
            let interval = Self::account_poll_interval_from_state(&aid, new_user_ms, &p);
            let delta = chrono::Duration::from_std(interval)
                .unwrap_or_else(|_| chrono::Duration::seconds(60));
            p.next_poll_at.insert(aid, last + delta);
        }
    }

    pub(super) fn evaluate_recovery_state(&self) -> bool {
        let now = self.clock.now();
        let mut p = self.lock_power();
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

    fn is_in_recovery_poll_window(&self, now: DateTime<Utc>, p: &PowerRecoveryState) -> bool {
        let Some(since) = p.recovering_since else {
            return false;
        };
        let elapsed = now
            .signed_duration_since(since)
            .to_std()
            .unwrap_or(RECOVERY_WINDOW);
        elapsed + RECOVERY_POLL_INTERVAL < RECOVERY_WINDOW
            && self.state.all_accounts_lost_connection()
    }

    /// Compute the earliest sleep duration until at least one enrolled account is due for polling.
    #[doc(hidden)]
    pub fn next_scheduler_wait(&self) -> Duration {
        let user_ms = self.state.config().settings.fetch_interval_ms;
        let now = self.clock.now();
        let accounts = self.state.accounts();
        let p = self.lock_power();

        if self.is_in_recovery_poll_window(now, &p) {
            return RECOVERY_POLL_INTERVAL;
        }
        if accounts.is_empty() {
            return Duration::from_millis(user_ms);
        }

        let mut min_wait: Option<Duration> = None;
        for acct in &accounts {
            let wait = match p.next_poll_at.get(&acct.id) {
                None => Duration::ZERO,
                Some(&due_at) if due_at <= now => Duration::ZERO,
                Some(&due_at) => due_at
                    .signed_duration_since(now)
                    .to_std()
                    .unwrap_or(Duration::ZERO),
            };
            min_wait = Some(min_wait.map_or(wait, |prev| prev.min(wait)));
        }
        min_wait.unwrap_or_else(|| Duration::from_millis(user_ms))
    }

    // ---- Power & Network Lifecycle Hooks (called by native frontend or tests) ----

    pub fn notify_system_sleep(&self) {
        if self.lifecycle_state() == LifecycleState::ShutDown {
            return;
        }
        {
            let mut p = self.lock_power();
            p.recovering_since = None;
            p.last_wake_at = None;
        }
        self.state.set_flags(None, Some(true), None, Some(false));
        self.scheduler_notify.notify_one();
    }

    pub fn notify_system_wake(&self) {
        if self.lifecycle_state() == LifecycleState::ShutDown {
            return;
        }
        let now = self.clock.now();
        let should_trigger = {
            let mut p = self.lock_power();
            let dedup = p.last_wake_at.is_some_and(|prev| {
                now.signed_duration_since(prev)
                    .to_std()
                    .is_ok_and(|elapsed| elapsed < RECOVERY_WINDOW)
            });
            if dedup {
                false
            } else {
                p.last_wake_at = Some(now);
                p.recovering_since = Some(now);
                true
            }
        };

        // Pass `should_trigger.then_some(true)` so a deduplicated duplicate wake event does
        // NOT clear an active recovery flag back to false.
        self.state.set_flags(
            Some(self.network.is_online()),
            Some(false),
            None,
            should_trigger.then_some(true),
        );
        if should_trigger {
            self.wake_scheduler(SchedulerWake::SyncNormal);
        }
    }

    pub fn notify_network_change(&self, online: bool) {
        if self.lifecycle_state() == LifecycleState::ShutDown {
            return;
        }
        if !self.network.set_online(online) {
            return;
        }
        {
            let mut p = self.lock_power();
            p.recovering_since = online.then(|| self.clock.now());
        }
        self.state.set_flags(Some(online), None, None, Some(online));
        if online {
            self.wake_scheduler(SchedulerWake::SyncNormal);
        } else {
            self.scheduler_notify.notify_one();
        }
    }

    /// Throttled enrichment cache invalidation when GUI window regains focus (exact Gitify rule).
    pub async fn notify_window_focused(&self) -> Result<bool, CoreError> {
        self.ensure_not_shut_down()?;
        let cfg = self.state.config();
        if !cfg.settings.detailed_notifications {
            return Ok(false);
        }
        let now = self.clock.now();
        let interval = Duration::from_millis(cfg.settings.fetch_interval_ms);
        let due = {
            let mut p = self.lock_power();
            let allow = p.last_enrichment_invalidation.is_none_or(|prev| {
                now.signed_duration_since(prev)
                    .to_std()
                    .map_or(true, |elapsed| elapsed >= interval)
            });
            if allow {
                p.last_enrichment_invalidation = Some(now);
            }
            allow
        };
        if due {
            self.storage.run(Storage::clear_enrichment_cache).await?;
            self.wake_scheduler(SchedulerWake::SyncForceOnce);
        }
        Ok(due)
    }

    pub(super) fn wake_scheduler(&self, kind: SchedulerWake) {
        {
            let mut p = self.lock_power();
            p.pending_wake = Some(p.pending_wake.map_or(kind, |prev| prev.max(kind)));
        }
        self.scheduler_notify.notify_one();
    }

    pub(super) fn take_scheduler_wake(&self) -> Option<SchedulerWake> {
        self.lock_power().pending_wake.take()
    }

    /// Return enrolled account IDs whose per-account poll deadline is due (or all accounts when
    /// inside an active network/sleep recovery window).
    pub(super) fn due_accounts(&self) -> Vec<AccountId> {
        let now = self.clock.now();
        let accounts = self.state.accounts();
        let p = self.lock_power();
        if self.is_in_recovery_poll_window(now, &p) {
            return accounts.into_iter().map(|a| a.id).collect();
        }
        accounts
            .into_iter()
            .filter(|a| p.next_poll_at.get(&a.id).is_none_or(|&due| due <= now))
            .map(|a| a.id)
            .collect()
    }
}

/// Outcome of a single scheduler wait step.
enum SchedulerStep {
    /// Exit the scheduler loop (cancelled or engine dropped).
    Stop,
    /// Re-evaluate scheduler flags and loop without syncing.
    Continue,
    /// Sync ONLY accounts whose per-account deadline is due.
    SyncDue,
    /// Run a full-account sync cycle (`force_refresh = bool`).
    SyncAll(bool),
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
        SchedulerStep::SyncAll(force)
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
    let woke_by_timer = if wait.is_zero() {
        true
    } else {
        tokio::select! {
            () = cancel.cancelled() => return SchedulerStep::Stop,
            () = notify.notified() => false,
            () = tokio::time::sleep(wait) => true,
        }
    };
    if cancel.is_cancelled() {
        return SchedulerStep::Stop;
    }
    let Some(engine) = weak.upgrade() else {
        return SchedulerStep::Stop;
    };
    let (paused, online, has_accounts) = engine.state.scheduler_flags();
    if paused || !online || !has_accounts {
        return SchedulerStep::Continue;
    }
    let wake = engine.take_scheduler_wake();
    if woke_by_timer {
        match wake {
            Some(SchedulerWake::SyncForceOnce) => SchedulerStep::SyncAll(true),
            Some(SchedulerWake::SyncNormal) => SchedulerStep::SyncAll(false),
            Some(SchedulerWake::RescheduleOnly) | None => SchedulerStep::SyncDue,
        }
    } else {
        match wake {
            Some(SchedulerWake::SyncForceOnce) => SchedulerStep::SyncAll(true),
            Some(SchedulerWake::SyncNormal) => SchedulerStep::SyncAll(false),
            Some(SchedulerWake::RescheduleOnly) | None => SchedulerStep::Continue,
        }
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
            let wait = engine.next_scheduler_wait();
            drop(engine);
            run_active_poll_step(&weak, &cancel, &notify, wait).await
        };

        match step {
            SchedulerStep::Stop => break,
            SchedulerStep::Continue => {}
            SchedulerStep::SyncDue => {
                if let Some(engine) = weak.upgrade() {
                    let due = engine.due_accounts();
                    if !due.is_empty() {
                        let _ = engine.sync_accounts(due, false, Some(&cancel)).await;
                    }
                } else {
                    break;
                }
            }
            SchedulerStep::SyncAll(force) => {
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
                {
                    let mut p = engine.lock_power();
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
