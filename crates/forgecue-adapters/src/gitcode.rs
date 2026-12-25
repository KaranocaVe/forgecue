//! GitCode Forge Adapter (`gitcode.com` & Self-Hosted).
//!
//! Uses GitCode REST API v5 (`https://api.gitcode.com/api/v5/` by default) with
//! `Authorization: Bearer <token>`, `{ total, list }` envelope pagination,
//! HTML-stripped title fallback, `local_read_only` metadata for non-repository
//! system notifications, and repository-grouped `PUT /api/v5/repos/{owner}/{repo}/notifications`.

use std::collections::BTreeMap;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use forgecue_models::{
    Account, AuthenticatedUser, ContainerKind, CoreError, ForgeKind, Notification,
    NotificationReason, NotificationUser, PlatformKind, Repository, RepositoryOwner, Subject,
    SubjectType, UserType,
};
use reqwest::Method;
use reqwest::header::{ACCEPT, HeaderMap, HeaderValue};
use secrecy::ExposeSecret;
use serde::{Deserialize, Deserializer};
use serde_json::json;
use tokio_util::sync::CancellationToken;
use url::Url;

use crate::http::{
    ForgeHttpClient, MAX_LIST_JSON_BYTES, MAX_METADATA_JSON_BYTES, append_path_segments,
    classify_http_error, extract_trailing_number, insert_auth_header, normalize_base_url,
    normalize_instance_origin, parse_exhausted_rate_limit_reset, parse_rfc3339_or_epoch,
    parse_safe_web_url, read_json_bounded, static_url, validate_path_segment,
};
use crate::traits::{
    AccountWebUrls, ActionOutcome, AuthVerifyRequest, AuthenticatedAccountInfo, ForgeAdapter,
    ListNotificationsOptions, ListNotificationsOutcome, ResolvedAuth, UrlResolveIntent,
};

const GITCODE_PAGE_SIZE: usize = 100;
const GITCODE_BATCH_SIZE: usize = 50;
const GITCODE_DEFAULT_MAX_PAGES: u32 = 50;
const GITCODE_CLOUD_API_BASE: &str = "https://api.gitcode.com/api/v5/";

/// GitCode Cloud & self-hosted adapter (`/api/v5/`).
#[derive(Debug, Clone)]
pub struct GitCodeAdapter {
    http: ForgeHttpClient,
    api_base_override: Option<Url>,
}

impl GitCodeAdapter {
    pub fn new(http: ForgeHttpClient) -> Self {
        Self {
            http,
            api_base_override: None,
        }
    }

    pub fn with_base_url_override(http: ForgeHttpClient, base_url: Url) -> Self {
        Self {
            http,
            api_base_override: Some(normalize_base_url(base_url)),
        }
    }

    fn api_base_url(&self, hostname: &str) -> Result<Url, CoreError> {
        if let Some(ov) = &self.api_base_override {
            return Ok(ov.clone());
        }
        let origin = normalize_gitcode_origin(hostname)?;
        if origin == "https://gitcode.com" || origin == "https://api.gitcode.com" {
            return Url::parse(GITCODE_CLOUD_API_BASE)
                .map_err(|e| CoreError::validation(format!("invalid GitCode API URL: {e}")));
        }
        Url::parse(&format!("{origin}/api/v5/"))
            .map_err(|e| CoreError::validation(format!("invalid GitCode API URL: {e}")))
    }

    fn build_headers(auth: &ResolvedAuth) -> Result<HeaderMap, CoreError> {
        let token = match auth {
            ResolvedAuth::Token(secret) => secret.expose_secret().trim(),
            _ => {
                return Err(CoreError::validation(
                    "GitCode requires a Personal Access Token",
                ));
            }
        };
        validate_token_syntax(token)?;
        let mut headers = HeaderMap::new();
        headers.insert(ACCEPT, HeaderValue::from_static("application/json"));
        insert_auth_header(&mut headers, &format!("Bearer {token}"))?;
        Ok(headers)
    }

    async fn mark_repo_chunk_read(
        &self,
        base: &Url,
        headers: &HeaderMap,
        owner: &str,
        repo: &str,
        chunk_ids: &[String],
        cancel: &CancellationToken,
    ) -> Result<(), CoreError> {
        let mut url = append_path_segments(base, &["repos", owner, repo, "notifications"])?;
        url.query_pairs_mut()
            .append_pair("ids", &chunk_ids.join(","));

        let resp = self
            .http
            .send(Method::PUT, url, headers.clone(), None, cancel)
            .await?;
        if !resp.status().is_success() {
            return Err(classify_http_error(
                "GitCode",
                resp.status(),
                resp.headers(),
                None,
            ));
        }
        Ok(())
    }
}

/// Validate and normalize a GitCode origin.
pub fn normalize_gitcode_origin(raw: &str) -> Result<String, CoreError> {
    normalize_instance_origin(raw, "GitCode")
}

fn validate_token_syntax(token: &str) -> Result<(), CoreError> {
    let trimmed = token.trim();
    if trimmed.is_empty() || trimmed.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(CoreError::validation(
            "GitCode token must be non-empty without whitespace or control characters",
        ));
    }
    Ok(())
}

fn deserialize_id_to_string<'de, D>(deserializer: D) -> Result<String, D::Error>
where
    D: Deserializer<'de>,
{
    struct IdVisitor;

    impl serde::de::Visitor<'_> for IdVisitor {
        type Value = String;

        fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("a string or integer identifier")
        }

        fn visit_str<E: serde::de::Error>(self, v: &str) -> Result<Self::Value, E> {
            Ok(v.to_string())
        }

        fn visit_string<E: serde::de::Error>(self, v: String) -> Result<Self::Value, E> {
            Ok(v)
        }

        fn visit_u64<E: serde::de::Error>(self, v: u64) -> Result<Self::Value, E> {
            Ok(v.to_string())
        }

        fn visit_i64<E: serde::de::Error>(self, v: i64) -> Result<Self::Value, E> {
            Ok(v.to_string())
        }
    }

    deserializer.deserialize_any(IdVisitor)
}

/// Strip simple HTML tags and common HTML entities from notification content for plain-text titles.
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

#[derive(Debug, Deserialize)]
struct GitCodeUserDto {
    #[serde(deserialize_with = "deserialize_id_to_string")]
    id: String,
    login: String,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    avatar_url: Option<String>,
}

#[derive(Debug, Deserialize)]
struct GitCodeNotificationsResponseDto {
    #[serde(default)]
    total: usize,
    #[serde(default)]
    list: Vec<GitCodeNotificationDto>,
}

#[derive(Debug, Deserialize)]
struct GitCodeNotificationDto {
    #[serde(deserialize_with = "deserialize_id_to_string")]
    id: String,
    #[serde(default)]
    content: Option<String>,
    #[serde(rename = "type", default)]
    notif_type: Option<String>,
    #[serde(default)]
    unread: bool,
    #[serde(default)]
    created_at: Option<String>,
    #[serde(default)]
    updated_at: Option<String>,
    #[serde(default)]
    html_url: Option<String>,
    #[serde(default)]
    actor: Option<GitCodeActorDto>,
    #[serde(default)]
    repository: Option<GitCodeRepoDto>,
}

#[derive(Debug, Deserialize)]
struct GitCodeActorDto {
    login: String,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    avatar_url: Option<String>,
    #[serde(default)]
    html_url: Option<String>,
}

#[derive(Debug, Deserialize)]
struct GitCodeRepoDto {
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    full_name: Option<String>,
    #[serde(default)]
    human_name: Option<String>,
    #[serde(default)]
    url: Option<String>,
    #[serde(default)]
    html_url: Option<String>,
}

#[async_trait]
impl ForgeAdapter for GitCodeAdapter {
    fn forge_kind(&self) -> ForgeKind {
        ForgeKind::GitCode
    }

    fn validate_hostname(&self, hostname: &str) -> Result<String, CoreError> {
        let origin = normalize_gitcode_origin(hostname)?;
        Ok(origin
            .strip_prefix("https://")
            .filter(|rest| !rest.contains(':'))
            .map_or(origin.clone(), ToString::to_string))
    }

    fn validate_token(&self, token: &str) -> Result<(), CoreError> {
        validate_token_syntax(token)
    }

    async fn fetch_authenticated_user(
        &self,
        req: &AuthVerifyRequest,
        cancel: &CancellationToken,
    ) -> Result<AuthenticatedAccountInfo, CoreError> {
        let host = self.validate_hostname(&req.hostname)?;
        let base = self.api_base_url(&host)?;
        let headers = Self::build_headers(&req.auth)?;

        let user_url = base
            .join("user")
            .map_err(|e| CoreError::validation(format!("invalid GitCode /user URL: {e}")))?;

        let resp = self
            .http
            .send(Method::GET, user_url, headers, None, cancel)
            .await?;
        if !resp.status().is_success() {
            return Err(classify_http_error(
                "GitCode",
                resp.status(),
                resp.headers(),
                None,
            ));
        }

        let user_dto: GitCodeUserDto =
            read_json_bounded(resp, MAX_METADATA_JSON_BYTES, "GitCode /user", cancel).await?;

        Ok(AuthenticatedAccountInfo {
            user: AuthenticatedUser {
                id: user_dto.id,
                login: user_dto.login,
                name: user_dto.name.filter(|s| !s.trim().is_empty()),
                avatar_url: user_dto.avatar_url.as_deref().and_then(parse_safe_web_url),
            },
            platform: PlatformKind::detect(&ForgeKind::GitCode, &host),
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
        let base = self.api_base_url(&account.hostname)?;
        let headers = Self::build_headers(auth_val)?;
        let max_pages = if options.fetch_all_pages {
            options.max_pages.clamp(1, GITCODE_DEFAULT_MAX_PAGES)
        } else {
            1
        };

        let mut all = Vec::new();
        let mut fetched_so_far: usize = 0;
        let mut rate_limit_reset_at: Option<DateTime<Utc>> = None;

        for page in 1..=max_pages {
            let url = build_gitcode_notifications_url(&base, page, options)?;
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
                let mut err = classify_http_error("GitCode", resp.status(), &resp_headers, None);
                if page > 1 {
                    err = err.with_page_error(true);
                }
                return Err(err);
            }

            let envelope: GitCodeNotificationsResponseDto =
                match read_json_bounded(resp, MAX_LIST_JSON_BYTES, "GitCode notifications", cancel)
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

            let batch_len = envelope.list.len();
            fetched_so_far = fetched_so_far.saturating_add(batch_len);
            for dto in envelope.list {
                all.push(transform_gitcode_notification(account, dto));
            }

            let has_more = options.fetch_all_pages
                && page < max_pages
                && fetched_so_far < envelope.total
                && batch_len > 0;
            if !has_more {
                break;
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
        let err = CoreError::unsupported(
            "GitCode requires repository context to mark notifications as read",
        );
        ActionOutcome::all_failed(notification_ids, &err)
    }

    async fn mark_notifications_read(
        &self,
        account: &Account,
        auth_val: &ResolvedAuth,
        notifications: &[Notification],
        cancel: &CancellationToken,
    ) -> Vec<ActionOutcome> {
        if notifications.is_empty() {
            return Vec::new();
        }
        let ids: Vec<String> = notifications.iter().map(|n| n.id.clone()).collect();
        let base = match self.api_base_url(&account.hostname) {
            Ok(b) => b,
            Err(e) => return ActionOutcome::all_failed(&ids, &e),
        };
        let headers = match Self::build_headers(auth_val) {
            Ok(h) => h,
            Err(e) => return ActionOutcome::all_failed(&ids, &e),
        };

        let mut results: Vec<Option<Result<(), CoreError>>> = vec![None; notifications.len()];
        let mut grouped: BTreeMap<(String, String), Vec<(usize, String)>> = BTreeMap::new();

        for (idx, notif) in notifications.iter().enumerate() {
            if is_local_read_only(notif) {
                results[idx] = Some(Ok(()));
                continue;
            }
            let Some((raw_owner, raw_repo)) = notif.repository.full_name.split_once('/') else {
                // Non-repo / system notification without owner/repo path: handled via local watermark.
                results[idx] = Some(Ok(()));
                continue;
            };
            match (
                validate_path_segment(raw_owner),
                validate_path_segment(raw_repo),
                validate_path_segment(&notif.id),
            ) {
                (Ok(owner), Ok(repo), Ok(clean_id)) => {
                    grouped
                        .entry((owner.to_string(), repo.to_string()))
                        .or_default()
                        .push((idx, clean_id.to_string()));
                }
                (Err(err), _, _) | (_, Err(err), _) | (_, _, Err(err)) => {
                    results[idx] = Some(Err(err));
                }
            }
        }

        'outer: for ((owner, repo), items) in grouped {
            for chunk in items.chunks(GITCODE_BATCH_SIZE) {
                if cancel.is_cancelled() {
                    for (idx, _) in chunk {
                        results[*idx] = Some(Err(CoreError::cancelled()));
                    }
                    break 'outer;
                }
                let chunk_ids: Vec<String> = chunk.iter().map(|(_, id)| id.clone()).collect();
                let res = self
                    .mark_repo_chunk_read(&base, &headers, &owner, &repo, &chunk_ids, cancel)
                    .await;
                let was_cancelled = res.as_ref().is_err_and(CoreError::is_cancelled);
                for (idx, _) in chunk {
                    results[*idx] = Some(res.clone());
                }
                if was_cancelled {
                    break 'outer;
                }
            }
        }

        notifications
            .iter()
            .zip(results)
            .filter_map(|(n, res)| {
                res.map(|result| ActionOutcome {
                    notification_id: n.id.clone(),
                    result,
                })
            })
            .collect()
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

    async fn mark_notifications_done(
        &self,
        account: &Account,
        auth_val: &ResolvedAuth,
        notifications: &[Notification],
        cancel: &CancellationToken,
    ) -> Vec<ActionOutcome> {
        self.mark_notifications_read(account, auth_val, notifications, cancel)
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
            "GitCode does not support thread unsubscribe",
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
        let origin =
            Url::parse(&account.origin_url()).unwrap_or_else(|_| static_url("https://gitcode.com"));
        let mk =
            |segs: &[&str]| append_path_segments(&origin, segs).unwrap_or_else(|_| origin.clone());
        let token_settings = mk(&["setting", "token-classic"]);
        AccountWebUrls {
            profile: Some(mk(&[account.user.login.as_str()])),
            settings: Some(token_settings.clone()),
            issues: Some(mk(&["dashboard", "issues"])),
            pull_requests: Some(mk(&["dashboard", "pull_requests"])),
            notifications: Some(mk(&["notifications"])),
            pat_settings: Some(token_settings),
        }
    }
}

fn is_local_read_only(notification: &Notification) -> bool {
    notification
        .forge_metadata
        .as_ref()
        .and_then(|m| m.get("local_read_only"))
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false)
}

fn build_gitcode_notifications_url(
    base: &Url,
    page: u32,
    options: &ListNotificationsOptions,
) -> Result<Url, CoreError> {
    let mut url = base
        .join("notifications")
        .map_err(|e| CoreError::validation(format!("invalid GitCode notifications URL: {e}")))?;
    {
        let mut qp = url.query_pairs_mut();
        qp.append_pair("page", &page.to_string());
        qp.append_pair("per_page", &GITCODE_PAGE_SIZE.to_string());
        qp.append_pair("state", if options.fetch_read { "all" } else { "unread" });
    }
    Ok(url)
}

fn map_gitcode_type(raw: Option<&str>) -> (SubjectType, NotificationReason) {
    match raw.map(|t| t.trim().to_ascii_lowercase()).as_deref() {
        Some("pull_request" | "merge_request") => {
            (SubjectType::PullRequest, NotificationReason::Subscribed)
        }
        Some("issue") => (SubjectType::Issue, NotificationReason::Subscribed),
        Some("mention") => (SubjectType::Other, NotificationReason::Mention),
        Some("invitation") => (
            SubjectType::RepositoryInvitation,
            NotificationReason::Invitation,
        ),
        Some("pipeline_alert") => (SubjectType::WorkflowRun, NotificationReason::CiActivity),
        Some("system") => (SubjectType::Message, NotificationReason::Broadcast),
        _ => (SubjectType::Other, NotificationReason::Subscribed),
    }
}

fn build_gitcode_repository(
    repo: Option<GitCodeRepoDto>,
    fallback_origin: &Url,
) -> (Repository, bool) {
    let Some(repo) = repo else {
        return (
            Repository {
                name: "gitcode".to_string(),
                full_name: "gitcode".to_string(),
                html_url: fallback_origin.clone(),
                owner: RepositoryOwner {
                    login: "gitcode".to_string(),
                    avatar_url: None,
                    user_type: UserType::Organization,
                },
                kind: ContainerKind::Repository,
            },
            true,
        );
    };

    let full_name = repo
        .full_name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .or_else(|| {
            repo.human_name
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
        })
        .unwrap_or("gitcode")
        .to_string();

    let local_only = !full_name.contains('/');
    let (owner_login, short_name) = match full_name.split_once('/') {
        Some((owner, name)) => (
            owner.to_string(),
            repo.name
                .as_deref()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or(name)
                .to_string(),
        ),
        None => (
            "gitcode".to_string(),
            repo.name
                .as_deref()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or(&full_name)
                .to_string(),
        ),
    };

    let html_url = repo
        .html_url
        .as_deref()
        .or(repo.url.as_deref())
        .and_then(parse_safe_web_url)
        .or_else(|| {
            full_name
                .split_once('/')
                .and_then(|(o, r)| append_path_segments(fallback_origin, &[o, r]).ok())
        })
        .unwrap_or_else(|| fallback_origin.clone());

    (
        Repository {
            name: short_name,
            full_name,
            html_url,
            owner: RepositoryOwner {
                login: owner_login,
                avatar_url: None,
                user_type: UserType::User,
            },
            kind: ContainerKind::Repository,
        },
        local_only,
    )
}

fn transform_gitcode_notification(account: &Account, dto: GitCodeNotificationDto) -> Notification {
    let fallback_origin =
        Url::parse(&account.origin_url()).unwrap_or_else(|_| static_url("https://gitcode.com"));
    let (repository, local_read_only) = build_gitcode_repository(dto.repository, &fallback_origin);
    let (subject_type, reason) = map_gitcode_type(dto.notif_type.as_deref());

    let title = dto
        .content
        .as_deref()
        .map(strip_html_tags)
        .unwrap_or_default();

    let mut subject = Subject::base(title, subject_type, None, None);
    subject.html_url = dto.html_url.as_deref().and_then(parse_safe_web_url);
    subject.enriched = subject.html_url.is_some();

    if let Some(actor) = dto.actor {
        let user_type = UserType::infer_from_login(&actor.login, None);
        let user = NotificationUser {
            login: actor.login,
            name: actor.name.filter(|s| !s.trim().is_empty()),
            avatar_url: actor.avatar_url.as_deref().and_then(parse_safe_web_url),
            html_url: actor.html_url.as_deref().and_then(parse_safe_web_url),
            user_type,
        };
        subject.author = Some(user.clone());
        subject.user = Some(user);
    }

    if matches!(
        subject.subject_type,
        SubjectType::Issue | SubjectType::PullRequest
    ) && let Some(num) = subject.html_url.as_ref().and_then(extract_trailing_number)
    {
        subject.number = Some(num);
    }

    let ts_raw = dto
        .created_at
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .or_else(|| dto.updated_at.as_deref().filter(|s| !s.trim().is_empty()))
        .unwrap_or("");

    let forge_metadata = local_read_only.then(|| json!({ "local_read_only": true }));

    Notification {
        id: dto.id,
        account_id: account.id.clone(),
        forge: ForgeKind::GitCode,
        unread: dto.unread,
        updated_at: parse_rfc3339_or_epoch(ts_raw),
        reason,
        subject,
        repository,
        order: 0,
        forge_metadata,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn html_stripper_cleans_tags_entities_and_preserves_math_angles() {
        assert_eq!(
            strip_html_tags("<a href=\"/alice\">Alice</a> mentioned you in <b>PR #12</b>"),
            "Alice mentioned you in PR #12"
        );
        assert_eq!(
            strip_html_tags("<p>Line 1</p><p>Line 2 &amp; more</p>"),
            "Line 1 Line 2 & more"
        );
        assert_eq!(
            strip_html_tags("Ensure x < 5 && y > 3 in <code>calc()</code>"),
            "Ensure x < 5 && y > 3 in calc()"
        );
    }

    #[test]
    fn gitcode_api_base_routes_cloud_to_api_subdomain_and_custom_to_host() {
        let adapter = GitCodeAdapter::new(
            ForgeHttpClient::new(crate::http::RetryPolicy::default()).expect("http"),
        );
        assert_eq!(
            adapter.api_base_url("gitcode.com").expect("cloud").as_str(),
            "https://api.gitcode.com/api/v5/"
        );
        assert_eq!(
            adapter
                .api_base_url("gitcode.corp.internal")
                .expect("custom")
                .as_str(),
            "https://gitcode.corp.internal/api/v5/"
        );
    }
}
