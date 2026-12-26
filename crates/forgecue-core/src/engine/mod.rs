//! Stateful `CoreEngine` orchestrating sync, enrichment caching, background scheduling,
//! notification actions, URL resolution, configuration, and lifecycle management.

mod accounts;
mod actions;
mod scheduler;
pub(crate) mod sync;

use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex as StdMutex};
use std::time::Duration;

use chrono::{DateTime, Utc};
use forgecue_adapters::{
    AdapterRegistry, DiscoveredGhCliAccount, ForgeHttpClient, RetryPolicy, default_registry,
    list_gh_cli_accounts,
};
use forgecue_models::{
    AccountId, AccountNotifications, ConfigStatus, ContainerSummary, CoreError,
    EngineStateSnapshot, ErrorKind, FilterFacetCounts, ForgeCueConfig, Notification,
    NotificationGroup, NotificationQuery, RepositoryGroup,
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
    AppPaths, AtomicNetworkMonitor, Clock, CredentialStore, NetworkMonitor, SystemClock, UrlOpener,
};
use serde::{Deserialize, Serialize};
use tokio::sync::{Mutex, Notify};
use tokio::task::{JoinHandle, JoinSet};
use tokio_util::sync::CancellationToken;
use tracing::{debug, info, warn};

use crate::config_service::{ConfigCheckReport, ConfigService};
use crate::state::{
    DEFAULT_EVENT_CHANNEL_CAPACITY, EventSubscription, ProgressSubscription, StateStore,
};
use crate::storage::Storage;

pub(super) const RECOVERY_WINDOW: Duration = Duration::from_secs(30);
pub(super) const RECOVERY_POLL_INTERVAL: Duration = Duration::from_secs(5);
pub(super) const ACCOUNT_REFRESH_INTERVAL: Duration = Duration::from_secs(3600);
const SHUTDOWN_JOIN_GRACE: Duration = Duration::from_secs(5);

/// Explicit engine lifecycle phase.
///
/// An engine transitions monotonically `Created -> Running -> ShutDown` (or `Created -> ShutDown`)
/// and is single-use: once shut down, construct a fresh [`CoreEngine`] to restart.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LifecycleState {
    /// Built and hydrated from storage; background schedulers not yet started.
    Created,
    /// Started and actively running (with schedulers if enabled).
    Running,
    /// Shut down; mutating and network operations return [`ErrorKind::NotRunning`].
    ShutDown,
}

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
    Authorized(Box<forgecue_models::Account>),
}

/// Builder options for constructing a [`CoreEngine`].
pub struct CoreEngineOptions {
    pub paths: AppPaths,
    pub in_memory_storage: bool,
    /// When `true`, configuration stays purely in memory (isolating ephemeral instances from disk).
    pub in_memory_config: bool,
    pub credential_store: Option<Arc<dyn CredentialStore>>,
    pub registry: Option<AdapterRegistry>,
    pub http_client: Option<ForgeHttpClient>,
    pub clock: Option<Arc<dyn Clock>>,
    pub url_opener: Option<Arc<dyn UrlOpener>>,
    pub network_monitor: Option<Arc<dyn NetworkMonitor>>,
    pub event_channel_capacity: usize,
    pub enable_background_scheduler: bool,
}

impl CoreEngineOptions {
    pub fn with_paths(paths: AppPaths) -> Self {
        Self {
            paths,
            in_memory_storage: false,
            in_memory_config: false,
            credential_store: None,
            registry: None,
            http_client: None,
            clock: None,
            url_opener: None,
            network_monitor: None,
            event_channel_capacity: DEFAULT_EVENT_CHANNEL_CAPACITY,
            enable_background_scheduler: true,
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
    /// Recompute the next sleep duration without triggering an immediate HTTP sync.
    RescheduleOnly,
    /// Trigger an immediate conditional sync (`force_refresh = false`).
    SyncNormal,
    /// Trigger an immediate forced sync (`force_refresh = true`) bypassing ETag/Last-Modified once.
    SyncForceOnce,
}

/// Recovery & wake throttling state guarded by a short-lived std Mutex (never held across `.await`).
#[derive(Default)]
pub(super) struct PowerRecoveryState {
    pub recovering_since: Option<DateTime<Utc>>,
    pub last_wake_at: Option<DateTime<Utc>>,
    pub last_enrichment_invalidation: Option<DateTime<Utc>>,
    pub server_poll_intervals: HashMap<AccountId, u64>,
    pub pending_wake: Option<SchedulerWake>,
}

fn classify_config_wake(old: &ForgeCueConfig, new: &ForgeCueConfig) -> Option<SchedulerWake> {
    let os = &old.settings;
    let ns = &new.settings;
    let scope_changed = os.participating != ns.participating
        || os.fetch_all_notifications != ns.fetch_all_notifications
        || os.fetch_read_notifications != ns.fetch_read_notifications
        || os.max_pages_per_sync != ns.max_pages_per_sync;
    let detailed_changed = os.detailed_notifications != ns.detailed_notifications;

    if scope_changed || (!os.detailed_notifications && ns.detailed_notifications) {
        Some(SchedulerWake::SyncForceOnce)
    } else if detailed_changed {
        Some(SchedulerWake::SyncNormal)
    } else if os.fetch_interval_ms != ns.fetch_interval_ms {
        Some(SchedulerWake::RescheduleOnly)
    } else {
        None
    }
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
pub struct CoreEngine {
    pub(super) state: Arc<StateStore>,
    pub(super) storage: Storage,
    pub(super) config_service: ConfigService,
    pub(super) config_lock: Arc<StdMutex<()>>,
    pub(super) account_write_lock: Mutex<()>,
    pub(super) persistence_locks: StdMutex<HashMap<AccountId, Arc<Mutex<()>>>>,
    pub(super) credentials: Arc<dyn CredentialStore>,
    pub(super) registry: AdapterRegistry,
    pub(super) http: ForgeHttpClient,
    pub(super) clock: Arc<dyn Clock>,
    pub(super) url_opener: Arc<dyn UrlOpener>,
    pub(super) network: Arc<dyn NetworkMonitor>,
    lifecycle_phase: StdMutex<LifecycleState>,
    stopped_emitted: AtomicBool,
    pub(super) active_syncs: AtomicUsize,
    pub(super) root_cancel: CancellationToken,
    subscribers_shutdown: CancellationToken,
    lifecycle_lock: Mutex<()>,
    tasks: Mutex<JoinSet<()>>,
    pub(super) scheduler_notify: Arc<Notify>,
    pub(super) in_flight_syncs: StdMutex<HashMap<AccountId, InFlightSyncEntry>>,
    pub(super) power: StdMutex<PowerRecoveryState>,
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

impl CoreEngine {
    /// Initialize a new `CoreEngine` (loads config, SQLite accounts, and cached notifications).
    /// Call [`CoreEngine::start`] to activate background scheduling.
    pub fn build(opts: CoreEngineOptions) -> Result<Arc<Self>, CoreError> {
        let http = match opts.http_client {
            Some(c) => c,
            None => ForgeHttpClient::new(RetryPolicy::default())?,
        };
        let registry = opts.registry.unwrap_or_else(|| default_registry(&http));
        let credentials: Arc<dyn CredentialStore> = opts.credential_store.unwrap_or_else(|| {
            #[cfg(feature = "os-keyring")]
            {
                Arc::new(OsCredentialStore::default())
            }
            #[cfg(not(feature = "os-keyring"))]
            {
                Arc::new(UnavailableCredentialStore)
            }
        });
        let clock: Arc<dyn Clock> = opts.clock.unwrap_or_else(|| Arc::new(SystemClock));
        let url_opener: Arc<dyn UrlOpener> = opts.url_opener.unwrap_or_else(|| {
            #[cfg(feature = "browser-open")]
            {
                Arc::new(SystemUrlOpener)
            }
            #[cfg(not(feature = "browser-open"))]
            {
                Arc::new(NoopUrlOpener)
            }
        });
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

        let state = StateStore::new(
            config,
            config_status,
            accounts,
            local_account_filters,
            initial_buckets,
            opts.event_channel_capacity,
        );
        state.set_provider_descriptors(registry.descriptors());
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
            config_lock: Arc::new(StdMutex::new(())),
            account_write_lock: Mutex::new(()),
            persistence_locks: StdMutex::new(HashMap::new()),
            credentials,
            registry,
            http,
            clock,
            url_opener,
            network,
            lifecycle_phase: StdMutex::new(LifecycleState::Created),
            stopped_emitted: AtomicBool::new(false),
            active_syncs: AtomicUsize::new(0),
            root_cancel: CancellationToken::new(),
            subscribers_shutdown: CancellationToken::new(),
            lifecycle_lock: Mutex::new(()),
            tasks: Mutex::new(JoinSet::new()),
            scheduler_notify: Arc::new(Notify::new()),
            in_flight_syncs: StdMutex::new(HashMap::new()),
            power: StdMutex::new(power),
            enable_background_scheduler: opts.enable_background_scheduler,
        }))
    }

    pub(super) fn per_account_persist_lock(&self, account_id: &AccountId) -> Arc<Mutex<()>> {
        if let Ok(mut map) = self.persistence_locks.lock() {
            return Arc::clone(
                map.entry(account_id.clone())
                    .or_insert_with(|| Arc::new(Mutex::new(()))),
            );
        }
        Arc::new(Mutex::new(()))
    }

    /// Return the human-readable identifier of the active credential store backend.
    pub fn credential_backend_name(&self) -> &'static str {
        self.credentials.backend_name()
    }

    /// Return the current [`LifecycleState`] (`Created`, `Running`, or `ShutDown`).
    pub fn lifecycle_state(&self) -> LifecycleState {
        self.lifecycle_phase
            .lock()
            .map_or(LifecycleState::ShutDown, |g| *g)
    }

    // ---- Lifecycle ----

    /// Start the engine and spawn its structured background schedulers using `Weak` handles
    /// so dropping the last `Arc<CoreEngine>` never leaks tasks.
    pub async fn start(self: &Arc<Self>) -> Result<(), CoreError> {
        let _lifecycle = self.lifecycle_lock.lock().await;
        {
            let mut phase = self
                .lifecycle_phase
                .lock()
                .map_err(|_| CoreError::new(ErrorKind::Unknown, "lifecycle lock poisoned"))?;
            match *phase {
                LifecycleState::ShutDown => return Err(CoreError::not_running()),
                LifecycleState::Running => return Ok(()),
                LifecycleState::Created => *phase = LifecycleState::Running,
            }
        }

        self.state.emit_started();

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
    /// Also emits [`forgecue_models::StateEvent::EngineStopped`] (at most once) and signals
    /// active subscribers to drain and terminate so dropping an engine without `shutdown().await`
    /// never hangs `EventSubscription` or `ProgressSubscription`.
    pub fn request_shutdown(&self) {
        if let Ok(mut phase) = self.lifecycle_phase.lock() {
            *phase = LifecycleState::ShutDown;
        }
        self.root_cancel.cancel();
        self.scheduler_notify.notify_one();
        if !self.stopped_emitted.swap(true, Ordering::SeqCst) {
            self.state.emit_stopped();
        }
        self.subscribers_shutdown.cancel();
    }

    /// Gracefully stop all background tasks, cancel in-flight requests, deliver
    /// [`forgecue_models::StateEvent::EngineStopped`], and terminate active subscriptions.
    /// Idempotent; safe to call multiple times.
    pub async fn shutdown(&self) -> Result<(), CoreError> {
        let _lifecycle = self.lifecycle_lock.lock().await;
        if let Ok(mut phase) = self.lifecycle_phase.lock() {
            *phase = LifecycleState::ShutDown;
        }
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
        if !self.stopped_emitted.swap(true, Ordering::SeqCst) {
            self.state.emit_stopped();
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

    // ---- Power & Network Lifecycle Hooks (called by native frontend or tests) ----

    pub fn notify_system_sleep(&self) {
        if self.lifecycle_state() == LifecycleState::ShutDown {
            return;
        }
        if let Ok(mut p) = self.power.lock() {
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
        let should_trigger = if let Ok(mut p) = self.power.lock() {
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
        } else {
            false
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
        if let Ok(mut p) = self.power.lock() {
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
        let due = if let Ok(mut p) = self.power.lock() {
            let allow = p.last_enrichment_invalidation.is_none_or(|prev| {
                now.signed_duration_since(prev)
                    .to_std()
                    .map_or(true, |elapsed| elapsed >= interval)
            });
            if allow {
                p.last_enrichment_invalidation = Some(now);
            }
            allow
        } else {
            false
        };
        if due {
            self.storage.run(Storage::clear_enrichment_cache).await?;
            self.wake_scheduler(SchedulerWake::SyncForceOnce);
        }
        Ok(due)
    }

    pub(super) fn wake_scheduler(&self, kind: SchedulerWake) {
        if let Ok(mut p) = self.power.lock() {
            p.pending_wake = Some(p.pending_wake.map_or(kind, |prev| prev.max(kind)));
        }
        self.scheduler_notify.notify_one();
    }

    pub(super) fn take_scheduler_wake(&self) -> Option<SchedulerWake> {
        self.power
            .lock()
            .ok()
            .and_then(|mut p| p.pending_wake.take())
    }

    fn notify_scheduler_for_config_change(&self, old: &ForgeCueConfig, new: &ForgeCueConfig) {
        if let Some(wake) = classify_config_wake(old, new) {
            self.wake_scheduler(wake);
        }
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

    // ---- Configuration & 3-Level Reset (strictly serialized via `config_lock`) ----

    pub fn config(&self) -> ForgeCueConfig {
        self.state.config()
    }

    pub fn config_path(&self) -> &Path {
        self.config_service.path()
    }

    pub fn config_check_strict(&self) -> ConfigCheckReport {
        self.config_service.check_strict()
    }

    pub fn update_config(&self, config: &ForgeCueConfig) -> Result<ForgeCueConfig, CoreError> {
        self.ensure_not_shut_down()?;
        let _guard = self
            .config_lock
            .lock()
            .map_err(|_| CoreError::persistence("configuration lock poisoned"))?;
        self.ensure_not_shut_down()?;
        let old_cfg = self.state.config();
        let (normalized, status) = self.config_service.save(config)?;
        self.state.set_config(normalized.clone(), status);
        self.notify_scheduler_for_config_change(&old_cfg, &normalized);
        Ok(normalized)
    }

    /// Atomically read-modify-validate-persist configuration under a single serialization lock,
    /// eliminating lost-update races across concurrent writers.
    pub fn modify_config<F>(&self, mutate: F) -> Result<ForgeCueConfig, CoreError>
    where
        F: FnOnce(&mut ForgeCueConfig),
    {
        self.ensure_not_shut_down()?;
        let _guard = self
            .config_lock
            .lock()
            .map_err(|_| CoreError::persistence("configuration lock poisoned"))?;
        self.ensure_not_shut_down()?;
        let old_cfg = self.state.config();
        let mut next = old_cfg.clone();
        mutate(&mut next);
        let (normalized, status) = self.config_service.save(&next)?;
        self.state.set_config(normalized.clone(), status);
        self.notify_scheduler_for_config_change(&old_cfg, &normalized);
        Ok(normalized)
    }

    pub fn reload_config(&self) -> (ForgeCueConfig, ConfigStatus) {
        if self.lifecycle_state() == LifecycleState::ShutDown {
            let snap = self.state.snapshot();
            return (self.state.config(), snap.config_status);
        }
        let Ok(_guard) = self.config_lock.lock() else {
            let snap = self.state.snapshot();
            return (self.state.config(), snap.config_status);
        };
        if self.lifecycle_state() == LifecycleState::ShutDown {
            let snap = self.state.snapshot();
            return (self.state.config(), snap.config_status);
        }
        let old_cfg = self.state.config();
        let (cfg, status) = self.config_service.load();
        if status.valid {
            self.state.set_config(cfg.clone(), status.clone());
            self.notify_scheduler_for_config_change(&old_cfg, &cfg);
        } else {
            // Surface broken/unreadable config file error to UI while keeping last valid config active
            self.state.set_config_status(status.clone());
        }
        (cfg, status)
    }

    pub fn local_account_filters(&self) -> Vec<AccountId> {
        self.state.local_account_filters()
    }

    pub async fn set_local_account_filters(&self, ids: Vec<AccountId>) -> Result<(), CoreError> {
        self.ensure_not_shut_down()?;
        let _acct_guard = self.account_write_lock.lock().await;
        self.ensure_not_shut_down()?;
        let to_save = ids.clone();
        self.storage
            .run(move |s| s.save_local_account_filters(&to_save))
            .await?;
        self.state.set_local_account_filters(ids);
        Ok(())
    }

    pub fn import_gitify_config(
        &self,
        gitify_config_path: &Path,
    ) -> Result<(ForgeCueConfig, Vec<String>), CoreError> {
        self.ensure_not_shut_down()?;
        let _guard = self
            .config_lock
            .lock()
            .map_err(|_| CoreError::persistence("configuration lock poisoned"))?;
        self.ensure_not_shut_down()?;
        let old_cfg = self.state.config();
        let (cfg, status, warnings) = self.config_service.import_gitify_file(gitify_config_path)?;
        self.state.set_config(cfg.clone(), status);
        self.notify_scheduler_for_config_change(&old_cfg, &cfg);
        Ok((cfg, warnings))
    }

    /// Level 1 Reset: resets preferences to defaults while keeping language, filters, and accounts.
    pub fn reset_settings(&self) -> Result<ForgeCueConfig, CoreError> {
        self.modify_config(ForgeCueConfig::reset_settings_preserving_language_and_filters)
    }

    /// Level 2 Reset: resets `config.json` (settings, language, portable filters); keeps accounts.
    pub fn reset_config_file(&self) -> Result<ForgeCueConfig, CoreError> {
        self.ensure_not_shut_down()?;
        let _guard = self
            .config_lock
            .lock()
            .map_err(|_| CoreError::persistence("configuration lock poisoned"))?;
        self.ensure_not_shut_down()?;
        let old_cfg = self.state.config();
        let (cfg, status) = self.config_service.reset_file()?;
        self.state.set_config(cfg.clone(), status);
        self.notify_scheduler_for_config_change(&old_cfg, &cfg);
        Ok(cfg)
    }

    /// Level 3 Full Reset: signs out all accounts, deletes secrets, wipes SQLite, resets writable config.
    pub async fn full_reset(&self) -> Result<(), CoreError> {
        self.ensure_not_shut_down()?;
        let _acct_guard = self.account_write_lock.lock().await;
        self.ensure_not_shut_down()?;
        let accounts = self.state.accounts();
        for acct in accounts {
            if let Some(key) = acct.credential_key()
                && let Err(err) = self.credentials.delete_secret(&key).await
            {
                warn!(account = %acct.id, error = %err, "failed to delete credential during full_reset");
            }
        }
        self.storage.run(Storage::clear_all_data).await?;
        self.state.clear_all();
        if let Ok(mut p) = self.power.lock() {
            p.server_poll_intervals.clear();
            p.recovering_since = None;
            p.last_wake_at = None;
            p.last_enrichment_invalidation = Some(self.clock.now());
            p.pending_wake = None;
        }
        if let Ok(mut locks) = self.persistence_locks.lock() {
            locks.clear();
        }

        // Offload blocking filesystem `fsync` + atomic rename to Tokio blocking pool,
        // updating StateStore WHILE `config_lock` is still held to prevent out-of-order overwrites.
        let config_service = self.config_service.clone();
        let config_lock = Arc::clone(&self.config_lock);
        let state = Arc::clone(&self.state);
        tokio::task::spawn_blocking(move || {
            let _guard = config_lock
                .lock()
                .map_err(|_| CoreError::persistence("configuration lock poisoned"))?;
            match config_service.reset_file() {
                Ok((cfg, status)) => {
                    state.set_config(cfg, status);
                    Ok(())
                }
                Err(err) if err.kind == ErrorKind::ConfigReadOnly => {
                    debug!("full_reset preserved read-only configuration file");
                    Ok(())
                }
                Err(err) => Err(err),
            }
        })
        .await
        .map_err(|e| CoreError::persistence(format!("config reset task failed: {e}")))??;

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use forgecue_models::{Language, SearchToken, Theme};

    use super::*;

    #[test]
    fn classify_config_wake_distinguishes_ui_interval_and_fetch_changes() {
        let base = ForgeCueConfig::default();

        // Purely UI, platform, portable filter, and action-only changes never wake the scheduler.
        let mut ui_only = base.clone();
        ui_only.ui.language = Some(Language::ZhHans);
        ui_only.ui.theme = Theme::Dark;
        ui_only.ui.wrap_notification_title = true;
        ui_only.platform.notification_volume = 50;
        ui_only.platform.show_notifications_count_in_tray = false;
        ui_only.filters.hide_bots = true;
        ui_only
            .filters
            .include_search_tokens
            .push(SearchToken::parse("org:acme").expect("token"));
        ui_only.settings.delay_notification_state = true;
        ui_only.settings.mark_as_done_on_open = true;
        assert_eq!(classify_config_wake(&base, &ui_only), None);

        // Changing only fetch_interval_ms reschedules without forcing an immediate sync.
        let mut interval_only = base.clone();
        interval_only.settings.fetch_interval_ms = 180_000;
        assert_eq!(
            classify_config_wake(&base, &interval_only),
            Some(SchedulerWake::RescheduleOnly)
        );

        // Disabling detailed_notifications alone triggers a normal conditional sync.
        let mut detailed_off = base.clone();
        detailed_off.settings.detailed_notifications = false;
        assert_eq!(
            classify_config_wake(&base, &detailed_off),
            Some(SchedulerWake::SyncNormal)
        );

        // Enabling detailed_notifications (false -> true) forces ETag bypass once to enrich.
        assert_eq!(
            classify_config_wake(&detailed_off, &base),
            Some(SchedulerWake::SyncForceOnce)
        );

        // Sync scope changes always force ETag bypass once so cached lists stay consistent.
        let mut participating = base.clone();
        participating.settings.participating = true;
        assert_eq!(
            classify_config_wake(&base, &participating),
            Some(SchedulerWake::SyncForceOnce)
        );

        let mut fetch_all = base.clone();
        fetch_all.settings.fetch_all_notifications = false;
        assert_eq!(
            classify_config_wake(&base, &fetch_all),
            Some(SchedulerWake::SyncForceOnce)
        );

        let mut fetch_read = base.clone();
        fetch_read.settings.fetch_read_notifications = true;
        assert_eq!(
            classify_config_wake(&base, &fetch_read),
            Some(SchedulerWake::SyncForceOnce)
        );

        let mut max_pages = base.clone();
        max_pages.settings.max_pages_per_sync = 5;
        assert_eq!(
            classify_config_wake(&base, &max_pages),
            Some(SchedulerWake::SyncForceOnce)
        );

        // Coalescing priority ordering: SyncForceOnce > SyncNormal > RescheduleOnly.
        assert!(SchedulerWake::SyncForceOnce > SchedulerWake::SyncNormal);
        assert!(SchedulerWake::SyncNormal > SchedulerWake::RescheduleOnly);
    }
}
