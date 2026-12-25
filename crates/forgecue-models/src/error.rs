//! Structured error classification for ForgeCue Core and SDK.
//!
//! Core returns structured error kinds and parameters rather than pre-localized
//! UI strings so native frontends can localize messages accurately.

use std::fmt;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// High-level error category aligned with Gitify error states and Core invariants.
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
    /// Whether this error is generally recoverable by the user or automatic retry.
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

    /// Whether this error represents a transport/connectivity problem.
    pub const fn is_transport(self) -> bool {
        matches!(self, Self::Network | Self::Offline)
    }
}

impl fmt::Display for ErrorKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let label = match self {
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
        };
        f.write_str(label)
    }
}

/// Sanitized, serializable error descriptor stored on account/action state snapshots.
///
/// Guaranteed never to contain tokens, `Authorization` headers, or sensitive bodies.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ErrorInfo {
    pub kind: ErrorKind,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub http_status: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub retry_after_secs: Option<u64>,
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
#[derive(Debug, Error, Clone)]
#[error("[{kind}] {message}")]
pub struct CoreError {
    pub kind: ErrorKind,
    pub message: String,
    pub http_status: Option<u16>,
    pub retry_after: Option<Duration>,
    pub sso_required: bool,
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

    pub fn validation(message: impl Into<String>) -> Self {
        Self::new(ErrorKind::Validation, message)
    }

    pub fn not_found(message: impl Into<String>) -> Self {
        Self::new(ErrorKind::NotFound, message)
    }

    pub fn persistence(message: impl Into<String>) -> Self {
        Self::new(ErrorKind::Persistence, message)
    }

    pub fn cancelled() -> Self {
        Self::new(ErrorKind::Cancelled, "operation cancelled")
    }

    pub fn not_running() -> Self {
        Self::new(ErrorKind::NotRunning, "engine is not running")
    }

    pub fn unsupported(message: impl Into<String>) -> Self {
        Self::new(ErrorKind::UnsupportedCapability, message)
    }
}

/// Which notification action failed for a given notification.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NotificationActionKind {
    MarkAsRead,
    MarkAsDone,
    Resolve,
    Unsubscribe,
}

/// Session-local failure recorded for an individual notification action.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActionFailure {
    pub account_id: String,
    pub notification_id: String,
    pub action: NotificationActionKind,
    pub error: ErrorInfo,
}
