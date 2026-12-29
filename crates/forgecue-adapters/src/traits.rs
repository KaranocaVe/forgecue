//! `ForgeAdapter` contract and extensible `AdapterRegistry`.

use std::collections::HashMap;
use std::sync::Arc;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use forgecue_models::{
    Account, AccountDeliveryPolicy, AuthMethod, AuthenticatedUser, CoreError, DoneSemantics,
    ForgeCapabilities, ForgeKind, GitHubCliIdentity, Notification, OAuthScopeStatus, PlatformKind,
    ProviderDescriptor, ReadStateOwnership,
};
use secrecy::SecretString;
use serde::{Deserialize, Serialize};
use tokio_util::sync::CancellationToken;
use url::Url;

/// Resolved credential material passed into adapter operations (never logged or persisted).
#[non_exhaustive]
#[derive(Clone)]
pub enum ResolvedAuth {
    /// Unauthenticated public access (e.g., public Atom/RSS feeds or public ntfy topics).
    None,
    /// Bearer / header access token or API key.
    Token(SecretString),
    /// HTTP Basic Auth username + secret token/password.
    Basic {
        /// Username or email.
        username: String,
        /// Secret password or API token.
        token: SecretString,
    },
    /// Dynamically resolved GitHub CLI (`gh`) identity.
    GitHubCli {
        /// Optional pinned CLI account or environment variable selector.
        identity: Option<GitHubCliIdentity>,
    },
    /// Secret-bearing resource URL (e.g. a private feed URL with `?token=...`) paired with an
    /// optional underlying auth mechanism so tokenized URLs are never persisted in `Account.hostname`.
    WithResourceUrl {
        /// Full resource URL containing secret query/path components (never logged or persisted).
        url: SecretString,
        /// Underlying HTTP authentication credentials (`None`, `Token`, or `Basic`).
        auth: Box<ResolvedAuth>,
    },
}

impl ResolvedAuth {
    /// Return the secret-bearing resource URL if wrapped in [`Self::WithResourceUrl`].
    pub const fn resource_url(&self) -> Option<&SecretString> {
        match self {
            Self::WithResourceUrl { url, .. } => Some(url),
            _ => None,
        }
    }

    /// Unwrap any [`Self::WithResourceUrl`] layer and return the underlying HTTP authentication.
    pub fn inner_auth(&self) -> &Self {
        match self {
            Self::WithResourceUrl { auth, .. } => auth.inner_auth(),
            other => other,
        }
    }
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
            Self::WithResourceUrl { auth, .. } => f
                .debug_struct("ResolvedAuth::WithResourceUrl")
                .field("url", &"[REDACTED]")
                .field("auth", auth)
                .finish(),
        }
    }
}

/// Parameters for enrolling/verifying an account before persistence.
#[derive(Clone)]
pub struct AuthVerifyRequest {
    /// Target notification source provider.
    pub forge: ForgeKind,
    /// Normalized instance hostname, base URL, or resource URL.
    pub hostname: String,
    /// Authentication method being verified.
    pub method: AuthMethod,
    /// Resolved credential material (never logged).
    pub auth: ResolvedAuth,
    /// Optional public OAuth App client ID.
    pub client_id: Option<String>,
}

impl std::fmt::Debug for AuthVerifyRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AuthVerifyRequest")
            .field("forge", &self.forge)
            .field(
                "hostname",
                &forgecue_models::account::redact_hostname_for_display(&self.hostname),
            )
            .field("method", &self.method)
            .field("auth", &self.auth)
            .field("client_id", &self.client_id)
            .finish()
    }
}

/// Identity & server metadata returned by `fetch_authenticated_user`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthenticatedAccountInfo {
    /// Authenticated user profile.
    pub user: AuthenticatedUser,
    /// Detected deployment flavor.
    pub platform: PlatformKind,
    /// Optional server version string.
    pub version: Option<String>,
    /// Granted OAuth/API scopes reported by the server.
    pub scopes: Vec<String>,
    /// Resolved GitHub CLI identity when enrolling via `gh`.
    pub resolved_cli_identity: Option<GitHubCliIdentity>,
}

/// Query & conditional request options for `list_notifications`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListNotificationsOptions {
    /// Paginate across all available pages (up to `max_pages`).
    pub fetch_all_pages: bool,
    /// Include already-read notifications if supported by the source.
    pub fetch_read: bool,
    /// Restrict to participating threads where supported.
    pub participating: bool,
    /// Upper page bound per sync cycle.
    pub max_pages: u32,
    /// Conditional `If-None-Match` ETag header from the previous sync.
    pub if_none_match: Option<String>,
    /// Conditional `If-Modified-Since` header from the previous sync.
    pub if_modified_since: Option<String>,
}

/// Output of `list_notifications` supporting HTTP 304 Not Modified conditional responses.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ListNotificationsOutcome {
    /// Source returned HTTP 304 Not Modified; existing cached list remains authoritative.
    NotModified {
        /// Updated or preserved ETag header.
        etag: Option<String>,
        /// Updated or preserved Last-Modified header.
        last_modified: Option<String>,
        /// Server-requested minimum polling interval in seconds.
        poll_interval_secs: Option<u64>,
        /// Rate-limit reset timestamp if quota is exhausted.
        rate_limit_reset_at: Option<DateTime<Utc>>,
    },
    /// Fresh notification list fetched from source.
    Fetched {
        /// Newly fetched notification items.
        notifications: Vec<Notification>,
        /// ETag header for subsequent conditional requests.
        etag: Option<String>,
        /// Last-Modified header for subsequent conditional requests.
        last_modified: Option<String>,
        /// Server-requested minimum polling interval in seconds.
        poll_interval_secs: Option<u64>,
        /// Rate-limit reset timestamp if quota is exhausted.
        rate_limit_reset_at: Option<DateTime<Utc>>,
        /// Whether SAML/SSO authorization is required for one or more organizations.
        sso_required: bool,
    },
}

impl ListNotificationsOutcome {
    /// Convenience constructor for a fetched notification batch with no conditional cache headers.
    #[must_use]
    pub const fn fetched(notifications: Vec<Notification>) -> Self {
        Self::Fetched {
            notifications,
            etag: None,
            last_modified: None,
            poll_interval_secs: None,
            rate_limit_reset_at: None,
            sso_required: false,
        }
    }
}

/// Intent when resolving a notification's web URL.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UrlResolveIntent {
    /// Opening in user's browser (GitHub attaches `notification_referrer_id`; falls back on error).
    Open,
    /// Copying a clean shareable link (strips `notification_referrer_id`; propagates errors).
    Copy,
}

/// Per-notification outcome for bulk operations (partial-settlement semantics).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActionOutcome {
    /// Target notification ID.
    pub notification_id: String,
    /// Settlement result (`Ok(())` or sanitized [`CoreError`]).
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
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccountWebUrls {
    /// User profile page URL.
    pub profile: Option<Url>,
    /// Account settings page URL.
    pub settings: Option<Url>,
    /// Assigned/created issues page URL.
    pub issues: Option<Url>,
    /// Pull requests / merge requests page URL.
    pub pull_requests: Option<Url>,
    /// Web inbox / notifications page URL.
    pub notifications: Option<Url>,
    /// Personal access token management page URL.
    pub pat_settings: Option<Url>,
}

/// Contract implemented by every notification source adapter (Git forges, code review,
/// issue trackers, communities, observability queues, push relays, feeds, or custom
/// third-party adapters registered via the SDK).
#[async_trait]
pub trait ForgeAdapter: Send + Sync {
    /// Canonical provider identifier (built-in variant or [`ForgeKind::Custom`]).
    fn forge_kind(&self) -> ForgeKind;

    /// Self-describing provider metadata used by SDK, CLI, FFI, and native enrollment UIs.
    fn descriptor(&self) -> ProviderDescriptor {
        self.forge_kind().descriptor()
    }

    /// Runtime capabilities for an enrolled account (dynamically queried by Core for
    /// enrichment, read-state ownership, done semantics, remote resolve, and unsubscription).
    ///
    /// Custom adapters automatically inherit capabilities from [`Self::descriptor()`], and may
    /// override this method for version- or instance-specific capabilities (e.g. enabling
    /// `detailed_enrichment` or `participating_filter`).
    fn capabilities(&self, account: &Account) -> ForgeCapabilities {
        if self.forge_kind().is_custom() {
            self.descriptor().default_capabilities()
        } else {
            account.capabilities()
        }
    }

    /// Default badge & OS notification delivery policy for accounts enrolled on this adapter.
    fn default_delivery_policy(&self) -> AccountDeliveryPolicy {
        AccountDeliveryPolicy::default_for(&self.forge_kind())
    }

    /// Evaluate granted API scopes for an account enrolled on this adapter.
    fn evaluate_scopes(&self, account: &Account) -> OAuthScopeStatus {
        account.scope_status()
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

    /// Enrich notifications with detailed metadata (e.g., GitHub GraphQL/REST or custom enrichers).
    ///
    /// Invoked by Core whenever `detailed_notifications` is enabled AND
    /// `adapter.capabilities(account).detailed_enrichment == true`.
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
    ///
    /// Defaults to succeeding locally for [`ReadStateOwnership::LocalWatermark`] adapters and
    /// returning [`ErrorKind::UnsupportedCapability`](forgecue_models::ErrorKind::UnsupportedCapability)
    /// for server-owned adapters that do not implement ID-based mark-as-read.
    async fn mark_as_read(
        &self,
        account: &Account,
        _auth: &ResolvedAuth,
        notification_ids: &[String],
        _cancel: &CancellationToken,
    ) -> Vec<ActionOutcome> {
        if self.capabilities(account).read_state_ownership == ReadStateOwnership::LocalWatermark {
            ActionOutcome::all_ok(notification_ids)
        } else {
            ActionOutcome::all_failed(
                notification_ids,
                &CoreError::unsupported(format!(
                    "mark_as_read is not supported by {}",
                    self.forge_kind().display_name()
                )),
            )
        }
    }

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

    /// Mark one or more notifications as done/archived/dismissed/deleted by ID.
    ///
    /// Default behavior derives from [`ForgeCapabilities::done_semantics`]:
    /// - [`DoneSemantics::LocalDismiss`] → local no-op success (`CoreEngine` persists watermarks).
    /// - [`DoneSemantics::None`] → delegates to [`Self::mark_as_read`].
    /// - Otherwise → returns `UnsupportedCapability` unless overridden by the adapter.
    async fn mark_as_done(
        &self,
        account: &Account,
        auth: &ResolvedAuth,
        notification_ids: &[String],
        cancel: &CancellationToken,
    ) -> Vec<ActionOutcome> {
        match self.capabilities(account).done_semantics {
            DoneSemantics::LocalDismiss => ActionOutcome::all_ok(notification_ids),
            DoneSemantics::None => {
                self.mark_as_read(account, auth, notification_ids, cancel)
                    .await
            }
            _ => ActionOutcome::all_failed(
                notification_ids,
                &CoreError::unsupported(format!(
                    "mark_as_done is not supported by {}",
                    self.forge_kind().display_name()
                )),
            ),
        }
    }

    /// Context-aware variant of [`Self::mark_as_done`] carrying full [`Notification`] metadata.
    ///
    /// Delegates to [`Self::mark_notifications_read`] when [`DoneSemantics::None`], otherwise
    /// delegates to [`Self::mark_as_done`].
    async fn mark_notifications_done(
        &self,
        account: &Account,
        auth: &ResolvedAuth,
        notifications: &[Notification],
        cancel: &CancellationToken,
    ) -> Vec<ActionOutcome> {
        if self.capabilities(account).done_semantics == DoneSemantics::None {
            self.mark_notifications_read(account, auth, notifications, cancel)
                .await
        } else {
            let ids: Vec<String> = notifications.iter().map(|n| n.id.clone()).collect();
            self.mark_as_done(account, auth, &ids, cancel).await
        }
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
        _account: &Account,
        _auth: &ResolvedAuth,
        _notification_id: &str,
        _cancel: &CancellationToken,
    ) -> Result<(), CoreError> {
        Err(CoreError::unsupported(format!(
            "unsubscribe is not supported by {}",
            self.forge_kind().display_name()
        )))
    }

    /// Resolve a notification's browser/shareable web URL.
    ///
    /// Defaults to returning `notification.subject.html_url` falling back to
    /// [`Notification::default_web_url`].
    async fn resolve_notification_url(
        &self,
        _account: &Account,
        _auth: &ResolvedAuth,
        notification: &Notification,
        _intent: UrlResolveIntent,
        _cancel: &CancellationToken,
    ) -> Result<Url, CoreError> {
        Ok(notification
            .subject
            .html_url
            .clone()
            .unwrap_or_else(|| notification.default_web_url()))
    }

    /// Compute standard web UI URLs for an account.
    fn account_web_urls(&self, account: &Account) -> AccountWebUrls;
}

/// Runtime registry mapping [`ForgeKind`] (built-in or [`ForgeKind::Custom`]) to concrete
/// [`ForgeAdapter`] implementations.
#[derive(Clone, Default)]
pub struct AdapterRegistry {
    adapters: HashMap<ForgeKind, Arc<dyn ForgeAdapter>>,
    custom_order: Vec<ForgeKind>,
}

impl std::fmt::Debug for AdapterRegistry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let keys = self.registered_forges();
        f.debug_struct("AdapterRegistry")
            .field("forges", &keys)
            .finish()
    }
}

impl AdapterRegistry {
    /// Construct an empty adapter registry.
    pub fn new() -> Self {
        Self::default()
    }

    /// Register or replace an adapter for its [`ForgeKind`].
    pub fn register(&mut self, adapter: Arc<dyn ForgeAdapter>) {
        let kind = adapter.forge_kind();
        if kind.is_custom() && !self.adapters.contains_key(&kind) {
            self.custom_order.push(kind.clone());
        }
        self.adapters.insert(kind, adapter);
    }

    /// Look up an adapter by [`ForgeKind`].
    pub fn get(&self, forge: &ForgeKind) -> Result<Arc<dyn ForgeAdapter>, CoreError> {
        self.adapters.get(forge).cloned().ok_or_else(|| {
            CoreError::not_found(format!("no adapter registered for provider '{forge}'"))
        })
    }

    /// Look up a single registered adapter's [`ProviderDescriptor`].
    pub fn descriptor(&self, forge: &ForgeKind) -> Option<ProviderDescriptor> {
        self.adapters.get(forge).map(|a| a.descriptor())
    }

    /// List registered provider kinds (built-ins in canonical display order, then custom adapters
    /// in registration order).
    pub fn registered_forges(&self) -> Vec<ForgeKind> {
        let mut out: Vec<ForgeKind> = ForgeKind::ALL
            .iter()
            .filter(|k| self.adapters.contains_key(*k))
            .cloned()
            .collect();
        for custom in &self.custom_order {
            if self.adapters.contains_key(custom) {
                out.push(custom.clone());
            }
        }
        out
    }

    /// List self-describing [`ProviderDescriptor`]s for all registered adapters (built-in + custom).
    pub fn descriptors(&self) -> Vec<ProviderDescriptor> {
        self.registered_forges()
            .into_iter()
            .filter_map(|k| self.adapters.get(&k).map(|a| a.descriptor()))
            .collect()
    }
}
