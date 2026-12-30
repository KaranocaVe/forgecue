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

mod api;
mod builder;
mod config;
mod engine;

pub use api::{AccountsApi, CapabilitiesApi, ConfigApi, EventsApi, NotificationsApi};
pub use builder::EngineBuilder;
pub use config::{ConfigMode, CredentialMode, EngineConfig, StorageMode};
pub use engine::Engine;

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
    ProgressSubscription, apply_merge_patch,
};

// ---- Domain models ----

pub use forgecue_models::{
    AccentColor, Account, AccountDeliveryPolicy, AccountId, AccountNotifications, AccountStatusRef,
    ActionEligibility, ActionFailure, AuthMethod, AuthenticatedUser, AutomaticUpdates,
    BATCH_NOTIFICATION_ID, BatchDoneSummary, BurstNotificationPlanner, CONFIG_SCHEMA_VERSION,
    CheckStatus, CheckSummary, CoalescedBatch, ConfigStatus, ContainerKind, ContainerSummary,
    CoreError as ForgeCueError, CredentialRequirement, CrossPlatformSettings,
    DEFAULT_FETCH_INTERVAL_MS, DOMAIN_SCHEMA_VERSION, DateGroupBucket, DeliveryPlan,
    DesignLanguage, DoneSemantics, EngineStateSnapshot, ErrorInfo, ErrorKind, EventStreamItem,
    FETCH_INTERVAL_STEP_MS, FilterFacetCounts, FilterSet, ForgeCapabilities, ForgeCueConfig,
    ForgeKind, GitHubCliIdentity, GitHubGraphQlCapabilities, GroupBy, InboxCategory, InboxStatus,
    IssueField, IssueStatus, IssueStatusFilter, IssueStatusKind, IssueType, Label, Language,
    LanguageDescriptor, LinkedIssue, MAX_CONFIG_FILE_BYTES, MAX_FETCH_INTERVAL_MS,
    MAX_INDIVIDUAL_NOTIFICATIONS, MIN_FETCH_INTERVAL_MS, Milestone, Notification,
    NotificationActionKind, NotificationGroup, NotificationQuery, NotificationReason,
    NotificationUser, OAuthScopeStatus, OpenPreference, ParentIssue, PlatformKind,
    PlatformSettings, PluralCategory, PortableFilters, ProviderDescriptor, PullRequestReviewer,
    ReactionContent, ReactionGroup, ReadStateOwnership, RelativeTimeBucket, Repository,
    RepositoryGroup, RepositoryOwner, ReviewDecision, ReviewRequestFilter, ReviewRequestType,
    ReviewState, SearchQualifier, SearchToken, SemanticTone, Shortcut, SortOrder, SourceCategory,
    StateEvent, StateFilter, SubIssueProgress, Subject, SubjectState, SubjectType, SyncProgress,
    Theme, TrayIconAppearance, UiPreferences, Urgency, UserType, UserTypeFilter,
    avatar_palette_index, classify_batch_done, classify_date_group, classify_relative_time,
    has_http_scheme_ignore_ascii_case, has_url_query_secret, is_network_host_label,
    is_valid_shortcut, parse_filter_token_list, redact_hostname_for_display, redacted_url_identity,
    semantic_tone_for_check_status, semantic_tone_for_review_decision,
    semantic_tone_for_subject_state, semantic_tone_for_urgency, strip_url_secret_for_storage,
    wcag_adjusted_label_rgb, wcag_contrast_ratio,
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
        assert_send_sync::<StorageMode>();
        assert_send_sync::<ConfigMode>();
        assert_send_sync::<CredentialMode>();
        assert_send_sync::<ActionEligibility>();
        assert_send_sync::<BatchDoneSummary>();
        assert_send_sync::<RelativeTimeBucket>();
        assert_send_sync::<DateGroupBucket>();
        assert_send_sync::<SemanticTone>();
        assert_send_sync::<AccountStatusRef<'static>>();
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

        let patched = engine
            .config()
            .patch_json(r#"{"settings": {"participating": true}}"#)
            .await
            .expect("patch config");
        assert!(patched.settings.participating);
        assert!(engine.config().status().valid);

        engine.shutdown().await.expect("shutdown");
        assert_eq!(engine.lifecycle_state(), LifecycleState::ShutDown);
        assert!(!engine.is_running());

        let err = engine
            .start()
            .await
            .expect_err("cannot restart after shutdown");
        assert_eq!(err.kind(), ErrorKind::NotRunning);
    }

    #[test]
    fn github_api_base_override_enforces_loopback_and_ephemeral_guards() {
        // Non-loopback host MUST fail closed
        let err = Engine::builder()
            .config(EngineConfig::ephemeral())
            .with_github_api_base_override(Url::parse("http://example.com:8080").expect("url"))
            .build()
            .expect_err("must reject non-loopback");
        assert_eq!(err.kind(), ErrorKind::Validation);

        // Non-ephemeral config MUST fail closed
        let err = Engine::builder()
            .config(EngineConfig::new())
            .with_github_api_base_override(Url::parse("http://127.0.0.1:8080").expect("url"))
            .build()
            .expect_err("must reject non-ephemeral");
        assert_eq!(err.kind(), ErrorKind::Validation);

        // Loopback + ephemeral succeeds when git-forges is enabled, or returns UnsupportedCapability
        let res = Engine::builder()
            .config(EngineConfig::ephemeral())
            .with_github_api_base_override(Url::parse("http://127.0.0.1:8080").expect("url"))
            .build();
        #[cfg(feature = "git-forges")]
        assert!(res.is_ok(), "expected ok with git-forges: {res:?}");
        #[cfg(not(feature = "git-forges"))]
        assert_eq!(
            res.expect_err("must reject without git-forges").kind(),
            ErrorKind::UnsupportedCapability
        );
    }
}
