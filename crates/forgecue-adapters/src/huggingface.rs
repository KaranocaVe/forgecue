//! Hugging Face Hub Forge Adapter (`huggingface.co`).
//!
//! Uses Hugging Face Hub REST API (`/api/`) with `Authorization: Bearer <token>`,
//! relative avatar URL normalization, 0-indexed pagination over `{ notifications, count, start }`,
//! all 4 notification discriminated union variants (`repo`, `paper`, `post`, `community_blog`),
//! chunked `POST /api/notifications/mark-as-read` and `DELETE /api/notifications`.

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use forgecue_models::{
    Account, AuthenticatedUser, ContainerKind, CoreError, ErrorKind, ForgeKind, Notification,
    NotificationReason, NotificationUser, PlatformKind, Repository, RepositoryOwner, Subject,
    SubjectState, SubjectType, UserType,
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
    classify_http_error, insert_auth_header, normalize_base_url, parse_exhausted_rate_limit_reset,
    parse_rfc3339_or_epoch, parse_safe_web_url, read_json_bounded, static_url,
    validate_path_segment,
};
use crate::traits::{
    AccountWebUrls, ActionOutcome, AuthVerifyRequest, AuthenticatedAccountInfo, ForgeAdapter,
    ListNotificationsOptions, ListNotificationsOutcome, ResolvedAuth, UrlResolveIntent,
};

const HF_ORIGIN: &str = "https://huggingface.co";
const HF_DEFAULT_API_BASE: &str = "https://huggingface.co/api/";
const HF_BATCH_SIZE: usize = 50;
const HF_DEFAULT_MAX_PAGES: u32 = 50;

/// Hugging Face Hub adapter (`/api/`).
#[derive(Debug, Clone)]
pub struct HuggingFaceAdapter {
    http: ForgeHttpClient,
    api_base_override: Option<Url>,
}

impl HuggingFaceAdapter {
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

    fn api_base_url(&self) -> Result<Url, CoreError> {
        if let Some(ov) = &self.api_base_override {
            return Ok(ov.clone());
        }
        Url::parse(HF_DEFAULT_API_BASE)
            .map_err(|e| CoreError::validation(format!("invalid Hugging Face API URL: {e}")))
    }

    fn build_headers(auth: &ResolvedAuth) -> Result<HeaderMap, CoreError> {
        let token = match auth {
            ResolvedAuth::Token(secret) => secret.expose_secret().trim(),
            _ => {
                return Err(CoreError::validation(
                    "Hugging Face requires an Access Token",
                ));
            }
        };
        validate_hf_token(token)?;
        let mut headers = HeaderMap::new();
        headers.insert(ACCEPT, HeaderValue::from_static("application/json"));
        insert_auth_header(&mut headers, &format!("Bearer {token}"))?;
        Ok(headers)
    }

    async fn send_chunked_mutation(
        &self,
        method: Method,
        url: Url,
        headers: &HeaderMap,
        notification_ids: &[String],
        include_read_flag: bool,
        cancel: &CancellationToken,
    ) -> Vec<ActionOutcome> {
        let mut results: Vec<Option<Result<(), CoreError>>> = vec![None; notification_ids.len()];
        let mut valid_entries: Vec<(usize, String)> = Vec::with_capacity(notification_ids.len());

        for (idx, id) in notification_ids.iter().enumerate() {
            match validate_path_segment(id) {
                Ok(clean) => valid_entries.push((idx, clean.to_string())),
                Err(err) => results[idx] = Some(Err(err)),
            }
        }

        let mut req_headers = headers.clone();
        req_headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));

        for chunk in valid_entries.chunks(HF_BATCH_SIZE) {
            if cancel.is_cancelled() {
                for (idx, _) in chunk {
                    results[*idx] = Some(Err(CoreError::cancelled()));
                }
                break;
            }
            let ids: Vec<&str> = chunk.iter().map(|(_, id)| id.as_str()).collect();
            let payload = if include_read_flag {
                json!({ "discussionIds": ids, "read": true })
            } else {
                json!({ "discussionIds": ids })
            };
            let chunk_res = async {
                let body = serde_json::to_vec(&payload).map_err(|e| {
                    CoreError::new(
                        ErrorKind::Unknown,
                        format!("serialize Hugging Face payload: {e}"),
                    )
                })?;
                let resp = self
                    .http
                    .send(
                        method.clone(),
                        url.clone(),
                        req_headers.clone(),
                        Some(body),
                        cancel,
                    )
                    .await?;
                if !resp.status().is_success() {
                    return Err(classify_http_error(
                        "Hugging Face",
                        resp.status(),
                        resp.headers(),
                        None,
                    ));
                }
                Ok(())
            }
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
}

fn validate_hf_token(token: &str) -> Result<(), CoreError> {
    let trimmed = token.trim();
    if trimmed.is_empty() || trimmed.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(CoreError::validation(
            "Hugging Face token must be non-empty without whitespace or control characters",
        ));
    }
    Ok(())
}

/// Normalize Hugging Face avatar URLs, resolving root-relative paths (e.g. `"/avatars/foo.png"`)
/// against `https://huggingface.co` while rejecting protocol-relative or unsafe schemes.
pub fn normalize_hf_avatar_url(raw: &str) -> Option<Url> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        return parse_safe_web_url(trimmed);
    }
    if trimmed.starts_with('/') && !trimmed.starts_with("//") {
        let joined = static_url(HF_ORIGIN).join(trimmed).ok()?;
        return parse_safe_web_url(joined.as_str());
    }
    None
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
struct HfWhoAmIDto {
    #[serde(deserialize_with = "deserialize_id_to_string")]
    id: String,
    name: String,
    #[serde(default)]
    fullname: Option<String>,
    #[serde(rename = "avatarUrl", default)]
    avatar_url: Option<String>,
    #[serde(default)]
    auth: Option<HfAuthDto>,
}

#[derive(Debug, Deserialize)]
struct HfAuthDto {
    #[serde(rename = "type", default)]
    auth_type: Option<String>,
    #[serde(rename = "accessToken", default)]
    access_token: Option<HfAccessTokenDto>,
}

#[derive(Debug, Deserialize)]
struct HfAccessTokenDto {
    #[serde(default)]
    role: Option<String>,
}

#[derive(Debug, Deserialize)]
struct HfNotificationsResponseDto {
    #[serde(default)]
    notifications: Vec<HfNotificationDto>,
    #[serde(default)]
    count: Option<HfCountDto>,
    #[serde(default)]
    start: usize,
}

#[derive(Debug, Deserialize, Default)]
struct HfCountDto {
    #[serde(default)]
    view: Option<usize>,
    #[serde(default)]
    unread: Option<usize>,
    #[serde(default)]
    all: Option<usize>,
}

#[derive(Debug, Deserialize)]
struct HfParticipantDto {
    user: String,
    #[serde(default, alias = "avatarUrl")]
    avatar: Option<String>,
}

#[derive(Debug, Deserialize)]
struct HfRepoDto {
    name: String,
    #[serde(rename = "type")]
    repo_type: String,
}

#[derive(Debug, Deserialize)]
struct HfDiscussionDto {
    num: u64,
    #[serde(default)]
    title: String,
    #[serde(default)]
    status: Option<String>,
    id: String,
    #[serde(rename = "isPullRequest", default)]
    is_pull_request: bool,
    #[serde(default)]
    participating: Vec<HfParticipantDto>,
}

#[derive(Debug, Deserialize)]
struct HfPaperDto {
    #[serde(rename = "_id")]
    id: String,
    #[serde(default)]
    title: String,
}

#[derive(Debug, Deserialize)]
struct HfPaperDiscussionDto {
    id: String,
    #[serde(rename = "paperId", default)]
    paper_id: Option<String>,
    #[serde(default)]
    participating: Vec<HfParticipantDto>,
}

#[derive(Debug, Deserialize)]
struct HfPostDto {
    id: String,
    slug: String,
    #[serde(rename = "authorName")]
    author_name: String,
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    participating: Vec<HfParticipantDto>,
}

#[derive(Debug, Deserialize)]
struct HfBlogDto {
    id: String,
    slug: String,
    #[serde(default)]
    title: Option<String>,
    #[serde(rename = "authorName", default)]
    author_name: Option<String>,
    #[serde(default)]
    participating: Vec<HfParticipantDto>,
}

#[derive(Debug, Deserialize)]
struct HfNotificationDto {
    #[serde(rename = "type", default)]
    notif_type: String,
    #[serde(default)]
    read: bool,
    #[serde(rename = "updatedAt", default)]
    updated_at: Option<String>,
    #[serde(rename = "createdAt", default)]
    created_at: Option<String>,
    #[serde(default)]
    mentioned: Option<bool>,
    #[serde(default)]
    repo: Option<HfRepoDto>,
    #[serde(default)]
    discussion: Option<HfDiscussionDto>,
    #[serde(default)]
    paper: Option<HfPaperDto>,
    #[serde(rename = "paperDiscussion", default)]
    paper_discussion: Option<HfPaperDiscussionDto>,
    #[serde(default)]
    post: Option<HfPostDto>,
    #[serde(default)]
    blog: Option<HfBlogDto>,
}

#[async_trait]
impl ForgeAdapter for HuggingFaceAdapter {
    fn forge_kind(&self) -> ForgeKind {
        ForgeKind::HuggingFace
    }

    fn validate_hostname(&self, hostname: &str) -> Result<String, CoreError> {
        let trimmed = hostname.trim().trim_end_matches('/').to_ascii_lowercase();
        let bare = trimmed.strip_prefix("https://").unwrap_or(&trimmed);
        if bare.is_empty() || bare == "huggingface.co" {
            return Ok("huggingface.co".to_string());
        }
        Err(CoreError::validation(
            "Hugging Face adapter only supports huggingface.co",
        ))
    }

    fn validate_token(&self, token: &str) -> Result<(), CoreError> {
        validate_hf_token(token)
    }

    async fn fetch_authenticated_user(
        &self,
        req: &AuthVerifyRequest,
        cancel: &CancellationToken,
    ) -> Result<AuthenticatedAccountInfo, CoreError> {
        let _ = self.validate_hostname(&req.hostname)?;
        let base = self.api_base_url()?;
        let headers = Self::build_headers(&req.auth)?;

        let whoami_url = base
            .join("whoami-v2")
            .map_err(|e| CoreError::validation(format!("invalid Hugging Face whoami URL: {e}")))?;

        let resp = self
            .http
            .send(Method::GET, whoami_url, headers, None, cancel)
            .await?;
        if !resp.status().is_success() {
            return Err(classify_http_error(
                "Hugging Face",
                resp.status(),
                resp.headers(),
                None,
            ));
        }

        let dto: HfWhoAmIDto = read_json_bounded(
            resp,
            MAX_METADATA_JSON_BYTES,
            "Hugging Face /whoami-v2",
            cancel,
        )
        .await?;

        let mut scopes = Vec::new();
        if let Some(auth_meta) = &dto.auth {
            if let Some(kind) = auth_meta.auth_type.as_deref().filter(|s| !s.is_empty()) {
                scopes.push(format!("auth:{kind}"));
            }
            if let Some(role) = auth_meta
                .access_token
                .as_ref()
                .and_then(|t| t.role.as_deref())
                .filter(|s| !s.is_empty())
            {
                scopes.push(format!("role:{role}"));
            }
        }

        // Hugging Face OAuth CLI tokens authenticate against `/api/whoami-v2` yet are rejected by
        // `/api/notifications` with HTTP 401. Probe read-only `/api/notifications?p=0` when an
        // OAuth token is detected so users get a clear MissingScopes diagnostic at enrollment time.
        let is_oauth = dto
            .auth
            .as_ref()
            .and_then(|a| a.auth_type.as_deref())
            .is_some_and(|t| t.eq_ignore_ascii_case("oauth"));
        if is_oauth {
            let mut probe_url = base.join("notifications").map_err(|e| {
                CoreError::validation(format!("invalid Hugging Face notifications URL: {e}"))
            })?;
            probe_url.query_pairs_mut().append_pair("p", "0");
            let probe_headers = Self::build_headers(&req.auth)?;
            let probe_resp = self
                .http
                .send(Method::GET, probe_url, probe_headers, None, cancel)
                .await?;
            if matches!(probe_resp.status().as_u16(), 401 | 403) {
                return Err(CoreError::new(
                    ErrorKind::MissingScopes,
                    format!(
                        "Hugging Face OAuth token for @{} cannot access /api/notifications; create a User Access Token (hf_...) at https://huggingface.co/settings/tokens",
                        dto.name
                    ),
                )
                .with_status(probe_resp.status().as_u16()));
            }
        }

        Ok(AuthenticatedAccountInfo {
            user: AuthenticatedUser {
                id: dto.id,
                login: dto.name,
                name: dto.fullname.filter(|s| !s.trim().is_empty()),
                avatar_url: dto.avatar_url.as_deref().and_then(normalize_hf_avatar_url),
            },
            platform: PlatformKind::HuggingFaceHub,
            version: None,
            scopes,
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
        let base = self.api_base_url()?;
        let headers = Self::build_headers(auth_val)?;
        let max_pages = if options.fetch_all_pages {
            options.max_pages.clamp(1, HF_DEFAULT_MAX_PAGES)
        } else {
            1
        };

        let mut all = Vec::new();
        let mut fetched_so_far: usize = 0;
        let mut rate_limit_reset_at: Option<DateTime<Utc>> = None;

        for page_idx in 0..max_pages {
            let url = build_hf_notifications_url(&base, page_idx, options)?;
            let resp = match self
                .http
                .send(Method::GET, url, headers.clone(), None, cancel)
                .await
            {
                Ok(r) => r,
                Err(err) => {
                    return Err(if page_idx > 0 {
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
                let mut err =
                    classify_http_error("Hugging Face", resp.status(), &resp_headers, None);
                if page_idx > 0 {
                    err = err.with_page_error(true);
                }
                return Err(err);
            }

            let envelope: HfNotificationsResponseDto = match read_json_bounded(
                resp,
                MAX_LIST_JSON_BYTES,
                "Hugging Face notifications",
                cancel,
            )
            .await
            {
                Ok(v) => v,
                Err(err) => {
                    return Err(if page_idx > 0 {
                        err.with_page_error(true)
                    } else {
                        err
                    });
                }
            };

            let batch_len = envelope.notifications.len();
            fetched_so_far = fetched_so_far.saturating_add(batch_len);
            for dto in envelope.notifications {
                if let Some(notification) = transform_hf_notification(account, dto) {
                    all.push(notification);
                }
            }

            let total_target = envelope.count.as_ref().and_then(|c| {
                c.view
                    .or(if options.fetch_read { c.all } else { c.unread })
                    .or(c.all)
            });

            let has_more = options.fetch_all_pages
                && page_idx + 1 < max_pages
                && batch_len > 0
                && total_target.is_some_and(|total| {
                    envelope.start.saturating_add(batch_len) < total && fetched_so_far < total
                });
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
        auth_val: &ResolvedAuth,
        notification_ids: &[String],
        cancel: &CancellationToken,
    ) -> Vec<ActionOutcome> {
        if notification_ids.is_empty() {
            return Vec::new();
        }
        let base = match self.api_base_url() {
            Ok(b) => b,
            Err(e) => return ActionOutcome::all_failed(notification_ids, &e),
        };
        let headers = match Self::build_headers(auth_val) {
            Ok(h) => h,
            Err(e) => return ActionOutcome::all_failed(notification_ids, &e),
        };
        let url = match append_path_segments(&base, &["notifications", "mark-as-read"]) {
            Ok(u) => u,
            Err(e) => return ActionOutcome::all_failed(notification_ids, &e),
        };

        self.send_chunked_mutation(Method::POST, url, &headers, notification_ids, true, cancel)
            .await
    }

    async fn mark_as_done(
        &self,
        _account: &Account,
        auth_val: &ResolvedAuth,
        notification_ids: &[String],
        cancel: &CancellationToken,
    ) -> Vec<ActionOutcome> {
        if notification_ids.is_empty() {
            return Vec::new();
        }
        let base = match self.api_base_url() {
            Ok(b) => b,
            Err(e) => return ActionOutcome::all_failed(notification_ids, &e),
        };
        let headers = match Self::build_headers(auth_val) {
            Ok(h) => h,
            Err(e) => return ActionOutcome::all_failed(notification_ids, &e),
        };
        let url = match append_path_segments(&base, &["notifications"]) {
            Ok(u) => u,
            Err(e) => return ActionOutcome::all_failed(notification_ids, &e),
        };

        self.send_chunked_mutation(
            Method::DELETE,
            url,
            &headers,
            notification_ids,
            false,
            cancel,
        )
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
            "Hugging Face does not support thread unsubscribe",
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
        let origin = static_url(HF_ORIGIN);
        let mk =
            |segs: &[&str]| append_path_segments(&origin, segs).unwrap_or_else(|_| origin.clone());
        let tokens_url = mk(&["settings", "tokens"]);
        AccountWebUrls {
            profile: Some(mk(&[account.user.login.as_str()])),
            settings: Some(tokens_url.clone()),
            issues: None,
            pull_requests: None,
            notifications: Some(mk(&["notifications"])),
            pat_settings: Some(tokens_url),
        }
    }
}

fn build_hf_notifications_url(
    base: &Url,
    page_idx: u32,
    options: &ListNotificationsOptions,
) -> Result<Url, CoreError> {
    let mut url = base
        .join("notifications")
        .map_err(|e| CoreError::validation(format!("invalid Hugging Face URL: {e}")))?;
    {
        let mut qp = url.query_pairs_mut();
        qp.append_pair("p", &page_idx.to_string());
        qp.append_pair(
            "readStatus",
            if options.fetch_read { "all" } else { "unread" },
        );
        qp.append_pair(
            "mention",
            if options.participating {
                "participating"
            } else {
                "all"
            },
        );
    }
    Ok(url)
}

fn first_participant_user(
    participating: &[HfParticipantDto],
    fallback_login: Option<&str>,
) -> Option<NotificationUser> {
    if let Some(p) = participating.first() {
        let origin = static_url(HF_ORIGIN);
        let user_type = UserType::infer_from_login(&p.user, None);
        return Some(NotificationUser {
            login: p.user.clone(),
            name: None,
            avatar_url: p.avatar.as_deref().and_then(normalize_hf_avatar_url),
            html_url: append_path_segments(&origin, &[p.user.as_str()]).ok(),
            user_type,
        });
    }
    let login = fallback_login.map(str::trim).filter(|s| !s.is_empty())?;
    let origin = static_url(HF_ORIGIN);
    let user_type = UserType::infer_from_login(login, None);
    Some(NotificationUser {
        login: login.to_string(),
        name: None,
        avatar_url: None,
        html_url: append_path_segments(&origin, &[login]).ok(),
        user_type,
    })
}

fn hf_repo_prefix(repo_type: &str) -> Option<String> {
    match repo_type.trim().to_ascii_lowercase().as_str() {
        "model" | "" => None,
        "dataset" => Some("datasets".to_string()),
        "space" => Some("spaces".to_string()),
        "bucket" => Some("buckets".to_string()),
        other => Some(format!("{other}s")),
    }
}

fn build_hf_repo_url(repo: &HfRepoDto, extra_segments: &[&str]) -> Url {
    let origin = static_url(HF_ORIGIN);
    let prefix = hf_repo_prefix(&repo.repo_type);
    let mut segs: Vec<&str> = Vec::new();
    if let Some(ref p) = prefix {
        segs.push(p.as_str());
    }
    for part in repo.name.split('/').filter(|s| !s.is_empty()) {
        segs.push(part);
    }
    segs.extend_from_slice(extra_segments);
    append_path_segments(&origin, &segs).unwrap_or(origin)
}

fn transform_hf_notification(account: &Account, dto: HfNotificationDto) -> Option<Notification> {
    let unread = !dto.read;
    let ts_raw = dto
        .updated_at
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .or_else(|| dto.created_at.as_deref().filter(|s| !s.trim().is_empty()))
        .unwrap_or("");
    let updated_at = parse_rfc3339_or_epoch(ts_raw);
    let reason = if dto.mentioned == Some(true) {
        NotificationReason::Mention
    } else {
        NotificationReason::Subscribed
    };

    let (id, subject, repository) = match dto.notif_type.as_str() {
        "repo" => transform_hf_repo(dto.repo?, dto.discussion?),
        "paper" => transform_hf_paper(dto.paper?, dto.paper_discussion?),
        "post" => transform_hf_post(dto.post?),
        "community_blog" => transform_hf_blog(dto.blog?),
        _ => return None,
    };

    Some(Notification {
        id,
        account_id: account.id.clone(),
        forge: ForgeKind::HuggingFace,
        unread,
        updated_at,
        reason,
        subject,
        repository,
        order: 0,
        forge_metadata: None,
    })
}

fn transform_hf_repo(
    repo: HfRepoDto,
    discussion: HfDiscussionDto,
) -> (String, Subject, Repository) {
    let num_str = discussion.num.to_string();
    let html_url = build_hf_repo_url(&repo, &["discussions", &num_str]);
    let repo_url = build_hf_repo_url(&repo, &[]);

    let (owner_login, short_name) = match repo.name.split_once('/') {
        Some((owner, name)) => (owner.to_string(), name.to_string()),
        None => ("huggingface".to_string(), repo.name.clone()),
    };

    let stype = if discussion.is_pull_request {
        SubjectType::PullRequest
    } else {
        SubjectType::Discussion
    };

    let mut subject = Subject::base(discussion.title, stype, None, None);
    subject.html_url = Some(html_url);
    subject.number = Some(discussion.num);
    subject.state = discussion
        .status
        .as_deref()
        .and_then(SubjectState::from_forge_str);
    let actor = first_participant_user(&discussion.participating, None);
    subject.author.clone_from(&actor);
    subject.user = actor;
    subject.enriched = true;

    let repository = Repository {
        name: short_name,
        full_name: repo.name,
        html_url: repo_url,
        owner: RepositoryOwner {
            login: owner_login,
            avatar_url: None,
            user_type: UserType::Organization,
        },
        kind: ContainerKind::Repository,
    };

    (discussion.id, subject, repository)
}

fn transform_hf_paper(
    paper: HfPaperDto,
    paper_discussion: HfPaperDiscussionDto,
) -> (String, Subject, Repository) {
    let origin = static_url(HF_ORIGIN);
    let paper_id = if paper.id.trim().is_empty() {
        paper_discussion.paper_id.as_deref().unwrap_or("")
    } else {
        paper.id.as_str()
    };
    let html_url = append_path_segments(&origin, &["papers", paper_id])
        .unwrap_or_else(|_| static_url("https://huggingface.co/papers"));
    let papers_url = append_path_segments(&origin, &["papers"]).unwrap_or(origin);

    let mut subject = Subject::base(paper.title, SubjectType::Discussion, None, None);
    subject.html_url = Some(html_url);
    if !paper_id.is_empty() {
        subject.key = Some(paper_id.to_string());
    }
    let actor = first_participant_user(&paper_discussion.participating, None);
    subject.author.clone_from(&actor);
    subject.user = actor;
    subject.enriched = true;

    let repository = Repository {
        name: "papers".to_string(),
        full_name: "huggingface/papers".to_string(),
        html_url: papers_url,
        owner: RepositoryOwner {
            login: "huggingface".to_string(),
            avatar_url: None,
            user_type: UserType::Organization,
        },
        kind: ContainerKind::Feed,
    };

    (paper_discussion.id, subject, repository)
}

fn transform_hf_post(post: HfPostDto) -> (String, Subject, Repository) {
    let origin = static_url(HF_ORIGIN);
    let html_url = append_path_segments(&origin, &["posts", &post.author_name, &post.slug])
        .unwrap_or_else(|_| static_url("https://huggingface.co/posts"));
    let repo_url = append_path_segments(&origin, &[&post.author_name]).unwrap_or(origin);

    let title = post
        .title
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(&post.slug);

    let mut subject = Subject::base(title, SubjectType::Discussion, None, None);
    subject.html_url = Some(html_url);
    let actor = first_participant_user(&post.participating, Some(&post.author_name));
    subject.author.clone_from(&actor);
    subject.user = actor;
    subject.enriched = true;

    let repository = Repository {
        name: "posts".to_string(),
        full_name: format!("{}/posts", post.author_name),
        html_url: repo_url,
        owner: RepositoryOwner {
            login: post.author_name,
            avatar_url: None,
            user_type: UserType::User,
        },
        kind: ContainerKind::Feed,
    };

    (post.id, subject, repository)
}

fn transform_hf_blog(blog: HfBlogDto) -> (String, Subject, Repository) {
    let origin = static_url(HF_ORIGIN);
    let author = blog
        .author_name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());

    let html_url = match author {
        Some(a) => append_path_segments(&origin, &["blog", a, &blog.slug]),
        None => append_path_segments(&origin, &["blog", &blog.slug]),
    }
    .unwrap_or_else(|_| static_url("https://huggingface.co/blog"));
    let blog_url = append_path_segments(&origin, &["blog"]).unwrap_or(origin);

    let title = blog
        .title
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(&blog.slug);

    let mut subject = Subject::base(title, SubjectType::Discussion, None, None);
    subject.html_url = Some(html_url);
    let actor = first_participant_user(&blog.participating, author);
    subject.author.clone_from(&actor);
    subject.user = actor;
    subject.enriched = true;

    let owner_login = author.unwrap_or("huggingface").to_string();
    let repository = Repository {
        name: "blog".to_string(),
        full_name: format!("{owner_login}/blog"),
        html_url: blog_url,
        owner: RepositoryOwner {
            login: owner_login,
            avatar_url: None,
            user_type: if author.is_some() {
                UserType::User
            } else {
                UserType::Organization
            },
        },
        kind: ContainerKind::Feed,
    };

    (blog.id, subject, repository)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hf_avatar_normalization_handles_relative_absolute_and_rejects_unsafe() {
        assert_eq!(
            normalize_hf_avatar_url("/avatars/foo.png")
                .expect("relative")
                .as_str(),
            "https://huggingface.co/avatars/foo.png"
        );
        assert_eq!(
            normalize_hf_avatar_url("https://cdn-avatars.huggingface.co/a.jpg")
                .expect("absolute")
                .as_str(),
            "https://cdn-avatars.huggingface.co/a.jpg"
        );
        assert!(normalize_hf_avatar_url("//evil.example/a.png").is_none());
        assert!(normalize_hf_avatar_url("javascript:alert(1)").is_none());
    }
}
