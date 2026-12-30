//! Stateful `CoreEngine` orchestrating sync, enrichment caching, background scheduling,
//! notification actions, URL resolution, configuration, and lifecycle management.

mod accounts;
mod actions;
mod config;
mod persistence;
mod scheduler;
pub(crate) mod sync;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex as StdMutex, MutexGuard as StdMutexGuard};
use std::time::Duration;

use chrono::{DateTime, Utc};
use forgecue_adapters::{
    AdapterRegistry, DiscoveredGhCliAccount, ForgeHttpClient, RetryPolicy, default_registry,
    list_gh_cli_accounts,
};
use forgecue_models::{
    Account, AccountId, AccountNotifications, ContainerSummary, CoreError, EngineStateSnapshot,
    FilterFacetCounts, ForgeKind, Notification, NotificationGroup, NotificationQuery,
    ProviderDescriptor, RepositoryGroup,
};
#[cfg(not(feature = "browser-open"))]
use forgecue_platform::NoopUrlOpener;
#[cfg(feature = "os-keyring")]
use forgecue_platform::OsCredentialStore;
#[cfg(feature = "browser-open")]
use forgecue_platform::SystemUrlOpener;
#[cfg(not(feature = "os-keyring"))]
use forgecue_platform::UnavailableCredentialStore;
use forgecue_platform::{
    AppPaths, AtomicNetworkMonitor, Clock, CredentialStore, InMemoryCredentialStore,
    NetworkMonitor, SystemClock, UrlOpener,
};
use serde::{Deserialize, Serialize};
use tokio::sync::{Mutex, Notify};
use tokio::task::{JoinHandle, JoinSet};
use tokio_util::sync::CancellationToken;
use tracing::{info, warn};
use url::Url;

use self::persistence::AccountPersistenceLocks;
use crate::config_service::ConfigService;
pub use crate::state::LifecycleState;
use crate::state::{
    DEFAULT_EVENT_CHANNEL_CAPACITY, EventSubscription, ProgressSubscription, StateStore,
};
use crate::storage::Storage;

pub(super) const RECOVERY_WINDOW: Duration = Duration::from_secs(30);
pub(super) const RECOVERY_POLL_INTERVAL: Duration = Duration::from_secs(5);
pub(super) const ACCOUNT_REFRESH_INTERVAL: Duration = Duration::from_secs(3600);
const SHUTDOWN_JOIN_GRACE: Duration = Duration::from_secs(5);

/// Outcome of polling a GitHub OAuth Device Flow session once.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeviceFlowPollResult {
    /// Authorization is still pending; wait at least `next_interval` before polling again.
    Pending {
        /// Minimum delay before the next poll attempt.
        next_interval: Duration,
    },
    /// Authorization succeeded and the new account has been enrolled.
    Authorized(Box<Account>),
}

/// Builder options for constructing a [`CoreEngine`].
pub struct CoreEngineOptions {
    pub paths: AppPaths,
    pub in_memory_storage: bool,
    /// When `true`, configuration stays purely in memory (isolating ephemeral instances from disk).
    pub in_memory_config: bool,
    /// When `true` and `credential_store` is `None`, use an isolated in-memory credential store.
    pub in_memory_credentials: bool,
    /// Optional explicit OS keyring service/namespace override (used when `credential_store` is `None`).
    pub credential_namespace: Option<String>,
    /// Optional custom storage directory used to derive an isolated OS keyring namespace.
    pub keyring_dir_override: Option<PathBuf>,
    /// When `true` and `url_opener` is `None`, default to a no-op URL opener (ephemeral mode).
    pub default_noop_url_opener: bool,
    pub credential_store: Option<Arc<dyn CredentialStore>>,
    pub registry: Option<AdapterRegistry>,
    pub http_client: Option<ForgeHttpClient>,
    pub clock: Option<Arc<dyn Clock>>,
    pub url_opener: Option<Arc<dyn UrlOpener>>,
    pub network_monitor: Option<Arc<dyn NetworkMonitor>>,
    pub event_channel_capacity: usize,
    pub enable_background_scheduler: bool,
    /// Optional loopback-only GitHub API/OAuth base URL override for ephemeral integration tests.
    pub github_api_base_override: Option<Url>,
}

impl CoreEngineOptions {
    pub fn with_paths(paths: AppPaths) -> Self {
        Self {
            paths,
            in_memory_storage: false,
            in_memory_config: false,
            in_memory_credentials: false,
            credential_namespace: None,
            keyring_dir_override: None,
            default_noop_url_opener: false,
            credential_store: None,
            registry: None,
            http_client: None,
            clock: None,
            url_opener: None,
            network_monitor: None,
            event_channel_capacity: DEFAULT_EVENT_CHANNEL_CAPACITY,
            enable_background_scheduler: true,
            github_api_base_override: None,
        }
    }
}

/// Summary returned by bulk notification action operations.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BulkActionReport {
    /// Notification IDs that settled successfully.
    pub succeeded_ids: Vec<String>,
    /// Notification IDs that failed alongside sanitized error descriptors.
    pub failed: Vec<(String, forgecue_models::ErrorInfo)>,
}

/// Priority-ordered scheduler wake intent (higher variants coalesce over lower ones).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum SchedulerWake {
    /// Recompute the next sleep duration without triggering an immediate full-account HTTP sync.
    RescheduleOnly,
    /// Trigger an immediate conditional sync (`force_refresh = false`) across all accounts.
    SyncNormal,
    /// Trigger an immediate forced sync (`force_refresh = true`) bypassing ETag/Last-Modified once.
    SyncForceOnce,
}

/// Recovery, wake throttling, and per-account poll deadline state guarded by a short-lived
/// std Mutex (never held across `.await`).
#[derive(Default)]
pub(super) struct PowerRecoveryState {
    pub recovering_since: Option<DateTime<Utc>>,
    pub last_wake_at: Option<DateTime<Utc>>,
    pub last_enrichment_invalidation: Option<DateTime<Utc>>,
    pub server_poll_intervals: HashMap<AccountId, u64>,
    pub last_poll_at: HashMap<AccountId, DateTime<Utc>>,
    pub next_poll_at: HashMap<AccountId, DateTime<Utc>>,
    pub pending_wake: Option<SchedulerWake>,
}

/// Single-mutex state tracking an active per-account sync, coalesced forced-refresh requests,
/// and level-triggered completion signaling (eliminating lost-wake hangs and dropped forced reruns).
pub(super) struct InFlightSyncEntry {
    pub pending_force: bool,
    pub done_tx: tokio::sync::watch::Sender<Option<Result<(), CoreError>>>,
}

/// RAII child cancellation token that aborts any external-token bridge task on drop.
pub(super) struct ScopedCancel {
    token: CancellationToken,
    bridge: Option<JoinHandle<()>>,
}

impl ScopedCancel {
    pub(super) fn token(&self) -> &CancellationToken {
        &self.token
    }
}

impl Drop for ScopedCancel {
    fn drop(&mut self) {
        if let Some(handle) = self.bridge.take() {
            handle.abort();
        }
    }
}

/// Core notification engine — completely headless, embeddable, and thread-safe.
///
/// See `engine::persistence` for the strict cross-lock acquisition hierarchy.
pub struct CoreEngine {
    pub(super) state: Arc<StateStore>,
    pub(super) storage: Storage,
    pub(super) config_service: ConfigService,
    pub(super) config_lock: Mutex<()>,
    pub(super) account_write_lock: Mutex<()>,
    persistence_locks: AccountPersistenceLocks,
    pub(super) reset_epoch: AtomicU64,
    pub(super) legacy_url_migration_done: AtomicBool,
    pub(super) credentials: Arc<dyn CredentialStore>,
    pub(super) registry: AdapterRegistry,
    pub(super) providers: Arc<HashMap<ForgeKind, ProviderDescriptor>>,
    pub(super) http: ForgeHttpClient,
    pub(super) clock: Arc<dyn Clock>,
    pub(super) url_opener: Arc<dyn UrlOpener>,
    pub(super) network: Arc<dyn NetworkMonitor>,
    pub(super) active_syncs: AtomicUsize,
    pub(super) root_cancel: CancellationToken,
    subscribers_shutdown: CancellationToken,
    lifecycle_lock: Mutex<()>,
    tasks: Mutex<JoinSet<()>>,
    pub(super) scheduler_notify: Arc<Notify>,
    pub(super) in_flight_syncs: StdMutex<HashMap<AccountId, InFlightSyncEntry>>,
    pub(super) power: StdMutex<PowerRecoveryState>,
    pub(super) github_api_base_override: Option<Url>,
    enable_background_scheduler: bool,
}

impl std::fmt::Debug for CoreEngine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CoreEngine")
            .field("lifecycle_state", &self.lifecycle_state())
            .field("revision", &self.state.revision())
            .field("credential_backend", &self.credentials.backend_name())
            .finish_non_exhaustive()
    }
}

impl Drop for CoreEngine {
    fn drop(&mut self) {
        self.request_shutdown();
        if let Ok(mut tasks) = self.tasks.try_lock() {
            tasks.abort_all();
        }
    }
}

fn resolve_default_credentials(opts: &CoreEngineOptions) -> Arc<dyn CredentialStore> {
    if let Some(store) = &opts.credential_store {
        return Arc::clone(store);
    }
    if opts.in_memory_credentials {
        return Arc::new(InMemoryCredentialStore::new());
    }
    #[cfg(feature = "os-keyring")]
    {
        if let Some(ns) = &opts.credential_namespace {
            Arc::new(OsCredentialStore::new(ns.trim().to_string()))
        } else if let Some(dir) = &opts.keyring_dir_override {
            Arc::new(OsCredentialStore::for_storage_dir(dir))
        } else {
            Arc::new(OsCredentialStore::default())
        }
    }
    #[cfg(not(feature = "os-keyring"))]
    {
        Arc::new(UnavailableCredentialStore)
    }
}

fn resolve_default_url_opener(opts: &CoreEngineOptions) -> Arc<dyn UrlOpener> {
    if let Some(opener) = &opts.url_opener {
        return Arc::clone(opener);
    }
    if opts.default_noop_url_opener {
        return Arc::new(forgecue_platform::NoopUrlOpener);
    }
    #[cfg(feature = "browser-open")]
    {
        Arc::new(SystemUrlOpener)
    }
    #[cfg(not(feature = "browser-open"))]
    {
        Arc::new(NoopUrlOpener)
    }
}

impl CoreEngine {
    /// Initialize a new `CoreEngine` (loads config, SQLite accounts, and cached notifications).
    /// Call [`CoreEngine::start`] to run any one-time async startup migrations and activate
    /// background scheduling.
    pub fn build(opts: CoreEngineOptions) -> Result<Arc<Self>, CoreError> {
        let credentials = resolve_default_credentials(&opts);
        let url_opener = resolve_default_url_opener(&opts);
        let http = match opts.http_client {
            Some(c) => c,
            None => ForgeHttpClient::new(RetryPolicy::default())?,
        };
        let registry = opts.registry.unwrap_or_else(|| default_registry(&http));
        let clock: Arc<dyn Clock> = opts.clock.unwrap_or_else(|| Arc::new(SystemClock));
        let network: Arc<dyn NetworkMonitor> = opts
            .network_monitor
            .unwrap_or_else(|| Arc::new(AtomicNetworkMonitor::default()));

        let config_service = if opts.in_memory_config {
            ConfigService::in_memory()
        } else {
            ConfigService::new(opts.paths.config_file)
        };
        let (config, config_status) = config_service.load();

        let storage = if opts.in_memory_storage {
            Storage::open_in_memory()?
        } else {
            Storage::open(&opts.paths.database_file)?
        };

        let accounts = storage.list_accounts()?;
        let has_legacy_url_secrets = accounts
            .iter()
            .any(|acct| forgecue_models::has_url_query_secret(&acct.hostname));

        let local_account_filters = storage.load_local_account_filters()?;
        let server_poll_intervals = storage.load_server_poll_intervals().unwrap_or_else(|e| {
            warn!(error = %e, "failed to hydrate server poll intervals from SQLite");
            HashMap::new()
        });

        let mut initial_buckets = Vec::with_capacity(accounts.len());
        for acct in &accounts {
            let notifs = storage.load_account_notifications(&acct.id)?;
            initial_buckets.push(
                AccountNotifications::new(
                    acct.id.clone(),
                    acct.forge.clone(),
                    acct.hostname.clone(),
                    acct.user.login.clone(),
                )
                .with_notifications(notifs),
            );
        }

        let providers: Arc<HashMap<ForgeKind, ProviderDescriptor>> = Arc::new(
            registry
                .descriptors()
                .into_iter()
                .map(|d| (d.forge.clone(), d))
                .collect(),
        );

        let state = StateStore::new(
            config,
            config_status,
            accounts,
            local_account_filters,
            initial_buckets,
            opts.event_channel_capacity,
        );
        state.set_provider_descriptors_arc(Arc::clone(&providers));
        state.set_flags(Some(network.is_online()), None, None, None);

        let power = PowerRecoveryState {
            last_enrichment_invalidation: Some(clock.now()),
            server_poll_intervals,
            ..PowerRecoveryState::default()
        };

        Ok(Arc::new(Self {
            state,
            storage,
            config_service,
            config_lock: Mutex::new(()),
            account_write_lock: Mutex::new(()),
            persistence_locks: AccountPersistenceLocks::new(),
            reset_epoch: AtomicU64::new(0),
            legacy_url_migration_done: AtomicBool::new(!has_legacy_url_secrets),
            credentials,
            registry,
            providers,
            http,
            clock,
            url_opener,
            network,
            active_syncs: AtomicUsize::new(0),
            root_cancel: CancellationToken::new(),
            subscribers_shutdown: CancellationToken::new(),
            lifecycle_lock: Mutex::new(()),
            tasks: Mutex::new(JoinSet::new()),
            scheduler_notify: Arc::new(Notify::new()),
            in_flight_syncs: StdMutex::new(HashMap::new()),
            power: StdMutex::new(power),
            github_api_base_override: opts.github_api_base_override,
            enable_background_scheduler: opts.enable_background_scheduler,
        }))
    }

    pub(super) fn lock_power(&self) -> StdMutexGuard<'_, PowerRecoveryState> {
        self.power
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    pub(super) fn lock_in_flight_syncs(
        &self,
    ) -> StdMutexGuard<'_, HashMap<AccountId, InFlightSyncEntry>> {
        self.in_flight_syncs
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    pub(super) fn per_account_persist_lock(&self, account_id: &AccountId) -> Arc<Mutex<()>> {
        self.persistence_locks.lock_for(account_id)
    }

    pub(super) fn current_reset_epoch(&self) -> u64 {
        self.reset_epoch.load(Ordering::Acquire)
    }

    /// Return the human-readable identifier of the active credential store backend.
    pub fn credential_backend_name(&self) -> &'static str {
        self.credentials.backend_name()
    }

    /// Return the current [`LifecycleState`] (`Created`, `Running`, or `ShutDown`).
    pub fn lifecycle_state(&self) -> LifecycleState {
        self.state.lifecycle_state()
    }

    // ---- Lifecycle ----

    /// Start the engine, execute any one-time async startup migrations on the active Tokio
    /// runtime, and spawn structured background schedulers using `Weak` handles so dropping the
    /// last `Arc<CoreEngine>` never leaks tasks.
    pub async fn start(self: &Arc<Self>) -> Result<(), CoreError> {
        let _lifecycle = self.lifecycle_lock.lock().await;
        match self.lifecycle_state() {
            LifecycleState::ShutDown => return Err(CoreError::not_running()),
            LifecycleState::Running => return Ok(()),
            LifecycleState::Created => {}
        }

        // Run one-time legacy tokenized-URL migration on the caller's full async runtime before
        // publishing `EngineStarted` or spawning background sync schedulers.
        self.migrate_legacy_url_secrets().await;

        if !self.state.transition_to_started()? {
            return Ok(());
        }

        if self.enable_background_scheduler {
            let mut tasks = self.tasks.lock().await;
            if self.lifecycle_state() == LifecycleState::ShutDown {
                return Err(CoreError::not_running());
            }

            let weak_sync = Arc::downgrade(self);
            let cancel_sync = self.root_cancel.clone();
            let notify_sync = Arc::clone(&self.scheduler_notify);
            tasks.spawn(async move {
                scheduler::run_sync_scheduler(weak_sync, cancel_sync, notify_sync).await;
            });

            let weak_accounts = Arc::downgrade(self);
            let cancel_accounts = self.root_cancel.clone();
            tasks.spawn(async move {
                scheduler::run_account_refresh_scheduler(weak_accounts, cancel_accounts).await;
            });

            let weak_net = Arc::downgrade(self);
            let cancel_net = self.root_cancel.clone();
            let rx_net = self.network.subscribe();
            tasks.spawn(async move {
                scheduler::watch_network_changes(weak_net, cancel_net, rx_net).await;
            });

            // Guard against a concurrent `request_shutdown()` racing right before spawn finished.
            if self.lifecycle_state() == LifecycleState::ShutDown {
                tasks.abort_all();
                return Err(CoreError::not_running());
            }
        }

        info!("ForgeCue CoreEngine started");
        Ok(())
    }

    /// Synchronously signal shutdown and cancel all in-flight operations without blocking.
    /// Safe to invoke from `Drop` implementations (including FFI wrappers).
    ///
    /// Atomically transitions lifecycle to `ShutDown` and emits
    /// [`forgecue_models::StateEvent::EngineStopped`] (at most once) under `StateStore`'s
    /// write lock before signalling active subscribers to drain and terminate.
    pub fn request_shutdown(&self) {
        self.state.transition_to_stopped();
        self.root_cancel.cancel();
        self.scheduler_notify.notify_one();
        self.subscribers_shutdown.cancel();
    }

    /// Gracefully stop all background tasks, cancel in-flight requests, deliver
    /// [`forgecue_models::StateEvent::EngineStopped`], and terminate active subscriptions.
    /// Idempotent; safe to call multiple times.
    pub async fn shutdown(&self) -> Result<(), CoreError> {
        let _lifecycle = self.lifecycle_lock.lock().await;
        self.state.mark_shut_down();
        self.root_cancel.cancel();
        self.scheduler_notify.notify_one();

        let mut tasks = self.tasks.lock().await;
        let join_fut = async {
            while let Some(res) = tasks.join_next().await {
                if let Err(err) = res
                    && !err.is_cancelled()
                {
                    warn!(error = %err, "background scheduler task exited with join error");
                }
            }
        };
        if tokio::time::timeout(SHUTDOWN_JOIN_GRACE, join_fut)
            .await
            .is_err()
        {
            warn!("shutdown grace window elapsed; aborting remaining background tasks");
            tasks.abort_all();
        }

        // Emit `EngineStopped` BEFORE cancelling subscriber drain so active `EventSubscription`s
        // reliably receive `EngineStopped` before closing with `None`.
        if self.state.transition_to_stopped() {
            info!("ForgeCue CoreEngine shut down cleanly");
        }
        self.subscribers_shutdown.cancel();
        Ok(())
    }

    pub fn is_running(&self) -> bool {
        self.lifecycle_state() == LifecycleState::Running
    }

    pub(super) fn ensure_not_shut_down(&self) -> Result<(), CoreError> {
        if self.lifecycle_state() == LifecycleState::ShutDown {
            return Err(CoreError::not_running());
        }
        Ok(())
    }

    /// Discover authenticated GitHub CLI (`gh`) accounts respecting engine lifecycle & shutdown.
    pub async fn discover_github_cli_accounts(
        &self,
        hostname: &str,
        cancel: Option<&CancellationToken>,
    ) -> Result<Vec<DiscoveredGhCliAccount>, CoreError> {
        self.ensure_not_shut_down()?;
        let c = self.scoped_cancel(cancel);
        list_gh_cli_accounts(hostname, c.token()).await
    }

    pub(super) fn scoped_cancel(&self, external: Option<&CancellationToken>) -> ScopedCancel {
        let token = self.root_cancel.child_token();
        let bridge = match external {
            None => None,
            Some(ext) if ext.is_cancelled() => {
                token.cancel();
                None
            }
            Some(ext) => {
                let ext_clone = ext.clone();
                let child = token.clone();
                Some(tokio::spawn(async move {
                    tokio::select! {
                        () = ext_clone.cancelled() => child.cancel(),
                        () = child.cancelled() => {}
                    }
                }))
            }
        };
        ScopedCancel { token, bridge }
    }

    // ---- Snapshots & Subscriptions ----

    pub fn snapshot(&self) -> EngineStateSnapshot {
        self.state.snapshot()
    }

    pub fn subscribe_with_snapshot(&self) -> (EngineStateSnapshot, EventSubscription) {
        self.state
            .subscribe_with_snapshot(self.subscribers_shutdown.child_token())
    }

    pub fn subscribe_progress(&self) -> ProgressSubscription {
        self.state
            .subscribe_progress(self.subscribers_shutdown.child_token())
    }

    // ---- Queries & Facets (zero snapshot clone) ----

    /// Look up a single cached notification by account and notification ID.
    pub fn get_notification(
        &self,
        account_id: &AccountId,
        notification_id: &str,
    ) -> Option<Notification> {
        self.state.find_notification(account_id, notification_id)
    }

    /// Query notifications applying portable filters, local account filters, search, sorting,
    /// and pagination.
    pub fn query_notifications(&self, query: &NotificationQuery) -> Vec<Notification> {
        self.state.query_notifications(query)
    }

    /// Query notifications grouped by repository preserving first-seen order.
    pub fn query_grouped_notifications(&self, query: &NotificationQuery) -> Vec<RepositoryGroup> {
        self.state.query_grouped_notifications(query)
    }

    /// Query notifications grouped by any [`forgecue_models::GroupBy`] mode (Repository/Container,
    /// Date, Account, SourceCategory, or Urgency).
    pub fn query_groups(&self, query: &NotificationQuery) -> Vec<NotificationGroup> {
        self.state.query_groups(query)
    }

    /// Compute account-scoped container summaries (preventing cross-account name collisions).
    pub fn container_summaries(&self) -> Vec<ContainerSummary> {
        self.state.container_summaries()
    }

    /// Compute mutually exclusive filter facet counts across all cached notifications.
    pub fn facet_counts(&self) -> FilterFacetCounts {
        self.state.facet_counts()
    }

    /// Compute filter facet counts optionally restricted to unread (`Some(true)`) or read
    /// (`Some(false)`) notifications in a single zero-clone pass.
    pub fn facet_counts_filtered(&self, unread_only: Option<bool>) -> FilterFacetCounts {
        self.state.facet_counts_filtered(unread_only)
    }
}
