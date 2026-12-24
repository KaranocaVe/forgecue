//! GitLab Forge Adapter (GitLab.com Cloud & Self-Managed).
//!
//! Improvements over upstream Gitify v8.4.0 (documented in `docs/FEATURE_PARITY.md`):
//! - Proper HTTP 401/403/429/5xx error classification (upstream mapped all to `UNKNOWN`)
//! - Case-insensitive `gitlab.com` platform detection
//! - Maps `target.short_id` onto `subject.commit_sha` for Commit to-dos
//! - Supports self-managed instances with ports/IPs cleanly

use std::fmt::Write as _;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use forgecue_models::{
    Account, AuthenticatedUser, CoreError, ErrorKind, ForgeKind, Notification, NotificationReason,
    NotificationUser, PlatformKind, Repository, RepositoryOwner, Subject, SubjectState,
    SubjectType, UserType,
};
use reqwest::Method;
use reqwest::header::{ACCEPT, HeaderMap, HeaderName, HeaderValue};
use secrecy::ExposeSecret;
use serde::Deserialize;
use tokio_util::sync::CancellationToken;
use url::Url;

use crate::http::{ForgeHttpClient, classify_http_error, ensure_same_origin, insert_header};
use crate::traits::{
    AccountWebUrls, ActionOutcome, AuthVerifyRequest, AuthenticatedAccountInfo, ForgeAdapter,
    ListNotificationsOptions, ListNotificationsOutcome, ResolvedAuth, UrlResolveIntent,
};

const GITLAB_PAGE_SIZE: usize = 100;
const GITLAB_DEFAULT_MAX_PAGES: u32 = 10;

/// GitLab Cloud & Self-Managed adapter (`api/v4/todos`).
#[derive(Debug, Clone)]
pub struct GitLabAdapter {
    http: ForgeHttpClient,
    api_base_override: Option<Url>,
}

impl GitLabAdapter {
    pub fn new(http: ForgeHttpClient) -> Self {
        Self {
            http,
            api_base_override: None,
        }
    }

    pub fn with_base_url_override(http: ForgeHttpClient, base_url: Url) -> Self {
        Self {
            http,
            api_base_override: Some(base_url),
        }
    }

    fn api_base_url(&self, hostname: &str) -> Result<Url, CoreError> {
        if let Some(ov) = &self.api_base_override {
            return Ok(ov.clone());
        }
        let origin = normalize_gitlab_origin(hostname)?;
        Url::parse(&format!("{origin}/api/v4/"))
            .map_err(|e| CoreError::validation(format!("invalid GitLab API URL: {e}")))
    }

    fn build_headers(auth: &ResolvedAuth) -> Result<HeaderMap, CoreError> {
        let token = match auth {
            ResolvedAuth::Token(secret) => secret.expose_secret(),
            _ => {
                return Err(CoreError::validation(
                    "GitLab requires a Personal Access Token",
                ));
            }
        };
        let mut headers = HeaderMap::new();
        headers.insert(ACCEPT, HeaderValue::from_static("application/json"));
        let mut tok_val = HeaderValue::from_str(token)
            .map_err(|_| CoreError::validation("invalid characters in GitLab token"))?;
        tok_val.set_sensitive(true);
        headers.insert(HeaderName::from_static("private-token"), tok_val);
        Ok(headers)
    }

    #[allow(clippy::too_many_arguments)]
    async fn list_todos_for_state(
        &self,
        account: &Account,
        base: &Url,
        headers: &HeaderMap,
        state: &str,
        fetch_all: bool,
        max_pages: u32,
        is_followup_pass: bool,
        cancel: &CancellationToken,
    ) -> Result<Vec<Notification>, CoreError> {
        let limit_pages = if fetch_all {
            max_pages.clamp(1, GITLAB_DEFAULT_MAX_PAGES)
        } else {
            1
        };

        let mut results = Vec::new();
        for page in 1..=limit_pages {
            let mut url = base
                .join("todos")
                .map_err(|e| CoreError::validation(format!("invalid GitLab todos URL: {e}")))?;
            {
                let mut qp = url.query_pairs_mut();
                qp.append_pair("per_page", &GITLAB_PAGE_SIZE.to_string());
                qp.append_pair("state", state);
                qp.append_pair("page", &page.to_string());
            }

            let resp = match self
                .http
                .send(Method::GET, url, headers.clone(), None, cancel)
                .await
            {
                Ok(r) => r,
                Err(err) => {
                    return Err(if page > 1 || is_followup_pass {
                        err.with_page_error(true)
                    } else {
                        err
                    });
                }
            };

            if !resp.status().is_success() {
                // Intentionally drop body so echoed PRIVATE-TOKEN cannot leak into logs
                let mut err = classify_http_error("GitLab", resp.status(), resp.headers(), None);
                if page > 1 || is_followup_pass {
                    err = err.with_page_error(true);
                }
                return Err(err);
            }

            let batch: Vec<GitLabTodoDto> = resp.json().await.map_err(|e| {
                CoreError::new(
                    ErrorKind::Unknown,
                    format!("invalid GitLab todos JSON: {e}"),
                )
            })?;
            let count = batch.len();
            for dto in batch {
                results.push(transform_gitlab_todo(account, dto));
            }
            if count < GITLAB_PAGE_SIZE {
                break;
            }
        }
        Ok(results)
    }
}

/// Validate and normalize GitLab hostname or `https://host[:port]` origin.
pub fn normalize_gitlab_origin(raw: &str) -> Result<String, CoreError> {
    let trimmed = raw.trim().trim_end_matches('/');
    if trimmed.is_empty() || trimmed.chars().any(char::is_whitespace) {
        return Err(CoreError::validation("GitLab hostname must not be empty"));
    }
    let with_scheme = if trimmed.starts_with("https://") || trimmed.starts_with("http://") {
        trimmed.to_string()
    } else {
        format!("https://{trimmed}")
    };
    let parsed = Url::parse(&with_scheme)
        .map_err(|e| CoreError::validation(format!("invalid GitLab hostname: {e}")))?;
    if !matches!(parsed.scheme(), "https" | "http") {
        return Err(CoreError::validation(
            "GitLab origin must use http or https",
        ));
    }
    if parsed.host_str().is_none_or(str::is_empty) {
        return Err(CoreError::validation("GitLab origin missing host"));
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err(CoreError::validation(
            "GitLab origin must not contain credentials",
        ));
    }
    if parsed.path() != "/" && !parsed.path().is_empty() {
        return Err(CoreError::validation(
            "GitLab hostname must not include a subpath",
        ));
    }
    let mut origin = format!("{}://{}", parsed.scheme(), parsed.host_str().unwrap_or(""));
    if let Some(port) = parsed.port() {
        let _ = write!(origin, ":{port}");
    }
    Ok(origin.to_ascii_lowercase())
}

#[derive(Debug, Deserialize)]
struct GitLabUserDto {
    id: u64,
    username: String,
    name: Option<String>,
    avatar_url: Option<String>,
}

#[derive(Debug, Deserialize)]
struct GitLabVersionDto {
    version: Option<String>,
}

#[derive(Debug, Deserialize)]
struct GitLabPatSelfDto {
    #[serde(default)]
    scopes: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct GitLabTodoDto {
    id: u64,
    state: String,
    action_name: String,
    target_type: String,
    target_url: Option<String>,
    body: Option<String>,
    updated_at: String,
    author: Option<GitLabActorDto>,
    project: Option<GitLabProjectDto>,
    target: Option<GitLabTargetDto>,
}

#[derive(Debug, Deserialize)]
struct GitLabActorDto {
    username: String,
    name: Option<String>,
    avatar_url: Option<String>,
    web_url: Option<String>,
}

#[derive(Debug, Deserialize)]
struct GitLabProjectDto {
    path: String,
    path_with_namespace: String,
}

#[derive(Debug, Deserialize)]
struct GitLabTargetDto {
    iid: Option<u64>,
    title: Option<String>,
    state: Option<String>,
    draft: Option<bool>,
    work_in_progress: Option<bool>,
    user_notes_count: Option<u32>,
    short_id: Option<String>,
    author: Option<GitLabActorDto>,
}

#[async_trait]
impl ForgeAdapter for GitLabAdapter {
    fn forge_kind(&self) -> ForgeKind {
        ForgeKind::GitLab
    }

    fn validate_hostname(&self, hostname: &str) -> Result<String, CoreError> {
        let origin = normalize_gitlab_origin(hostname)?;
        // Store bare host if standard https default port, otherwise preserve origin
        Ok(origin
            .strip_prefix("https://")
            .filter(|rest| !rest.contains(':'))
            .map_or(origin.clone(), ToString::to_string))
    }

    fn validate_token(&self, token: &str) -> Result<(), CoreError> {
        if token.trim().is_empty() {
            return Err(CoreError::validation("GitLab token must not be empty"));
        }
        Ok(())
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
            .map_err(|e| CoreError::validation(format!("invalid /user URL: {e}")))?;
        let ver_url = base
            .join("version")
            .map_err(|e| CoreError::validation(format!("invalid /version URL: {e}")))?;
        let pat_url = base
            .join("personal_access_tokens/self")
            .map_err(|e| CoreError::validation(format!("invalid /self URL: {e}")))?;

        let (user_res, ver_res, pat_res) = futures::future::join3(
            self.http
                .send(Method::GET, user_url, headers.clone(), None, cancel),
            self.http
                .send(Method::GET, ver_url, headers.clone(), None, cancel),
            self.http.send(Method::GET, pat_url, headers, None, cancel),
        )
        .await;

        let user_resp = user_res?;
        if !user_resp.status().is_success() {
            return Err(classify_http_error(
                "GitLab",
                user_resp.status(),
                user_resp.headers(),
                None,
            ));
        }
        let user_dto: GitLabUserDto = user_resp.json().await.map_err(|e| {
            CoreError::new(
                ErrorKind::Unknown,
                format!("invalid GitLab /user payload: {e}"),
            )
        })?;

        let version = match ver_res {
            Ok(r) if r.status().is_success() => r
                .json::<GitLabVersionDto>()
                .await
                .ok()
                .and_then(|v| v.version),
            _ => None,
        };
        let scopes = match pat_res {
            Ok(r) if r.status().is_success() => r
                .json::<GitLabPatSelfDto>()
                .await
                .map(|p| p.scopes)
                .unwrap_or_default(),
            _ => Vec::new(),
        };

        Ok(AuthenticatedAccountInfo {
            user: AuthenticatedUser {
                id: user_dto.id.to_string(),
                login: user_dto.username,
                name: user_dto.name,
                avatar_url: user_dto.avatar_url.and_then(|u| Url::parse(&u).ok()),
            },
            platform: PlatformKind::detect(ForgeKind::GitLab, &host),
            version,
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
        let base = self.api_base_url(&account.hostname)?;
        let headers = Self::build_headers(auth_val)?;

        let mut all = self
            .list_todos_for_state(
                account,
                &base,
                &headers,
                "pending",
                options.fetch_all_pages,
                options.max_pages,
                false,
                cancel,
            )
            .await?;

        if options.fetch_read {
            let done = self
                .list_todos_for_state(
                    account,
                    &base,
                    &headers,
                    "done",
                    options.fetch_all_pages,
                    options.max_pages,
                    true,
                    cancel,
                )
                .await?;
            all.extend(done);
        }

        Ok(ListNotificationsOutcome::Fetched {
            notifications: all,
            etag: None,
            last_modified: None,
            poll_interval_secs: None,
            rate_limit_reset_at: None,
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
        let base = match self.api_base_url(&account.hostname) {
            Ok(b) => b,
            Err(e) => {
                return notification_ids
                    .iter()
                    .map(|id| ActionOutcome {
                        notification_id: id.clone(),
                        result: Err(e.clone()),
                    })
                    .collect();
            }
        };
        let headers = match Self::build_headers(auth_val) {
            Ok(h) => h,
            Err(e) => {
                return notification_ids
                    .iter()
                    .map(|id| ActionOutcome {
                        notification_id: id.clone(),
                        result: Err(e.clone()),
                    })
                    .collect();
            }
        };

        let mut outcomes = Vec::with_capacity(notification_ids.len());
        for id in notification_ids {
            let res = async {
                let url = base
                    .join(&format!("todos/{id}/mark_as_done"))
                    .map_err(|e| CoreError::validation(format!("invalid GitLab todo URL: {e}")))?;
                let resp = self
                    .http
                    .send(Method::POST, url, headers.clone(), None, cancel)
                    .await?;
                if !resp.status().is_success() {
                    return Err(classify_http_error(
                        "GitLab",
                        resp.status(),
                        resp.headers(),
                        None,
                    ));
                }
                Ok(())
            }
            .await;
            outcomes.push(ActionOutcome {
                notification_id: id.clone(),
                result: res,
            });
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
        // GitLab has a single `mark_as_done` transition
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
            "GitLab To-Dos do not support thread unsubscribe",
        ))
    }

    async fn resolve_notification_url(
        &self,
        account: &Account,
        auth_val: &ResolvedAuth,
        notification: &Notification,
        _intent: UrlResolveIntent,
        cancel: &CancellationToken,
    ) -> Result<Url, CoreError> {
        if let Some(html) = &notification.subject.html_url {
            return Ok(html.clone());
        }
        if let Some(api_url) = &notification.subject.api_url {
            let base = self.api_base_url(&account.hostname)?;
            ensure_same_origin(&base, api_url, self.api_base_override.is_none())?;
            let mut headers = Self::build_headers(auth_val)?;
            let _ = insert_header(&mut headers, ACCEPT, "application/json");
            let resp = self
                .http
                .send(Method::GET, api_url.clone(), headers, None, cancel)
                .await?;
            if resp.status().is_success()
                && let Ok(val) = resp.json::<serde_json::Value>().await
                && let Some(u) = val
                    .get("web_url")
                    .or_else(|| val.get("html_url"))
                    .and_then(serde_json::Value::as_str)
                    .and_then(|s| Url::parse(s).ok())
            {
                return Ok(u);
            }
        }
        Ok(notification.default_web_url())
    }

    fn account_web_urls(&self, account: &Account) -> AccountWebUrls {
        let origin = account.origin_url();
        let fallback = Url::parse("https://gitlab.com")
            .ok()
            .unwrap_or_else(|| unreachable!());
        let mk = |p: &str| Url::parse(&format!("{origin}{p}")).unwrap_or_else(|_| fallback.clone());
        AccountWebUrls {
            profile: mk(&format!("/{}", account.user.login)),
            settings: mk("/-/user_settings/personal_access_tokens"),
            issues: mk(&format!(
                "/dashboard/issues?assignee_username={}",
                account.user.login
            )),
            pull_requests: mk("/dashboard/merge_requests"),
            notifications: mk("/dashboard/todos"),
            pat_settings: mk("/-/user_settings/personal_access_tokens"),
        }
    }
}

fn map_gitlab_reason(action: &str) -> NotificationReason {
    match action.trim().to_ascii_lowercase().as_str() {
        "assigned" => NotificationReason::Assign,
        "mentioned" | "directly_addressed" => NotificationReason::Mention,
        "build_failed" => NotificationReason::CiActivity,
        "marked" => NotificationReason::Manual,
        "approval_required" => NotificationReason::ApprovalRequested,
        "unmergeable" | "merge_train_removed" => NotificationReason::StateChange,
        "member_access_requested" => NotificationReason::MemberFeatureRequested,
        "review_requested" => NotificationReason::ReviewRequested,
        "review_submitted" => NotificationReason::Comment,
        _ => NotificationReason::Subscribed,
    }
}

fn transform_gitlab_todo(account: &Account, dto: GitLabTodoDto) -> Notification {
    let origin = account.origin_url();
    let fallback_origin = Url::parse(&origin).unwrap_or_else(|_| {
        Url::parse("https://gitlab.com")
            .ok()
            .unwrap_or_else(|| unreachable!())
    });

    let repository = match dto.project {
        Some(proj) => {
            let full_name = proj.path_with_namespace;
            let owner_login = full_name
                .rfind('/')
                .map_or_else(|| full_name.clone(), |idx| full_name[..idx].to_string());
            let repo_url = Url::parse(&format!("{origin}/{full_name}"))
                .unwrap_or_else(|_| fallback_origin.clone());
            Repository {
                name: proj.path,
                full_name,
                html_url: repo_url,
                owner: RepositoryOwner {
                    login: owner_login,
                    avatar_url: None,
                    user_type: UserType::User,
                },
            }
        }
        None => Repository {
            name: "unknown".to_string(),
            full_name: "unknown".to_string(),
            html_url: fallback_origin.clone(),
            owner: RepositoryOwner {
                login: "unknown".to_string(),
                avatar_url: None,
                user_type: UserType::User,
            },
        },
    };

    let subject_type = match dto.target_type.as_str() {
        "Issue" => SubjectType::Issue,
        "MergeRequest" => SubjectType::PullRequest,
        "Commit" => SubjectType::Commit,
        _ => SubjectType::GitLabTodo,
    };

    let title = dto
        .target
        .as_ref()
        .and_then(|t| t.title.clone())
        .or(dto.body)
        .unwrap_or_default();

    let mut subject = Subject::base(title, subject_type, None, None);
    subject.html_url = dto
        .target_url
        .as_deref()
        .and_then(|s| Url::parse(s).ok())
        .or_else(|| Some(repository.html_url.clone()));

    if let Some(target) = dto.target {
        subject.number = target.iid;
        subject.commit_sha = target.short_id;
        subject.comment_count = target.user_notes_count;
        subject.author = target.author.map(map_gitlab_actor);
        subject.state = match (dto.target_type.as_str(), target.state.as_deref()) {
            ("MergeRequest", Some("opened")) => {
                if target.draft.unwrap_or(false) || target.work_in_progress.unwrap_or(false) {
                    Some(SubjectState::Draft)
                } else {
                    Some(SubjectState::Open)
                }
            }
            ("MergeRequest", Some("merged")) => Some(SubjectState::Merged),
            (_, Some("opened")) => Some(SubjectState::Open),
            (_, Some("closed")) => Some(SubjectState::Closed),
            _ => None,
        };
    }

    subject.user = dto.author.map(map_gitlab_actor);
    subject.enriched = true;

    let updated_at = DateTime::parse_from_rfc3339(&dto.updated_at)
        .map_or_else(|_| Utc::now(), |dt| dt.with_timezone(&Utc));

    Notification {
        id: dto.id.to_string(),
        account_id: account.id.clone(),
        forge: ForgeKind::GitLab,
        unread: dto.state == "pending",
        updated_at,
        reason: map_gitlab_reason(&dto.action_name),
        subject,
        repository,
        order: 0,
        forge_metadata: None,
    }
}

fn map_gitlab_actor(a: GitLabActorDto) -> NotificationUser {
    NotificationUser {
        login: a.username,
        name: a.name,
        avatar_url: a.avatar_url.and_then(|s| Url::parse(&s).ok()),
        html_url: a.web_url.and_then(|s| Url::parse(&s).ok()),
        user_type: UserType::User,
    }
}
