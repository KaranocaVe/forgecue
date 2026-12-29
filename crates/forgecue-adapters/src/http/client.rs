//! Hardened HTTP client, retry policy, and authenticated vs public redirect handling.

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use forgecue_models::{CoreError, ErrorKind};
use reqwest::header::{
    AUTHORIZATION, COOKIE, HeaderMap, HeaderValue, PROXY_AUTHORIZATION, USER_AGENT,
};
use reqwest::{Client, Method, Response, StatusCode, redirect};
use tokio_util::sync::CancellationToken;
use url::Url;

use super::FORGECUE_USER_AGENT;
use super::error::sanitize_reqwest_error;
use super::headers::parse_retry_after;

const DEFAULT_TIMEOUT: Duration = Duration::from_secs(30);
const DEFAULT_CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const MAX_REDIRECTS: usize = 5;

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
///
/// Maintains two internal transport policies sharing identical TLS, proxy, and timeout settings:
/// - Authenticated requests (`send`) enforce strict same-origin redirects.
/// - Public unauthenticated GETs (`send_public_get`) permit cross-origin HTTP(S) redirects
///   (e.g., `http -> https`, apex -> `www`, CDN hops) while blocking non-HTTP(S) schemes,
///   HTTPS-to-HTTP downgrades, embedded userinfo, and any `Authorization` header.
#[derive(Debug, Clone)]
pub struct ForgeHttpClient {
    client: Client,
    public_client: Client,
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

        let build_with_policy =
            |policy: redirect::Policy, certs_only: bool| -> Result<Client, reqwest::Error> {
                let mut builder = Client::builder()
                    .default_headers(default_headers.clone())
                    .connect_timeout(config.connect_timeout)
                    .timeout(config.timeout)
                    .redirect(policy)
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
        let (client, use_certs_only) = match build_with_policy(same_origin_redirect_policy(), false)
        {
            Ok(client) => (client, false),
            Err(primary_err) => {
                tracing::warn!(
                    error = %primary_err,
                    extra_certs = extra_certs.len(),
                    "OS root certificate store unavailable; falling back to explicit TLS root store (install ca-certificates for HTTPS requests)"
                );
                let fallback =
                    build_with_policy(same_origin_redirect_policy(), true).map_err(|_| {
                        CoreError::new(
                            ErrorKind::Network,
                            format!("failed to build HTTP client: {primary_err}"),
                        )
                    })?;
                (fallback, true)
            }
        };

        let public_client = build_with_policy(public_get_redirect_policy(), use_certs_only)
            .map_err(|err| {
                CoreError::new(
                    ErrorKind::Network,
                    format!("failed to build public HTTP client: {err}"),
                )
            })?;

        Ok(Self {
            client,
            public_client,
            retry: config.retry_policy,
        })
    }

    #[allow(dead_code)]
    pub(crate) const fn inner(&self) -> &Client {
        &self.client
    }

    /// Execute an HTTP request with strict same-origin redirects, cooperative cancellation,
    /// and optional bounded retry for idempotent methods (`GET` / `HEAD`).
    pub async fn send(
        &self,
        method: Method,
        url: Url,
        headers: HeaderMap,
        body: Option<Vec<u8>>,
        cancel: &CancellationToken,
    ) -> Result<Response, CoreError> {
        self.send_with_client(&self.client, method, url, headers, body, cancel)
            .await
    }

    /// Execute an unauthenticated public `GET` request that permits safe cross-origin redirects
    /// (`http -> https`, `example.com -> www.example.com`, CDN redirects) while blocking
    /// non-`http(s)` schemes, HTTPS-to-HTTP downgrades, and embedded userinfo credentials.
    ///
    /// Rejects any request carrying `Authorization`, `Proxy-Authorization`, or `Cookie` headers
    /// so credentials can never be forwarded across origins.
    pub async fn send_public_get(
        &self,
        url: Url,
        headers: HeaderMap,
        cancel: &CancellationToken,
    ) -> Result<Response, CoreError> {
        if headers.contains_key(AUTHORIZATION)
            || headers.contains_key(PROXY_AUTHORIZATION)
            || headers.contains_key(COOKIE)
        {
            return Err(CoreError::validation(
                "public GET requests must not carry Authorization or Cookie headers",
            ));
        }
        self.send_with_client(&self.public_client, Method::GET, url, headers, None, cancel)
            .await
    }

    async fn send_with_client(
        &self,
        client: &Client,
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

            let mut req = client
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

fn same_origin_redirect_policy() -> redirect::Policy {
    redirect::Policy::custom(|attempt| {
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
    })
}

fn public_get_redirect_policy() -> redirect::Policy {
    redirect::Policy::custom(|attempt| {
        if attempt.previous().len() >= MAX_REDIRECTS {
            return attempt.error("too many HTTP redirects");
        }
        if !matches!(attempt.url().scheme(), "http" | "https") {
            return attempt.error("blocked redirect to non-HTTP(S) scheme");
        }
        if !attempt.url().username().is_empty() || attempt.url().password().is_some() {
            return attempt.error("blocked redirect with embedded credentials");
        }
        if let Some(prev) = attempt.previous().last()
            && prev.scheme() == "https"
            && attempt.url().scheme() != "https"
        {
            return attempt.error("blocked HTTPS-to-HTTP redirect downgrade");
        }
        attempt.follow()
    })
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
