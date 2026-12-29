//! Sanitized HTTP status and transport error classification.

use std::time::Duration;

use chrono::Utc;
use forgecue_models::{CoreError, ErrorKind};
use reqwest::StatusCode;
use reqwest::header::{HeaderMap, RETRY_AFTER};

use super::headers::{MAX_RETRY_AFTER_SECS, parse_rate_limit_reset, parse_retry_after};

const MAX_REMOTE_ERROR_CHARS: usize = 256;

/// Sanitize untrusted remote error text before embedding in `CoreError.message`.
pub fn sanitize_remote_message(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .take(MAX_REMOTE_ERROR_CHARS)
        .collect();
    cleaned.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Uniform HTTP status -> `CoreError` classification across all forges.
///
/// Never embeds request headers or echoed secrets in the error message.
/// Only attaches `X-RateLimit-Reset` as `retry_after` when actually rate-limited (never on
/// healthy-quota `500`/`404`/`403` errors).
pub fn classify_http_error(
    forge_label: &str,
    status: StatusCode,
    headers: &HeaderMap,
    sanitized_reason: Option<&str>,
) -> CoreError {
    let msg_lower = sanitized_reason.unwrap_or_default().to_ascii_lowercase();
    let code = status.as_u16();
    let quota_exhausted = headers
        .get("x-ratelimit-remaining")
        .or_else(|| headers.get("ratelimit-remaining"))
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.trim() == "0");

    let mut err = match status {
        StatusCode::UNAUTHORIZED => CoreError::new(
            ErrorKind::BadCredentials,
            format!("{forge_label} rejected credentials (HTTP 401)"),
        ),
        StatusCode::TOO_MANY_REQUESTS => CoreError::new(
            ErrorKind::RateLimited,
            format!("{forge_label} API rate limit exceeded (HTTP 429)"),
        ),
        StatusCode::FORBIDDEN => {
            if msg_lower.contains("missing the 'notifications' scope")
                || msg_lower.contains("insufficient_scope")
            {
                CoreError::new(
                    ErrorKind::MissingScopes,
                    format!("{forge_label} token is missing required notification scopes"),
                )
            } else if msg_lower.contains("rate limit")
                || quota_exhausted
                || headers.contains_key(RETRY_AFTER)
            {
                CoreError::new(
                    ErrorKind::RateLimited,
                    format!("{forge_label} API rate limit exceeded (HTTP 403)"),
                )
            } else if msg_lower.contains("ip allow list") || msg_lower.contains("ip allowlist") {
                CoreError::new(
                    ErrorKind::IpAllowlist,
                    format!("{forge_label} blocked access due to organization IP allow list"),
                )
            } else {
                CoreError::new(
                    ErrorKind::ActionForbidden,
                    format!("{forge_label} denied request (HTTP 403)"),
                )
            }
        }
        s if s.is_server_error() => CoreError::new(
            ErrorKind::Network,
            format!("{forge_label} server error (HTTP {code})"),
        ),
        StatusCode::NOT_FOUND => CoreError::new(
            ErrorKind::NotFound,
            format!("{forge_label} resource not found (HTTP 404)"),
        ),
        _ => CoreError::new(
            ErrorKind::Unknown,
            format!("{forge_label} API error (HTTP {code})"),
        ),
    }
    .with_status(code);

    let retry_after = parse_retry_after(headers).or_else(|| {
        if err.kind == ErrorKind::RateLimited || quota_exhausted {
            parse_rate_limit_reset(headers).and_then(|reset| {
                let diff = (reset - Utc::now()).num_seconds();
                (diff > 0).then_some(Duration::from_secs((diff as u64).min(MAX_RETRY_AFTER_SECS)))
            })
        } else {
            None
        }
    });

    if let Some(delay) = retry_after {
        err = err.with_retry_after(delay);
    }
    err
}

pub(super) fn sanitize_reqwest_error(err: &reqwest::Error) -> String {
    if err.is_timeout() {
        "HTTP request timed out".to_string()
    } else if err.is_connect() {
        "failed to connect to forge host".to_string()
    } else if err.is_redirect() {
        "HTTP redirect limit exceeded or blocked".to_string()
    } else {
        "network transport error".to_string()
    }
}
