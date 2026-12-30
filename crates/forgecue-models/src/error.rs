//! Structured error classification for ForgeCue Core and SDK.
//!
//! Core returns structured error kinds and parameters rather than pre-localized
//! UI strings so native frontends can localize messages accurately.

use std::fmt;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// High-level error category aligned with Gitify error states and Core invariants.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ErrorKind {
    /// Credentials are invalid, revoked, expired, or undecryptable (HTTP 401).
    BadCredentials,
    /// Authenticated token lacks required API scopes (e.g., GitHub `notifications`).
    MissingScopes,
    /// Organization or enterprise IP allow-list blocked access.
    IpAllowlist,
    /// API rejected the action (HTTP 403, SSO required, or forbidden mutation).
    ActionForbidden,
    /// Primary or secondary API rate limit exceeded (HTTP 403/429).
    RateLimited,
    /// Transient transport, DNS, TLS, or 5xx network failure.
    Network,
    /// Device is reported offline.
    Offline,
    /// Operation was cooperatively cancelled.
    Cancelled,
    /// Configuration file is invalid, unreadable, or exceeded limits.
    ConfigInvalid,
    /// Configuration file is read-only or authored by a newer ForgeCue release.
    ConfigReadOnly,
    /// OS credential vault is unavailable and no explicit store was configured.
    CredentialStoreUnavailable,
    /// Requested entity (account, notification, adapter) does not exist.
    NotFound,
    /// Operation requires the engine to be running (or engine was shut down).
    NotRunning,
    /// Requested operation is unsupported by the forge or server version.
    UnsupportedCapability,
    /// SQLite persistence or migration failure.
    Persistence,
    /// Caller supplied invalid domain input (hostname, token, filter, URL).
    Validation,
    /// Unclassified unexpected error.
    Unknown,
}

impl ErrorKind {
    /// Canonical `SCREAMING_SNAKE_CASE` wire identifier matching Serde serialization.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::BadCredentials => "BAD_CREDENTIALS",
            Self::MissingScopes => "MISSING_SCOPES",
            Self::IpAllowlist => "IP_ALLOWLIST",
            Self::ActionForbidden => "ACTION_FORBIDDEN",
            Self::RateLimited => "RATE_LIMITED",
            Self::Network => "NETWORK",
            Self::Offline => "OFFLINE",
            Self::Cancelled => "CANCELLED",
            Self::ConfigInvalid => "CONFIG_INVALID",
            Self::ConfigReadOnly => "CONFIG_READ_ONLY",
            Self::CredentialStoreUnavailable => "CREDENTIAL_STORE_UNAVAILABLE",
            Self::NotFound => "NOT_FOUND",
            Self::NotRunning => "NOT_RUNNING",
            Self::UnsupportedCapability => "UNSUPPORTED_CAPABILITY",
            Self::Persistence => "PERSISTENCE",
            Self::Validation => "VALIDATION",
            Self::Unknown => "UNKNOWN",
        }
    }

    /// Whether this error is generally recoverable by user action or automatic retry.
    pub const fn is_recoverable(self) -> bool {
        matches!(
            self,
            Self::BadCredentials
                | Self::MissingScopes
                | Self::IpAllowlist
                | Self::RateLimited
                | Self::Network
                | Self::Offline
                | Self::Cancelled
                | Self::ConfigInvalid
                | Self::ConfigReadOnly
        )
    }

    /// Whether this error is transient and eligible for automatic retry/backoff.
    pub const fn is_retryable(self) -> bool {
        matches!(self, Self::Network | Self::RateLimited)
    }

    /// Whether this error indicates an authentication, authorization, or scope failure.
    pub const fn is_auth_error(self) -> bool {
        matches!(
            self,
            Self::BadCredentials | Self::MissingScopes | Self::IpAllowlist
        )
    }

    /// Whether this error represents a transport/connectivity problem.
    pub const fn is_transport(self) -> bool {
        matches!(self, Self::Network | Self::Offline)
    }
}

impl fmt::Display for ErrorKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Sanitized, serializable error descriptor stored on account/action state snapshots.
///
/// Guaranteed never to contain tokens, `Authorization` headers, or sensitive bodies.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ErrorInfo {
    /// Structured error classification.
    pub kind: ErrorKind,
    /// Sanitized diagnostic message.
    pub message: String,
    /// Optional upstream HTTP status code.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub http_status: Option<u16>,
    /// Optional server-advised retry delay in seconds.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub retry_after_secs: Option<u64>,
    /// True when the failure stems from GitHub SAML SSO enforcement.
    #[serde(default)]
    pub sso_required: bool,
}

impl ErrorInfo {
    /// Create a basic error descriptor.
    pub fn new(kind: ErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
            http_status: None,
            retry_after_secs: None,
            sso_required: false,
        }
    }

    /// Attach an HTTP status code.
    pub const fn with_status(mut self, status: u16) -> Self {
        self.http_status = Some(status);
        self
    }

    /// Attach a `Retry-After` hint in seconds.
    pub const fn with_retry_after(mut self, secs: u64) -> Self {
        self.retry_after_secs = Some(secs);
        self
    }

    /// Flag that this error resulted from SSO authorization enforcement.
    pub const fn with_sso_required(mut self, required: bool) -> Self {
        self.sso_required = required;
        self
    }
}

/// Primary Rust error type across ForgeCue Core and Public SDK.
///
/// By security design, `std::error::Error::source()` returns `None` because underlying
/// transport, keyring, and SQLite errors are sanitized at the boundary so raw URLs,
/// auth headers, or credentials can never escape through error chains.
#[non_exhaustive]
#[derive(Debug, Error, Clone, PartialEq, Eq)]
#[error("[{kind}] {message}")]
pub struct CoreError {
    /// Structured error classification.
    pub kind: ErrorKind,
    /// Sanitized diagnostic message (never contains tokens or auth headers).
    pub message: String,
    /// Optional upstream HTTP status code.
    pub http_status: Option<u16>,
    /// Optional server-instructed retry delay.
    pub retry_after: Option<Duration>,
    /// True when SSO authorization is required.
    pub sso_required: bool,
    /// Internal pagination indicator (page 2+ failures preserve `X-Poll-Interval`).
    #[doc(hidden)]
    pub is_page_error: bool,
}

impl CoreError {
    /// Construct a new error with kind and sanitized diagnostic message.
    pub fn new(kind: ErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
            http_status: None,
            retry_after: None,
            sso_required: false,
            is_page_error: false,
        }
    }

    /// Return the structured [`ErrorKind`].
    pub const fn kind(&self) -> ErrorKind {
        self.kind
    }

    /// Return the sanitized diagnostic message.
    pub fn message(&self) -> &str {
        &self.message
    }

    /// Return the optional HTTP status code associated with this error.
    pub const fn http_status(&self) -> Option<u16> {
        self.http_status
    }

    /// Return the optional server-instructed retry delay.
    pub const fn retry_after(&self) -> Option<Duration> {
        self.retry_after
    }

    /// Return whether SAML/SSO authorization is required.
    pub const fn sso_required(&self) -> bool {
        self.sso_required
    }

    /// Return whether this failure occurred on page 2+ after page 1 succeeded.
    pub const fn is_page_error(&self) -> bool {
        self.is_page_error
    }

    /// Return whether this error is transient and eligible for automatic retry/backoff.
    pub const fn is_retryable(&self) -> bool {
        self.kind.is_retryable()
    }

    /// Return whether this error represents cooperative cancellation.
    pub const fn is_cancelled(&self) -> bool {
        matches!(self.kind, ErrorKind::Cancelled)
    }

    /// Return whether this error indicates an authentication or scope problem.
    pub const fn is_auth_error(&self) -> bool {
        self.kind.is_auth_error()
    }

    /// Attach HTTP status code.
    pub const fn with_status(mut self, status: u16) -> Self {
        self.http_status = Some(status);
        self
    }

    /// Attach server-instructed retry delay.
    pub const fn with_retry_after(mut self, delay: Duration) -> Self {
        self.retry_after = Some(delay);
        self
    }

    /// Mark whether SSO authorization is required.
    pub const fn with_sso_required(mut self, required: bool) -> Self {
        self.sso_required = required;
        self
    }

    /// Mark whether this failure occurred on page 2+ after page 1 succeeded.
    ///
    /// Mid-pagination transport errors do not trigger aggressive fast-poll retries
    /// so server `X-Poll-Interval` rules are respected.
    pub const fn with_page_error(mut self, is_page_error: bool) -> Self {
        self.is_page_error = is_page_error;
        self
    }

    /// Convert to serializable snapshot metadata.
    pub fn to_info(&self) -> ErrorInfo {
        ErrorInfo {
            kind: self.kind,
            message: self.message.clone(),
            http_status: self.http_status,
            retry_after_secs: self.retry_after.map(|d| d.as_secs()),
            sso_required: self.sso_required,
        }
    }

    /// Construct a [`ErrorKind::Validation`] error.
    pub fn validation(message: impl Into<String>) -> Self {
        Self::new(ErrorKind::Validation, message)
    }

    /// Construct a [`ErrorKind::NotFound`] error.
    pub fn not_found(message: impl Into<String>) -> Self {
        Self::new(ErrorKind::NotFound, message)
    }

    /// Construct a [`ErrorKind::Persistence`] error.
    pub fn persistence(message: impl Into<String>) -> Self {
        Self::new(ErrorKind::Persistence, message)
    }

    /// Construct a [`ErrorKind::Cancelled`] error.
    pub fn cancelled() -> Self {
        Self::new(ErrorKind::Cancelled, "operation cancelled")
    }

    /// Construct a [`ErrorKind::NotRunning`] error.
    pub fn not_running() -> Self {
        Self::new(ErrorKind::NotRunning, "engine is not running")
    }

    /// Construct an [`ErrorKind::UnsupportedCapability`] error.
    pub fn unsupported(message: impl Into<String>) -> Self {
        Self::new(ErrorKind::UnsupportedCapability, message)
    }
}

/// Which notification action failed for a given notification.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NotificationActionKind {
    /// Mark notification thread as read.
    MarkAsRead,
    /// Mark notification thread as done / archive / dismiss / delete.
    MarkAsDone,
    /// Explicitly resolve a remote issue or alert (e.g., Sentry Resolve).
    Resolve,
    /// Unsubscribe / ignore a notification thread.
    Unsubscribe,
}

impl NotificationActionKind {
    /// Canonical `snake_case` wire identifier matching Serde serialization.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::MarkAsRead => "mark_as_read",
            Self::MarkAsDone => "mark_as_done",
            Self::Resolve => "resolve",
            Self::Unsubscribe => "unsubscribe",
        }
    }
}

impl fmt::Display for NotificationActionKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Session-local failure recorded for an individual notification action.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActionFailure {
    /// Account identifier string.
    pub account_id: String,
    /// Notification identifier string.
    pub notification_id: String,
    /// Action kind that failed.
    pub action: NotificationActionKind,
    /// Sanitized error details.
    pub error: ErrorInfo,
}

impl ActionFailure {
    /// Construct a new session-local action failure record.
    pub fn new(
        account_id: impl Into<String>,
        notification_id: impl Into<String>,
        action: NotificationActionKind,
        error: ErrorInfo,
    ) -> Self {
        Self {
            account_id: account_id.into(),
            notification_id: notification_id.into(),
            action,
            error,
        }
    }
}
