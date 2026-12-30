//! FFI error mapping — translates structured bridge errors across the UniFFI boundary.

use forgecue::ForgeCueError;
use forgecue_bridge::BridgeError;

pub use crate::types::FfiErrorInfo;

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

impl From<BridgeError> for FfiError {
    fn from(err: BridgeError) -> Self {
        match err {
            BridgeError::Core {
                kind,
                message,
                http_status,
                retry_after_secs,
                sso_required,
            } => Self::Core {
                kind,
                message,
                http_status,
                retry_after_secs,
                sso_required,
            },
            BridgeError::InvalidInput { message } => Self::InvalidInput { message },
            BridgeError::Cancelled { .. } => Self::Cancelled,
            BridgeError::NotRunning { .. } => Self::NotRunning,
        }
    }
}

impl From<ForgeCueError> for FfiError {
    fn from(err: ForgeCueError) -> Self {
        Self::from(BridgeError::from(err))
    }
}
