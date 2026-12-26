//! GitLab Forge Adapter (GitLab.com Cloud & Self-Managed).
//!
//! Improvements over upstream Gitify v8.4.0 (documented in `docs/FEATURE_PARITY.md`):
//! - Proper HTTP 401/403/429/5xx error classification (upstream mapped all to `UNKNOWN`)
//! - Case-insensitive `gitlab.com` platform detection
//! - Maps `target.short_id` onto `subject.commit_sha` for Commit to-dos
//! - Honors `X-Next-Page` pagination, deduplicates pending/done passes, and respects `RateLimit-*`
//! - Enforces path-segment validation and bounded JSON decoding

use std::collections::HashSet;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use forgecue_models::{
    Account, AuthenticatedUser, ContainerKind, CoreError, ForgeKind, Notification,
    NotificationReason, NotificationUser, PlatformKind, Repository, RepositoryOwner, Subject,
    SubjectState, SubjectType, UserType,
};
use reqwest::Method;
use reqwest::header::{ACCEPT, HeaderMap, HeaderName, HeaderValue};
use secrecy::ExposeSecret;
use serde::Deserialize;
use tokio_util::sync::CancellationToken;
use url::Url;

use crate::http::{
    ForgeHttpClient, MAX_LIST_JSON_BYTES, MAX_METADATA_JSON_BYTES, append_path_segments,
    classify_http_error, ensure_same_origin, insert_sensitive_header, normalize_base_url,
    normalize_instance_origin, parse_exhausted_rate_limit_reset, parse_rfc3339_or_epoch,
    parse_safe_web_url, read_json_bounded, static_url,
};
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
            api_base_override: Some(normalize_base_url(base_url)),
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
            ResolvedAuth::Token(secret) => secret.expose_secret().trim(),
            _ => {
                return Err(CoreError::validation(
                    "GitLab requires a Personal Access Token",
                ));
            }
        };
        let mut headers = HeaderMap::new();
        headers.insert(ACCEPT, HeaderValue::from_static("application/json"));
        insert_sensitive_header(
            &mut headers,
            HeaderName::from_static("private-token"),
            token,
        )?;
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
    ) -> Result<(Vec<Notification>, Option<DateTime<Utc>>), CoreError> {
        let limit_pages = if fetch_all {
            max_pages.clamp(1, GITLAB_DEFAULT_MAX_PAGES)
        } else {
            1
        };

        let mut results = Vec::new();
        let mut rate_limit_reset_at = None;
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

            let resp_headers = resp.headers().clone();
            if let Some(rl) = parse_exhausted_rate_limit_reset(&resp_headers) {
                rate_limit_reset_at = Some(rl);
            }

            if !resp.status().is_success() {
                // Intentionally drop body so echoed PRIVATE-TOKEN cannot leak into logs
                let mut err = classify_http_error("GitLab", resp.status(), &resp_headers, None);
                if page > 1 || is_followup_pass {
                    err = err.with_page_error(true);
                }
                return Err(err);
            }

            let next_page_hdr = resp_headers
                .get("x-next-page")
                .and_then(|v| v.to_str().ok())
                .map(str::trim);

            let batch: Vec<GitLabTodoDto> =
                match read_json_bounded(resp, MAX_LIST_JSON_BYTES, "GitLab todos", cancel).await {
                    Ok(v) => v,
                    Err(err) => {
                        return Err(if page > 1 || is_followup_pass {
                            err.with_page_error(true)
                        } else {
                            err
                        });
                    }
                };
            let count = batch.len();
            for dto in batch {
                results.push(transform_gitlab_todo(account, dto));
            }
            match next_page_hdr {
                Some("") => break,
                None if count < GITLAB_PAGE_SIZE => break,
                Some(_) | None => {}
            }
        }
        Ok((results, rate_limit_reset_at))
    }
}

/// Validate and normalize GitLab hostname or `https://host[:port]` origin.
pub fn normalize_gitlab_origin(raw: &str) -> Result<String, CoreError> {
    normalize_instance_origin(raw, "GitLab")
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
        let trimmed = token.trim();
        if trimmed.is_empty() || trimmed.chars().any(|c| c.is_whitespace() || c.is_control()) {
            return Err(CoreError::validation(
                "GitLab token must be non-empty without whitespace or control characters",
            ));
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

        let (user_res, ver_res, pat_res) = tokio::join!(
            self.http
                .send(Method::GET, user_url, headers.clone(), None, cancel),
            self.http
                .send(Method::GET, ver_url, headers.clone(), None, cancel),
            self.http.send(Method::GET, pat_url, headers, None, cancel),
        );

        let user_resp = user_res?;
        if !user_resp.status().is_success() {
            return Err(classify_http_error(
                "GitLab",
                user_resp.status(),
                user_resp.headers(),
                None,
            ));
        }
        let user_dto: GitLabUserDto =
            read_json_bounded(user_resp, MAX_METADATA_JSON_BYTES, "GitLab /user", cancel).await?;

        let version = match ver_res {
            Ok(r) if r.status().is_success() => read_json_bounded::<GitLabVersionDto>(
                r,
                MAX_METADATA_JSON_BYTES,
                "GitLab /version",
                cancel,
            )
            .await
            .ok()
            .and_then(|v| v.version),
            _ => None,
        };
        let scopes = match pat_res {
            Ok(r) if r.status().is_success() => read_json_bounded::<GitLabPatSelfDto>(
                r,
                MAX_METADATA_JSON_BYTES,
                "GitLab PAT",
                cancel,
            )
            .await
            .map(|p| p.scopes)
            .unwrap_or_default(),
            _ => Vec::new(),
        };

        Ok(AuthenticatedAccountInfo {
            user: AuthenticatedUser {
                id: user_dto.id.to_string(),
                login: user_dto.username,
                name: user_dto.name.filter(|s| !s.trim().is_empty()),
                avatar_url: user_dto.avatar_url.as_deref().and_then(parse_safe_web_url),
            },
            platform: PlatformKind::detect(&ForgeKind::GitLab, &host),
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

        let (mut all, mut rate_limit_reset_at) = self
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
            let (done, done_rl) = self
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
            if done_rl.is_some() {
                rate_limit_reset_at = done_rl;
            }
            let seen: HashSet<String> = all.iter().map(|n| n.id.clone()).collect();
            for n in done {
                if !seen.contains(&n.id) {
                    all.push(n);
                }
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
                let url = append_path_segments(&base, &["todos", id, "mark_as_done"])?;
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
        intent: UrlResolveIntent,
        cancel: &CancellationToken,
    ) -> Result<Url, CoreError> {
        if cancel.is_cancelled() {
            return Err(CoreError::cancelled());
        }
        if let Some(html) = &notification.subject.html_url {
            return Ok(html.clone());
        }
        if let Some(api_url) = &notification.subject.api_url {
            let base = self.api_base_url(&account.hostname)?;
            ensure_same_origin(&base, api_url, base.scheme() == "https")?;
            let headers = Self::build_headers(auth_val)?;
            let resp = self
                .http
                .send(Method::GET, api_url.clone(), headers, None, cancel)
                .await;
            match resp {
                Ok(r) if r.status().is_success() => {
                    match read_json_bounded::<serde_json::Value>(
                        r,
                        MAX_METADATA_JSON_BYTES,
                        "GitLab resource",
                        cancel,
                    )
                    .await
                    {
                        Ok(val) => {
                            if let Some(u) = val
                                .get("web_url")
                                .or_else(|| val.get("html_url"))
                                .and_then(serde_json::Value::as_str)
                                .and_then(parse_safe_web_url)
                            {
                                return Ok(u);
                            }
                        }
                        Err(e) if e.is_cancelled() => return Err(e),
                        Err(_) => {}
                    }
                }
                Ok(r) if intent == UrlResolveIntent::Copy => {
                    return Err(classify_http_error("GitLab", r.status(), r.headers(), None));
                }
                Err(e) if e.is_cancelled() || intent == UrlResolveIntent::Copy => return Err(e),
                _ => {}
            }
        }
        Ok(notification.default_web_url())
    }

    fn account_web_urls(&self, account: &Account) -> AccountWebUrls {
        let origin =
            Url::parse(&account.origin_url()).unwrap_or_else(|_| static_url("https://gitlab.com"));
        let mk =
            |segs: &[&str]| append_path_segments(&origin, segs).unwrap_or_else(|_| origin.clone());
        let mut issues = mk(&["dashboard", "issues"]);
        issues
            .query_pairs_mut()
            .append_pair("assignee_username", &account.user.login);
        let pat_settings = mk(&["-", "user_settings", "personal_access_tokens"]);
        AccountWebUrls {
            profile: Some(mk(&[account.user.login.as_str()])),
            settings: Some(pat_settings.clone()),
            issues: Some(issues),
            pull_requests: Some(mk(&["dashboard", "merge_requests"])),
            notifications: Some(mk(&["dashboard", "todos"])),
            pat_settings: Some(pat_settings),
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
    let fallback_origin = Url::parse(&origin).unwrap_or_else(|_| static_url("https://gitlab.com"));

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
                kind: ContainerKind::Repository,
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
            kind: ContainerKind::Repository,
        },
    };

    let subject_type = match dto.target_type.as_str() {
        "Issue" => SubjectType::Issue,
        "MergeRequest" => SubjectType::PullRequest,
        "Commit" => SubjectType::Commit,
        _ => SubjectType::GitLabTodo,
    };

    let body_excerpt = dto
        .body
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string);
    let title = dto
        .target
        .as_ref()
        .and_then(|t| t.title.clone())
        .or_else(|| body_excerpt.clone())
        .unwrap_or_default();

    let mut subject = Subject::base(title.clone(), subject_type, None, None);
    if let Some(excerpt) = body_excerpt
        && excerpt != title
    {
        subject.excerpt = Some(excerpt);
    }
    subject.html_url = dto
        .target_url
        .as_deref()
        .and_then(parse_safe_web_url)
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

    Notification {
        id: dto.id.to_string(),
        account_id: account.id.clone(),
        forge: ForgeKind::GitLab,
        unread: dto.state == "pending",
        updated_at: parse_rfc3339_or_epoch(&dto.updated_at),
        reason: map_gitlab_reason(&dto.action_name),
        subject,
        repository,
        order: 0,
        forge_metadata: None,
    }
}

fn map_gitlab_actor(a: GitLabActorDto) -> NotificationUser {
    let user_type = UserType::infer_from_login(&a.username, None);
    NotificationUser {
        login: a.username,
        name: a.name.filter(|s| !s.trim().is_empty()),
        avatar_url: a.avatar_url.as_deref().and_then(parse_safe_web_url),
        html_url: a.web_url.as_deref().and_then(parse_safe_web_url),
        user_type,
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use forgecue_models::{AccountId, AuthMethod};
    use secrecy::SecretString;
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    use super::*;

    #[tokio::test]
    async fn resolve_notification_url_open_propagates_cancellation() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/api/v4/projects/1/issues/42"))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_delay(Duration::from_secs(5))
                    .set_body_json(serde_json::json!({
                        "web_url": "https://gitlab.example.com/org/repo/-/issues/42"
                    })),
            )
            .mount(&server)
            .await;

        let base = Url::parse(&format!("{}/api/v4/", server.uri())).expect("base");
        let http = ForgeHttpClient::new(crate::http::RetryPolicy::default()).expect("http");
        let adapter = GitLabAdapter::with_base_url_override(http, base.clone());
        let account = Account {
            id: AccountId::from_raw("gitlab:test:1:pat"),
            forge: ForgeKind::GitLab,
            method: AuthMethod::PersonalAccessToken,
            platform: PlatformKind::GitLabSelfManaged,
            hostname: server.uri(),
            version: None,
            client_id: None,
            username: None,
            cli_identity: None,
            user: AuthenticatedUser {
                id: "1".to_string(),
                login: "alice".to_string(),
                name: None,
                avatar_url: None,
            },
            scopes: Vec::new(),
            credential_generation: 1,
            position: 0,
            created_at: Utc::now(),
            last_refreshed_at: None,
            delivery_policy: None,
        };
        let auth = ResolvedAuth::Token(SecretString::from("glpat-test-token".to_string()));
        let api_url = base.join("projects/1/issues/42").expect("api url");
        let notif = Notification {
            id: "10".to_string(),
            account_id: account.id.clone(),
            forge: ForgeKind::GitLab,
            unread: true,
            updated_at: Utc::now(),
            reason: NotificationReason::Mention,
            subject: Subject::base("Slow issue", SubjectType::Issue, Some(api_url), None),
            repository: Repository {
                name: "repo".to_string(),
                full_name: "org/repo".to_string(),
                html_url: Url::parse("https://gitlab.example.com/org/repo").expect("url"),
                owner: RepositoryOwner {
                    login: "org".to_string(),
                    avatar_url: None,
                    user_type: UserType::Organization,
                },
                kind: ContainerKind::Repository,
            },
            order: 0,
            forge_metadata: None,
        };

        // 1. Mid-flight cancellation during `Open` propagates `Cancelled` instead of default_web_url.
        let cancel = CancellationToken::new();
        let cancel_bg = cancel.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(30)).await;
            cancel_bg.cancel();
        });
        let err = adapter
            .resolve_notification_url(&account, &auth, &notif, UrlResolveIntent::Open, &cancel)
            .await
            .expect_err("mid-flight cancellation must not fall back to default_web_url");
        assert!(err.is_cancelled(), "expected Cancelled, got {err:?}");

        // 2. Pre-cancelled token immediately returns `Cancelled`.
        let err2 = adapter
            .resolve_notification_url(&account, &auth, &notif, UrlResolveIntent::Open, &cancel)
            .await
            .expect_err("pre-cancelled token must return Cancelled");
        assert!(err2.is_cancelled());
    }
}
