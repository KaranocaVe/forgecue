//! `ForgeAdapter` contract and extensible `AdapterRegistry`.

use std::collections::HashMap;
use std::sync::Arc;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use forgecue_models::{
    Account, AuthMethod, AuthenticatedUser, CoreError, ForgeKind, GitHubCliIdentity, Notification,
    PlatformKind, ProviderDescriptor,
};
use secrecy::SecretString;
use tokio_util::sync::CancellationToken;
use url::Url;

/// Resolved credential material passed into adapter operations (never logged or persisted).
#[derive(Clone)]
pub enum ResolvedAuth {
    /// Unauthenticated public access (e.g., public Atom/RSS feeds or public ntfy topics).
    None,
    Token(SecretString),
    Basic {
        username: String,
        token: SecretString,
    },
    GitHubCli {
        identity: Option<GitHubCliIdentity>,
    },
}

impl std::fmt::Debug for ResolvedAuth {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::None => f.write_str("ResolvedAuth::None"),
            Self::Token(_) => f.write_str("ResolvedAuth::Token([REDACTED])"),
            Self::Basic { username, .. } => f
                .debug_struct("ResolvedAuth::Basic")
                .field("username", username)
                .field("token", &"[REDACTED]")
                .finish(),
            Self::GitHubCli { identity } => f
                .debug_struct("ResolvedAuth::GitHubCli")
                .field("identity", identity)
                .finish(),
        }
    }
}

/// Parameters for enrolling/verifying an account before persistence.
#[derive(Debug, Clone)]
pub struct AuthVerifyRequest {
    pub forge: ForgeKind,
    pub hostname: String,
    pub method: AuthMethod,
    pub auth: ResolvedAuth,
    pub client_id: Option<String>,
}

/// Identity & server metadata returned by `fetch_authenticated_user`.
#[derive(Debug, Clone)]
pub struct AuthenticatedAccountInfo {
    pub user: AuthenticatedUser,
    pub platform: PlatformKind,
    pub version: Option<String>,
    pub scopes: Vec<String>,
    pub resolved_cli_identity: Option<GitHubCliIdentity>,
}

/// Query & conditional request options for `list_notifications`.
#[derive(Debug, Clone)]
pub struct ListNotificationsOptions {
    pub fetch_all_pages: bool,
    pub fetch_read: bool,
    pub participating: bool,
    pub max_pages: u32,
    pub if_none_match: Option<String>,
    pub if_modified_since: Option<String>,
}

/// Output of `list_notifications` supporting HTTP 304 Not Modified conditional responses.
#[derive(Debug, Clone)]
pub enum ListNotificationsOutcome {
    /// Source returned HTTP 304 Not Modified; existing cached list remains authoritative.
    NotModified {
        etag: Option<String>,
        last_modified: Option<String>,
        poll_interval_secs: Option<u64>,
        rate_limit_reset_at: Option<DateTime<Utc>>,
    },
    /// Fresh notification list fetched from source.
    Fetched {
        notifications: Vec<Notification>,
        etag: Option<String>,
        last_modified: Option<String>,
        poll_interval_secs: Option<u64>,
        rate_limit_reset_at: Option<DateTime<Utc>>,
        sso_required: bool,
    },
}

/// Intent when resolving a notification's web URL.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UrlResolveIntent {
    /// Opening in user's browser (GitHub attaches `notification_referrer_id`; falls back on error).
    Open,
    /// Copying a clean shareable link (strips `notification_referrer_id`; propagates errors).
    Copy,
}

/// Per-notification outcome for bulk operations (partial-settlement semantics).
#[derive(Debug, Clone)]
pub struct ActionOutcome {
    pub notification_id: String,
    pub result: Result<(), CoreError>,
}

impl ActionOutcome {
    /// Fan out a setup/auth failure across all targeted notification IDs.
    pub fn all_failed(notification_ids: &[String], err: &CoreError) -> Vec<Self> {
        notification_ids
            .iter()
            .map(|id| Self {
                notification_id: id.clone(),
                result: Err(err.clone()),
            })
            .collect()
    }

    /// Mark all targeted notification IDs as succeeded.
    pub fn all_ok(notification_ids: &[String]) -> Vec<Self> {
        notification_ids
            .iter()
            .map(|id| Self {
                notification_id: id.clone(),
                result: Ok(()),
            })
            .collect()
    }
}

/// Standard web UI shortcuts for an enrolled account (fields are optional so non-Git
/// sources omit inapplicable views like pull requests or issues cleanly).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AccountWebUrls {
    pub profile: Option<Url>,
    pub settings: Option<Url>,
    pub issues: Option<Url>,
    pub pull_requests: Option<Url>,
    pub notifications: Option<Url>,
    pub pat_settings: Option<Url>,
}

/// Contract implemented by every notification source adapter (Git forges, code review,
/// issue trackers, communities, observability queues, push relays, feeds, or custom
/// third-party adapters registered via the SDK).
#[async_trait]
pub trait ForgeAdapter: Send + Sync {
    /// Canonical provider identifier.
    fn forge_kind(&self) -> ForgeKind;

    /// Self-describing provider metadata used by SDK, CLI, FFI, and native enrollment UIs.
    fn descriptor(&self) -> ProviderDescriptor {
        self.forge_kind().descriptor()
    }

    /// Validate and normalize an instance hostname, origin, or resource URL.
    fn validate_hostname(&self, hostname: &str) -> Result<String, CoreError>;

    /// Validate token syntax (format check only, no network).
    fn validate_token(&self, token: &str) -> Result<(), CoreError>;

    /// Verify credentials and return authenticated identity, server version, and scopes.
    async fn fetch_authenticated_user(
        &self,
        req: &AuthVerifyRequest,
        cancel: &CancellationToken,
    ) -> Result<AuthenticatedAccountInfo, CoreError>;

    /// Fetch notifications for an enrolled account.
    async fn list_notifications(
        &self,
        account: &Account,
        auth: &ResolvedAuth,
        options: &ListNotificationsOptions,
        cancel: &CancellationToken,
    ) -> Result<ListNotificationsOutcome, CoreError>;

    /// Enrich notifications with detailed metadata (e.g., GitHub GraphQL/REST).
    ///
    /// Contract:
    /// - Must preserve input order and length.
    /// - Failed individual enrichments must leave `subject.enriched == false` so cache retries them.
    async fn enrich_notifications(
        &self,
        _account: &Account,
        _auth: &ResolvedAuth,
        notifications: Vec<Notification>,
        _cancel: &CancellationToken,
    ) -> Result<Vec<Notification>, CoreError> {
        Ok(notifications)
    }

    /// Mark one or more notifications as read by ID with per-item partial settlement.
    async fn mark_as_read(
        &self,
        account: &Account,
        auth: &ResolvedAuth,
        notification_ids: &[String],
        cancel: &CancellationToken,
    ) -> Vec<ActionOutcome>;

    /// Context-aware variant of [`Self::mark_as_read`] carrying full [`Notification`] metadata
    /// (for adapters such as GitCode that require repository ownership for server-side read calls).
    /// Defaults to delegating to [`Self::mark_as_read`].
    async fn mark_notifications_read(
        &self,
        account: &Account,
        auth: &ResolvedAuth,
        notifications: &[Notification],
        cancel: &CancellationToken,
    ) -> Vec<ActionOutcome> {
        let ids: Vec<String> = notifications.iter().map(|n| n.id.clone()).collect();
        self.mark_as_read(account, auth, &ids, cancel).await
    }

    /// Mark one or more notifications as done/archived/resolved by ID.
    async fn mark_as_done(
        &self,
        account: &Account,
        auth: &ResolvedAuth,
        notification_ids: &[String],
        cancel: &CancellationToken,
    ) -> Vec<ActionOutcome>;

    /// Context-aware variant of [`Self::mark_as_done`] carrying full [`Notification`] metadata.
    /// Defaults to delegating to [`Self::mark_as_done`].
    async fn mark_notifications_done(
        &self,
        account: &Account,
        auth: &ResolvedAuth,
        notifications: &[Notification],
        cancel: &CancellationToken,
    ) -> Vec<ActionOutcome> {
        let ids: Vec<String> = notifications.iter().map(|n| n.id.clone()).collect();
        self.mark_as_done(account, auth, &ids, cancel).await
    }

    /// Explicitly resolve a remote issue/alert (business-state mutation, e.g., Sentry Resolve).
    ///
    /// Strictly opt-in: never triggered implicitly by `open_notification` or global `mark_all(done)`.
    async fn resolve_notifications(
        &self,
        _account: &Account,
        _auth: &ResolvedAuth,
        notifications: &[Notification],
        _cancel: &CancellationToken,
    ) -> Vec<ActionOutcome> {
        let ids: Vec<String> = notifications.iter().map(|n| n.id.clone()).collect();
        ActionOutcome::all_failed(
            &ids,
            &CoreError::unsupported("remote resolve is not supported by this provider"),
        )
    }

    /// Unsubscribe / ignore a notification thread.
    async fn unsubscribe(
        &self,
        account: &Account,
        auth: &ResolvedAuth,
        notification_id: &str,
        cancel: &CancellationToken,
    ) -> Result<(), CoreError>;

    /// Resolve a notification's browser/shareable web URL.
    async fn resolve_notification_url(
        &self,
        account: &Account,
        auth: &ResolvedAuth,
        notification: &Notification,
        intent: UrlResolveIntent,
        cancel: &CancellationToken,
    ) -> Result<Url, CoreError>;

    /// Compute standard web UI URLs for an account.
    fn account_web_urls(&self, account: &Account) -> AccountWebUrls;
}

/// Runtime registry mapping `ForgeKind` to concrete `ForgeAdapter` implementations.
#[derive(Clone, Default)]
pub struct AdapterRegistry {
    adapters: HashMap<ForgeKind, Arc<dyn ForgeAdapter>>,
}

impl std::fmt::Debug for AdapterRegistry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let keys: Vec<ForgeKind> = self.adapters.keys().copied().collect();
        f.debug_struct("AdapterRegistry")
            .field("forges", &keys)
            .finish()
    }
}

impl AdapterRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    /// Register or replace an adapter for its `ForgeKind`.
    pub fn register(&mut self, adapter: Arc<dyn ForgeAdapter>) {
        self.adapters.insert(adapter.forge_kind(), adapter);
    }

    /// Look up an adapter by `ForgeKind`.
    pub fn get(&self, forge: ForgeKind) -> Result<Arc<dyn ForgeAdapter>, CoreError> {
        self.adapters.get(&forge).cloned().ok_or_else(|| {
            CoreError::not_found(format!("no adapter registered for provider '{forge}'"))
        })
    }

    /// List registered provider kinds in canonical display order.
    pub fn registered_forges(&self) -> Vec<ForgeKind> {
        ForgeKind::ALL
            .into_iter()
            .filter(|k| self.adapters.contains_key(k))
            .collect()
    }

    /// List self-describing [`ProviderDescriptor`]s for all registered adapters in canonical order.
    pub fn descriptors(&self) -> Vec<ProviderDescriptor> {
        self.registered_forges()
            .into_iter()
            .filter_map(|k| self.adapters.get(&k).map(|a| a.descriptor()))
            .collect()
    }
}
