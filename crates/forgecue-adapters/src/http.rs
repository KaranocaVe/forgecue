//! Hardened HTTP transport shared across all Forge adapters.
//!
//! Guarantees:
//! - Strict TLS verification using OS trust stores (`rustls-platform-verifier`)
//! - Cross-origin redirect protection (never forwards credentials to another host/scheme/port)
//! - SSRF origin validation for `follow_url`
//! - Cooperative cancellation via `CancellationToken`
//! - Bounded retry with jittered exponential backoff & `Retry-After` respect for idempotent GETs
//! - Sanitized error classification (never exposes tokens or raw auth headers)

use std::time::Duration;

use chrono::{DateTime, Utc};
use forgecue_models::{CoreError, ErrorKind};
use reqwest::header::{AUTHORIZATION, HeaderMap, HeaderName, HeaderValue, RETRY_AFTER, USER_AGENT};
use reqwest::{Client, Method, Response, StatusCode, redirect};
use tokio_util::sync::CancellationToken;
use url::Url;

/// Application User-Agent sent on all forge API requests.
pub const FORGECUE_USER_AGENT: &str = concat!("ForgeCue/", env!("CARGO_PKG_VERSION"));

const DEFAULT_TIMEOUT: Duration = Duration::from_secs(30);
const DEFAULT_CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const MAX_REDIRECTS: usize = 5;

/// Retry policy for transient transport / 5xx responses on idempotent operations.
#[derive(Debug, Clone, Copy)]
pub struct RetryPolicy {
    pub max_retries: u32,
    pub base_delay: Duration,
    pub max_delay: Duration,
}

impl Default for RetryPolicy {
    fn default() -> Self {
        Self {
            max_retries: 2,
            base_delay: Duration::from_millis(250),
            max_delay: Duration::from_secs(10),
        }
    }
}

/// Shared, cheaply cloneable hardened HTTP client for forge adapters.
#[derive(Debug, Clone)]
pub struct ForgeHttpClient {
    client: Client,
    retry: RetryPolicy,
}

impl ForgeHttpClient {
    /// Construct a hardened HTTP client with strict TLS and cross-origin redirect blocking.
    pub fn new(retry: RetryPolicy) -> Result<Self, CoreError> {
        let redirect_policy = redirect::Policy::custom(|attempt| {
            if attempt.previous().len() >= MAX_REDIRECTS {
                return attempt.error("too many HTTP redirects");
            }
            if let Some(prev) = attempt.previous().last() {
                let same_origin = prev.scheme() == attempt.url().scheme()
                    && prev.host_str() == attempt.url().host_str()
                    && prev.port_or_known_default() == attempt.url().port_or_known_default();
                if !same_origin {
                    return attempt.stop();
                }
            }
            attempt.follow()
        });

        let mut default_headers = HeaderMap::new();
        if let Ok(ua) = HeaderValue::from_str(FORGECUE_USER_AGENT) {
            default_headers.insert(USER_AGENT, ua);
        }

        let client = Client::builder()
            .default_headers(default_headers)
            .connect_timeout(DEFAULT_CONNECT_TIMEOUT)
            .timeout(DEFAULT_TIMEOUT)
            .redirect(redirect_policy)
            .pool_idle_timeout(Duration::from_secs(60))
            .build()
            .map_err(|e| {
                CoreError::new(
                    ErrorKind::Network,
                    format!("failed to build HTTP client: {e}"),
                )
            })?;

        Ok(Self { client, retry })
    }

    pub fn inner(&self) -> &Client {
        &self.client
    }

    /// Execute an HTTP request with cooperative cancellation and optional bounded retry for
    /// idempotent methods (`GET` / `HEAD`).
    pub async fn send(
        &self,
        method: Method,
        url: Url,
        headers: HeaderMap,
        body: Option<Vec<u8>>,
        cancel: &CancellationToken,
    ) -> Result<Response, CoreError> {
        let idempotent = matches!(method, Method::GET | Method::HEAD);
        let max_attempts = if idempotent {
            self.retry.max_retries + 1
        } else {
            1
        };

        let mut attempt: u32 = 0;
        loop {
            if cancel.is_cancelled() {
                return Err(CoreError::cancelled());
            }

            let mut req = self
                .client
                .request(method.clone(), url.clone())
                .headers(headers.clone());
            if let Some(bytes) = &body {
                req = req.body(bytes.clone());
            }

            let res = tokio::select! {
                () = cancel.cancelled() => return Err(CoreError::cancelled()),
                r = req.send() => r,
            };

            match res {
                Ok(resp) => {
                    let status = resp.status();
                    let retryable_status = matches!(
                        status,
                        StatusCode::BAD_GATEWAY
                            | StatusCode::SERVICE_UNAVAILABLE
                            | StatusCode::GATEWAY_TIMEOUT
                    );
                    if idempotent && retryable_status && attempt + 1 < max_attempts {
                        let delay = parse_retry_after(resp.headers())
                            .unwrap_or_else(|| backoff_delay(self.retry, attempt));
                        sleep_cancellable(delay, cancel).await?;
                        attempt += 1;
                        continue;
                    }
                    return Ok(resp);
                }
                Err(err) => {
                    let retryable = err.is_timeout() || err.is_connect();
                    if idempotent && retryable && attempt + 1 < max_attempts {
                        let delay = backoff_delay(self.retry, attempt);
                        sleep_cancellable(delay, cancel).await?;
                        attempt += 1;
                        continue;
                    }
                    return Err(CoreError::new(
                        ErrorKind::Network,
                        sanitize_reqwest_error(&err),
                    ));
                }
            }
        }
    }
}

/// Strictly validate that `target` shares the exact same scheme, host, and port as `expected_origin`.
///
/// Prevents SSRF and credential leakage when following API-returned URLs (`follow_url`).
pub fn ensure_same_origin(
    expected_origin: &Url,
    target: &Url,
    require_https: bool,
) -> Result<(), CoreError> {
    if require_https && target.scheme() != "https" {
        return Err(CoreError::validation(format!(
            "refusing to send credentials over non-HTTPS scheme '{}'",
            target.scheme()
        )));
    }
    if !matches!(target.scheme(), "http" | "https") {
        return Err(CoreError::validation(format!(
            "unsupported URL scheme '{}'",
            target.scheme()
        )));
    }
    if !target.username().is_empty() || target.password().is_some() {
        return Err(CoreError::validation(
            "URL must not contain embedded userinfo credentials",
        ));
    }
    let same = expected_origin.scheme() == target.scheme()
        && expected_origin.host_str().map(str::to_ascii_lowercase)
            == target.host_str().map(str::to_ascii_lowercase)
        && expected_origin.port_or_known_default() == target.port_or_known_default();
    if !same {
        return Err(CoreError::validation(
            "refusing to follow cross-origin URL with credentials",
        ));
    }
    Ok(())
}

/// Parse `Retry-After` header (delta seconds or HTTP date).
pub fn parse_retry_after(headers: &HeaderMap) -> Option<Duration> {
    let raw = headers.get(RETRY_AFTER)?.to_str().ok()?.trim();
    if let Ok(secs) = raw.parse::<u64>() {
        return Some(Duration::from_secs(secs.min(3600)));
    }
    if let Ok(dt) = DateTime::parse_from_rfc2822(raw) {
        let now = Utc::now();
        let diff = dt.with_timezone(&Utc) - now;
        if diff.num_seconds() > 0 {
            return Some(Duration::from_secs(diff.num_seconds().min(3600) as u64));
        }
    }
    None
}

/// Parse `X-RateLimit-Reset` UNIX epoch timestamp header.
pub fn parse_rate_limit_reset(headers: &HeaderMap) -> Option<DateTime<Utc>> {
    let raw = headers.get("x-ratelimit-reset")?.to_str().ok()?.trim();
    let epoch = raw.parse::<i64>().ok()?;
    DateTime::from_timestamp(epoch, 0)
}

/// Parse `X-RateLimit-Reset` ONLY when `X-RateLimit-Remaining` is explicitly `0`.
///
/// GitHub emits `X-RateLimit-Reset` on every healthy `200 OK` / `304 Not Modified`
/// response even when thousands of requests remain; treating that header as an active
/// rate-limit block would stall automatic polling for up to an hour after every sync.
pub fn parse_exhausted_rate_limit_reset(headers: &HeaderMap) -> Option<DateTime<Utc>> {
    let remaining = headers
        .get("x-ratelimit-remaining")?
        .to_str()
        .ok()?
        .trim()
        .parse::<u64>()
        .ok()?;
    (remaining == 0)
        .then(|| parse_rate_limit_reset(headers))
        .flatten()
}

/// Parse `X-Poll-Interval` header in seconds (positive integers only).
pub fn parse_poll_interval_secs(headers: &HeaderMap) -> Option<u64> {
    let raw = headers.get("x-poll-interval")?.to_str().ok()?.trim();
    let secs = raw.parse::<u64>().ok()?;
    (secs > 0).then_some(secs)
}

/// Parse `Link` header `rel="next"` URL (RFC 8288).
pub fn parse_next_link_header(headers: &HeaderMap) -> Option<Url> {
    let raw = headers.get("link")?.to_str().ok()?;
    for part in raw.split(',') {
        let mut segments = part.split(';').map(str::trim);
        let url_part = segments.next()?;
        let is_next = segments.any(|s| s == r#"rel="next""# || s == "rel=next");
        if is_next && url_part.starts_with('<') && url_part.ends_with('>') {
            let inner = &url_part[1..url_part.len() - 1];
            if let Ok(parsed) = Url::parse(inner) {
                return Some(parsed);
            }
        }
    }
    None
}

/// Uniform HTTP status -> `CoreError` classification across all forges.
///
/// Never embeds request headers or echoed secrets in the error message.
pub fn classify_http_error(
    forge_label: &str,
    status: StatusCode,
    headers: &HeaderMap,
    sanitized_reason: Option<&str>,
) -> CoreError {
    let retry_after = parse_retry_after(headers).or_else(|| {
        parse_rate_limit_reset(headers).and_then(|reset| {
            let diff = (reset - Utc::now()).num_seconds();
            (diff > 0).then_some(Duration::from_secs(diff as u64))
        })
    });

    let msg_lower = sanitized_reason.unwrap_or_default().to_ascii_lowercase();
    let code = status.as_u16();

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
                || headers
                    .get("x-ratelimit-remaining")
                    .and_then(|v| v.to_str().ok())
                    .is_some_and(|v| v.trim() == "0")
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

    if let Some(delay) = retry_after {
        err = err.with_retry_after(delay);
    }
    err
}

/// Build an authorization header value safely.
pub fn insert_header(
    headers: &mut HeaderMap,
    name: HeaderName,
    value: &str,
) -> Result<(), CoreError> {
    let hv = HeaderValue::from_str(value)
        .map_err(|_| CoreError::validation(format!("invalid characters in header '{name}'")))?;
    headers.insert(name, hv);
    Ok(())
}

pub fn insert_auth_header(headers: &mut HeaderMap, value: &str) -> Result<(), CoreError> {
    let mut hv = HeaderValue::from_str(value)
        .map_err(|_| CoreError::validation("invalid characters in authorization token"))?;
    hv.set_sensitive(true);
    headers.insert(AUTHORIZATION, hv);
    Ok(())
}

fn backoff_delay(policy: RetryPolicy, attempt: u32) -> Duration {
    let mult = 1_u32.checked_shl(attempt.min(10)).unwrap_or(1024);
    let raw = policy.base_delay.saturating_mul(mult).min(policy.max_delay);
    // Small deterministic-safe jitter in [0.75, 1.0]
    let jitter_pct = 75 + u64::from(rand::random::<u8>() % 26);
    Duration::from_millis((raw.as_millis() as u64 * jitter_pct) / 100)
}

async fn sleep_cancellable(delay: Duration, cancel: &CancellationToken) -> Result<(), CoreError> {
    tokio::select! {
        () = cancel.cancelled() => Err(CoreError::cancelled()),
        () = tokio::time::sleep(delay) => Ok(()),
    }
}

fn sanitize_reqwest_error(err: &reqwest::Error) -> String {
    if err.is_timeout() {
        "HTTP request timed out".to_string()
    } else if err.is_connect() {
        "failed to connect to forge host".to_string()
    } else if err.is_redirect() {
        "HTTP redirect limit exceeded or blocked".to_string()
    } else {
        // Strip URL query strings in error text to avoid leaking tokens if any ever existed
        "network transport error".to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_origin_guard_blocks_cross_host_and_downgrade() {
        let base = Url::parse("https://gitlab.example.com/api/v4/").expect("url");
        let ok = Url::parse("https://gitlab.example.com/api/v4/todos").expect("url");
        let diff_host = Url::parse("https://evil.example.com/api/v4/todos").expect("url");
        let downgrade = Url::parse("http://gitlab.example.com/api/v4/todos").expect("url");
        let userinfo = Url::parse("https://u:p@gitlab.example.com/api/v4/todos").expect("url");

        assert!(ensure_same_origin(&base, &ok, true).is_ok());
        assert!(ensure_same_origin(&base, &diff_host, true).is_err());
        assert!(ensure_same_origin(&base, &downgrade, true).is_err());
        assert!(ensure_same_origin(&base, &userinfo, true).is_err());
    }

    #[test]
    fn parses_rfc8288_next_link_header() {
        let mut headers = HeaderMap::new();
        headers.insert(
            "link",
            HeaderValue::from_static(
                r#"<https://api.github.com/notifications?page=2>; rel="next", <https://api.github.com/notifications?page=5>; rel="last""#,
            ),
        );
        let next = parse_next_link_header(&headers).expect("next link");
        assert_eq!(next.as_str(), "https://api.github.com/notifications?page=2");
    }

    #[test]
    fn classifies_401_403_429_500_uniformly() {
        let mut headers = HeaderMap::new();
        headers.insert(RETRY_AFTER, HeaderValue::from_static("45"));

        assert_eq!(
            classify_http_error("GitLab", StatusCode::UNAUTHORIZED, &headers, None).kind,
            ErrorKind::BadCredentials
        );
        let rl = classify_http_error("GitLab", StatusCode::TOO_MANY_REQUESTS, &headers, None);
        assert_eq!(rl.kind, ErrorKind::RateLimited);
        assert_eq!(rl.retry_after, Some(Duration::from_secs(45)));

        let ip = classify_http_error(
            "GitHub",
            StatusCode::FORBIDDEN,
            &HeaderMap::new(),
            Some("IP allow list enabled, and your IP address is not permitted"),
        );
        assert_eq!(ip.kind, ErrorKind::IpAllowlist);
    }

    #[test]
    fn exhausted_rate_limit_reset_only_triggers_when_remaining_is_zero() {
        let mut healthy = HeaderMap::new();
        healthy.insert("x-ratelimit-remaining", HeaderValue::from_static("4999"));
        healthy.insert("x-ratelimit-reset", HeaderValue::from_static("1900000000"));
        assert!(parse_rate_limit_reset(&healthy).is_some());
        assert!(parse_exhausted_rate_limit_reset(&healthy).is_none());

        let mut exhausted = HeaderMap::new();
        exhausted.insert("x-ratelimit-remaining", HeaderValue::from_static("0"));
        exhausted.insert("x-ratelimit-reset", HeaderValue::from_static("1900000000"));
        assert!(parse_exhausted_rate_limit_reset(&exhausted).is_some());

        let mut missing_rem = HeaderMap::new();
        missing_rem.insert("x-ratelimit-reset", HeaderValue::from_static("1900000000"));
        assert!(parse_exhausted_rate_limit_reset(&missing_rem).is_none());
    }
}
