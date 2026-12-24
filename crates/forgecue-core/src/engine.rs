//! Stateful `CoreEngine` orchestrating sync, enrichment caching, background scheduling,
//! notification actions, URL resolution, configuration, and lifecycle management.

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex as StdMutex};
use std::time::Duration;

use chrono::{DateTime, Utc};
use forgecue_adapters::{
    AccountWebUrls, ActionOutcome, AdapterRegistry, AuthVerifyRequest, DeviceFlowPollOutcome,
    DeviceFlowSession, ForgeHttpClient, GitHubScopePreset, ListNotificationsOptions,
    ListNotificationsOutcome, ResolvedAuth, RetryPolicy, UrlResolveIntent, default_registry,
    poll_device_flow_once, start_device_flow,
};
use forgecue_models::{
    Account, AccountId, AccountNotifications, AuthMethod, CoreError, EngineStateSnapshot,
    ErrorKind, FilterFacetCounts, ForgeCapabilities, ForgeCueConfig, ForgeKind, GitHubCliIdentity,
    Notification, NotificationActionKind, NotificationQuery, RepositoryGroup, SyncProgress,
    all_accounts_lost_connection, compute_facet_counts, filter_notifications, group_by_repository,
    matches_base_filters, sort_notifications,
};
use forgecue_platform::{
    AppPaths, AtomicNetworkMonitor, Clock, CredentialStore, NetworkMonitor, OsCredentialStore,
    SystemClock, SystemUrlOpener, UrlOpener,
};
use secrecy::{ExposeSecret, SecretString};
use tokio::sync::{Mutex, Notify, Semaphore, watch};
use tokio::task::JoinSet;
use tokio_util::sync::CancellationToken;
use tracing::{debug, info, warn};
use url::Url;

use crate::config_service::{ConfigCheckReport, ConfigService};
use crate::state::{DEFAULT_EVENT_CHANNEL_CAPACITY, EventSubscription, StateStore};
use crate::storage::{Storage, SyncCheckpoint};

const RECOVERY_WINDOW: Duration = Duration::from_secs(30);
const RECOVERY_POLL_INTERVAL: Duration = Duration::from_secs(5);
const ACCOUNT_REFRESH_INTERVAL: Duration = Duration::from_secs(3600);

/// Builder options for constructing a [`CoreEngine`].
pub struct CoreEngineOptions {
    pub paths: AppPaths,
    pub in_memory_storage: bool,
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
struct PowerRecoveryState {
    recovering_since: Option<DateTime<Utc>>,
    last_wake_at: Option<DateTime<Utc>>,
    last_enrichment_invalidation: Option<DateTime<Utc>>,
    server_poll_intervals: HashMap<AccountId, u64>,
}

/// Core notification engine — completely headless, embeddable, and thread-safe.
pub struct CoreEngine {
    state: Arc<StateStore>,
    storage: Storage,
    config_service: ConfigService,
    credentials: Arc<dyn CredentialStore>,
    registry: AdapterRegistry,
    http: ForgeHttpClient,
    clock: Arc<dyn Clock>,
    url_opener: Arc<dyn UrlOpener>,
    network: Arc<dyn NetworkMonitor>,
    running: AtomicBool,
    shut_down: AtomicBool,
    root_cancel: CancellationToken,
    tasks: Mutex<JoinSet<()>>,
    scheduler_notify: Arc<Notify>,
    in_flight_accounts: StdMutex<HashSet<AccountId>>,
    power: StdMutex<PowerRecoveryState>,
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

        let config_service = ConfigService::new(opts.paths.config_file);
        let (config, config_status) = config_service.load();

        let storage = if opts.in_memory_storage {
            Storage::open_in_memory()?
        } else {
            Storage::open(&opts.paths.database_file)?
        };

        let accounts = storage.list_accounts()?;
        let local_account_filters = storage.load_local_account_filters()?;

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
            root_cancel: CancellationToken::new(),
            tasks: Mutex::new(JoinSet::new()),
            scheduler_notify: Arc::new(Notify::new()),
            in_flight_accounts: StdMutex::new(HashSet::new()),
            power: StdMutex::new(PowerRecoveryState::default()),
            enable_background_scheduler: opts.enable_background_scheduler,
        }))
    }

    // ---- Lifecycle ----

    /// Start the engine and spawn its single structured background sync scheduler.
    pub async fn start(self: &Arc<Self>) -> Result<(), CoreError> {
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

            let engine_sync = Arc::clone(self);
            tasks.spawn(async move {
                engine_sync.run_sync_scheduler().await;
            });

            let engine_accounts = Arc::clone(self);
            tasks.spawn(async move {
                engine_accounts.run_account_refresh_scheduler().await;
            });

            let engine_net = Arc::clone(self);
            tasks.spawn(async move {
                engine_net.watch_network_changes().await;
            });
        }

        info!("ForgeCue CoreEngine started");
        Ok(())
    }

    /// Gracefully stop all background tasks, cancel in-flight requests, and release resources.
    /// Idempotent; safe to call multiple times.
    pub async fn shutdown(&self) -> Result<(), CoreError> {
        let already_down = self.shut_down.swap(true, Ordering::SeqCst);
        self.running.store(false, Ordering::SeqCst);
        self.root_cancel.cancel();
        self.scheduler_notify.notify_waiters();

        let mut tasks = self.tasks.lock().await;
        while tasks.join_next().await.is_some() {}

        if !already_down {
            self.state.emit_stopped();
            info!("ForgeCue CoreEngine shut down cleanly");
        }
        Ok(())
    }

    pub fn is_running(&self) -> bool {
        self.running.load(Ordering::SeqCst) && !self.shut_down.load(Ordering::SeqCst)
    }

    fn ensure_not_shut_down(&self) -> Result<(), CoreError> {
        if self.shut_down.load(Ordering::SeqCst) {
            return Err(CoreError::not_running());
        }
        Ok(())
    }

    fn child_cancel(&self, external: Option<&CancellationToken>) -> CancellationToken {
        let token = self.root_cancel.child_token();
        if let Some(ext) = external {
            if ext.is_cancelled() {
                token.cancel();
            } else {
                let ext_clone = ext.clone();
                let child = token.clone();
                // Lightweight bridge cancelled automatically when either finishes
                tokio::spawn(async move {
                    tokio::select! {
                        () = ext_clone.cancelled() => child.cancel(),
                        () = child.cancelled() => {}
                    }
                });
            }
        }
        token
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
        self.scheduler_notify.notify_waiters();
    }

    pub fn notify_system_wake(&self) {
        let now = self.clock.now();
        let should_trigger = if let Ok(mut p) = self.power.lock() {
            let dedup = p.last_wake_at.is_some_and(|prev| {
                (now - prev).to_std().unwrap_or(Duration::ZERO) < RECOVERY_WINDOW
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

        self.state.set_flags(
            Some(self.network.is_online()),
            Some(false),
            None,
            Some(should_trigger),
        );
        if should_trigger {
            self.scheduler_notify.notify_waiters();
        }
    }

    pub fn notify_network_change(&self, online: bool) {
        let was_online = self.network.is_online();
        self.network.set_online(online);
        if was_online == online {
            return;
        }
        if let Ok(mut p) = self.power.lock() {
            p.recovering_since = online.then(|| self.clock.now());
        }
        self.state.set_flags(Some(online), None, None, Some(online));
        self.scheduler_notify.notify_waiters();
    }

    /// Throttled enrichment cache invalidation when GUI window regains focus (exact Gitify rule).
    pub async fn notify_window_focused(&self) -> Result<bool, CoreError> {
        let now = self.clock.now();
        let interval = Duration::from_millis(self.state.config().settings.fetch_interval_ms);
        let due = if let Ok(mut p) = self.power.lock() {
            let allow = p
                .last_enrichment_invalidation
                .is_none_or(|prev| (now - prev).to_std().unwrap_or(Duration::ZERO) >= interval);
            if allow {
                p.last_enrichment_invalidation = Some(now);
            }
            allow
        } else {
            false
        };
        if due {
            self.storage.run(Storage::clear_enrichment_cache).await?;
            self.scheduler_notify.notify_waiters();
        }
        Ok(due)
    }

    // ---- Accounts & Auth ----

    pub fn list_accounts(&self) -> Vec<Account> {
        self.state.accounts()
    }

    pub fn get_account(&self, account_id: &AccountId) -> Option<Account> {
        self.state.find_account(account_id)
    }

    pub fn account_capabilities(
        &self,
        account_id: &AccountId,
    ) -> Result<ForgeCapabilities, CoreError> {
        let acct = self
            .state
            .find_account(account_id)
            .ok_or_else(|| CoreError::not_found(format!("account '{account_id}' not found")))?;
        Ok(acct.capabilities())
    }

    pub fn account_web_urls(&self, account_id: &AccountId) -> Result<AccountWebUrls, CoreError> {
        let acct = self
            .state
            .find_account(account_id)
            .ok_or_else(|| CoreError::not_found(format!("account '{account_id}' not found")))?;
        let adapter = self.registry.get(acct.forge)?;
        Ok(adapter.account_web_urls(&acct))
    }

    /// Enroll or re-authenticate an account via Personal Access Token (or Atlassian API Token).
    pub async fn add_account_pat(
        &self,
        forge: ForgeKind,
        hostname: &str,
        token: SecretString,
        username: Option<String>,
        cancel: Option<&CancellationToken>,
    ) -> Result<Account, CoreError> {
        self.ensure_not_shut_down()?;
        let adapter = self.registry.get(forge)?;
        let norm_host = adapter.validate_hostname(hostname)?;
        adapter.validate_token(token.expose_secret())?;

        let auth = if forge == ForgeKind::Bitbucket {
            let email = username
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| {
                    CoreError::validation("Bitbucket Cloud requires an Atlassian email address")
                })?;
            ResolvedAuth::Basic {
                username: email.to_string(),
                token: token.clone(),
            }
        } else {
            ResolvedAuth::Token(token.clone())
        };

        let c = self.child_cancel(cancel);
        let info = adapter
            .fetch_authenticated_user(
                &AuthVerifyRequest {
                    forge,
                    hostname: norm_host.clone(),
                    method: AuthMethod::PersonalAccessToken,
                    auth,
                    client_id: None,
                },
                &c,
            )
            .await?;

        self.persist_enrolled_account(
            forge,
            norm_host,
            AuthMethod::PersonalAccessToken,
            info,
            Some(token),
            None,
            username,
        )
        .await
    }

    /// Start GitHub OAuth Device Flow (caller supplies its OAuth App `client_id`).
    pub async fn start_github_device_flow(
        &self,
        hostname: &str,
        client_id: &str,
        preset: GitHubScopePreset,
        cancel: Option<&CancellationToken>,
    ) -> Result<DeviceFlowSession, CoreError> {
        self.ensure_not_shut_down()?;
        let c = self.child_cancel(cancel);
        start_device_flow(&self.http, hostname, client_id, preset, None, &c).await
    }

    /// Poll a GitHub OAuth Device Flow session once; returns `Pending` or enrolls and returns `Account`.
    pub async fn poll_github_device_flow(
        &self,
        session: &mut DeviceFlowSession,
        is_custom_app: bool,
        cancel: Option<&CancellationToken>,
    ) -> Result<Result<Account, Duration>, CoreError> {
        self.ensure_not_shut_down()?;
        let c = self.child_cancel(cancel);
        match poll_device_flow_once(&self.http, session, None, &c).await? {
            DeviceFlowPollOutcome::Pending { next_interval } => Ok(Err(next_interval)),
            DeviceFlowPollOutcome::Authorized { access_token, .. } => {
                let method = if is_custom_app {
                    AuthMethod::CustomOAuthApp
                } else {
                    AuthMethod::OAuthDeviceFlow
                };
                let adapter = self.registry.get(ForgeKind::GitHub)?;
                let info = adapter
                    .fetch_authenticated_user(
                        &AuthVerifyRequest {
                            forge: ForgeKind::GitHub,
                            hostname: session.hostname.clone(),
                            method,
                            auth: ResolvedAuth::Token(access_token.clone()),
                            client_id: Some(session.client_id.clone()),
                        },
                        &c,
                    )
                    .await?;
                let acct = self
                    .persist_enrolled_account(
                        ForgeKind::GitHub,
                        session.hostname.clone(),
                        method,
                        info,
                        Some(access_token),
                        Some(session.client_id.clone()),
                        None,
                    )
                    .await?;
                Ok(Ok(acct))
            }
        }
    }

    /// Enroll an account backed by live GitHub CLI (`gh`) credentials (never persisted to disk).
    pub async fn add_account_github_cli(
        &self,
        hostname: &str,
        identity: Option<GitHubCliIdentity>,
        cancel: Option<&CancellationToken>,
    ) -> Result<Account, CoreError> {
        self.ensure_not_shut_down()?;
        let adapter = self.registry.get(ForgeKind::GitHub)?;
        let norm_host = adapter.validate_hostname(hostname)?;
        let c = self.child_cancel(cancel);

        let info = adapter
            .fetch_authenticated_user(
                &AuthVerifyRequest {
                    forge: ForgeKind::GitHub,
                    hostname: norm_host.clone(),
                    method: AuthMethod::GitHubCli,
                    auth: ResolvedAuth::GitHubCli { identity },
                    client_id: None,
                },
                &c,
            )
            .await?;

        let scopes = forgecue_models::account::evaluate_scopes(
            ForgeKind::GitHub,
            AuthMethod::GitHubCli,
            &info.scopes,
        );
        if !scopes.has_required {
            return Err(CoreError::new(
                ErrorKind::MissingScopes,
                "GitHub CLI token is missing notification access; run `gh auth refresh -s notifications`",
            ));
        }

        self.persist_enrolled_account(
            ForgeKind::GitHub,
            norm_host,
            AuthMethod::GitHubCli,
            info,
            None,
            None,
            None,
        )
        .await
    }

    #[allow(clippy::too_many_arguments)]
    async fn persist_enrolled_account(
        &self,
        forge: ForgeKind,
        hostname: String,
        method: AuthMethod,
        info: forgecue_adapters::AuthenticatedAccountInfo,
        secret_token: Option<SecretString>,
        client_id: Option<String>,
        username: Option<String>,
    ) -> Result<Account, CoreError> {
        let now = self.clock.now();
        let id = AccountId::generate(forge, &hostname, &info.user.id, method);
        let account = Account {
            id: id.clone(),
            forge,
            method,
            platform: info.platform,
            hostname,
            version: info.version,
            client_id,
            username,
            cli_identity: info.resolved_cli_identity,
            user: info.user,
            scopes: info.scopes,
            credential_generation: 1,
            position: 0,
            created_at: now,
            last_refreshed_at: Some(now),
        };

        // Store secret first so persistence never points to a missing credential
        if let (Some(key), Some(token)) = (account.credential_key(), secret_token) {
            self.credentials.set_secret(&key, token).await?;
        }

        let stored = self.state.upsert_account(account);
        let to_save = stored.clone();
        self.storage
            .run(move |s| s.upsert_account(&to_save))
            .await?;
        self.scheduler_notify.notify_waiters();
        Ok(stored)
    }

    /// Remove an account, its cached notifications, local filters, and stored credential.
    pub async fn remove_account(&self, account_id: &AccountId) -> Result<bool, CoreError> {
        self.ensure_not_shut_down()?;
        let existing = self.state.find_account(account_id);
        let removed = self.state.remove_account(account_id);
        if !removed {
            return Ok(false);
        }

        if let Some(key) = existing.and_then(|a| a.credential_key()) {
            let _ = self.credentials.delete_secret(&key).await;
        }
        if let Ok(mut p) = self.power.lock() {
            p.server_poll_intervals.remove(account_id);
        }

        let aid = account_id.clone();
        self.storage.run(move |s| s.delete_account(&aid)).await?;
        Ok(true)
    }

    /// Promote an account to primary (index 0).
    pub async fn set_primary_account(&self, account_id: &AccountId) -> Result<(), CoreError> {
        self.ensure_not_shut_down()?;
        let ordered = self
            .state
            .set_primary_account(account_id)
            .ok_or_else(|| CoreError::not_found(format!("account '{account_id}' not found")))?;
        self.storage
            .run(move |s| s.reorder_accounts(&ordered))
            .await?;
        Ok(())
    }

    /// Refresh user profile, server version, and granted scopes for one account.
    pub async fn refresh_account_metadata(
        &self,
        account_id: &AccountId,
        cancel: Option<&CancellationToken>,
    ) -> Result<Account, CoreError> {
        self.ensure_not_shut_down()?;
        let mut acct = self
            .state
            .find_account(account_id)
            .ok_or_else(|| CoreError::not_found(format!("account '{account_id}' not found")))?;
        let auth = self.resolve_account_auth(&acct).await?;
        let adapter = self.registry.get(acct.forge)?;
        let c = self.child_cancel(cancel);

        let info = adapter
            .fetch_authenticated_user(
                &AuthVerifyRequest {
                    forge: acct.forge,
                    hostname: acct.hostname.clone(),
                    method: acct.method,
                    auth,
                    client_id: acct.client_id.clone(),
                },
                &c,
            )
            .await?;

        acct.user = info.user;
        acct.platform = info.platform;
        acct.version = info.version;
        acct.scopes = info.scopes;
        if info.resolved_cli_identity.is_some() {
            acct.cli_identity = info.resolved_cli_identity;
        }
        acct.last_refreshed_at = Some(self.clock.now());

        let updated = self.state.upsert_account(acct);
        let to_save = updated.clone();
        self.storage
            .run(move |s| s.upsert_account(&to_save))
            .await?;
        Ok(updated)
    }

    async fn resolve_account_auth(&self, account: &Account) -> Result<ResolvedAuth, CoreError> {
        if account.method == AuthMethod::GitHubCli {
            return Ok(ResolvedAuth::GitHubCli {
                identity: account.cli_identity.clone(),
            });
        }
        let key = account
            .credential_key()
            .ok_or_else(|| CoreError::new(ErrorKind::BadCredentials, "missing credential key"))?;
        let secret = self.credentials.get_secret(&key).await?.ok_or_else(|| {
            CoreError::new(
                ErrorKind::BadCredentials,
                "stored credential not found; sign in again",
            )
        })?;
        if account.forge == ForgeKind::Bitbucket {
            Ok(ResolvedAuth::Basic {
                username: account.username.clone().unwrap_or_default(),
                token: secret,
            })
        } else {
            Ok(ResolvedAuth::Token(secret))
        }
    }

    // ---- Synchronization ----

    /// Synchronize all enrolled accounts concurrently (bounded by `max_concurrent_requests`).
    pub async fn sync_all(
        &self,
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

        let c = self.child_cancel(cancel);
        if c.is_cancelled() {
            return Err(CoreError::cancelled());
        }

        self.state.set_flags(None, None, Some(true), None);
        self.state.update_progress(SyncProgress {
            in_progress: true,
            completed_accounts: 0,
            total_accounts: accounts.len(),
            active_account: None,
            updated_at: self.clock.now(),
        });

        let concurrency = self.state.config().settings.max_concurrent_requests.max(1);
        let sem = Arc::new(Semaphore::new(concurrency));

        let futs = accounts.iter().map(|acct| {
            let sem = Arc::clone(&sem);
            let c = c.clone();
            let id = acct.id.clone();
            async move {
                let Ok(_permit) = sem.acquire_owned().await else {
                    return;
                };
                let _ = self.sync_single_account(&id, force_refresh, &c).await;
            }
        });
        futures::future::join_all(futs).await;

        let snap = self.state.snapshot();
        let still_recovering = self.evaluate_recovery_state(&snap.account_notifications);
        self.state
            .set_flags(None, None, Some(false), Some(still_recovering));
        self.state.update_progress(SyncProgress {
            in_progress: false,
            completed_accounts: accounts.len(),
            total_accounts: accounts.len(),
            active_account: None,
            updated_at: self.clock.now(),
        });

        if c.is_cancelled() {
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
        let c = self.child_cancel(cancel);
        self.sync_single_account(account_id, force_refresh, &c)
            .await
    }

    async fn sync_single_account(
        &self,
        account_id: &AccountId,
        force_refresh: bool,
        cancel: &CancellationToken,
    ) -> Result<(), CoreError> {
        // Deduplicate concurrent sync requests for the same account
        {
            let Ok(mut inflight) = self.in_flight_accounts.lock() else {
                return Ok(());
            };
            if !inflight.insert(account_id.clone()) {
                debug!(account = %account_id, "skipping overlapping sync for account");
                return Ok(());
            }
        }
        let _guard = InFlightGuard {
            set: &self.in_flight_accounts,
            id: account_id.clone(),
        };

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
                self.commit_account_error(account, captured_gen, sync_start_mutation_seq, &err);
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
                    let _ = self
                        .storage
                        .run(move |s| s.upsert_sync_checkpoint(&aid, &fp, &updated_cp))
                        .await;
                }
                self.commit_account_error(account, captured_gen, sync_start_mutation_seq, &err);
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
                let restored = if self.state.account_has_error(&account.id) {
                    let aid = account.id.clone();
                    self.storage
                        .run(move |s| s.load_account_notifications(&aid))
                        .await
                        .ok()
                } else {
                    None
                };
                self.state
                    .commit_account_not_modified(captured_gen, &account.id, now, restored);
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
                let _ = self
                    .storage
                    .run(move |s| s.upsert_sync_checkpoint(&aid, &fp, &new_cp))
                    .await;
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

                // Enrichment pass with SQLite-backed cache keyed by (notification_id, updated_at)
                if cfg.settings.detailed_notifications
                    && account.capabilities().detailed_enrichment
                    && !notifications.is_empty()
                {
                    let aid = account.id.clone();
                    let cached_map = self
                        .storage
                        .run(move |s| s.load_enrichment_cache(&aid))
                        .await
                        .unwrap_or_default();

                    let mut misses = Vec::new();
                    let mut miss_indices = Vec::new();
                    let mut live_keys = Vec::new();

                    for (idx, n) in notifications.iter_mut().enumerate() {
                        if !matches_base_filters(n, &cfg.filters) {
                            continue;
                        }
                        let ts_key = n.updated_at.to_rfc3339();
                        live_keys.push((n.id.clone(), ts_key.clone()));
                        if let Some(cached_subj) = cached_map.get(&(n.id.clone(), ts_key)) {
                            n.subject = cached_subj.clone();
                        } else {
                            misses.push(n.clone());
                            miss_indices.push(idx);
                        }
                    }

                    if !misses.is_empty()
                        && let Ok(enriched_misses) = adapter
                            .enrich_notifications(&account, &auth, misses, cancel)
                            .await
                    {
                        let mut new_cache_entries = Vec::new();
                        for (orig_idx, enriched) in miss_indices.into_iter().zip(enriched_misses) {
                            if enriched.subject.enriched {
                                new_cache_entries.push((
                                    enriched.id.clone(),
                                    enriched.updated_at.to_rfc3339(),
                                    enriched.subject.clone(),
                                ));
                                notifications[orig_idx].subject = enriched.subject;
                            }
                        }
                        let aid = account.id.clone();
                        let _ = self
                            .storage
                            .run(move |s| {
                                s.put_enrichment_entries(&aid, &new_cache_entries, &live_keys)
                            })
                            .await;
                    }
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
                    let new_cp = SyncCheckpoint {
                        etag,
                        last_modified,
                        server_poll_interval_secs: poll_interval_secs,
                        rate_limit_reset_at,
                        last_synced_at: Some(now),
                    };
                    let fp = fingerprint;
                    let _ = self
                        .storage
                        .run(move |s| {
                            s.replace_account_notifications(&aid, &final_list)?;
                            s.upsert_sync_checkpoint(&aid, &fp, &new_cp)
                        })
                        .await;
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

    fn commit_account_error(
        &self,
        account: Account,
        captured_gen: u64,
        sync_start_mutation_seq: u64,
        err: &CoreError,
    ) {
        let transport_failure = err.kind == ErrorKind::Network && !err.is_page_error;
        let bucket = AccountNotifications {
            account_id: account.id,
            forge: account.forge,
            hostname: account.hostname,
            account_login: account.user.login,
            notifications: Vec::new(),
            error: Some(err.to_info()),
            sso_required: err.sso_required,
            transport_failure,
            synced_at: Some(self.clock.now()),
        };
        let _ = self
            .state
            .commit_account_sync(captured_gen, sync_start_mutation_seq, bucket);
    }

    fn record_poll_interval(&self, account_id: &AccountId, secs: Option<u64>) {
        if let Some(s) = secs
            && s > 0
            && let Ok(mut p) = self.power.lock()
        {
            p.server_poll_intervals.insert(account_id.clone(), s);
        }
    }

    fn evaluate_recovery_state(&self, buckets: &[AccountNotifications]) -> bool {
        let now = self.clock.now();
        let Ok(mut p) = self.power.lock() else {
            return false;
        };
        let Some(since) = p.recovering_since else {
            return false;
        };
        let elapsed = (now - since).to_std().unwrap_or(RECOVERY_WINDOW);
        if elapsed >= RECOVERY_WINDOW || !all_accounts_lost_connection(buckets) {
            p.recovering_since = None;
            false
        } else {
            true
        }
    }

    fn effective_poll_interval(&self) -> Duration {
        let user_ms = self.state.config().settings.fetch_interval_ms;
        let now = self.clock.now();
        if let Ok(p) = self.power.lock() {
            if let Some(since) = p.recovering_since {
                let elapsed = (now - since).to_std().unwrap_or(RECOVERY_WINDOW);
                let snap = self.state.snapshot();
                if elapsed + RECOVERY_POLL_INTERVAL < RECOVERY_WINDOW
                    && all_accounts_lost_connection(&snap.account_notifications)
                {
                    return RECOVERY_POLL_INTERVAL;
                }
            }
            let max_server_ms = p
                .server_poll_intervals
                .values()
                .copied()
                .max()
                .unwrap_or(0)
                .saturating_mul(1000);
            return Duration::from_millis(user_ms.max(max_server_ms));
        }
        Duration::from_millis(user_ms)
    }

    async fn run_sync_scheduler(self: Arc<Self>) {
        // Trigger initial sync immediately upon start if accounts exist
        if !self.state.accounts().is_empty() && self.network.is_online() {
            let _ = self.sync_all(false, None).await;
        }

        loop {
            if self.root_cancel.is_cancelled() {
                break;
            }
            let snap = self.state.snapshot();
            if snap.is_paused || !snap.is_online {
                tokio::select! {
                    () = self.root_cancel.cancelled() => break,
                    () = self.scheduler_notify.notified() => {}
                }
                continue;
            }

            let wait = self.effective_poll_interval();
            tokio::select! {
                () = self.root_cancel.cancelled() => break,
                () = self.scheduler_notify.notified() => {
                    // Wake, reconnect, account added, or config changed
                }
                () = tokio::time::sleep(wait) => {}
            }

            if self.root_cancel.is_cancelled() {
                break;
            }
            let cur = self.state.snapshot();
            if !cur.is_paused && cur.is_online && !cur.accounts.is_empty() {
                let _ = self.sync_all(false, None).await;
            }
        }
    }

    async fn run_account_refresh_scheduler(self: Arc<Self>) {
        loop {
            tokio::select! {
                () = self.root_cancel.cancelled() => break,
                () = tokio::time::sleep(ACCOUNT_REFRESH_INTERVAL) => {}
            }
            if self.root_cancel.is_cancelled() {
                break;
            }
            let snap = self.state.snapshot();
            if snap.is_paused || !snap.is_online {
                continue;
            }
            for acct in snap.accounts {
                if self.root_cancel.is_cancelled() {
                    break;
                }
                if let Err(err) = self.refresh_account_metadata(&acct.id, None).await {
                    warn!(account = %acct.id, error = %err, "periodic account refresh failed");
                }
            }
        }
    }

    async fn watch_network_changes(self: Arc<Self>) {
        let mut rx = self.network.subscribe();
        loop {
            tokio::select! {
                () = self.root_cancel.cancelled() => break,
                changed = rx.changed() => {
                    if changed.is_err() {
                        break;
                    }
                    let online = *rx.borrow();
                    self.state.set_flags(Some(online), None, None, Some(online));
                    if online {
                        if let Ok(mut p) = self.power.lock() {
                            p.recovering_since = Some(self.clock.now());
                        }
                        self.scheduler_notify.notify_waiters();
                    }
                }
            }
        }
    }

    // ---- Queries & Facets ----

    /// Query notifications applying portable filters, local account filters, search, sorting,
    /// and pagination.
    pub fn query_notifications(&self, query: &NotificationQuery) -> Vec<Notification> {
        let snap = self.state.snapshot();
        let detailed = self.state.config().settings.detailed_notifications;

        let all: Vec<Notification> = snap
            .account_notifications
            .into_iter()
            .flat_map(|b| b.notifications)
            .collect();

        let mut filtered =
            filter_notifications(&all, &query.filters, detailed, query.apply_account_filter);
        sort_notifications(&mut filtered, query.sort_order);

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

    /// Query notifications grouped by repository preserving first-seen order.
    pub fn query_grouped_notifications(&self, query: &NotificationQuery) -> Vec<RepositoryGroup> {
        let items = self.query_notifications(query);
        group_by_repository(&items)
    }

    /// Compute mutually exclusive filter facet counts across all cached notifications.
    pub fn facet_counts(&self) -> FilterFacetCounts {
        let snap = self.state.snapshot();
        let all: Vec<Notification> = snap
            .account_notifications
            .into_iter()
            .flat_map(|b| b.notifications)
            .collect();
        compute_facet_counts(&all)
    }

    // ---- Notification Actions ----

    /// Mark one or more notifications for an account as read with per-item partial settlement.
    pub async fn mark_as_read(
        &self,
        account_id: &AccountId,
        notification_ids: &[String],
        cancel: Option<&CancellationToken>,
    ) -> Result<BulkActionReport, CoreError> {
        self.ensure_not_shut_down()?;
        if notification_ids.is_empty() {
            return Ok(BulkActionReport {
                succeeded_ids: Vec::new(),
                failed: Vec::new(),
            });
        }
        let account = self
            .state
            .find_account(account_id)
            .ok_or_else(|| CoreError::not_found(format!("account '{account_id}' not found")))?;
        let auth = self.resolve_account_auth(&account).await?;
        let adapter = self.registry.get(account.forge)?;
        let c = self.child_cancel(cancel);

        let outcomes = adapter
            .mark_as_read(&account, &auth, notification_ids, &c)
            .await;
        self.reconcile_action_outcomes(account_id, NotificationActionKind::MarkAsRead, outcomes)
            .await
    }

    /// Mark one or more notifications as done (falls back to read when forge lacks `mark_as_done`).
    pub async fn mark_as_done(
        &self,
        account_id: &AccountId,
        notification_ids: &[String],
        cancel: Option<&CancellationToken>,
    ) -> Result<BulkActionReport, CoreError> {
        self.ensure_not_shut_down()?;
        if notification_ids.is_empty() {
            return Ok(BulkActionReport {
                succeeded_ids: Vec::new(),
                failed: Vec::new(),
            });
        }
        let account = self
            .state
            .find_account(account_id)
            .ok_or_else(|| CoreError::not_found(format!("account '{account_id}' not found")))?;
        let auth = self.resolve_account_auth(&account).await?;
        let adapter = self.registry.get(account.forge)?;
        let c = self.child_cancel(cancel);

        let outcomes = adapter
            .mark_as_done(&account, &auth, notification_ids, &c)
            .await;
        self.reconcile_action_outcomes(account_id, NotificationActionKind::MarkAsDone, outcomes)
            .await
    }

    /// Unsubscribe from a thread, chaining mark-as-done or mark-as-read per configuration.
    pub async fn unsubscribe(
        &self,
        account_id: &AccountId,
        notification_id: &str,
        cancel: Option<&CancellationToken>,
    ) -> Result<(), CoreError> {
        self.ensure_not_shut_down()?;
        let account = self
            .state
            .find_account(account_id)
            .ok_or_else(|| CoreError::not_found(format!("account '{account_id}' not found")))?;
        if !account.capabilities().unsubscribe_thread {
            return Err(CoreError::unsupported(format!(
                "{} does not support thread unsubscribe",
                account.forge.display_name()
            )));
        }
        let auth = self.resolve_account_auth(&account).await?;
        let adapter = self.registry.get(account.forge)?;
        let c = self.child_cancel(cancel);

        if let Err(err) = adapter
            .unsubscribe(&account, &auth, notification_id, &c)
            .await
        {
            self.state.record_action_failure(
                account_id,
                notification_id,
                NotificationActionKind::Unsubscribe,
                err.to_info(),
            );
            return Err(err);
        }

        let ids = vec![notification_id.to_string()];
        let report = if self.state.config().settings.mark_as_done_on_unsubscribe {
            self.mark_as_done(account_id, &ids, cancel).await?
        } else {
            self.mark_as_read(account_id, &ids, cancel).await?
        };
        if let Some((_, fail)) = report.failed.into_iter().next() {
            return Err(CoreError::new(fail.kind, fail.message));
        }
        Ok(())
    }

    /// Mark all unread notifications in a specific repository for an account as read or done.
    pub async fn mark_repository(
        &self,
        account_id: &AccountId,
        repository_full_name: &str,
        as_done: bool,
        cancel: Option<&CancellationToken>,
    ) -> Result<BulkActionReport, CoreError> {
        let snap = self.state.snapshot();
        let ids: Vec<String> = snap
            .account_notifications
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
            .collect();
        if as_done {
            self.mark_as_done(account_id, &ids, cancel).await
        } else {
            self.mark_as_read(account_id, &ids, cancel).await
        }
    }

    /// Mark all unread notifications across all accounts as read (or done where supported).
    pub async fn mark_all(
        &self,
        as_done: bool,
        cancel: Option<&CancellationToken>,
    ) -> Result<BulkActionReport, CoreError> {
        let snap = self.state.snapshot();
        let mut combined = BulkActionReport {
            succeeded_ids: Vec::new(),
            failed: Vec::new(),
        };
        for bucket in snap.account_notifications {
            let ids: Vec<String> = bucket
                .notifications
                .iter()
                .filter(|n| n.unread)
                .map(|n| n.id.clone())
                .collect();
            if ids.is_empty() {
                continue;
            }
            let rep = if as_done {
                self.mark_as_done(&bucket.account_id, &ids, cancel).await?
            } else {
                self.mark_as_read(&bucket.account_id, &ids, cancel).await?
            };
            combined.succeeded_ids.extend(rep.succeeded_ids);
            combined.failed.extend(rep.failed);
        }
        Ok(combined)
    }

    async fn reconcile_action_outcomes(
        &self,
        account_id: &AccountId,
        kind: NotificationActionKind,
        outcomes: Vec<ActionOutcome>,
    ) -> Result<BulkActionReport, CoreError> {
        let mut succeeded_ids = Vec::new();
        let mut failed = Vec::new();

        for o in outcomes {
            match o.result {
                Ok(()) => succeeded_ids.push(o.notification_id),
                Err(err) => {
                    let info = err.to_info();
                    self.state.record_action_failure(
                        account_id,
                        &o.notification_id,
                        kind,
                        info.clone(),
                    );
                    failed.push((o.notification_id, info));
                }
            }
        }

        if !succeeded_ids.is_empty() {
            let remaining = self
                .state
                .apply_action_succeeded(account_id, &succeeded_ids);
            let aid = account_id.clone();
            self.storage
                .run(move |s| s.replace_account_notifications(&aid, &remaining))
                .await?;
        }

        Ok(BulkActionReport {
            succeeded_ids,
            failed,
        })
    }

    // ---- URL Resolution & Open ----

    /// Resolve a notification's web URL (`Open` includes GitHub referrer ID; `Copy` strips it).
    pub async fn resolve_notification_url(
        &self,
        account_id: &AccountId,
        notification_id: &str,
        intent: UrlResolveIntent,
        cancel: Option<&CancellationToken>,
    ) -> Result<Url, CoreError> {
        self.ensure_not_shut_down()?;
        let account = self
            .state
            .find_account(account_id)
            .ok_or_else(|| CoreError::not_found(format!("account '{account_id}' not found")))?;
        let notif = self
            .state
            .find_notification(account_id, notification_id)
            .ok_or_else(|| {
                CoreError::not_found(format!("notification '{notification_id}' not found"))
            })?;
        let auth = self.resolve_account_auth(&account).await?;
        let adapter = self.registry.get(account.forge)?;
        let c = self.child_cancel(cancel);
        adapter
            .resolve_notification_url(&account, &auth, &notif, intent, &c)
            .await
    }

    /// Open a notification in the system browser and mark it read/done per settings.
    pub async fn open_notification(
        &self,
        account_id: &AccountId,
        notification_id: &str,
        cancel: Option<&CancellationToken>,
    ) -> Result<Url, CoreError> {
        let url = self
            .resolve_notification_url(account_id, notification_id, UrlResolveIntent::Open, cancel)
            .await?;
        let pref = self.state.config().platform.open_links;
        self.url_opener.open_url(&url, pref)?;

        let ids = vec![notification_id.to_string()];
        if self.state.config().settings.mark_as_done_on_open {
            let _ = self.mark_as_done(account_id, &ids, cancel).await;
        } else {
            let _ = self.mark_as_read(account_id, &ids, cancel).await;
        }
        Ok(url)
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

    pub fn update_config(&self, config: ForgeCueConfig) -> Result<ForgeCueConfig, CoreError> {
        let status = self.config_service.save(&config)?;
        self.state.set_config(config.clone(), status);
        self.scheduler_notify.notify_waiters();
        Ok(config)
    }

    pub fn reload_config(&self) -> (ForgeCueConfig, forgecue_models::ConfigStatus) {
        let (cfg, status) = self.config_service.load();
        if status.valid {
            self.state.set_config(cfg.clone(), status.clone());
            self.scheduler_notify.notify_waiters();
        }
        (cfg, status)
    }

    pub fn local_account_filters(&self) -> Vec<AccountId> {
        self.state.local_account_filters()
    }

    pub async fn set_local_account_filters(&self, ids: Vec<AccountId>) -> Result<(), CoreError> {
        self.state.set_local_account_filters(ids.clone());
        self.storage
            .run(move |s| s.save_local_account_filters(&ids))
            .await
    }

    pub fn import_gitify_config(
        &self,
        gitify_config_path: &Path,
    ) -> Result<(ForgeCueConfig, Vec<String>), CoreError> {
        let (cfg, status, warnings) = self.config_service.import_gitify_file(gitify_config_path)?;
        self.state.set_config(cfg.clone(), status);
        self.scheduler_notify.notify_waiters();
        Ok((cfg, warnings))
    }

    /// Level 1 Reset: resets preferences to defaults while keeping language, filters, and accounts.
    pub fn reset_settings(&self) -> Result<ForgeCueConfig, CoreError> {
        let mut cfg = self.state.config();
        cfg.reset_settings_preserving_language_and_filters();
        self.update_config(cfg)
    }

    /// Level 2 Reset: resets `config.json` (settings, language, portable filters); keeps accounts.
    pub fn reset_config_file(&self) -> Result<ForgeCueConfig, CoreError> {
        let (cfg, status) = self.config_service.reset_file()?;
        self.state.set_config(cfg.clone(), status);
        self.scheduler_notify.notify_waiters();
        Ok(cfg)
    }

    /// Level 3 Full Reset: signs out all accounts, deletes secrets, wipes SQLite, resets writable config.
    pub async fn full_reset(&self) -> Result<(), CoreError> {
        let accounts = self.state.accounts();
        for acct in accounts {
            if let Some(key) = acct.credential_key() {
                let _ = self.credentials.delete_secret(&key).await;
            }
        }
        self.state.clear_all();
        self.storage.run(Storage::clear_all_data).await?;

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
