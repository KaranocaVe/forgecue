//! Concurrent account synchronization, conditional HTTP caching, enrichment caching,
//! and request deduplication with race-free pending-force-refresh coalescing.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use forgecue_adapters::{ListNotificationsOptions, ListNotificationsOutcome};
use forgecue_models::{
    Account, AccountId, AccountNotifications, CoreError, EngineStateSnapshot, ErrorKind,
    Notification, ReadStateOwnership, Subject, SyncProgress, matches_base_filters_with_providers,
};
use tokio::sync::Semaphore;
use tokio::task::JoinSet;
use tokio_util::sync::CancellationToken;
use tracing::{debug, warn};

use super::{CoreEngine, InFlightSyncEntry, LifecycleState};
use crate::state::reconcile::apply_local_watermarks;
use crate::storage::SyncCheckpoint;

impl CoreEngine {
    /// Synchronize all enrolled accounts concurrently (bounded by `max_concurrent_requests`).
    pub async fn sync_all(
        self: &Arc<Self>,
        force_refresh: bool,
        cancel: Option<&CancellationToken>,
    ) -> Result<EngineStateSnapshot, CoreError> {
        let account_ids: Vec<AccountId> = self.state.accounts().into_iter().map(|a| a.id).collect();
        self.sync_accounts(account_ids, force_refresh, cancel).await
    }

    /// Synchronize a specified subset of enrolled accounts concurrently (used by both
    /// `sync_all` and the per-account deadline scheduler).
    pub(super) async fn sync_accounts(
        self: &Arc<Self>,
        account_ids: Vec<AccountId>,
        force_refresh: bool,
        cancel: Option<&CancellationToken>,
    ) -> Result<EngineStateSnapshot, CoreError> {
        self.ensure_not_shut_down()?;
        let c = self.scoped_cancel(cancel);
        if c.token().is_cancelled() {
            return Err(CoreError::cancelled());
        }

        if !self.network.is_online() {
            self.state.set_flags(Some(false), None, Some(false), None);
            return Ok(self.state.snapshot());
        }

        if account_ids.is_empty() {
            self.state.set_flags(None, None, Some(false), Some(false));
            return Ok(self.state.snapshot());
        }

        let total = account_ids.len();
        let sync_guard = ActiveSyncGuard::enter(self, total);
        let completed = Arc::new(AtomicUsize::new(0));
        self.state
            .update_progress(SyncProgress::new(true, 0, total, None, self.clock.now()));

        let concurrency = self.state.config().settings.max_concurrent_requests.max(1);
        let sem = Arc::new(Semaphore::new(concurrency));
        let mut join_set = JoinSet::new();

        for id in account_ids {
            let engine = Arc::clone(self);
            let sem = Arc::clone(&sem);
            let token = c.token().clone();
            let completed_ref = Arc::clone(&completed);
            join_set.spawn(async move {
                let permit = tokio::select! {
                    biased;
                    () = token.cancelled() => return,
                    p = sem.acquire_owned() => match p {
                        Ok(p) => p,
                        Err(_) => return,
                    },
                };
                let _permit = permit;
                if token.is_cancelled() {
                    return;
                }
                let _ = engine.sync_single_account(&id, force_refresh, &token).await;
                if token.is_cancelled() {
                    return;
                }
                let done = completed_ref.fetch_add(1, Ordering::SeqCst) + 1;
                engine.state.update_progress(SyncProgress::new(
                    done < total || engine.active_syncs.load(Ordering::SeqCst) > 1,
                    done,
                    total,
                    Some(id),
                    engine.clock.now(),
                ));
            });
        }

        while let Some(res) = join_set.join_next().await {
            if let Err(err) = res
                && !err.is_cancelled()
            {
                warn!(error = %err, "per-account sync task panicked");
            }
        }

        drop(sync_guard);
        let still_recovering = self.evaluate_recovery_state();
        self.state
            .set_flags(None, None, None, Some(still_recovering));

        if c.token().is_cancelled() {
            return Err(CoreError::cancelled());
        }

        Ok(self.state.snapshot())
    }

    /// Synchronize a single account, honoring conditional HTTP validators, enrichment caching,
    /// request deduplication, and stale-generation / concurrent-mutation protection.
    pub async fn sync_account(
        &self,
        account_id: &AccountId,
        force_refresh: bool,
        cancel: Option<&CancellationToken>,
    ) -> Result<(), CoreError> {
        self.ensure_not_shut_down()?;
        let c = self.scoped_cancel(cancel);
        if c.token().is_cancelled() {
            return Err(CoreError::cancelled());
        }
        if self.state.find_account(account_id).is_none() {
            return Err(CoreError::not_found(format!(
                "account '{account_id}' not found"
            )));
        }
        self.sync_single_account(account_id, force_refresh, c.token())
            .await
    }

    async fn sync_single_account(
        &self,
        account_id: &AccountId,
        force_refresh: bool,
        cancel: &CancellationToken,
    ) -> Result<(), CoreError> {
        loop {
            if cancel.is_cancelled() {
                return Err(CoreError::cancelled());
            }

            // Single-mutex race-free deduplication & forced-refresh coalescing using a
            // level-triggered `watch` channel (immune to `Notify::notify_waiters()` lost wakes):
            // if another sync is already running, subscribe while holding the mutex, then wait.
            let waiter = {
                let mut inflight = self.lock_in_flight_syncs();
                if let Some(entry) = inflight.get_mut(account_id) {
                    if force_refresh {
                        entry.pending_force = true;
                    }
                    debug!(account = %account_id, force_refresh, "coalescing overlapping sync for account");
                    Some(entry.done_tx.subscribe())
                } else {
                    let (done_tx, _rx) = tokio::sync::watch::channel(None);
                    inflight.insert(
                        account_id.clone(),
                        InFlightSyncEntry {
                            pending_force: false,
                            done_tx,
                        },
                    );
                    None
                }
            };

            if let Some(mut done_rx) = waiter {
                let wait_res = tokio::select! {
                    biased;
                    () = cancel.cancelled() => return Err(CoreError::cancelled()),
                    res = done_rx.wait_for(Option::is_some) => res.ok().and_then(|g| g.clone()),
                };
                match wait_res {
                    Some(Ok(())) => return Ok(()),
                    // If the leader was cancelled or dropped early while we are NOT cancelled,
                    // retry leadership so our sync (especially forced refresh) is never lost!
                    Some(Err(err)) if err.is_cancelled() && !cancel.is_cancelled() => continue,
                    None if !cancel.is_cancelled() => continue,
                    Some(Err(err)) => return Err(err),
                    None => return Err(CoreError::cancelled()),
                }
            }

            let mut guard = InFlightSyncGuard {
                engine: self,
                id: account_id.clone(),
                completed: false,
            };

            let mut next_force = force_refresh;
            let final_res = loop {
                let res = self
                    .sync_single_account_once(account_id, next_force, cancel)
                    .await;
                if cancel.is_cancelled() {
                    break Err(CoreError::cancelled());
                }
                let rerun_forced = {
                    let mut inflight = self.lock_in_flight_syncs();
                    if let Some(entry) = inflight.get_mut(account_id) {
                        if entry.pending_force {
                            entry.pending_force = false;
                            true
                        } else {
                            // Atomically remove and publish level-triggered result under the SAME lock.
                            if let Some(done) = inflight.remove(account_id) {
                                let _ = done.done_tx.send(Some(res.clone()));
                            }
                            guard.completed = true;
                            false
                        }
                    } else {
                        guard.completed = true;
                        false
                    }
                };
                if rerun_forced {
                    next_force = true;
                    continue;
                }
                return res;
            };

            // Leader aborted/cancelled before atomic removal: remove entry and notify waiters with
            // `Err(Cancelled)` so non-cancelled waiters immediately re-acquire leadership.
            if !guard.completed {
                let mut inflight = self.lock_in_flight_syncs();
                if let Some(entry) = inflight.remove(account_id) {
                    let _ = entry.done_tx.send(Some(final_res.clone()));
                }
                guard.completed = true;
            }
            return final_res;
        }
    }

    async fn sync_single_account_once(
        &self,
        account_id: &AccountId,
        force_refresh: bool,
        cancel: &CancellationToken,
    ) -> Result<(), CoreError> {
        self.ensure_not_shut_down()?;
        if cancel.is_cancelled() {
            return Err(CoreError::cancelled());
        }
        let captured_epoch = self.current_reset_epoch();
        let Some(account) = self.state.find_account(account_id) else {
            return Ok(());
        };
        let captured_gen = account.credential_generation;

        let res = self
            .sync_single_account_once_inner(
                &account,
                captured_gen,
                captured_epoch,
                force_refresh,
                cancel,
            )
            .await;

        // Defensive guard: guarantee EVERY non-cancelled exit path for a still-enrolled
        // current-generation account leaves a strictly future poll deadline, mathematically
        // eliminating infinite 0ms scheduler spin-loops.
        let cancelled_or_stopped = cancel.is_cancelled()
            || self.lifecycle_state() == LifecycleState::ShutDown
            || matches!(
                &res,
                Err(err) if matches!(err.kind, ErrorKind::Cancelled | ErrorKind::NotRunning)
            );
        if !cancelled_or_stopped
            && self
                .state
                .is_generation_current(&account.id, captured_gen, captured_epoch)
        {
            self.ensure_future_poll_deadline(&account.id);
        }

        res
    }

    async fn sync_single_account_once_inner(
        &self,
        account: &Account,
        captured_gen: u64,
        captured_epoch: u64,
        force_refresh: bool,
        cancel: &CancellationToken,
    ) -> Result<(), CoreError> {
        let account_id = &account.id;
        let sync_start_mutation_seq = self.state.current_mutation_seq();
        let cfg = self.state.config();
        let fingerprint = format!(
            "p={}:r={}:a={}:d={}:m={}",
            cfg.settings.participating,
            cfg.settings.fetch_read_notifications,
            cfg.settings.fetch_all_notifications,
            cfg.settings.detailed_notifications,
            cfg.settings.max_pages_per_sync
        );

        let aid_cp = account_id.clone();
        let fp_cp = fingerprint.clone();
        let checkpoint = self
            .storage
            .run(move |s| s.get_sync_checkpoint(&aid_cp, &fp_cp))
            .await
            .unwrap_or_default();

        if cancel.is_cancelled() {
            return Err(CoreError::cancelled());
        }

        // Respect active rate-limit reset window unless forced manually
        let now_check = self.clock.now();
        if !force_refresh
            && let Some(reset_at) = checkpoint.rate_limit_reset_at
            && reset_at > now_check
        {
            debug!(account = %account_id, %reset_at, "skipping poll during active rate limit window");
            self.schedule_next_poll_for_account(account_id, now_check, Some(reset_at));
            return Ok(());
        }

        let adapter = match self.registry.get(&account.forge) {
            Ok(a) => a,
            Err(err) => {
                self.record_account_sync_error(account, captured_gen, captured_epoch, &err);
                self.schedule_next_poll_for_account(&account.id, self.clock.now(), None);
                return Err(err);
            }
        };

        let auth = match self.resolve_account_auth(account).await {
            Ok(a) => a,
            Err(err) => {
                self.record_account_sync_error(account, captured_gen, captured_epoch, &err);
                self.schedule_next_poll_for_account(&account.id, self.clock.now(), None);
                return Err(err);
            }
        };
        let list_opts = ListNotificationsOptions {
            fetch_all_pages: cfg.settings.fetch_all_notifications,
            fetch_read: cfg.settings.fetch_read_notifications,
            participating: cfg.settings.participating,
            max_pages: cfg.settings.max_pages_per_sync,
            if_none_match: (!force_refresh)
                .then_some(checkpoint.etag.clone())
                .flatten(),
            if_modified_since: (!force_refresh)
                .then_some(checkpoint.last_modified.clone())
                .flatten(),
        };

        let outcome = match adapter
            .list_notifications(account, &auth, &list_opts, cancel)
            .await
        {
            Ok(o) => o,
            Err(err) => {
                return Err(self
                    .handle_list_notifications_error(
                        account,
                        captured_gen,
                        captured_epoch,
                        &checkpoint,
                        &fingerprint,
                        err,
                    )
                    .await);
            }
        };

        self.ensure_not_shut_down()?;
        if cancel.is_cancelled() {
            return Err(CoreError::cancelled());
        }

        let now = self.clock.now();
        match outcome {
            ListNotificationsOutcome::NotModified {
                etag,
                last_modified,
                poll_interval_secs,
                rate_limit_reset_at,
            } => {
                self.record_poll_interval(&account.id, poll_interval_secs);
                let watermarks = if adapter.capabilities(account).read_state_ownership
                    == ReadStateOwnership::LocalWatermark
                {
                    let aid_wm = account.id.clone();
                    self.storage
                        .run(move |s| s.load_local_watermarks(&aid_wm))
                        .await
                        .unwrap_or_default()
                } else {
                    HashMap::new()
                };

                let persist_lock = self.per_account_persist_lock(&account.id);
                let _persist_guard = persist_lock.lock().await;
                self.ensure_not_shut_down()?;

                if !self
                    .state
                    .is_generation_current(&account.id, captured_gen, captured_epoch)
                {
                    debug!(
                        account = %account.id,
                        captured_gen,
                        captured_epoch,
                        "discarded stale 304 sync after account removal, rotation, or reset"
                    );
                    return Ok(());
                }

                let updated_list = self.state.commit_account_not_modified(
                    captured_gen,
                    captured_epoch,
                    sync_start_mutation_seq,
                    &account.id,
                    now,
                    &watermarks,
                );
                let new_cp = SyncCheckpoint {
                    etag,
                    last_modified,
                    server_poll_interval_secs: poll_interval_secs
                        .or(checkpoint.server_poll_interval_secs),
                    rate_limit_reset_at,
                    last_synced_at: Some(now),
                };
                let aid = account.id.clone();
                let fp = fingerprint;
                if let Err(db_err) = self
                    .storage
                    .run(move |s| {
                        if let Some(list) = updated_list {
                            s.replace_account_notifications(&aid, &list)?;
                        }
                        s.upsert_sync_checkpoint(&aid, &fp, &new_cp)
                    })
                    .await
                {
                    warn!(account = %account.id, error = %db_err, "failed to persist 304 checkpoint");
                }
                self.schedule_next_poll_for_account(&account.id, now, rate_limit_reset_at);
                Ok(())
            }
            ListNotificationsOutcome::Fetched {
                mut notifications,
                etag,
                last_modified,
                poll_interval_secs,
                rate_limit_reset_at,
                sso_required,
            } => {
                self.record_poll_interval(&account.id, poll_interval_secs);

                let enrichment_complete = if cfg.settings.detailed_notifications
                    && adapter.capabilities(account).detailed_enrichment
                    && !notifications.is_empty()
                {
                    self.enrich_with_cache(
                        account,
                        &auth,
                        adapter.as_ref(),
                        &cfg.filters,
                        &mut notifications,
                        cancel,
                    )
                    .await?
                } else {
                    true
                };

                self.ensure_not_shut_down()?;
                if cancel.is_cancelled() {
                    return Err(CoreError::cancelled());
                }

                let aid_wm = account.id.clone();
                let watermarks = self
                    .storage
                    .run(move |s| s.load_local_watermarks(&aid_wm))
                    .await
                    .unwrap_or_default();
                if !watermarks.is_empty() {
                    notifications = apply_local_watermarks(
                        notifications,
                        &watermarks,
                        cfg.settings.fetch_read_notifications,
                    );
                }

                let bucket = AccountNotifications::new(
                    account.id.clone(),
                    account.forge.clone(),
                    account.hostname.clone(),
                    account.user.login.clone(),
                )
                .with_notifications(notifications)
                .with_sso_required(sso_required)
                .with_synced_at(Some(now));

                // Serialize SQLite notification writes per account so older sync completions
                // cannot overwrite newer action mutations out-of-order.
                let persist_lock = self.per_account_persist_lock(&account.id);
                let _persist_guard = persist_lock.lock().await;
                self.ensure_not_shut_down()?;

                if let Some(final_list) = self.state.commit_account_sync(
                    captured_gen,
                    captured_epoch,
                    sync_start_mutation_seq,
                    bucket,
                ) {
                    let aid = account.id.clone();
                    let new_cp = SyncCheckpoint {
                        etag: enrichment_complete.then_some(etag).flatten(),
                        last_modified: enrichment_complete.then_some(last_modified).flatten(),
                        server_poll_interval_secs: poll_interval_secs
                            .or(checkpoint.server_poll_interval_secs),
                        rate_limit_reset_at,
                        last_synced_at: Some(now),
                    };
                    let fp = fingerprint;
                    if let Err(db_err) = self
                        .storage
                        .run(move |s| {
                            s.replace_account_notifications(&aid, &final_list)?;
                            s.upsert_sync_checkpoint(&aid, &fp, &new_cp)
                        })
                        .await
                    {
                        warn!(account = %account.id, error = %db_err, "failed to persist synced notifications");
                    }
                    self.schedule_next_poll_for_account(&account.id, now, rate_limit_reset_at);
                } else {
                    debug!(
                        account = %account.id,
                        captured_gen,
                        captured_epoch,
                        "discarded stale sync result after account removal, credential rotation, or reset"
                    );
                }

                Ok(())
            }
            _ => Ok(()),
        }
    }

    /// Enrich base-filtered notifications with SQLite cache hits/writes, returning `true` when
    /// all misses were enriched cleanly and propagating `ErrorKind::Cancelled`.
    async fn enrich_with_cache(
        &self,
        account: &Account,
        auth: &forgecue_adapters::ResolvedAuth,
        adapter: &dyn forgecue_adapters::ForgeAdapter,
        filters: &forgecue_models::PortableFilters,
        notifications: &mut [Notification],
        cancel: &CancellationToken,
    ) -> Result<bool, CoreError> {
        let aid = account.id.clone();
        let cached_map = self
            .storage
            .run(move |s| s.load_enrichment_cache(&aid))
            .await
            .unwrap_or_default();

        let prov_ref = (!self.providers.is_empty()).then_some(&*self.providers);
        let mut live_keys = Vec::with_capacity(notifications.len());
        let mut misses = Vec::new();
        for n in notifications.iter_mut() {
            let ts_key = n.updated_at.to_rfc3339();
            live_keys.push((n.id.clone(), ts_key.clone()));
            if !matches_base_filters_with_providers(n, filters, prov_ref) {
                continue;
            }
            if let Some(cached_subj) = cached_map.get(&(n.id.clone(), ts_key)) {
                n.subject = cached_subj.clone();
            } else {
                misses.push(n.clone());
            }
        }

        if misses.is_empty() {
            return Ok(true);
        }

        let miss_count = misses.len();
        match adapter
            .enrich_notifications(account, auth, misses, cancel)
            .await
        {
            Ok(enriched_misses) => {
                let mut enriched_by_id: HashMap<String, Subject> =
                    HashMap::with_capacity(enriched_misses.len());
                let mut new_cache_entries = Vec::new();
                for enriched in enriched_misses {
                    if enriched.subject.enriched {
                        new_cache_entries.push((
                            enriched.id.clone(),
                            enriched.updated_at.to_rfc3339(),
                            enriched.subject.clone(),
                        ));
                        enriched_by_id.insert(enriched.id, enriched.subject);
                    }
                }
                let enriched_count = enriched_by_id.len();
                for n in notifications.iter_mut() {
                    if let Some(subj) = enriched_by_id.remove(&n.id) {
                        n.subject = subj;
                    }
                }
                if !new_cache_entries.is_empty() {
                    let aid = account.id.clone();
                    if let Err(db_err) = self
                        .storage
                        .run(move |s| {
                            s.put_enrichment_entries(&aid, &new_cache_entries, &live_keys)
                        })
                        .await
                    {
                        warn!(account = %account.id, error = %db_err, "failed to persist enrichment cache");
                    }
                }
                Ok(enriched_count >= miss_count)
            }
            Err(err) if err.kind == ErrorKind::Cancelled => Err(err),
            Err(err) => {
                warn!(account = %account.id, error = %err, "notification enrichment failed; retaining base notifications");
                Ok(false)
            }
        }
    }

    async fn handle_list_notifications_error(
        &self,
        account: &Account,
        captured_gen: u64,
        captured_epoch: u64,
        checkpoint: &SyncCheckpoint,
        fingerprint: &str,
        err: CoreError,
    ) -> CoreError {
        if err.kind == ErrorKind::Cancelled {
            return err;
        }
        let err_now = self.clock.now();
        let mut reset_deadline = None;
        if let Some(delay) = err.retry_after {
            let reset_at = err_now + chrono::Duration::seconds(delay.as_secs().cast_signed());
            reset_deadline = Some(reset_at);
            let mut updated_cp = checkpoint.clone();
            updated_cp.rate_limit_reset_at = Some(reset_at);
            let persist_lock = self.per_account_persist_lock(&account.id);
            let _persist_guard = persist_lock.lock().await;
            if self
                .state
                .is_generation_current(&account.id, captured_gen, captured_epoch)
            {
                let aid = account.id.clone();
                let fp = fingerprint.to_string();
                if let Err(db_err) = self
                    .storage
                    .run(move |s| s.upsert_sync_checkpoint(&aid, &fp, &updated_cp))
                    .await
                {
                    warn!(account = %account.id, error = %db_err, "failed to persist rate-limit checkpoint");
                }
            }
        }
        self.record_account_sync_error(account, captured_gen, captured_epoch, &err);
        self.schedule_next_poll_for_account(&account.id, err_now, reset_deadline);
        err
    }

    fn record_account_sync_error(
        &self,
        account: &Account,
        captured_gen: u64,
        captured_epoch: u64,
        err: &CoreError,
    ) {
        let transport_failure = err.kind == ErrorKind::Network && !err.is_page_error();
        self.state.commit_account_error(
            captured_gen,
            captured_epoch,
            &account.id,
            err.to_info(),
            err.sso_required,
            transport_failure,
            self.clock.now(),
        );
    }
}

struct InFlightSyncGuard<'a> {
    engine: &'a CoreEngine,
    id: AccountId,
    completed: bool,
}

impl Drop for InFlightSyncGuard<'_> {
    fn drop(&mut self) {
        if self.completed {
            return;
        }
        let mut inflight = self.engine.lock_in_flight_syncs();
        if let Some(entry) = inflight.remove(&self.id) {
            let _ = entry.done_tx.send(Some(Err(CoreError::cancelled())));
        }
    }
}

/// Refcounted loading-flag and progress guard so overlapping `sync_all` calls never clear
/// `is_loading` / `in_progress` prematurely and dropped/cancelled futures always reset cleanly.
struct ActiveSyncGuard<'a> {
    engine: &'a CoreEngine,
    total_accounts: usize,
}

impl<'a> ActiveSyncGuard<'a> {
    fn enter(engine: &'a CoreEngine, total_accounts: usize) -> Self {
        if engine.active_syncs.fetch_add(1, Ordering::SeqCst) == 0 {
            engine.state.set_flags(None, None, Some(true), None);
        }
        Self {
            engine,
            total_accounts,
        }
    }
}

impl Drop for ActiveSyncGuard<'_> {
    fn drop(&mut self) {
        if self.engine.active_syncs.fetch_sub(1, Ordering::SeqCst) == 1 {
            self.engine.state.set_flags(None, None, Some(false), None);
            self.engine.state.update_progress(SyncProgress::new(
                false,
                self.total_accounts,
                self.total_accounts,
                None,
                self.engine.clock.now(),
            ));
        }
    }
}
