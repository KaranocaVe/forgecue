//! # ForgeCue Rust SDK
//!
//! **Shared Core, Native Frontends** — a cross-platform, headless, embeddable Git forge
//! notification engine supporting GitHub (Cloud, Data Residency, GHES), GitLab (Cloud &
//! Self-Managed), Gitea/Forgejo/Codeberg, and Bitbucket Cloud.
//!
//! ## Quick Start
//!
//! ```rust
//! # async fn demo() -> Result<(), forgecue::ForgeCueError> {
//! use forgecue::{Engine, EngineConfig};
//!
//! let engine = Engine::builder()
//!     .config(EngineConfig::ephemeral())
//!     .build()?;
//!
//! engine.start().await?;
//!
//! let snapshot = engine.snapshot();
//! assert_eq!(snapshot.total_count, 0);
//!
//! let notifications = engine.notifications().list();
//! assert!(notifications.is_empty());
//!
//! engine.shutdown().await?;
//! # Ok(())
//! # }
//! ```
//!
//! ## Stability & Versioning Policy
//!
//! - **SemVer (`0.x`):** ForgeCue is currently in `0.x` pre-1.0 development. Minor bumps may
//!   contain documented breaking changes; patch bumps remain backwards compatible.
//! - **Public surface:** Only types re-exported from this `forgecue` crate are part of the
//!   supported SDK contract. Internal workspace crates (`forgecue-core`, `forgecue-adapters`,
//!   `forgecue-platform`) are implementation details and must not be depended upon directly.
//! - **Experimental APIs:** Custom `ForgeAdapter` registration via [`EngineBuilder::with_adapter`]
//!   is marked experimental during `0.x`.
//!
//! ## Runtime, Thread Safety & Cancellation Contracts
//!
//! - **Async runtime:** Methods returning futures expect an active Tokio runtime (`rt-multi-thread`
//!   or `current_thread`). Multiple independent [`Engine`] instances may coexist safely in one process.
//! - **Thread safety:** [`Engine`] is `Clone + Send + Sync`. State snapshots never hold locks
//!   across `.await` points.
//! - **Cancellation:** Long-running network operations accept `Option<&CancellationToken>`.
//!   Cancelling a token (or calling [`Engine::shutdown`]) aborts in-flight HTTP requests and
//!   returns [`ErrorKind::Cancelled`] or [`ErrorKind::NotRunning`].
//! - **Error semantics:** Every fallible API returns [`ForgeCueError`] carrying a structured
//!   [`ErrorKind`] and sanitized diagnostic message (secrets and auth headers are never included).
//! - **Event ordering:** Every state change increments a monotonic `revision: u64` and publishes
//!   its [`StateEvent`] before releasing the state write lock, guaranteeing strict revision order.
//!   Calling [`EventsApi::subscribe_with_snapshot`] subscribes before capturing the snapshot so no
//!   events are lost; lagging consumers receive [`EventStreamItem::ResyncRequired`].

#![warn(missing_docs)]

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use forgecue_adapters::{
    AdapterRegistry, DeviceFlowSession, DiscoveredGhCliAccount, ForgeHttpClient, GitHubScopePreset,
    RetryPolicy, default_registry, list_gh_cli_accounts,
};
use forgecue_core::{
    BulkActionReport, ConfigCheckReport, CoreEngine, CoreEngineOptions,
    DEFAULT_EVENT_CHANNEL_CAPACITY,
};
use secrecy::SecretString;
use tokio::sync::watch;
use url::Url;

pub use forgecue_adapters::{
    AccountWebUrls, ActionOutcome, AuthVerifyRequest, AuthenticatedAccountInfo, ForgeAdapter,
    ListNotificationsOptions, ListNotificationsOutcome, ResolvedAuth, UrlResolveIntent,
};
pub use forgecue_core::{
    BulkActionReport as ActionReport, ConfigCheckReport as ConfigCheck, EventSubscription,
};
pub use forgecue_models::{
    AccentColor, Account, AccountDeliveryPolicy, AccountId, AccountNotifications, ActionFailure,
    AuthMethod, AuthenticatedUser, AutomaticUpdates, CONFIG_SCHEMA_VERSION, CheckStatus,
    CheckSummary, ConfigStatus, ContainerKind, ContainerSummary, CoreError as ForgeCueError,
    CredentialRequirement, CrossPlatformSettings, DEFAULT_FETCH_INTERVAL_MS, DOMAIN_SCHEMA_VERSION,
    DesignLanguage, DoneSemantics, EngineStateSnapshot, ErrorInfo, ErrorKind, EventStreamItem,
    FETCH_INTERVAL_STEP_MS, FilterFacetCounts, FilterSet, ForgeCapabilities, ForgeCueConfig,
    ForgeKind, GitHubCliIdentity, GitHubGraphQlCapabilities, GroupBy, InboxCategory, InboxStatus,
    IssueField, IssueStatus, IssueStatusKind, IssueType, Label, Language, LinkedIssue,
    MAX_CONFIG_FILE_BYTES, MAX_FETCH_INTERVAL_MS, MIN_FETCH_INTERVAL_MS, Milestone, Notification,
    NotificationActionKind, NotificationGroup, NotificationQuery, NotificationReason,
    NotificationUser, OAuthScopeStatus, OpenPreference, ParentIssue, PlatformKind,
    PlatformSettings, PortableFilters, ProviderDescriptor, PullRequestReviewer, ReactionContent,
    ReactionGroup, ReadStateOwnership, Repository, RepositoryGroup, RepositoryOwner,
    ReviewDecision, ReviewRequestFilter, ReviewRequestType, ReviewState, SearchQualifier,
    SearchToken, SortOrder, SourceCategory, StateEvent, StateFilter, SubIssueProgress, Subject,
    SubjectState, SubjectType, SyncProgress, Theme, TrayIconAppearance, UiPreferences, Urgency,
    UserType, UserTypeFilter,
};
pub use forgecue_platform::{
    AppPaths as EnginePaths, AtomicNetworkMonitor, Clock, CredentialStore,
    CredentialStore as SecureCredentialStore, InMemoryCredentialStore,
    InMemoryCredentialStore as MemoryCredentialStore, MockClock, NetworkMonitor, OsCredentialStore,
    OsCredentialStore as NativeCredentialStore, RecordingUrlOpener, SystemClock, SystemUrlOpener,
    UrlOpener,
};
pub use secrecy::SecretString as SecretToken;
pub use tokio_util::sync::CancellationToken;

/// High-level startup configuration for constructing an [`Engine`].
#[derive(Debug, Clone)]
pub struct EngineConfig {
    /// Custom directory for `config.json` and `forgecue.sqlite` (`None` uses OS standard paths).
    pub storage_dir: Option<PathBuf>,
    /// Explicit override for `config.json` file path.
    pub config_path: Option<PathBuf>,
    /// Explicit override for `forgecue.sqlite` file path.
    pub database_path: Option<PathBuf>,
    /// Keep SQLite purely in memory (useful for ephemeral runs & automated tests).
    pub in_memory_storage: bool,
    /// Use an ephemeral in-memory credential store instead of the OS Keychain / Secret Service.
    pub in_memory_credentials: bool,
    /// Bounded capacity of reliable state-change broadcast queue.
    pub event_channel_capacity: usize,
    /// Spawn periodic background sync & account refresh timers upon [`Engine::start`].
    pub enable_background_scheduler: bool,
}

impl Default for EngineConfig {
    fn default() -> Self {
        Self {
            storage_dir: None,
            config_path: None,
            database_path: None,
            in_memory_storage: false,
            in_memory_credentials: false,
            event_channel_capacity: DEFAULT_EVENT_CHANNEL_CAPACITY,
            enable_background_scheduler: true,
        }
    }
}

impl EngineConfig {
    /// Ephemeral configuration (in-memory SQLite + in-memory config + in-memory credentials +
    /// no background timers). Completely isolated from disk; ideal for embedded tests and scripts.
    #[must_use]
    pub fn ephemeral() -> Self {
        Self {
            storage_dir: None,
            config_path: None,
            database_path: None,
            in_memory_storage: true,
            in_memory_credentials: true,
            event_channel_capacity: DEFAULT_EVENT_CHANNEL_CAPACITY,
            enable_background_scheduler: false,
        }
    }

    fn uses_in_memory_config(&self) -> bool {
        self.in_memory_storage && self.storage_dir.is_none() && self.config_path.is_none()
    }

    /// Resolve final [`EnginePaths`] from this config.
    pub fn resolve_paths(&self) -> Result<EnginePaths, ForgeCueError> {
        let mut paths = if let Some(dir) = &self.storage_dir {
            EnginePaths::in_directory(dir)
        } else if self.in_memory_storage {
            EnginePaths::in_directory(std::env::temp_dir().join("forgecue-ephemeral"))
        } else {
            EnginePaths::resolve()?
        };
        if let Some(cfg) = &self.config_path {
            paths.config_file.clone_from(cfg);
            paths.config_path_overridden = true;
        }
        if let Some(db) = &self.database_path {
            paths.database_file.clone_from(db);
        }
        Ok(paths)
    }
}

/// Fluent builder for creating a configured [`Engine`].
pub struct EngineBuilder {
    config: EngineConfig,
    credential_store: Option<Arc<dyn CredentialStore>>,
    custom_adapters: Vec<Arc<dyn ForgeAdapter>>,
    clock: Option<Arc<dyn Clock>>,
    url_opener: Option<Arc<dyn UrlOpener>>,
    network_monitor: Option<Arc<dyn NetworkMonitor>>,
}

impl Default for EngineBuilder {
    fn default() -> Self {
        Self::new()
    }
}

impl EngineBuilder {
    /// Construct a new builder initialized with [`EngineConfig::default()`].
    #[must_use]
    pub fn new() -> Self {
        Self {
            config: EngineConfig::default(),
            credential_store: None,
            custom_adapters: Vec::new(),
            clock: None,
            url_opener: None,
            network_monitor: None,
        }
    }

    /// Supply an [`EngineConfig`].
    #[must_use]
    pub fn config(mut self, config: EngineConfig) -> Self {
        self.config = config;
        self
    }

    /// Provide a custom [`CredentialStore`] (recommended for headless environments without an OS keyring).
    #[must_use]
    pub fn credential_store(mut self, store: Arc<dyn CredentialStore>) -> Self {
        self.credential_store = Some(store);
        self
    }

    /// Register or override a [`ForgeAdapter`] implementation (experimental during `0.x`).
    #[must_use]
    pub fn with_adapter(mut self, adapter: Arc<dyn ForgeAdapter>) -> Self {
        self.custom_adapters.push(adapter);
        self
    }

    /// Provide a custom [`Clock`] implementation (useful for deterministic scheduling tests).
    #[must_use]
    pub fn clock(mut self, clock: Arc<dyn Clock>) -> Self {
        self.clock = Some(clock);
        self
    }

    /// Provide a custom [`UrlOpener`] implementation.
    #[must_use]
    pub fn url_opener(mut self, opener: Arc<dyn UrlOpener>) -> Self {
        self.url_opener = Some(opener);
        self
    }

    /// Provide a custom [`NetworkMonitor`] implementation.
    #[must_use]
    pub fn network_monitor(mut self, monitor: Arc<dyn NetworkMonitor>) -> Self {
        self.network_monitor = Some(monitor);
        self
    }

    /// Build the [`Engine`] (does not start background timers until [`Engine::start`] is called).
    pub fn build(self) -> Result<Engine, ForgeCueError> {
        let in_memory_config = self.config.uses_in_memory_config();
        let paths = self.config.resolve_paths()?;
        let http = ForgeHttpClient::new(RetryPolicy::default())?;
        let mut registry: AdapterRegistry = default_registry(http.clone());
        for adapter in self.custom_adapters {
            registry.register(adapter);
        }

        let credential_store: Arc<dyn CredentialStore> = if let Some(s) = self.credential_store {
            s
        } else if self.config.in_memory_credentials {
            Arc::new(InMemoryCredentialStore::new())
        } else {
            Arc::new(OsCredentialStore::default())
        };

        let mut opts = CoreEngineOptions::with_paths(paths);
        opts.in_memory_storage = self.config.in_memory_storage;
        opts.in_memory_config = in_memory_config;
        opts.credential_store = Some(credential_store);
        opts.registry = Some(registry);
        opts.http_client = Some(http);
        opts.clock = Some(self.clock.unwrap_or_else(|| Arc::new(SystemClock)));
        opts.url_opener = Some(self.url_opener.unwrap_or_else(|| Arc::new(SystemUrlOpener)));
        opts.network_monitor = Some(
            self.network_monitor
                .unwrap_or_else(|| Arc::new(AtomicNetworkMonitor::default())),
        );
        opts.event_channel_capacity = self.config.event_channel_capacity;
        opts.enable_background_scheduler = self.config.enable_background_scheduler;

        let inner = CoreEngine::build(opts)?;
        Ok(Engine { inner })
    }
}

/// Primary public handle to the ForgeCue notification engine.
///
/// Cheaply cloneable (`Arc`-backed), `Send + Sync`, and safe to embed across async tasks
/// or native FFI layers.
#[derive(Clone, Debug)]
pub struct Engine {
    inner: Arc<CoreEngine>,
}

impl Engine {
    /// Create a new [`EngineBuilder`].
    #[must_use]
    pub fn builder() -> EngineBuilder {
        EngineBuilder::new()
    }

    /// Start background synchronization and emit [`StateEvent::EngineStarted`].
    pub async fn start(&self) -> Result<(), ForgeCueError> {
        self.inner.start().await
    }

    /// Synchronously signal shutdown and cancel in-flight requests without awaiting task joins.
    /// Useful from `Drop` hooks or FFI teardown paths; call [`Engine::shutdown`] when an async
    /// context is available to await full task completion.
    pub fn request_shutdown(&self) {
        self.inner.request_shutdown();
    }

    /// Gracefully stop all background tasks, cancel in-flight requests, and release resources.
    pub async fn shutdown(&self) -> Result<(), ForgeCueError> {
        self.inner.shutdown().await
    }

    /// Returns `true` if the engine is currently running and has not been shut down.
    #[must_use]
    pub fn is_running(&self) -> bool {
        self.inner.is_running()
    }

    /// Capture an immutable, point-in-time [`EngineStateSnapshot`].
    #[must_use]
    pub fn snapshot(&self) -> EngineStateSnapshot {
        self.inner.snapshot()
    }

    /// Notify the engine that the host OS entered sleep or screen lock (pauses polling).
    pub fn notify_system_sleep(&self) {
        self.inner.notify_system_sleep();
    }

    /// Notify the engine that the host OS woke from sleep or unlocked (triggers recovery sync).
    pub fn notify_system_wake(&self) {
        self.inner.notify_system_wake();
    }

    /// Notify the engine of OS network connectivity changes.
    pub fn notify_network_change(&self, online: bool) {
        self.inner.notify_network_change(online);
    }

    /// Notify the engine that the frontend inbox became visible/focused (throttled cache refresh).
    pub async fn notify_window_focused(&self) -> Result<bool, ForgeCueError> {
        self.inner.notify_window_focused().await
    }

    /// Access account enrollment, authentication, and management operations.
    #[must_use]
    pub fn accounts(&self) -> AccountsApi<'_> {
        AccountsApi { inner: &self.inner }
    }

    /// Access notification listing, querying, syncing, URL resolution, and mutations.
    #[must_use]
    pub fn notifications(&self) -> NotificationsApi<'_> {
        NotificationsApi { inner: &self.inner }
    }

    /// Access versioned configuration, schema validation, Gitify import, and resets.
    #[must_use]
    pub fn config(&self) -> ConfigApi<'_> {
        ConfigApi { inner: &self.inner }
    }

    /// Access reliable state event subscriptions and coalescing sync progress streams.
    #[must_use]
    pub fn events(&self) -> EventsApi<'_> {
        EventsApi { inner: &self.inner }
    }

    /// Access per-account forge capabilities and web shortcut URLs.
    #[must_use]
    pub fn capabilities(&self) -> CapabilitiesApi<'_> {
        CapabilitiesApi { inner: &self.inner }
    }
}

/// Account management & authentication API.
pub struct AccountsApi<'a> {
    inner: &'a Arc<CoreEngine>,
}

impl AccountsApi<'_> {
    /// List all enrolled accounts in display order (index 0 = primary).
    #[must_use]
    pub fn list(&self) -> Vec<Account> {
        self.inner.list_accounts()
    }

    /// Look up a single account by [`AccountId`].
    #[must_use]
    pub fn get(&self, account_id: &AccountId) -> Option<Account> {
        self.inner.get_account(account_id)
    }

    /// Enroll or re-authenticate an account using a token, Basic Auth, or empty token for public sources.
    pub async fn add_personal_access_token(
        &self,
        forge: ForgeKind,
        hostname: &str,
        token: SecretString,
        username: Option<String>,
        cancel: Option<&CancellationToken>,
    ) -> Result<Account, ForgeCueError> {
        self.inner
            .add_account_pat(forge, hostname, token, username, cancel)
            .await
    }

    /// Enroll a public (unauthenticated) source such as an Atom/RSS feed or public ntfy topic.
    pub async fn add_public(
        &self,
        forge: ForgeKind,
        hostname: &str,
        cancel: Option<&CancellationToken>,
    ) -> Result<Account, ForgeCueError> {
        self.inner.add_account_public(forge, hostname, cancel).await
    }

    /// Begin GitHub OAuth Device Flow using a caller-configured OAuth App Client ID.
    pub async fn start_github_device_flow(
        &self,
        hostname: &str,
        client_id: &str,
        preset: GitHubScopePreset,
        cancel: Option<&CancellationToken>,
    ) -> Result<DeviceFlowSession, ForgeCueError> {
        self.inner
            .start_github_device_flow(hostname, client_id, preset, cancel)
            .await
    }

    /// Poll a GitHub OAuth Device Flow session once.
    ///
    /// Returns `Ok(Ok(account))` once authorized, or `Ok(Err(next_poll_delay))` while pending.
    pub async fn poll_github_device_flow(
        &self,
        session: &mut DeviceFlowSession,
        is_custom_app: bool,
        cancel: Option<&CancellationToken>,
    ) -> Result<Result<Account, Duration>, ForgeCueError> {
        self.inner
            .poll_github_device_flow(session, is_custom_app, cancel)
            .await
    }

    /// Discover authenticated accounts from a local GitHub CLI (`gh`) installation.
    pub async fn discover_github_cli_accounts(
        &self,
        hostname: &str,
        cancel: Option<&CancellationToken>,
    ) -> Result<Vec<DiscoveredGhCliAccount>, ForgeCueError> {
        let token = cancel.cloned().unwrap_or_default();
        list_gh_cli_accounts(hostname, &token).await
    }

    /// Enroll an account authenticated dynamically via GitHub CLI (`gh`).
    pub async fn add_github_cli(
        &self,
        hostname: &str,
        identity: Option<GitHubCliIdentity>,
        cancel: Option<&CancellationToken>,
    ) -> Result<Account, ForgeCueError> {
        self.inner
            .add_account_github_cli(hostname, identity, cancel)
            .await
    }

    /// Remove an enrolled account, wiping its stored credential and cached notifications.
    pub async fn remove(&self, account_id: &AccountId) -> Result<bool, ForgeCueError> {
        self.inner.remove_account(account_id).await
    }

    /// Promote an account to primary (position 0).
    pub async fn set_primary(&self, account_id: &AccountId) -> Result<(), ForgeCueError> {
        self.inner.set_primary_account(account_id).await
    }

    /// Update per-account badge inclusion & OS alert delivery policy (`None` restores defaults).
    pub async fn set_delivery_policy(
        &self,
        account_id: &AccountId,
        policy: Option<AccountDeliveryPolicy>,
    ) -> Result<Account, ForgeCueError> {
        self.inner
            .set_account_delivery_policy(account_id, policy)
            .await
    }

    /// Refresh user profile, server version, and granted OAuth scopes for an account.
    pub async fn refresh_metadata(
        &self,
        account_id: &AccountId,
        cancel: Option<&CancellationToken>,
    ) -> Result<Account, ForgeCueError> {
        self.inner
            .refresh_account_metadata(account_id, cancel)
            .await
    }
}

/// Notification querying, syncing, and mutation API.
pub struct NotificationsApi<'a> {
    inner: &'a Arc<CoreEngine>,
}

impl NotificationsApi<'_> {
    /// List all cached notifications matching active portable configuration filters.
    #[must_use]
    pub fn list(&self) -> Vec<Notification> {
        let cfg = self.inner.config();
        let query = NotificationQuery {
            filters: FilterSet {
                portable: cfg.filters,
                accounts: self.inner.local_account_filters(),
                ..FilterSet::default()
            },
            group_by: cfg.ui.group_by,
            sort_order: SortOrder::Stabilized,
            apply_account_filter: true,
            deduplicate_by_url: false,
            limit: None,
            offset: 0,
        };
        self.inner.query_notifications(&query)
    }

    /// Query notifications with custom filters, search query, sorting, and pagination.
    #[must_use]
    pub fn query(&self, query: &NotificationQuery) -> Vec<Notification> {
        self.inner.query_notifications(query)
    }

    /// Query notifications grouped by repository preserving first-seen order.
    #[must_use]
    pub fn query_grouped(&self, query: &NotificationQuery) -> Vec<RepositoryGroup> {
        self.inner.query_grouped_notifications(query)
    }

    /// Query notifications grouped by any [`GroupBy`] mode (Container, Date, Account, SourceCategory, Urgency).
    #[must_use]
    pub fn query_groups(&self, query: &NotificationQuery) -> Vec<NotificationGroup> {
        self.inner.query_groups(query)
    }

    /// Compute account-scoped container summaries for navigation without cross-account collisions.
    #[must_use]
    pub fn container_summaries(&self) -> Vec<ContainerSummary> {
        self.inner.container_summaries()
    }

    /// Compute mutually exclusive filter facet counts for UI filter panels.
    #[must_use]
    pub fn facet_counts(&self) -> FilterFacetCounts {
        self.inner.facet_counts()
    }

    /// Synchronize all accounts (pass `force_refresh = true` to bypass conditional ETag cache).
    pub async fn refresh(
        &self,
        force_refresh: bool,
        cancel: Option<&CancellationToken>,
    ) -> Result<EngineStateSnapshot, ForgeCueError> {
        self.inner.sync_all(force_refresh, cancel).await
    }

    /// Synchronize a single account.
    pub async fn refresh_account(
        &self,
        account_id: &AccountId,
        force_refresh: bool,
        cancel: Option<&CancellationToken>,
    ) -> Result<(), ForgeCueError> {
        self.inner
            .sync_account(account_id, force_refresh, cancel)
            .await
    }

    /// Mark one or more notifications as read.
    pub async fn mark_as_read(
        &self,
        account_id: &AccountId,
        notification_ids: &[String],
        cancel: Option<&CancellationToken>,
    ) -> Result<BulkActionReport, ForgeCueError> {
        self.inner
            .mark_as_read(account_id, notification_ids, cancel)
            .await
    }

    /// Mark one or more notifications as done (non-destructive inbox archive or local dismiss;
    /// explicit delete for destructive relays).
    pub async fn mark_as_done(
        &self,
        account_id: &AccountId,
        notification_ids: &[String],
        cancel: Option<&CancellationToken>,
    ) -> Result<BulkActionReport, ForgeCueError> {
        self.inner
            .mark_as_done(account_id, notification_ids, cancel)
            .await
    }

    /// Explicitly resolve one or more remote issues/alerts on supported providers (e.g., Sentry).
    pub async fn resolve(
        &self,
        account_id: &AccountId,
        notification_ids: &[String],
        cancel: Option<&CancellationToken>,
    ) -> Result<BulkActionReport, ForgeCueError> {
        self.inner
            .resolve_notifications(account_id, notification_ids, cancel)
            .await
    }

    /// Unsubscribe from a thread (chains mark-as-done or mark-as-read per settings).
    pub async fn unsubscribe(
        &self,
        account_id: &AccountId,
        notification_id: &str,
        cancel: Option<&CancellationToken>,
    ) -> Result<(), ForgeCueError> {
        self.inner
            .unsubscribe(account_id, notification_id, cancel)
            .await
    }

    /// Bulk mark all unread notifications in one repository as read or done.
    pub async fn mark_repository(
        &self,
        account_id: &AccountId,
        repository_full_name: &str,
        as_done: bool,
        cancel: Option<&CancellationToken>,
    ) -> Result<BulkActionReport, ForgeCueError> {
        self.inner
            .mark_repository(account_id, repository_full_name, as_done, cancel)
            .await
    }

    /// Bulk mark all unread notifications across all accounts as read or done.
    pub async fn mark_all(
        &self,
        as_done: bool,
        cancel: Option<&CancellationToken>,
    ) -> Result<BulkActionReport, ForgeCueError> {
        self.inner.mark_all(as_done, cancel).await
    }

    /// Resolve a notification's web URL (`Open` includes GitHub referrer ID; `Copy` strips it).
    pub async fn resolve_url(
        &self,
        account_id: &AccountId,
        notification_id: &str,
        intent: UrlResolveIntent,
        cancel: Option<&CancellationToken>,
    ) -> Result<Url, ForgeCueError> {
        self.inner
            .resolve_notification_url(account_id, notification_id, intent, cancel)
            .await
    }

    /// Open a notification in the system browser and mark it read/done per settings.
    pub async fn open(
        &self,
        account_id: &AccountId,
        notification_id: &str,
        cancel: Option<&CancellationToken>,
    ) -> Result<Url, ForgeCueError> {
        self.inner
            .open_notification(account_id, notification_id, cancel)
            .await
    }
}

/// Configuration, schema validation, Gitify import, and reset API.
pub struct ConfigApi<'a> {
    inner: &'a Arc<CoreEngine>,
}

impl ConfigApi<'_> {
    /// Return a clone of the currently active [`ForgeCueConfig`].
    #[must_use]
    pub fn get(&self) -> ForgeCueConfig {
        self.inner.config()
    }

    /// Return the active configuration file path (or `:memory:` for ephemeral engines).
    #[must_use]
    pub fn path(&self) -> &Path {
        self.inner.config_path()
    }

    /// Return the JSON Schema describing [`ForgeCueConfig`].
    #[must_use]
    pub fn schema_json(&self) -> serde_json::Value {
        ForgeCueConfig::json_schema()
    }

    /// Run strict schema & unknown-key validation against the on-disk configuration file.
    #[must_use]
    pub fn check_strict(&self) -> ConfigCheckReport {
        self.inner.config_check_strict()
    }

    /// Normalize, validate, atomically persist, and apply `config`.
    pub fn update(&self, config: &ForgeCueConfig) -> Result<ForgeCueConfig, ForgeCueError> {
        self.inner.update_config(config)
    }

    /// Reload configuration from disk, surfacing parse/validation errors in [`ConfigStatus`].
    #[must_use]
    pub fn reload(&self) -> (ForgeCueConfig, ConfigStatus) {
        self.inner.reload_config()
    }

    /// Return device-local account filter IDs (empty means all accounts are shown).
    #[must_use]
    pub fn local_account_filters(&self) -> Vec<AccountId> {
        self.inner.local_account_filters()
    }

    /// Persist and apply device-local account filter IDs.
    pub async fn set_local_account_filters(
        &self,
        account_ids: Vec<AccountId>,
    ) -> Result<(), ForgeCueError> {
        self.inner.set_local_account_filters(account_ids).await
    }

    /// Import non-sensitive settings and filters from a Gitify `config.json` file.
    pub fn import_gitify(
        &self,
        gitify_config_path: &Path,
    ) -> Result<(ForgeCueConfig, Vec<String>), ForgeCueError> {
        self.inner.import_gitify_config(gitify_config_path)
    }

    /// Level 1 Reset: reset preferences to defaults while preserving language, filters, and accounts.
    pub fn reset_settings(&self) -> Result<ForgeCueConfig, ForgeCueError> {
        self.inner.reset_settings()
    }

    /// Level 2 Reset: reset `config.json` to defaults while keeping enrolled accounts.
    pub fn reset_file(&self) -> Result<ForgeCueConfig, ForgeCueError> {
        self.inner.reset_config_file()
    }

    /// Level 3 Full Reset: sign out all accounts, delete stored credentials, wipe SQLite, and
    /// reset writable configuration.
    pub async fn full_reset(&self) -> Result<(), ForgeCueError> {
        self.inner.full_reset().await
    }
}

/// Event subscription & progress stream API.
pub struct EventsApi<'a> {
    inner: &'a Arc<CoreEngine>,
}

impl EventsApi<'_> {
    /// Race-free subscription handshake: returns initial snapshot and a reliable stream whose
    /// events all strictly follow `snapshot.revision`.
    #[must_use]
    pub fn subscribe_with_snapshot(&self) -> (EngineStateSnapshot, EventSubscription) {
        self.inner.subscribe_with_snapshot()
    }

    /// Subscribe to latest-wins coalescing sync progress updates.
    #[must_use]
    pub fn subscribe_progress(&self) -> watch::Receiver<SyncProgress> {
        self.inner.subscribe_progress()
    }
}

/// Capability discovery & web shortcut URLs API.
pub struct CapabilitiesApi<'a> {
    inner: &'a Arc<CoreEngine>,
}

impl CapabilitiesApi<'_> {
    /// List self-describing [`ProviderDescriptor`]s for all registered notification source adapters.
    #[must_use]
    pub fn providers(&self) -> Vec<ProviderDescriptor> {
        self.inner.providers()
    }

    /// Discover supported notification & enrichment capabilities for an enrolled account.
    pub fn for_account(&self, account_id: &AccountId) -> Result<ForgeCapabilities, ForgeCueError> {
        self.inner.account_capabilities(account_id)
    }

    /// Build forge web shortcut URLs (profile, settings, issues, PRs, notifications) for an account.
    pub fn web_urls(&self, account_id: &AccountId) -> Result<AccountWebUrls, ForgeCueError> {
        self.inner.account_web_urls(account_id)
    }
}

/// Convenience re-export for CLI/SDK callers resolving OAuth device flow types.
pub mod auth {
    pub use forgecue_adapters::{
        DeviceFlowPollOutcome, DeviceFlowSession, DiscoveredGhCliAccount, GitHubScopePreset,
        UrlResolveIntent,
    };
}
