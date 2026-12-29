//! Structured bridge error types shared between `forgecue-ffi` and `forgecue-cabi`.

use std::fmt;

use forgecue::{ErrorInfo, ErrorKind, ForgeCueError};
use serde::{Deserialize, Serialize};

/// Sanitized diagnostic error info embedded inside snapshots, state events, and action reports.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BridgeErrorInfo {
    pub kind: String,
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub http_status: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retry_after_secs: Option<u64>,
    pub sso_required: bool,
}

impl From<&ErrorInfo> for BridgeErrorInfo {
    fn from(e: &ErrorInfo) -> Self {
        Self {
            kind: e.kind.to_string(),
            message: e.message.clone(),
            http_status: e.http_status,
            retry_after_secs: e.retry_after_secs,
            sso_required: e.sso_required,
        }
    }
}

impl From<&ForgeCueError> for BridgeErrorInfo {
    fn from(e: &ForgeCueError) -> Self {
        Self {
            kind: e.kind.to_string(),
            message: e.message.clone(),
            http_status: e.http_status,
            retry_after_secs: e.retry_after.map(|d| d.as_secs()),
            sso_required: e.sso_required,
        }
    }
}

/// Structured bridge error mapped identically across UniFFI (`FfiError`) and C99 ABI (`CabiError`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BridgeError {
    Core {
        kind: String,
        message: String,
        http_status: Option<u16>,
        retry_after_secs: Option<u64>,
        sso_required: bool,
    },
    InvalidInput {
        message: String,
    },
    Cancelled {
        message: String,
    },
    NotRunning {
        message: String,
    },
}

impl BridgeError {
    pub fn core(kind: ErrorKind, message: impl Into<String>) -> Self {
        Self::Core {
            kind: kind.to_string(),
            message: message.into(),
            http_status: None,
            retry_after_secs: None,
            sso_required: false,
        }
    }

    pub fn invalid_input(message: impl Into<String>) -> Self {
        Self::InvalidInput {
            message: message.into(),
        }
    }

    pub fn not_running() -> Self {
        Self::NotRunning {
            message: "Engine is not running".to_string(),
        }
    }

    /// Canonical wire error code shared by C-ABI JSON errors and cross-layer parity checks.
    pub const fn code(&self) -> &'static str {
        match self {
            Self::Core { .. } => "core",
            Self::InvalidInput { .. } => "invalid_input",
            Self::Cancelled { .. } => "cancelled",
            Self::NotRunning { .. } => "not_running",
        }
    }

    /// Canonical screaming-snake-case `ErrorKind` label.
    pub fn kind_str(&self) -> &str {
        match self {
            Self::Core { kind, .. } => kind.as_str(),
            Self::InvalidInput { .. } => "VALIDATION",
            Self::Cancelled { .. } => "CANCELLED",
            Self::NotRunning { .. } => "NOT_RUNNING",
        }
    }

    pub fn message(&self) -> &str {
        match self {
            Self::Core { message, .. }
            | Self::InvalidInput { message }
            | Self::Cancelled { message }
            | Self::NotRunning { message } => message.as_str(),
        }
    }

    pub fn to_error_info(&self) -> BridgeErrorInfo {
        match self {
            Self::Core {
                kind,
                message,
                http_status,
                retry_after_secs,
                sso_required,
            } => BridgeErrorInfo {
                kind: kind.clone(),
                message: message.clone(),
                http_status: *http_status,
                retry_after_secs: *retry_after_secs,
                sso_required: *sso_required,
            },
            Self::InvalidInput { message } => BridgeErrorInfo {
                kind: ErrorKind::Validation.to_string(),
                message: message.clone(),
                http_status: None,
                retry_after_secs: None,
                sso_required: false,
            },
            Self::Cancelled { message } => BridgeErrorInfo {
                kind: ErrorKind::Cancelled.to_string(),
                message: message.clone(),
                http_status: None,
                retry_after_secs: None,
                sso_required: false,
            },
            Self::NotRunning { message } => BridgeErrorInfo {
                kind: ErrorKind::NotRunning.to_string(),
                message: message.clone(),
                http_status: None,
                retry_after_secs: None,
                sso_required: false,
            },
        }
    }
}

impl fmt::Display for BridgeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Core { kind, message, .. } => write!(f, "[{kind}] {message}"),
            Self::InvalidInput { message } => write!(f, "Invalid input: {message}"),
            Self::Cancelled { .. } => f.write_str("Operation cancelled"),
            Self::NotRunning { .. } => f.write_str("Engine is not running"),
        }
    }
}

impl std::error::Error for BridgeError {}

impl From<ForgeCueError> for BridgeError {
    fn from(err: ForgeCueError) -> Self {
        match err.kind {
            ErrorKind::Cancelled => Self::Cancelled {
                message: err.message,
            },
            ErrorKind::NotRunning => Self::NotRunning {
                message: err.message,
            },
            ErrorKind::Validation => Self::InvalidInput {
                message: err.message,
            },
            kind => Self::Core {
                kind: kind.to_string(),
                message: err.message,
                http_status: err.http_status,
                retry_after_secs: err.retry_after.map(|d| d.as_secs()),
                sso_required: err.sso_required,
            },
        }
    }
}

/// Encode a serializable value to compact or pretty JSON, surfacing errors via [`BridgeError`].
pub fn encode_json<T: Serialize>(
    value: &T,
    pretty: bool,
    label: &str,
) -> Result<String, BridgeError> {
    let res = if pretty {
        serde_json::to_string_pretty(value)
    } else {
        serde_json::to_string(value)
    };
    res.map_err(|e| {
        BridgeError::core(
            ErrorKind::Unknown,
            format!("failed to serialize {label}: {e}"),
        )
    })
}
