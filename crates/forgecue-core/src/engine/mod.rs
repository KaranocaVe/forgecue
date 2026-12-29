//! Stateful `CoreEngine` orchestrating sync, enrichment caching, background scheduling,
//! notification actions, URL resolution, configuration, and lifecycle management.

mod accounts;
mod actions;
mod scheduler;
pub(crate) mod sync;

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex as StdMutex, MutexGuard as StdMutexGuard};
use std::time::Duration;

use chrono::{DateTime, Utc};
use forgecue_adapters::{
    AdapterRegistry, DiscoveredGhCliAccount, ForgeHttpClient, RetryPolicy, default_registry,
    list_gh_cli_accounts,
};
use forgecue_models::{
    Account, AccountId, AccountNotifications, ConfigStatus, ContainerSummary, CoreError,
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
    AppPaths, AtomicNetworkMonitor, Clock, CredentialStore, InMemoryCredentialStore,
    NetworkMonitor, SystemClock, UrlOpener,
};
use secrecy::SecretString;
use serde::{Deserialize, Serialize};
use tokio::sync::{Mutex, Notify};
use tokio::task::{JoinHandle, JoinSet};
use tokio_util::sync::CancellationToken;
use tracing::{debug, info, warn};
use url::Url;

use crate::config_service::{ConfigCheckReport, ConfigService};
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
    pub(super) config_lock: Mutex<()>,
    pub(super) account_write_lock: Mutex<()>,
    pub(super) persistence_locks: StdMutex<HashMap<AccountId, Arc<Mutex<()>>>>,
    pub(super) reset_epoch: AtomicU64,
    pub(super) credentials: Arc<dyn CredentialStore>,
    pub(super) registry: AdapterRegistry,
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

/// Migrate any legacy SQLite account rows whose `hostname` still contains a URL query/userinfo
/// secret into `CredentialStore` under `account.url_credential_key()`, stripping `hostname` and
/// persisting the sanitized row back to SQLite.
fn migrate_legacy_url_secrets(
    storage: &Storage,
    credentials: &Arc<dyn CredentialStore>,
    accounts: &mut [Account],
) {
    let pending: Vec<(usize, String, String)> = accounts
        .iter()
        .enumerate()
        .filter(|(_, acct)| forgecue_models::has_url_query_secret(&acct.hostname))
        .map(|(idx, acct)| (idx, acct.url_credential_key(), acct.hostname.clone()))
        .collect();
    if pending.is_empty() {
        return;
    }

    let creds = Arc::clone(credentials);
    let results: Vec<Result<usize, (usize, CoreError)>> = std::thread::spawn(move || {
        let Ok(rt) = tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .build()
        else {
            return Vec::new();
        };
        rt.block_on(async move {
            let mut out = Vec::with_capacity(pending.len());
            for (idx, key, raw_url) in pending {
                match creds.set_secret(&key, SecretString::from(raw_url)).await {
                    Ok(()) => out.push(Ok(idx)),
                    Err(err) => out.push(Err((idx, err))),
                }
            }
            out
        })
    })
    .join()
    .unwrap_or_default();

    for res in results {
        match res {
            Ok(idx) => {
                let acct = &mut accounts[idx];
                acct.hostname = forgecue_models::strip_url_secret_for_storage(&acct.hostname);
                if let Err(err) = storage.upsert_account(acct) {
                    warn!(
                        account = %acct.id,
                        error = %err,
                        "failed to persist migrated secret-stripped account hostname to SQLite"
                    );
                }
            }
            Err((idx, err)) => {
                warn!(
                    account = %accounts[idx].id,
                    error = %err,
                    "could not migrate legacy tokenized URL into credential store; retaining legacy row"
                );
            }
        }
    }
}

impl CoreEngine {
    /// Initialize a new `CoreEngine` (loads config, SQLite accounts, and cached notifications).
    /// Call [`CoreEngine::start`] to activate background scheduling.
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

        let mut accounts = storage.list_accounts()?;
        migrate_legacy_url_secrets(&storage, &credentials, &mut accounts);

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
            config_lock: Mutex::new(()),
            account_write_lock: Mutex::new(()),
            persistence_locks: StdMutex::new(HashMap::new()),
            reset_epoch: AtomicU64::new(0),
            credentials,
            registry,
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
        let mut map = self
            .persistence_locks
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        Arc::clone(
            map.entry(account_id.clone())
                .or_insert_with(|| Arc::new(Mutex::new(()))),
        )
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

    /// Start the engine and spawn its structured background schedulers using `Weak` handles
    /// so dropping the last `Arc<CoreEngine>` never leaks tasks.
    pub async fn start(self: &Arc<Self>) -> Result<(), CoreError> {
        let _lifecycle = self.lifecycle_lock.lock().await;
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

    fn notify_scheduler_for_config_change(&self, old: &ForgeCueConfig, new: &ForgeCueConfig) {
        if old.settings.fetch_interval_ms != new.settings.fetch_interval_ms {
            self.reschedule_all_poll_deadlines(new.settings.fetch_interval_ms);
        }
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

    // ---- Configuration & 3-Level Reset (async disk I/O serialized via `config_lock`) ----

    pub fn config(&self) -> ForgeCueConfig {
        self.state.config()
    }

    pub fn config_status(&self) -> ConfigStatus {
        self.state.config_status()
    }

    pub fn config_path(&self) -> &Path {
        self.config_service.path()
    }

    pub fn config_check_strict(&self) -> ConfigCheckReport {
        self.config_service.check_strict()
    }

    pub async fn update_config(
        &self,
        config: &ForgeCueConfig,
    ) -> Result<ForgeCueConfig, CoreError> {
        self.ensure_not_shut_down()?;
        let _guard = self.config_lock.lock().await;
        self.ensure_not_shut_down()?;
        let old_cfg = self.state.config();
        let next = config.clone();
        let config_service = self.config_service.clone();
        let (normalized, status) = tokio::task::spawn_blocking(move || config_service.save(&next))
            .await
            .map_err(|e| CoreError::persistence(format!("config save task failed: {e}")))??;
        self.state.set_config(normalized.clone(), status);
        self.notify_scheduler_for_config_change(&old_cfg, &normalized);
        Ok(normalized)
    }

    /// Atomically read-modify-validate-persist configuration under a single async serialization lock
    /// (offloading blocking `fsync` to Tokio's blocking pool), eliminating lost-update races.
    pub async fn modify_config<F>(&self, mutate: F) -> Result<ForgeCueConfig, CoreError>
    where
        F: FnOnce(&mut ForgeCueConfig),
    {
        self.ensure_not_shut_down()?;
        let _guard = self.config_lock.lock().await;
        self.ensure_not_shut_down()?;
        let old_cfg = self.state.config();
        let mut next = old_cfg.clone();
        mutate(&mut next);
        let config_service = self.config_service.clone();
        let (normalized, status) = tokio::task::spawn_blocking(move || config_service.save(&next))
            .await
            .map_err(|e| CoreError::persistence(format!("config save task failed: {e}")))??;
        self.state.set_config(normalized.clone(), status);
        self.notify_scheduler_for_config_change(&old_cfg, &normalized);
        Ok(normalized)
    }

    /// Apply an RFC 7396 JSON Merge Patch asynchronously, preserving unknown forward-compatible
    /// keys on disk and validating before atomic persistence.
    pub async fn patch_config_json(&self, patch_json: &str) -> Result<ForgeCueConfig, CoreError> {
        self.ensure_not_shut_down()?;
        let _guard = self.config_lock.lock().await;
        self.ensure_not_shut_down()?;
        let old_cfg = self.state.config();
        let fallback_cfg = old_cfg.clone();
        let patch = patch_json.to_string();
        let config_service = self.config_service.clone();
        let (normalized, status) =
            tokio::task::spawn_blocking(move || config_service.patch_json(&patch, &fallback_cfg))
                .await
                .map_err(|e| CoreError::persistence(format!("config patch task failed: {e}")))??;
        self.state.set_config(normalized.clone(), status);
        self.notify_scheduler_for_config_change(&old_cfg, &normalized);
        Ok(normalized)
    }

    pub async fn reload_config(&self) -> (ForgeCueConfig, ConfigStatus) {
        if self.lifecycle_state() == LifecycleState::ShutDown {
            return (self.state.config(), self.state.config_status());
        }
        let _guard = self.config_lock.lock().await;
        if self.lifecycle_state() == LifecycleState::ShutDown {
            return (self.state.config(), self.state.config_status());
        }
        let old_cfg = self.state.config();
        let config_service = self.config_service.clone();
        let (cfg, status) = match tokio::task::spawn_blocking(move || config_service.load()).await {
            Ok(res) => res,
            Err(e) => {
                let status = ConfigStatus::new(
                    self.config_service.path().display().to_string(),
                    false,
                    true,
                    false,
                    Some(format!("config reload task failed: {e}")),
                );
                self.state.set_config_status(status.clone());
                return (old_cfg, status);
            }
        };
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

    /// Persist and apply device-local account filter IDs, filtering against currently enrolled
    /// active accounts (deduplicated, preserving order) so SQLite and `StateStore` never diverge.
    pub async fn set_local_account_filters(&self, ids: Vec<AccountId>) -> Result<(), CoreError> {
        self.ensure_not_shut_down()?;
        let _acct_guard = self.account_write_lock.lock().await;
        self.ensure_not_shut_down()?;
        let active: HashSet<AccountId> = self.state.accounts().into_iter().map(|a| a.id).collect();
        let mut seen = HashSet::with_capacity(ids.len());
        let sanitized: Vec<AccountId> = ids
            .into_iter()
            .filter(|id| active.contains(id) && seen.insert(id.clone()))
            .collect();
        let to_save = sanitized.clone();
        self.storage
            .run(move |s| s.save_local_account_filters(&to_save))
            .await?;
        self.state.set_local_account_filters(sanitized);
        Ok(())
    }

    pub async fn import_gitify_config(
        &self,
        gitify_config_path: &Path,
    ) -> Result<(ForgeCueConfig, Vec<String>), CoreError> {
        self.ensure_not_shut_down()?;
        let _guard = self.config_lock.lock().await;
        self.ensure_not_shut_down()?;
        let old_cfg = self.state.config();
        let path = gitify_config_path.to_path_buf();
        let config_service = self.config_service.clone();
        let (cfg, status, warnings) =
            tokio::task::spawn_blocking(move || config_service.import_gitify_file(&path))
                .await
                .map_err(|e| CoreError::persistence(format!("gitify import task failed: {e}")))??;
        self.state.set_config(cfg.clone(), status);
        self.notify_scheduler_for_config_change(&old_cfg, &cfg);
        Ok((cfg, warnings))
    }

    /// Level 1 Reset: resets preferences to defaults while keeping language, filters, and accounts.
    pub async fn reset_settings(&self) -> Result<ForgeCueConfig, CoreError> {
        self.modify_config(ForgeCueConfig::reset_settings_preserving_language_and_filters)
            .await
    }

    /// Level 2 Reset: resets `config.json` (settings, language, portable filters); keeps accounts.
    pub async fn reset_config_file(&self) -> Result<ForgeCueConfig, CoreError> {
        self.ensure_not_shut_down()?;
        let _guard = self.config_lock.lock().await;
        self.ensure_not_shut_down()?;
        let old_cfg = self.state.config();
        let config_service = self.config_service.clone();
        let (cfg, status) = tokio::task::spawn_blocking(move || config_service.reset_file())
            .await
            .map_err(|e| CoreError::persistence(format!("config reset task failed: {e}")))??;
        self.state.set_config(cfg.clone(), status);
        self.notify_scheduler_for_config_change(&old_cfg, &cfg);
        Ok(cfg)
    }

    /// Level 3 Full Reset: signs out all accounts, deletes secrets (including tokenized URLs),
    /// wipes SQLite, bumps monotonic `reset_epoch`, and resets writable configuration.
    pub async fn full_reset(&self) -> Result<(), CoreError> {
        self.ensure_not_shut_down()?;
        let _acct_guard = self.account_write_lock.lock().await;
        self.ensure_not_shut_down()?;

        let accounts = self.state.accounts();

        // Strict lock hierarchy: `account_write_lock` -> ALL per-account persistence mutexes
        // acquired in deterministic ascending `AccountId` order (deadlock-free!), guaranteeing
        // no overlapping sync/action SQLite write can race with `clear_all_data()`.
        let mut lock_entries: Vec<(AccountId, Arc<Mutex<()>>)> = {
            let mut map = self
                .persistence_locks
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            for acct in &accounts {
                map.entry(acct.id.clone())
                    .or_insert_with(|| Arc::new(Mutex::new(())));
            }
            map.iter()
                .map(|(id, lock)| (id.clone(), Arc::clone(lock)))
                .collect()
        };
        lock_entries.sort_by(|(a, _), (b, _)| a.cmp(b));

        {
            let mut persist_guards = Vec::with_capacity(lock_entries.len());
            for (_, lock) in &lock_entries {
                persist_guards.push(lock.lock().await);
            }

            for acct in &accounts {
                if let Some(key) = acct.credential_key()
                    && let Err(err) = self.credentials.delete_secret(&key).await
                {
                    warn!(account = %acct.id, error = %err, "failed to delete credential during full_reset");
                }
                if forgecue_models::has_http_scheme_ignore_ascii_case(&acct.hostname)
                    || acct.id.as_str().contains("#q=")
                {
                    let url_key = acct.url_credential_key();
                    if let Err(err) = self.credentials.delete_secret(&url_key).await
                        && err.kind != ErrorKind::CredentialStoreUnavailable
                    {
                        warn!(account = %acct.id, error = %err, "failed to delete secret URL during full_reset");
                    }
                }
            }

            self.storage.run(Storage::clear_all_data).await?;
            let new_epoch = self.state.clear_all();
            self.reset_epoch.store(new_epoch, Ordering::Release);

            {
                let mut p = self.lock_power();
                p.server_poll_intervals.clear();
                p.last_poll_at.clear();
                p.next_poll_at.clear();
                p.recovering_since = None;
                p.last_wake_at = None;
                p.last_enrichment_invalidation = Some(self.clock.now());
                p.pending_wake = None;
            }
            {
                let mut inflight = self.lock_in_flight_syncs();
                for entry in inflight.values_mut() {
                    entry.pending_force = false;
                }
            }
            drop(persist_guards);
        }
        drop(lock_entries);

        // Prune ONLY unreferenced lock entries; NEVER call `locks.clear()` while external
        // in-flight tasks may still hold an `Arc<Mutex<()>>` handle.
        {
            let mut locks = self
                .persistence_locks
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            locks.retain(|_, lock| Arc::strong_count(lock) > 1);
        }

        // Offload blocking filesystem `fsync` + atomic rename to Tokio blocking pool,
        // updating StateStore WHILE `config_lock` is held to prevent out-of-order overwrites.
        let _cfg_guard = self.config_lock.lock().await;
        let config_service = self.config_service.clone();
        match tokio::task::spawn_blocking(move || config_service.reset_file())
            .await
            .map_err(|e| CoreError::persistence(format!("config reset task failed: {e}")))?
        {
            Ok((cfg, status)) => {
                self.state.set_config(cfg, status);
                Ok(())
            }
            Err(err) if err.kind == ErrorKind::ConfigReadOnly => {
                debug!("full_reset preserved read-only configuration file");
                Ok(())
            }
            Err(err) => Err(err),
        }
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
