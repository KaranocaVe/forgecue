//! Single authoritative state owner with monotonic revisions, epoch guards,
//! race-free snapshot+subscription handshakes, and bounded backpressure.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, RwLock};

use chrono::{DateTime, Utc};
use forgecue_models::{
    Account, AccountId, AccountNotifications, ActionFailure, ConfigStatus, ErrorInfo,
    EventStreamItem, ForgeCueConfig, InboxStatus, InboxStatusInput, Notification,
    NotificationActionKind, ReviewRequestType, StateEvent, SyncProgress, deduplicate_notifications,
    derive_global_error, derive_inbox_status, diff_cleared_notification_keys,
    diff_new_notifications, matches_base_filters, matches_detailed_filters, stabilize_order,
};
use tokio::sync::{broadcast, watch};
use tokio_util::sync::CancellationToken;

/// Default bounded capacity for reliable state-change broadcast subscribers.
pub const DEFAULT_EVENT_CHANNEL_CAPACITY: usize = 256;

/// Reliable subscriber stream paired with explicit lag -> `ResyncRequired` signaling.
pub struct EventSubscription {
    rx: broadcast::Receiver<StateEvent>,
    state: Arc<StateStore>,
    min_revision_exclusive: u64,
    cancel: CancellationToken,
}

impl EventSubscription {
    /// Receive the next state event (or `ResyncRequired` if consumer lagged behind the bounded queue).
    ///
    /// Automatically skips any buffered event with `revision <= initial_snapshot.revision`
    /// so `subscribe_with_snapshot()` is race-free and duplicate-free.
    pub async fn recv(&mut self) -> Option<EventStreamItem> {
        loop {
            tokio::select! {
                () = self.cancel.cancelled() => return None,
                msg = self.rx.recv() => {
                    match msg {
                        Ok(event) => {
                            if event.revision() <= self.min_revision_exclusive {
                                continue;
                            }
                            return Some(EventStreamItem::Event(event));
                        }
                        Err(broadcast::error::RecvError::Lagged(_)) => {
                            let latest = self.state.revision();
                            self.min_revision_exclusive = latest;
                            return Some(EventStreamItem::ResyncRequired {
                                latest_revision: latest,
                            });
                        }
                        Err(broadcast::error::RecvError::Closed) => return None,
                    }
                }
            }
        }
    }

    /// Cancel this subscription immediately.
    pub fn cancel(&self) {
        self.cancel.cancel();
    }
}

struct InnerState {
    revision: u64,
    is_online: bool,
    is_paused: bool,
    is_loading: bool,
    is_recovering: bool,
    config: ForgeCueConfig,
    config_status: ConfigStatus,
    accounts: Vec<Account>,
    account_notifications: Vec<AccountNotifications>,
    local_account_filters: Vec<AccountId>,
    /// Failure map keyed by `<account_id>:<notification_id>`.
    action_failures: HashMap<String, ActionFailure>,
    /// Per-account credential generation to drop stale responses after delete/re-auth.
    credential_generations: HashMap<AccountId, u64>,
    /// Per-thread monotonic mutation epoch to prevent older in-flight syncs from
    /// resurrecting a notification a user just marked read/done/unsubscribed.
    mutation_epochs: HashMap<(AccountId, String), u64>,
    /// Preserved review-request classifications across error polls (`(account_id, thread_id) -> types`).
    carried_review_requests: HashMap<(AccountId, String), Vec<ReviewRequestType>>,
    global_mutation_seq: u64,
    has_completed_initial_sync: bool,
    last_sync_at: Option<DateTime<Utc>>,
}

/// Authoritative in-memory state coordinator.
///
/// Invariants:
/// - `RwLock` guards are NEVER held across `.await` points.
/// - Every visible mutation increments `revision` monotonically.
/// - Stale sync outputs (older `credential_generation` or pre-mutation `sync_epoch`)
///   cannot overwrite newer local or re-authenticated state.
pub struct StateStore {
    inner: RwLock<InnerState>,
    events_tx: broadcast::Sender<StateEvent>,
    progress_tx: watch::Sender<SyncProgress>,
}

impl std::fmt::Debug for StateStore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("StateStore")
            .field("revision", &self.revision())
            .finish()
    }
}

impl StateStore {
    pub fn new(
        config: ForgeCueConfig,
        config_status: ConfigStatus,
        accounts: Vec<Account>,
        local_account_filters: Vec<AccountId>,
        initial_buckets: Vec<AccountNotifications>,
        event_capacity: usize,
    ) -> Arc<Self> {
        let cap = event_capacity.max(8);
        let (events_tx, _) = broadcast::channel(cap);
        let (progress_tx, _) = watch::channel(SyncProgress::default());

        let mut credential_generations = HashMap::with_capacity(accounts.len());
        for acct in &accounts {
            credential_generations.insert(acct.id.clone(), acct.credential_generation);
        }

        let inner = InnerState {
            revision: 1,
            is_online: true,
            is_paused: false,
            is_loading: false,
            is_recovering: false,
            config,
            config_status,
            accounts,
            account_notifications: initial_buckets,
            local_account_filters,
            action_failures: HashMap::new(),
            credential_generations,
            mutation_epochs: HashMap::new(),
            carried_review_requests: HashMap::new(),
            global_mutation_seq: 0,
            has_completed_initial_sync: false,
            last_sync_at: None,
        };

        Arc::new(Self {
            inner: RwLock::new(inner),
            events_tx,
            progress_tx,
        })
    }

    pub fn revision(&self) -> u64 {
        self.inner.read().map_or(0, |g| g.revision)
    }

    pub fn current_mutation_seq(&self) -> u64 {
        self.inner.read().map_or(0, |g| g.global_mutation_seq)
    }

    pub fn credential_generation(&self, account_id: &AccountId) -> Option<u64> {
        self.inner
            .read()
            .ok()
            .and_then(|g| g.credential_generations.get(account_id).copied())
    }

    pub fn config(&self) -> ForgeCueConfig {
        self.inner
            .read()
            .map_or_else(|_| ForgeCueConfig::default(), |g| g.config.clone())
    }

    pub fn local_account_filters(&self) -> Vec<AccountId> {
        self.inner
            .read()
            .map_or_else(|_| Vec::new(), |g| g.local_account_filters.clone())
    }

    pub fn accounts(&self) -> Vec<Account> {
        self.inner
            .read()
            .map_or_else(|_| Vec::new(), |g| g.accounts.clone())
    }

    pub fn find_account(&self, account_id: &AccountId) -> Option<Account> {
        self.inner
            .read()
            .ok()
            .and_then(|g| g.accounts.iter().find(|a| &a.id == account_id).cloned())
    }

    pub fn find_notification(
        &self,
        account_id: &AccountId,
        notification_id: &str,
    ) -> Option<Notification> {
        self.inner.read().ok().and_then(|g| {
            g.account_notifications
                .iter()
                .find(|b| &b.account_id == account_id)
                .and_then(|b| {
                    b.notifications
                        .iter()
                        .find(|n| n.id == notification_id)
                        .cloned()
                })
        })
    }

    /// Capture an immutable point-in-time snapshot of all engine state.
    pub fn snapshot(&self) -> forgecue_models::EngineStateSnapshot {
        let Ok(g) = self.inner.read() else {
            return forgecue_models::EngineStateSnapshot {
                revision: 0,
                status: InboxStatus::Error,
                is_online: false,
                is_paused: false,
                is_recovering: false,
                global_error: Some(ErrorInfo::new(
                    forgecue_models::ErrorKind::Unknown,
                    "state lock poisoned",
                )),
                accounts: Vec::new(),
                account_notifications: Vec::new(),
                total_count: 0,
                unread_count: 0,
                action_failures: Vec::new(),
                config_status: ConfigStatus {
                    path: String::new(),
                    valid: false,
                    read_only: true,
                    newer_schema: false,
                    error: Some("state lock poisoned".to_string()),
                },
                last_sync_at: None,
            };
        };

        let status = derive_inbox_status(
            InboxStatusInput {
                is_online: g.is_online,
                is_loading: g.is_loading,
                is_paused: g.is_paused,
                is_recovering: g.is_recovering,
            },
            &g.account_notifications,
        );
        let global_error = derive_global_error(status, &g.account_notifications);
        let (total_count, unread_count) = count_filtered(&g.account_notifications, &g.config);

        forgecue_models::EngineStateSnapshot {
            revision: g.revision,
            status,
            is_online: g.is_online,
            is_paused: g.is_paused,
            is_recovering: g.is_recovering,
            global_error,
            accounts: g.accounts.clone(),
            account_notifications: g.account_notifications.clone(),
            total_count,
            unread_count,
            action_failures: g.action_failures.values().cloned().collect(),
            config_status: g.config_status.clone(),
            last_sync_at: g.last_sync_at,
        }
    }

    /// Race-free handshake: subscribes BEFORE taking the initial snapshot so zero events
    /// can slip between snapshot capture and live delivery, and already-reflected events are skipped.
    pub fn subscribe_with_snapshot(
        self: &Arc<Self>,
        cancel: CancellationToken,
    ) -> (forgecue_models::EngineStateSnapshot, EventSubscription) {
        let rx = self.events_tx.subscribe();
        let snap = self.snapshot();
        let sub = EventSubscription {
            rx,
            state: Arc::clone(self),
            min_revision_exclusive: snap.revision,
            cancel,
        };
        (snap, sub)
    }

    /// Subscribe to latest-wins coalescing sync progress updates.
    pub fn subscribe_progress(&self) -> watch::Receiver<SyncProgress> {
        self.progress_tx.subscribe()
    }

    pub fn update_progress(&self, progress: SyncProgress) {
        let _ = self.progress_tx.send(progress);
    }

    pub fn emit_started(&self) -> u64 {
        let rev = self.bump_revision();
        let _ = self
            .events_tx
            .send(StateEvent::EngineStarted { revision: rev });
        rev
    }

    pub fn emit_stopped(&self) -> u64 {
        let rev = self.bump_revision();
        let _ = self
            .events_tx
            .send(StateEvent::EngineStopped { revision: rev });
        rev
    }

    fn bump_revision(&self) -> u64 {
        if let Ok(mut g) = self.inner.write() {
            g.revision += 1;
            g.revision
        } else {
            0
        }
    }

    pub fn set_flags(
        &self,
        is_online: Option<bool>,
        is_paused: Option<bool>,
        is_loading: Option<bool>,
        is_recovering: Option<bool>,
    ) {
        let event = {
            let Ok(mut g) = self.inner.write() else {
                return;
            };
            let mut changed = false;
            if let Some(v) = is_online
                && g.is_online != v
            {
                g.is_online = v;
                changed = true;
            }
            if let Some(v) = is_paused
                && g.is_paused != v
            {
                g.is_paused = v;
                changed = true;
            }
            if let Some(v) = is_loading
                && g.is_loading != v
            {
                g.is_loading = v;
                changed = true;
            }
            if let Some(v) = is_recovering
                && g.is_recovering != v
            {
                g.is_recovering = v;
                changed = true;
            }
            if !changed {
                return;
            }
            g.revision += 1;
            let status = derive_inbox_status(
                InboxStatusInput {
                    is_online: g.is_online,
                    is_loading: g.is_loading,
                    is_paused: g.is_paused,
                    is_recovering: g.is_recovering,
                },
                &g.account_notifications,
            );
            let global_error = derive_global_error(status, &g.account_notifications);
            StateEvent::StatusChanged {
                revision: g.revision,
                status,
                is_online: g.is_online,
                is_paused: g.is_paused,
                global_error,
            }
        };
        let _ = self.events_tx.send(event);
    }

    pub fn set_config(&self, config: ForgeCueConfig, status: ConfigStatus) {
        let event = {
            let Ok(mut g) = self.inner.write() else {
                return;
            };
            g.config = config;
            g.config_status = status.clone();
            g.revision += 1;
            StateEvent::ConfigChanged {
                revision: g.revision,
                status,
            }
        };
        let _ = self.events_tx.send(event);
    }

    pub fn set_local_account_filters(&self, ids: Vec<AccountId>) {
        let event = {
            let Ok(mut g) = self.inner.write() else {
                return;
            };
            g.local_account_filters = ids;
            g.revision += 1;
            let (total_count, unread_count) = count_filtered(&g.account_notifications, &g.config);
            StateEvent::NotificationsUpdated {
                revision: g.revision,
                account_id: None,
                total_count,
                unread_count,
            }
        };
        let _ = self.events_tx.send(event);
    }

    /// Add or replace an enrolled account (bumping `credential_generation` so any in-flight
    /// sync from the old token is cleanly discarded).
    pub fn upsert_account(&self, mut account: Account) -> Account {
        let (stored, events) = {
            let Ok(mut g) = self.inner.write() else {
                return account;
            };
            if let Some(existing) = g.accounts.iter_mut().find(|a| a.id == account.id) {
                account.position = existing.position;
                account.credential_generation = existing.credential_generation + 1;
                *existing = account.clone();
            } else {
                account.position = g.accounts.len();
                account.credential_generation = g
                    .credential_generations
                    .get(&account.id)
                    .copied()
                    .unwrap_or(0)
                    + 1;
                g.accounts.push(account.clone());
            }
            g.credential_generations
                .insert(account.id.clone(), account.credential_generation);

            // Clear stale SSO warning or old errors for replaced account
            if let Some(bucket) = g
                .account_notifications
                .iter_mut()
                .find(|b| b.account_id == account.id)
            {
                bucket.sso_required = false;
                bucket.error = None;
                bucket.transport_failure = false;
                bucket.account_login.clone_from(&account.user.login);
            } else {
                g.account_notifications.push(AccountNotifications {
                    account_id: account.id.clone(),
                    forge: account.forge,
                    hostname: account.hostname.clone(),
                    account_login: account.user.login.clone(),
                    notifications: Vec::new(),
                    error: None,
                    sso_required: false,
                    transport_failure: false,
                    synced_at: None,
                });
            }

            g.revision += 1;
            let ev = StateEvent::AccountsChanged {
                revision: g.revision,
                account_ids: g.accounts.iter().map(|a| a.id.clone()).collect(),
            };
            (account, vec![ev])
        };

        for ev in events {
            let _ = self.events_tx.send(ev);
        }
        stored
    }

    /// Remove an account, bumping generation / clearing notifications, failures, and local filters.
    pub fn remove_account(&self, account_id: &AccountId) -> bool {
        let events = {
            let Ok(mut g) = self.inner.write() else {
                return false;
            };
            let before = g.accounts.len();
            g.accounts.retain(|a| &a.id != account_id);
            if g.accounts.len() == before {
                return false;
            }
            for (idx, acct) in g.accounts.iter_mut().enumerate() {
                acct.position = idx;
            }
            g.credential_generations.remove(account_id);
            g.account_notifications
                .retain(|b| &b.account_id != account_id);
            g.local_account_filters.retain(|id| id != account_id);
            let prefix = format!("{}:", account_id.as_str());
            g.action_failures.retain(|k, _| !k.starts_with(&prefix));
            g.mutation_epochs.retain(|(aid, _), _| aid != account_id);
            g.carried_review_requests
                .retain(|(aid, _), _| aid != account_id);

            g.revision += 1;
            let rev1 = g.revision;
            let ids: Vec<AccountId> = g.accounts.iter().map(|a| a.id.clone()).collect();
            let (total_count, unread_count) = count_filtered(&g.account_notifications, &g.config);
            g.revision += 1;
            let rev2 = g.revision;
            vec![
                StateEvent::AccountsChanged {
                    revision: rev1,
                    account_ids: ids,
                },
                StateEvent::NotificationsUpdated {
                    revision: rev2,
                    account_id: Some(account_id.clone()),
                    total_count,
                    unread_count,
                },
            ]
        };

        for ev in events {
            let _ = self.events_tx.send(ev);
        }
        true
    }

    /// Reorder accounts (e.g., promote an account to index 0 primary).
    pub fn set_primary_account(&self, account_id: &AccountId) -> Option<Vec<AccountId>> {
        let (ordered, ev) = {
            let Ok(mut g) = self.inner.write() else {
                return None;
            };
            let pos = g.accounts.iter().position(|a| &a.id == account_id)?;
            let acct = g.accounts.remove(pos);
            g.accounts.insert(0, acct);
            for (idx, a) in g.accounts.iter_mut().enumerate() {
                a.position = idx;
            }
            if let Some(bpos) = g
                .account_notifications
                .iter()
                .position(|b| &b.account_id == account_id)
            {
                let bucket = g.account_notifications.remove(bpos);
                g.account_notifications.insert(0, bucket);
            }
            let ordered: Vec<AccountId> = g.accounts.iter().map(|a| a.id.clone()).collect();
            g.revision += 1;
            let ev = StateEvent::AccountsChanged {
                revision: g.revision,
                account_ids: ordered.clone(),
            };
            (ordered, ev)
        };
        let _ = self.events_tx.send(ev);
        Some(ordered)
    }

    /// Commit synchronized results for one account if and only if its `credential_generation`
    /// still matches. Any thread mutated locally AFTER `sync_started_mutation_seq` is protected
    /// from being overwritten/resurrected by the stale sync payload.
    ///
    /// Returns `Some(final_notifications)` if committed, or `None` if discarded as stale.
    pub fn commit_account_sync(
        &self,
        expected_generation: u64,
        sync_started_mutation_seq: u64,
        mut incoming: AccountNotifications,
    ) -> Option<Vec<Notification>> {
        let (committed, events) = {
            let Ok(mut g) = self.inner.write() else {
                return None;
            };

            // 1. Guard: account still exists & credential generation matches!
            let current_gen = g
                .credential_generations
                .get(&incoming.account_id)
                .copied()?;
            if current_gen != expected_generation {
                return None;
            }

            let prev_buckets = g.account_notifications.clone();

            // 2. Carry forward review-request classification across polls (exact Gitify behavior)
            if incoming.error.is_none() {
                let mut deduped = deduplicate_notifications(incoming.notifications);
                for n in &mut deduped {
                    let key = (incoming.account_id.clone(), n.id.clone());
                    if !n.subject.review_requested.is_empty() {
                        g.carried_review_requests
                            .insert(key, n.subject.review_requested.clone());
                    } else if n.reason == forgecue_models::NotificationReason::ReviewRequested
                        && let Some(prev_reqs) = g.carried_review_requests.get(&key)
                    {
                        n.subject.review_requested.clone_from(prev_reqs);
                    }
                }

                // 3. Guard against stale sync overwriting concurrent local user mutations
                let existing_by_id: HashMap<String, Notification> = g
                    .account_notifications
                    .iter()
                    .find(|b| b.account_id == incoming.account_id)
                    .map(|b| {
                        b.notifications
                            .iter()
                            .map(|n| (n.id.clone(), n.clone()))
                            .collect()
                    })
                    .unwrap_or_default();

                let mut reconciled = Vec::with_capacity(deduped.len());
                for n in deduped {
                    let mkey = (incoming.account_id.clone(), n.id.clone());
                    let mutated_after_sync_start = g
                        .mutation_epochs
                        .get(&mkey)
                        .is_some_and(|&ep| ep > sync_started_mutation_seq);
                    if mutated_after_sync_start {
                        // Preserve the local post-mutation state (if removed locally, drop it;
                        // if kept as read, keep the read version).
                        if let Some(local_n) = existing_by_id.get(&n.id) {
                            reconciled.push(local_n.clone());
                        }
                    } else {
                        reconciled.push(n);
                    }
                }
                incoming.notifications = reconciled;
            }

            // 4. Replace bucket in account order
            if let Some(slot) = g
                .account_notifications
                .iter_mut()
                .find(|b| b.account_id == incoming.account_id)
            {
                *slot = incoming.clone();
            } else {
                g.account_notifications.push(incoming.clone());
            }

            let group_by = g.config.ui.group_by;
            stabilize_order(&mut g.account_notifications, group_by);

            // Prune action failures for threads no longer in unfiltered cache
            let live_keys: HashSet<String> = g
                .account_notifications
                .iter()
                .flat_map(|b| b.notifications.iter())
                .map(Notification::composite_key)
                .collect();
            g.action_failures.retain(|k, _| live_keys.contains(k));

            let now = incoming.synced_at.unwrap_or_else(Utc::now);
            g.last_sync_at = Some(now);

            // Compute new-notification alerts (filtered!) & cleared OS notifications
            let suppress_initial = !g.has_completed_initial_sync;
            if incoming.error.is_none() {
                g.has_completed_initial_sync = true;
            }

            let raw_new =
                diff_new_notifications(&prev_buckets, &g.account_notifications, suppress_initial);
            let filtered_new: Vec<Notification> = raw_new
                .into_iter()
                .filter(|n| {
                    matches_base_filters(n, &g.config.filters)
                        && matches_detailed_filters(
                            n,
                            &g.config.filters,
                            g.config.settings.detailed_notifications,
                        )
                })
                .collect();

            let cleared_keys =
                diff_cleared_notification_keys(&prev_buckets, &g.account_notifications);

            let mut events = Vec::new();
            let (total_count, unread_count) = count_filtered(&g.account_notifications, &g.config);
            g.revision += 1;
            events.push(StateEvent::NotificationsUpdated {
                revision: g.revision,
                account_id: Some(incoming.account_id.clone()),
                total_count,
                unread_count,
            });
            if !filtered_new.is_empty() {
                g.revision += 1;
                events.push(StateEvent::NewNotificationsArrived {
                    revision: g.revision,
                    notifications: filtered_new,
                });
            }
            if !cleared_keys.is_empty() {
                g.revision += 1;
                events.push(StateEvent::NotificationsCleared {
                    revision: g.revision,
                    composite_keys: cleared_keys,
                });
            }

            let final_list = g
                .account_notifications
                .iter()
                .find(|b| b.account_id == incoming.account_id)
                .map(|b| b.notifications.clone())
                .unwrap_or_default();

            (final_list, events)
        };

        for ev in events {
            let _ = self.events_tx.send(ev);
        }
        Some(committed)
    }

    /// Record a successful `304 Not Modified` poll for an account: clears any transient error
    /// state, updates `synced_at` / `last_sync_at`, marks initial sync complete, and optionally
    /// restores persisted notifications when recovering from an earlier failed poll.
    pub fn commit_account_not_modified(
        &self,
        expected_generation: u64,
        account_id: &AccountId,
        synced_at: DateTime<Utc>,
        restored_notifications: Option<Vec<Notification>>,
    ) -> bool {
        let events = {
            let Ok(mut g) = self.inner.write() else {
                return false;
            };
            let Some(&current_gen) = g.credential_generations.get(account_id) else {
                return false;
            };
            if current_gen != expected_generation {
                return false;
            }

            let mut changed = false;
            if let Some(slot) = g
                .account_notifications
                .iter_mut()
                .find(|b| &b.account_id == account_id)
            {
                if slot.error.is_some() || slot.transport_failure {
                    slot.error = None;
                    slot.transport_failure = false;
                    if let Some(restored) = restored_notifications {
                        slot.notifications = restored;
                    }
                    changed = true;
                }
                slot.synced_at = Some(synced_at);
            }

            g.last_sync_at = Some(synced_at);
            g.has_completed_initial_sync = true;

            if changed {
                let group_by = g.config.ui.group_by;
                stabilize_order(&mut g.account_notifications, group_by);
                let (total_count, unread_count) =
                    count_filtered(&g.account_notifications, &g.config);
                g.revision += 1;
                vec![StateEvent::NotificationsUpdated {
                    revision: g.revision,
                    account_id: Some(account_id.clone()),
                    total_count,
                    unread_count,
                }]
            } else {
                Vec::new()
            }
        };

        for ev in events {
            let _ = self.events_tx.send(ev);
        }
        true
    }

    pub fn account_has_error(&self, account_id: &AccountId) -> bool {
        self.inner.read().is_ok_and(|g| {
            g.account_notifications
                .iter()
                .find(|b| &b.account_id == account_id)
                .is_some_and(|b| b.error.is_some())
        })
    }

    /// Apply a completed local notification action (read / done / unsubscribe) respecting
    /// `delay_notification_state` and `fetch_read_notifications`, advancing per-thread mutation epochs.
    pub fn apply_action_succeeded(
        &self,
        account_id: &AccountId,
        notification_ids: &[String],
    ) -> Vec<Notification> {
        let (remaining, events) = {
            let Ok(mut g) = self.inner.write() else {
                return Vec::new();
            };

            let remove_from_list = !g.config.settings.delay_notification_state
                && !g.config.settings.fetch_read_notifications;

            g.global_mutation_seq += 1;
            let epoch = g.global_mutation_seq;
            let target_set: HashSet<&str> = notification_ids.iter().map(String::as_str).collect();
            let mut cleared_keys = Vec::new();

            for nid in notification_ids {
                g.mutation_epochs
                    .insert((account_id.clone(), nid.clone()), epoch);
                let ckey = format!("{}:{nid}", account_id.as_str());
                g.action_failures.remove(&ckey);
                cleared_keys.push(ckey);
            }

            let mut remaining = Vec::new();
            if let Some(bucket) = g
                .account_notifications
                .iter_mut()
                .find(|b| &b.account_id == account_id)
            {
                if remove_from_list {
                    bucket
                        .notifications
                        .retain(|n| !target_set.contains(n.id.as_str()));
                } else {
                    for n in &mut bucket.notifications {
                        if target_set.contains(n.id.as_str()) {
                            n.unread = false;
                        }
                    }
                }
                remaining.clone_from(&bucket.notifications);
            }

            let (total_count, unread_count) = count_filtered(&g.account_notifications, &g.config);
            g.revision += 1;
            let rev1 = g.revision;
            let mut events = vec![StateEvent::NotificationsUpdated {
                revision: rev1,
                account_id: Some(account_id.clone()),
                total_count,
                unread_count,
            }];
            if !cleared_keys.is_empty() {
                g.revision += 1;
                events.push(StateEvent::NotificationsCleared {
                    revision: g.revision,
                    composite_keys: cleared_keys,
                });
            }
            (remaining, events)
        };

        for ev in events {
            let _ = self.events_tx.send(ev);
        }
        remaining
    }

    /// Record a failed notification action for hover/CLI error reporting.
    pub fn record_action_failure(
        &self,
        account_id: &AccountId,
        notification_id: &str,
        action: NotificationActionKind,
        error: ErrorInfo,
    ) {
        let ev = {
            let Ok(mut g) = self.inner.write() else {
                return;
            };
            let failure = ActionFailure {
                account_id: account_id.as_str().to_string(),
                notification_id: notification_id.to_string(),
                action,
                error,
            };
            let key = format!("{}:{notification_id}", account_id.as_str());
            g.action_failures.insert(key, failure.clone());
            g.revision += 1;
            StateEvent::ActionFailed {
                revision: g.revision,
                failure,
            }
        };
        let _ = self.events_tx.send(ev);
    }

    /// Wipe all runtime account & notification state (for Full Reset).
    pub fn clear_all(&self) {
        let events = {
            let Ok(mut g) = self.inner.write() else {
                return;
            };
            g.accounts.clear();
            g.account_notifications.clear();
            g.local_account_filters.clear();
            g.action_failures.clear();
            g.credential_generations.clear();
            g.mutation_epochs.clear();
            g.carried_review_requests.clear();
            g.has_completed_initial_sync = false;
            g.last_sync_at = None;
            g.revision += 1;
            let r1 = g.revision;
            g.revision += 1;
            let r2 = g.revision;
            vec![
                StateEvent::AccountsChanged {
                    revision: r1,
                    account_ids: Vec::new(),
                },
                StateEvent::NotificationsUpdated {
                    revision: r2,
                    account_id: None,
                    total_count: 0,
                    unread_count: 0,
                },
            ]
        };
        for ev in events {
            let _ = self.events_tx.send(ev);
        }
    }
}

fn count_filtered(buckets: &[AccountNotifications], cfg: &ForgeCueConfig) -> (usize, usize) {
    let mut total = 0usize;
    let mut unread = 0usize;
    for b in buckets {
        for n in &b.notifications {
            if matches_base_filters(n, &cfg.filters)
                && matches_detailed_filters(n, &cfg.filters, cfg.settings.detailed_notifications)
            {
                total += 1;
                if n.unread {
                    unread += 1;
                }
            }
        }
    }
    (total, unread)
}

#[cfg(test)]
mod tests {
    use forgecue_models::{
        AuthMethod, AuthenticatedUser, ForgeKind, NotificationReason, PlatformKind, Repository,
        RepositoryOwner, Subject, SubjectType, UserType,
    };
    use url::Url;

    use super::*;

    fn mk_account(uid: &str) -> Account {
        Account {
            id: AccountId::generate(
                ForgeKind::GitHub,
                "github.com",
                uid,
                AuthMethod::PersonalAccessToken,
            ),
            forge: ForgeKind::GitHub,
            method: AuthMethod::PersonalAccessToken,
            platform: PlatformKind::GitHubCloud,
            hostname: "github.com".to_string(),
            version: None,
            client_id: None,
            username: None,
            cli_identity: None,
            user: AuthenticatedUser {
                id: uid.to_string(),
                login: format!("u{uid}"),
                name: None,
                avatar_url: None,
            },
            scopes: vec![],
            credential_generation: 1,
            position: 0,
            created_at: Utc::now(),
            last_refreshed_at: None,
        }
    }

    fn mk_notif(account_id: &AccountId, id: &str) -> Notification {
        Notification {
            id: id.to_string(),
            account_id: account_id.clone(),
            forge: ForgeKind::GitHub,
            unread: true,
            updated_at: Utc::now(),
            reason: NotificationReason::Mention,
            subject: Subject::base(format!("N {id}"), SubjectType::Issue, None, None),
            repository: Repository {
                name: "r".to_string(),
                full_name: "o/r".to_string(),
                html_url: Url::parse("https://github.com/o/r").expect("url"),
                owner: RepositoryOwner {
                    login: "o".to_string(),
                    avatar_url: None,
                    user_type: UserType::Organization,
                },
            },
            order: 0,
            forge_metadata: None,
        }
    }

    #[test]
    fn stale_sync_from_removed_or_reauthed_account_is_discarded() {
        let store = StateStore::new(
            ForgeCueConfig::default(),
            ConfigStatus {
                path: String::new(),
                valid: true,
                read_only: false,
                newer_schema: false,
                error: None,
            },
            vec![],
            vec![],
            vec![],
            32,
        );
        let acct = store.upsert_account(mk_account("1"));
        let gen1 = acct.credential_generation;

        // Re-authenticate -> bumps generation to gen2
        let acct2 = store.upsert_account(mk_account("1"));
        assert!(acct2.credential_generation > gen1);

        // Stale sync returning with gen1 MUST be rejected
        let stale = AccountNotifications {
            account_id: acct.id.clone(),
            forge: ForgeKind::GitHub,
            hostname: "github.com".to_string(),
            account_login: "u1".to_string(),
            notifications: vec![mk_notif(&acct.id, "t1")],
            error: None,
            sso_required: false,
            transport_failure: false,
            synced_at: Some(Utc::now()),
        };
        assert!(store.commit_account_sync(gen1, 0, stale.clone()).is_none());
        assert_eq!(store.snapshot().total_count, 0);

        // Sync with gen2 succeeds
        assert!(
            store
                .commit_account_sync(acct2.credential_generation, 0, stale)
                .is_some()
        );
        assert_eq!(store.snapshot().total_count, 1);

        // Delete account -> subsequent commit rejected
        assert!(store.remove_account(&acct.id));
        let after_del = AccountNotifications {
            account_id: acct.id.clone(),
            forge: ForgeKind::GitHub,
            hostname: "github.com".to_string(),
            account_login: "u1".to_string(),
            notifications: vec![mk_notif(&acct.id, "t2")],
            error: None,
            sso_required: false,
            transport_failure: false,
            synced_at: Some(Utc::now()),
        };
        assert!(
            store
                .commit_account_sync(acct2.credential_generation, 0, after_del)
                .is_none()
        );
    }

    #[test]
    fn concurrent_user_mark_read_is_not_overwritten_by_older_sync() {
        let store = StateStore::new(
            ForgeCueConfig::default(),
            ConfigStatus {
                path: String::new(),
                valid: true,
                read_only: false,
                newer_schema: false,
                error: None,
            },
            vec![],
            vec![],
            vec![],
            32,
        );
        let acct = store.upsert_account(mk_account("7"));
        let bucket = AccountNotifications {
            account_id: acct.id.clone(),
            forge: ForgeKind::GitHub,
            hostname: "github.com".to_string(),
            account_login: "u7".to_string(),
            notifications: vec![mk_notif(&acct.id, "t1"), mk_notif(&acct.id, "t2")],
            error: None,
            sso_required: false,
            transport_failure: false,
            synced_at: Some(Utc::now()),
        };
        store
            .commit_account_sync(acct.credential_generation, 0, bucket.clone())
            .expect("initial");

        // Sync #2 starts BEFORE user marks t1 as read
        let sync2_start_seq = store.current_mutation_seq();

        // User marks t1 as read while sync #2 is in flight
        store.apply_action_succeeded(&acct.id, &["t1".to_string()]);
        assert_eq!(store.snapshot().total_count, 1);

        // Sync #2 finishes with old response containing t1 + t2 -> t1 must NOT resurrect!
        let final_list = store
            .commit_account_sync(acct.credential_generation, sync2_start_seq, bucket)
            .expect("commit");
        assert_eq!(final_list.len(), 1);
        assert_eq!(final_list[0].id, "t2");
    }

    #[tokio::test]
    async fn slow_consumer_receives_resync_required_on_lag() {
        let store = StateStore::new(
            ForgeCueConfig::default(),
            ConfigStatus {
                path: String::new(),
                valid: true,
                read_only: false,
                newer_schema: false,
                error: None,
            },
            vec![],
            vec![],
            vec![],
            8, // small bounded buffer
        );
        let cancel = CancellationToken::new();
        let (_snap, mut sub) = store.subscribe_with_snapshot(cancel);

        // Emit more events than buffer capacity (8) without reading
        for _ in 0..20 {
            store.emit_started();
        }

        let item = sub.recv().await.expect("item");
        assert!(matches!(item, EventStreamItem::ResyncRequired { .. }));
    }
}
