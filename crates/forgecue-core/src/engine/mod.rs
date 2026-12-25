//! Stateful `CoreEngine` orchestrating sync, enrichment caching, background scheduling,
//! notification actions, URL resolution, configuration, and lifecycle management.

mod accounts;
mod actions;
mod scheduler;
mod sync;

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex as StdMutex};
use std::time::Duration;

use chrono::{DateTime, Utc};
use forgecue_adapters::{AdapterRegistry, ForgeHttpClient, RetryPolicy, default_registry};
use forgecue_models::{
    AccountId, AccountNotifications, ConfigStatus, ContainerSummary, CoreError,
    EngineStateSnapshot, ErrorKind, FilterFacetCounts, ForgeCueConfig, Notification,
    NotificationGroup, NotificationQuery, RepositoryGroup, SyncProgress,
};
use forgecue_platform::{
    AppPaths, AtomicNetworkMonitor, Clock, CredentialStore, NetworkMonitor, OsCredentialStore,
    SystemClock, SystemUrlOpener, UrlOpener,
};
use tokio::sync::{Mutex, Notify, watch};
use tokio::task::{JoinHandle, JoinSet};
use tokio_util::sync::CancellationToken;
use tracing::{debug, info, warn};

use crate::config_service::{ConfigCheckReport, ConfigService};
use crate::state::{DEFAULT_EVENT_CHANNEL_CAPACITY, EventSubscription, StateStore};
use crate::storage::Storage;

pub(super) const RECOVERY_WINDOW: Duration = Duration::from_secs(30);
pub(super) const RECOVERY_POLL_INTERVAL: Duration = Duration::from_secs(5);
pub(super) const ACCOUNT_REFRESH_INTERVAL: Duration = Duration::from_secs(3600);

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
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BulkActionReport {
    pub succeeded_ids: Vec<String>,
    pub failed: Vec<(String, forgecue_models::ErrorInfo)>,
}

/// Recovery & wake throttling state guarded by a short-lived std Mutex (never held across `.await`).
#[derive(Default)]
pub(super) struct PowerRecoveryState {
    pub recovering_since: Option<DateTime<Utc>>,
    pub last_wake_at: Option<DateTime<Utc>>,
    pub last_enrichment_invalidation: Option<DateTime<Utc>>,
    pub server_poll_intervals: HashMap<AccountId, u64>,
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
    pub(super) credentials: Arc<dyn CredentialStore>,
    pub(super) registry: AdapterRegistry,
    pub(super) http: ForgeHttpClient,
    pub(super) clock: Arc<dyn Clock>,
    pub(super) url_opener: Arc<dyn UrlOpener>,
    pub(super) network: Arc<dyn NetworkMonitor>,
    running: AtomicBool,
    shut_down: AtomicBool,
    pub(super) active_syncs: AtomicUsize,
    pub(super) root_cancel: CancellationToken,
    lifecycle_lock: Mutex<()>,
    tasks: Mutex<JoinSet<()>>,
    pub(super) scheduler_notify: Arc<Notify>,
    pub(super) in_flight_accounts: StdMutex<HashSet<AccountId>>,
    pub(super) pending_force_refresh: StdMutex<HashSet<AccountId>>,
    pub(super) power: StdMutex<PowerRecoveryState>,
    enable_background_scheduler: bool,
}

impl std::fmt::Debug for CoreEngine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CoreEngine")
            .field("running", &self.running.load(Ordering::SeqCst))
            .field("shut_down", &self.shut_down.load(Ordering::SeqCst))
            .field("revision", &self.state.revision())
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
        let registry = opts
            .registry
            .unwrap_or_else(|| default_registry(http.clone()));
        let credentials: Arc<dyn CredentialStore> = opts
            .credential_store
            .unwrap_or_else(|| Arc::new(OsCredentialStore::default()));
        let clock: Arc<dyn Clock> = opts.clock.unwrap_or_else(|| Arc::new(SystemClock));
        let url_opener: Arc<dyn UrlOpener> =
            opts.url_opener.unwrap_or_else(|| Arc::new(SystemUrlOpener));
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
            initial_buckets.push(AccountNotifications {
                account_id: acct.id.clone(),
                forge: acct.forge,
                hostname: acct.hostname.clone(),
                account_login: acct.user.login.clone(),
                notifications: notifs,
                error: None,
                sso_required: false,
                transport_failure: false,
                synced_at: None,
            });
        }

        let state = StateStore::new(
            config,
            config_status,
            accounts,
            local_account_filters,
            initial_buckets,
            opts.event_channel_capacity,
        );
        state.set_flags(Some(network.is_online()), None, None, None);

        let power = PowerRecoveryState {
            server_poll_intervals,
            ..PowerRecoveryState::default()
        };

        Ok(Arc::new(Self {
            state,
            storage,
            config_service,
            credentials,
            registry,
            http,
            clock,
            url_opener,
            network,
            running: AtomicBool::new(false),
            shut_down: AtomicBool::new(false),
            active_syncs: AtomicUsize::new(0),
            root_cancel: CancellationToken::new(),
            lifecycle_lock: Mutex::new(()),
            tasks: Mutex::new(JoinSet::new()),
            scheduler_notify: Arc::new(Notify::new()),
            in_flight_accounts: StdMutex::new(HashSet::new()),
            pending_force_refresh: StdMutex::new(HashSet::new()),
            power: StdMutex::new(power),
            enable_background_scheduler: opts.enable_background_scheduler,
        }))
    }

    // ---- Lifecycle ----

    /// Start the engine and spawn its structured background schedulers using `Weak` handles
    /// so dropping the last `Arc<CoreEngine>` never leaks tasks.
    pub async fn start(self: &Arc<Self>) -> Result<(), CoreError> {
        let _lifecycle = self.lifecycle_lock.lock().await;
        if self.shut_down.load(Ordering::SeqCst) {
            return Err(CoreError::not_running());
        }
        if self.running.swap(true, Ordering::SeqCst) {
            return Ok(());
        }

        self.state.emit_started();

        if self.enable_background_scheduler {
            let mut tasks = self.tasks.lock().await;
            if self.shut_down.load(Ordering::SeqCst) {
                self.running.store(false, Ordering::SeqCst);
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
        }

        info!("ForgeCue CoreEngine started");
        Ok(())
    }

    /// Synchronously signal shutdown and cancel all in-flight operations without blocking.
    /// Safe to invoke from `Drop` implementations (including FFI wrappers).
    pub fn request_shutdown(&self) {
        self.shut_down.store(true, Ordering::SeqCst);
        self.running.store(false, Ordering::SeqCst);
        self.root_cancel.cancel();
        self.scheduler_notify.notify_one();
    }

    /// Gracefully stop all background tasks, cancel in-flight requests, and release resources.
    /// Idempotent; safe to call multiple times.
    pub async fn shutdown(&self) -> Result<(), CoreError> {
        let _lifecycle = self.lifecycle_lock.lock().await;
        let already_down = self.shut_down.swap(true, Ordering::SeqCst);
        self.running.store(false, Ordering::SeqCst);
        self.root_cancel.cancel();
        self.scheduler_notify.notify_one();

        let mut tasks = self.tasks.lock().await;
        while let Some(res) = tasks.join_next().await {
            if let Err(err) = res
                && !err.is_cancelled()
            {
                warn!(error = %err, "background scheduler task exited with join error");
            }
        }

        if !already_down {
            self.state.emit_stopped();
            info!("ForgeCue CoreEngine shut down cleanly");
        }
        Ok(())
    }

    pub fn is_running(&self) -> bool {
        self.running.load(Ordering::SeqCst) && !self.shut_down.load(Ordering::SeqCst)
    }

    pub(super) fn ensure_not_shut_down(&self) -> Result<(), CoreError> {
        if self.shut_down.load(Ordering::SeqCst) {
            return Err(CoreError::not_running());
        }
        Ok(())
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
            .subscribe_with_snapshot(self.root_cancel.child_token())
    }

    pub fn subscribe_progress(&self) -> watch::Receiver<SyncProgress> {
        self.state.subscribe_progress()
    }

    // ---- Power & Network Lifecycle Hooks (called by native frontend or tests) ----

    pub fn notify_system_sleep(&self) {
        if let Ok(mut p) = self.power.lock() {
            p.recovering_since = None;
            p.last_wake_at = None;
        }
        self.state.set_flags(None, Some(true), None, Some(false));
        self.scheduler_notify.notify_one();
    }

    pub fn notify_system_wake(&self) {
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
            self.scheduler_notify.notify_one();
        }
    }

    pub fn notify_network_change(&self, online: bool) {
        if !self.network.set_online(online) {
            return;
        }
        if let Ok(mut p) = self.power.lock() {
            p.recovering_since = online.then(|| self.clock.now());
        }
        self.state.set_flags(Some(online), None, None, Some(online));
        self.scheduler_notify.notify_one();
    }

    /// Throttled enrichment cache invalidation when GUI window regains focus (exact Gitify rule).
    pub async fn notify_window_focused(&self) -> Result<bool, CoreError> {
        self.ensure_not_shut_down()?;
        let now = self.clock.now();
        let interval = Duration::from_millis(self.state.config().settings.fetch_interval_ms);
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
            self.scheduler_notify.notify_one();
        }
        Ok(due)
    }

    // ---- Queries & Facets (zero snapshot clone) ----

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

    // ---- Configuration & 3-Level Reset ----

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
        let (normalized, status) = self.config_service.save(config)?;
        self.state.set_config(normalized.clone(), status);
        self.scheduler_notify.notify_one();
        Ok(normalized)
    }

    pub fn reload_config(&self) -> (ForgeCueConfig, ConfigStatus) {
        let (cfg, status) = self.config_service.load();
        if status.valid {
            self.state.set_config(cfg.clone(), status.clone());
            self.scheduler_notify.notify_one();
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
        let (cfg, status, warnings) = self.config_service.import_gitify_file(gitify_config_path)?;
        self.state.set_config(cfg.clone(), status);
        self.scheduler_notify.notify_one();
        Ok((cfg, warnings))
    }

    /// Level 1 Reset: resets preferences to defaults while keeping language, filters, and accounts.
    pub fn reset_settings(&self) -> Result<ForgeCueConfig, CoreError> {
        self.ensure_not_shut_down()?;
        let mut cfg = self.state.config();
        cfg.reset_settings_preserving_language_and_filters();
        self.update_config(&cfg)
    }

    /// Level 2 Reset: resets `config.json` (settings, language, portable filters); keeps accounts.
    pub fn reset_config_file(&self) -> Result<ForgeCueConfig, CoreError> {
        self.ensure_not_shut_down()?;
        let (cfg, status) = self.config_service.reset_file()?;
        self.state.set_config(cfg.clone(), status);
        self.scheduler_notify.notify_one();
        Ok(cfg)
    }

    /// Level 3 Full Reset: signs out all accounts, deletes secrets, wipes SQLite, resets writable config.
    pub async fn full_reset(&self) -> Result<(), CoreError> {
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
        }

        // Reset config file if writable; leave read-only dotfiles untouched (matching Gitify)
        match self.config_service.reset_file() {
            Ok((cfg, status)) => self.state.set_config(cfg, status),
            Err(err) if err.kind == ErrorKind::ConfigReadOnly => {
                debug!("full_reset preserved read-only configuration file");
            }
            Err(err) => return Err(err),
        }
        Ok(())
    }
}
