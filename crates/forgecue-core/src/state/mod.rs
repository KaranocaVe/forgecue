//! Single authoritative state owner with monotonic revisions, epoch guards,
//! race-free snapshot+subscription handshakes, and bounded backpressure.

mod reconcile;

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, RwLock, Weak};

use chrono::{DateTime, Utc};
use forgecue_models::{
    Account, AccountDeliveryPolicy, AccountId, AccountNotifications, ActionFailure, ConfigStatus,
    ContainerSummary, EngineStateSnapshot, ErrorInfo, EventStreamItem, FilterFacetCounts,
    ForgeCueConfig, ForgeKind, GroupBy, InboxCategory, InboxStatus, InboxStatusInput, Notification,
    NotificationActionKind, NotificationGroup, NotificationQuery, ProviderDescriptor,
    RepositoryGroup, ReviewRequestType, StateEvent, SyncProgress, all_accounts_lost_connection,
    compute_container_summaries, compute_facet_counts_with_providers,
    deduplicate_by_canonical_url_with_providers, derive_global_error, derive_inbox_status,
    diff_cleared_notification_keys, diff_new_notifications, filter_notifications_with_providers,
    group_by_repository, group_notifications_with_providers, matches_base_filters_with_providers,
    matches_detailed_filters, sort_notifications, stabilize_order,
};
use tokio::sync::{broadcast, watch};
use tokio_util::sync::CancellationToken;

use reconcile::{compute_snapshot_metrics, count_filtered, reconcile_incoming_notifications};

/// Default bounded capacity for reliable state-change broadcast subscribers.
pub const DEFAULT_EVENT_CHANNEL_CAPACITY: usize = 256;

/// Reliable subscriber stream paired with explicit lag -> `ResyncRequired` signaling.
///
/// Guarantees delivery of [`StateEvent::EngineStopped`] on graceful engine shutdown before
/// terminating with `None`.
pub struct EventSubscription {
    rx: broadcast::Receiver<StateEvent>,
    state: Weak<StateStore>,
    min_revision_exclusive: u64,
    sub_cancel: CancellationToken,
    shutdown_signal: CancellationToken,
    ended: bool,
}

impl std::fmt::Debug for EventSubscription {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EventSubscription")
            .field("min_revision_exclusive", &self.min_revision_exclusive)
            .field("cancelled", &self.sub_cancel.is_cancelled())
            .field("ended", &self.ended)
            .finish_non_exhaustive()
    }
}

impl EventSubscription {
    /// Receive the next state event (or `ResyncRequired` if consumer lagged behind the bounded queue).
    ///
    /// Automatically skips any buffered event with `revision <= initial_snapshot.revision`
    /// so `subscribe_with_snapshot()` is race-free and duplicate-free. Upon graceful engine
    /// shutdown, drains any queued events including [`StateEvent::EngineStopped`] before
    /// returning `None`.
    pub async fn recv(&mut self) -> Option<EventStreamItem> {
        if self.ended || self.sub_cancel.is_cancelled() {
            return None;
        }
        loop {
            if self.shutdown_signal.is_cancelled() {
                match self.rx.try_recv() {
                    Ok(event) => {
                        if event.revision() <= self.min_revision_exclusive {
                            continue;
                        }
                        if matches!(event, StateEvent::EngineStopped { .. }) {
                            self.ended = true;
                        }
                        return Some(EventStreamItem::Event(event));
                    }
                    Err(broadcast::error::TryRecvError::Lagged(_)) => {
                        let latest = self
                            .state
                            .upgrade()
                            .map_or(self.min_revision_exclusive, |s| s.revision());
                        self.min_revision_exclusive = latest;
                        return Some(EventStreamItem::ResyncRequired {
                            latest_revision: latest,
                        });
                    }
                    Err(
                        broadcast::error::TryRecvError::Empty
                        | broadcast::error::TryRecvError::Closed,
                    ) => {
                        self.ended = true;
                        return None;
                    }
                }
            }

            tokio::select! {
                biased;
                () = self.sub_cancel.cancelled() => {
                    self.ended = true;
                    return None;
                }
                msg = self.rx.recv() => {
                    match msg {
                        Ok(event) => {
                            if event.revision() <= self.min_revision_exclusive {
                                continue;
                            }
                            if matches!(event, StateEvent::EngineStopped { .. }) {
                                self.ended = true;
                            }
                            return Some(EventStreamItem::Event(event));
                        }
                        Err(broadcast::error::RecvError::Lagged(_)) => {
                            let latest = self
                                .state
                                .upgrade()
                                .map_or(self.min_revision_exclusive, |s| s.revision());
                            self.min_revision_exclusive = latest;
                            return Some(EventStreamItem::ResyncRequired {
                                latest_revision: latest,
                            });
                        }
                        Err(broadcast::error::RecvError::Closed) => {
                            self.ended = true;
                            return None;
                        }
                    }
                }
                () = self.shutdown_signal.cancelled() => {
                    // Loop once to drain buffered events (including `EngineStopped`) before closing.
                }
            }
        }
    }

    /// Cancel this subscription immediately.
    pub fn cancel(&self) {
        self.sub_cancel.cancel();
    }
}

/// Latest-wins coalescing sync progress stream that terminates cleanly on engine shutdown.
pub struct ProgressSubscription {
    rx: watch::Receiver<SyncProgress>,
    sub_cancel: CancellationToken,
    shutdown_signal: CancellationToken,
}

impl std::fmt::Debug for ProgressSubscription {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ProgressSubscription")
            .field("current", &self.current())
            .field("cancelled", &self.sub_cancel.is_cancelled())
            .finish_non_exhaustive()
    }
}

impl ProgressSubscription {
    /// Read the most recent [`SyncProgress`] snapshot without waiting.
    pub fn current(&self) -> SyncProgress {
        self.rx.borrow().clone()
    }

    /// Wait for the next progress update, returning `None` if cancelled or after engine shutdown.
    pub async fn changed(&mut self) -> Option<SyncProgress> {
        if self.sub_cancel.is_cancelled() || self.shutdown_signal.is_cancelled() {
            return None;
        }
        tokio::select! {
            biased;
            () = self.sub_cancel.cancelled() => None,
            () = self.shutdown_signal.cancelled() => None,
            res = self.rx.changed() => {
                res.ok().map(|()| self.rx.borrow_and_update().clone())
            }
        }
    }

    /// Cancel this progress subscription immediately.
    pub fn cancel(&self) {
        self.sub_cancel.cancel();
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
    /// Preserved review-request classifications across polls (`(account_id, thread_id) -> types`).
    carried_review_requests: HashMap<(AccountId, String), Vec<ReviewRequestType>>,
    global_mutation_seq: u64,
    /// Per-account set tracking whether each account has completed its initial sync in this session.
    synced_accounts: HashSet<AccountId>,
    last_sync_at: Option<DateTime<Utc>>,
    /// Registered provider descriptors (including custom third-party adapters) for accurate
    /// category, ownership, and display-name resolution in filtering, grouping, and facets.
    provider_descriptors: HashMap<ForgeKind, ProviderDescriptor>,
}

/// Authoritative in-memory state coordinator.
///
/// Invariants:
/// - `RwLock` guards are NEVER held across `.await` points.
/// - Every visible mutation increments `revision` monotonically and publishes its
///   `StateEvent` **before** releasing the write guard, guaranteeing strict FIFO
///   revision ordering across concurrent writers.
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
            synced_accounts: HashSet::new(),
            last_sync_at: None,
            provider_descriptors: HashMap::new(),
        };

        Arc::new(Self {
            inner: RwLock::new(inner),
            events_tx,
            progress_tx,
        })
    }

    /// Populate registered provider descriptors (including custom adapters) so queries, facets,
    /// and grouping resolve custom [`ForgeKind::Custom`] metadata accurately.
    pub fn set_provider_descriptors(&self, descriptors: Vec<ProviderDescriptor>) {
        if let Ok(mut g) = self.inner.write() {
            g.provider_descriptors = descriptors
                .into_iter()
                .map(|d| (d.forge.clone(), d))
                .collect();
        }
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

    pub fn has_accounts(&self) -> bool {
        self.inner.read().is_ok_and(|g| !g.accounts.is_empty())
    }

    pub fn is_online(&self) -> bool {
        self.inner.read().is_ok_and(|g| g.is_online)
    }

    /// Cheap lock-read check for the background scheduler (`(is_paused, is_online, has_accounts)`).
    pub fn scheduler_flags(&self) -> (bool, bool, bool) {
        self.inner.read().map_or((true, false, false), |g| {
            (g.is_paused, g.is_online, !g.accounts.is_empty())
        })
    }

    /// Cheap lock-read check used by recovery-window evaluation without cloning full snapshots.
    pub fn all_accounts_lost_connection(&self) -> bool {
        self.inner
            .read()
            .is_ok_and(|g| all_accounts_lost_connection(&g.account_notifications))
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

    fn query_unpaginated(
        &self,
        query: &NotificationQuery,
    ) -> (Vec<Notification>, HashMap<ForgeKind, ProviderDescriptor>) {
        let Ok(g) = self.inner.read() else {
            return (Vec::new(), HashMap::new());
        };
        let detailed = g.config.settings.detailed_notifications;
        let providers = g.provider_descriptors.clone();
        let total_hint: usize = g
            .account_notifications
            .iter()
            .map(|b| b.notifications.len())
            .sum();
        let mut all = Vec::with_capacity(total_hint);
        for b in &g.account_notifications {
            all.extend(b.notifications.iter().cloned());
        }
        drop(g);

        let prov_ref = (!providers.is_empty()).then_some(&providers);
        let mut filtered = filter_notifications_with_providers(
            &all,
            &query.filters,
            detailed,
            query.apply_account_filter,
            prov_ref,
        );
        if query.deduplicate_by_url {
            filtered = deduplicate_by_canonical_url_with_providers(filtered, prov_ref);
        }
        sort_notifications(&mut filtered, query.sort_order);
        (filtered, providers)
    }

    /// Direct read-lock query avoiding full [`EngineStateSnapshot`] allocation.
    pub fn query_notifications(&self, query: &NotificationQuery) -> Vec<Notification> {
        let (mut filtered, _) = self.query_unpaginated(query);
        if query.offset > 0 {
            if query.offset >= filtered.len() {
                return Vec::new();
            }
            filtered = filtered.split_off(query.offset);
        }
        if let Some(limit) = query.limit {
            filtered.truncate(limit);
        }
        filtered
    }

    /// Direct read-lock grouped repository query (paginates by group, never splitting a group).
    pub fn query_grouped_notifications(&self, query: &NotificationQuery) -> Vec<RepositoryGroup> {
        let (items, _) = self.query_unpaginated(query);
        let mut groups = group_by_repository(&items);
        if query.offset > 0 {
            if query.offset >= groups.len() {
                return Vec::new();
            }
            groups = groups.split_off(query.offset);
        }
        if let Some(limit) = query.limit {
            groups.truncate(limit);
        }
        groups
    }

    /// Direct read-lock generalized grouping query supporting all [`GroupBy`] modes
    /// (paginates by group, never splitting a group across page boundaries).
    pub fn query_groups(&self, query: &NotificationQuery) -> Vec<NotificationGroup> {
        let (items, providers) = self.query_unpaginated(query);
        let prov_ref = (!providers.is_empty()).then_some(&providers);
        let mut groups = group_notifications_with_providers(&items, query.group_by, prov_ref);
        if query.group_by == GroupBy::Account
            && let Ok(g) = self.inner.read()
        {
            let handles: HashMap<&AccountId, String> = g
                .accounts
                .iter()
                .map(|a| (&a.id, a.display_handle()))
                .collect();
            for group in &mut groups {
                if let Some(aid) = &group.account_id
                    && let Some(handle) = handles.get(aid)
                {
                    group.title.clone_from(handle);
                }
            }
        }
        if query.offset > 0 {
            if query.offset >= groups.len() {
                return Vec::new();
            }
            groups = groups.split_off(query.offset);
        }
        if let Some(limit) = query.limit {
            groups.truncate(limit);
        }
        groups
    }

    /// Account-scoped container summaries across cached notifications passing portable filters
    /// and active device-local account filters.
    pub fn container_summaries(&self) -> Vec<ContainerSummary> {
        let Ok(g) = self.inner.read() else {
            return Vec::new();
        };
        let detailed = g.config.settings.detailed_notifications;
        let filters = g.config.filters.clone();
        let account_filters = g.local_account_filters.clone();
        let providers = g.provider_descriptors.clone();
        let prov_ref = (!providers.is_empty()).then_some(&providers);
        let mut filtered = Vec::new();
        for b in &g.account_notifications {
            if !account_filters.is_empty() && !account_filters.contains(&b.account_id) {
                continue;
            }
            for n in &b.notifications {
                if matches_base_filters_with_providers(n, &filters, prov_ref)
                    && matches_detailed_filters(n, &filters, detailed)
                {
                    filtered.push(n.clone());
                }
            }
        }
        drop(g);
        compute_container_summaries(&filtered)
    }

    /// Direct read-lock facet counts avoiding full snapshot cloning.
    ///
    /// Disjunctive filter-picker facets (`subject_types`, `reasons`, `accounts`, `forges`, etc.)
    /// are computed across all cached notifications so Settings -> Filters checkboxes always show
    /// available options, while sidebar `categories` are scoped to active portable filters and
    /// `local_account_filters` so category counts never exceed `snapshot.total_count`.
    pub fn facet_counts(&self) -> FilterFacetCounts {
        let Ok(g) = self.inner.read() else {
            return FilterFacetCounts::default();
        };
        let detailed = g.config.settings.detailed_notifications;
        let filters = g.config.filters.clone();
        let account_filters = g.local_account_filters.clone();
        let providers = g.provider_descriptors.clone();
        let total_hint: usize = g
            .account_notifications
            .iter()
            .map(|b| b.notifications.len())
            .sum();
        let mut all = Vec::with_capacity(total_hint);
        for b in &g.account_notifications {
            all.extend(b.notifications.iter().cloned());
        }
        drop(g);
        let prov_ref = (!providers.is_empty()).then_some(&providers);
        let mut facets = compute_facet_counts_with_providers(&all, prov_ref);
        facets.categories.clear();
        for n in &all {
            if !account_filters.is_empty() && !account_filters.contains(&n.account_id) {
                continue;
            }
            if matches_base_filters_with_providers(n, &filters, prov_ref)
                && matches_detailed_filters(n, &filters, detailed)
            {
                for &cat in InboxCategory::ALL {
                    if cat.matches_with_providers(n, prov_ref) {
                        *facets.categories.entry(cat).or_insert(0) += 1;
                    }
                }
            }
        }
        facets
    }

    /// Collect unread notification IDs for a single repository without cloning full snapshots.
    pub fn unread_ids_for_repo(
        &self,
        account_id: &AccountId,
        repository_full_name: &str,
    ) -> Vec<String> {
        let Ok(g) = self.inner.read() else {
            return Vec::new();
        };
        g.account_notifications
            .iter()
            .filter(|b| &b.account_id == account_id)
            .flat_map(|b| b.notifications.iter())
            .filter(|n| {
                n.unread
                    && n.repository
                        .full_name
                        .eq_ignore_ascii_case(repository_full_name)
            })
            .map(|n| n.id.clone())
            .collect()
    }

    /// Collect unread notification IDs grouped by account without cloning full snapshots.
    pub fn unread_ids_by_account(&self) -> Vec<(AccountId, Vec<String>)> {
        let Ok(g) = self.inner.read() else {
            return Vec::new();
        };
        g.account_notifications
            .iter()
            .filter_map(|b| {
                let ids: Vec<String> = b
                    .notifications
                    .iter()
                    .filter(|n| n.unread)
                    .map(|n| n.id.clone())
                    .collect();
                (!ids.is_empty()).then(|| (b.account_id.clone(), ids))
            })
            .collect()
    }

    /// Capture an immutable point-in-time snapshot of all engine state.
    pub fn snapshot(&self) -> EngineStateSnapshot {
        let Ok(g) = self.inner.read() else {
            let mut snap = EngineStateSnapshot::empty(
                0,
                InboxStatus::Error,
                ConfigStatus::new(
                    String::new(),
                    false,
                    true,
                    false,
                    Some("state lock poisoned".to_string()),
                ),
            );
            snap.is_online = false;
            snap.global_error = Some(ErrorInfo::new(
                forgecue_models::ErrorKind::Unknown,
                "state lock poisoned",
            ));
            return snap;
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
        let prov_ref = (!g.provider_descriptors.is_empty()).then_some(&g.provider_descriptors);
        let metrics = compute_snapshot_metrics(
            &g.accounts,
            &g.account_notifications,
            &g.local_account_filters,
            &g.config,
            prov_ref,
        );

        let mut snap = EngineStateSnapshot::empty(g.revision, status, g.config_status.clone());
        snap.is_online = g.is_online;
        snap.is_paused = g.is_paused;
        snap.is_recovering = g.is_recovering;
        snap.global_error = global_error;
        snap.accounts.clone_from(&g.accounts);
        snap.account_notifications
            .clone_from(&g.account_notifications);
        snap.total_count = metrics.total_count;
        snap.unread_count = metrics.unread_count;
        snap.badge_count = metrics.badge_count;
        snap.urgent_unread_count = metrics.urgent_unread_count;
        snap.failed_account_count = metrics.failed_account_count;
        snap.per_account_unread = metrics.per_account_unread;
        snap.action_failures = g.action_failures.values().cloned().collect();
        snap.last_sync_at = g.last_sync_at;
        snap
    }

    /// Race-free handshake: subscribes BEFORE taking the initial snapshot so zero events
    /// can slip between snapshot capture and live delivery, and already-reflected events are skipped.
    pub fn subscribe_with_snapshot(
        self: &Arc<Self>,
        shutdown_signal: CancellationToken,
    ) -> (EngineStateSnapshot, EventSubscription) {
        let rx = self.events_tx.subscribe();
        let snap = self.snapshot();
        let sub = EventSubscription {
            rx,
            state: Arc::downgrade(self),
            min_revision_exclusive: snap.revision,
            sub_cancel: CancellationToken::new(),
            shutdown_signal,
            ended: false,
        };
        (snap, sub)
    }

    /// Subscribe to latest-wins coalescing sync progress updates that terminate cleanly on shutdown.
    pub fn subscribe_progress(&self, shutdown_signal: CancellationToken) -> ProgressSubscription {
        ProgressSubscription {
            rx: self.progress_tx.subscribe(),
            sub_cancel: CancellationToken::new(),
            shutdown_signal,
        }
    }

    pub fn update_progress(&self, progress: SyncProgress) {
        let _ = self.progress_tx.send(progress);
    }

    pub fn emit_started(&self) -> u64 {
        let Ok(mut g) = self.inner.write() else {
            return 0;
        };
        g.revision += 1;
        let rev = g.revision;
        let _ = self
            .events_tx
            .send(StateEvent::EngineStarted { revision: rev });
        rev
    }

    pub fn emit_stopped(&self) -> u64 {
        let Ok(mut g) = self.inner.write() else {
            return 0;
        };
        g.revision += 1;
        let rev = g.revision;
        let _ = self
            .events_tx
            .send(StateEvent::EngineStopped { revision: rev });
        rev
    }

    pub fn set_flags(
        &self,
        is_online: Option<bool>,
        is_paused: Option<bool>,
        is_loading: Option<bool>,
        is_recovering: Option<bool>,
    ) {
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
        let _ = self.events_tx.send(StateEvent::StatusChanged {
            revision: g.revision,
            status,
            is_online: g.is_online,
            is_paused: g.is_paused,
            global_error,
        });
    }

    pub fn set_config(&self, config: ForgeCueConfig, status: ConfigStatus) {
        let Ok(mut g) = self.inner.write() else {
            return;
        };
        let scope_widened = (g.config.settings.participating && !config.settings.participating)
            || (!g.config.settings.fetch_all_notifications
                && config.settings.fetch_all_notifications)
            || (config.settings.max_pages_per_sync > g.config.settings.max_pages_per_sync);
        if scope_widened {
            g.synced_accounts.clear();
        }
        g.config = config;
        g.config_status = status.clone();
        g.revision += 1;
        let _ = self.events_tx.send(StateEvent::ConfigChanged {
            revision: g.revision,
            status,
        });
    }

    /// Update only `config_status` (for surfacing broken/unreadable config reloads to UI).
    pub fn set_config_status(&self, status: ConfigStatus) {
        let Ok(mut g) = self.inner.write() else {
            return;
        };
        g.config_status = status.clone();
        g.revision += 1;
        let _ = self.events_tx.send(StateEvent::ConfigChanged {
            revision: g.revision,
            status,
        });
    }

    pub fn set_local_account_filters(&self, ids: Vec<AccountId>) {
        let Ok(mut g) = self.inner.write() else {
            return;
        };
        g.local_account_filters = ids;
        g.revision += 1;
        let prov_ref = (!g.provider_descriptors.is_empty()).then_some(&g.provider_descriptors);
        let (total_count, unread_count) = count_filtered(
            &g.account_notifications,
            &g.local_account_filters,
            &g.config,
            prov_ref,
        );
        let _ = self.events_tx.send(StateEvent::NotificationsUpdated {
            revision: g.revision,
            account_id: None,
            total_count,
            unread_count,
        });
    }

    /// Preview the `(position, credential_generation, existing_created_at, existing_delivery_policy)`
    /// that `upsert_account` will preserve/assign so SQLite can be persisted BEFORE mutating
    /// in-memory state without clobbering user delivery preferences or original `created_at`.
    pub fn preview_account_upsert(
        &self,
        account_id: &AccountId,
    ) -> (
        usize,
        u64,
        Option<DateTime<Utc>>,
        Option<AccountDeliveryPolicy>,
    ) {
        let Ok(g) = self.inner.read() else {
            return (0, 1, None, None);
        };
        if let Some(existing) = g.accounts.iter().find(|a| &a.id == account_id) {
            (
                existing.position,
                existing.credential_generation + 1,
                Some(existing.created_at),
                existing.delivery_policy.clone(),
            )
        } else {
            let next_gen = g
                .credential_generations
                .get(account_id)
                .copied()
                .unwrap_or(0)
                + 1;
            (g.accounts.len(), next_gen, None, None)
        }
    }

    /// Preview the reordered account ID list if `account_id` is promoted to primary (index 0).
    pub fn preview_primary_order(&self, account_id: &AccountId) -> Option<Vec<AccountId>> {
        let g = self.inner.read().ok()?;
        let pos = g.accounts.iter().position(|a| &a.id == account_id)?;
        let mut ids: Vec<AccountId> = g.accounts.iter().map(|a| a.id.clone()).collect();
        let item = ids.remove(pos);
        ids.insert(0, item);
        Some(ids)
    }

    /// Add or re-authenticate an enrolled account (bumping `credential_generation` so any
    /// in-flight sync from the old token is cleanly discarded).
    pub fn upsert_account(&self, mut account: Account) -> Account {
        let Ok(mut g) = self.inner.write() else {
            return account;
        };
        if let Some(existing) = g.accounts.iter_mut().find(|a| a.id == account.id) {
            account.position = existing.position;
            account.credential_generation = existing.credential_generation + 1;
            account.created_at = existing.created_at;
            if existing.delivery_policy.is_some() {
                account
                    .delivery_policy
                    .clone_from(&existing.delivery_policy);
            }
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

        // Clear stale SSO warning or old errors for re-authenticated account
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
            g.account_notifications.push(AccountNotifications::new(
                account.id.clone(),
                account.forge.clone(),
                account.hostname.clone(),
                account.user.login.clone(),
            ));
        }

        g.revision += 1;
        let _ = self.events_tx.send(StateEvent::AccountsChanged {
            revision: g.revision,
            account_ids: g.accounts.iter().map(|a| a.id.clone()).collect(),
        });
        account
    }

    /// Update non-credential account metadata (profile, version, scopes, `last_refreshed_at`)
    /// WITHOUT rotating `credential_generation` or clearing active SSO/error flags.
    pub fn update_account_metadata(&self, updated: Account) -> Option<Account> {
        let Ok(mut g) = self.inner.write() else {
            return None;
        };
        let existing = g.accounts.iter_mut().find(|a| a.id == updated.id)?;
        existing.user = updated.user;
        existing.platform = updated.platform;
        existing.version = updated.version;
        existing.scopes = updated.scopes;
        if updated.cli_identity.is_some() {
            existing.cli_identity = updated.cli_identity;
        }
        existing.last_refreshed_at = updated.last_refreshed_at;
        let stored = existing.clone();

        if let Some(bucket) = g
            .account_notifications
            .iter_mut()
            .find(|b| b.account_id == stored.id)
        {
            bucket.account_login.clone_from(&stored.user.login);
        }

        g.revision += 1;
        let _ = self.events_tx.send(StateEvent::AccountsChanged {
            revision: g.revision,
            account_ids: g.accounts.iter().map(|a| a.id.clone()).collect(),
        });
        Some(stored)
    }

    /// Update an account's delivery & badge policy and notify subscribers.
    pub fn set_account_delivery_policy(
        &self,
        account_id: &AccountId,
        policy: Option<AccountDeliveryPolicy>,
    ) -> Option<Account> {
        let Ok(mut g) = self.inner.write() else {
            return None;
        };
        let existing = g.accounts.iter_mut().find(|a| &a.id == account_id)?;
        existing.delivery_policy = policy;
        let stored = existing.clone();

        g.revision += 1;
        let _ = self.events_tx.send(StateEvent::AccountsChanged {
            revision: g.revision,
            account_ids: g.accounts.iter().map(|a| a.id.clone()).collect(),
        });
        let prov_ref = (!g.provider_descriptors.is_empty()).then_some(&g.provider_descriptors);
        let (total_count, unread_count) = count_filtered(
            &g.account_notifications,
            &g.local_account_filters,
            &g.config,
            prov_ref,
        );
        g.revision += 1;
        let _ = self.events_tx.send(StateEvent::NotificationsUpdated {
            revision: g.revision,
            account_id: Some(account_id.clone()),
            total_count,
            unread_count,
        });
        Some(stored)
    }

    /// Remove an account, clearing its generation, notifications, failures, and local filters.
    pub fn remove_account(&self, account_id: &AccountId) -> bool {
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
        g.synced_accounts.remove(account_id);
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
        let _ = self.events_tx.send(StateEvent::AccountsChanged {
            revision: rev1,
            account_ids: ids,
        });

        let prov_ref = (!g.provider_descriptors.is_empty()).then_some(&g.provider_descriptors);
        let (total_count, unread_count) = count_filtered(
            &g.account_notifications,
            &g.local_account_filters,
            &g.config,
            prov_ref,
        );
        g.revision += 1;
        let _ = self.events_tx.send(StateEvent::NotificationsUpdated {
            revision: g.revision,
            account_id: Some(account_id.clone()),
            total_count,
            unread_count,
        });
        true
    }

    /// Reorder accounts (e.g., promote an account to index 0 primary).
    pub fn set_primary_account(&self, account_id: &AccountId) -> Option<Vec<AccountId>> {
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
        let _ = self.events_tx.send(StateEvent::AccountsChanged {
            revision: g.revision,
            account_ids: ordered.clone(),
        });
        Some(ordered)
    }

    /// Commit a failed sync attempt for an account WITHOUT wiping its cached notifications.
    ///
    /// Preserves offline/stale inbox readability during transient errors and prevents false
    /// `NotificationsCleared` / recovery `NewNotificationsArrived` alert storms.
    pub fn commit_account_error(
        &self,
        expected_generation: u64,
        account_id: &AccountId,
        error: ErrorInfo,
        sso_required: bool,
        transport_failure: bool,
        synced_at: DateTime<Utc>,
    ) -> bool {
        let Ok(mut g) = self.inner.write() else {
            return false;
        };
        let Some(&current_gen) = g.credential_generations.get(account_id) else {
            return false;
        };
        if current_gen != expected_generation {
            return false;
        }

        if let Some(slot) = g
            .account_notifications
            .iter_mut()
            .find(|b| &b.account_id == account_id)
        {
            slot.error = Some(error);
            slot.sso_required = sso_required;
            slot.transport_failure = transport_failure;
            slot.synced_at = Some(synced_at);
        } else {
            return false;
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
        let _ = self.events_tx.send(StateEvent::StatusChanged {
            revision: g.revision,
            status,
            is_online: g.is_online,
            is_paused: g.is_paused,
            global_error,
        });
        true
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

        // Only snapshot the single target account's prior bucket (not every account!)
        let prev_bucket = g
            .account_notifications
            .iter()
            .find(|b| b.account_id == incoming.account_id)
            .cloned();

        // 2. Reconcile deduplication, carried review requests, and local mutation epochs
        if incoming.error.is_none() {
            let InnerState {
                ref mut mutation_epochs,
                ref mut carried_review_requests,
                ..
            } = *g;
            incoming.notifications = reconcile_incoming_notifications(
                &incoming.account_id,
                incoming.notifications,
                prev_bucket.as_ref(),
                sync_started_mutation_seq,
                mutation_epochs,
                carried_review_requests,
            );
        }

        // 3. Replace bucket in account order
        let target_account_id = incoming.account_id.clone();
        if let Some(slot) = g
            .account_notifications
            .iter_mut()
            .find(|b| b.account_id == target_account_id)
        {
            *slot = incoming;
        } else {
            g.account_notifications.push(incoming);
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

        let new_bucket = g
            .account_notifications
            .iter()
            .find(|b| b.account_id == target_account_id)
            .cloned();
        let synced_at = new_bucket
            .as_ref()
            .and_then(|b| b.synced_at)
            .unwrap_or_else(Utc::now);
        g.last_sync_at = Some(synced_at);

        // Per-account initial sync alert suppression
        let suppress_initial = !g.synced_accounts.contains(&target_account_id);
        if new_bucket.as_ref().is_some_and(|b| b.error.is_none()) {
            g.synced_accounts.insert(target_account_id.clone());
        }

        let prev_slice = prev_bucket.as_slice();
        let next_slice = new_bucket.as_slice();
        let raw_new = diff_new_notifications(prev_slice, next_slice, suppress_initial);
        let delivery_policy = g
            .accounts
            .iter()
            .find(|a| a.id == target_account_id)
            .map(Account::effective_delivery_policy)
            .unwrap_or_default();
        let prov_ref = (!g.provider_descriptors.is_empty()).then_some(&g.provider_descriptors);
        let filtered_new: Vec<Notification> = if delivery_policy.notify_os {
            raw_new
                .into_iter()
                .filter(|n| {
                    matches_base_filters_with_providers(n, &g.config.filters, prov_ref)
                        && matches_detailed_filters(
                            n,
                            &g.config.filters,
                            g.config.settings.detailed_notifications,
                        )
                        && delivery_policy
                            .min_notify_urgency
                            .is_none_or(|min_u| n.effective_urgency() >= min_u)
                })
                .collect()
        } else {
            Vec::new()
        };
        let cleared_keys = diff_cleared_notification_keys(prev_slice, next_slice);

        let (total_count, unread_count) = count_filtered(
            &g.account_notifications,
            &g.local_account_filters,
            &g.config,
            prov_ref,
        );
        g.revision += 1;
        let _ = self.events_tx.send(StateEvent::NotificationsUpdated {
            revision: g.revision,
            account_id: Some(target_account_id),
            total_count,
            unread_count,
        });
        if !filtered_new.is_empty() {
            g.revision += 1;
            let _ = self.events_tx.send(StateEvent::NewNotificationsArrived {
                revision: g.revision,
                notifications: filtered_new,
            });
        }
        if !cleared_keys.is_empty() {
            g.revision += 1;
            let _ = self.events_tx.send(StateEvent::NotificationsCleared {
                revision: g.revision,
                composite_keys: cleared_keys,
            });
        }

        Some(new_bucket.map(|b| b.notifications).unwrap_or_default())
    }

    /// Record a successful `304 Not Modified` poll for an account: clears any transient error
    /// state, updates `synced_at` / `last_sync_at`, re-applies any local watermarks (so delayed
    /// actions on `LocalWatermark` sources such as `Feed` settle cleanly across 304 polls), prunes
    /// settled delayed read/done rows on server-owned providers when `fetch_read_notifications` is
    /// `false`, and returns `Some(updated_notifications)` when the cached notification list changed
    /// and needs SQLite persistence.
    pub fn commit_account_not_modified(
        &self,
        expected_generation: u64,
        sync_start_mutation_seq: u64,
        account_id: &AccountId,
        synced_at: DateTime<Utc>,
        watermarks: &HashMap<String, crate::storage::LocalWatermark>,
    ) -> Option<Vec<Notification>> {
        let Ok(mut g) = self.inner.write() else {
            return None;
        };
        let &current_gen = g.credential_generations.get(account_id)?;
        if current_gen != expected_generation {
            return None;
        }

        let fetch_read = g.config.settings.fetch_read_notifications;
        let mut error_cleared = false;
        let mut list_changed = false;
        let mut cleared_keys = Vec::new();
        let mut persisted_list = None;

        {
            let InnerState {
                ref mut account_notifications,
                ref mut mutation_epochs,
                ref mut carried_review_requests,
                ref mut action_failures,
                ..
            } = *g;
            if let Some(slot) = account_notifications
                .iter_mut()
                .find(|b| &b.account_id == account_id)
            {
                if slot.error.is_some() || slot.transport_failure {
                    slot.error = None;
                    slot.transport_failure = false;
                    error_cleared = true;
                }
                slot.synced_at = Some(synced_at);

                if !watermarks.is_empty() && !slot.notifications.is_empty() {
                    let prev = slot.notifications.clone();
                    let next = crate::engine::sync::apply_local_watermarks(
                        std::mem::take(&mut slot.notifications),
                        watermarks,
                        fetch_read,
                    );
                    if next != prev {
                        let next_unread: HashSet<&str> = next
                            .iter()
                            .filter(|n| n.unread)
                            .map(|n| n.id.as_str())
                            .collect();
                        cleared_keys = prev
                            .iter()
                            .filter(|n| n.unread && !next_unread.contains(n.id.as_str()))
                            .map(Notification::composite_key)
                            .collect();
                        list_changed = true;
                        persisted_list = Some(next.clone());
                    }
                    slot.notifications = next;
                } else if watermarks.is_empty() && !fetch_read && !slot.notifications.is_empty() {
                    let before_len = slot.notifications.len();
                    slot.notifications.retain(|n| {
                        n.unread
                            || mutation_epochs
                                .get(&(account_id.clone(), n.id.clone()))
                                .is_some_and(|&ep| ep > sync_start_mutation_seq)
                    });
                    if slot.notifications.len() != before_len {
                        list_changed = true;
                        persisted_list = Some(slot.notifications.clone());
                    }
                }

                if list_changed {
                    let live_ids: HashSet<&str> =
                        slot.notifications.iter().map(|n| n.id.as_str()).collect();
                    carried_review_requests.retain(|(aid, nid), _| {
                        aid != account_id || live_ids.contains(nid.as_str())
                    });
                    mutation_epochs.retain(|(aid, nid), &mut ep| {
                        aid != account_id
                            || ep > sync_start_mutation_seq
                            || live_ids.contains(nid.as_str())
                    });
                    let live_keys: HashSet<String> = account_notifications
                        .iter()
                        .flat_map(|b| b.notifications.iter())
                        .map(Notification::composite_key)
                        .collect();
                    action_failures.retain(|k, _| live_keys.contains(k));
                }
            }
        }

        g.last_sync_at = Some(synced_at);
        g.synced_accounts.insert(account_id.clone());

        if error_cleared || list_changed {
            let group_by = g.config.ui.group_by;
            stabilize_order(&mut g.account_notifications, group_by);
            let prov_ref = (!g.provider_descriptors.is_empty()).then_some(&g.provider_descriptors);
            let (total_count, unread_count) = count_filtered(
                &g.account_notifications,
                &g.local_account_filters,
                &g.config,
                prov_ref,
            );
            g.revision += 1;
            let _ = self.events_tx.send(StateEvent::NotificationsUpdated {
                revision: g.revision,
                account_id: Some(account_id.clone()),
                total_count,
                unread_count,
            });
            if !cleared_keys.is_empty() {
                g.revision += 1;
                let _ = self.events_tx.send(StateEvent::NotificationsCleared {
                    revision: g.revision,
                    composite_keys: cleared_keys,
                });
            }
        }
        persisted_list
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
        action: NotificationActionKind,
    ) -> Option<Vec<Notification>> {
        let Ok(mut g) = self.inner.write() else {
            return None;
        };
        // Ignore actions finishing after the account was removed
        if !g.credential_generations.contains_key(account_id) {
            return None;
        }

        // Done/resolved notifications leave the inbox even when `fetch_read_notifications == true`,
        // unless `delay_notification_state` keeps rows visible until next poll.
        let remove_from_list = !g.config.settings.delay_notification_state
            && (!g.config.settings.fetch_read_notifications
                || matches!(
                    action,
                    NotificationActionKind::MarkAsDone | NotificationActionKind::Resolve
                ));

        g.global_mutation_seq += 1;
        let epoch = g.global_mutation_seq;
        let target_set: HashSet<&str> = notification_ids.iter().map(String::as_str).collect();
        let mut cleared_keys = Vec::with_capacity(notification_ids.len());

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

        let prov_ref = (!g.provider_descriptors.is_empty()).then_some(&g.provider_descriptors);
        let (total_count, unread_count) = count_filtered(
            &g.account_notifications,
            &g.local_account_filters,
            &g.config,
            prov_ref,
        );
        g.revision += 1;
        let _ = self.events_tx.send(StateEvent::NotificationsUpdated {
            revision: g.revision,
            account_id: Some(account_id.clone()),
            total_count,
            unread_count,
        });
        if !cleared_keys.is_empty() {
            g.revision += 1;
            let _ = self.events_tx.send(StateEvent::NotificationsCleared {
                revision: g.revision,
                composite_keys: cleared_keys,
            });
        }
        Some(remaining)
    }

    /// Record a failed notification action for hover/CLI error reporting.
    pub fn record_action_failure(
        &self,
        account_id: &AccountId,
        notification_id: &str,
        action: NotificationActionKind,
        error: ErrorInfo,
    ) {
        let Ok(mut g) = self.inner.write() else {
            return;
        };
        if !g.credential_generations.contains_key(account_id) {
            return;
        }
        let failure = ActionFailure::new(account_id.as_str(), notification_id, action, error);
        let key = format!("{}:{notification_id}", account_id.as_str());
        g.action_failures.insert(key, failure.clone());
        g.revision += 1;
        let _ = self.events_tx.send(StateEvent::ActionFailed {
            revision: g.revision,
            failure,
        });
    }

    /// Wipe all runtime account & notification state (for Full Reset).
    pub fn clear_all(&self) {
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
        g.synced_accounts.clear();
        g.last_sync_at = None;
        g.revision += 1;
        let r1 = g.revision;
        let _ = self.events_tx.send(StateEvent::AccountsChanged {
            revision: r1,
            account_ids: Vec::new(),
        });
        g.revision += 1;
        let _ = self.events_tx.send(StateEvent::NotificationsUpdated {
            revision: g.revision,
            account_id: None,
            total_count: 0,
            unread_count: 0,
        });
    }
}

#[cfg(test)]
mod tests {
    use forgecue_models::{
        AuthMethod, AuthenticatedUser, ErrorKind, ForgeKind, NotificationReason, PlatformKind,
        Repository, RepositoryOwner, Subject, SubjectType, UserType,
    };
    use url::Url;

    use super::*;

    fn mk_account(uid: &str) -> Account {
        Account {
            id: AccountId::generate(
                &ForgeKind::GitHub,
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
            delivery_policy: None,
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
                kind: forgecue_models::ContainerKind::Repository,
            },
            order: 0,
            forge_metadata: None,
        }
    }

    fn mk_store(cap: usize) -> Arc<StateStore> {
        StateStore::new(
            ForgeCueConfig::default(),
            ConfigStatus::ok(String::new()),
            vec![],
            vec![],
            vec![],
            cap,
        )
    }

    #[test]
    fn stale_sync_from_removed_or_reauthed_account_is_discarded() {
        let store = mk_store(32);
        let acct = store.upsert_account(mk_account("1"));
        let gen1 = acct.credential_generation;

        // Re-authenticate -> bumps generation to gen2
        let acct2 = store.upsert_account(mk_account("1"));
        assert!(acct2.credential_generation > gen1);

        // Stale sync returning with gen1 MUST be rejected
        let stale =
            AccountNotifications::new(acct.id.clone(), ForgeKind::GitHub, "github.com", "u1")
                .with_notifications(vec![mk_notif(&acct.id, "t1")])
                .with_synced_at(Some(Utc::now()));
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
        let after_del =
            AccountNotifications::new(acct.id.clone(), ForgeKind::GitHub, "github.com", "u1")
                .with_notifications(vec![mk_notif(&acct.id, "t2")])
                .with_synced_at(Some(Utc::now()));
        assert!(
            store
                .commit_account_sync(acct2.credential_generation, 0, after_del)
                .is_none()
        );
    }

    #[test]
    fn concurrent_user_mark_read_is_not_overwritten_by_older_sync() {
        let store = mk_store(32);
        let acct = store.upsert_account(mk_account("7"));
        let bucket =
            AccountNotifications::new(acct.id.clone(), ForgeKind::GitHub, "github.com", "u7")
                .with_notifications(vec![mk_notif(&acct.id, "t1"), mk_notif(&acct.id, "t2")])
                .with_synced_at(Some(Utc::now()));
        store
            .commit_account_sync(acct.credential_generation, 0, bucket.clone())
            .expect("initial");

        // Sync #2 starts BEFORE user marks t1 as read
        let sync2_start_seq = store.current_mutation_seq();

        // User marks t1 as read while sync #2 is in flight
        store.apply_action_succeeded(
            &acct.id,
            &["t1".to_string()],
            NotificationActionKind::MarkAsRead,
        );
        assert_eq!(store.snapshot().total_count, 1);

        // Sync #2 finishes with old response containing t1 + t2 -> t1 must NOT resurrect!
        let final_list = store
            .commit_account_sync(acct.credential_generation, sync2_start_seq, bucket)
            .expect("commit");
        assert_eq!(final_list.len(), 1);
        assert_eq!(final_list[0].id, "t2");
    }

    #[test]
    fn metadata_refresh_preserves_credential_generation_and_sso_flag() {
        let store = mk_store(32);
        let acct = store.upsert_account(mk_account("8"));
        let gen1 = acct.credential_generation;

        store.commit_account_sync(
            gen1,
            0,
            AccountNotifications::new(acct.id.clone(), ForgeKind::GitHub, "github.com", "u8")
                .with_notifications(vec![mk_notif(&acct.id, "t1")])
                .with_sso_required(true)
                .with_synced_at(Some(Utc::now())),
        );

        let mut refreshed = acct.clone();
        refreshed.user.name = Some("Updated Name".to_string());
        let saved = store
            .update_account_metadata(refreshed)
            .expect("update metadata");
        assert_eq!(saved.credential_generation, gen1);
        assert_eq!(store.credential_generation(&acct.id), Some(gen1));
        assert!(store.snapshot().account_notifications[0].sso_required);
    }

    #[tokio::test]
    async fn transient_error_preserves_notifications_and_avoids_recovery_alert_flood() {
        let store = mk_store(32);
        let acct = store.upsert_account(mk_account("11"));
        let bucket =
            AccountNotifications::new(acct.id.clone(), ForgeKind::GitHub, "github.com", "u11")
                .with_notifications(vec![mk_notif(&acct.id, "t1")])
                .with_synced_at(Some(Utc::now()));
        store
            .commit_account_sync(acct.credential_generation, 0, bucket.clone())
            .expect("initial");

        let (_snap, mut sub) = store.subscribe_with_snapshot(CancellationToken::new());

        // Transient error preserves cached t1!
        assert!(store.commit_account_error(
            acct.credential_generation,
            &acct.id,
            ErrorInfo::new(ErrorKind::Network, "timeout"),
            false,
            true,
            Utc::now(),
        ));
        assert_eq!(store.snapshot().total_count, 1);

        // Recovery poll with same t1 MUST NOT emit NewNotificationsArrived!
        store
            .commit_account_sync(acct.credential_generation, 0, bucket)
            .expect("recovery");

        let ev1 = sub.recv().await.expect("ev1");
        let ev2 = sub.recv().await.expect("ev2");
        assert!(matches!(
            ev1,
            EventStreamItem::Event(StateEvent::StatusChanged { .. })
        ));
        assert!(matches!(
            ev2,
            EventStreamItem::Event(StateEvent::NotificationsUpdated { .. })
        ));
        // No third NewNotificationsArrived event should be queued
        assert!(
            tokio::time::timeout(std::time::Duration::from_millis(20), sub.recv())
                .await
                .is_err()
        );
    }

    #[tokio::test]
    async fn slow_consumer_receives_resync_required_on_lag() {
        let store = mk_store(8);
        let cancel = CancellationToken::new();
        let (_snap, mut sub) = store.subscribe_with_snapshot(cancel);

        // Emit more events than buffer capacity (8) without reading
        for _ in 0..20 {
            store.emit_started();
        }

        let item = sub.recv().await.expect("item");
        assert!(matches!(item, EventStreamItem::ResyncRequired { .. }));
    }

    #[tokio::test]
    async fn widening_sync_scope_clears_synced_accounts_to_suppress_alert_storm() {
        let store = mk_store(32);
        let acct = store.upsert_account(mk_account("21"));

        let mut narrow_cfg = ForgeCueConfig::default();
        narrow_cfg.settings.participating = true;
        narrow_cfg.settings.fetch_all_notifications = false;
        narrow_cfg.settings.max_pages_per_sync = 2;
        store.set_config(narrow_cfg.clone(), ConfigStatus::ok(String::new()));

        let t1 = mk_notif(&acct.id, "t1");
        let hist1 = mk_notif(&acct.id, "hist-1");
        let hist2 = mk_notif(&acct.id, "hist-2");
        let hist3 = mk_notif(&acct.id, "hist-3");

        let initial =
            AccountNotifications::new(acct.id.clone(), ForgeKind::GitHub, "github.com", "u21")
                .with_notifications(vec![t1.clone()])
                .with_synced_at(Some(Utc::now()));
        store
            .commit_account_sync(acct.credential_generation, 0, initial)
            .expect("initial sync");

        let (_snap, mut sub) = store.subscribe_with_snapshot(CancellationToken::new());

        // 1. Widen `participating: true -> false` -> next sync suppresses NewNotificationsArrived.
        let mut wide_part = narrow_cfg.clone();
        wide_part.settings.participating = false;
        store.set_config(wide_part.clone(), ConfigStatus::ok(String::new()));

        let after_part =
            AccountNotifications::new(acct.id.clone(), ForgeKind::GitHub, "github.com", "u21")
                .with_notifications(vec![t1.clone(), hist1.clone()])
                .with_synced_at(Some(Utc::now()));
        store
            .commit_account_sync(acct.credential_generation, 0, after_part)
            .expect("baseline after widening participating");

        // 2. Widen `fetch_all_notifications: false -> true` -> also suppresses alert storm.
        let mut wide_all = wide_part.clone();
        wide_all.settings.fetch_all_notifications = true;
        store.set_config(wide_all.clone(), ConfigStatus::ok(String::new()));

        let after_all =
            AccountNotifications::new(acct.id.clone(), ForgeKind::GitHub, "github.com", "u21")
                .with_notifications(vec![t1.clone(), hist1.clone(), hist2.clone()])
                .with_synced_at(Some(Utc::now()));
        store
            .commit_account_sync(acct.credential_generation, 0, after_all)
            .expect("baseline after widening fetch_all");

        // 3. Widen `max_pages_per_sync: 2 -> 10` -> also suppresses alert storm.
        let mut wide_pages = wide_all.clone();
        wide_pages.settings.max_pages_per_sync = 10;
        store.set_config(wide_pages.clone(), ConfigStatus::ok(String::new()));

        let after_pages =
            AccountNotifications::new(acct.id.clone(), ForgeKind::GitHub, "github.com", "u21")
                .with_notifications(vec![
                    t1.clone(),
                    hist1.clone(),
                    hist2.clone(),
                    hist3.clone(),
                ])
                .with_synced_at(Some(Utc::now()));
        store
            .commit_account_sync(acct.credential_generation, 0, after_pages)
            .expect("baseline after widening max_pages");

        // Drain events so far: ZERO NewNotificationsArrived allowed across all 3 widenings!
        while let Ok(Some(EventStreamItem::Event(ev))) =
            tokio::time::timeout(std::time::Duration::from_millis(20), sub.recv()).await
        {
            assert!(
                !matches!(ev, StateEvent::NewNotificationsArrived { .. }),
                "widening sync scope must suppress historical alert storm, got {ev:?}"
            );
        }

        // 4. Subsequent genuinely new notification (and narrowing scope) MUST still alert!
        let mut narrowed = wide_pages;
        narrowed.settings.max_pages_per_sync = 5;
        store.set_config(narrowed, ConfigStatus::ok(String::new()));

        let genuinely_new =
            AccountNotifications::new(acct.id.clone(), ForgeKind::GitHub, "github.com", "u21")
                .with_notifications(vec![
                    t1,
                    hist1,
                    hist2,
                    hist3,
                    mk_notif(&acct.id, "brand-new"),
                ])
                .with_synced_at(Some(Utc::now()));
        store
            .commit_account_sync(acct.credential_generation, 0, genuinely_new)
            .expect("post-baseline sync");

        let mut arrived_ids = Vec::new();
        while let Ok(Some(EventStreamItem::Event(ev))) =
            tokio::time::timeout(std::time::Duration::from_millis(20), sub.recv()).await
        {
            if let StateEvent::NewNotificationsArrived { notifications, .. } = ev {
                arrived_ids.extend(notifications.into_iter().map(|n| n.id));
            }
        }
        assert_eq!(arrived_ids, vec!["brand-new".to_string()]);
    }

    #[tokio::test]
    async fn commit_not_modified_prunes_settled_delayed_server_rows_preserving_inflight_mutations()
    {
        let store = mk_store(32);
        let mut cfg = ForgeCueConfig::default();
        cfg.settings.delay_notification_state = true;
        cfg.settings.fetch_read_notifications = false;
        store.set_config(cfg.clone(), ConfigStatus::ok(String::new()));

        let acct = store.upsert_account(mk_account("22"));
        let bucket =
            AccountNotifications::new(acct.id.clone(), ForgeKind::GitHub, "github.com", "u22")
                .with_notifications(vec![
                    mk_notif(&acct.id, "t1"),
                    mk_notif(&acct.id, "t2"),
                    mk_notif(&acct.id, "t3"),
                ])
                .with_synced_at(Some(Utc::now()));
        store
            .commit_account_sync(acct.credential_generation, 0, bucket)
            .expect("initial");

        // Mark t1 read BEFORE sync #2 starts -> kept visible with unread=false due to delay_notification_state.
        store.apply_action_succeeded(
            &acct.id,
            &["t1".to_string()],
            NotificationActionKind::MarkAsRead,
        );
        assert_eq!(store.snapshot().total_count, 3);
        assert_eq!(store.snapshot().unread_count, 2);

        // Capture mutation seq as sync #2 starts.
        let sync2_start_seq = store.current_mutation_seq();

        // While sync #2 is in-flight, user marks t2 read -> epoch > sync2_start_seq!
        store.apply_action_succeeded(
            &acct.id,
            &["t2".to_string()],
            NotificationActionKind::MarkAsRead,
        );
        assert_eq!(store.snapshot().total_count, 3);
        assert_eq!(store.snapshot().unread_count, 1);

        let (_snap, mut sub) = store.subscribe_with_snapshot(CancellationToken::new());

        // Sync #2 returns 304 Not Modified (server-owned: empty watermarks):
        // t1 MUST be pruned; t2 (in-flight mutation) and t3 (unread) MUST stay!
        let persisted = store
            .commit_account_not_modified(
                acct.credential_generation,
                sync2_start_seq,
                &acct.id,
                Utc::now(),
                &HashMap::new(),
            )
            .expect("pruned delayed row must return updated persisted list");
        let remaining_ids: Vec<&str> = persisted.iter().map(|n| n.id.as_str()).collect();
        assert_eq!(remaining_ids, vec!["t2", "t3"]);
        assert_eq!(store.snapshot().total_count, 2);
        assert_eq!(store.snapshot().unread_count, 1);

        let ev = tokio::time::timeout(std::time::Duration::from_millis(20), sub.recv())
            .await
            .expect("event")
            .expect("some");
        assert!(matches!(
            ev,
            EventStreamItem::Event(StateEvent::NotificationsUpdated {
                total_count: 2,
                unread_count: 1,
                ..
            })
        ));

        // Sync #3 starts after t2's mutation and returns 304 -> t2 now settles cleanly!
        let sync3_start_seq = store.current_mutation_seq();
        let persisted2 = store
            .commit_account_not_modified(
                acct.credential_generation,
                sync3_start_seq,
                &acct.id,
                Utc::now(),
                &HashMap::new(),
            )
            .expect("t2 must settle on next 304");
        assert_eq!(persisted2.len(), 1);
        assert_eq!(persisted2[0].id, "t3");

        // When fetch_read_notifications == true, read rows MUST NOT be pruned on 304.
        cfg.settings.fetch_read_notifications = true;
        store.set_config(cfg, ConfigStatus::ok(String::new()));
        store.apply_action_succeeded(
            &acct.id,
            &["t3".to_string()],
            NotificationActionKind::MarkAsRead,
        );
        let seq4 = store.current_mutation_seq();
        assert!(
            store
                .commit_account_not_modified(
                    acct.credential_generation,
                    seq4,
                    &acct.id,
                    Utc::now(),
                    &HashMap::new(),
                )
                .is_none(),
            "fetch_read_notifications=true must preserve read rows on 304"
        );
        assert_eq!(store.snapshot().total_count, 1);
        assert_eq!(store.snapshot().unread_count, 0);
    }

    #[tokio::test]
    async fn facet_categories_and_snapshot_counts_respect_portable_and_local_account_filters() {
        use forgecue_models::{NotificationUser, SearchToken, Urgency, UserTypeFilter};

        let store = mk_store(32);
        let acct1 = store.upsert_account(mk_account("31"));
        let acct2 = store.upsert_account(mk_account("32"));

        let mut human_review = mk_notif(&acct1.id, "r-human");
        human_review.reason = NotificationReason::ReviewRequested;
        human_review.subject.subject_type = SubjectType::PullRequest;
        human_review.subject.author = Some(NotificationUser {
            login: "alice".to_string(),
            name: None,
            avatar_url: None,
            html_url: None,
            user_type: UserType::User,
        });

        let mut bot_review = mk_notif(&acct1.id, "r-bot");
        bot_review.reason = NotificationReason::ReviewRequested;
        bot_review.subject.subject_type = SubjectType::PullRequest;
        bot_review.subject.author = Some(NotificationUser {
            login: "dependabot[bot]".to_string(),
            name: None,
            avatar_url: None,
            html_url: None,
            user_type: UserType::Bot,
        });

        let mut mention_other_org = mk_notif(&acct1.id, "m-other");
        mention_other_org.reason = NotificationReason::Mention;
        mention_other_org.repository.full_name = "other/repo".to_string();
        mention_other_org.repository.owner.login = "other".to_string();

        let mut acct2_review = mk_notif(&acct2.id, "r-acct2");
        acct2_review.reason = NotificationReason::ReviewRequested;
        acct2_review.subject.subject_type = SubjectType::PullRequest;

        let mut acct2_alert = mk_notif(&acct2.id, "a-acct2");
        acct2_alert.reason = NotificationReason::SecurityAlert;
        acct2_alert.subject.urgency = Some(Urgency::High);

        store
            .commit_account_sync(
                acct1.credential_generation,
                0,
                AccountNotifications::new(acct1.id.clone(), ForgeKind::GitHub, "github.com", "u31")
                    .with_notifications(vec![human_review, bot_review, mention_other_org])
                    .with_synced_at(Some(Utc::now())),
            )
            .expect("sync1");
        store
            .commit_account_sync(
                acct2.credential_generation,
                0,
                AccountNotifications::new(acct2.id.clone(), ForgeKind::GitHub, "github.com", "u32")
                    .with_notifications(vec![acct2_review, acct2_alert])
                    .with_synced_at(Some(Utc::now())),
            )
            .expect("sync2");

        // Enable portable filters (hide_bots + exclude org:other) and local account filter to acct1.
        let mut cfg = ForgeCueConfig::default();
        cfg.filters.hide_bots = true;
        cfg.filters
            .exclude_search_tokens
            .push(SearchToken::parse("org:other").expect("token"));
        store.set_config(cfg, ConfigStatus::ok(String::new()));

        let (_snap, mut sub) = store.subscribe_with_snapshot(CancellationToken::new());
        store.set_local_account_filters(vec![acct1.id.clone()]);

        let ev = tokio::time::timeout(std::time::Duration::from_millis(20), sub.recv())
            .await
            .expect("event")
            .expect("some");
        assert!(matches!(
            ev,
            EventStreamItem::Event(StateEvent::NotificationsUpdated {
                total_count: 1,
                unread_count: 1,
                ..
            })
        ));

        let snap = store.snapshot();
        let facets = store.facet_counts();

        // Snapshot totals reflect portable filters + local_account_filters.
        assert_eq!(snap.total_count, 1);
        assert_eq!(snap.unread_count, 1);
        assert_eq!(snap.badge_count, 1);
        assert_eq!(snap.urgent_unread_count, 0);

        // per_account_unread stays populated for ALL enrolled accounts so sidebar account rows work.
        assert_eq!(snap.per_account_unread.get(&acct1.id), Some(&1));
        assert_eq!(snap.per_account_unread.get(&acct2.id), Some(&2));

        // Sidebar categories strictly respect active filters & local_account_filters (never > All).
        assert_eq!(facets.categories.get(&InboxCategory::All), Some(&1));
        assert_eq!(facets.categories.get(&InboxCategory::Unread), Some(&1));
        assert_eq!(facets.categories.get(&InboxCategory::Reviews), Some(&1));
        assert_eq!(facets.categories.get(&InboxCategory::Mentions), None);
        assert_eq!(facets.categories.get(&InboxCategory::Alerts), None);
        for &cat in InboxCategory::ALL {
            assert!(
                facets.categories.get(&cat).copied().unwrap_or(0) <= snap.total_count,
                "category {cat:?} count must never exceed snapshot.total_count"
            );
        }

        // Disjunctive filter-picker facets still expose ALL unfiltered options for Settings -> Filters.
        assert_eq!(facets.user_types.get(&UserTypeFilter::Bot), Some(&1));
        assert_eq!(facets.accounts.get(&acct1.id), Some(&3));
        assert_eq!(facets.accounts.get(&acct2.id), Some(&2));
        assert_eq!(
            facets.reasons.get(&NotificationReason::ReviewRequested),
            Some(&3)
        );
    }
}
