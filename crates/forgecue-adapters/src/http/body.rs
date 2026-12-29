//! Bounded streaming response body readers protecting against OOM / gzip-bomb DoS.

use forgecue_models::{CoreError, ErrorKind};
use reqwest::Response;
use serde::de::DeserializeOwned;
use tokio_util::sync::CancellationToken;

use super::error::sanitize_reqwest_error;

/// Safety ceiling for paginated notification list and GraphQL enrichment responses (16 MiB).
pub const MAX_LIST_JSON_BYTES: usize = 16 * 1024 * 1024;
/// Safety ceiling for user profile, version, OAuth, and single-resource JSON responses (1 MiB).
pub const MAX_METADATA_JSON_BYTES: usize = 1024 * 1024;
/// Safety ceiling for HTTP error body sniffing (64 KiB).
pub const MAX_ERROR_JSON_BYTES: usize = 64 * 1024;

/// Stream raw response bytes enforcing a hard byte ceiling (`max_bytes`)
/// to prevent OOM / compressed-body expansion DoS, with cooperative cancellation.
pub async fn read_bytes_bounded(
    mut resp: Response,
    max_bytes: usize,
    label: &str,
    cancel: &CancellationToken,
) -> Result<Vec<u8>, CoreError> {
    if let Some(cl) = resp.content_length()
        && cl > max_bytes as u64
    {
        return Err(CoreError::new(
            ErrorKind::Unknown,
            format!("{label} response exceeded {max_bytes}-byte safety limit"),
        ));
    }

    let initial_cap = resp
        .content_length()
        .and_then(|n| usize::try_from(n).ok())
        .map_or(4096, |n| n.min(max_bytes).min(64 * 1024));
    let mut buf = Vec::with_capacity(initial_cap);

    loop {
        let next_chunk = tokio::select! {
            () = cancel.cancelled() => return Err(CoreError::cancelled()),
            c = resp.chunk() => c,
        };
        match next_chunk {
            Ok(Some(chunk)) => {
                if buf.len().saturating_add(chunk.len()) > max_bytes {
                    return Err(CoreError::new(
                        ErrorKind::Unknown,
                        format!("{label} response exceeded {max_bytes}-byte safety limit"),
                    ));
                }
                buf.extend_from_slice(&chunk);
            }
            Ok(None) => break,
            Err(err) => {
                return Err(CoreError::new(
                    ErrorKind::Network,
                    sanitize_reqwest_error(&err),
                ));
            }
        }
    }

    Ok(buf)
}

/// Stream and deserialize a JSON response body enforcing a hard byte ceiling (`max_bytes`)
/// to prevent OOM / compressed-body expansion DoS, and never echoing request URLs in errors.
pub async fn read_json_bounded<T: DeserializeOwned>(
    resp: Response,
    max_bytes: usize,
    label: &str,
    cancel: &CancellationToken,
) -> Result<T, CoreError> {
    let buf = read_bytes_bounded(resp, max_bytes, label, cancel).await?;
    serde_json::from_slice(&buf).map_err(|e| {
        CoreError::new(
            ErrorKind::Unknown,
            format!("invalid {label} JSON payload: {e}"),
        )
    })
}

/// Read an optional JSON error body without swallowing cooperative cancellation.
pub async fn read_error_json_or_cancel<T: DeserializeOwned>(
    resp: Response,
    max_bytes: usize,
    label: &str,
    cancel: &CancellationToken,
) -> Result<Option<T>, CoreError> {
    match read_json_bounded::<T>(resp, max_bytes, label, cancel).await {
        Ok(val) => Ok(Some(val)),
        Err(err) if err.is_cancelled() => Err(err),
        Err(_) => Ok(None),
    }
}
