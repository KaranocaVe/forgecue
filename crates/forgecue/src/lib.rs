//! # ForgeCue Rust SDK
//!
//! **Shared Core, Native Frontends** — a cross-platform, headless, embeddable notification
//! engine covering 15 built-in developer & forge sources plus open third-party custom adapters:
//!
//! - **Git Forges & Code Review:** GitHub (Cloud, Data Residency, GHES), GitLab (Cloud &
//!   Self-Managed), Gitea/Forgejo/Codeberg, Bitbucket Cloud, Bitbucket Data Center, Gitee,
//!   GitCode, Hugging Face Hub, Gerrit.
//! - **Issue Trackers, Observability & Community:** Linear, Sentry, Discourse.
//! - **Push Relays & Feeds:** Gotify, ntfy, Atom/RSS/JSON Feeds.
//! - **Custom Sources:** Register any third-party source via [`ForgeKind::custom`] and
//!   [`ForgeAdapter`] using the helpers in [`adapter_kit`].
//!
//! ## Quick Start
//!
//! ```rust
//! # async fn demo() -> Result<(), forgecue::ForgeCueError> {
//! use forgecue::{Engine, EngineConfig, LifecycleState};
//!
//! let engine = Engine::builder()
//!     .config(EngineConfig::ephemeral())
//!     .build()?;
//!
//! assert_eq!(engine.lifecycle_state(), LifecycleState::Created);
//! engine.start().await?;
//! assert_eq!(engine.lifecycle_state(), LifecycleState::Running);
//!
//! let snapshot = engine.snapshot();
//! assert_eq!(snapshot.total_count, 0);
//!
//! let notifications = engine.notifications().list();
//! assert!(notifications.is_empty());
//!
//! engine.shutdown().await?;
//! assert_eq!(engine.lifecycle_state(), LifecycleState::ShutDown);
//! # Ok(())
//! # }
//! ```
//!
//! ## Cargo Feature Flags
//!
//! Default features enable all 15 built-in adapters, JSON Schema generation, native OS keyring
//! integration, system browser launching, and GitHub CLI (`gh`) discovery:
//!
//! - `schema` — `ForgeCueConfig::json_schema()` and `ConfigApi::schema_json()`.
//! - `os-keyring` — `OsCredentialStore` backed by macOS Keychain / Windows Credential Manager /
//!   Linux Secret Service. Without this feature, headless deployments inject a custom
//!   [`CredentialStore`] or use [`InMemoryCredentialStore`]; the default fails closed with
//!   [`UnavailableCredentialStore`].
//! - `browser-open` — `SystemUrlOpener`. Without this feature (or under [`EngineConfig::ephemeral`]),
//!   [`NoopUrlOpener`] validates URL safety without spawning a browser process.
//! - `all-adapters` (or individually `git-forges`, `trackers`, `push-relays`, `feed`) — built-in
//!   source adapters. Disable default features for minimal custom-adapter-only embeddings.
//! - `github-cli` — local `gh` CLI subprocess discovery and token resolution.
//!
//! ## Stability & Versioning Policy
//!
//! - **SemVer (`0.x`):** ForgeCue is currently in `0.x` pre-1.0 development. Minor bumps may
//!   contain documented breaking changes; patch bumps remain backwards compatible.
//! - **Stable surface (`0.x`):** [`Engine`], [`EngineBuilder`], [`EngineConfig`], domain models,
//!   query/filter/grouping APIs, event/progress subscriptions, and error types re-exported at the
//!   root of `forgecue`.
//! - **Experimental surface (`0.x`):** Custom third-party [`ForgeAdapter`] implementations,
//!   [`adapter_kit`], and [`EngineBuilder::with_adapter_factory`].
//! - **Internal workspace crates:** `forgecue-core`, `forgecue-adapters`, `forgecue-models`,
//!   `forgecue-platform`, and `forgecue-ffi` are internal implementation crates; downstream Rust
//!   callers must depend solely on `forgecue`.
//!
//! ## Runtime, Lifecycle, Thread Safety & Cancellation Contracts
//!
//! - **Async runtime:** Methods returning futures expect an active Tokio runtime (`rt-multi-thread`
//!   or `current_thread`). Multiple independent [`Engine`] instances may coexist safely in one
//!   process (custom `storage_dir` instances automatically isolate OS keyring namespaces).
//! - **Single-use lifecycle:** Each [`Engine`] progresses strictly through
//!   [`LifecycleState::Created`] → [`LifecycleState::Running`] → [`LifecycleState::ShutDown`].
//!   Calling [`Engine::start`] twice is idempotent while running; calling [`Engine::start`] after
//!   [`Engine::shutdown`] returns [`ErrorKind::NotRunning`]. Build a fresh [`Engine`] to restart.
//!   Calling [`Engine::shutdown`] twice is idempotent and returns `Ok(())`.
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
//!   events are lost; lagging consumers receive [`EventStreamItem::ResyncRequired`]; on shutdown
//!   subscribers reliably observe [`StateEvent::EngineStopped`] before receiving `None`.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use forgecue_adapters::{AdapterRegistry, default_registry};
use forgecue_core::{CoreEngine, CoreEngineOptions};

// ---- Third-party contract re-exports (so downstream users need ZERO extra crates) ----

pub use async_trait::async_trait;
pub use chrono::{self, DateTime, Utc};
pub use secrecy::{ExposeSecret, SecretString as SecretToken};
pub use serde_json::{self, Value as JsonValue};
pub use tokio::sync::watch;
pub use tokio_util::sync::CancellationToken;
pub use url::Url;

// ---- Adapter traits, HTTP config & open custom adapter kit ----

pub use forgecue_adapters::{
    AccountWebUrls, ActionOutcome, AuthVerifyRequest, AuthenticatedAccountInfo, DeviceFlowSession,
    DiscoveredGhCliAccount, ForgeAdapter, ForgeHttpClient, GitHubScopePreset, HttpClientConfig,
    ListNotificationsOptions, ListNotificationsOutcome, ResolvedAuth, RetryPolicy,
    UrlResolveIntent, adapter_kit,
};

// ---- Core lifecycle, reports & subscriptions ----

pub use forgecue_core::{
    BulkActionReport as ActionReport, ConfigCheckReport as ConfigCheck,
    DEFAULT_EVENT_CHANNEL_CAPACITY, DeviceFlowPollResult, EventSubscription, LifecycleState,
    ProgressSubscription,
};

// ---- Domain models ----

pub use forgecue_models::{
    AccentColor, Account, AccountDeliveryPolicy, AccountId, AccountNotifications, ActionFailure,
    AuthMethod, AuthenticatedUser, AutomaticUpdates, BATCH_NOTIFICATION_ID,
    BurstNotificationPlanner, CONFIG_SCHEMA_VERSION, CheckStatus, CheckSummary, CoalescedBatch,
    ConfigStatus, ContainerKind, ContainerSummary, CoreError as ForgeCueError,
    CredentialRequirement, CrossPlatformSettings, DEFAULT_FETCH_INTERVAL_MS, DOMAIN_SCHEMA_VERSION,
    DeliveryPlan, DesignLanguage, DoneSemantics, EngineStateSnapshot, ErrorInfo, ErrorKind,
    EventStreamItem, FETCH_INTERVAL_STEP_MS, FilterFacetCounts, FilterSet, ForgeCapabilities,
    ForgeCueConfig, ForgeKind, GitHubCliIdentity, GitHubGraphQlCapabilities, GroupBy,
    InboxCategory, InboxStatus, IssueField, IssueStatus, IssueStatusFilter, IssueStatusKind,
    IssueType, Label, Language, LanguageDescriptor, LinkedIssue, MAX_CONFIG_FILE_BYTES,
    MAX_FETCH_INTERVAL_MS, MAX_INDIVIDUAL_NOTIFICATIONS, MIN_FETCH_INTERVAL_MS, Milestone,
    Notification, NotificationActionKind, NotificationGroup, NotificationQuery, NotificationReason,
    NotificationUser, OAuthScopeStatus, OpenPreference, ParentIssue, PlatformKind,
    PlatformSettings, PluralCategory, PortableFilters, ProviderDescriptor, PullRequestReviewer,
    ReactionContent, ReactionGroup, ReadStateOwnership, Repository, RepositoryGroup,
    RepositoryOwner, ReviewDecision, ReviewRequestFilter, ReviewRequestType, ReviewState,
    SearchQualifier, SearchToken, Shortcut, SortOrder, SourceCategory, StateEvent, StateFilter,
    SubIssueProgress, Subject, SubjectState, SubjectType, SyncProgress, Theme, TrayIconAppearance,
    UiPreferences, Urgency, UserType, UserTypeFilter, has_http_scheme_ignore_ascii_case,
    has_url_query_secret, is_valid_shortcut, redact_hostname_for_display, redacted_url_identity,
    strip_url_secret_for_storage,
};

// ---- Platform abstractions ----

#[cfg(feature = "os-keyring")]
pub use forgecue_platform::OsCredentialStore;
#[cfg(feature = "browser-open")]
pub use forgecue_platform::SystemUrlOpener;
pub use forgecue_platform::{
    AppPaths as EnginePaths, AtomicNetworkMonitor, Clock, CredentialStore, InMemoryCredentialStore,
    MockClock, NetworkMonitor, NoopUrlOpener, RecordingUrlOpener, SystemClock,
    UnavailableCredentialStore, UrlOpener, derive_keyring_service_for_dir, sanitize_external_url,
};

type AdapterFactory = Box<dyn FnOnce(&ForgeHttpClient) -> Arc<dyn ForgeAdapter> + Send>;

/// High-level startup configuration for constructing an [`Engine`].
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EngineConfig {
    /// Custom directory for `config.json` and `forgecue.sqlite` (`None` uses OS standard paths).
    pub storage_dir: Option<PathBuf>,
    /// Explicit override for `config.json` file path.
    pub config_path: Option<PathBuf>,
    /// Explicit override for `forgecue.sqlite` file path.
    pub database_path: Option<PathBuf>,
    /// Keep SQLite purely in memory (useful for ephemeral runs & automated tests).
    pub in_memory_storage: bool,
    /// Explicit override for keeping configuration in memory (`None` automatically enables
    /// in-memory config when `in_memory_storage` is true and no disk path is configured).
    pub in_memory_config: Option<bool>,
    /// Use an ephemeral in-memory credential store instead of the OS Keychain / Secret Service.
    pub in_memory_credentials: bool,
    /// Optional explicit OS keyring service/namespace override for multi-instance isolation.
    /// When `None` and `storage_dir` is set, an isolated namespace is derived automatically.
    pub credential_namespace: Option<String>,
    /// Bounded capacity of reliable state-change broadcast queue.
    pub event_channel_capacity: usize,
    /// Spawn periodic background sync & account refresh timers upon [`Engine::start`].
    pub enable_background_scheduler: bool,
    /// Outbound HTTP client configuration (timeouts, retries, proxy, custom root CA certificates).
    pub http: HttpClientConfig,
}

impl Default for EngineConfig {
    fn default() -> Self {
        Self {
            storage_dir: None,
            config_path: None,
            database_path: None,
            in_memory_storage: false,
            in_memory_config: None,
            in_memory_credentials: false,
            credential_namespace: None,
            event_channel_capacity: DEFAULT_EVENT_CHANNEL_CAPACITY,
            enable_background_scheduler: true,
            http: HttpClientConfig::default(),
        }
    }
}

impl EngineConfig {
    /// Construct a default persistent [`EngineConfig`].
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Ephemeral configuration (in-memory SQLite + in-memory config + in-memory credentials +
    /// no background timers + [`NoopUrlOpener`] default). Completely isolated from disk and
    /// OS keychains; ideal for embedded tests and scripts.
    ///
    /// Chaining `.with_config_path(...)` or `.with_storage_dir(...)` switches config persistence
    /// to that path automatically unless `.with_in_memory_config(true)` is also called.
    #[must_use]
    pub fn ephemeral() -> Self {
        Self {
            storage_dir: None,
            config_path: None,
            database_path: None,
            in_memory_storage: true,
            in_memory_config: None,
            in_memory_credentials: true,
            credential_namespace: None,
            event_channel_capacity: DEFAULT_EVENT_CHANNEL_CAPACITY,
            enable_background_scheduler: false,
            http: HttpClientConfig::default(),
        }
    }

    /// Store both `config.json` and `forgecue.sqlite` inside `dir` (and isolate the default OS
    /// keyring namespace for that directory).
    #[must_use]
    pub fn with_storage_dir(mut self, dir: impl Into<PathBuf>) -> Self {
        self.storage_dir = Some(dir.into());
        self
    }

    /// Override the `config.json` file path.
    #[must_use]
    pub fn with_config_path(mut self, path: impl Into<PathBuf>) -> Self {
        self.config_path = Some(path.into());
        self
    }

    /// Override the `forgecue.sqlite` database file path.
    #[must_use]
    pub fn with_database_path(mut self, path: impl Into<PathBuf>) -> Self {
        self.database_path = Some(path.into());
        self
    }

    /// Configure whether SQLite runs in memory.
    #[must_use]
    pub const fn with_in_memory_storage(mut self, in_memory: bool) -> Self {
        self.in_memory_storage = in_memory;
        self
    }

    /// Explicitly configure whether configuration is kept in memory rather than persisted to disk.
    #[must_use]
    pub const fn with_in_memory_config(mut self, in_memory: bool) -> Self {
        self.in_memory_config = Some(in_memory);
        self
    }

    /// Configure whether credentials are stored only in process memory.
    #[must_use]
    pub const fn with_in_memory_credentials(mut self, in_memory: bool) -> Self {
        self.in_memory_credentials = in_memory;
        self
    }

    /// Set an explicit OS keyring service/namespace string for multi-instance isolation.
    #[must_use]
    pub fn with_credential_namespace(mut self, namespace: impl Into<String>) -> Self {
        self.credential_namespace = Some(namespace.into());
        self
    }

    /// Configure the bounded capacity of the reliable state-change broadcast queue.
    #[must_use]
    pub const fn with_event_channel_capacity(mut self, capacity: usize) -> Self {
        self.event_channel_capacity = capacity;
        self
    }

    /// Enable or disable periodic background sync & metadata refresh schedulers.
    #[must_use]
    pub const fn with_background_scheduler(mut self, enabled: bool) -> Self {
        self.enable_background_scheduler = enabled;
        self
    }

    /// Configure outbound HTTP timeouts, retry policy, proxy, and custom root CA certificates.
    #[must_use]
    pub fn with_http(mut self, http: HttpClientConfig) -> Self {
        self.http = http;
        self
    }

    fn uses_in_memory_config(&self) -> bool {
        self.in_memory_config.unwrap_or_else(|| {
            self.in_memory_storage && self.storage_dir.is_none() && self.config_path.is_none()
        })
    }

    fn is_ephemeral_mode(&self) -> bool {
        self.in_memory_storage && self.in_memory_credentials
    }

    /// Resolve final [`EnginePaths`] from this config.
    pub fn resolve_paths(&self) -> Result<EnginePaths, ForgeCueError> {
        let mut paths = if let Some(dir) = &self.storage_dir {
            EnginePaths::in_directory(dir)
        } else if self.in_memory_storage && self.uses_in_memory_config() {
            EnginePaths::in_directory(PathBuf::from(":memory:"))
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
    explicit_paths: Option<EnginePaths>,
    credential_store: Option<Arc<dyn CredentialStore>>,
    include_default_adapters: bool,
    custom_adapters: Vec<Arc<dyn ForgeAdapter>>,
    adapter_factories: Vec<AdapterFactory>,
    clock: Option<Arc<dyn Clock>>,
    url_opener: Option<Arc<dyn UrlOpener>>,
    network_monitor: Option<Arc<dyn NetworkMonitor>>,
}

impl fmt::Debug for EngineBuilder {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("EngineBuilder")
            .field("config", &self.config)
            .field("explicit_paths", &self.explicit_paths)
            .field("include_default_adapters", &self.include_default_adapters)
            .field("custom_adapters_count", &self.custom_adapters.len())
            .field("adapter_factories_count", &self.adapter_factories.len())
            .field(
                "has_custom_credential_store",
                &self.credential_store.is_some(),
            )
            .field("has_custom_clock", &self.clock.is_some())
            .field("has_custom_url_opener", &self.url_opener.is_some())
            .field(
                "has_custom_network_monitor",
                &self.network_monitor.is_some(),
            )
            .finish_non_exhaustive()
    }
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
            explicit_paths: None,
            credential_store: None,
            include_default_adapters: true,
            custom_adapters: Vec::new(),
            adapter_factories: Vec::new(),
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

    /// Override outbound HTTP client configuration (timeouts, retry policy, proxy, custom CA certs).
    #[must_use]
    pub fn http_config(mut self, http: HttpClientConfig) -> Self {
        self.config.http = http;
        self
    }

    /// Supply pre-resolved [`EnginePaths`] directly (bypasses `config.resolve_paths()`).
    #[must_use]
    pub fn paths(mut self, paths: EnginePaths) -> Self {
        self.explicit_paths = Some(paths);
        self
    }

    /// Override the OS keyring service/namespace used by the default credential store.
    #[must_use]
    pub fn credential_namespace(mut self, namespace: impl Into<String>) -> Self {
        self.config.credential_namespace = Some(namespace.into());
        self
    }

    /// Provide a custom [`CredentialStore`] (recommended for headless environments without an OS keyring).
    #[must_use]
    pub fn credential_store(mut self, store: Arc<dyn CredentialStore>) -> Self {
        self.credential_store = Some(store);
        self
    }

    /// Start with an empty adapter registry instead of registering the compiled-in default adapters.
    ///
    /// Combine with [`Self::with_adapter`] or [`Self::with_adapter_factory`] to embed strictly the
    /// exact sources your application needs.
    #[must_use]
    pub const fn without_default_adapters(mut self) -> Self {
        self.include_default_adapters = false;
        self
    }

    /// Register or override a [`ForgeAdapter`] implementation (experimental during `0.x`).
    #[must_use]
    pub fn with_adapter(mut self, adapter: Arc<dyn ForgeAdapter>) -> Self {
        self.custom_adapters.push(adapter);
        self
    }

    /// Register a [`ForgeAdapter`] constructed with the engine's configured [`ForgeHttpClient`]
    /// so custom adapters automatically inherit proxy, TLS root CA, timeout, and retry settings
    /// (experimental during `0.x`).
    #[must_use]
    pub fn with_adapter_factory<F>(mut self, factory: F) -> Self
    where
        F: FnOnce(&ForgeHttpClient) -> Arc<dyn ForgeAdapter> + Send + 'static,
    {
        self.adapter_factories.push(Box::new(factory));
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
        if let Some(ns) = &self.config.credential_namespace
            && ns.trim().is_empty()
        {
            return Err(ForgeCueError::validation(
                "credential_namespace must not be empty",
            ));
        }

        let in_memory_config = self.config.uses_in_memory_config();
        let has_custom_data_dir = self.explicit_paths.is_some()
            || self.config.storage_dir.is_some()
            || self.config.database_path.is_some();
        let paths = match self.explicit_paths {
            Some(p) => p,
            None => self.config.resolve_paths()?,
        };
        let http = ForgeHttpClient::with_config(&self.config.http)?;
        let mut registry: AdapterRegistry = if self.include_default_adapters {
            default_registry(&http)
        } else {
            AdapterRegistry::new()
        };
        for adapter in self.custom_adapters {
            registry.register(adapter);
        }
        for factory in self.adapter_factories {
            registry.register(factory(&http));
        }

        let credential_store: Arc<dyn CredentialStore> = if let Some(s) = self.credential_store {
            s
        } else if self.config.in_memory_credentials {
            Arc::new(InMemoryCredentialStore::new())
        } else {
            default_persistent_credential_store(&self.config, &paths, has_custom_data_dir)
        };

        let url_opener: Arc<dyn UrlOpener> = if let Some(opener) = self.url_opener {
            opener
        } else if self.config.is_ephemeral_mode() {
            Arc::new(NoopUrlOpener)
        } else {
            default_url_opener()
        };

        let mut opts = CoreEngineOptions::with_paths(paths);
        opts.in_memory_storage = self.config.in_memory_storage;
        opts.in_memory_config = in_memory_config;
        opts.credential_store = Some(credential_store);
        opts.registry = Some(registry);
        opts.http_client = Some(http);
        opts.clock = Some(self.clock.unwrap_or_else(|| Arc::new(SystemClock)));
        opts.url_opener = Some(url_opener);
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

#[cfg(feature = "os-keyring")]
fn default_persistent_credential_store(
    config: &EngineConfig,
    paths: &EnginePaths,
    has_custom_data_dir: bool,
) -> Arc<dyn CredentialStore> {
    if let Some(ns) = &config.credential_namespace {
        Arc::new(OsCredentialStore::new(ns.trim().to_string()))
    } else if has_custom_data_dir && !config.in_memory_storage {
        let dir = config
            .storage_dir
            .as_deref()
            .or_else(|| {
                paths
                    .database_file
                    .parent()
                    .filter(|p| !p.as_os_str().is_empty())
            })
            .unwrap_or(paths.cache_dir.as_path());
        Arc::new(OsCredentialStore::for_storage_dir(dir))
    } else {
        Arc::new(OsCredentialStore::default())
    }
}

#[cfg(not(feature = "os-keyring"))]
fn default_persistent_credential_store(
    _config: &EngineConfig,
    _paths: &EnginePaths,
    _has_custom_data_dir: bool,
) -> Arc<dyn CredentialStore> {
    Arc::new(UnavailableCredentialStore)
}

#[cfg(feature = "browser-open")]
fn default_url_opener() -> Arc<dyn UrlOpener> {
    Arc::new(SystemUrlOpener)
}

#[cfg(not(feature = "browser-open"))]
fn default_url_opener() -> Arc<dyn UrlOpener> {
    Arc::new(NoopUrlOpener)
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
    ///
    /// Idempotent while already running; returns [`ErrorKind::NotRunning`] once shut down.
    pub async fn start(&self) -> Result<(), ForgeCueError> {
        self.inner.start().await
    }

    /// Synchronously signal shutdown and cancel in-flight requests without awaiting task joins.
    /// Useful from `Drop` hooks or FFI teardown paths; call [`Engine::shutdown`] when an async
    /// context is available to await full task completion.
    pub fn request_shutdown(&self) {
        self.inner.request_shutdown();
    }

    /// Gracefully stop all background tasks, cancel in-flight requests, emit
    /// [`StateEvent::EngineStopped`], and release resources. Idempotent.
    pub async fn shutdown(&self) -> Result<(), ForgeCueError> {
        self.inner.shutdown().await
    }

    /// Returns `true` if the engine is currently running and has not been shut down.
    #[must_use]
    pub fn is_running(&self) -> bool {
        self.inner.is_running()
    }

    /// Return the current lifecycle state (`Created`, `Running`, or `ShutDown`).
    #[must_use]
    pub fn lifecycle_state(&self) -> LifecycleState {
        self.inner.lifecycle_state()
    }

    /// Return the diagnostic name of the active [`CredentialStore`] backend (never exposes secrets).
    #[must_use]
    pub fn credential_backend_name(&self) -> &'static str {
        self.inner.credential_backend_name()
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
#[derive(Debug, Clone, Copy)]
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
        token: SecretToken,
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
    /// Returns [`DeviceFlowPollResult::Authorized`] once authorized, or
    /// [`DeviceFlowPollResult::Pending`] with the next polling delay while awaiting user approval.
    pub async fn poll_github_device_flow(
        &self,
        session: &mut DeviceFlowSession,
        is_custom_app: bool,
        cancel: Option<&CancellationToken>,
    ) -> Result<DeviceFlowPollResult, ForgeCueError> {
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
        self.inner
            .discover_github_cli_accounts(hostname, cancel)
            .await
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
#[derive(Debug, Clone, Copy)]
pub struct NotificationsApi<'a> {
    inner: &'a Arc<CoreEngine>,
}

impl NotificationsApi<'_> {
    /// Look up a single cached notification by account and notification ID.
    #[must_use]
    pub fn get(&self, account_id: &AccountId, notification_id: &str) -> Option<Notification> {
        self.inner.get_notification(account_id, notification_id)
    }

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
    ) -> Result<ActionReport, ForgeCueError> {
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
    ) -> Result<ActionReport, ForgeCueError> {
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
    ) -> Result<ActionReport, ForgeCueError> {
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
    ) -> Result<ActionReport, ForgeCueError> {
        self.inner
            .mark_repository(account_id, repository_full_name, as_done, cancel)
            .await
    }

    /// Bulk mark all unread notifications across all accounts as read or done.
    pub async fn mark_all(
        &self,
        as_done: bool,
        cancel: Option<&CancellationToken>,
    ) -> Result<ActionReport, ForgeCueError> {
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
#[derive(Debug, Clone, Copy)]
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
    #[cfg(feature = "schema")]
    #[must_use]
    pub fn schema_json(&self) -> JsonValue {
        ForgeCueConfig::json_schema()
    }

    /// Run strict schema & unknown-key validation against the on-disk configuration file.
    #[must_use]
    pub fn check_strict(&self) -> ConfigCheck {
        self.inner.config_check_strict()
    }

    /// Normalize, validate, atomically persist, and apply `config`.
    pub fn update(&self, config: &ForgeCueConfig) -> Result<ForgeCueConfig, ForgeCueError> {
        self.inner.update_config(config)
    }

    /// Atomically read, mutate, validate, persist, and apply configuration under a single lock,
    /// eliminating lost-update races across concurrent writers.
    pub fn modify<F>(&self, mutate: F) -> Result<ForgeCueConfig, ForgeCueError>
    where
        F: FnOnce(&mut ForgeCueConfig),
    {
        self.inner.modify_config(mutate)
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
#[derive(Debug, Clone, Copy)]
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
    ///
    /// [`ProgressSubscription::changed`] terminates cleanly with `None` upon [`Engine::shutdown`].
    #[must_use]
    pub fn subscribe_progress(&self) -> ProgressSubscription {
        self.inner.subscribe_progress()
    }
}

/// Capability discovery & web shortcut URLs API.
#[derive(Debug, Clone, Copy)]
pub struct CapabilitiesApi<'a> {
    inner: &'a Arc<CoreEngine>,
}

impl CapabilitiesApi<'_> {
    /// List self-describing [`ProviderDescriptor`]s for all registered notification source adapters.
    #[must_use]
    pub fn providers(&self) -> Vec<ProviderDescriptor> {
        self.inner.providers()
    }

    /// Look up the [`ProviderDescriptor`] for a specific [`ForgeKind`] (built-in or custom).
    #[must_use]
    pub fn provider(&self, forge: &ForgeKind) -> Option<ProviderDescriptor> {
        self.inner.provider(forge)
    }

    /// Discover supported notification & enrichment capabilities for an enrolled account.
    pub fn for_account(&self, account_id: &AccountId) -> Result<ForgeCapabilities, ForgeCueError> {
        self.inner.account_capabilities(account_id)
    }

    /// Evaluate OAuth/API scope sufficiency dynamically via the account's registered adapter.
    pub fn scope_status(&self, account_id: &AccountId) -> Result<OAuthScopeStatus, ForgeCueError> {
        self.inner.account_scope_status(account_id)
    }

    /// Build forge web shortcut URLs (profile, settings, issues, PRs, notifications) for an account.
    pub fn web_urls(&self, account_id: &AccountId) -> Result<AccountWebUrls, ForgeCueError> {
        self.inner.account_web_urls(account_id)
    }
}

/// Convenience module re-exporting authentication and URL resolution types.
pub mod auth {
    pub use forgecue_adapters::{
        DeviceFlowSession, DiscoveredGhCliAccount, GitHubScopePreset, UrlResolveIntent,
    };
    pub use forgecue_core::DeviceFlowPollResult;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn public_sdk_types_are_send_and_sync() {
        fn assert_send_sync<T: Send + Sync>() {}
        fn assert_send<T: Send>() {}

        assert_send_sync::<Engine>();
        assert_send_sync::<EngineConfig>();
        assert_send_sync::<EnginePaths>();
        assert_send_sync::<HttpClientConfig>();
        assert_send_sync::<ForgeHttpClient>();
        assert_send_sync::<ForgeCueError>();
        assert_send_sync::<Account>();
        assert_send_sync::<AccountId>();
        assert_send_sync::<Notification>();
        assert_send_sync::<NotificationQuery>();
        assert_send_sync::<ProviderDescriptor>();
        assert_send_sync::<ForgeCapabilities>();
        assert_send_sync::<EngineStateSnapshot>();
        assert_send_sync::<ActionReport>();
        assert_send_sync::<ConfigCheck>();
        assert_send_sync::<DeviceFlowSession>();
        assert_send_sync::<DeviceFlowPollResult>();
        assert_send_sync::<LifecycleState>();
        assert_send_sync::<CancellationToken>();
        assert_send::<EngineBuilder>();
        assert_send::<EventSubscription>();
        assert_send::<ProgressSubscription>();
    }

    #[tokio::test]
    async fn ephemeral_lifecycle_and_without_default_adapters_work() {
        let engine = Engine::builder()
            .config(EngineConfig::ephemeral())
            .without_default_adapters()
            .build()
            .expect("build ephemeral");

        assert_eq!(engine.lifecycle_state(), LifecycleState::Created);
        assert_eq!(engine.credential_backend_name(), "in-memory");
        assert_eq!(engine.capabilities().providers().len(), 0);

        engine.start().await.expect("start");
        assert_eq!(engine.lifecycle_state(), LifecycleState::Running);
        assert!(engine.is_running());

        engine.shutdown().await.expect("shutdown");
        assert_eq!(engine.lifecycle_state(), LifecycleState::ShutDown);
        assert!(!engine.is_running());

        let err = engine
            .start()
            .await
            .expect_err("cannot restart after shutdown");
        assert_eq!(err.kind(), ErrorKind::NotRunning);
    }
}
