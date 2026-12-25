//! Concurrent account synchronization, conditional HTTP caching, enrichment caching,
//! and request deduplication with pending-force-refresh coalescing.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex as StdMutex};

use forgecue_adapters::{ListNotificationsOptions, ListNotificationsOutcome};
use forgecue_models::{
    Account, AccountId, AccountNotifications, CoreError, EngineStateSnapshot, ErrorKind,
    Notification, Subject, SyncProgress, matches_base_filters,
};
use tokio::sync::Semaphore;
use tokio::task::JoinSet;
use tokio_util::sync::CancellationToken;
use tracing::{debug, warn};

use super::CoreEngine;
use crate::storage::{LocalWatermark, SyncCheckpoint};

impl CoreEngine {
    /// Synchronize all enrolled accounts concurrently (bounded by `max_concurrent_requests`).
    pub async fn sync_all(
        self: &Arc<Self>,
        force_refresh: bool,
        cancel: Option<&CancellationToken>,
    ) -> Result<EngineStateSnapshot, CoreError> {
        self.ensure_not_shut_down()?;
        if !self.network.is_online() {
            self.state.set_flags(Some(false), None, Some(false), None);
            return Ok(self.state.snapshot());
        }

        let accounts = self.state.accounts();
        if accounts.is_empty() {
            self.state.set_flags(None, None, Some(false), Some(false));
            return Ok(self.state.snapshot());
        }

        let c = self.scoped_cancel(cancel);
        if c.token().is_cancelled() {
            return Err(CoreError::cancelled());
        }

        let sync_guard = ActiveSyncGuard::enter(self);
        let total = accounts.len();
        let completed = Arc::new(AtomicUsize::new(0));
        self.state.update_progress(SyncProgress {
            in_progress: true,
            completed_accounts: 0,
            total_accounts: total,
            active_account: None,
            updated_at: self.clock.now(),
        });

        let concurrency = self.state.config().settings.max_concurrent_requests.max(1);
        let sem = Arc::new(Semaphore::new(concurrency));
        let mut join_set = JoinSet::new();

        for acct in accounts {
            let engine = Arc::clone(self);
            let sem = Arc::clone(&sem);
            let token = c.token().clone();
            let completed_ref = Arc::clone(&completed);
            let id = acct.id;
            join_set.spawn(async move {
                let Ok(_permit) = sem.acquire_owned().await else {
                    return;
                };
                let _ = engine.sync_single_account(&id, force_refresh, &token).await;
                let done = completed_ref.fetch_add(1, Ordering::SeqCst) + 1;
                engine.state.update_progress(SyncProgress {
                    in_progress: done < total,
                    completed_accounts: done,
                    total_accounts: total,
                    active_account: Some(id),
                    updated_at: engine.clock.now(),
                });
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
        self.state.update_progress(SyncProgress {
            in_progress: false,
            completed_accounts: total,
            total_accounts: total,
            active_account: None,
            updated_at: self.clock.now(),
        });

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
        self.sync_single_account(account_id, force_refresh, c.token())
            .await
    }

    async fn sync_single_account(
        &self,
        account_id: &AccountId,
        force_refresh: bool,
        cancel: &CancellationToken,
    ) -> Result<(), CoreError> {
        // Deduplicate concurrent sync requests for the same account; coalesce a forced refresh
        // that arrives while an automatic poll is already in flight.
        {
            let Ok(mut inflight) = self.in_flight_accounts.lock() else {
                return Ok(());
            };
            if !inflight.insert(account_id.clone()) {
                if force_refresh && let Ok(mut pending) = self.pending_force_refresh.lock() {
                    pending.insert(account_id.clone());
                }
                debug!(account = %account_id, force_refresh, "coalescing overlapping sync for account");
                return Ok(());
            }
        }
        let _guard = InFlightGuard {
            set: &self.in_flight_accounts,
            id: account_id.clone(),
        };

        let mut next_force = force_refresh;
        loop {
            let res = self
                .sync_single_account_once(account_id, next_force, cancel)
                .await;
            if cancel.is_cancelled() {
                return res;
            }
            let rerun_forced = self
                .pending_force_refresh
                .lock()
                .is_ok_and(|mut pending| pending.remove(account_id));
            if rerun_forced {
                next_force = true;
                continue;
            }
            return res;
        }
    }

    async fn sync_single_account_once(
        &self,
        account_id: &AccountId,
        force_refresh: bool,
        cancel: &CancellationToken,
    ) -> Result<(), CoreError> {
        let Some(account) = self.state.find_account(account_id) else {
            return Ok(());
        };
        let captured_gen = account.credential_generation;
        let sync_start_mutation_seq = self.state.current_mutation_seq();
        let cfg = self.state.config();
        let fingerprint = format!(
            "p={}:r={}:a={}:d={}",
            cfg.settings.participating,
            cfg.settings.fetch_read_notifications,
            cfg.settings.fetch_all_notifications,
            cfg.settings.detailed_notifications
        );

        let aid_cp = account_id.clone();
        let fp_cp = fingerprint.clone();
        let checkpoint = self
            .storage
            .run(move |s| s.get_sync_checkpoint(&aid_cp, &fp_cp))
            .await
            .unwrap_or_default();

        // Respect active rate-limit reset window unless forced manually
        if !force_refresh
            && let Some(reset_at) = checkpoint.rate_limit_reset_at
            && reset_at > self.clock.now()
        {
            debug!(account = %account_id, %reset_at, "skipping poll during active rate limit window");
            return Ok(());
        }

        let auth = match self.resolve_account_auth(&account).await {
            Ok(a) => a,
            Err(err) => {
                self.record_account_sync_error(&account, captured_gen, &err);
                return Err(err);
            }
        };

        let adapter = self.registry.get(account.forge)?;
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
            .list_notifications(&account, &auth, &list_opts, cancel)
            .await
        {
            Ok(o) => o,
            Err(err) => {
                if err.kind == ErrorKind::Cancelled {
                    return Err(err);
                }
                if let Some(delay) = err.retry_after {
                    let mut updated_cp = checkpoint.clone();
                    updated_cp.rate_limit_reset_at = Some(
                        self.clock.now() + chrono::Duration::seconds(delay.as_secs().cast_signed()),
                    );
                    let aid = account.id.clone();
                    let fp = fingerprint.clone();
                    if let Err(db_err) = self
                        .storage
                        .run(move |s| s.upsert_sync_checkpoint(&aid, &fp, &updated_cp))
                        .await
                    {
                        warn!(account = %account.id, error = %db_err, "failed to persist rate-limit checkpoint");
                    }
                }
                self.record_account_sync_error(&account, captured_gen, &err);
                return Err(err);
            }
        };

        let now = self.clock.now();
        match outcome {
            ListNotificationsOutcome::NotModified {
                etag,
                last_modified,
                poll_interval_secs,
                rate_limit_reset_at,
            } => {
                self.record_poll_interval(&account.id, poll_interval_secs);
                self.state
                    .commit_account_not_modified(captured_gen, &account.id, now);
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
                    .run(move |s| s.upsert_sync_checkpoint(&aid, &fp, &new_cp))
                    .await
                {
                    warn!(account = %account.id, error = %db_err, "failed to persist 304 checkpoint");
                }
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
                    && account.capabilities().detailed_enrichment
                    && !notifications.is_empty()
                {
                    self.enrich_with_cache(
                        &account,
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

                // Reconcile local read/dismiss watermarks (for LocalWatermark sources and any
                // hybrid server sources with local-only items).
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

                let bucket = AccountNotifications {
                    account_id: account.id.clone(),
                    forge: account.forge,
                    hostname: account.hostname.clone(),
                    account_login: account.user.login.clone(),
                    notifications,
                    error: None,
                    sso_required,
                    transport_failure: false,
                    synced_at: Some(now),
                };

                // Atomic generation-checked commit into authoritative StateStore
                if let Some(final_list) =
                    self.state
                        .commit_account_sync(captured_gen, sync_start_mutation_seq, bucket)
                {
                    let aid = account.id.clone();
                    // Omit conditional validators when enrichment failed or was incomplete so
                    // the next sync retries enrichment instead of getting pinned on HTTP 304.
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
                } else {
                    debug!(
                        account = %account.id,
                        captured_gen,
                        "discarded stale sync result after account removal or credential rotation"
                    );
                }

                Ok(())
            }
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

        // Collect live keys over ALL fetched notifications so temporary filter toggles do not
        // prematurely evict cached enrichment rows for filtered-out threads.
        let mut live_keys = Vec::with_capacity(notifications.len());
        let mut misses = Vec::new();
        for n in notifications.iter_mut() {
            let ts_key = n.updated_at.to_rfc3339();
            live_keys.push((n.id.clone(), ts_key.clone()));
            if !matches_base_filters(n, filters) {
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

    fn record_account_sync_error(&self, account: &Account, captured_gen: u64, err: &CoreError) {
        let transport_failure = err.kind == ErrorKind::Network && !err.is_page_error;
        self.state.commit_account_error(
            captured_gen,
            &account.id,
            err.to_info(),
            err.sso_required,
            transport_failure,
            self.clock.now(),
        );
    }
}

/// Apply locally persisted read/dismiss watermarks to incoming notifications.
///
/// Rules:
/// - If `dismissed_updated_at >= n.updated_at`: item remains dismissed and is excluded.
/// - Else if `read_updated_at >= n.updated_at`: item is marked `unread = false` (and excluded
///   unless `fetch_read_notifications` is enabled).
/// - Else (`n.updated_at` advanced strictly past both watermarks, or unseen): item surfaces unread!
pub(crate) fn apply_local_watermarks(
    notifications: Vec<Notification>,
    watermarks: &HashMap<String, LocalWatermark>,
    fetch_read_notifications: bool,
) -> Vec<Notification> {
    let mut out = Vec::with_capacity(notifications.len());
    for mut n in notifications {
        if let Some(wm) = watermarks.get(&n.id) {
            if wm.dismissed_updated_at.is_some_and(|d| d >= n.updated_at) {
                continue;
            }
            if wm.read_updated_at.is_some_and(|r| r >= n.updated_at) {
                n.unread = false;
                if !fetch_read_notifications {
                    continue;
                }
            }
        }
        out.push(n);
    }
    out
}

struct InFlightGuard<'a> {
    set: &'a StdMutex<HashSet<AccountId>>,
    id: AccountId,
}

impl Drop for InFlightGuard<'_> {
    fn drop(&mut self) {
        if let Ok(mut guard) = self.set.lock() {
            guard.remove(&self.id);
        }
    }
}

/// Refcounted loading-flag guard so overlapping `sync_all` calls never clear `is_loading` early
/// and cancellation/panic always restores `is_loading = false`.
struct ActiveSyncGuard<'a> {
    engine: &'a CoreEngine,
}

impl<'a> ActiveSyncGuard<'a> {
    fn enter(engine: &'a CoreEngine) -> Self {
        if engine.active_syncs.fetch_add(1, Ordering::SeqCst) == 0 {
            engine.state.set_flags(None, None, Some(true), None);
        }
        Self { engine }
    }
}

impl Drop for ActiveSyncGuard<'_> {
    fn drop(&mut self) {
        if self.engine.active_syncs.fetch_sub(1, Ordering::SeqCst) == 1 {
            self.engine.state.set_flags(None, None, Some(false), None);
        }
    }
}
