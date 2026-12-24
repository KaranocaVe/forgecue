//! `ForgeAdapter` contract and extensible `AdapterRegistry`.

use std::collections::HashMap;
use std::sync::Arc;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use forgecue_models::{
    Account, AuthMethod, AuthenticatedUser, CoreError, ForgeKind, GitHubCliIdentity, Notification,
    PlatformKind,
};
use secrecy::SecretString;
use tokio_util::sync::CancellationToken;
use url::Url;

/// Resolved credential material passed into adapter operations (never logged or persisted).
#[derive(Clone)]
pub enum ResolvedAuth {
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
    /// Forge returned HTTP 304 Not Modified; existing cached list remains authoritative.
    NotModified {
        etag: Option<String>,
        last_modified: Option<String>,
        poll_interval_secs: Option<u64>,
        rate_limit_reset_at: Option<DateTime<Utc>>,
    },
    /// Fresh notification list fetched from forge.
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
}

/// Standard web UI shortcuts for an enrolled account.
#[derive(Debug, Clone)]
pub struct AccountWebUrls {
    pub profile: Url,
    pub settings: Url,
    pub issues: Url,
    pub pull_requests: Url,
    pub notifications: Url,
    pub pat_settings: Url,
}

/// Contract implemented by every Git forge adapter (GitHub, GitLab, Gitea/Forgejo, Bitbucket,
/// or custom third-party adapters registered via the SDK).
#[async_trait]
pub trait ForgeAdapter: Send + Sync {
    /// Canonical forge identifier.
    fn forge_kind(&self) -> ForgeKind;

    /// Validate and normalize an instance hostname/origin.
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

    /// Mark one or more notifications as read with per-item partial settlement.
    async fn mark_as_read(
        &self,
        account: &Account,
        auth: &ResolvedAuth,
        notification_ids: &[String],
        cancel: &CancellationToken,
    ) -> Vec<ActionOutcome>;

    /// Mark one or more notifications as done (if supported; callers check capabilities or handle fallback).
    async fn mark_as_done(
        &self,
        account: &Account,
        auth: &ResolvedAuth,
        notification_ids: &[String],
        cancel: &CancellationToken,
    ) -> Vec<ActionOutcome>;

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
            CoreError::not_found(format!("no adapter registered for forge '{forge}'"))
        })
    }

    /// List registered forge kinds.
    pub fn registered_forges(&self) -> Vec<ForgeKind> {
        self.adapters.keys().copied().collect()
    }
}
