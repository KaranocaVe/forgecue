//! Hardened HTTP transport shared across all Forge adapters.
//!
//! Guarantees:
//! - Strict TLS verification using OS trust stores (`rustls-platform-verifier`)
//! - Cross-origin and userinfo redirect blocking (never forwards credentials across origins)
//! - SSRF origin validation for `follow_url` and path-segment validation against traversal
//! - Bounded streaming JSON body reading (protects against OOM / gzip-bomb DoS)
//! - Cooperative cancellation via `CancellationToken`
//! - Bounded retry with jittered exponential backoff & `Retry-After` respect for idempotent GETs
//! - Sanitized error classification (never exposes tokens, URLs, or raw auth headers)

use std::fmt::Write as _;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use chrono::{DateTime, Utc};
use forgecue_models::{CoreError, ErrorKind};
use reqwest::header::{AUTHORIZATION, HeaderMap, HeaderName, HeaderValue, RETRY_AFTER, USER_AGENT};
use reqwest::{Client, Method, Response, StatusCode, redirect};
use serde::de::DeserializeOwned;
use tokio_util::sync::CancellationToken;
use url::Url;

/// Application User-Agent sent on all forge API requests.
pub const FORGECUE_USER_AGENT: &str = concat!("ForgeCue/", env!("CARGO_PKG_VERSION"));

/// Safety ceiling for paginated notification list and GraphQL enrichment responses (16 MiB).
pub const MAX_LIST_JSON_BYTES: usize = 16 * 1024 * 1024;
/// Safety ceiling for user profile, version, OAuth, and single-resource JSON responses (1 MiB).
pub const MAX_METADATA_JSON_BYTES: usize = 1024 * 1024;
/// Safety ceiling for HTTP error body sniffing (64 KiB).
pub const MAX_ERROR_JSON_BYTES: usize = 64 * 1024;

const DEFAULT_TIMEOUT: Duration = Duration::from_secs(30);
const DEFAULT_CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const MAX_REDIRECTS: usize = 5;
const MAX_RETRY_AFTER_SECS: u64 = 3600;
const MAX_REMOTE_ERROR_CHARS: usize = 256;

static JITTER_COUNTER: AtomicU64 = AtomicU64::new(1);

/// Retry policy for transient transport / 5xx responses on idempotent operations.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RetryPolicy {
    /// Maximum retry attempts after the initial request.
    pub max_retries: u32,
    /// Initial exponential backoff delay.
    pub base_delay: Duration,
    /// Upper cap on computed backoff and respected `Retry-After` delays.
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

/// Configuration for [`ForgeHttpClient`] (timeouts, retries, proxy, corporate root CA certs).
///
/// TLS verification is ALWAYS enabled; use `extra_root_certs_pem` to trust enterprise CAs.
#[non_exhaustive]
#[derive(Clone, PartialEq, Eq)]
pub struct HttpClientConfig {
    /// Per-request total timeout.
    pub timeout: Duration,
    /// TCP + TLS connection setup timeout.
    pub connect_timeout: Duration,
    /// Retry/backoff policy for idempotent `GET`/`HEAD` requests.
    pub retry_policy: RetryPolicy,
    /// Custom `User-Agent` header value.
    pub user_agent: String,
    /// Optional explicit HTTP/HTTPS proxy URL overriding system proxy settings.
    pub proxy_url: Option<String>,
    /// Additional PEM-encoded X.509 root CA certificates (for enterprise self-hosted instances).
    pub extra_root_certs_pem: Vec<Vec<u8>>,
}

impl std::fmt::Debug for HttpClientConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HttpClientConfig")
            .field("timeout", &self.timeout)
            .field("connect_timeout", &self.connect_timeout)
            .field("retry_policy", &self.retry_policy)
            .field("user_agent", &self.user_agent)
            .field(
                "proxy_url",
                &self.proxy_url.as_ref().map(|_| "[CONFIGURED]"),
            )
            .field("extra_root_certs_count", &self.extra_root_certs_pem.len())
            .finish()
    }
}

impl Default for HttpClientConfig {
    fn default() -> Self {
        Self {
            timeout: DEFAULT_TIMEOUT,
            connect_timeout: DEFAULT_CONNECT_TIMEOUT,
            retry_policy: RetryPolicy::default(),
            user_agent: FORGECUE_USER_AGENT.to_string(),
            proxy_url: None,
            extra_root_certs_pem: Vec::new(),
        }
    }
}

impl HttpClientConfig {
    /// Create a default hardened HTTP client configuration.
    pub fn new() -> Self {
        Self::default()
    }

    /// Set the overall request timeout.
    pub const fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    /// Set the connection establishment timeout.
    pub const fn with_connect_timeout(mut self, timeout: Duration) -> Self {
        self.connect_timeout = timeout;
        self
    }

    /// Set the idempotent retry/backoff policy.
    pub const fn with_retry_policy(mut self, policy: RetryPolicy) -> Self {
        self.retry_policy = policy;
        self
    }

    /// Set a custom `User-Agent` header.
    pub fn with_user_agent(mut self, ua: impl Into<String>) -> Self {
        self.user_agent = ua.into();
        self
    }

    /// Set an explicit HTTP/HTTPS proxy URL.
    pub fn with_proxy_url(mut self, proxy_url: impl Into<String>) -> Self {
        self.proxy_url = Some(proxy_url.into());
        self
    }

    /// Trust an additional PEM-encoded root CA certificate.
    pub fn with_extra_root_cert_pem(mut self, pem: impl Into<Vec<u8>>) -> Self {
        self.extra_root_certs_pem.push(pem.into());
        self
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
        let cfg = HttpClientConfig::default().with_retry_policy(retry);
        Self::with_config(&cfg)
    }

    /// Construct a hardened HTTP client from an explicit [`HttpClientConfig`].
    pub fn with_config(config: &HttpClientConfig) -> Result<Self, CoreError> {
        let mut default_headers = HeaderMap::new();
        let ua = HeaderValue::from_str(&config.user_agent)
            .map_err(|e| CoreError::validation(format!("invalid User-Agent header: {e}")))?;
        default_headers.insert(USER_AGENT, ua);

        let proxy = match &config.proxy_url {
            Some(proxy_raw) => Some(
                reqwest::Proxy::all(proxy_raw)
                    .map_err(|_| CoreError::validation("invalid HTTP proxy URL"))?,
            ),
            None => None,
        };

        let mut extra_certs = Vec::with_capacity(config.extra_root_certs_pem.len());
        for pem in &config.extra_root_certs_pem {
            let cert = reqwest::Certificate::from_pem(pem).map_err(|e| {
                CoreError::validation(format!("invalid PEM root CA certificate: {e}"))
            })?;
            extra_certs.push(cert);
        }

        let build_client = |certs_only: bool| -> Result<Client, reqwest::Error> {
            let redirect_policy = redirect::Policy::custom(|attempt| {
                if attempt.previous().len() >= MAX_REDIRECTS {
                    return attempt.error("too many HTTP redirects");
                }
                if !attempt.url().username().is_empty() || attempt.url().password().is_some() {
                    return attempt.error("blocked redirect with embedded credentials");
                }
                if let Some(prev) = attempt.previous().last() {
                    let same_origin = prev.scheme() == attempt.url().scheme()
                        && prev.host_str().map(str::to_ascii_lowercase)
                            == attempt.url().host_str().map(str::to_ascii_lowercase)
                        && prev.port_or_known_default() == attempt.url().port_or_known_default();
                    if !same_origin {
                        return attempt.error("blocked cross-origin HTTP redirect");
                    }
                }
                attempt.follow()
            });

            let mut builder = Client::builder()
                .default_headers(default_headers.clone())
                .connect_timeout(config.connect_timeout)
                .timeout(config.timeout)
                .redirect(redirect_policy)
                .pool_idle_timeout(Duration::from_secs(60));

            if let Some(ref p) = proxy {
                builder = builder.proxy(p.clone());
            }

            if certs_only {
                builder = builder.tls_certs_only(extra_certs.clone());
            } else if !extra_certs.is_empty() {
                builder = builder.tls_certs_merge(extra_certs.clone());
            }

            builder.build()
        };

        // Prefer the OS trust store (honoring enterprise/system CAs). If the host has no
        // system CA bundle (e.g. a minimal Linux container without `ca-certificates`), fall
        // back to explicit-only roots so offline commands and custom-CA setups still work
        // without ever disabling TLS certificate verification.
        let client = match build_client(false) {
            Ok(client) => client,
            Err(primary_err) => {
                tracing::warn!(
                    error = %primary_err,
                    extra_certs = extra_certs.len(),
                    "OS root certificate store unavailable; falling back to explicit TLS root store (install ca-certificates for HTTPS requests)"
                );
                build_client(true).map_err(|_| {
                    CoreError::new(
                        ErrorKind::Network,
                        format!("failed to build HTTP client: {primary_err}"),
                    )
                })?
            }
        };

        Ok(Self {
            client,
            retry: config.retry_policy,
        })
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
                        if let Some(server_delay) = parse_retry_after(resp.headers()) {
                            // Never stall a single HTTP request beyond `max_delay`; let the
                            // caller/scheduler handle long `Retry-After` windows cleanly.
                            if server_delay > self.retry.max_delay {
                                return Ok(resp);
                            }
                            sleep_cancellable(server_delay, cancel).await?;
                        } else {
                            let delay = backoff_delay(self.retry, attempt);
                            sleep_cancellable(delay, cancel).await?;
                        }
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

/// Conditionally strip Gerrit's XSSI protection magic line (`)]}'\n` or `)]}'\r\n`) before JSON parsing.
pub fn strip_gerrit_xssi_prefix(bytes: &[u8]) -> &[u8] {
    if let Some(rest) = bytes.strip_prefix(b")]}'\r\n") {
        rest
    } else if let Some(rest) = bytes.strip_prefix(b")]}'\n") {
        rest
    } else {
        bytes
    }
}

/// Encode RFC 7617 HTTP Basic Auth value (`Basic <base64(user:pass)>`) after validating
/// there are no colons or control characters in `username` and no control characters in `secret`.
pub fn build_basic_auth_header_value(
    username: &str,
    secret: &str,
    label: &str,
) -> Result<String, CoreError> {
    use base64::Engine as _;

    let u = username.trim();
    let s = secret.trim();
    if u.is_empty() || u.contains(':') || u.chars().any(char::is_control) {
        return Err(CoreError::validation(format!(
            "{label} requires a valid username without ':' or control characters"
        )));
    }
    if s.is_empty() || s.chars().any(char::is_control) {
        return Err(CoreError::validation(format!(
            "{label} password/token must be non-empty without control characters"
        )));
    }
    let encoded = base64::engine::general_purpose::STANDARD.encode(format!("{u}:{s}"));
    Ok(format!("Basic {encoded}"))
}

/// Strictly validate an untrusted path segment (e.g., `notification_id`) before URL construction.
///
/// Prevents authenticated same-origin path traversal (`..`, `/`, `\`), query/fragment injection
/// (`?`, `#`), and percent-encoding smuggling (`%`).
pub fn validate_path_segment(segment: &str) -> Result<&str, CoreError> {
    let trimmed = segment.trim();
    let invalid = trimmed.is_empty()
        || trimmed == "."
        || trimmed == ".."
        || trimmed.len() > 256
        || trimmed.chars().any(|c| {
            c.is_whitespace() || c.is_control() || matches!(c, '/' | '\\' | '?' | '#' | '%' | '@')
        });
    if invalid {
        return Err(CoreError::validation(
            "invalid identifier path segment in forge API request",
        ));
    }
    Ok(trimmed)
}

/// Build an API endpoint URL by appending validated literal path segments to `base`
/// (immune to `Url::join` dot-segment traversal and `#`/`?` truncation).
pub fn append_path_segments(base: &Url, segments: &[&str]) -> Result<Url, CoreError> {
    let mut url = base.clone();
    {
        let mut path = url
            .path_segments_mut()
            .map_err(|()| CoreError::validation("base URL cannot be a base"))?;
        path.pop_if_empty();
        for &seg in segments {
            let clean = validate_path_segment(seg)?;
            path.push(clean);
        }
    }
    Ok(url)
}

/// Normalize an API base URL override so it always ends with `/` for safe relative joins.
pub fn normalize_base_url(mut url: Url) -> Url {
    if !url.path().ends_with('/') {
        let mut p = url.path().to_string();
        p.push('/');
        url.set_path(&p);
    }
    url
}

/// Parse an untrusted forge-returned web/avatar URL, enforcing `http`/`https`, non-empty host,
/// and no embedded userinfo credentials.
pub fn parse_safe_web_url(raw: &str) -> Option<Url> {
    let parsed = Url::parse(raw.trim()).ok()?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return None;
    }
    if parsed.host_str().is_none_or(str::is_empty) {
        return None;
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return None;
    }
    Some(parsed)
}

/// Normalize a self-hosted instance origin (`http(s)://host[:port]`) for self-hosted sources
/// (GitLab, Gitea/Forgejo, Bitbucket Data Center, Gerrit, Discourse, Sentry, Gotify, ntfy, or custom).
///
/// Rejects embedded credentials, subpaths, query strings, fragments, and port `:0`.
pub fn normalize_instance_origin(raw: &str, forge_label: &str) -> Result<String, CoreError> {
    let trimmed = raw.trim().trim_end_matches('/');
    if trimmed.is_empty() || trimmed.chars().any(char::is_whitespace) {
        return Err(CoreError::validation(format!(
            "{forge_label} hostname must not be empty"
        )));
    }
    let with_scheme = if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        trimmed.to_string()
    } else {
        format!("https://{trimmed}")
    };
    let parsed = Url::parse(&with_scheme)
        .map_err(|e| CoreError::validation(format!("invalid {forge_label} origin: {e}")))?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err(CoreError::validation(format!(
            "{forge_label} origin must use http or https"
        )));
    }
    let host = parsed
        .host_str()
        .filter(|h| !h.is_empty())
        .ok_or_else(|| CoreError::validation(format!("{forge_label} origin missing host")))?;
    if parsed.port() == Some(0) {
        return Err(CoreError::validation(format!(
            "{forge_label} port must not be 0"
        )));
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err(CoreError::validation(format!(
            "{forge_label} origin must not include userinfo credentials"
        )));
    }
    if (parsed.path() != "/" && !parsed.path().is_empty())
        || parsed.query().is_some()
        || parsed.fragment().is_some()
    {
        return Err(CoreError::validation(format!(
            "{forge_label} origin must not include subpath, query, or fragment"
        )));
    }
    let mut origin = format!("{}://{}", parsed.scheme(), host.to_ascii_lowercase());
    if let Some(port) = parsed.port() {
        let _ = write!(origin, ":{port}");
    }
    Ok(origin)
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

/// Extract trailing numeric issue/PR/discussion ID ignoring trailing slashes.
pub fn extract_trailing_number(url: &Url) -> Option<u64> {
    url.path_segments()?
        .rev()
        .find(|s| !s.is_empty())?
        .parse::<u64>()
        .ok()
}

/// Parse an RFC 3339 timestamp deterministically (falls back to UNIX epoch rather than `Utc::now()`
/// so malformed timestamps never bust enrichment caches on every poll).
pub fn parse_rfc3339_or_epoch(raw: &str) -> DateTime<Utc> {
    DateTime::parse_from_rfc3339(raw)
        .map_or(DateTime::<Utc>::UNIX_EPOCH, |dt| dt.with_timezone(&Utc))
}

/// Sanitize untrusted remote error text before embedding in `CoreError.message`.
pub fn sanitize_remote_message(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .take(MAX_REMOTE_ERROR_CHARS)
        .collect();
    cleaned.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Strip simple HTML tags and common HTML entities from untrusted content for plain-text titles
/// and excerpts while preserving non-tag angle brackets (e.g., `"latency < 5ms"`).
pub fn strip_html_tags(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let bytes = input.as_bytes();
    let mut i = 0;

    while i < bytes.len() {
        if bytes[i] == b'<'
            && let Some(tag_len) = find_html_tag_len(&input[i..])
        {
            let tag_inner = &input[i + 1..i + tag_len - 1];
            if is_block_or_break_tag(tag_inner) {
                out.push(' ');
            }
            i += tag_len;
            continue;
        }
        let Some(ch) = input[i..].chars().next() else {
            break;
        };
        out.push(ch);
        i += ch.len_utf8();
    }

    let decoded = decode_basic_html_entities(&out);
    decoded.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn find_html_tag_len(slice: &str) -> Option<usize> {
    let rest = slice.strip_prefix('<')?;
    let first = rest.chars().next()?;
    if !(first.is_ascii_alphabetic() || matches!(first, '/' | '!' | '?')) {
        return None;
    }
    let close = rest.find('>')?;
    Some(close + 2)
}

fn is_block_or_break_tag(tag_inner: &str) -> bool {
    let name: String = tag_inner
        .trim_start_matches('/')
        .chars()
        .take_while(char::is_ascii_alphanumeric)
        .collect::<String>()
        .to_ascii_lowercase();
    matches!(
        name.as_str(),
        "br" | "p" | "div" | "li" | "tr" | "td" | "th" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6"
    )
}

fn decode_basic_html_entities(input: &str) -> String {
    input
        .replace("&nbsp;", " ")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

/// Parse a compile-time constant valid URL literal (used strictly for static cloud fallback origins).
#[allow(clippy::expect_used)]
#[cfg(any(
    feature = "git-forges",
    feature = "trackers",
    feature = "push-relays",
    feature = "feed"
))]
pub(crate) fn static_url(raw: &'static str) -> Url {
    Url::parse(raw).expect("static literal URL must be valid")
}

/// Parse `Retry-After` header (delta seconds or HTTP date), capped at `MAX_RETRY_AFTER_SECS`.
pub fn parse_retry_after(headers: &HeaderMap) -> Option<Duration> {
    let raw = headers.get(RETRY_AFTER)?.to_str().ok()?.trim();
    if let Ok(secs) = raw.parse::<u64>() {
        return Some(Duration::from_secs(secs.min(MAX_RETRY_AFTER_SECS)));
    }
    if let Ok(dt) = DateTime::parse_from_rfc2822(raw) {
        let now = Utc::now();
        let diff = dt.with_timezone(&Utc) - now;
        if diff.num_seconds() > 0 {
            return Some(Duration::from_secs(
                (diff.num_seconds() as u64).min(MAX_RETRY_AFTER_SECS),
            ));
        }
    }
    None
}

/// Parse `X-RateLimit-Reset` or `RateLimit-Reset` (GitLab) UNIX epoch timestamp header.
pub fn parse_rate_limit_reset(headers: &HeaderMap) -> Option<DateTime<Utc>> {
    let raw = headers
        .get("x-ratelimit-reset")
        .or_else(|| headers.get("ratelimit-reset"))?
        .to_str()
        .ok()?
        .trim();
    let epoch = raw.parse::<i64>().ok()?;
    DateTime::from_timestamp(epoch, 0)
}

/// Parse `X-RateLimit-Reset` / `RateLimit-Reset` ONLY when remaining quota is explicitly `0`.
///
/// GitHub emits `X-RateLimit-Reset` on every healthy `200 OK` / `304 Not Modified`
/// response even when thousands of requests remain; treating that header as an active
/// rate-limit block would stall automatic polling for up to an hour after every sync.
pub fn parse_exhausted_rate_limit_reset(headers: &HeaderMap) -> Option<DateTime<Utc>> {
    let remaining = headers
        .get("x-ratelimit-remaining")
        .or_else(|| headers.get("ratelimit-remaining"))?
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

/// Normalize a self-hosted service base URL (`http(s)://host[:port][/context-path]`)
/// for platforms that support deployment under a subpath (Gerrit, Bitbucket Data Center,
/// Discourse, Gotify, Sentry). Rejects embedded credentials, query strings, fragments, and port `:0`.
pub fn normalize_service_base_url(raw: &str, label: &str) -> Result<String, CoreError> {
    let trimmed = raw.trim().trim_end_matches('/');
    if trimmed.is_empty() || trimmed.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(CoreError::validation(format!(
            "{label} URL must not be empty or contain whitespace"
        )));
    }
    let with_scheme = if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        trimmed.to_string()
    } else {
        format!("https://{trimmed}")
    };
    let parsed = Url::parse(&with_scheme)
        .map_err(|e| CoreError::validation(format!("invalid {label} URL: {e}")))?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err(CoreError::validation(format!(
            "{label} URL must use http or https"
        )));
    }
    let host = parsed
        .host_str()
        .filter(|h| !h.is_empty())
        .ok_or_else(|| CoreError::validation(format!("{label} URL missing host")))?;
    if parsed.port() == Some(0) {
        return Err(CoreError::validation(format!("{label} port must not be 0")));
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err(CoreError::validation(format!(
            "{label} URL must not include userinfo credentials"
        )));
    }
    if parsed.query().is_some() || parsed.fragment().is_some() {
        return Err(CoreError::validation(format!(
            "{label} base URL must not include query parameters or fragments"
        )));
    }
    let mut out = format!("{}://{}", parsed.scheme(), host.to_ascii_lowercase());
    if let Some(port) = parsed.port() {
        let _ = write!(out, ":{port}");
    }
    let path = parsed.path().trim_end_matches('/');
    if !path.is_empty() && path != "/" {
        out.push_str(path);
    }
    Ok(out)
}

/// Normalize a full HTTP/HTTPS resource URL (for Atom/RSS feeds or ntfy topic URLs).
/// Allows path and query parameters; rejects embedded userinfo, fragments, port `:0`, and control chars.
pub fn normalize_http_resource_url(raw: &str, label: &str) -> Result<String, CoreError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(CoreError::validation(format!(
            "{label} URL must not be empty or contain whitespace"
        )));
    }
    let with_scheme = if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        trimmed.to_string()
    } else {
        format!("https://{trimmed}")
    };
    let mut parsed = Url::parse(&with_scheme)
        .map_err(|e| CoreError::validation(format!("invalid {label} URL: {e}")))?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err(CoreError::validation(format!(
            "{label} URL must use http or https"
        )));
    }
    if parsed.host_str().is_none_or(str::is_empty) {
        return Err(CoreError::validation(format!("{label} URL missing host")));
    }
    if parsed.port() == Some(0) {
        return Err(CoreError::validation(format!("{label} port must not be 0")));
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err(CoreError::validation(format!(
            "{label} URL must not include embedded userinfo credentials"
        )));
    }
    parsed.set_fragment(None);
    Ok(parsed.to_string())
}

/// Parse RFC 5988 `Link` header `rel="next"` ONLY when `results="true"` (Sentry pagination semantics).
pub fn parse_sentry_next_link(headers: &HeaderMap, base: Option<&Url>) -> Option<Url> {
    let raw = headers.get("link")?.to_str().ok()?;
    let mut rest = raw;
    while let Some(lt) = rest.find('<') {
        let after_lt = &rest[lt + 1..];
        let gt = after_lt.find('>')?;
        let url_str = after_lt[..gt].trim();
        let tail = &after_lt[gt + 1..];
        let param_end = tail.find('<').unwrap_or(tail.len());
        let params = &tail[..param_end];

        let mut is_next = false;
        let mut has_results = false;
        for p in params.split(';') {
            let p = p.trim();
            let Some((k, v)) = p.split_once('=') else {
                continue;
            };
            let key = k.trim();
            let val = v.trim().trim_matches('"').trim_end_matches(',').trim();
            if key.eq_ignore_ascii_case("rel")
                && val
                    .split_whitespace()
                    .any(|tok| tok.eq_ignore_ascii_case("next"))
            {
                is_next = true;
            } else if key.eq_ignore_ascii_case("results") && val.eq_ignore_ascii_case("true") {
                has_results = true;
            }
        }

        if is_next && has_results {
            if let Ok(parsed) = Url::parse(url_str) {
                return Some(parsed);
            }
            if let Some(b) = base
                && let Ok(joined) = b.join(url_str)
            {
                return Some(joined);
            }
        }
        rest = &tail[param_end..];
    }
    None
}

/// Parse RFC 8288 `Link` header `rel="next"` URL (handles commas inside `<...>` URLs,
/// case-insensitive `rel`, multi-token `rel="next prefetch"`, and relative URLs).
pub fn parse_next_link_header(headers: &HeaderMap) -> Option<Url> {
    parse_next_link_header_with_base(headers, None)
}

/// Parse RFC 8288 `Link` header `rel="next"` URL, resolving relative targets against `base`.
pub fn parse_next_link_header_with_base(headers: &HeaderMap, base: Option<&Url>) -> Option<Url> {
    let raw = headers.get("link")?.to_str().ok()?;
    let mut rest = raw;
    while let Some(lt) = rest.find('<') {
        let after_lt = &rest[lt + 1..];
        let gt = after_lt.find('>')?;
        let url_str = after_lt[..gt].trim();
        let tail = &after_lt[gt + 1..];

        // Parameters run until the next `<` (or end of header)
        let param_end = tail.find('<').unwrap_or(tail.len());
        let params = &tail[..param_end];
        let is_next = params.split(';').any(|p| {
            let p = p.trim();
            let Some((k, v)) = p.split_once('=') else {
                return false;
            };
            if !k.trim().eq_ignore_ascii_case("rel") {
                return false;
            }
            let unquoted = v.trim().trim_matches('"').trim_end_matches(',').trim();
            unquoted
                .split_whitespace()
                .any(|tok| tok.eq_ignore_ascii_case("next"))
        });

        if is_next {
            if let Ok(parsed) = Url::parse(url_str) {
                return Some(parsed);
            }
            if let Some(b) = base
                && let Ok(joined) = b.join(url_str)
            {
                return Some(joined);
            }
        }
        rest = &tail[param_end..];
    }
    None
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

/// Insert a non-sensitive HTTP header cleanly.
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

/// Insert a sensitive credential header (marked `set_sensitive(true)` so tracing/debug redacts it).
pub fn insert_sensitive_header(
    headers: &mut HeaderMap,
    name: HeaderName,
    value: &str,
) -> Result<(), CoreError> {
    let mut hv = HeaderValue::from_str(value)
        .map_err(|_| CoreError::validation("invalid characters in authorization token"))?;
    hv.set_sensitive(true);
    headers.insert(name, hv);
    Ok(())
}

/// Insert an `Authorization` header marked sensitive.
pub fn insert_auth_header(headers: &mut HeaderMap, value: &str) -> Result<(), CoreError> {
    insert_sensitive_header(headers, AUTHORIZATION, value)
}

fn backoff_delay(policy: RetryPolicy, attempt: u32) -> Duration {
    let mult = 1_u32.checked_shl(attempt.min(10)).unwrap_or(1024);
    let raw = policy.base_delay.saturating_mul(mult).min(policy.max_delay);
    // Lightweight zero-dep jitter in [0.75, 1.0]
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| u64::from(d.subsec_nanos()));
    let seq = JITTER_COUNTER.fetch_add(1, Ordering::Relaxed);
    let mix = nanos ^ seq.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    let jitter_pct = 75 + (mix % 26);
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
    fn path_segment_validator_blocks_traversal_and_fragment_injection() {
        assert!(validate_path_segment("123456").is_ok());
        assert!(validate_path_segment("thread_abc-1").is_ok());
        assert!(validate_path_segment("").is_err());
        assert!(validate_path_segment("..").is_err());
        assert!(validate_path_segment("../../repos/victim/repo").is_err());
        assert!(validate_path_segment("123#fragment").is_err());
        assert!(validate_path_segment("123?query=1").is_err());
        assert!(validate_path_segment("%2e%2e").is_err());

        let base = Url::parse("https://api.github.com/").expect("url");
        let safe = append_path_segments(&base, &["notifications", "threads", "42"]).expect("ok");
        assert_eq!(
            safe.as_str(),
            "https://api.github.com/notifications/threads/42"
        );
        assert!(
            append_path_segments(&base, &["notifications", "threads", "../../repos/a/b"]).is_err()
        );
    }

    #[test]
    fn parses_rfc8288_next_link_header_with_commas_and_case_insensitivity() {
        let mut headers = HeaderMap::new();
        headers.insert(
            "link",
            HeaderValue::from_static(
                r#"<https://api.github.com/notifications?page=2&foo=a,b>; REL="next prefetch", <https://api.github.com/notifications?page=5>; rel="last""#,
            ),
        );
        let next = parse_next_link_header(&headers).expect("next link");
        assert_eq!(
            next.as_str(),
            "https://api.github.com/notifications?page=2&foo=a,b"
        );
    }

    #[test]
    fn classifies_401_403_429_500_and_avoids_attaching_healthy_ratelimit_reset() {
        let mut headers = HeaderMap::new();
        headers.insert(RETRY_AFTER, HeaderValue::from_static("45"));

        assert_eq!(
            classify_http_error("GitLab", StatusCode::UNAUTHORIZED, &headers, None).kind,
            ErrorKind::BadCredentials
        );
        let rl = classify_http_error("GitLab", StatusCode::TOO_MANY_REQUESTS, &headers, None);
        assert_eq!(rl.kind, ErrorKind::RateLimited);
        assert_eq!(rl.retry_after, Some(Duration::from_secs(45)));

        // GitHub secondary rate limit: 403 + Retry-After with remaining > 0
        let sec_rl = classify_http_error("GitHub", StatusCode::FORBIDDEN, &headers, None);
        assert_eq!(sec_rl.kind, ErrorKind::RateLimited);
        assert_eq!(sec_rl.retry_after, Some(Duration::from_secs(45)));

        // Healthy quota 500 with future X-RateLimit-Reset MUST NOT produce a 1-hour retry_after
        let future = (Utc::now() + chrono::Duration::hours(1))
            .timestamp()
            .to_string();
        let mut healthy_500 = HeaderMap::new();
        healthy_500.insert("x-ratelimit-remaining", HeaderValue::from_static("4999"));
        healthy_500.insert(
            "x-ratelimit-reset",
            HeaderValue::from_str(&future).expect("hv"),
        );
        let err500 = classify_http_error(
            "GitHub",
            StatusCode::INTERNAL_SERVER_ERROR,
            &healthy_500,
            None,
        );
        assert_eq!(err500.kind, ErrorKind::Network);
        assert!(err500.retry_after.is_none());

        let ip = classify_http_error(
            "GitHub",
            StatusCode::FORBIDDEN,
            &HeaderMap::new(),
            Some("IP allow list enabled, and your IP address is not permitted"),
        );
        assert_eq!(ip.kind, ErrorKind::IpAllowlist);
    }

    #[test]
    fn exhausted_rate_limit_reset_supports_github_and_gitlab_headers() {
        let mut healthy = HeaderMap::new();
        healthy.insert("x-ratelimit-remaining", HeaderValue::from_static("4999"));
        healthy.insert("x-ratelimit-reset", HeaderValue::from_static("1900000000"));
        assert!(parse_rate_limit_reset(&healthy).is_some());
        assert!(parse_exhausted_rate_limit_reset(&healthy).is_none());

        let mut github_exhausted = HeaderMap::new();
        github_exhausted.insert("x-ratelimit-remaining", HeaderValue::from_static("0"));
        github_exhausted.insert("x-ratelimit-reset", HeaderValue::from_static("1900000000"));
        assert!(parse_exhausted_rate_limit_reset(&github_exhausted).is_some());

        let mut gitlab_exhausted = HeaderMap::new();
        gitlab_exhausted.insert("ratelimit-remaining", HeaderValue::from_static("0"));
        gitlab_exhausted.insert("ratelimit-reset", HeaderValue::from_static("1900000000"));
        assert!(parse_exhausted_rate_limit_reset(&gitlab_exhausted).is_some());
    }

    #[test]
    fn parse_safe_web_url_rejects_javascript_file_and_userinfo() {
        assert!(parse_safe_web_url("https://github.com/org/repo").is_some());
        assert!(parse_safe_web_url("javascript:alert(1)").is_none());
        assert!(parse_safe_web_url("file:///etc/passwd").is_none());
        assert!(parse_safe_web_url("https://user:pass@github.com/org").is_none());
    }
}
