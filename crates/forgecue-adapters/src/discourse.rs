//! Discourse Developer Community Adapter.
//!
//! Features:
//! - Supports subpath deployments (`normalize_service_base_url`, e.g., `https://example.com/forum`)
//! - Supports both official Discourse authentication modes:
//!   - User API Key (`User-Api-Key: <key>` via `ResolvedAuth::Token`)
//!   - Admin / All-Users API Key (`Api-Key` + `Api-Username` via `ResolvedAuth::Basic`)
//! - Handles `/session/current.json` (mapping unauthenticated 404 -> `BadCredentials`) with
//!   `/u/{username}.json` fallback for Admin API keys
//! - Same-origin guarded `load_more_notifications` / offset pagination without `recent=true`
//! - Safe single-ID `PUT /notifications/mark-read.json` (`{"id": <u64>}`, never empty `{}`)

use std::collections::HashSet;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use forgecue_models::{
    Account, AuthenticatedUser, ContainerKind, CoreError, ErrorKind, ForgeKind, Notification,
    NotificationReason, NotificationUser, PlatformKind, Repository, RepositoryOwner, Subject,
    SubjectType, UserType,
};
use reqwest::header::{ACCEPT, CONTENT_TYPE, HeaderMap, HeaderName, HeaderValue};
use reqwest::{Method, StatusCode};
use secrecy::ExposeSecret;
use serde::Deserialize;
use serde_json::json;
use tokio_util::sync::CancellationToken;
use url::Url;

use crate::http::{
    ForgeHttpClient, MAX_LIST_JSON_BYTES, MAX_METADATA_JSON_BYTES, append_path_segments,
    classify_http_error, ensure_same_origin, insert_header, insert_sensitive_header,
    normalize_base_url, normalize_service_base_url, parse_exhausted_rate_limit_reset,
    parse_rfc3339_or_epoch, parse_safe_web_url, read_json_bounded, static_url,
    validate_path_segment,
};
use crate::traits::{
    AccountWebUrls, ActionOutcome, AuthVerifyRequest, AuthenticatedAccountInfo, ForgeAdapter,
    ListNotificationsOptions, ListNotificationsOutcome, ResolvedAuth, UrlResolveIntent,
};

const DISCOURSE_PAGE_SIZE: usize = 60;
const DISCOURSE_MAX_PAGES: u32 = 20;

/// Discourse forum adapter (`/notifications.json`, `/session/current.json`).
#[derive(Debug, Clone)]
pub struct DiscourseAdapter {
    http: ForgeHttpClient,
    base_url_override: Option<Url>,
}

impl DiscourseAdapter {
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

    fn api_base_url(&self, hostname: &str) -> Result<Url, CoreError> {
        if let Some(ov) = &self.base_url_override {
            return Ok(ov.clone());
        }
        let norm = normalize_service_base_url(hostname, "Discourse")?;
        Url::parse(&format!("{norm}/"))
            .map_err(|e| CoreError::validation(format!("invalid Discourse base URL: {e}")))
    }

    fn build_headers(auth: &ResolvedAuth) -> Result<HeaderMap, CoreError> {
        let mut headers = HeaderMap::new();
        headers.insert(ACCEPT, HeaderValue::from_static("application/json"));

        match auth {
            ResolvedAuth::Token(secret) => {
                let key = secret.expose_secret().trim();
                if key.is_empty() || key.chars().any(|c| c.is_whitespace() || c.is_control()) {
                    return Err(CoreError::validation(
                        "Discourse User-Api-Key must be non-empty without whitespace or control characters",
                    ));
                }
                insert_sensitive_header(
                    &mut headers,
                    HeaderName::from_static("user-api-key"),
                    key,
                )?;
            }
            ResolvedAuth::Basic { username, token } => {
                let user = username.trim();
                let key = token.expose_secret().trim();
                if user.is_empty() || user.chars().any(char::is_control) {
                    return Err(CoreError::validation(
                        "Discourse Api-Username must be non-empty without control characters",
                    ));
                }
                if key.is_empty() || key.chars().any(|c| c.is_whitespace() || c.is_control()) {
                    return Err(CoreError::validation(
                        "Discourse Api-Key must be non-empty without whitespace or control characters",
                    ));
                }
                insert_sensitive_header(&mut headers, HeaderName::from_static("api-key"), key)?;
                insert_header(&mut headers, HeaderName::from_static("api-username"), user)?;
            }
            _ => {
                return Err(CoreError::validation(
                    "Discourse requires a User API Key or Admin API Key with username",
                ));
            }
        }
        Ok(headers)
    }

    async fn fetch_user_profile_fallback(
        &self,
        api_base: &Url,
        headers: HeaderMap,
        username: &str,
        cancel: &CancellationToken,
    ) -> Result<DiscourseUserDto, CoreError> {
        let clean_user = validate_path_segment(username)?;
        let seg = format!("{clean_user}.json");
        let url = append_path_segments(api_base, &["u", &seg])?;
        let resp = self
            .http
            .send(Method::GET, url, headers, None, cancel)
            .await?;
        let status = resp.status();
        if status == StatusCode::NOT_FOUND {
            return Err(CoreError::new(
                ErrorKind::BadCredentials,
                "Discourse rejected credentials or username not found (HTTP 404)",
            )
            .with_status(404));
        }
        if !status.is_success() {
            return Err(classify_http_error(
                "Discourse",
                status,
                resp.headers(),
                None,
            ));
        }
        let body: DiscourseUserProfileResponse = read_json_bounded(
            resp,
            MAX_METADATA_JSON_BYTES,
            "Discourse /u profile",
            cancel,
        )
        .await?;
        body.user.ok_or_else(|| {
            CoreError::new(
                ErrorKind::BadCredentials,
                "Discourse user profile response missing 'user'",
            )
        })
    }
}

#[derive(Debug, Deserialize)]
struct DiscourseSessionResponse {
    current_user: Option<DiscourseUserDto>,
}

#[derive(Debug, Deserialize)]
struct DiscourseUserProfileResponse {
    user: Option<DiscourseUserDto>,
}

#[derive(Debug, Deserialize)]
struct DiscourseUserDto {
    id: u64,
    username: String,
    name: Option<String>,
    avatar_template: Option<String>,
}

#[derive(Debug, Deserialize)]
struct DiscourseNotificationsResponse {
    #[serde(default)]
    notifications: Vec<DiscourseNotificationDto>,
    load_more_notifications: Option<String>,
}

#[derive(Debug, Deserialize)]
struct DiscourseNotificationDto {
    id: u64,
    notification_type: u32,
    #[serde(default)]
    read: bool,
    created_at: String,
    post_number: Option<u64>,
    topic_id: Option<u64>,
    slug: Option<String>,
    fancy_title: Option<String>,
    #[serde(default)]
    data: DiscourseNotificationDataDto,
}

#[derive(Debug, Default, Deserialize)]
struct DiscourseNotificationDataDto {
    topic_title: Option<String>,
    badge_id: Option<u64>,
    badge_name: Option<String>,
    badge_slug: Option<String>,
    display_username: Option<String>,
    original_username: Option<String>,
    display_name: Option<String>,
}

#[async_trait]
impl ForgeAdapter for DiscourseAdapter {
    fn forge_kind(&self) -> ForgeKind {
        ForgeKind::Discourse
    }

    fn validate_hostname(&self, hostname: &str) -> Result<String, CoreError> {
        normalize_service_base_url(hostname, "Discourse")
    }

    fn validate_token(&self, token: &str) -> Result<(), CoreError> {
        let trimmed = token.trim();
        if trimmed.is_empty() || trimmed.chars().any(|c| c.is_whitespace() || c.is_control()) {
            return Err(CoreError::validation(
                "Discourse API key must be non-empty without whitespace or control characters",
            ));
        }
        Ok(())
    }

    async fn fetch_authenticated_user(
        &self,
        req: &AuthVerifyRequest,
        cancel: &CancellationToken,
    ) -> Result<AuthenticatedAccountInfo, CoreError> {
        let norm_base = self.validate_hostname(&req.hostname)?;
        let api_base = self.api_base_url(&norm_base)?;
        let web_base = Url::parse(&format!("{norm_base}/")).unwrap_or_else(|_| api_base.clone());
        let headers = Self::build_headers(&req.auth)?;

        let session_url = append_path_segments(&api_base, &["session", "current.json"])?;
        let resp = self
            .http
            .send(Method::GET, session_url, headers.clone(), None, cancel)
            .await?;

        let user_dto = match resp.status() {
            s if s.is_success() => {
                let session: DiscourseSessionResponse = read_json_bounded(
                    resp,
                    MAX_METADATA_JSON_BYTES,
                    "Discourse /session/current.json",
                    cancel,
                )
                .await?;
                match session.current_user {
                    Some(u) => u,
                    None => {
                        return Err(CoreError::new(
                            ErrorKind::BadCredentials,
                            "Discourse session returned no authenticated user",
                        ));
                    }
                }
            }
            StatusCode::NOT_FOUND => match &req.auth {
                ResolvedAuth::Basic { username, .. } => {
                    self.fetch_user_profile_fallback(&api_base, headers, username, cancel)
                        .await?
                }
                _ => {
                    return Err(CoreError::new(
                        ErrorKind::BadCredentials,
                        "Discourse rejected credentials (HTTP 404 on /session/current.json)",
                    )
                    .with_status(404));
                }
            },
            StatusCode::FORBIDDEN if !resp.headers().contains_key(reqwest::header::RETRY_AFTER) => {
                return Err(CoreError::new(
                    ErrorKind::BadCredentials,
                    "Discourse rejected API key (HTTP 403 on /session/current.json)",
                )
                .with_status(403));
            }
            status => {
                return Err(classify_http_error(
                    "Discourse",
                    status,
                    resp.headers(),
                    None,
                ));
            }
        };

        Ok(AuthenticatedAccountInfo {
            user: AuthenticatedUser {
                id: user_dto.id.to_string(),
                login: user_dto.username,
                name: user_dto.name.filter(|s| !s.trim().is_empty()),
                avatar_url: resolve_discourse_avatar_url(
                    &web_base,
                    user_dto.avatar_template.as_deref(),
                ),
            },
            platform: PlatformKind::Discourse,
            version: None,
            scopes: Vec::new(),
            resolved_cli_identity: None,
        })
    }

    async fn list_notifications(
        &self,
        account: &Account,
        auth_val: &ResolvedAuth,
        options: &ListNotificationsOptions,
        cancel: &CancellationToken,
    ) -> Result<ListNotificationsOutcome, CoreError> {
        let api_base = self.api_base_url(&account.hostname)?;
        let web_base = Url::parse(&format!("{}/", account.origin_url().trim_end_matches('/')))
            .unwrap_or_else(|_| api_base.clone());
        let headers = Self::build_headers(auth_val)?;

        let max_pages = if options.fetch_all_pages {
            options.max_pages.clamp(1, DISCOURSE_MAX_PAGES)
        } else {
            1
        };

        let first_url = build_notifications_url(&api_base, 0, options.fetch_read)?;
        let mut seen_urls: HashSet<String> = HashSet::new();
        seen_urls.insert(first_url.as_str().to_string());

        let mut next_url = Some(first_url);
        let mut page: u32 = 0;
        let mut offset: usize = 0;
        let mut all = Vec::new();
        let mut rate_limit_reset_at: Option<DateTime<Utc>> = None;

        while let Some(url) = next_url.take() {
            page += 1;
            if page > 1
                && let Err(err) = ensure_same_origin(&api_base, &url, api_base.scheme() == "https")
            {
                return Err(err.with_page_error(true));
            }

            let resp = match self
                .http
                .send(Method::GET, url, headers.clone(), None, cancel)
                .await
            {
                Ok(r) => r,
                Err(err) => {
                    return Err(if page > 1 {
                        err.with_page_error(true)
                    } else {
                        err
                    });
                }
            };

            let resp_headers = resp.headers().clone();
            if let Some(rl) = parse_exhausted_rate_limit_reset(&resp_headers) {
                rate_limit_reset_at = Some(rl);
            }

            if !resp.status().is_success() {
                let mut err = classify_http_error("Discourse", resp.status(), &resp_headers, None);
                if page > 1 {
                    err = err.with_page_error(true);
                }
                return Err(err);
            }

            let payload: DiscourseNotificationsResponse = match read_json_bounded(
                resp,
                MAX_LIST_JSON_BYTES,
                "Discourse notifications",
                cancel,
            )
            .await
            {
                Ok(v) => v,
                Err(err) => {
                    return Err(if page > 1 {
                        err.with_page_error(true)
                    } else {
                        err
                    });
                }
            };

            let batch_len = payload.notifications.len();
            for dto in payload.notifications {
                if !options.fetch_read && dto.read {
                    continue;
                }
                all.push(transform_discourse_notification(account, &web_base, &dto));
            }

            if options.fetch_all_pages && page < max_pages && batch_len > 0 {
                next_url = resolve_next_page_url(
                    &api_base,
                    payload.load_more_notifications.as_deref(),
                    batch_len,
                    &mut offset,
                    options.fetch_read,
                    &mut seen_urls,
                )?;
            }
        }

        Ok(ListNotificationsOutcome::Fetched {
            notifications: all,
            etag: None,
            last_modified: None,
            poll_interval_secs: None,
            rate_limit_reset_at,
            sso_required: false,
        })
    }

    async fn mark_as_read(
        &self,
        account: &Account,
        auth_val: &ResolvedAuth,
        notification_ids: &[String],
        cancel: &CancellationToken,
    ) -> Vec<ActionOutcome> {
        if notification_ids.is_empty() {
            return Vec::new();
        }
        let api_base = match self.api_base_url(&account.hostname) {
            Ok(b) => b,
            Err(e) => return ActionOutcome::all_failed(notification_ids, &e),
        };
        let mut headers = match Self::build_headers(auth_val) {
            Ok(h) => h,
            Err(e) => return ActionOutcome::all_failed(notification_ids, &e),
        };
        headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));

        let url = match append_path_segments(&api_base, &["notifications", "mark-read.json"]) {
            Ok(u) => u,
            Err(e) => return ActionOutcome::all_failed(notification_ids, &e),
        };

        let mut outcomes = Vec::with_capacity(notification_ids.len());
        for id in notification_ids {
            if cancel.is_cancelled() {
                outcomes.push(ActionOutcome {
                    notification_id: id.clone(),
                    result: Err(CoreError::cancelled()),
                });
                break;
            }
            let res = self
                .mark_single_notification_read(&url, &headers, id, cancel)
                .await;
            let was_cancelled = res.as_ref().is_err_and(CoreError::is_cancelled);
            outcomes.push(ActionOutcome {
                notification_id: id.clone(),
                result: res,
            });
            if was_cancelled {
                break;
            }
        }
        outcomes
    }

    async fn mark_as_done(
        &self,
        account: &Account,
        auth_val: &ResolvedAuth,
        notification_ids: &[String],
        cancel: &CancellationToken,
    ) -> Vec<ActionOutcome> {
        self.mark_as_read(account, auth_val, notification_ids, cancel)
            .await
    }

    async fn unsubscribe(
        &self,
        _account: &Account,
        _auth_val: &ResolvedAuth,
        _notification_id: &str,
        _cancel: &CancellationToken,
    ) -> Result<(), CoreError> {
        Err(CoreError::unsupported(
            "Discourse does not support thread unsubscribe",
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
        if let Some(html) = &notification.subject.html_url {
            return Ok(html.clone());
        }
        Ok(notification.default_web_url())
    }

    fn account_web_urls(&self, account: &Account) -> AccountWebUrls {
        let base = Url::parse(&account.origin_url())
            .unwrap_or_else(|_| static_url("https://meta.discourse.org"));
        let login = account.user.login.as_str();
        let mk = |segs: &[&str]| append_path_segments(&base, segs).unwrap_or_else(|_| base.clone());
        AccountWebUrls {
            profile: Some(mk(&["u", login])),
            settings: Some(mk(&["u", login, "preferences"])),
            issues: None,
            pull_requests: None,
            notifications: Some(mk(&["u", login, "notifications"])),
            pat_settings: Some(mk(&["u", login, "preferences", "security"])),
        }
    }
}

impl DiscourseAdapter {
    async fn mark_single_notification_read(
        &self,
        url: &Url,
        headers: &HeaderMap,
        id: &str,
        cancel: &CancellationToken,
    ) -> Result<(), CoreError> {
        let parsed_id = id
            .trim()
            .parse::<u64>()
            .ok()
            .filter(|&n| n > 0)
            .ok_or_else(|| {
                CoreError::validation("Discourse notification ID must be a positive integer")
            })?;
        // CRITICAL: Never send an empty `{}` body, which marks ALL notifications read on Discourse.
        let body = serde_json::to_vec(&json!({ "id": parsed_id })).map_err(|e| {
            CoreError::new(
                ErrorKind::Unknown,
                format!("serialize Discourse mark-read payload: {e}"),
            )
        })?;
        let resp = self
            .http
            .send(
                Method::PUT,
                url.clone(),
                headers.clone(),
                Some(body),
                cancel,
            )
            .await?;
        if !resp.status().is_success() {
            return Err(classify_http_error(
                "Discourse",
                resp.status(),
                resp.headers(),
                None,
            ));
        }
        Ok(())
    }
}

fn build_notifications_url(
    api_base: &Url,
    offset: usize,
    fetch_read: bool,
) -> Result<Url, CoreError> {
    let mut url = append_path_segments(api_base, &["notifications.json"])?;
    {
        let mut qp = url.query_pairs_mut();
        qp.append_pair("limit", &DISCOURSE_PAGE_SIZE.to_string());
        qp.append_pair("offset", &offset.to_string());
        qp.append_pair("silent", "true");
        if !fetch_read {
            qp.append_pair("filter", "unread");
        }
    }
    Ok(url)
}

fn resolve_next_page_url(
    api_base: &Url,
    load_more: Option<&str>,
    batch_len: usize,
    offset: &mut usize,
    fetch_read: bool,
    seen_urls: &mut HashSet<String>,
) -> Result<Option<Url>, CoreError> {
    if let Some(raw_more) = load_more.map(str::trim).filter(|s| !s.is_empty()) {
        let parsed = Url::parse(raw_more)
            .or_else(|_| api_base.join(raw_more))
            .map_err(|e| {
                CoreError::validation(format!(
                    "invalid Discourse load_more_notifications URL: {e}"
                ))
                .with_page_error(true)
            })?;
        ensure_same_origin(api_base, &parsed, api_base.scheme() == "https")
            .map_err(|e| e.with_page_error(true))?;
        if seen_urls.insert(parsed.as_str().to_string()) {
            return Ok(Some(parsed));
        }
        return Ok(None);
    }

    if batch_len >= DISCOURSE_PAGE_SIZE {
        *offset = offset.saturating_add(batch_len);
        let fallback = build_notifications_url(api_base, *offset, fetch_read)
            .map_err(|e| e.with_page_error(true))?;
        if seen_urls.insert(fallback.as_str().to_string()) {
            return Ok(Some(fallback));
        }
    }
    Ok(None)
}

fn resolve_discourse_avatar_url(base: &Url, avatar_template: Option<&str>) -> Option<Url> {
    let raw = avatar_template?.trim();
    if raw.is_empty() {
        return None;
    }
    let expanded = raw.replace("{size}", "120");
    if let Some(abs) = parse_safe_web_url(&expanded) {
        return Some(abs);
    }
    base.join(&expanded)
        .ok()
        .and_then(|u| parse_safe_web_url(u.as_str()))
}

fn map_discourse_reason(notification_type: u32) -> NotificationReason {
    match notification_type {
        1 | 29 | 32 => NotificationReason::Mention,
        15 => NotificationReason::TeamMention,
        2 | 3 | 33 => NotificationReason::Reply,
        6 | 7 | 9 | 17 | 30 => NotificationReason::Comment,
        13 | 31 => NotificationReason::Invitation,
        34 => NotificationReason::Assign,
        _ => NotificationReason::Subscribed,
    }
}

fn build_discourse_web_url(web_base: &Url, dto: &DiscourseNotificationDto) -> Url {
    if let Some(topic_id) = dto.topic_id {
        let slug = dto
            .slug
            .as_deref()
            .and_then(|s| validate_path_segment(s).ok())
            .unwrap_or("-");
        let tid = topic_id.to_string();
        if let Some(post_num) = dto.post_number.filter(|&n| n > 0) {
            let pnum = post_num.to_string();
            if let Ok(u) = append_path_segments(web_base, &["t", slug, &tid, &pnum]) {
                return u;
            }
        }
        if let Ok(u) = append_path_segments(web_base, &["t", slug, &tid]) {
            return u;
        }
    }

    if dto.notification_type == 12
        && let Some(badge_id) = dto.data.badge_id
    {
        let bid = badge_id.to_string();
        if let Some(bslug) = dto
            .data
            .badge_slug
            .as_deref()
            .and_then(|s| validate_path_segment(s).ok())
            && let Ok(u) = append_path_segments(web_base, &["badges", &bid, bslug])
        {
            return u;
        }
        if let Ok(u) = append_path_segments(web_base, &["badges", &bid]) {
            return u;
        }
    }

    append_path_segments(web_base, &["my", "notifications"]).unwrap_or_else(|_| web_base.clone())
}

fn non_empty_opt(s: Option<&str>) -> Option<String> {
    s.map(str::trim)
        .filter(|v| !v.is_empty())
        .map(ToString::to_string)
}

fn transform_discourse_notification(
    account: &Account,
    web_base: &Url,
    dto: &DiscourseNotificationDto,
) -> Notification {
    let reason = map_discourse_reason(dto.notification_type);
    let title = non_empty_opt(dto.data.topic_title.as_deref())
        .or_else(|| non_empty_opt(dto.fancy_title.as_deref()))
        .or_else(|| non_empty_opt(dto.data.badge_name.as_deref()))
        .or_else(|| non_empty_opt(dto.data.display_username.as_deref()))
        .unwrap_or_else(|| "Discourse notification".to_string());

    let web_url = build_discourse_web_url(web_base, dto);

    let mut subject = Subject::base(title, SubjectType::Topic, None, None);
    subject.html_url = Some(web_url);
    subject.number = dto.topic_id;
    subject.enriched = true;

    let actor_login = non_empty_opt(dto.data.display_username.as_deref())
        .or_else(|| non_empty_opt(dto.data.original_username.as_deref()));
    if let Some(login) = actor_login {
        let user_url = append_path_segments(web_base, &["u", &login]).ok();
        let user_type = UserType::infer_from_login(&login, None);
        let user = NotificationUser {
            login,
            name: non_empty_opt(dto.data.display_name.as_deref()),
            avatar_url: None,
            html_url: user_url,
            user_type,
        };
        subject.author = Some(user.clone());
        subject.user = Some(user);
    }

    let host = web_base
        .host_str()
        .unwrap_or("discourse")
        .to_ascii_lowercase();
    let repo_url =
        Url::parse(web_base.as_str().trim_end_matches('/')).unwrap_or_else(|_| web_base.clone());
    let repository = Repository {
        name: host.clone(),
        full_name: host.clone(),
        html_url: repo_url,
        owner: RepositoryOwner {
            login: host,
            avatar_url: None,
            user_type: UserType::Organization,
        },
        kind: ContainerKind::Forum,
    };

    Notification {
        id: dto.id.to_string(),
        account_id: account.id.clone(),
        forge: ForgeKind::Discourse,
        unread: !dto.read,
        updated_at: parse_rfc3339_or_epoch(&dto.created_at),
        reason,
        subject,
        repository,
        order: 0,
        forge_metadata: None,
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used)]
    use super::*;

    #[test]
    fn resolves_relative_and_absolute_avatar_templates() {
        let base = Url::parse("https://users.rust-lang.org/").expect("url");
        let rel = resolve_discourse_avatar_url(
            &base,
            Some("/user_avatar/users.rust-lang.org/alice/{size}/42_2.png"),
        )
        .expect("resolved");
        assert_eq!(
            rel.as_str(),
            "https://users.rust-lang.org/user_avatar/users.rust-lang.org/alice/120/42_2.png"
        );

        let abs = resolve_discourse_avatar_url(
            &base,
            Some("https://cdn.example.org/avatars/bob/{size}.png"),
        )
        .expect("resolved");
        assert_eq!(abs.as_str(), "https://cdn.example.org/avatars/bob/120.png");

        assert!(resolve_discourse_avatar_url(&base, Some("javascript:alert(1)")).is_none());
    }

    #[test]
    fn maps_notification_types_accurately() {
        assert_eq!(map_discourse_reason(1), NotificationReason::Mention);
        assert_eq!(map_discourse_reason(15), NotificationReason::TeamMention);
        assert_eq!(map_discourse_reason(2), NotificationReason::Reply);
        assert_eq!(map_discourse_reason(3), NotificationReason::Reply);
        assert_eq!(map_discourse_reason(6), NotificationReason::Comment);
        assert_eq!(map_discourse_reason(9), NotificationReason::Comment);
        assert_eq!(map_discourse_reason(13), NotificationReason::Invitation);
        assert_eq!(map_discourse_reason(34), NotificationReason::Assign);
        assert_eq!(map_discourse_reason(999), NotificationReason::Subscribed);
    }
}
