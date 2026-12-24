//! FFI error mapping — translates structured Core errors across the UniFFI boundary.

use forgecue::{ErrorInfo, ErrorKind, ForgeCueError};

/// Structured error mapped across the FFI boundary (localized by native frontends using `kind`).
#[derive(Debug, thiserror::Error, uniffi::Error)]
pub enum FfiError {
    #[error("[{kind}] {message}")]
    Core {
        kind: String,
        message: String,
        http_status: Option<u16>,
        retry_after_secs: Option<u64>,
        sso_required: bool,
    },
    #[error("Invalid input: {message}")]
    InvalidInput { message: String },
    #[error("Operation cancelled")]
    Cancelled,
    #[error("Engine is not running")]
    NotRunning,
}

impl From<ForgeCueError> for FfiError {
    fn from(err: ForgeCueError) -> Self {
        match err.kind {
            ErrorKind::Cancelled => Self::Cancelled,
            ErrorKind::NotRunning => Self::NotRunning,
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

#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiErrorInfo {
    pub kind: String,
    pub message: String,
    pub http_status: Option<u16>,
    pub retry_after_secs: Option<u64>,
    pub sso_required: bool,
}

impl From<&ErrorInfo> for FfiErrorInfo {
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

pub(crate) fn encode_json<T: serde::Serialize>(
    value: &T,
    pretty: bool,
    label: &str,
) -> Result<String, FfiError> {
    let res = if pretty {
        serde_json::to_string_pretty(value)
    } else {
        serde_json::to_string(value)
    };
    res.map_err(|e| FfiError::Core {
        kind: ErrorKind::Unknown.to_string(),
        message: format!("failed to serialize {label}: {e}"),
        http_status: None,
        retry_after_secs: None,
        sso_required: false,
    })
}
