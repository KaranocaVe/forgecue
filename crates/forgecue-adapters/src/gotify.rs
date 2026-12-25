//! Gotify Push-Relay Adapter (`/current/user`, `/application`, `/message`).
//!
//! Features:
//! - Supports subpath deployments (e.g. `https://push.example.com/gotify`)
//! - Authenticates strictly via `X-Gotify-Key` sensitive header (never `?token=` query params)
//! - Maps Gotify applications (`appid -> name + avatar`) best-effort without failing sync
//! - Walks backward cursor pagination (`id DESC`, `paging.next` same-origin checked or `paging.since`)
//!   with loop guards
//! - Extracts safe click URLs from `extras["client::notification"]["click"]["url"]`
//! - Deletes messages on server via `DELETE /message/{id}` with strict path-segment validation

use std::collections::{HashMap, HashSet};

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use forgecue_models::{
    Account, AuthenticatedUser, ContainerKind, CoreError, ErrorKind, ForgeKind, IssueField,
    Notification, NotificationReason, PlatformKind, Repository, RepositoryOwner, Subject,
    SubjectType, Urgency, UserType,
};
use reqwest::Method;
use reqwest::header::{ACCEPT, HeaderMap, HeaderName, HeaderValue};
use secrecy::ExposeSecret;
use serde::Deserialize;
use serde_json::Value;
use tokio_util::sync::CancellationToken;
use url::Url;

use crate::http::{
    ForgeHttpClient, MAX_LIST_JSON_BYTES, MAX_METADATA_JSON_BYTES, append_path_segments,
    classify_http_error, ensure_same_origin, insert_sensitive_header, normalize_base_url,
    normalize_service_base_url, parse_exhausted_rate_limit_reset, parse_rfc3339_or_epoch,
    parse_safe_web_url, read_json_bounded, static_url,
};
use crate::traits::{
    AccountWebUrls, ActionOutcome, AuthVerifyRequest, AuthenticatedAccountInfo, ForgeAdapter,
    ListNotificationsOptions, ListNotificationsOutcome, ResolvedAuth, UrlResolveIntent,
};

const GOTIFY_PAGE_LIMIT: usize = 100;
const GOTIFY_MAX_TITLE_CHARS: usize = 200;
const GOTIFY_MAX_BODY_CHARS: usize = 500;
const GOTIFY_HIGH_PRIORITY_THRESHOLD: i64 = 7;

/// Gotify self-hosted push-relay adapter.
#[derive(Debug, Clone)]
pub struct GotifyAdapter {
    http: ForgeHttpClient,
    base_url_override: Option<Url>,
}

impl GotifyAdapter {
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
        let normalized = normalize_service_base_url(hostname, "Gotify")?;
        let parsed = Url::parse(&normalized)
            .map_err(|e| CoreError::validation(format!("invalid Gotify base URL: {e}")))?;
        Ok(normalize_base_url(parsed))
    }

    fn build_headers(auth: &ResolvedAuth) -> Result<HeaderMap, CoreError> {
        let token = match auth {
            ResolvedAuth::Token(secret) => secret.expose_secret().trim(),
            _ => {
                return Err(CoreError::validation(
                    "Gotify requires a client token (X-Gotify-Key)",
                ));
            }
        };
        if token.is_empty() || token.chars().any(|c| c.is_whitespace() || c.is_control()) {
            return Err(CoreError::validation(
                "Gotify client token must be non-empty without whitespace or control characters",
            ));
        }

        let mut headers = HeaderMap::new();
        headers.insert(ACCEPT, HeaderValue::from_static("application/json"));
        insert_sensitive_header(&mut headers, HeaderName::from_static("x-gotify-key"), token)?;
        Ok(headers)
    }

    async fn fetch_applications_best_effort(
        &self,
        base: &Url,
        headers: &HeaderMap,
        cancel: &CancellationToken,
    ) -> Result<HashMap<u64, GotifyAppInfo>, CoreError> {
        let Ok(url) = append_path_segments(base, &["application"]) else {
            return Ok(HashMap::new());
        };
        let resp = match self
            .http
            .send(Method::GET, url, headers.clone(), None, cancel)
            .await
        {
            Ok(r) => r,
            Err(err) if err.kind == ErrorKind::Cancelled => return Err(err),
            Err(_) => return Ok(HashMap::new()),
        };

        if !resp.status().is_success() {
            return Ok(HashMap::new());
        }

        let apps: Vec<GotifyApplicationDto> =
            match read_json_bounded(resp, MAX_METADATA_JSON_BYTES, "Gotify /application", cancel)
                .await
            {
                Ok(v) => v,
                Err(err) if err.kind == ErrorKind::Cancelled => return Err(err),
                Err(_) => return Ok(HashMap::new()),
            };

        let mut map = HashMap::with_capacity(apps.len());
        for app in apps {
            let name = app.name.trim().to_string();
            let image_url = app
                .image
                .as_deref()
                .and_then(|img| resolve_gotify_image_url(base, img));
            map.insert(app.id, GotifyAppInfo { name, image_url });
        }
        Ok(map)
    }

    async fn delete_messages(
        &self,
        account: &Account,
        auth_val: &ResolvedAuth,
        notification_ids: &[String],
        cancel: &CancellationToken,
    ) -> Vec<ActionOutcome> {
        if notification_ids.is_empty() {
            return Vec::new();
        }
        let base = match self.api_base_url(&account.hostname) {
            Ok(b) => b,
            Err(e) => return ActionOutcome::all_failed(notification_ids, &e),
        };
        let headers = match Self::build_headers(auth_val) {
            Ok(h) => h,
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
            let res = async {
                let url = append_path_segments(&base, &["message", id])?;
                let resp = self
                    .http
                    .send(Method::DELETE, url, headers.clone(), None, cancel)
                    .await?;
                if !resp.status().is_success() {
                    return Err(classify_http_error(
                        "Gotify",
                        resp.status(),
                        resp.headers(),
                        None,
                    ));
                }
                Ok(())
            }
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
}

#[derive(Debug, Clone)]
struct GotifyAppInfo {
    name: String,
    image_url: Option<Url>,
}

#[derive(Debug, Deserialize)]
struct GotifyUserDto {
    id: u64,
    name: String,
    #[serde(default)]
    #[allow(dead_code)]
    admin: Option<bool>,
}

#[derive(Debug, Deserialize)]
struct GotifyVersionDto {
    version: Option<String>,
}

#[derive(Debug, Deserialize)]
struct GotifyApplicationDto {
    id: u64,
    name: String,
    #[serde(default)]
    image: Option<String>,
}

#[derive(Debug, Deserialize)]
struct GotifyMessagesResponseDto {
    #[serde(default)]
    messages: Vec<GotifyMessageDto>,
    #[serde(default)]
    paging: Option<GotifyPagingDto>,
}

#[derive(Debug, Deserialize)]
struct GotifyPagingDto {
    #[serde(default)]
    since: u64,
    #[serde(default)]
    next: Option<String>,
}

#[derive(Debug, Deserialize)]
struct GotifyMessageDto {
    id: u64,
    appid: u64,
    #[serde(default)]
    message: String,
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    priority: Option<i64>,
    #[serde(default)]
    date: String,
    #[serde(default)]
    extras: Option<Value>,
}

#[async_trait]
impl ForgeAdapter for GotifyAdapter {
    fn forge_kind(&self) -> ForgeKind {
        ForgeKind::Gotify
    }

    fn validate_hostname(&self, hostname: &str) -> Result<String, CoreError> {
        normalize_service_base_url(hostname, "Gotify")
    }

    fn validate_token(&self, token: &str) -> Result<(), CoreError> {
        let trimmed = token.trim();
        if trimmed.is_empty() || trimmed.chars().any(|c| c.is_whitespace() || c.is_control()) {
            return Err(CoreError::validation(
                "Gotify client token must be non-empty without whitespace or control characters",
            ));
        }
        Ok(())
    }

    async fn fetch_authenticated_user(
        &self,
        req: &AuthVerifyRequest,
        cancel: &CancellationToken,
    ) -> Result<AuthenticatedAccountInfo, CoreError> {
        let normalized = self.validate_hostname(&req.hostname)?;
        let base = self.api_base_url(&normalized)?;
        let headers = Self::build_headers(&req.auth)?;

        let user_url = append_path_segments(&base, &["current", "user"])?;
        let ver_url = append_path_segments(&base, &["version"])?;

        let (user_res, ver_res) = tokio::join!(
            self.http
                .send(Method::GET, user_url, headers.clone(), None, cancel),
            self.http.send(Method::GET, ver_url, headers, None, cancel),
        );

        let user_resp = user_res?;
        if !user_resp.status().is_success() {
            return Err(classify_http_error(
                "Gotify",
                user_resp.status(),
                user_resp.headers(),
                None,
            ));
        }
        let user_dto: GotifyUserDto = read_json_bounded(
            user_resp,
            MAX_METADATA_JSON_BYTES,
            "Gotify /current/user",
            cancel,
        )
        .await?;

        let version = match ver_res {
            Ok(r) if r.status().is_success() => read_json_bounded::<GotifyVersionDto>(
                r,
                MAX_METADATA_JSON_BYTES,
                "Gotify /version",
                cancel,
            )
            .await
            .ok()
            .and_then(|v| v.version)
            .filter(|v| !v.trim().is_empty()),
            _ => None,
        };

        Ok(AuthenticatedAccountInfo {
            user: AuthenticatedUser {
                id: user_dto.id.to_string(),
                login: user_dto.name,
                name: None,
                avatar_url: None,
            },
            platform: PlatformKind::detect(&ForgeKind::Gotify, &normalized),
            version,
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
        let base = self.api_base_url(&account.hostname)?;
        let headers = Self::build_headers(auth_val)?;
        let apps = self
            .fetch_applications_best_effort(&base, &headers, cancel)
            .await?;

        let web_base = web_base_url_for_account(account, &base);
        let max_pages = if options.fetch_all_pages {
            options.max_pages.clamp(1, 50)
        } else {
            1
        };

        let mut first_url = append_path_segments(&base, &["message"])?;
        first_url
            .query_pairs_mut()
            .append_pair("limit", &GOTIFY_PAGE_LIMIT.to_string());

        let mut next_url = Some(first_url);
        let mut page: u32 = 0;
        let mut all = Vec::new();
        let mut seen_ids: HashSet<u64> = HashSet::new();
        let mut seen_since: HashSet<u64> = HashSet::new();
        let mut seen_urls: HashSet<String> = HashSet::new();
        let mut rate_limit_reset_at: Option<DateTime<Utc>> = None;

        while let Some(url) = next_url.take() {
            page += 1;
            if page > 1
                && let Err(err) = ensure_same_origin(&base, &url, base.scheme() == "https")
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
                let mut err = classify_http_error("Gotify", resp.status(), &resp_headers, None);
                if page > 1 {
                    err = err.with_page_error(true);
                }
                return Err(err);
            }

            let payload: GotifyMessagesResponseDto =
                match read_json_bounded(resp, MAX_LIST_JSON_BYTES, "Gotify /message", cancel).await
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

            let batch_empty = payload.messages.is_empty();
            for dto in &payload.messages {
                if seen_ids.insert(dto.id) {
                    all.push(transform_gotify_message(account, dto, &apps, &web_base));
                }
            }

            if options.fetch_all_pages
                && page < max_pages
                && !batch_empty
                && let Some(paging) = &payload.paging
            {
                next_url = resolve_gotify_next_url(&base, paging, &mut seen_since, &mut seen_urls)?;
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
        _account: &Account,
        _auth_val: &ResolvedAuth,
        notification_ids: &[String],
        _cancel: &CancellationToken,
    ) -> Vec<ActionOutcome> {
        // Gotify has no server-side read bit (only destructive DELETE); mark_as_read is owned
        // locally via SQLite watermarks so reading/opening messages never deletes server history.
        ActionOutcome::all_ok(notification_ids)
    }

    async fn mark_as_done(
        &self,
        account: &Account,
        auth_val: &ResolvedAuth,
        notification_ids: &[String],
        cancel: &CancellationToken,
    ) -> Vec<ActionOutcome> {
        self.delete_messages(account, auth_val, notification_ids, cancel)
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
            "Gotify does not support thread unsubscribe",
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
        let base = Url::parse(&account.origin_url())
            .ok()
            .filter(|u| matches!(u.scheme(), "http" | "https"))
            .unwrap_or_else(|| static_url("https://gotify.net"));
        AccountWebUrls {
            profile: None,
            settings: Some(base.clone()),
            issues: None,
            pull_requests: None,
            notifications: Some(base.clone()),
            pat_settings: Some(base),
        }
    }
}

fn web_base_url_for_account(account: &Account, fallback_base: &Url) -> Url {
    Url::parse(&account.origin_url())
        .ok()
        .filter(|u| matches!(u.scheme(), "http" | "https"))
        .unwrap_or_else(|| {
            let trimmed = fallback_base.as_str().trim_end_matches('/');
            Url::parse(trimmed).unwrap_or_else(|_| fallback_base.clone())
        })
}

fn resolve_gotify_next_url(
    base: &Url,
    paging: &GotifyPagingDto,
    seen_since: &mut HashSet<u64>,
    seen_urls: &mut HashSet<String>,
) -> Result<Option<Url>, CoreError> {
    if let Some(raw_next) = paging
        .next
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let resolved = Url::parse(raw_next)
            .or_else(|_| base.join(raw_next))
            .map_err(|e| {
                CoreError::validation(format!("invalid Gotify paging.next URL: {e}"))
                    .with_page_error(true)
            })?;
        let cursor = if paging.since > 0 {
            Some(paging.since)
        } else {
            extract_since_param(&resolved)
        };
        if let Some(since_id) = cursor
            && !seen_since.insert(since_id)
        {
            return Ok(None);
        }
        if !seen_urls.insert(resolved.as_str().to_string()) {
            return Ok(None);
        }
        return Ok(Some(resolved));
    }

    if paging.since > 0 && seen_since.insert(paging.since) {
        let mut fallback =
            append_path_segments(base, &["message"]).map_err(|e| e.with_page_error(true))?;
        {
            let mut qp = fallback.query_pairs_mut();
            qp.append_pair("limit", &GOTIFY_PAGE_LIMIT.to_string());
            qp.append_pair("since", &paging.since.to_string());
        }
        if seen_urls.insert(fallback.as_str().to_string()) {
            return Ok(Some(fallback));
        }
    }

    Ok(None)
}

fn extract_since_param(url: &Url) -> Option<u64> {
    url.query_pairs()
        .find(|(k, _)| k == "since")
        .and_then(|(_, v)| v.trim().parse::<u64>().ok())
        .filter(|&id| id > 0)
}

fn resolve_gotify_image_url(base: &Url, raw: &str) -> Option<Url> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Ok(parsed) = Url::parse(trimmed) {
        return parse_safe_web_url(parsed.as_str());
    }
    if trimmed.starts_with("//") {
        return None;
    }
    let joined = base.join(trimmed.trim_start_matches('/')).ok()?;
    let safe = parse_safe_web_url(joined.as_str())?;
    ensure_same_origin(base, &safe, base.scheme() == "https")
        .ok()
        .map(|()| safe)
}

fn extract_click_url(extras: Option<&Value>) -> Option<Url> {
    extras?
        .get("client::notification")?
        .get("click")?
        .get("url")?
        .as_str()
        .and_then(parse_safe_web_url)
}

fn transform_gotify_message(
    account: &Account,
    dto: &GotifyMessageDto,
    apps: &HashMap<u64, GotifyAppInfo>,
    web_base: &Url,
) -> Notification {
    let app_info = apps.get(&dto.appid);
    let app_name = app_info
        .map(|a| a.name.as_str())
        .filter(|n| !n.is_empty())
        .map_or_else(|| format!("app-{}", dto.appid), ToString::to_string);
    let app_avatar = app_info.and_then(|a| a.image_url.clone());

    let host_login = web_base.host_str().unwrap_or("gotify").to_string();
    let repository = Repository {
        name: app_name.clone(),
        full_name: format!("{host_login}/{app_name}"),
        html_url: web_base.clone(),
        owner: RepositoryOwner {
            login: host_login,
            avatar_url: app_avatar,
            user_type: UserType::Organization,
        },
        kind: ContainerKind::Application,
    };

    let body_trimmed = dto.message.trim();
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
        .unwrap_or("Gotify notification");
    let title = truncate_chars(raw_title, GOTIFY_MAX_TITLE_CHARS);

    let click_url = extract_click_url(dto.extras.as_ref()).unwrap_or_else(|| web_base.clone());
    let mut subject = Subject::base(title.clone(), SubjectType::Message, None, None);
    subject.html_url = Some(click_url);

    if !body_trimmed.is_empty() && body_trimmed != title {
        let excerpt = truncate_chars(body_trimmed, GOTIFY_MAX_BODY_CHARS);
        subject.excerpt = Some(excerpt.clone());
        subject.issue_fields.push(IssueField {
            name: "Message".to_string(),
            value: excerpt,
            fill_color: None,
        });
    }
    if let Some(priority) = dto.priority {
        subject.urgency = Some(if priority >= GOTIFY_HIGH_PRIORITY_THRESHOLD {
            Urgency::Urgent
        } else if priority >= 5 {
            Urgency::High
        } else if priority >= 2 {
            Urgency::Normal
        } else {
            Urgency::Low
        });
        let fill_color = if priority >= GOTIFY_HIGH_PRIORITY_THRESHOLD {
            Some("RED".to_string())
        } else if priority >= 4 {
            Some("ORANGE".to_string())
        } else {
            None
        };
        subject.issue_fields.push(IssueField {
            name: "Priority".to_string(),
            value: priority.to_string(),
            fill_color,
        });
    } else {
        subject.urgency = Some(Urgency::Normal);
    }
    subject.enriched = true;

    let reason = if dto.priority.unwrap_or(0) >= GOTIFY_HIGH_PRIORITY_THRESHOLD {
        NotificationReason::Alert
    } else {
        NotificationReason::Broadcast
    };

    Notification {
        id: dto.id.to_string(),
        account_id: account.id.clone(),
        forge: ForgeKind::Gotify,
        unread: true,
        updated_at: parse_rfc3339_or_epoch(&dto.date),
        reason,
        subject,
        repository,
        order: 0,
        forge_metadata: None,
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
    fn gotify_subpath_url_and_image_resolution_are_safe() {
        let norm = normalize_service_base_url("https://push.example.com/gotify/", "Gotify")
            .expect("valid subpath");
        assert_eq!(norm, "https://push.example.com/gotify");

        let base = normalize_base_url(Url::parse(&norm).expect("url"));
        assert_eq!(
            resolve_gotify_image_url(&base, "image/app1.png")
                .expect("img")
                .as_str(),
            "https://push.example.com/gotify/image/app1.png"
        );
        assert!(resolve_gotify_image_url(&base, "javascript:alert(1)").is_none());
        assert!(resolve_gotify_image_url(&base, "//evil.example.com/x.png").is_none());
    }

    #[test]
    fn truncate_chars_respects_unicode_boundaries() {
        let long = "a".repeat(250);
        let out = truncate_chars(&long, 200);
        assert_eq!(out.chars().count(), 200);
        assert!(out.ends_with('…'));
    }
}
