//! Gitee Forge Adapter (Gitee.com Cloud & Self-Hosted Enterprise).
//!
//! Uses Gitee REST API v5 (`/api/v5/`) with `Authorization: Bearer <token>` headers
//! (never passing `access_token` in query strings), `{ total_count, list }` envelope
//! pagination, single-thread `PATCH` and chunked batch `PUT` mark-as-read accepting
//! HTTP 205 Reset Content, path-segment validation, and bounded JSON decoding.

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use forgecue_models::{
    Account, AuthenticatedUser, ContainerKind, CoreError, ErrorKind, ForgeKind, Notification,
    NotificationReason, NotificationUser, PlatformKind, Repository, RepositoryOwner, Subject,
    SubjectType, UserType,
};
use reqwest::Method;
use reqwest::header::{ACCEPT, CONTENT_TYPE, HeaderMap, HeaderValue};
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

const GITEE_PAGE_SIZE: usize = 100;
const GITEE_BATCH_SIZE: usize = 50;
const GITEE_DEFAULT_MAX_PAGES: u32 = 50;

/// Gitee Cloud & Enterprise adapter (`/api/v5/`).
#[derive(Debug, Clone)]
pub struct GiteeAdapter {
    http: ForgeHttpClient,
    api_base_override: Option<Url>,
}

impl GiteeAdapter {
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
        let origin = normalize_gitee_origin(hostname)?;
        Url::parse(&format!("{origin}/api/v5/"))
            .map_err(|e| CoreError::validation(format!("invalid Gitee API URL: {e}")))
    }

    fn build_headers(auth: &ResolvedAuth) -> Result<HeaderMap, CoreError> {
        let token = match auth {
            ResolvedAuth::Token(secret) => secret.expose_secret().trim(),
            _ => {
                return Err(CoreError::validation(
                    "Gitee requires a Personal Access Token",
                ));
            }
        };
        validate_bearer_token(token, "Gitee")?;
        let mut headers = HeaderMap::new();
        headers.insert(ACCEPT, HeaderValue::from_static("application/json"));
        insert_auth_header(&mut headers, &format!("Bearer {token}"))?;
        Ok(headers)
    }

    async fn mark_single_read(
        &self,
        base: &Url,
        headers: &HeaderMap,
        id: &str,
        cancel: &CancellationToken,
    ) -> Result<(), CoreError> {
        let clean_id = validate_path_segment(id)?;
        let url = append_path_segments(base, &["notifications", "threads", clean_id])?;
        let resp = self
            .http
            .send(Method::PATCH, url, headers.clone(), None, cancel)
            .await?;
        if !resp.status().is_success() {
            return Err(classify_http_error(
                "Gitee",
                resp.status(),
                resp.headers(),
                None,
            ));
        }
        Ok(())
    }

    async fn mark_batch_read(
        &self,
        base: &Url,
        headers: &HeaderMap,
        chunk: &[String],
        cancel: &CancellationToken,
    ) -> Result<(), CoreError> {
        let url = append_path_segments(base, &["notifications", "threads"])?;
        let mut req_headers = headers.clone();
        req_headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));
        let body = serde_json::to_vec(&json!({ "ids": chunk.join(",") }))
            .map_err(|e| CoreError::new(ErrorKind::Unknown, format!("serialize Gitee ids: {e}")))?;

        let resp = self
            .http
            .send(Method::PUT, url, req_headers, Some(body), cancel)
            .await?;
        if !resp.status().is_success() {
            return Err(classify_http_error(
                "Gitee",
                resp.status(),
                resp.headers(),
                None,
            ));
        }
        Ok(())
    }
}

/// Validate and normalize a Gitee Cloud or Enterprise origin.
pub fn normalize_gitee_origin(raw: &str) -> Result<String, CoreError> {
    normalize_instance_origin(raw, "Gitee")
}

fn validate_bearer_token(token: &str, label: &str) -> Result<(), CoreError> {
    let trimmed = token.trim();
    if trimmed.is_empty() || trimmed.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(CoreError::validation(format!(
            "{label} token must be non-empty without whitespace or control characters"
        )));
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

#[derive(Debug, Deserialize)]
struct GiteeUserDto {
    #[serde(deserialize_with = "deserialize_id_to_string")]
    id: String,
    login: String,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    avatar_url: Option<String>,
}

#[derive(Debug, Deserialize)]
struct GiteeThreadsResponseDto {
    #[serde(default)]
    total_count: usize,
    #[serde(default)]
    list: Vec<GiteeNotificationDto>,
}

#[derive(Debug, Deserialize)]
struct GiteeNotificationDto {
    #[serde(deserialize_with = "deserialize_id_to_string")]
    id: String,
    #[serde(default)]
    content: Option<String>,
    #[serde(rename = "type", default)]
    notif_type: Option<String>,
    #[serde(default)]
    unread: bool,
    #[serde(default)]
    updated_at: String,
    #[serde(default)]
    url: Option<String>,
    #[serde(default)]
    html_url: Option<String>,
    #[serde(default)]
    actor: Option<GiteeActorDto>,
    #[serde(default)]
    repository: Option<GiteeRepoDto>,
    #[serde(default)]
    subject: Option<GiteeSubjectDto>,
}

#[derive(Debug, Deserialize)]
struct GiteeActorDto {
    login: String,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    avatar_url: Option<String>,
    #[serde(default)]
    html_url: Option<String>,
    #[serde(rename = "type", default)]
    user_type: Option<String>,
}

#[derive(Debug, Deserialize)]
struct GiteeRepoDto {
    name: String,
    full_name: String,
    #[serde(default)]
    html_url: Option<String>,
    #[serde(default)]
    owner: Option<GiteeOwnerDto>,
}

#[derive(Debug, Deserialize)]
struct GiteeOwnerDto {
    login: String,
    #[serde(default)]
    avatar_url: Option<String>,
    #[serde(rename = "type", default)]
    user_type: Option<String>,
}

#[derive(Debug, Deserialize)]
struct GiteeSubjectDto {
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    url: Option<String>,
    #[serde(default)]
    html_url: Option<String>,
    #[serde(default)]
    latest_comment_url: Option<String>,
    #[serde(rename = "type", default)]
    subject_type: Option<String>,
}

#[async_trait]
impl ForgeAdapter for GiteeAdapter {
    fn forge_kind(&self) -> ForgeKind {
        ForgeKind::Gitee
    }

    fn validate_hostname(&self, hostname: &str) -> Result<String, CoreError> {
        let origin = normalize_gitee_origin(hostname)?;
        Ok(origin
            .strip_prefix("https://")
            .filter(|rest| !rest.contains(':'))
            .map_or(origin.clone(), ToString::to_string))
    }

    fn validate_token(&self, token: &str) -> Result<(), CoreError> {
        validate_bearer_token(token, "Gitee")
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
            .map_err(|e| CoreError::validation(format!("invalid Gitee /user URL: {e}")))?;

        let resp = self
            .http
            .send(Method::GET, user_url, headers, None, cancel)
            .await?;
        if !resp.status().is_success() {
            return Err(classify_http_error(
                "Gitee",
                resp.status(),
                resp.headers(),
                None,
            ));
        }

        let user_dto: GiteeUserDto =
            read_json_bounded(resp, MAX_METADATA_JSON_BYTES, "Gitee /user", cancel).await?;

        Ok(AuthenticatedAccountInfo {
            user: AuthenticatedUser {
                id: user_dto.id,
                login: user_dto.login,
                name: user_dto.name.filter(|s| !s.trim().is_empty()),
                avatar_url: user_dto.avatar_url.as_deref().and_then(parse_safe_web_url),
            },
            platform: PlatformKind::detect(&ForgeKind::Gitee, &host),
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
            options.max_pages.clamp(1, GITEE_DEFAULT_MAX_PAGES)
        } else {
            1
        };

        let mut all = Vec::new();
        let mut fetched_so_far: usize = 0;
        let mut rate_limit_reset_at: Option<DateTime<Utc>> = None;

        for page in 1..=max_pages {
            let url = build_gitee_threads_url(&base, page, options)?;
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
                let mut err = classify_http_error("Gitee", resp.status(), &resp_headers, None);
                if page > 1 {
                    err = err.with_page_error(true);
                }
                return Err(err);
            }

            let envelope: GiteeThreadsResponseDto =
                match read_json_bounded(resp, MAX_LIST_JSON_BYTES, "Gitee notifications", cancel)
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
                all.push(transform_gitee_notification(account, dto));
            }

            let has_more = options.fetch_all_pages
                && page < max_pages
                && fetched_so_far < envelope.total_count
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

        if let [single_id] = notification_ids {
            let res = self
                .mark_single_read(&base, &headers, single_id, cancel)
                .await;
            return vec![ActionOutcome {
                notification_id: single_id.clone(),
                result: res,
            }];
        }

        let mut results: Vec<Option<Result<(), CoreError>>> = vec![None; notification_ids.len()];
        let mut valid_entries: Vec<(usize, String)> = Vec::with_capacity(notification_ids.len());

        for (idx, id) in notification_ids.iter().enumerate() {
            match validate_path_segment(id) {
                Ok(clean) => valid_entries.push((idx, clean.to_string())),
                Err(err) => results[idx] = Some(Err(err)),
            }
        }

        for chunk in valid_entries.chunks(GITEE_BATCH_SIZE) {
            if cancel.is_cancelled() {
                for (idx, _) in chunk {
                    results[*idx] = Some(Err(CoreError::cancelled()));
                }
                break;
            }
            let chunk_ids: Vec<String> = chunk.iter().map(|(_, id)| id.clone()).collect();
            let chunk_res = self
                .mark_batch_read(&base, &headers, &chunk_ids, cancel)
                .await;
            let was_cancelled = chunk_res.as_ref().is_err_and(CoreError::is_cancelled);
            for (idx, _) in chunk {
                results[*idx] = Some(chunk_res.clone());
            }
            if was_cancelled {
                break;
            }
        }

        notification_ids
            .iter()
            .zip(results)
            .filter_map(|(id, res)| {
                res.map(|result| ActionOutcome {
                    notification_id: id.clone(),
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

    async fn unsubscribe(
        &self,
        _account: &Account,
        _auth_val: &ResolvedAuth,
        _notification_id: &str,
        _cancel: &CancellationToken,
    ) -> Result<(), CoreError> {
        Err(CoreError::unsupported(
            "Gitee does not support thread unsubscribe",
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
            Url::parse(&account.origin_url()).unwrap_or_else(|_| static_url("https://gitee.com"));
        let mk =
            |segs: &[&str]| append_path_segments(&origin, segs).unwrap_or_else(|_| origin.clone());
        let pat_url = mk(&["profile", "personal_access_tokens"]);
        AccountWebUrls {
            profile: Some(mk(&[account.user.login.as_str()])),
            settings: Some(pat_url.clone()),
            issues: Some(mk(&["dashboard", "issues"])),
            pull_requests: Some(mk(&["dashboard", "pull_requests"])),
            notifications: Some(mk(&["notifications"])),
            pat_settings: Some(pat_url),
        }
    }
}

fn build_gitee_threads_url(
    base: &Url,
    page: u32,
    options: &ListNotificationsOptions,
) -> Result<Url, CoreError> {
    let mut url = base
        .join("notifications/threads")
        .map_err(|e| CoreError::validation(format!("invalid Gitee notifications URL: {e}")))?;
    {
        let mut qp = url.query_pairs_mut();
        qp.append_pair("page", &page.to_string());
        qp.append_pair("per_page", &GITEE_PAGE_SIZE.to_string());
        qp.append_pair("unread", if options.fetch_read { "false" } else { "true" });
        qp.append_pair(
            "participating",
            if options.participating {
                "true"
            } else {
                "false"
            },
        );
        qp.append_pair("type", "all");
    }
    Ok(url)
}

fn transform_gitee_notification(account: &Account, dto: GiteeNotificationDto) -> Notification {
    let fallback_origin =
        Url::parse(&account.origin_url()).unwrap_or_else(|_| static_url("https://gitee.com"));
    let repository = build_gitee_repository(dto.repository, &fallback_origin);
    let reason = map_gitee_reason(dto.notif_type.as_deref());
    let content_fallback = dto
        .content
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("");

    let mut subject = build_gitee_subject(
        dto.subject,
        content_fallback,
        dto.url.as_deref(),
        dto.html_url.as_deref(),
    );

    if let Some(actor) = dto.actor {
        let user_type = UserType::infer_from_login(&actor.login, actor.user_type.as_deref());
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
    ) && subject.number.is_none()
        && let Some(num) = subject
            .api_url
            .as_ref()
            .or(subject.html_url.as_ref())
            .and_then(extract_trailing_number)
    {
        subject.number = Some(num);
    }

    Notification {
        id: dto.id,
        account_id: account.id.clone(),
        forge: ForgeKind::Gitee,
        unread: dto.unread,
        updated_at: parse_rfc3339_or_epoch(&dto.updated_at),
        reason,
        subject,
        repository,
        order: 0,
        forge_metadata: None,
    }
}

fn map_gitee_reason(notif_type: Option<&str>) -> NotificationReason {
    match notif_type.map(|t| t.trim().to_ascii_lowercase()).as_deref() {
        Some("referer") => NotificationReason::Mention,
        Some("event") | None => NotificationReason::Subscribed,
        Some(other) => NotificationReason::from_code(other),
    }
}

fn build_gitee_repository(repo: Option<GiteeRepoDto>, fallback_origin: &Url) -> Repository {
    let Some(repo) = repo else {
        return Repository {
            name: "gitee".to_string(),
            full_name: "gitee".to_string(),
            html_url: fallback_origin.clone(),
            owner: RepositoryOwner {
                login: "gitee".to_string(),
                avatar_url: None,
                user_type: UserType::Organization,
            },
            kind: ContainerKind::Repository,
        };
    };

    let owner_login_fallback = repo
        .full_name
        .split('/')
        .next()
        .filter(|s| !s.is_empty())
        .unwrap_or("unknown")
        .to_string();

    let owner = match repo.owner {
        Some(o) => RepositoryOwner {
            login: o.login,
            avatar_url: o.avatar_url.as_deref().and_then(parse_safe_web_url),
            user_type: o
                .user_type
                .as_deref()
                .map_or(UserType::User, UserType::parse_forge_type),
        },
        None => RepositoryOwner {
            login: owner_login_fallback,
            avatar_url: None,
            user_type: UserType::User,
        },
    };

    Repository {
        name: repo.name,
        full_name: repo.full_name,
        html_url: repo
            .html_url
            .as_deref()
            .and_then(parse_safe_web_url)
            .unwrap_or_else(|| fallback_origin.clone()),
        owner,
        kind: ContainerKind::Repository,
    }
}

fn build_gitee_subject(
    sub: Option<GiteeSubjectDto>,
    content_fallback: &str,
    item_url: Option<&str>,
    item_html_url: Option<&str>,
) -> Subject {
    let Some(sub) = sub else {
        let mut s = Subject::base(
            content_fallback,
            SubjectType::Other,
            item_url.and_then(parse_safe_web_url),
            None,
        );
        s.html_url = item_html_url.and_then(parse_safe_web_url);
        s.enriched = s.html_url.is_some();
        return s;
    };

    let title = sub
        .title
        .as_deref()
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .unwrap_or(content_fallback);

    let stype = sub
        .subject_type
        .as_deref()
        .map_or(SubjectType::Other, SubjectType::from_forge_str);

    let api_url = sub.url.as_deref().or(item_url).and_then(parse_safe_web_url);
    let latest_comment_url = sub
        .latest_comment_url
        .as_deref()
        .and_then(parse_safe_web_url);

    let mut subject = Subject::base(title, stype, api_url, latest_comment_url);
    subject.html_url = sub
        .html_url
        .as_deref()
        .filter(|u| !u.trim().is_empty())
        .or(item_html_url.filter(|u| !u.trim().is_empty()))
        .and_then(parse_safe_web_url);
    subject.enriched = subject.html_url.is_some();
    subject
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gitee_origin_and_token_validation() {
        let adapter = GiteeAdapter::new(
            ForgeHttpClient::new(crate::http::RetryPolicy::default()).expect("http"),
        );
        assert_eq!(
            adapter.validate_hostname("gitee.com").expect("ok"),
            "gitee.com"
        );
        assert_eq!(
            adapter
                .validate_hostname("https://gitee.corp.com/")
                .expect("ok"),
            "gitee.corp.com"
        );
        assert_eq!(
            adapter
                .validate_hostname("http://gitee.local:8080")
                .expect("ok"),
            "http://gitee.local:8080"
        );
        assert!(adapter.validate_hostname("https://gitee.com/sub").is_err());

        assert!(adapter.validate_token("abc123token").is_ok());
        assert!(adapter.validate_token("").is_err());
        assert!(adapter.validate_token("has space").is_err());
        assert!(adapter.validate_token("line\nbreak").is_err());
    }
}
