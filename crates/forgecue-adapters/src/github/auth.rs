//! GitHub authentication helpers: PAT validation, Custom OAuth App, and OAuth Device Flow.
//!
//! ForgeCue intentionally does NOT embed Gitify's production OAuth Client ID.
//! Callers provide their own OAuth App `client_id` (or configure one at build/runtime).

use std::time::Duration;

use chrono::{DateTime, Utc};
use forgecue_models::{CoreError, ErrorKind};
use reqwest::Method;
use reqwest::header::{ACCEPT, CONTENT_TYPE, HeaderMap, HeaderValue};
use secrecy::{ExposeSecret, SecretString};
use serde::{Deserialize, Serialize};
use tokio_util::sync::CancellationToken;
use url::Url;

use crate::http::{
    ForgeHttpClient, MAX_METADATA_JSON_BYTES, classify_http_error, ensure_same_origin,
    read_json_bounded, sanitize_remote_message,
};

/// OAuth scope preset matching Gitify's device flow tiers.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GitHubScopePreset {
    /// `notifications read:user repo` (full private + public enrichment)
    Full,
    /// `notifications read:user public_repo` (public repositories only)
    PublicOnly,
}

impl GitHubScopePreset {
    pub const fn scopes_param(self) -> &'static str {
        match self {
            Self::Full => "notifications read:user repo",
            Self::PublicOnly => "notifications read:user public_repo",
        }
    }
}

/// Active GitHub OAuth Device Flow session returned by [`start_device_flow`].
///
/// The RFC 8628 `device_code` bearer secret is held privately in a zeroizing [`SecretString`],
/// redacted in `Debug`, and intentionally non-serializable so it cannot leak into logs or JSON.
#[non_exhaustive]
#[derive(Clone)]
pub struct DeviceFlowSession {
    pub hostname: String,
    pub client_id: String,
    device_code: SecretString,
    pub user_code: String,
    pub verification_uri: Url,
    pub interval_secs: u64,
    pub expires_at: DateTime<Utc>,
}

impl DeviceFlowSession {
    /// Construct a session for testing or custom OAuth orchestration.
    pub fn new(
        hostname: impl Into<String>,
        client_id: impl Into<String>,
        device_code: SecretString,
        user_code: impl Into<String>,
        verification_uri: Url,
        interval_secs: u64,
        expires_at: DateTime<Utc>,
    ) -> Self {
        Self {
            hostname: hostname.into(),
            client_id: client_id.into(),
            device_code,
            user_code: user_code.into(),
            verification_uri,
            interval_secs,
            expires_at,
        }
    }

    /// Borrow the private RFC 8628 device code secret (never serialize or log).
    pub fn device_code_secret(&self) -> &SecretString {
        &self.device_code
    }
}

impl std::fmt::Debug for DeviceFlowSession {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DeviceFlowSession")
            .field("hostname", &self.hostname)
            .field("client_id", &self.client_id)
            .field("device_code", &"[REDACTED]")
            .field("user_code", &self.user_code)
            .field("verification_uri", &self.verification_uri)
            .field("interval_secs", &self.interval_secs)
            .field("expires_at", &self.expires_at)
            .finish()
    }
}

/// Result of a single device flow poll step.
#[non_exhaustive]
#[derive(Debug)]
pub enum DeviceFlowPollOutcome {
    /// User has not yet approved; keep polling after `next_interval`.
    Pending { next_interval: Duration },
    /// Authorization succeeded with live access token.
    Authorized {
        access_token: SecretString,
        scopes: Vec<String>,
    },
}

/// Validate a GitHub DNS hostname (Cloud, Data Residency `*.ghe.com`, or GHES).
pub fn validate_github_hostname(hostname: &str) -> Result<String, CoreError> {
    let trimmed = hostname.trim();
    if trimmed.is_empty()
        || trimmed.contains("://")
        || trimmed.contains('/')
        || trimmed.contains(':')
        || trimmed.contains('@')
    {
        return Err(CoreError::validation(
            "GitHub hostname must be a bare DNS hostname without scheme, port, or path",
        ));
    }
    let labels: Vec<&str> = trimmed.split('.').collect();
    if labels.len() < 2 {
        return Err(CoreError::validation(
            "GitHub hostname must include a domain and TLD (e.g., github.com)",
        ));
    }
    for label in &labels {
        if label.is_empty()
            || label.len() > 63
            || label.starts_with('-')
            || label.ends_with('-')
            || !label
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        {
            return Err(CoreError::validation(format!(
                "invalid DNS label '{label}' in GitHub hostname"
            )));
        }
    }
    let tld = labels.last().copied().unwrap_or("");
    if tld.len() < 2 || !tld.bytes().all(|b| b.is_ascii_alphabetic()) {
        return Err(CoreError::validation("GitHub hostname has an invalid TLD"));
    }
    Ok(trimmed.to_ascii_lowercase())
}

/// Validate GitHub Classic PAT syntax (accepts classic `ghp_...` / 40-char hex / `gho_` / `github_pat_`).
pub fn validate_github_token(token: &str) -> Result<(), CoreError> {
    let trimmed = token.trim();
    if trimmed.is_empty() {
        return Err(CoreError::validation("GitHub token must not be empty"));
    }
    if trimmed.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(CoreError::validation(
            "GitHub token must not contain whitespace or control characters",
        ));
    }
    if trimmed.len() < 20 {
        return Err(CoreError::validation(
            "GitHub token appears too short to be a valid personal access token",
        ));
    }
    Ok(())
}

/// Validate a GitHub OAuth App Client ID.
pub fn validate_github_client_id(client_id: &str) -> Result<String, CoreError> {
    let trimmed = client_id.trim();
    let valid = trimmed.len() >= 10
        && trimmed.len() <= 64
        && trimmed
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'.' || b == b'-');
    if !valid {
        return Err(CoreError::validation("invalid GitHub OAuth App Client ID"));
    }
    Ok(trimmed.to_string())
}

/// Compute OAuth base URL for Device Flow (`https://github.com/` or `https://<host>/`).
pub fn device_flow_base_url(hostname: &str, override_base: Option<&Url>) -> Result<Url, CoreError> {
    if let Some(base) = override_base {
        return Ok(base.clone());
    }
    let host = validate_github_hostname(hostname)?;
    Url::parse(&format!("https://{host}/"))
        .map_err(|e| CoreError::validation(format!("invalid OAuth base URL: {e}")))
}

#[derive(Deserialize)]
struct DeviceCodeResponse {
    device_code: Option<String>,
    user_code: Option<String>,
    verification_uri: Option<String>,
    expires_in: Option<u64>,
    interval: Option<u64>,
    error: Option<String>,
    error_description: Option<String>,
}

#[derive(Deserialize)]
struct TokenExchangeResponse {
    access_token: Option<String>,
    scope: Option<String>,
    error: Option<String>,
    error_description: Option<String>,
    interval: Option<u64>,
}

/// Initiate GitHub OAuth Device Flow (`POST /login/device/code`).
pub async fn start_device_flow(
    http: &ForgeHttpClient,
    hostname: &str,
    client_id: &str,
    preset: GitHubScopePreset,
    override_base: Option<&Url>,
    cancel: &CancellationToken,
) -> Result<DeviceFlowSession, CoreError> {
    let host = validate_github_hostname(hostname)?;
    let cid = validate_github_client_id(client_id)?;
    let base = device_flow_base_url(&host, override_base)?;
    let url = base
        .join("login/device/code")
        .map_err(|e| CoreError::validation(format!("invalid device code URL: {e}")))?;

    let body = serde_json::json!({
        "client_id": cid,
        "scope": preset.scopes_param(),
    });
    let payload = serde_json::to_vec(&body)
        .map_err(|e| CoreError::new(ErrorKind::Unknown, format!("serialize body: {e}")))?;

    let mut headers = HeaderMap::new();
    headers.insert(ACCEPT, HeaderValue::from_static("application/json"));
    headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));

    let resp = http
        .send(Method::POST, url, headers, Some(payload), cancel)
        .await?;
    let status = resp.status();
    let resp_headers = resp.headers().clone();
    if status == reqwest::StatusCode::NOT_FOUND {
        return Err(CoreError::new(
            ErrorKind::BadCredentials,
            "OAuth App Client ID was not found on GitHub; verify the Client ID and ensure Device Flow is enabled",
        )
        .with_status(404));
    }
    if !status.is_success() {
        return Err(classify_http_error(
            "GitHub OAuth",
            status,
            &resp_headers,
            None,
        ));
    }

    let parsed: DeviceCodeResponse = read_json_bounded(
        resp,
        MAX_METADATA_JSON_BYTES,
        "GitHub OAuth device flow",
        cancel,
    )
    .await?;

    if let Some(err_code) = parsed.error {
        let msg = match err_code.as_str() {
            "device_flow_disabled" => {
                "Device Flow is disabled on this OAuth App; enable it in GitHub OAuth App settings"
                    .to_string()
            }
            "incorrect_client_credentials" => {
                "OAuth App Client ID was rejected by GitHub".to_string()
            }
            _ => parsed
                .error_description
                .as_deref()
                .map(sanitize_remote_message)
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| {
                    format!("GitHub OAuth error: {}", sanitize_remote_message(&err_code))
                }),
        };
        return Err(CoreError::new(ErrorKind::BadCredentials, msg));
    }

    let device_code = parsed.device_code.ok_or_else(|| {
        CoreError::new(ErrorKind::Unknown, "missing device_code in OAuth response")
    })?;
    let user_code = parsed
        .user_code
        .ok_or_else(|| CoreError::new(ErrorKind::Unknown, "missing user_code in OAuth response"))?;
    let verification_uri_str = parsed.verification_uri.ok_or_else(|| {
        CoreError::new(
            ErrorKind::Unknown,
            "missing verification_uri in OAuth response",
        )
    })?;
    let verification_uri = Url::parse(&verification_uri_str).map_err(|e| {
        CoreError::new(
            ErrorKind::Unknown,
            format!("invalid verification_uri from GitHub: {e}"),
        )
    })?;
    let expected_web_origin = Url::parse(&format!("https://{host}/"))
        .map_err(|e| CoreError::validation(format!("invalid OAuth web origin: {e}")))?;
    let same_web_origin = ensure_same_origin(&expected_web_origin, &verification_uri, true).is_ok();
    let same_override =
        override_base.is_some_and(|ov| ensure_same_origin(ov, &verification_uri, false).is_ok());
    if !same_web_origin && !same_override {
        return Err(CoreError::validation(
            "refusing untrusted OAuth verification_uri from unexpected origin",
        ));
    }
    let expires_in = parsed.expires_in.unwrap_or(900).max(30);
    let interval_secs = parsed.interval.unwrap_or(5).max(5);

    Ok(DeviceFlowSession {
        hostname: host,
        client_id: cid,
        device_code: SecretString::from(device_code),
        user_code,
        verification_uri,
        interval_secs,
        expires_at: Utc::now() + chrono::Duration::seconds(expires_in.cast_signed()),
    })
}

/// Poll once for OAuth Device Flow completion (`POST /login/oauth/access_token`).
pub async fn poll_device_flow_once(
    http: &ForgeHttpClient,
    session: &mut DeviceFlowSession,
    override_base: Option<&Url>,
    cancel: &CancellationToken,
) -> Result<DeviceFlowPollOutcome, CoreError> {
    if cancel.is_cancelled() {
        return Err(CoreError::cancelled());
    }
    if Utc::now() >= session.expires_at {
        return Err(CoreError::new(
            ErrorKind::BadCredentials,
            "GitHub OAuth device code expired; start authorization again",
        ));
    }

    let base = device_flow_base_url(&session.hostname, override_base)?;
    let url = base
        .join("login/oauth/access_token")
        .map_err(|e| CoreError::validation(format!("invalid token URL: {e}")))?;

    let body = serde_json::json!({
        "client_id": session.client_id,
        "device_code": session.device_code.expose_secret(),
        "grant_type": "urn:ietf:params:oauth:grant-type:device_code",
    });
    let payload = serde_json::to_vec(&body)
        .map_err(|e| CoreError::new(ErrorKind::Unknown, format!("serialize body: {e}")))?;

    let mut headers = HeaderMap::new();
    headers.insert(ACCEPT, HeaderValue::from_static("application/json"));
    headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));

    let resp = http
        .send(Method::POST, url, headers, Some(payload), cancel)
        .await?;
    let status = resp.status();
    let resp_headers = resp.headers().clone();
    if status == reqwest::StatusCode::NOT_FOUND {
        return Err(CoreError::new(
            ErrorKind::BadCredentials,
            "OAuth App Client ID was not found on GitHub; verify the Client ID and ensure Device Flow is enabled",
        )
        .with_status(404));
    }
    if !status.is_success() {
        return Err(classify_http_error(
            "GitHub OAuth",
            status,
            &resp_headers,
            None,
        ));
    }

    let parsed: TokenExchangeResponse =
        read_json_bounded(resp, MAX_METADATA_JSON_BYTES, "GitHub OAuth token", cancel).await?;

    if let Some(token) = parsed.access_token.filter(|t| !t.is_empty()) {
        let scopes = parsed
            .scope
            .unwrap_or_default()
            .split([',', ' '])
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string)
            .collect();
        return Ok(DeviceFlowPollOutcome::Authorized {
            access_token: SecretString::from(token),
            scopes,
        });
    }

    match parsed.error.as_deref() {
        Some("authorization_pending") => Ok(DeviceFlowPollOutcome::Pending {
            next_interval: Duration::from_secs(session.interval_secs.max(5)),
        }),
        Some("slow_down") => {
            let next_secs = parsed
                .interval
                .unwrap_or(session.interval_secs + 5)
                .max(session.interval_secs + 5);
            session.interval_secs = next_secs;
            Ok(DeviceFlowPollOutcome::Pending {
                next_interval: Duration::from_secs(next_secs),
            })
        }
        Some("expired_token") => Err(CoreError::new(
            ErrorKind::BadCredentials,
            "GitHub OAuth device code expired",
        )),
        Some("access_denied") => Err(CoreError::new(
            ErrorKind::Cancelled,
            "GitHub OAuth authorization was denied by the user",
        )),
        Some(other) => Err(CoreError::new(
            ErrorKind::BadCredentials,
            parsed
                .error_description
                .as_deref()
                .map(sanitize_remote_message)
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| {
                    format!("GitHub OAuth error: {}", sanitize_remote_message(other))
                }),
        )),
        None => Err(CoreError::new(
            ErrorKind::Unknown,
            "GitHub OAuth returned neither access_token nor error",
        )),
    }
}
