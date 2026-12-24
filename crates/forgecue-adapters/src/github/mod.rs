//! GitHub Forge Adapter (Cloud, Enterprise Cloud Data Residency `*.ghe.com`, and GHES).

pub mod auth;
pub mod cli;
pub mod graphql;
pub mod handlers;

use async_trait::async_trait;
use base64::Engine as _;
use chrono::{DateTime, Utc};
use forgecue_models::{
    Account, AuthMethod, AuthenticatedUser, CoreError, ErrorKind, ForgeKind,
    GitHubGraphQlCapabilities, Notification, NotificationReason, PlatformKind, Repository,
    RepositoryOwner, Subject, SubjectType, UserType,
};
use reqwest::header::{
    ACCEPT, CACHE_CONTROL, CONTENT_TYPE, ETAG, HeaderMap, HeaderValue, IF_MODIFIED_SINCE,
    IF_NONE_MATCH, LAST_MODIFIED,
};
use reqwest::{Method, StatusCode};
use secrecy::ExposeSecret;
use serde::Deserialize;
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;
use url::Url;

use crate::http::{
    ForgeHttpClient, classify_http_error, ensure_same_origin, insert_auth_header, insert_header,
    parse_exhausted_rate_limit_reset, parse_next_link_header, parse_poll_interval_secs,
};
use crate::traits::{
    AccountWebUrls, ActionOutcome, AuthVerifyRequest, AuthenticatedAccountInfo, ForgeAdapter,
    ListNotificationsOptions, ListNotificationsOutcome, ResolvedAuth, UrlResolveIntent,
};

const GITHUB_PAGE_SIZE: usize = 50;

/// GitHub adapter supporting GitHub.com, Data Residency (`*.ghe.com`), and GHES.
#[derive(Debug, Clone)]
pub struct GitHubAdapter {
    http: ForgeHttpClient,
    /// Optional API base URL override for local `wiremock` integration tests.
    api_base_override: Option<Url>,
}

impl GitHubAdapter {
    pub fn new(http: ForgeHttpClient) -> Self {
        Self {
            http,
            api_base_override: None,
        }
    }

    /// Construct an adapter pointing REST + GraphQL calls at `base_url` (for tests).
    pub fn with_base_url_override(http: ForgeHttpClient, base_url: Url) -> Self {
        Self {
            http,
            api_base_override: Some(base_url),
        }
    }

    fn rest_base_url(&self, hostname: &str) -> Result<Url, CoreError> {
        if let Some(ov) = &self.api_base_override {
            return Ok(ov.clone());
        }
        let host = auth::validate_github_hostname(hostname)?;
        let raw = match PlatformKind::detect(ForgeKind::GitHub, &host) {
            PlatformKind::GitHubCloud => "https://api.github.com/".to_string(),
            PlatformKind::GitHubEnterpriseCloudDataResidency => format!("https://api.{host}/"),
            _ => format!("https://{host}/api/v3/"),
        };
        Url::parse(&raw).map_err(|e| CoreError::validation(format!("invalid REST base URL: {e}")))
    }

    fn graphql_url(&self, hostname: &str) -> Result<Url, CoreError> {
        if let Some(ov) = &self.api_base_override {
            return ov
                .join("graphql")
                .map_err(|e| CoreError::validation(format!("invalid GraphQL URL: {e}")));
        }
        let host = auth::validate_github_hostname(hostname)?;
        let raw = match PlatformKind::detect(ForgeKind::GitHub, &host) {
            PlatformKind::GitHubCloud => "https://api.github.com/graphql".to_string(),
            PlatformKind::GitHubEnterpriseCloudDataResidency => {
                format!("https://api.{host}/graphql")
            }
            _ => format!("https://{host}/api/graphql"),
        };
        Url::parse(&raw).map_err(|e| CoreError::validation(format!("invalid GraphQL URL: {e}")))
    }

    async fn resolve_auth_header(
        &self,
        hostname: &str,
        expected_user_id: Option<&str>,
        auth_val: &ResolvedAuth,
        cancel: &CancellationToken,
    ) -> Result<String, CoreError> {
        match auth_val {
            ResolvedAuth::Token(secret) => Ok(format!("token {}", secret.expose_secret())),
            ResolvedAuth::Basic { .. } => Err(CoreError::validation(
                "GitHub does not support HTTP Basic auth; use PAT, OAuth, or GitHub CLI",
            )),
            ResolvedAuth::GitHubCli { identity } => {
                let secret = cli::resolve_gh_cli_token(hostname, identity.as_ref(), cancel).await?;
                let header = format!("token {}", secret.expose_secret());
                // User-ID mismatch guard matching Gitify's `authenticateFromCli`
                if let Some(expected_uid) = expected_user_id {
                    let rest_base = self.rest_base_url(hostname)?;
                    let user_url = rest_base
                        .join("user")
                        .map_err(|e| CoreError::validation(format!("invalid /user URL: {e}")))?;
                    let mut headers = HeaderMap::new();
                    headers.insert(
                        ACCEPT,
                        HeaderValue::from_static("application/vnd.github+json"),
                    );
                    headers.insert(CACHE_CONTROL, HeaderValue::from_static("no-cache"));
                    insert_auth_header(&mut headers, &header)?;
                    let resp = self
                        .http
                        .send(Method::GET, user_url, headers, None, cancel)
                        .await?;
                    if resp.status().is_success()
                        && let Ok(user) = resp.json::<GitHubUserDto>().await
                        && user.id.to_string() != expected_uid
                    {
                        return Err(CoreError::new(
                            ErrorKind::BadCredentials,
                            "GitHub CLI is signed in as a different user; sign in again",
                        )
                        .with_status(401));
                    }
                }
                Ok(header)
            }
        }
    }

    async fn follow_json(
        &self,
        account: &Account,
        auth_header: &str,
        target: &Url,
        cancel: &CancellationToken,
    ) -> Result<Value, CoreError> {
        let rest_base = self.rest_base_url(&account.hostname)?;
        let require_https = self.api_base_override.is_none();
        ensure_same_origin(&rest_base, target, require_https)?;

        let mut headers = HeaderMap::new();
        headers.insert(
            ACCEPT,
            HeaderValue::from_static("application/vnd.github+json"),
        );
        insert_auth_header(&mut headers, auth_header)?;

        let resp = self
            .http
            .send(Method::GET, target.clone(), headers, None, cancel)
            .await?;
        let status = resp.status();
        let resp_headers = resp.headers().clone();
        if !status.is_success() {
            return Err(classify_http_error("GitHub", status, &resp_headers, None));
        }
        resp.json::<Value>().await.map_err(|e| {
            CoreError::new(
                ErrorKind::Unknown,
                format!("invalid JSON from GitHub resource: {e}"),
            )
        })
    }
}

#[derive(Debug, Deserialize)]
struct GitHubUserDto {
    id: u64,
    login: String,
    name: Option<String>,
    avatar_url: Option<String>,
}

#[derive(Debug, Deserialize)]
struct GitHubNotificationDto {
    id: String,
    unread: bool,
    updated_at: String,
    reason: String,
    subject: GitHubSubjectDto,
    repository: GitHubRepoDto,
}

#[derive(Debug, Deserialize)]
struct GitHubSubjectDto {
    title: String,
    #[serde(rename = "type")]
    subject_type: String,
    url: Option<String>,
    latest_comment_url: Option<String>,
}

#[derive(Debug, Deserialize)]
struct GitHubRepoDto {
    name: String,
    full_name: String,
    html_url: String,
    owner: GitHubOwnerDto,
}

#[derive(Debug, Deserialize)]
struct GitHubOwnerDto {
    login: String,
    avatar_url: Option<String>,
    #[serde(rename = "type")]
    user_type: Option<String>,
}

#[derive(Debug, Deserialize)]
struct GitHubApiErrorBody {
    message: Option<String>,
}

/// Extract ONLY the directive before the first `;` from `x-github-sso` (never persists/opens SSO URLs).
pub fn parse_sso_directive(headers: &HeaderMap) -> Option<String> {
    let raw = headers.get("x-github-sso")?.to_str().ok()?;
    let directive = raw.split(';').next()?.trim().to_ascii_lowercase();
    (!directive.is_empty()).then_some(directive)
}

/// Compute GitHub's `notification_referrer_id` parameter (`base64("018:NotificationThread{id}:{user_id}")`).
pub fn notification_referrer_id(notification_id: &str, user_id: &str) -> String {
    let raw = format!("018:NotificationThread{notification_id}:{user_id}");
    base64::engine::general_purpose::STANDARD.encode(raw)
}

#[async_trait]
impl ForgeAdapter for GitHubAdapter {
    fn forge_kind(&self) -> ForgeKind {
        ForgeKind::GitHub
    }

    fn validate_hostname(&self, hostname: &str) -> Result<String, CoreError> {
        auth::validate_github_hostname(hostname)
    }

    fn validate_token(&self, token: &str) -> Result<(), CoreError> {
        auth::validate_github_token(token)
    }

    async fn fetch_authenticated_user(
        &self,
        req: &AuthVerifyRequest,
        cancel: &CancellationToken,
    ) -> Result<AuthenticatedAccountInfo, CoreError> {
        let host = self.validate_hostname(&req.hostname)?;
        let rest_base = self.rest_base_url(&host)?;
        let url = rest_base
            .join("user")
            .map_err(|e| CoreError::validation(format!("invalid GitHub /user URL: {e}")))?;

        let auth_header = self
            .resolve_auth_header(&host, None, &req.auth, cancel)
            .await?;

        let mut headers = HeaderMap::new();
        headers.insert(
            ACCEPT,
            HeaderValue::from_static("application/vnd.github+json"),
        );
        headers.insert(CACHE_CONTROL, HeaderValue::from_static("no-cache"));
        insert_auth_header(&mut headers, &auth_header)?;

        let resp = self
            .http
            .send(Method::GET, url, headers, None, cancel)
            .await?;
        let status = resp.status();
        let resp_headers = resp.headers().clone();

        if !status.is_success() {
            let reason = resp
                .json::<GitHubApiErrorBody>()
                .await
                .ok()
                .and_then(|b| b.message);
            return Err(classify_http_error(
                "GitHub",
                status,
                &resp_headers,
                reason.as_deref(),
            ));
        }

        let scopes = resp_headers
            .get("x-oauth-scopes")
            .and_then(|v| v.to_str().ok())
            .map(|raw| {
                raw.split(',')
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(ToString::to_string)
                    .collect()
            })
            .unwrap_or_default();

        let version = match resp_headers
            .get("x-github-enterprise-version")
            .and_then(|v| v.to_str().ok())
        {
            Some(v) if !v.trim().is_empty() => Some(v.trim().to_string()),
            _ => Some("latest".to_string()),
        };

        let dto: GitHubUserDto = resp.json().await.map_err(|e| {
            CoreError::new(
                ErrorKind::Unknown,
                format!("invalid GitHub /user payload: {e}"),
            )
        })?;

        let platform = PlatformKind::detect(ForgeKind::GitHub, &host);
        let resolved_cli_identity = match &req.auth {
            ResolvedAuth::GitHubCli { identity } => identity.clone().or_else(|| {
                Some(forgecue_models::GitHubCliIdentity::Account {
                    login: dto.login.clone(),
                })
            }),
            _ => None,
        };

        Ok(AuthenticatedAccountInfo {
            user: AuthenticatedUser {
                id: dto.id.to_string(),
                login: dto.login,
                name: dto.name,
                avatar_url: dto.avatar_url.and_then(|u| Url::parse(&u).ok()),
            },
            platform,
            version,
            scopes,
            resolved_cli_identity,
        })
    }

    async fn list_notifications(
        &self,
        account: &Account,
        auth_val: &ResolvedAuth,
        options: &ListNotificationsOptions,
        cancel: &CancellationToken,
    ) -> Result<ListNotificationsOutcome, CoreError> {
        let rest_base = self.rest_base_url(&account.hostname)?;
        let auth_header = self
            .resolve_auth_header(&account.hostname, Some(&account.user.id), auth_val, cancel)
            .await?;

        let mut first_url = rest_base
            .join("notifications")
            .map_err(|e| CoreError::validation(format!("invalid /notifications URL: {e}")))?;
        {
            let mut qp = first_url.query_pairs_mut();
            qp.append_pair(
                "participating",
                if options.participating {
                    "true"
                } else {
                    "false"
                },
            );
            qp.append_pair("all", if options.fetch_read { "true" } else { "false" });
            qp.append_pair("per_page", &GITHUB_PAGE_SIZE.to_string());
        }

        let mut next_url = Some(first_url);
        let mut page_num: u32 = 0;
        let mut all_notifications = Vec::new();
        let mut first_etag: Option<String> = None;
        let mut first_last_modified: Option<String> = None;
        let mut poll_interval_secs: Option<u64> = None;
        let mut rate_limit_reset_at: Option<DateTime<Utc>> = None;
        let mut sso_required = false;

        let is_pat = account.method == AuthMethod::PersonalAccessToken;
        let require_https = self.api_base_override.is_none();

        while let Some(url) = next_url.take() {
            page_num += 1;
            if page_num > 1 {
                ensure_same_origin(&rest_base, &url, require_https)?;
            }

            let mut headers = HeaderMap::new();
            headers.insert(
                ACCEPT,
                HeaderValue::from_static("application/vnd.github+json"),
            );
            insert_auth_header(&mut headers, &auth_header)?;

            // Conditional headers apply strictly to page 1
            if page_num == 1 {
                if let Some(etag) = &options.if_none_match {
                    insert_header(&mut headers, IF_NONE_MATCH, etag)?;
                }
                if let Some(lm) = &options.if_modified_since {
                    insert_header(&mut headers, IF_MODIFIED_SINCE, lm)?;
                }
            }

            let resp = match self
                .http
                .send(Method::GET, url, headers, None, cancel)
                .await
            {
                Ok(r) => r,
                Err(err) => {
                    return Err(if page_num > 1 {
                        err.with_page_error(true)
                    } else {
                        err
                    });
                }
            };

            let status = resp.status();
            let resp_headers = resp.headers().clone();

            if let Some(pi) = parse_poll_interval_secs(&resp_headers) {
                poll_interval_secs = Some(poll_interval_secs.map_or(pi, |cur| cur.max(pi)));
            }
            if let Some(rl) = parse_exhausted_rate_limit_reset(&resp_headers) {
                rate_limit_reset_at = Some(rl);
            }

            if page_num == 1 && status == StatusCode::NOT_MODIFIED {
                return Ok(ListNotificationsOutcome::NotModified {
                    etag: resp_headers
                        .get(ETAG)
                        .and_then(|v| v.to_str().ok())
                        .map(ToString::to_string)
                        .or_else(|| options.if_none_match.clone()),
                    last_modified: resp_headers
                        .get(LAST_MODIFIED)
                        .and_then(|v| v.to_str().ok())
                        .map(ToString::to_string)
                        .or_else(|| options.if_modified_since.clone()),
                    poll_interval_secs,
                    rate_limit_reset_at,
                });
            }

            if !status.is_success() {
                let sso_req = is_pat
                    && status == StatusCode::FORBIDDEN
                    && parse_sso_directive(&resp_headers).as_deref() == Some("required");
                let reason = resp
                    .json::<GitHubApiErrorBody>()
                    .await
                    .ok()
                    .and_then(|b| b.message);
                let mut err =
                    classify_http_error("GitHub", status, &resp_headers, reason.as_deref());
                if sso_req {
                    err = err.with_sso_required(true);
                }
                if page_num > 1 {
                    err = err.with_page_error(true);
                }
                return Err(err);
            }

            if is_pat && parse_sso_directive(&resp_headers).as_deref() == Some("partial-results") {
                sso_required = true;
            }

            if page_num == 1 {
                first_etag = resp_headers
                    .get(ETAG)
                    .and_then(|v| v.to_str().ok())
                    .map(ToString::to_string);
                first_last_modified = resp_headers
                    .get(LAST_MODIFIED)
                    .and_then(|v| v.to_str().ok())
                    .map(ToString::to_string);
            }

            let items: Vec<GitHubNotificationDto> = resp.json().await.map_err(|e| {
                CoreError::new(
                    ErrorKind::Unknown,
                    format!("invalid GitHub notifications JSON: {e}"),
                )
            })?;

            for dto in items {
                all_notifications.push(transform_github_notification(account, dto));
            }

            if options.fetch_all_pages && page_num < options.max_pages {
                next_url = parse_next_link_header(&resp_headers);
            }
        }

        Ok(ListNotificationsOutcome::Fetched {
            notifications: all_notifications,
            etag: first_etag,
            last_modified: first_last_modified,
            poll_interval_secs,
            rate_limit_reset_at,
            sso_required,
        })
    }

    async fn enrich_notifications(
        &self,
        account: &Account,
        auth_val: &ResolvedAuth,
        mut notifications: Vec<Notification>,
        cancel: &CancellationToken,
    ) -> Result<Vec<Notification>, CoreError> {
        if notifications.is_empty() {
            return Ok(notifications);
        }

        let auth_header = self
            .resolve_auth_header(&account.hostname, Some(&account.user.id), auth_val, cancel)
            .await?;
        let gql_url = self.graphql_url(&account.hostname)?;
        let caps =
            GitHubGraphQlCapabilities::for_github(account.platform, account.version.as_deref());

        // 1. Collect all GraphQL-eligible notifications (`Issue`, `PullRequest`, `Discussion`)
        let targets: Vec<graphql::GraphQlNodeTarget> = notifications
            .iter()
            .filter_map(graphql::extract_graphql_target)
            .collect();

        let fragments = graphql::fetch_merged_fragments(
            &self.http,
            &gql_url,
            &auth_header,
            caps,
            &targets,
            cancel,
        )
        .await;

        // 2. Apply GraphQL fragments, REST enrichments (Commit/Release), and local handlers
        for n in &mut notifications {
            if cancel.is_cancelled() {
                break;
            }
            match n.subject.subject_type {
                SubjectType::Issue => {
                    if let Some(frag) = fragments.get(&n.id) {
                        handlers::apply_issue_fragment(&mut n.subject, frag);
                    }
                }
                SubjectType::PullRequest => {
                    if let Some(frag) = fragments.get(&n.id) {
                        handlers::apply_pull_request_fragment(
                            account,
                            n.updated_at,
                            &mut n.subject,
                            frag,
                        );
                    }
                }
                SubjectType::Discussion => {
                    if let Some(frag) = fragments.get(&n.id) {
                        handlers::apply_discussion_fragment(n.updated_at, &mut n.subject, frag);
                    }
                }
                SubjectType::Commit => {
                    if let Some(api_url) = n.subject.api_url.clone()
                        && let Ok(commit_json) = self
                            .follow_json(account, &auth_header, &api_url, cancel)
                            .await
                    {
                        let comment_json = match &n.subject.latest_comment_api_url {
                            Some(curl) if curl != &api_url => self
                                .follow_json(account, &auth_header, curl, cancel)
                                .await
                                .ok(),
                            _ => None,
                        };
                        handlers::apply_commit_rest(
                            &mut n.subject,
                            &commit_json,
                            comment_json.as_ref(),
                        );
                    }
                }
                SubjectType::Release => {
                    if let Some(api_url) = n.subject.api_url.clone()
                        && let Ok(rel_json) = self
                            .follow_json(account, &auth_header, &api_url, cancel)
                            .await
                    {
                        handlers::apply_release_rest(&mut n.subject, &rel_json);
                    }
                }
                _ => {
                    handlers::apply_local_enrichment(n);
                }
            }
        }

        Ok(notifications)
    }

    async fn mark_as_read(
        &self,
        account: &Account,
        auth_val: &ResolvedAuth,
        notification_ids: &[String],
        cancel: &CancellationToken,
    ) -> Vec<ActionOutcome> {
        let auth_header = match self
            .resolve_auth_header(&account.hostname, Some(&account.user.id), auth_val, cancel)
            .await
        {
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
        let rest_base = match self.rest_base_url(&account.hostname) {
            Ok(u) => u,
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
                let url = rest_base
                    .join(&format!("notifications/threads/{id}"))
                    .map_err(|e| CoreError::validation(format!("invalid thread URL: {e}")))?;
                let mut headers = HeaderMap::new();
                headers.insert(
                    ACCEPT,
                    HeaderValue::from_static("application/vnd.github+json"),
                );
                insert_auth_header(&mut headers, &auth_header)?;
                let resp = self
                    .http
                    .send(Method::PATCH, url, headers, None, cancel)
                    .await?;
                if !resp.status().is_success() {
                    return Err(classify_http_error(
                        "GitHub",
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
        if !account.capabilities().mark_as_done {
            // Exact Gitify fallback: fall back to mark_as_read on older GHES (< 3.13)
            return self
                .mark_as_read(account, auth_val, notification_ids, cancel)
                .await;
        }
        let auth_header = match self
            .resolve_auth_header(&account.hostname, Some(&account.user.id), auth_val, cancel)
            .await
        {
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
        let rest_base = match self.rest_base_url(&account.hostname) {
            Ok(u) => u,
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
                let url = rest_base
                    .join(&format!("notifications/threads/{id}"))
                    .map_err(|e| CoreError::validation(format!("invalid thread URL: {e}")))?;
                let mut headers = HeaderMap::new();
                headers.insert(
                    ACCEPT,
                    HeaderValue::from_static("application/vnd.github+json"),
                );
                insert_auth_header(&mut headers, &auth_header)?;
                let resp = self
                    .http
                    .send(Method::DELETE, url, headers, None, cancel)
                    .await?;
                if !resp.status().is_success() {
                    return Err(classify_http_error(
                        "GitHub",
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

    async fn unsubscribe(
        &self,
        account: &Account,
        auth_val: &ResolvedAuth,
        notification_id: &str,
        cancel: &CancellationToken,
    ) -> Result<(), CoreError> {
        let auth_header = self
            .resolve_auth_header(&account.hostname, Some(&account.user.id), auth_val, cancel)
            .await?;
        let rest_base = self.rest_base_url(&account.hostname)?;
        let url = rest_base
            .join(&format!(
                "notifications/threads/{notification_id}/subscription"
            ))
            .map_err(|e| CoreError::validation(format!("invalid subscription URL: {e}")))?;

        let mut headers = HeaderMap::new();
        headers.insert(
            ACCEPT,
            HeaderValue::from_static("application/vnd.github+json"),
        );
        headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));
        insert_auth_header(&mut headers, &auth_header)?;
        let body = serde_json::to_vec(&json!({ "ignored": true }))
            .map_err(|e| CoreError::new(ErrorKind::Unknown, format!("serialize body: {e}")))?;

        let resp = self
            .http
            .send(Method::PUT, url, headers, Some(body), cancel)
            .await?;
        if !resp.status().is_success() {
            return Err(classify_http_error(
                "GitHub",
                resp.status(),
                resp.headers(),
                None,
            ));
        }
        Ok(())
    }

    async fn resolve_notification_url(
        &self,
        account: &Account,
        auth_val: &ResolvedAuth,
        notification: &Notification,
        intent: UrlResolveIntent,
        cancel: &CancellationToken,
    ) -> Result<Url, CoreError> {
        let mut resolved = if let Some(html) = &notification.subject.html_url {
            Ok(html.clone())
        } else {
            let auth_header = self
                .resolve_auth_header(&account.hostname, Some(&account.user.id), auth_val, cancel)
                .await;
            match auth_header {
                Ok(h) => {
                    let mut candidate = None;
                    if let Some(comment_url) = &notification.subject.latest_comment_api_url {
                        match self.follow_json(account, &h, comment_url, cancel).await {
                            Ok(val) => {
                                if let Some(u) = val
                                    .get("html_url")
                                    .and_then(Value::as_str)
                                    .and_then(|s| Url::parse(s).ok())
                                {
                                    candidate = Some(Ok(u));
                                }
                            }
                            Err(err)
                                if intent == UrlResolveIntent::Copy
                                    && matches!(err.http_status, Some(404 | 410))
                                    && notification.subject.api_url.as_ref()
                                        != Some(comment_url) =>
                            {
                                // Deleted comment fallback (copy intent only, matching Gitify)
                            }
                            Err(err) => {
                                candidate = Some(Err(err));
                            }
                        }
                    }

                    if candidate.is_none()
                        && let Some(api_url) = &notification.subject.api_url
                    {
                        match self.follow_json(account, &h, api_url, cancel).await {
                            Ok(val) => {
                                if let Some(u) = val
                                    .get("html_url")
                                    .and_then(Value::as_str)
                                    .and_then(|s| Url::parse(s).ok())
                                {
                                    candidate = Some(Ok(u));
                                }
                            }
                            Err(err) => {
                                candidate = Some(Err(err));
                            }
                        }
                    }

                    candidate.unwrap_or_else(|| Ok(notification.default_web_url()))
                }
                Err(e) => Err(e),
            }
        };

        if let Err(err) = resolved {
            match intent {
                UrlResolveIntent::Open => resolved = Ok(notification.default_web_url()),
                UrlResolveIntent::Copy => return Err(err),
            }
        }

        let mut url = resolved?;
        match intent {
            UrlResolveIntent::Open => {
                // Attach GitHub-specific notification_referrer_id preserving fragment anchors
                let referrer = notification_referrer_id(&notification.id, &account.user.id);
                let existing: Vec<(String, String)> = url
                    .query_pairs()
                    .filter(|(k, _)| k != "notification_referrer_id")
                    .map(|(k, v)| (k.into_owned(), v.into_owned()))
                    .collect();
                {
                    let mut qp = url.query_pairs_mut();
                    qp.clear();
                    for (k, v) in existing {
                        qp.append_pair(&k, &v);
                    }
                    qp.append_pair("notification_referrer_id", &referrer);
                }
            }
            UrlResolveIntent::Copy => {
                // Strip notification_referrer_id cleanly for shareable links
                let existing: Vec<(String, String)> = url
                    .query_pairs()
                    .filter(|(k, _)| k != "notification_referrer_id")
                    .map(|(k, v)| (k.into_owned(), v.into_owned()))
                    .collect();
                if existing.is_empty() {
                    url.set_query(None);
                } else {
                    let mut qp = url.query_pairs_mut();
                    qp.clear();
                    for (k, v) in existing {
                        qp.append_pair(&k, &v);
                    }
                }
            }
        }

        Ok(url)
    }

    fn account_web_urls(&self, account: &Account) -> AccountWebUrls {
        let origin = account.origin_url();
        let fallback = Url::parse("https://github.com").unwrap_or_else(|_| {
            // Static valid literal; unreachable
            Url::parse("https://example.com")
                .ok()
                .unwrap_or_else(|| unreachable!())
        });
        let mk = |path: &str| {
            Url::parse(&format!("{origin}{path}")).unwrap_or_else(|_| fallback.clone())
        };
        let settings_path = match account.method {
            AuthMethod::CustomOAuthApp => account.client_id.as_deref().map_or_else(
                || "/settings/developers".to_string(),
                |cid| format!("/settings/connections/applications/{cid}"),
            ),
            AuthMethod::GitHubCli | AuthMethod::OAuthDeviceFlow => {
                "/settings/applications".to_string()
            }
            AuthMethod::PersonalAccessToken => "/settings/tokens".to_string(),
        };
        AccountWebUrls {
            profile: mk(&format!("/{}", account.user.login)),
            settings: mk(&settings_path),
            issues: mk("/issues"),
            pull_requests: mk("/pulls"),
            notifications: mk("/notifications"),
            pat_settings: mk("/settings/tokens"),
        }
    }
}

fn transform_github_notification(account: &Account, dto: GitHubNotificationDto) -> Notification {
    let updated_at = DateTime::parse_from_rfc3339(&dto.updated_at)
        .map_or_else(|_| Utc::now(), |dt| dt.with_timezone(&Utc));
    let subject_type = SubjectType::from_forge_str(&dto.subject.subject_type);
    let api_url = dto.subject.url.as_deref().and_then(|s| Url::parse(s).ok());
    let latest_comment_api_url = dto
        .subject
        .latest_comment_url
        .as_deref()
        .and_then(|s| Url::parse(s).ok());

    let mut subject = Subject::base(
        dto.subject.title,
        subject_type,
        api_url,
        latest_comment_api_url,
    );
    // Extract trailing numeric ID early for Issue/PR/Discussion display even before enrichment
    if matches!(
        subject_type,
        SubjectType::Issue | SubjectType::PullRequest | SubjectType::Discussion
    ) && let Some(num) = subject
        .api_url
        .as_ref()
        .and_then(|u| u.path_segments()?.next_back()?.parse::<u64>().ok())
    {
        subject.number = Some(num);
    }

    let fallback_repo_url = Url::parse(&format!(
        "{}/{}",
        account.origin_url(),
        dto.repository.full_name
    ))
    .unwrap_or_else(|_| {
        Url::parse("https://github.com")
            .ok()
            .unwrap_or_else(|| unreachable!())
    });

    Notification {
        id: dto.id,
        account_id: account.id.clone(),
        forge: ForgeKind::GitHub,
        unread: dto.unread,
        updated_at,
        reason: NotificationReason::from_code(&dto.reason),
        subject,
        repository: Repository {
            name: dto.repository.name,
            full_name: dto.repository.full_name,
            html_url: Url::parse(&dto.repository.html_url).unwrap_or(fallback_repo_url),
            owner: RepositoryOwner {
                login: dto.repository.owner.login,
                avatar_url: dto
                    .repository
                    .owner
                    .avatar_url
                    .as_deref()
                    .and_then(|s| Url::parse(s).ok()),
                user_type: UserType::parse_forge_type(
                    dto.repository.owner.user_type.as_deref().unwrap_or("User"),
                ),
            },
        },
        order: 0,
        forge_metadata: None,
    }
}
