//! ntfy Push-Relay Adapter (`/{topic}/auth`, `/v1/account`, `/{topic}/json?poll=1&since=all`).
//!
//! Features:
//! - Supports public topics (`ResolvedAuth::None`), Bearer tokens (`Authorization: Bearer <tk>`,
//!   exact capital `B` required by ntfy `server_auth.go`), and HTTP Basic Auth
//! - Supports single and comma-separated multi-topic subscriptions (up to 150 topics)
//! - Verifies topic readability via `GET /{topic}/auth` (never `HEAD`, never `since=0`)
//! - Streams bounded NDJSON from `GET /{topic}/json?poll=1&since=all`, filtering strictly to
//!   `event == "message"`
//! - Uses ForgeCue `LocalWatermark` read/dismiss ownership (`mark_as_read` / `mark_as_done` succeed
//!   locally without mutating the shared pub/sub broker)

use async_trait::async_trait;
use chrono::DateTime;
use forgecue_models::{
    Account, AuthenticatedUser, ContainerKind, CoreError, ErrorKind, ForgeKind, IssueField, Label,
    Notification, NotificationReason, PlatformKind, Repository, RepositoryOwner, Subject,
    SubjectType, Urgency, UserType,
};
use reqwest::header::{ACCEPT, HeaderMap, HeaderValue};
use reqwest::{Method, StatusCode};
use secrecy::ExposeSecret;
use serde::Deserialize;
use tokio_util::sync::CancellationToken;
use url::Url;

use crate::http::{
    ForgeHttpClient, MAX_LIST_JSON_BYTES, MAX_METADATA_JSON_BYTES, append_path_segments,
    build_basic_auth_header_value, classify_http_error, insert_auth_header, normalize_base_url,
    normalize_http_resource_url, parse_exhausted_rate_limit_reset, parse_safe_web_url,
    read_bytes_bounded, read_json_bounded, static_url, validate_path_segment,
};
use crate::traits::{
    AccountWebUrls, ActionOutcome, AuthVerifyRequest, AuthenticatedAccountInfo, ForgeAdapter,
    ListNotificationsOptions, ListNotificationsOutcome, ResolvedAuth, UrlResolveIntent,
};

const NTFY_MAX_TOPICS: usize = 150;
const NTFY_MAX_TOPIC_LEN: usize = 64;
const NTFY_MAX_TITLE_CHARS: usize = 200;
const NTFY_MAX_BODY_CHARS: usize = 500;
const NTFY_MAX_TAGS: usize = 20;
const NTFY_DEFAULT_TAG_COLOR: &str = "6e7781";

/// ntfy pub/sub push notification adapter (`ntfy.sh` & self-hosted).
#[derive(Debug, Clone)]
pub struct NtfyAdapter {
    http: ForgeHttpClient,
    base_url_override: Option<Url>,
}

impl NtfyAdapter {
    pub fn new(http: ForgeHttpClient) -> Self {
        Self {
            http,
            base_url_override: None,
        }
    }

    pub fn with_base_url_override(http: ForgeHttpClient, base_url: Url) -> Self {
        Self {
            http,
            base_url_override: Some(normalize_base_url(base_url)),
        }
    }

    fn api_origin_url(&self, origin: &str) -> Result<Url, CoreError> {
        if let Some(ov) = &self.base_url_override {
            return Ok(ov.clone());
        }
        Url::parse(origin)
            .map(normalize_base_url)
            .map_err(|e| CoreError::validation(format!("invalid ntfy origin URL: {e}")))
    }

    fn build_headers(auth: &ResolvedAuth) -> Result<HeaderMap, CoreError> {
        let mut headers = HeaderMap::new();
        headers.insert(ACCEPT, HeaderValue::from_static("application/json"));

        match auth {
            ResolvedAuth::None => Ok(headers),
            ResolvedAuth::Token(secret) => {
                let token = secret.expose_secret().trim();
                if token.is_empty() || token.chars().any(|c| c.is_whitespace() || c.is_control()) {
                    return Err(CoreError::validation(
                        "ntfy access token must be non-empty without whitespace or control characters",
                    ));
                }
                // Exact capital `B` in `Bearer` required by ntfy `server_auth.go`.
                insert_auth_header(&mut headers, &format!("Bearer {token}"))?;
                Ok(headers)
            }
            ResolvedAuth::Basic { username, token } => {
                let value = build_basic_auth_header_value(username, token.expose_secret(), "ntfy")?;
                insert_auth_header(&mut headers, &value)?;
                Ok(headers)
            }
            ResolvedAuth::GitHubCli { .. } => Err(CoreError::validation(
                "ntfy does not support GitHub CLI authentication",
            )),
        }
    }
}

/// Parse and validate an ntfy topic URL (`https://ntfy.sh/my-topic`, `ntfy.sh/t1,t2`, etc.).
///
/// Returns `(origin_url, topic_segment)` where each comma-separated topic matches
/// `^[-_A-Za-z0-9]{1,64}$` (1..=150 topics) and rejects query strings, fragments, or subpaths.
pub fn parse_ntfy_topic_url(raw: &str) -> Result<(String, String), CoreError> {
    let trimmed = raw.trim();
    if trimmed.contains('#') {
        return Err(CoreError::validation(
            "ntfy topic URL must not include a fragment",
        ));
    }
    let normalized = normalize_http_resource_url(trimmed, "ntfy")?;
    let parsed = Url::parse(&normalized)
        .map_err(|e| CoreError::validation(format!("invalid ntfy topic URL: {e}")))?;

    if parsed.query().is_some() || parsed.fragment().is_some() {
        return Err(CoreError::validation(
            "ntfy topic URL must not include query parameters or fragments",
        ));
    }

    let host = parsed
        .host_str()
        .filter(|h| !h.is_empty())
        .ok_or_else(|| CoreError::validation("ntfy topic URL missing host"))?;

    let path_trimmed = parsed.path().trim_matches('/');
    if path_trimmed.is_empty() || path_trimmed.contains('/') {
        return Err(CoreError::validation(
            "ntfy URL must include a single topic path segment (e.g. https://ntfy.sh/my-topic)",
        ));
    }

    let topics: Vec<&str> = path_trimmed.split(',').collect();
    if topics.is_empty() || topics.len() > NTFY_MAX_TOPICS {
        return Err(CoreError::validation(format!(
            "ntfy URL must specify between 1 and {NTFY_MAX_TOPICS} topics"
        )));
    }
    for topic in &topics {
        let valid = !topic.is_empty()
            && topic.len() <= NTFY_MAX_TOPIC_LEN
            && topic
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
        if !valid {
            return Err(CoreError::validation(
                "each ntfy topic must be 1..=64 characters matching [-_A-Za-z0-9]",
            ));
        }
    }

    let mut origin = format!("{}://{}", parsed.scheme(), host.to_ascii_lowercase());
    if let Some(port) = parsed.port() {
        use std::fmt::Write as _;
        let _ = write!(origin, ":{port}");
    }
    Ok((origin, path_trimmed.to_string()))
}

fn build_topic_endpoint(origin: &Url, topic: &str, suffix: &str) -> Result<Url, CoreError> {
    let clean_suffix = validate_path_segment(suffix)?;
    let mut url = origin.clone();
    {
        let mut segs = url
            .path_segments_mut()
            .map_err(|()| CoreError::validation("ntfy origin URL cannot be a base"))?;
        segs.pop_if_empty();
        // `topic` is validated by `parse_ntfy_topic_url` to strictly match `[-_A-Za-z0-9,]+`.
        segs.push(topic);
        segs.push(clean_suffix);
    }
    Ok(url)
}

#[derive(Debug, Deserialize)]
struct NtfyAuthResponseDto {
    #[serde(default)]
    success: Option<bool>,
}

#[derive(Debug, Deserialize)]
struct NtfyAccountDto {
    #[serde(default)]
    username: Option<String>,
}

#[derive(Debug, Deserialize)]
struct NtfyEventDto {
    #[serde(default)]
    id: String,
    #[serde(default)]
    time: i64,
    #[serde(default)]
    event: String,
    #[serde(default)]
    topic: String,
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    message: Option<String>,
    #[serde(default)]
    priority: Option<u8>,
    #[serde(default)]
    tags: Vec<String>,
    #[serde(default)]
    click: Option<String>,
}

#[async_trait]
impl ForgeAdapter for NtfyAdapter {
    fn forge_kind(&self) -> ForgeKind {
        ForgeKind::Ntfy
    }

    fn validate_hostname(&self, hostname: &str) -> Result<String, CoreError> {
        let (origin, topic) = parse_ntfy_topic_url(hostname)?;
        Ok(format!("{origin}/{topic}"))
    }

    fn validate_token(&self, token: &str) -> Result<(), CoreError> {
        let trimmed = token.trim();
        if trimmed.is_empty() || trimmed.chars().any(|c| c.is_whitespace() || c.is_control()) {
            return Err(CoreError::validation(
                "ntfy token must be non-empty without whitespace or control characters",
            ));
        }
        Ok(())
    }

    async fn fetch_authenticated_user(
        &self,
        req: &AuthVerifyRequest,
        cancel: &CancellationToken,
    ) -> Result<AuthenticatedAccountInfo, CoreError> {
        let (origin, topic) = parse_ntfy_topic_url(&req.hostname)?;
        let api_origin = self.api_origin_url(&origin)?;
        let headers = Self::build_headers(&req.auth)?;

        // Never use HEAD (404 on ntfy) or since=0 (replays up to 10 MiB);
        // `GET /{topic}/auth` verifies read permission for public, private, and multi-topic URLs.
        let auth_url = build_topic_endpoint(&api_origin, &topic, "auth")?;
        let is_authenticated = !matches!(req.auth, ResolvedAuth::None);

        let (auth_res, account_res) = if is_authenticated {
            let acc_url = append_path_segments(&api_origin, &["v1", "account"])?;
            let (a, b) = tokio::join!(
                self.http
                    .send(Method::GET, auth_url, headers.clone(), None, cancel),
                self.http.send(Method::GET, acc_url, headers, None, cancel),
            );
            (a, Some(b))
        } else {
            (
                self.http
                    .send(Method::GET, auth_url, headers, None, cancel)
                    .await,
                None,
            )
        };

        let auth_resp = auth_res?;
        if !auth_resp.status().is_success() {
            return Err(classify_http_error(
                "ntfy",
                auth_resp.status(),
                auth_resp.headers(),
                None,
            ));
        }
        if let Ok(parsed) = read_json_bounded::<NtfyAuthResponseDto>(
            auth_resp,
            MAX_METADATA_JSON_BYTES,
            "ntfy /auth",
            cancel,
        )
        .await
            && parsed.success == Some(false)
        {
            return Err(CoreError::new(
                ErrorKind::ActionForbidden,
                "ntfy denied read access to topic",
            )
            .with_status(403));
        }

        let mut resolved_username: Option<String> = None;
        if let Some(acc_result) = account_res {
            match acc_result {
                Ok(r) if r.status() == StatusCode::UNAUTHORIZED => {
                    return Err(classify_http_error("ntfy", r.status(), r.headers(), None));
                }
                Ok(r) if r.status().is_success() => {
                    resolved_username = read_json_bounded::<NtfyAccountDto>(
                        r,
                        MAX_METADATA_JSON_BYTES,
                        "ntfy /v1/account",
                        cancel,
                    )
                    .await
                    .ok()
                    .and_then(|dto| dto.username)
                    .map(|u| u.trim().to_string())
                    .filter(|u| !u.is_empty() && u != "everyone");
                }
                Err(err) if err.kind == ErrorKind::Cancelled => return Err(err),
                _ => {}
            }
        }

        if resolved_username.is_none()
            && let ResolvedAuth::Basic { username, .. } = &req.auth
        {
            let trimmed = username.trim();
            if !trimmed.is_empty() {
                resolved_username = Some(trimmed.to_string());
            }
        }

        let (user_id, login) = match resolved_username {
            Some(username) => (format!("{username}@{topic}"), username),
            None => (topic.clone(), topic),
        };

        Ok(AuthenticatedAccountInfo {
            user: AuthenticatedUser {
                id: user_id,
                login,
                name: None,
                avatar_url: None,
            },
            platform: PlatformKind::detect(&ForgeKind::Ntfy, &origin),
            version: None,
            scopes: Vec::new(),
            resolved_cli_identity: None,
        })
    }

    async fn list_notifications(
        &self,
        account: &Account,
        auth_val: &ResolvedAuth,
        _options: &ListNotificationsOptions,
        cancel: &CancellationToken,
    ) -> Result<ListNotificationsOutcome, CoreError> {
        let (origin, topic) = parse_ntfy_topic_url(&account.hostname)?;
        let api_origin = self.api_origin_url(&origin)?;
        let headers = Self::build_headers(auth_val)?;

        let mut url = build_topic_endpoint(&api_origin, &topic, "json")?;
        {
            let mut qp = url.query_pairs_mut();
            qp.append_pair("poll", "1");
            qp.append_pair("since", "all");
        }

        let resp = self
            .http
            .send(Method::GET, url, headers, None, cancel)
            .await?;
        let resp_headers = resp.headers().clone();
        let rate_limit_reset_at = parse_exhausted_rate_limit_reset(&resp_headers);

        if !resp.status().is_success() {
            return Err(classify_http_error(
                "ntfy",
                resp.status(),
                &resp_headers,
                None,
            ));
        }

        let bytes = read_bytes_bounded(resp, MAX_LIST_JSON_BYTES, "ntfy messages", cancel).await?;
        let text = std::str::from_utf8(&bytes).map_err(|_| {
            CoreError::new(
                ErrorKind::Unknown,
                "ntfy response payload was not valid UTF-8",
            )
        })?;

        let web_origin = Url::parse(&origin).unwrap_or_else(|_| static_url("https://ntfy.sh"));
        let default_topic = topic.split(',').next().unwrap_or(topic.as_str());
        let mut notifications = Vec::new();

        for line in text.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            let dto: NtfyEventDto = serde_json::from_str(trimmed).map_err(|e| {
                CoreError::new(
                    ErrorKind::Unknown,
                    format!("invalid ntfy NDJSON event: {e}"),
                )
            })?;
            if dto.event != "message" || dto.id.trim().is_empty() {
                continue;
            }
            notifications.push(transform_ntfy_message(
                account,
                dto,
                &web_origin,
                default_topic,
            ));
        }

        Ok(ListNotificationsOutcome::Fetched {
            notifications,
            etag: None,
            last_modified: None,
            poll_interval_secs: None,
            rate_limit_reset_at,
            sso_required: false,
        })
    }

    async fn mark_as_read(
        &self,
        _account: &Account,
        _auth_val: &ResolvedAuth,
        notification_ids: &[String],
        _cancel: &CancellationToken,
    ) -> Vec<ActionOutcome> {
        ActionOutcome::all_ok(notification_ids)
    }

    async fn mark_as_done(
        &self,
        _account: &Account,
        _auth_val: &ResolvedAuth,
        notification_ids: &[String],
        _cancel: &CancellationToken,
    ) -> Vec<ActionOutcome> {
        ActionOutcome::all_ok(notification_ids)
    }

    async fn unsubscribe(
        &self,
        _account: &Account,
        _auth_val: &ResolvedAuth,
        _notification_id: &str,
        _cancel: &CancellationToken,
    ) -> Result<(), CoreError> {
        Err(CoreError::unsupported(
            "ntfy does not support thread unsubscribe",
        ))
    }

    async fn resolve_notification_url(
        &self,
        _account: &Account,
        _auth_val: &ResolvedAuth,
        notification: &Notification,
        _intent: UrlResolveIntent,
        _cancel: &CancellationToken,
    ) -> Result<Url, CoreError> {
        Ok(notification
            .subject
            .html_url
            .clone()
            .unwrap_or_else(|| notification.default_web_url()))
    }

    fn account_web_urls(&self, account: &Account) -> AccountWebUrls {
        let Ok((origin, topic)) = parse_ntfy_topic_url(&account.hostname) else {
            let fallback = static_url("https://ntfy.sh");
            return AccountWebUrls {
                profile: None,
                settings: append_path_segments(&fallback, &["app"]).ok(),
                issues: None,
                pull_requests: None,
                notifications: Some(fallback),
                pat_settings: None,
            };
        };

        let origin_url = Url::parse(&origin).unwrap_or_else(|_| static_url("https://ntfy.sh"));
        let settings = append_path_segments(&origin_url, &["app"]).ok();
        let notifications = Url::parse(&format!("{origin}/{topic}")).ok();

        AccountWebUrls {
            profile: None,
            settings,
            issues: None,
            pull_requests: None,
            notifications,
            pat_settings: None,
        }
    }
}

fn transform_ntfy_message(
    account: &Account,
    dto: NtfyEventDto,
    web_origin: &Url,
    default_topic: &str,
) -> Notification {
    let msg_topic = if dto.topic.trim().is_empty() {
        default_topic.to_string()
    } else {
        dto.topic.trim().to_string()
    };

    let host = web_origin.host_str().unwrap_or("ntfy.sh").to_string();
    let topic_web_url =
        append_path_segments(web_origin, &[&msg_topic]).unwrap_or_else(|_| web_origin.clone());

    let repository = Repository {
        name: msg_topic.clone(),
        full_name: format!("{host}/{msg_topic}"),
        html_url: topic_web_url.clone(),
        owner: RepositoryOwner {
            login: host,
            avatar_url: None,
            user_type: UserType::Organization,
        },
        kind: ContainerKind::Topic,
    };

    let body_trimmed = dto.message.as_deref().map(str::trim).unwrap_or_default();
    let raw_title = dto
        .title
        .as_deref()
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .or_else(|| {
            body_trimmed
                .lines()
                .map(str::trim)
                .find(|line| !line.is_empty())
        })
        .unwrap_or(&msg_topic);
    let title = truncate_chars(raw_title, NTFY_MAX_TITLE_CHARS);

    let click_url = dto
        .click
        .as_deref()
        .and_then(parse_safe_web_url)
        .unwrap_or(topic_web_url);

    let mut subject = Subject::base(title.clone(), SubjectType::Message, None, None);
    subject.html_url = Some(click_url);

    let labels: Vec<Label> = dto
        .tags
        .into_iter()
        .map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty())
        .take(NTFY_MAX_TAGS)
        .map(|name| Label {
            name,
            color: NTFY_DEFAULT_TAG_COLOR.to_string(),
        })
        .collect();
    if !labels.is_empty() {
        subject.label_count = Some(labels.len() as u32);
        subject.labels = labels;
    }

    if !body_trimmed.is_empty() && body_trimmed != title {
        let excerpt = truncate_chars(body_trimmed, NTFY_MAX_BODY_CHARS);
        subject.excerpt = Some(excerpt.clone());
        subject.issue_fields.push(IssueField {
            name: "Message".to_string(),
            value: excerpt,
            fill_color: None,
        });
    }
    if let Some(priority) = dto.priority {
        subject.urgency = Some(match priority {
            5 => Urgency::Urgent,
            4 => Urgency::High,
            3 => Urgency::Normal,
            _ => Urgency::Low,
        });
        let (value, fill_color) = ntfy_priority_display(priority);
        subject.issue_fields.push(IssueField {
            name: "Priority".to_string(),
            value,
            fill_color,
        });
    } else {
        subject.urgency = Some(Urgency::Normal);
    }
    subject.enriched = true;

    let reason = if dto.priority.unwrap_or(3) >= 4 {
        NotificationReason::Alert
    } else {
        NotificationReason::Broadcast
    };

    Notification {
        id: dto.id.trim().to_string(),
        account_id: account.id.clone(),
        forge: ForgeKind::Ntfy,
        unread: true,
        updated_at: DateTime::from_timestamp(dto.time, 0).unwrap_or(DateTime::UNIX_EPOCH),
        reason,
        subject,
        repository,
        order: 0,
        forge_metadata: None,
    }
}

fn ntfy_priority_display(priority: u8) -> (String, Option<String>) {
    match priority {
        5 => ("5 (Urgent)".to_string(), Some("RED".to_string())),
        4 => ("4 (High)".to_string(), Some("ORANGE".to_string())),
        3 => ("3 (Default)".to_string(), None),
        2 => ("2 (Low)".to_string(), None),
        1 => ("1 (Min)".to_string(), None),
        other => (other.to_string(), None),
    }
}

fn truncate_chars(input: &str, max_chars: usize) -> String {
    let mut chars = input.chars();
    let prefix: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() && max_chars > 1 {
        let mut truncated: String = prefix.chars().take(max_chars - 1).collect();
        truncated.push('…');
        truncated
    } else {
        prefix
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_ntfy_topic_url_accepts_single_multi_and_shorthand_and_rejects_invalid() {
        assert_eq!(
            parse_ntfy_topic_url("ntfy.sh/my-topic").expect("ok"),
            ("https://ntfy.sh".to_string(), "my-topic".to_string())
        );
        assert_eq!(
            parse_ntfy_topic_url("https://ntfy.example.com:8443/alerts,deploys_prod").expect("ok"),
            (
                "https://ntfy.example.com:8443".to_string(),
                "alerts,deploys_prod".to_string()
            )
        );
        assert!(parse_ntfy_topic_url("https://ntfy.sh/").is_err());
        assert!(parse_ntfy_topic_url("https://ntfy.sh/a/b").is_err());
        assert!(parse_ntfy_topic_url("https://ntfy.sh/my-topic?poll=1").is_err());
        assert!(parse_ntfy_topic_url("https://ntfy.sh/my-topic#frag").is_err());
        assert!(parse_ntfy_topic_url("https://ntfy.sh/bad topic").is_err());
        assert!(parse_ntfy_topic_url("https://ntfy.sh/bad$topic").is_err());
        assert!(parse_ntfy_topic_url("https://ntfy.sh/a,,b").is_err());
        let too_long = format!("https://ntfy.sh/{}", "a".repeat(65));
        assert!(parse_ntfy_topic_url(&too_long).is_err());
        let too_many = format!(
            "https://ntfy.sh/{}",
            (0..151)
                .map(|i| format!("t{i}"))
                .collect::<Vec<_>>()
                .join(",")
        );
        assert!(parse_ntfy_topic_url(&too_many).is_err());
    }
}
