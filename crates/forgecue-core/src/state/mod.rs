//! Single authoritative state owner with monotonic revisions, epoch guards,
//! race-free snapshot+subscription handshakes, Copy-on-Write notification buckets,
//! and bounded backpressure.

mod accounts;
mod bus;
mod query;
pub(crate) mod reconcile;
mod sync_commit;

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, RwLock, RwLockReadGuard, RwLockWriteGuard};

use chrono::{DateTime, Utc};
use forgecue_models::{
    Account, AccountId, AccountNotifications, AccountStatusRef, ActionFailure, ConfigStatus,
    CoreError, EngineStateSnapshot, ErrorInfo, ForgeCueConfig, ForgeKind, InboxStatusInput,
    Notification, ProviderDescriptor, ReviewRequestType, StateEvent,
    all_accounts_lost_connection_refs, derive_global_error_from_refs,
    derive_inbox_status_from_refs,
};
use serde::{Deserialize, Serialize};
use tokio::sync::{broadcast, watch};

pub use bus::{DEFAULT_EVENT_CHANNEL_CAPACITY, EventSubscription, ProgressSubscription};
pub(crate) use sync_commit::ActionSqlDelta;

use reconcile::{compute_snapshot_metrics, count_filtered};

/// Explicit engine lifecycle phase.
///
/// An engine transitions monotonically `Created -> Running -> ShutDown` (or `Created -> ShutDown`)
/// and is single-use: once shut down, construct a fresh [`crate::CoreEngine`] to restart.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LifecycleState {
    /// Built and hydrated from storage; background schedulers not yet started.
    Created,
    /// Started and actively running (with schedulers if enabled).
    Running,
    /// Shut down; mutating and network operations return [`forgecue_models::ErrorKind::NotRunning`].
    ShutDown,
}

/// Internal Copy-on-Write account notification bucket avoiding full-inbox cloning on reads.
#[derive(Clone)]
pub(super) struct AccountBucket {
    pub account_id: AccountId,
    pub forge: ForgeKind,
    pub hostname: String,
    pub account_login: String,
    pub notifications: Arc<Vec<Notification>>,
    pub error: Option<ErrorInfo>,
    pub sso_required: bool,
    pub transport_failure: bool,
    pub synced_at: Option<DateTime<Utc>>,
}

impl AccountBucket {
    pub(super) fn empty(
        account_id: AccountId,
        forge: ForgeKind,
        hostname: String,
        account_login: String,
    ) -> Self {
        Self {
            account_id,
            forge,
            hostname,
            account_login,
            notifications: Arc::new(Vec::new()),
            error: None,
            sso_required: false,
            transport_failure: false,
            synced_at: None,
        }
    }

    pub(super) fn from_account_notifications(an: AccountNotifications) -> Self {
        Self {
            account_id: an.account_id,
            forge: an.forge,
            hostname: an.hostname,
            account_login: an.account_login,
            notifications: Arc::new(an.notifications),
            error: an.error,
            sso_required: an.sso_required,
            transport_failure: an.transport_failure,
            synced_at: an.synced_at,
        }
    }

    pub(super) fn to_account_notifications(&self) -> AccountNotifications {
        let mut out = AccountNotifications::new(
            self.account_id.clone(),
            self.forge.clone(),
            self.hostname.clone(),
            self.account_login.clone(),
        )
        .with_notifications((*self.notifications).clone())
        .with_sso_required(self.sso_required)
        .with_synced_at(self.synced_at);
        out.error.clone_from(&self.error);
        out.transport_failure = self.transport_failure;
        out
    }

    /// Zero-copy borrowed status view for inbox/error derivation.
    pub(super) fn as_status_ref(&self) -> AccountStatusRef<'_> {
        AccountStatusRef::new(self.error.as_ref(), self.transport_failure)
    }
}

pub(super) fn status_refs(
    buckets: &[AccountBucket],
) -> impl Iterator<Item = AccountStatusRef<'_>> + Clone {
    buckets.iter().map(AccountBucket::as_status_ref)
}

pub(super) struct InnerState {
    pub revision: u64,
    pub reset_epoch: u64,
    pub lifecycle_phase: LifecycleState,
    pub stopped_revision: Option<u64>,
    pub is_online: bool,
    pub is_paused: bool,
    pub is_loading: bool,
    pub is_recovering: bool,
    pub config: ForgeCueConfig,
    pub config_status: ConfigStatus,
    pub accounts: Vec<Account>,
    pub account_notifications: Vec<AccountBucket>,
    pub local_account_filters: Vec<AccountId>,
    /// Failure map keyed by `(account_id, notification_id)`.
    pub action_failures: HashMap<(AccountId, String), ActionFailure>,
    /// Active per-account credential generation to drop stale responses after delete/re-auth.
    pub credential_generations: HashMap<AccountId, u64>,
    /// Monotonic per-account generation high-water mark so removing & re-enrolling an account
    /// always advances to a strictly higher generation (never reusing generation 1).
    pub highest_credential_generations: HashMap<AccountId, u64>,
    /// Per-thread monotonic mutation epoch to prevent older in-flight syncs from
    /// resurrecting a notification a user just marked read/done/unsubscribed.
    pub mutation_epochs: HashMap<(AccountId, String), u64>,
    /// Preserved review-request classifications across polls (`(account_id, thread_id) -> types`).
    pub carried_review_requests: HashMap<(AccountId, String), Vec<ReviewRequestType>>,
    pub global_mutation_seq: u64,
    /// Per-account set tracking whether each account has completed its initial sync in this session.
    pub synced_accounts: HashSet<AccountId>,
    pub last_sync_at: Option<DateTime<Utc>>,
    /// Registered provider descriptors (including custom third-party adapters) for accurate
    /// category, ownership, urgency, and display-name resolution.
    pub provider_descriptors: Arc<HashMap<ForgeKind, ProviderDescriptor>>,
}

/// Authoritative in-memory state coordinator.
///
/// Invariants:
/// - `RwLock` guards are NEVER held across `.await` points.
/// - Every visible mutation increments `revision` monotonically and publishes its
///   `StateEvent` **before** releasing the write guard, guaranteeing strict FIFO
///   revision ordering across concurrent writers (including `EngineStarted` vs `EngineStopped`).
/// - Stale sync/action outputs (older `credential_generation`, older `reset_epoch`, or
///   pre-mutation `sync_epoch`) cannot overwrite newer local or re-authenticated state.
pub struct StateStore {
    pub(super) inner: RwLock<InnerState>,
    pub(super) events_tx: broadcast::Sender<StateEvent>,
    pub(super) progress_tx: watch::Sender<forgecue_models::SyncProgress>,
}

impl std::fmt::Debug for StateStore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("StateStore")
            .field("revision", &self.revision())
            .field("lifecycle_state", &self.lifecycle_state())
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
        let (progress_tx, _) = watch::channel(forgecue_models::SyncProgress::default());

        let mut credential_generations = HashMap::with_capacity(accounts.len());
        let mut highest_credential_generations = HashMap::with_capacity(accounts.len());
        for acct in &accounts {
            credential_generations.insert(acct.id.clone(), acct.credential_generation);
            highest_credential_generations.insert(acct.id.clone(), acct.credential_generation);
        }

        let buckets = initial_buckets
            .into_iter()
            .map(AccountBucket::from_account_notifications)
            .collect();

        let inner = InnerState {
            revision: 1,
            reset_epoch: 0,
            lifecycle_phase: LifecycleState::Created,
            stopped_revision: None,
            is_online: true,
            is_paused: false,
            is_loading: false,
            is_recovering: false,
            config,
            config_status,
            accounts,
            account_notifications: buckets,
            local_account_filters,
            action_failures: HashMap::new(),
            credential_generations,
            highest_credential_generations,
            mutation_epochs: HashMap::new(),
            carried_review_requests: HashMap::new(),
            global_mutation_seq: 0,
            synced_accounts: HashSet::new(),
            last_sync_at: None,
            provider_descriptors: Arc::new(HashMap::new()),
        };

        Arc::new(Self {
            inner: RwLock::new(inner),
            events_tx,
            progress_tx,
        })
    }

    pub(super) fn read_state(&self) -> RwLockReadGuard<'_, InnerState> {
        self.inner
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    pub(super) fn write_state(&self) -> RwLockWriteGuard<'_, InnerState> {
        self.inner
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Populate registered provider descriptors (including custom adapters) so queries, facets,
    /// urgency scoring, sorting, and grouping resolve custom [`ForgeKind::Custom`] metadata.
    pub fn set_provider_descriptors(&self, descriptors: Vec<ProviderDescriptor>) {
        let map: HashMap<ForgeKind, ProviderDescriptor> = descriptors
            .into_iter()
            .map(|d| (d.forge.clone(), d))
            .collect();
        self.set_provider_descriptors_arc(Arc::new(map));
    }

    /// Share a pre-built provider descriptor map with `CoreEngine` without duplicating allocations.
    pub(crate) fn set_provider_descriptors_arc(
        &self,
        descriptors: Arc<HashMap<ForgeKind, ProviderDescriptor>>,
    ) {
        let mut g = self.write_state();
        g.provider_descriptors = descriptors;
    }

    pub fn revision(&self) -> u64 {
        self.read_state().revision
    }

    pub fn reset_epoch(&self) -> u64 {
        self.read_state().reset_epoch
    }

    pub fn lifecycle_state(&self) -> LifecycleState {
        self.read_state().lifecycle_phase
    }

    pub fn stopped_revision(&self) -> Option<u64> {
        self.read_state().stopped_revision
    }

    pub fn current_mutation_seq(&self) -> u64 {
        self.read_state().global_mutation_seq
    }

    pub fn credential_generation(&self, account_id: &AccountId) -> Option<u64> {
        self.read_state()
            .credential_generations
            .get(account_id)
            .copied()
    }

    pub fn config(&self) -> ForgeCueConfig {
        self.read_state().config.clone()
    }

    pub fn config_status(&self) -> ConfigStatus {
        self.read_state().config_status.clone()
    }

    pub fn local_account_filters(&self) -> Vec<AccountId> {
        self.read_state().local_account_filters.clone()
    }

    pub fn accounts(&self) -> Vec<Account> {
        self.read_state().accounts.clone()
    }

    pub fn has_accounts(&self) -> bool {
        !self.read_state().accounts.is_empty()
    }

    pub fn is_online(&self) -> bool {
        self.read_state().is_online
    }

    /// Cheap lock-read check for the background scheduler (`(is_paused, is_online, has_accounts)`).
    pub fn scheduler_flags(&self) -> (bool, bool, bool) {
        let g = self.read_state();
        (g.is_paused, g.is_online, !g.accounts.is_empty())
    }

    /// Cheap lock-read check used by recovery-window evaluation without cloning notifications.
    pub fn all_accounts_lost_connection(&self) -> bool {
        let g = self.read_state();
        all_accounts_lost_connection_refs(status_refs(&g.account_notifications))
    }

    pub fn find_account(&self, account_id: &AccountId) -> Option<Account> {
        self.read_state()
            .accounts
            .iter()
            .find(|a| &a.id == account_id)
            .cloned()
    }

    pub fn find_notification(
        &self,
        account_id: &AccountId,
        notification_id: &str,
    ) -> Option<Notification> {
        self.read_state()
            .account_notifications
            .iter()
            .find(|b| &b.account_id == account_id)
            .and_then(|b| {
                b.notifications
                    .iter()
                    .find(|n| n.id == notification_id)
                    .cloned()
            })
    }

    pub fn account_has_error(&self, account_id: &AccountId) -> bool {
        self.read_state()
            .account_notifications
            .iter()
            .find(|b| &b.account_id == account_id)
            .is_some_and(|b| b.error.is_some())
    }

    /// Atomically transition `Created -> Running` and broadcast `StateEvent::EngineStarted`
    /// under the same write guard used by `transition_to_stopped`, making it mathematically
    /// impossible for `EngineStarted` to ever be emitted after `EngineStopped`.
    ///
    /// Returns `Ok(true)` if transitioned from `Created`, `Ok(false)` if already `Running`,
    /// or `Err(CoreError::not_running())` if already `ShutDown`.
    pub fn transition_to_started(&self) -> Result<bool, CoreError> {
        let mut g = self.write_state();
        match g.lifecycle_phase {
            LifecycleState::ShutDown => Err(CoreError::not_running()),
            LifecycleState::Running => Ok(false),
            LifecycleState::Created => {
                g.lifecycle_phase = LifecycleState::Running;
                g.revision += 1;
                let rev = g.revision;
                let _ = self
                    .events_tx
                    .send(StateEvent::EngineStarted { revision: rev });
                Ok(true)
            }
        }
    }

    /// Mark lifecycle as `ShutDown` without yet broadcasting `EngineStopped` (used at the
    /// start of graceful `shutdown()` so concurrent `start()` calls immediately see `ShutDown`
    /// while background tasks drain before `EngineStopped` is published).
    pub fn mark_shut_down(&self) {
        let mut g = self.write_state();
        g.lifecycle_phase = LifecycleState::ShutDown;
    }

    /// Atomically transition to `ShutDown` and broadcast `StateEvent::EngineStopped` at most once.
    /// Returns `true` if this call emitted `EngineStopped`.
    pub fn transition_to_stopped(&self) -> bool {
        let mut g = self.write_state();
        g.lifecycle_phase = LifecycleState::ShutDown;
        if g.stopped_revision.is_some() {
            return false;
        }
        g.revision += 1;
        let rev = g.revision;
        g.stopped_revision = Some(rev);
        let _ = self
            .events_tx
            .send(StateEvent::EngineStopped { revision: rev });
        true
    }

    /// Capture an immutable point-in-time snapshot of all engine state.
    pub fn snapshot(&self) -> EngineStateSnapshot {
        let g = self.read_state();
        let status = derive_inbox_status_from_refs(
            InboxStatusInput {
                is_online: g.is_online,
                is_loading: g.is_loading,
                is_paused: g.is_paused,
                is_recovering: g.is_recovering,
            },
            status_refs(&g.account_notifications),
        );
        let global_error =
            derive_global_error_from_refs(status, status_refs(&g.account_notifications));
        let prov_ref = (!g.provider_descriptors.is_empty()).then_some(&*g.provider_descriptors);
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
        snap.account_notifications = g
            .account_notifications
            .iter()
            .map(AccountBucket::to_account_notifications)
            .collect();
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

    pub fn set_flags(
        &self,
        is_online: Option<bool>,
        is_paused: Option<bool>,
        is_loading: Option<bool>,
        is_recovering: Option<bool>,
    ) {
        let mut g = self.write_state();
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
        let status = derive_inbox_status_from_refs(
            InboxStatusInput {
                is_online: g.is_online,
                is_loading: g.is_loading,
                is_paused: g.is_paused,
                is_recovering: g.is_recovering,
            },
            status_refs(&g.account_notifications),
        );
        let global_error =
            derive_global_error_from_refs(status, status_refs(&g.account_notifications));
        let _ = self.events_tx.send(StateEvent::StatusChanged {
            revision: g.revision,
            status,
            is_online: g.is_online,
            is_paused: g.is_paused,
            global_error,
        });
    }

    pub fn set_config(&self, config: ForgeCueConfig, status: ConfigStatus) {
        let mut g = self.write_state();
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
        let mut g = self.write_state();
        g.config_status = status.clone();
        g.revision += 1;
        let _ = self.events_tx.send(StateEvent::ConfigChanged {
            revision: g.revision,
            status,
        });
    }

    pub fn set_local_account_filters(&self, ids: Vec<AccountId>) {
        let mut g = self.write_state();
        g.local_account_filters = ids;
        g.revision += 1;
        let prov_ref = (!g.provider_descriptors.is_empty()).then_some(&*g.provider_descriptors);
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

    /// Wipe all runtime account & notification state (for Full Reset), advancing `reset_epoch`
    /// monotonically and returning the new epoch.
    pub fn clear_all(&self) -> u64 {
        let mut g = self.write_state();
        g.reset_epoch += 1;
        let new_epoch = g.reset_epoch;
        g.accounts.clear();
        g.account_notifications.clear();
        g.local_account_filters.clear();
        g.action_failures.clear();
        g.credential_generations.clear();
        g.highest_credential_generations.clear();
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
        new_epoch
    }
}

#[cfg(test)]
mod tests {
    use forgecue_models::{
        AuthMethod, AuthenticatedUser, ErrorKind, EventStreamItem, ForgeKind, GroupBy,
        InboxCategory, NotificationActionKind, NotificationQuery, NotificationReason, PlatformKind,
        Repository, RepositoryOwner, SortOrder, SourceCategory, Subject, SubjectType, Urgency,
        UserType,
    };
    use tokio_util::sync::CancellationToken;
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
        assert!(
            store
                .commit_account_sync(gen1, 0, 0, stale.clone())
                .is_none()
        );
        assert_eq!(store.snapshot().total_count, 0);

        // Sync with gen2 succeeds
        assert!(
            store
                .commit_account_sync(acct2.credential_generation, 0, 0, stale)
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
                .commit_account_sync(acct2.credential_generation, 0, 0, after_del)
                .is_none()
        );

        // Re-enroll same account after removal -> MUST advance to gen3 (never reuse gen1 or gen2)!
        let acct3 = store.upsert_account(mk_account("1"));
        assert!(acct3.credential_generation > acct2.credential_generation);
    }

    #[test]
    fn stale_action_from_removed_and_reenrolled_account_cannot_corrupt_gen2_state() {
        let store = mk_store(32);
        let acct1 = store.upsert_account(mk_account("50"));
        assert_eq!(acct1.credential_generation, 1);

        // Remove and re-enroll the same account -> advances to generation 2!
        assert!(store.remove_account(&acct1.id));
        let acct2 = store.upsert_account(mk_account("50"));
        assert_eq!(acct2.id, acct1.id);
        assert_eq!(acct2.credential_generation, 2);

        store
            .commit_account_sync(
                acct2.credential_generation,
                0,
                0,
                AccountNotifications::new(acct2.id.clone(), ForgeKind::GitHub, "github.com", "u50")
                    .with_notifications(vec![mk_notif(&acct2.id, "t1")])
                    .with_synced_at(Some(Utc::now())),
            )
            .expect("gen2 sync");

        // Stale gen-1 action MUST be rejected for both success and failure!
        assert!(
            store
                .apply_action_succeeded(
                    &acct1.id,
                    acct1.credential_generation,
                    0,
                    &["t1".to_string()],
                    NotificationActionKind::MarkAsRead,
                )
                .is_none()
        );
        assert!(!store.record_action_failure(
            &acct1.id,
            acct1.credential_generation,
            0,
            "t1",
            NotificationActionKind::MarkAsRead,
            ErrorInfo::new(ErrorKind::Network, "stale failure"),
        ));
        assert_eq!(store.snapshot().unread_count, 1);
        assert_eq!(store.snapshot().action_failures.len(), 0);

        // Current gen-2 action succeeds cleanly!
        assert!(
            store
                .apply_action_succeeded(
                    &acct2.id,
                    acct2.credential_generation,
                    0,
                    &["t1".to_string()],
                    NotificationActionKind::MarkAsRead,
                )
                .is_some()
        );
        assert_eq!(store.snapshot().total_count, 0);
    }

    #[test]
    fn clear_all_bumps_reset_epoch_rejecting_pre_reset_commits_and_actions() {
        let store = mk_store(32);
        let acct1 = store.upsert_account(mk_account("60"));
        let epoch0 = store.reset_epoch();
        assert_eq!(epoch0, 0);

        let epoch1 = store.clear_all();
        assert_eq!(epoch1, 1);
        assert_eq!(store.reset_epoch(), 1);

        // Re-enroll same account after full_reset -> starts at gen 1 again, but reset_epoch is 1!
        let acct_after = store.upsert_account(mk_account("60"));
        assert_eq!(acct_after.credential_generation, 1);

        // Pre-reset sync (gen 1, epoch 0) MUST be rejected!
        let stale =
            AccountNotifications::new(acct1.id.clone(), ForgeKind::GitHub, "github.com", "u60")
                .with_notifications(vec![mk_notif(&acct1.id, "stale-1")])
                .with_synced_at(Some(Utc::now()));
        assert!(
            store
                .commit_account_sync(1, epoch0, 0, stale.clone())
                .is_none()
        );
        assert!(!store.commit_account_error(
            1,
            epoch0,
            &acct1.id,
            ErrorInfo::new(ErrorKind::Network, "stale"),
            false,
            true,
            Utc::now(),
        ));
        assert!(
            store
                .apply_action_succeeded(
                    &acct1.id,
                    1,
                    epoch0,
                    &["stale-1".to_string()],
                    NotificationActionKind::MarkAsDone,
                )
                .is_none()
        );

        // Post-reset sync (gen 1, epoch 1) succeeds!
        assert!(store.commit_account_sync(1, epoch1, 0, stale).is_some());
        assert_eq!(store.snapshot().total_count, 1);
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
            .commit_account_sync(acct.credential_generation, 0, 0, bucket.clone())
            .expect("initial");

        // Sync #2 starts BEFORE user marks t1 as read
        let sync2_start_seq = store.current_mutation_seq();

        // User marks t1 as read while sync #2 is in flight
        store.apply_action_succeeded(
            &acct.id,
            acct.credential_generation,
            0,
            &["t1".to_string()],
            NotificationActionKind::MarkAsRead,
        );
        assert_eq!(store.snapshot().total_count, 1);

        // Sync #2 finishes with old response containing t1 + t2 -> t1 must NOT resurrect!
        let final_list = store
            .commit_account_sync(acct.credential_generation, 0, sync2_start_seq, bucket)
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
            .commit_account_sync(acct.credential_generation, 0, 0, bucket.clone())
            .expect("initial");

        let (_snap, mut sub) = store.subscribe_with_snapshot(CancellationToken::new());

        // Transient error preserves cached t1!
        assert!(store.commit_account_error(
            acct.credential_generation,
            0,
            &acct.id,
            ErrorInfo::new(ErrorKind::Network, "timeout"),
            false,
            true,
            Utc::now(),
        ));
        assert_eq!(store.snapshot().total_count, 1);

        // Recovery poll with same t1 MUST NOT emit NewNotificationsArrived!
        store
            .commit_account_sync(acct.credential_generation, 0, 0, bucket)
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
        assert!(
            tokio::time::timeout(std::time::Duration::from_millis(20), sub.recv())
                .await
                .is_err()
        );
    }

    #[tokio::test]
    async fn slow_consumer_receives_resync_required_and_never_drops_engine_stopped() {
        let store = mk_store(8);
        let shutdown = CancellationToken::new();
        let (_snap, mut sub) = store.subscribe_with_snapshot(shutdown.clone());

        // Overflow channel capacity (8) without reading
        for i in 0..20 {
            store.set_flags(None, None, Some(i % 2 == 0), None);
        }
        // Now shut down the store and trigger shutdown signal (EngineStopped is at latest revision!)
        assert!(store.transition_to_stopped());
        shutdown.cancel();

        // 1. Consumer first receives ResyncRequired (bumping min_revision_exclusive to latest)
        let first = sub.recv().await.expect("resync");
        assert!(matches!(first, EventStreamItem::ResyncRequired { .. }));

        // 2. Consumer MUST still receive EngineStopped exactly once before None!
        let second = sub.recv().await.expect("engine stopped after lag");
        assert!(matches!(
            second,
            EventStreamItem::Event(StateEvent::EngineStopped { .. })
        ));

        // 3. Stream terminates cleanly with None
        assert!(sub.recv().await.is_none());
    }

    #[tokio::test]
    async fn lifecycle_transitions_never_emit_started_after_stopped() {
        let store = mk_store(16);
        let shutdown = CancellationToken::new();
        let (_snap, mut sub) = store.subscribe_with_snapshot(shutdown.clone());

        assert!(store.transition_to_stopped());
        shutdown.cancel();

        // Starting after stop MUST fail with NotRunning and emit zero EngineStarted events!
        let err = store
            .transition_to_started()
            .expect_err("cannot start after stop");
        assert_eq!(err.kind, ErrorKind::NotRunning);

        let ev = sub.recv().await.expect("stopped event");
        assert!(matches!(
            ev,
            EventStreamItem::Event(StateEvent::EngineStopped { .. })
        ));
        assert!(sub.recv().await.is_none());
    }

    #[test]
    fn custom_provider_urgency_is_used_in_sorting_stabilization_and_os_alerts() {
        let store = mk_store(32);
        let custom_feed = ForgeKind::custom("custom-rss").expect("custom feed");
        let desc =
            ProviderDescriptor::custom(custom_feed.clone(), "Custom RSS", SourceCategory::Feed);
        store.set_provider_descriptors(vec![desc]);

        let mut cfg = ForgeCueConfig::default();
        cfg.ui.group_by = GroupBy::Urgency;
        store.set_config(cfg, ConfigStatus::ok(String::new()));

        let mut feed_acct = mk_account("rss");
        feed_acct.id = AccountId::from_raw("custom-rss:news.example:1:public");
        feed_acct.forge = custom_feed.clone();
        feed_acct.delivery_policy = Some(
            forgecue_models::AccountDeliveryPolicy::default()
                .with_notify_os(true)
                .with_min_notify_urgency(Some(Urgency::Normal)),
        );
        let feed_acct = store.upsert_account(feed_acct);
        let gh_acct = store.upsert_account(mk_account("gh"));

        let now = Utc::now();
        let mut custom_item = mk_notif(&feed_acct.id, "rss-1");
        custom_item.forge = custom_feed.clone();
        custom_item.reason = NotificationReason::Subscribed;
        custom_item.subject.subject_type = SubjectType::Other;
        custom_item.updated_at = now + chrono::Duration::seconds(60);

        let mut gh_item = mk_notif(&gh_acct.id, "gh-1");
        gh_item.updated_at = now;

        // Initial baseline sync for feed account
        store
            .commit_account_sync(
                feed_acct.credential_generation,
                0,
                0,
                AccountNotifications::new(
                    feed_acct.id.clone(),
                    custom_feed.clone(),
                    "news.example",
                    "rss",
                )
                .with_synced_at(Some(now)),
            )
            .expect("feed baseline");

        let (_snap, mut sub) = store.subscribe_with_snapshot(CancellationToken::new());

        // Second sync introduces custom_item (urgency Low because SourceCategory::Feed) while
        // delivery_policy requires min_notify_urgency = Normal -> MUST NOT fire OS alert!
        store
            .commit_account_sync(
                feed_acct.credential_generation,
                0,
                0,
                AccountNotifications::new(feed_acct.id.clone(), custom_feed, "news.example", "rss")
                    .with_notifications(vec![custom_item])
                    .with_synced_at(Some(now)),
            )
            .expect("feed sync 2");

        // Sync GitHub account (Normal urgency, older timestamp)
        store
            .commit_account_sync(
                gh_acct.credential_generation,
                0,
                0,
                AccountNotifications::new(
                    gh_acct.id.clone(),
                    ForgeKind::GitHub,
                    "github.com",
                    "ugh",
                )
                .with_notifications(vec![gh_item])
                .with_synced_at(Some(now)),
            )
            .expect("gh sync");

        // Verify sorting by UrgencyThenUpdated places Normal GitHub ahead of newer Low custom-rss
        let sorted = store.query_notifications(
            &NotificationQuery::new().with_sort(SortOrder::UrgencyThenUpdated),
        );
        assert_eq!(sorted.len(), 2);
        assert_eq!(sorted[0].id, "gh-1");
        assert_eq!(sorted[1].id, "rss-1");

        // Verify stabilized order under GroupBy::Urgency also places Normal GitHub at order 0!
        let stabilized =
            store.query_notifications(&NotificationQuery::new().with_sort(SortOrder::Stabilized));
        assert_eq!(stabilized[0].id, "gh-1");
        assert_eq!(stabilized[1].id, "rss-1");

        // Verify zero NewNotificationsArrived emitted for the Low-urgency custom-rss item
        while let Ok(ev) = sub.try_recv_for_test() {
            assert!(
                !matches!(ev, StateEvent::NewNotificationsArrived { .. }),
                "custom Feed Low-urgency item must respect min_notify_urgency=Normal, got {ev:?}"
            );
        }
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
            .commit_account_sync(acct.credential_generation, 0, 0, initial)
            .expect("initial sync");

        let (_snap, mut sub) = store.subscribe_with_snapshot(CancellationToken::new());

        let mut wide_part = narrow_cfg.clone();
        wide_part.settings.participating = false;
        store.set_config(wide_part.clone(), ConfigStatus::ok(String::new()));

        let after_part =
            AccountNotifications::new(acct.id.clone(), ForgeKind::GitHub, "github.com", "u21")
                .with_notifications(vec![t1.clone(), hist1.clone()])
                .with_synced_at(Some(Utc::now()));
        store
            .commit_account_sync(acct.credential_generation, 0, 0, after_part)
            .expect("baseline after widening participating");

        let mut wide_all = wide_part.clone();
        wide_all.settings.fetch_all_notifications = true;
        store.set_config(wide_all.clone(), ConfigStatus::ok(String::new()));

        let after_all =
            AccountNotifications::new(acct.id.clone(), ForgeKind::GitHub, "github.com", "u21")
                .with_notifications(vec![t1.clone(), hist1.clone(), hist2.clone()])
                .with_synced_at(Some(Utc::now()));
        store
            .commit_account_sync(acct.credential_generation, 0, 0, after_all)
            .expect("baseline after widening fetch_all");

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
            .commit_account_sync(acct.credential_generation, 0, 0, after_pages)
            .expect("baseline after widening max_pages");

        while let Ok(Some(EventStreamItem::Event(ev))) =
            tokio::time::timeout(std::time::Duration::from_millis(20), sub.recv()).await
        {
            assert!(
                !matches!(ev, StateEvent::NewNotificationsArrived { .. }),
                "widening sync scope must suppress historical alert storm, got {ev:?}"
            );
        }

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
            .commit_account_sync(acct.credential_generation, 0, 0, genuinely_new)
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
            .commit_account_sync(acct.credential_generation, 0, 0, bucket)
            .expect("initial");

        store.apply_action_succeeded(
            &acct.id,
            acct.credential_generation,
            0,
            &["t1".to_string()],
            NotificationActionKind::MarkAsRead,
        );
        assert_eq!(store.snapshot().total_count, 3);
        assert_eq!(store.snapshot().unread_count, 2);

        let sync2_start_seq = store.current_mutation_seq();

        store.apply_action_succeeded(
            &acct.id,
            acct.credential_generation,
            0,
            &["t2".to_string()],
            NotificationActionKind::MarkAsRead,
        );
        assert_eq!(store.snapshot().total_count, 3);
        assert_eq!(store.snapshot().unread_count, 1);

        let (_snap, mut sub) = store.subscribe_with_snapshot(CancellationToken::new());

        let persisted = store
            .commit_account_not_modified(
                acct.credential_generation,
                0,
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

        let sync3_start_seq = store.current_mutation_seq();
        let persisted2 = store
            .commit_account_not_modified(
                acct.credential_generation,
                0,
                sync3_start_seq,
                &acct.id,
                Utc::now(),
                &HashMap::new(),
            )
            .expect("t2 must settle on next 304");
        assert_eq!(persisted2.len(), 1);
        assert_eq!(persisted2[0].id, "t3");

        cfg.settings.fetch_read_notifications = true;
        store.set_config(cfg, ConfigStatus::ok(String::new()));
        store.apply_action_succeeded(
            &acct.id,
            acct.credential_generation,
            0,
            &["t3".to_string()],
            NotificationActionKind::MarkAsRead,
        );
        let seq4 = store.current_mutation_seq();
        assert!(
            store
                .commit_account_not_modified(
                    acct.credential_generation,
                    0,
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
        use forgecue_models::{NotificationUser, SearchToken, UserTypeFilter};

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
                0,
                AccountNotifications::new(acct2.id.clone(), ForgeKind::GitHub, "github.com", "u32")
                    .with_notifications(vec![acct2_review, acct2_alert])
                    .with_synced_at(Some(Utc::now())),
            )
            .expect("sync2");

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

        assert_eq!(snap.total_count, 1);
        assert_eq!(snap.unread_count, 1);
        assert_eq!(snap.badge_count, 1);
        assert_eq!(snap.urgent_unread_count, 0);

        assert_eq!(snap.per_account_unread.get(&acct1.id), Some(&1));
        assert_eq!(snap.per_account_unread.get(&acct2.id), Some(&2));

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

        assert_eq!(facets.user_types.get(&UserTypeFilter::Bot), Some(&1));
        assert_eq!(facets.accounts.get(&acct1.id), Some(&3));
        assert_eq!(facets.accounts.get(&acct2.id), Some(&2));
        assert_eq!(
            facets.reasons.get(&NotificationReason::ReviewRequested),
            Some(&3)
        );
    }

    #[test]
    fn stabilize_buckets_preserves_cow_arc_on_untouched_sibling_accounts() {
        let store = mk_store(32);
        let acct1 = store.upsert_account(mk_account("cow-1"));
        let acct2 = store.upsert_account(mk_account("cow-2"));

        let now = Utc::now();
        let mut n1 = mk_notif(&acct1.id, "a1");
        n1.updated_at = now;
        let mut n2 = mk_notif(&acct1.id, "a2");
        n2.updated_at = now - chrono::Duration::seconds(10);

        store
            .commit_account_sync(
                acct1.credential_generation,
                0,
                0,
                AccountNotifications::new(acct1.id.clone(), ForgeKind::GitHub, "github.com", "u1")
                    .with_notifications(vec![n1, n2])
                    .with_synced_at(Some(now)),
            )
            .expect("sync acct1");

        // Hold an extra Arc clone (strong_count = 2) so `Arc::make_mut` would be forced to clone
        // if `stabilize_buckets` touched acct1's bucket!
        let acct1_arc_before = {
            let g = store.read_state();
            Arc::clone(&g.account_notifications[0].notifications)
        };
        assert_eq!(Arc::strong_count(&acct1_arc_before), 2);

        // Sync sibling account 2 under GroupBy::Repository: acct1's order (0, 1) is unchanged!
        let mut b1 = mk_notif(&acct2.id, "b1");
        b1.updated_at = now - chrono::Duration::seconds(60);
        store
            .commit_account_sync(
                acct2.credential_generation,
                0,
                0,
                AccountNotifications::new(acct2.id.clone(), ForgeKind::GitHub, "github.com", "u2")
                    .with_notifications(vec![b1])
                    .with_synced_at(Some(now)),
            )
            .expect("sync acct2");

        let acct1_arc_after_repo = {
            let g = store.read_state();
            Arc::clone(&g.account_notifications[0].notifications)
        };
        assert!(
            Arc::ptr_eq(&acct1_arc_before, &acct1_arc_after_repo),
            "untouched sibling account bucket must keep identical Arc pointer under GroupBy::Repository"
        );

        // Also test cross-account GroupBy::Date where acct2's older item sorts AFTER acct1's items
        let mut cfg = ForgeCueConfig::default();
        cfg.ui.group_by = GroupBy::Date;
        store.set_config(cfg, ConfigStatus::ok(String::new()));

        let mut b2 = mk_notif(&acct2.id, "b2");
        b2.updated_at = now - chrono::Duration::seconds(120);
        store
            .commit_account_sync(
                acct2.credential_generation,
                0,
                0,
                AccountNotifications::new(acct2.id.clone(), ForgeKind::GitHub, "github.com", "u2")
                    .with_notifications(vec![b2])
                    .with_synced_at(Some(now)),
            )
            .expect("sync acct2 date");

        let acct1_arc_after_date = {
            let g = store.read_state();
            Arc::clone(&g.account_notifications[0].notifications)
        };
        assert!(
            Arc::ptr_eq(&acct1_arc_before, &acct1_arc_after_date),
            "untouched sibling account bucket must keep identical Arc pointer under GroupBy::Date"
        );
    }

    #[test]
    fn stabilize_buckets_matches_model_stabilize_order_across_all_group_by_modes() {
        let now = Utc::now();
        let a1 = AccountId::from_raw("github:github.com:1:pat");
        let a2 = AccountId::from_raw("sentry:sentry.io:2:pat");

        let mk_buckets = || {
            let mut n1 = mk_notif(&a1, "gh-1");
            n1.repository.full_name = "org/beta".to_string();
            n1.updated_at = now - chrono::Duration::seconds(30);

            let mut n2 = mk_notif(&a1, "gh-2");
            n2.repository.full_name = "org/alpha".to_string();
            n2.updated_at = now - chrono::Duration::seconds(10);

            let mut n3 = mk_notif(&a1, "gh-3");
            n3.repository.full_name = "org/beta".to_string();
            n3.updated_at = now - chrono::Duration::seconds(20);

            let mut n4 = mk_notif(&a1, "gh-4");
            n4.repository.full_name = String::new();
            n4.updated_at = now - chrono::Duration::seconds(5);

            let mut s1 = mk_notif(&a2, "sentry-1");
            s1.forge = ForgeKind::Sentry;
            s1.reason = NotificationReason::Alert;
            s1.subject.urgency = Some(Urgency::Urgent);
            s1.updated_at = now - chrono::Duration::seconds(40);

            vec![
                AccountNotifications::new(a1.clone(), ForgeKind::GitHub, "github.com", "u1")
                    .with_notifications(vec![n1, n2, n3, n4]),
                AccountNotifications::new(a2.clone(), ForgeKind::Sentry, "sentry.io", "ops")
                    .with_notifications(vec![s1]),
            ]
        };

        for mode in [
            GroupBy::Repository,
            GroupBy::Date,
            GroupBy::Account,
            GroupBy::SourceCategory,
            GroupBy::Urgency,
        ] {
            let mut expected = mk_buckets();
            forgecue_models::stabilize_order(&mut expected, mode);

            let mut actual: Vec<AccountBucket> = mk_buckets()
                .into_iter()
                .map(AccountBucket::from_account_notifications)
                .collect();
            reconcile::stabilize_buckets(&mut actual, mode, None);

            let actual_converted: Vec<AccountNotifications> = actual
                .iter()
                .map(AccountBucket::to_account_notifications)
                .collect();
            assert_eq!(actual_converted, expected, "parity failed for {mode:?}");
        }
    }

    #[test]
    fn facet_counts_filtered_partitions_unread_and_read_without_cloning() {
        let store = mk_store(32);
        let acct = store.upsert_account(mk_account("fc-1"));

        let mut unread_review = mk_notif(&acct.id, "u-rev");
        unread_review.unread = true;
        unread_review.reason = NotificationReason::ReviewRequested;
        unread_review.subject.subject_type = SubjectType::PullRequest;

        let mut read_mention = mk_notif(&acct.id, "r-men");
        read_mention.unread = false;
        read_mention.reason = NotificationReason::Mention;

        store
            .commit_account_sync(
                acct.credential_generation,
                0,
                0,
                AccountNotifications::new(acct.id.clone(), ForgeKind::GitHub, "github.com", "ufc")
                    .with_notifications(vec![unread_review, read_mention])
                    .with_synced_at(Some(Utc::now())),
            )
            .expect("sync");

        let all = store.facet_counts();
        assert_eq!(all, store.facet_counts_filtered(None));
        assert_eq!(all.accounts.get(&acct.id), Some(&2));
        assert_eq!(all.categories.get(&InboxCategory::All), Some(&2));
        assert_eq!(all.categories.get(&InboxCategory::Unread), Some(&1));
        assert_eq!(all.categories.get(&InboxCategory::Reviews), Some(&1));
        assert_eq!(all.categories.get(&InboxCategory::Mentions), Some(&1));

        let unread = store.facet_counts_filtered(Some(true));
        assert_eq!(unread.accounts.get(&acct.id), Some(&1));
        assert_eq!(unread.forges.get(&ForgeKind::GitHub), Some(&1));
        assert_eq!(unread.categories.get(&InboxCategory::All), Some(&1));
        assert_eq!(unread.categories.get(&InboxCategory::Unread), Some(&1));
        assert_eq!(unread.categories.get(&InboxCategory::Reviews), Some(&1));
        assert_eq!(unread.categories.get(&InboxCategory::Mentions), None);

        let read_only = store.facet_counts_filtered(Some(false));
        assert_eq!(read_only.accounts.get(&acct.id), Some(&1));
        assert_eq!(read_only.categories.get(&InboxCategory::All), Some(&1));
        assert_eq!(read_only.categories.get(&InboxCategory::Unread), None);
        assert_eq!(read_only.categories.get(&InboxCategory::Reviews), None);
        assert_eq!(read_only.categories.get(&InboxCategory::Mentions), Some(&1));
    }

    #[test]
    fn removing_prefix_matching_account_does_not_delete_sibling_action_failures() {
        let store = mk_store(32);

        let mut short_acct = mk_account("short");
        short_acct.id = AccountId::from_raw("custom:host:1");
        let short_acct = store.upsert_account(short_acct);

        let mut longer_acct = mk_account("long");
        longer_acct.id = AccountId::from_raw("custom:host:1:extra");
        let longer_acct = store.upsert_account(longer_acct);

        assert!(store.record_action_failure(
            &short_acct.id,
            short_acct.credential_generation,
            0,
            "n1",
            NotificationActionKind::MarkAsRead,
            ErrorInfo::new(ErrorKind::Network, "short fail"),
        ));
        assert!(store.record_action_failure(
            &longer_acct.id,
            longer_acct.credential_generation,
            0,
            "n2",
            NotificationActionKind::MarkAsRead,
            ErrorInfo::new(ErrorKind::Network, "longer fail"),
        ));

        // Removing `custom:host:1` MUST NOT touch failures belonging to `custom:host:1:extra`!
        assert!(store.remove_account(&short_acct.id));
        let remaining = store.snapshot().action_failures;
        assert_eq!(remaining.len(), 1);
        assert_eq!(remaining[0].account_id, longer_acct.id.as_str());
        assert_eq!(remaining[0].notification_id, "n2");
    }
}
