//! GitHub Forge Adapter (Cloud, Enterprise Cloud Data Residency `*.ghe.com`, and GHES).

pub mod auth;
pub mod cli;
#[cfg(feature = "git-forges")]
pub mod graphql;
#[cfg(feature = "git-forges")]
pub mod handlers;
#[cfg(feature = "git-forges")]
mod rest;
#[cfg(feature = "git-forges")]
mod urls;

#[cfg(feature = "git-forges")]
mod adapter_impl {
    use async_trait::async_trait;
    use forgecue_models::{
        Account, AuthenticatedUser, CoreError, ErrorKind, ForgeKind, GitHubCliIdentity,
        GitHubGraphQlCapabilities, Notification, PlatformKind, SubjectType,
    };
    use reqwest::Method;
    use reqwest::header::{ACCEPT, CACHE_CONTROL, CONTENT_TYPE, HeaderMap, HeaderValue};
    use secrecy::{ExposeSecret, SecretString};
    use serde_json::json;
    use tokio_util::sync::CancellationToken;
    use url::Url;

    use super::rest::{GitHubApiErrorBody, GitHubUserDto};
    use super::{auth, cli, graphql, handlers};
    use crate::http::{
        ForgeHttpClient, MAX_ERROR_JSON_BYTES, MAX_METADATA_JSON_BYTES, append_path_segments,
        classify_http_error, insert_auth_header, normalize_base_url, parse_safe_web_url,
        read_error_json_or_cancel, read_json_bounded,
    };
    use crate::traits::{
        AccountWebUrls, ActionOutcome, AuthVerifyRequest, AuthenticatedAccountInfo, ForgeAdapter,
        ListNotificationsOptions, ListNotificationsOutcome, ResolvedAuth, UrlResolveIntent,
    };

    /// GitHub adapter supporting GitHub.com, Data Residency (`*.ghe.com`), and GHES.
    #[derive(Debug, Clone)]
    pub struct GitHubAdapter {
        pub(super) http: ForgeHttpClient,
        /// Optional API base URL override for local `wiremock` integration tests.
        pub(super) api_base_override: Option<Url>,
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
                api_base_override: Some(normalize_base_url(base_url)),
            }
        }

        pub(super) async fn resolve_auth_header(
            &self,
            hostname: &str,
            expected_user_id: Option<&str>,
            auth_val: &ResolvedAuth,
            cancel: &CancellationToken,
        ) -> Result<SecretString, CoreError> {
            match auth_val {
                ResolvedAuth::Token(secret) => Ok(SecretString::from(format!(
                    "token {}",
                    secret.expose_secret().trim()
                ))),
                ResolvedAuth::None | ResolvedAuth::Basic { .. } => Err(CoreError::validation(
                    "GitHub requires PAT, OAuth, or GitHub CLI authentication",
                )),
                ResolvedAuth::GitHubCli { identity } => {
                    let secret =
                        cli::resolve_gh_cli_token(hostname, identity.as_ref(), cancel).await?;
                    let header =
                        SecretString::from(format!("token {}", secret.expose_secret().trim()));
                    // Fail-closed User-ID mismatch guard matching Gitify's `authenticateFromCli`
                    if let Some(expected_uid) = expected_user_id {
                        let rest_base = self.rest_base_url(hostname)?;
                        let user_url = rest_base.join("user").map_err(|e| {
                            CoreError::validation(format!("invalid /user URL: {e}"))
                        })?;
                        let mut headers = HeaderMap::new();
                        headers.insert(
                            ACCEPT,
                            HeaderValue::from_static("application/vnd.github+json"),
                        );
                        headers.insert(CACHE_CONTROL, HeaderValue::from_static("no-cache"));
                        insert_auth_header(&mut headers, header.expose_secret())?;
                        let resp = self
                            .http
                            .send(Method::GET, user_url, headers, None, cancel)
                            .await?;
                        let status = resp.status();
                        let resp_headers = resp.headers().clone();
                        if !status.is_success() {
                            let reason = read_error_json_or_cancel::<GitHubApiErrorBody>(
                                resp,
                                MAX_ERROR_JSON_BYTES,
                                "GitHub error",
                                cancel,
                            )
                            .await?
                            .and_then(|b| b.message);
                            return Err(classify_http_error(
                                "GitHub",
                                status,
                                &resp_headers,
                                reason.as_deref(),
                            ));
                        }
                        let user: GitHubUserDto = read_json_bounded(
                            resp,
                            MAX_METADATA_JSON_BYTES,
                            "GitHub CLI /user verification",
                            cancel,
                        )
                        .await?;
                        if user.id.to_string() != expected_uid {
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
    }

    #[async_trait]
    impl ForgeAdapter for GitHubAdapter {
        fn forge_kind(&self) -> ForgeKind {
            ForgeKind::GitHub
        }

        fn descriptor(&self) -> forgecue_models::ProviderDescriptor {
            let mut desc = ForgeKind::GitHub.descriptor();
            desc.supports_cli_auth = cfg!(feature = "github-cli");
            desc
        }

        fn capabilities(&self, account: &Account) -> forgecue_models::ForgeCapabilities {
            let mut caps = account.capabilities();
            caps.cli_auth = cfg!(feature = "github-cli");
            caps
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
            insert_auth_header(&mut headers, auth_header.expose_secret())?;

            let resp = self
                .http
                .send(Method::GET, url, headers, None, cancel)
                .await?;
            let status = resp.status();
            let resp_headers = resp.headers().clone();

            if !status.is_success() {
                let reason = read_error_json_or_cancel::<GitHubApiErrorBody>(
                    resp,
                    MAX_ERROR_JSON_BYTES,
                    "GitHub error",
                    cancel,
                )
                .await?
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

            let dto: GitHubUserDto =
                read_json_bounded(resp, MAX_METADATA_JSON_BYTES, "GitHub /user", cancel).await?;

            let platform = PlatformKind::detect(&ForgeKind::GitHub, &host);
            let resolved_cli_identity = match &req.auth {
                ResolvedAuth::GitHubCli { identity } => identity.clone().or_else(|| {
                    if cli::has_host_env_token(&host) {
                        Some(GitHubCliIdentity::Environment)
                    } else {
                        Some(GitHubCliIdentity::Account {
                            login: dto.login.clone(),
                        })
                    }
                }),
                _ => None,
            };

            Ok(AuthenticatedAccountInfo {
                user: AuthenticatedUser {
                    id: dto.id.to_string(),
                    login: dto.login,
                    name: dto.name.filter(|s| !s.trim().is_empty()),
                    avatar_url: dto.avatar_url.as_deref().and_then(parse_safe_web_url),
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
            self.list_notifications_impl(account, auth_val, options, cancel)
                .await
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
            let caps = GitHubGraphQlCapabilities::for_github(
                &account.platform,
                account.version.as_deref(),
            );

            // 1. Collect all GraphQL-eligible notifications (`Issue`, `PullRequest`, `Discussion`)
            let targets: Vec<graphql::GraphQlNodeTarget> = notifications
                .iter()
                .filter_map(graphql::extract_graphql_target)
                .collect();

            let fragments = graphql::fetch_merged_fragments(
                &self.http,
                &gql_url,
                auth_header.expose_secret(),
                caps,
                &targets,
                cancel,
            )
            .await?;

            // 2. Apply GraphQL fragments, REST enrichments (Commit/Release), and local handlers
            for n in &mut notifications {
                if cancel.is_cancelled() {
                    return Err(CoreError::cancelled());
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
                        if let Some(api_url) = n.subject.api_url.clone() {
                            match self
                                .follow_json(account, auth_header.expose_secret(), &api_url, cancel)
                                .await
                            {
                                Ok(commit_json) => {
                                    let comment_json = match &n.subject.latest_comment_api_url {
                                        Some(curl) if curl != &api_url => {
                                            match self
                                                .follow_json(
                                                    account,
                                                    auth_header.expose_secret(),
                                                    curl,
                                                    cancel,
                                                )
                                                .await
                                            {
                                                Ok(v) => Some(v),
                                                Err(err) if err.is_cancelled() => return Err(err),
                                                Err(_) => None,
                                            }
                                        }
                                        _ => None,
                                    };
                                    handlers::apply_commit_rest(
                                        &mut n.subject,
                                        &commit_json,
                                        comment_json.as_ref(),
                                    );
                                }
                                Err(err)
                                    if matches!(
                                        err.kind,
                                        ErrorKind::Cancelled
                                            | ErrorKind::BadCredentials
                                            | ErrorKind::RateLimited
                                    ) =>
                                {
                                    return Err(err);
                                }
                                Err(_) => {}
                            }
                        }
                    }
                    SubjectType::Release => {
                        if let Some(api_url) = n.subject.api_url.clone() {
                            match self
                                .follow_json(account, auth_header.expose_secret(), &api_url, cancel)
                                .await
                            {
                                Ok(rel_json) => {
                                    handlers::apply_release_rest(&mut n.subject, &rel_json);
                                }
                                Err(err)
                                    if matches!(
                                        err.kind,
                                        ErrorKind::Cancelled
                                            | ErrorKind::BadCredentials
                                            | ErrorKind::RateLimited
                                    ) =>
                                {
                                    return Err(err);
                                }
                                Err(_) => {}
                            }
                        }
                    }
                    _ => {
                        handlers::apply_local_enrichment(account, n);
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
            self.mutate_threads(account, auth_val, notification_ids, Method::PATCH, cancel)
                .await
        }

        async fn mark_as_done(
            &self,
            account: &Account,
            auth_val: &ResolvedAuth,
            notification_ids: &[String],
            cancel: &CancellationToken,
        ) -> Vec<ActionOutcome> {
            let method = if account.capabilities().mark_as_done {
                Method::DELETE
            } else {
                // Exact Gitify fallback: fall back to mark_as_read on older GHES (< 3.13)
                Method::PATCH
            };
            self.mutate_threads(account, auth_val, notification_ids, method, cancel)
                .await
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
            let url = append_path_segments(
                &rest_base,
                &["notifications", "threads", notification_id, "subscription"],
            )?;

            let mut headers = HeaderMap::new();
            headers.insert(
                ACCEPT,
                HeaderValue::from_static("application/vnd.github+json"),
            );
            headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));
            insert_auth_header(&mut headers, auth_header.expose_secret())?;
            let body = serde_json::to_vec(&json!({ "ignored": true }))
                .map_err(|e| CoreError::new(ErrorKind::Unknown, format!("serialize body: {e}")))?;

            let resp = self
                .http
                .send(Method::PUT, url, headers, Some(body), cancel)
                .await?;
            if !resp.status().is_success() {
                let status = resp.status();
                let resp_headers = resp.headers().clone();
                let reason = read_error_json_or_cancel::<GitHubApiErrorBody>(
                    resp,
                    MAX_ERROR_JSON_BYTES,
                    "GitHub error",
                    cancel,
                )
                .await?
                .and_then(|b| b.message);
                return Err(classify_http_error(
                    "GitHub",
                    status,
                    &resp_headers,
                    reason.as_deref(),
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
            self.resolve_notification_url_impl(account, auth_val, notification, intent, cancel)
                .await
        }

        fn account_web_urls(&self, account: &Account) -> AccountWebUrls {
            Self::account_web_urls_impl(account)
        }
    }
}

#[cfg(feature = "git-forges")]
pub use adapter_impl::GitHubAdapter;
#[cfg(feature = "git-forges")]
pub use rest::parse_sso_directive;
#[cfg(feature = "git-forges")]
pub use urls::notification_referrer_id;
