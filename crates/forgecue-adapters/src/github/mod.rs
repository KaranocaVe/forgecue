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
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};

    use async_trait::async_trait;
    use forgecue_models::{
        Account, AuthenticatedUser, CoreError, ErrorKind, ForgeKind, GitHubCliIdentity,
        GitHubGraphQlCapabilities, Notification, PlatformKind, SubjectType,
    };
    use reqwest::Method;
    use reqwest::header::{ACCEPT, CACHE_CONTROL, CONTENT_TYPE, HeaderMap, HeaderValue};
    use secrecy::{ExposeSecret, SecretString};
    use serde_json::{Value, json};
    use tokio::sync::Semaphore;
    use tokio::task::JoinSet;
    use tokio_util::sync::CancellationToken;
    use url::Url;

    use super::rest::{GitHubApiErrorBody, GitHubUserDto};
    use super::{auth, cli, graphql, handlers};
    use crate::http::{
        ForgeHttpClient, MAX_ERROR_JSON_BYTES, MAX_METADATA_JSON_BYTES, append_path_segments,
        classify_http_error, insert_auth_header, normalize_base_url, parse_safe_web_url,
        read_error_json_or_cancel, read_json_bounded,
    };
    use crate::ops::DEFAULT_ACTION_CONCURRENCY;
    use crate::traits::{
        AccountWebUrls, ActionOutcome, AuthVerifyRequest, AuthenticatedAccountInfo, ForgeAdapter,
        ListNotificationsOptions, ListNotificationsOutcome, ResolvedAuth, UrlResolveIntent,
    };

    const GH_CLI_TOKEN_CACHE_TTL: Duration = Duration::from_secs(45);

    #[derive(Debug, Clone, PartialEq, Eq, Hash)]
    pub(super) struct GhCliCacheKey {
        hostname: String,
        identity: Option<GitHubCliIdentity>,
        expected_user_id: Option<String>,
    }

    impl GhCliCacheKey {
        pub(super) fn new(
            hostname: &str,
            identity: Option<&GitHubCliIdentity>,
            expected_user_id: Option<&str>,
        ) -> Self {
            Self {
                hostname: hostname.trim().to_ascii_lowercase(),
                identity: identity.cloned(),
                expected_user_id: expected_user_id.map(ToString::to_string),
            }
        }
    }

    pub(super) struct CachedGhCliToken {
        /// Stored in a zeroize-on-drop `SecretString` (`SecretToken`).
        auth_header: SecretString,
        expires_at: Instant,
    }

    #[cfg(test)]
    type GhCliTokenResolverFn = Arc<
        dyn Fn(&str, Option<&GitHubCliIdentity>) -> Result<SecretString, CoreError> + Send + Sync,
    >;

    /// GitHub adapter supporting GitHub.com, Data Residency (`*.ghe.com`), and GHES.
    #[derive(Clone)]
    pub struct GitHubAdapter {
        pub(super) http: ForgeHttpClient,
        /// Optional API base URL override for local `wiremock` integration tests.
        pub(super) api_base_override: Option<Url>,
        /// Short-TTL verified-token cache for `ResolvedAuth::GitHubCli` preventing redundant
        /// `gh auth token` subprocess spawns and `GET /user` verification calls.
        pub(super) gh_cli_cache: Arc<Mutex<HashMap<GhCliCacheKey, CachedGhCliToken>>>,
        pub(super) gh_cli_cache_ttl: Duration,
        #[cfg(test)]
        pub(super) gh_cli_token_resolver: Option<GhCliTokenResolverFn>,
    }

    impl std::fmt::Debug for GitHubAdapter {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            let cached_entries = self
                .gh_cli_cache
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .len();
            let mut dbg = f.debug_struct("GitHubAdapter");
            dbg.field("http", &self.http)
                .field("api_base_override", &self.api_base_override)
                .field("gh_cli_cache_entries", &cached_entries)
                .field("gh_cli_cache_ttl", &self.gh_cli_cache_ttl);
            #[cfg(test)]
            dbg.field(
                "has_test_gh_cli_token_resolver",
                &self.gh_cli_token_resolver.is_some(),
            );
            dbg.finish()
        }
    }

    pub(super) fn should_invalidate_gh_cli_cache(err: &CoreError) -> bool {
        err.kind == ErrorKind::BadCredentials
            || (err.http_status == Some(403) && err.kind != ErrorKind::RateLimited)
    }

    impl GitHubAdapter {
        pub fn new(http: ForgeHttpClient) -> Self {
            Self {
                http,
                api_base_override: None,
                gh_cli_cache: Arc::new(Mutex::new(HashMap::new())),
                gh_cli_cache_ttl: GH_CLI_TOKEN_CACHE_TTL,
                #[cfg(test)]
                gh_cli_token_resolver: None,
            }
        }

        /// Construct an adapter pointing REST + GraphQL calls at `base_url` (for tests).
        pub fn with_base_url_override(http: ForgeHttpClient, base_url: Url) -> Self {
            Self {
                http,
                api_base_override: Some(normalize_base_url(base_url)),
                gh_cli_cache: Arc::new(Mutex::new(HashMap::new())),
                gh_cli_cache_ttl: GH_CLI_TOKEN_CACHE_TTL,
                #[cfg(test)]
                gh_cli_token_resolver: None,
            }
        }

        pub(super) fn gh_cli_cache_key(
            hostname: &str,
            expected_user_id: Option<&str>,
            auth_val: &ResolvedAuth,
        ) -> Option<GhCliCacheKey> {
            match auth_val.inner_auth() {
                ResolvedAuth::GitHubCli { identity } => Some(GhCliCacheKey::new(
                    hostname,
                    identity.as_ref(),
                    expected_user_id,
                )),
                _ => None,
            }
        }

        fn get_cached_gh_cli_header(
            &self,
            key: &GhCliCacheKey,
            now: Instant,
        ) -> Option<SecretString> {
            let mut cache = self
                .gh_cli_cache
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            cache.retain(|_, entry| entry.expires_at > now);
            cache.get(key).map(|entry| entry.auth_header.clone())
        }

        fn store_cached_gh_cli_header(
            &self,
            key: GhCliCacheKey,
            auth_header: SecretString,
            now: Instant,
        ) {
            let mut cache = self
                .gh_cli_cache
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            cache.retain(|_, entry| entry.expires_at > now);
            if let Some(expires_at) = now.checked_add(self.gh_cli_cache_ttl) {
                cache.insert(
                    key,
                    CachedGhCliToken {
                        auth_header,
                        expires_at,
                    },
                );
            }
        }

        pub(super) fn invalidate_gh_cli_cache(&self, key: &GhCliCacheKey) {
            let mut cache = self
                .gh_cli_cache
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            cache.remove(key);
        }

        pub(super) fn invalidate_gh_cli_cache_for_auth(
            &self,
            hostname: &str,
            expected_user_id: Option<&str>,
            auth_val: &ResolvedAuth,
            err: &CoreError,
        ) {
            if should_invalidate_gh_cli_cache(err)
                && let Some(key) = Self::gh_cli_cache_key(hostname, expected_user_id, auth_val)
            {
                self.invalidate_gh_cli_cache(&key);
            }
        }

        pub(super) fn invalidate_gh_cli_cache_if_auth_error(
            &self,
            key: Option<&GhCliCacheKey>,
            err: &CoreError,
        ) {
            if should_invalidate_gh_cli_cache(err)
                && let Some(k) = key
            {
                self.invalidate_gh_cli_cache(k);
            }
        }

        async fn fetch_raw_gh_cli_token(
            &self,
            hostname: &str,
            identity: Option<&GitHubCliIdentity>,
            cancel: &CancellationToken,
        ) -> Result<SecretString, CoreError> {
            #[cfg(test)]
            if let Some(resolver) = &self.gh_cli_token_resolver {
                if cancel.is_cancelled() {
                    return Err(CoreError::cancelled());
                }
                return resolver(hostname, identity);
            }
            cli::resolve_gh_cli_token(hostname, identity, cancel).await
        }

        pub(super) async fn resolve_auth_header(
            &self,
            hostname: &str,
            expected_user_id: Option<&str>,
            auth_val: &ResolvedAuth,
            cancel: &CancellationToken,
        ) -> Result<SecretString, CoreError> {
            match auth_val.inner_auth() {
                ResolvedAuth::Token(secret) => Ok(SecretString::from(format!(
                    "token {}",
                    secret.expose_secret().trim()
                ))),
                ResolvedAuth::GitHubCli { identity } => {
                    let cache_key =
                        GhCliCacheKey::new(hostname, identity.as_ref(), expected_user_id);
                    if let Some(cached) = self.get_cached_gh_cli_header(&cache_key, Instant::now())
                    {
                        return Ok(cached);
                    }

                    let secret = self
                        .fetch_raw_gh_cli_token(hostname, identity.as_ref(), cancel)
                        .await?;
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
                    self.store_cached_gh_cli_header(cache_key, header.clone(), Instant::now());
                    Ok(header)
                }
                _ => Err(CoreError::validation(
                    "GitHub requires PAT, OAuth, or GitHub CLI authentication",
                )),
            }
        }

        async fn apply_rest_enrichments_bounded(
            &self,
            account: &Account,
            auth_header: &SecretString,
            cache_key: Option<GhCliCacheKey>,
            notifications: &mut [Notification],
            jobs: Vec<(usize, SubjectType, Url, Option<Url>)>,
            cancel: &CancellationToken,
        ) -> Result<(), CoreError> {
            let semaphore = Arc::new(Semaphore::new(DEFAULT_ACTION_CONCURRENCY));
            let rest_cancel = cancel.child_token();
            let mut join_set: JoinSet<(usize, Result<RestEnrichmentResult, CoreError>)> =
                JoinSet::new();
            let mut fatal_error: Option<CoreError> = None;

            for (idx, subject_type, api_url, comment_url) in jobs {
                while let Some(joined) = join_set.try_join_next() {
                    if let Err(err) = apply_rest_task_result(notifications, joined) {
                        fatal_error = Some(err);
                        rest_cancel.cancel();
                        break;
                    }
                }
                if fatal_error.is_some() || rest_cancel.is_cancelled() {
                    break;
                }
                let permit = tokio::select! {
                    () = rest_cancel.cancelled() => break,
                    acquired = Arc::clone(&semaphore).acquire_owned() => match acquired {
                        Ok(p) => p,
                        Err(_) => break,
                    },
                };

                let adapter = self.clone();
                let account_cloned = account.clone();
                let auth_cloned = auth_header.clone();
                let task_cache_key = cache_key.clone();
                let task_cancel = rest_cancel.clone();
                join_set.spawn(async move {
                    let _permit = permit;
                    let res = fetch_rest_enrichment(
                        &adapter,
                        &account_cloned,
                        auth_cloned.expose_secret(),
                        task_cache_key.as_ref(),
                        subject_type,
                        &api_url,
                        comment_url.as_ref(),
                        &task_cancel,
                    )
                    .await;
                    (idx, res)
                });
            }

            while let Some(joined) = join_set.join_next().await {
                if let Err(err) = apply_rest_task_result(notifications, joined)
                    && fatal_error.is_none()
                {
                    fatal_error = Some(err);
                    rest_cancel.cancel();
                }
            }

            if let Some(err) = fatal_error {
                return Err(err);
            }
            if cancel.is_cancelled() {
                return Err(CoreError::cancelled());
            }
            Ok(())
        }
    }

    enum RestEnrichmentResult {
        Commit(Value, Option<Value>),
        Release(Value),
        Skipped,
    }

    #[allow(clippy::too_many_arguments)]
    async fn fetch_rest_enrichment(
        adapter: &GitHubAdapter,
        account: &Account,
        auth_header: &str,
        cache_key: Option<&GhCliCacheKey>,
        subject_type: SubjectType,
        api_url: &Url,
        comment_url: Option<&Url>,
        cancel: &CancellationToken,
    ) -> Result<RestEnrichmentResult, CoreError> {
        let is_fatal = |err: &CoreError| {
            matches!(
                err.kind,
                ErrorKind::Cancelled | ErrorKind::BadCredentials | ErrorKind::RateLimited
            )
        };
        match subject_type {
            SubjectType::Commit => match adapter
                .follow_json(account, auth_header, cache_key, api_url, cancel)
                .await
            {
                Ok(commit_json) => {
                    let comment_json = match comment_url {
                        Some(curl) if curl != api_url => {
                            match adapter
                                .follow_json(account, auth_header, cache_key, curl, cancel)
                                .await
                            {
                                Ok(v) => Some(v),
                                Err(err) if err.is_cancelled() => return Err(err),
                                Err(_) => None,
                            }
                        }
                        _ => None,
                    };
                    Ok(RestEnrichmentResult::Commit(commit_json, comment_json))
                }
                Err(err) if is_fatal(&err) => Err(err),
                Err(_) => Ok(RestEnrichmentResult::Skipped),
            },
            SubjectType::Release => {
                match adapter
                    .follow_json(account, auth_header, cache_key, api_url, cancel)
                    .await
                {
                    Ok(rel_json) => Ok(RestEnrichmentResult::Release(rel_json)),
                    Err(err) if is_fatal(&err) => Err(err),
                    Err(_) => Ok(RestEnrichmentResult::Skipped),
                }
            }
            _ => Ok(RestEnrichmentResult::Skipped),
        }
    }

    fn apply_rest_task_result(
        notifications: &mut [Notification],
        joined: Result<(usize, Result<RestEnrichmentResult, CoreError>), tokio::task::JoinError>,
    ) -> Result<(), CoreError> {
        let Ok((idx, outcome)) = joined else {
            return Ok(());
        };
        match outcome? {
            RestEnrichmentResult::Commit(commit_json, comment_json) => {
                handlers::apply_commit_rest(
                    &mut notifications[idx].subject,
                    &commit_json,
                    comment_json.as_ref(),
                );
            }
            RestEnrichmentResult::Release(rel_json) => {
                handlers::apply_release_rest(&mut notifications[idx].subject, &rel_json);
            }
            RestEnrichmentResult::Skipped => {}
        }
        Ok(())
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

            // Explicit enrollment/re-verification always resolves live CLI credentials.
            if let Some(key) = Self::gh_cli_cache_key(&host, None, &req.auth) {
                self.invalidate_gh_cli_cache(&key);
            }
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
                let err = classify_http_error("GitHub", status, &resp_headers, reason.as_deref());
                self.invalidate_gh_cli_cache_for_auth(&host, None, &req.auth, &err);
                return Err(err);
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

            let cache_key =
                Self::gh_cli_cache_key(&account.hostname, Some(&account.user.id), auth_val);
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
            .await
            .inspect_err(|err| {
                self.invalidate_gh_cli_cache_if_auth_error(cache_key.as_ref(), err);
            })?;

            // 2. Apply GraphQL fragments and local handlers synchronously; collect REST jobs
            let mut rest_jobs: Vec<(usize, SubjectType, Url, Option<Url>)> = Vec::new();
            for (idx, n) in notifications.iter_mut().enumerate() {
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
                    SubjectType::Commit | SubjectType::Release => {
                        if let Some(api_url) = n.subject.api_url.clone() {
                            rest_jobs.push((
                                idx,
                                n.subject.subject_type,
                                api_url,
                                n.subject.latest_comment_api_url.clone(),
                            ));
                        }
                    }
                    _ => {
                        handlers::apply_local_enrichment(account, n);
                    }
                }
            }

            // 3. Execute REST enrichments (Commit/Release) with bounded concurrency preserving order
            if !rest_jobs.is_empty() {
                self.apply_rest_enrichments_bounded(
                    account,
                    &auth_header,
                    cache_key,
                    &mut notifications,
                    rest_jobs,
                    cancel,
                )
                .await?;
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
                let err = classify_http_error("GitHub", status, &resp_headers, reason.as_deref());
                self.invalidate_gh_cli_cache_for_auth(
                    &account.hostname,
                    Some(&account.user.id),
                    auth_val,
                    &err,
                );
                return Err(err);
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

    #[cfg(test)]
    mod tests {
        #![allow(clippy::expect_used)]
        use std::sync::atomic::{AtomicUsize, Ordering};

        use chrono::Utc;
        use forgecue_models::{AccountId, AuthMethod};
        use wiremock::matchers::{header, method, path};
        use wiremock::{Mock, MockServer, ResponseTemplate};

        use super::*;
        use crate::http::RetryPolicy;

        fn test_http() -> ForgeHttpClient {
            ForgeHttpClient::new(RetryPolicy {
                max_retries: 0,
                base_delay: Duration::from_millis(1),
                max_delay: Duration::from_millis(5),
            })
            .expect("http client")
        }

        fn sample_gh_cli_account(identity: GitHubCliIdentity) -> Account {
            Account {
                id: AccountId::generate(
                    &ForgeKind::GitHub,
                    "github.com",
                    "42",
                    AuthMethod::GitHubCli,
                ),
                forge: ForgeKind::GitHub,
                method: AuthMethod::GitHubCli,
                platform: PlatformKind::GitHubCloud,
                hostname: "github.com".to_string(),
                version: Some("latest".to_string()),
                client_id: None,
                username: None,
                cli_identity: Some(identity),
                user: AuthenticatedUser {
                    id: "42".to_string(),
                    login: "octocat".to_string(),
                    name: Some("Octocat".to_string()),
                    avatar_url: None,
                },
                scopes: vec!["notifications".to_string()],
                credential_generation: 1,
                position: 0,
                created_at: Utc::now(),
                last_refreshed_at: None,
                delivery_policy: None,
            }
        }

        fn default_opts() -> ListNotificationsOptions {
            ListNotificationsOptions {
                fetch_all_pages: false,
                fetch_read: false,
                participating: false,
                max_pages: 1,
                if_none_match: None,
                if_modified_since: None,
            }
        }

        #[tokio::test]
        async fn gh_cli_token_cache_reuses_verified_token_without_second_user_request() {
            let server = MockServer::start().await;
            let base = Url::parse(&format!("{}/", server.uri())).expect("base url");
            let cli_calls = Arc::new(AtomicUsize::new(0));
            let cli_calls_ref = Arc::clone(&cli_calls);

            let mut adapter = GitHubAdapter::with_base_url_override(test_http(), base);
            adapter.gh_cli_token_resolver = Some(Arc::new(move |_host, _id| {
                cli_calls_ref.fetch_add(1, Ordering::SeqCst);
                Ok(SecretString::from("gho_cached_secret_v1"))
            }));

            // `/user` MUST be called ONLY ONCE across back-to-back calls
            Mock::given(method("GET"))
                .and(path("/user"))
                .and(header("authorization", "token gho_cached_secret_v1"))
                .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                    "id": 42,
                    "login": "octocat"
                })))
                .expect(1)
                .mount(&server)
                .await;

            Mock::given(method("GET"))
                .and(path("/notifications"))
                .and(header("authorization", "token gho_cached_secret_v1"))
                .respond_with(ResponseTemplate::new(200).set_body_json(json!([])))
                .expect(1)
                .mount(&server)
                .await;

            Mock::given(method("PATCH"))
                .and(path("/notifications/threads/999"))
                .and(header("authorization", "token gho_cached_secret_v1"))
                .respond_with(ResponseTemplate::new(205))
                .expect(1)
                .mount(&server)
                .await;

            let identity = GitHubCliIdentity::Account {
                login: "octocat".to_string(),
            };
            let account = sample_gh_cli_account(identity.clone());
            let auth = ResolvedAuth::GitHubCli {
                identity: Some(identity),
            };
            let cancel = CancellationToken::new();

            // Call 1: list_notifications resolves CLI token + verifies GET /user + caches it
            let list_res = adapter
                .list_notifications(&account, &auth, &default_opts(), &cancel)
                .await
                .expect("list_notifications");
            assert!(matches!(list_res, ListNotificationsOutcome::Fetched { .. }));
            assert_eq!(cli_calls.load(Ordering::SeqCst), 1);

            // Call 2: mark_as_read reuses cached token WITHOUT spawning CLI or hitting GET /user
            let mark_res = adapter
                .mark_as_read(&account, &auth, &["999".to_string()], &cancel)
                .await;
            assert_eq!(mark_res.len(), 1);
            assert!(mark_res[0].result.is_ok());
            assert_eq!(cli_calls.load(Ordering::SeqCst), 1);

            // Debug formatting must never expose the cached secret token
            let dbg = format!("{adapter:?}");
            assert!(!dbg.contains("gho_cached_secret_v1"));
            assert!(dbg.contains("gh_cli_cache_entries: 1"));
        }

        #[tokio::test]
        async fn gh_cli_token_cache_invalidation_on_401_and_explicit_forces_fresh_resolution() {
            let server = MockServer::start().await;
            let base = Url::parse(&format!("{}/", server.uri())).expect("base url");
            let cli_calls = Arc::new(AtomicUsize::new(0));
            let cli_calls_ref = Arc::clone(&cli_calls);

            let mut adapter = GitHubAdapter::with_base_url_override(test_http(), base);
            adapter.gh_cli_token_resolver = Some(Arc::new(move |_host, _id| {
                let n = cli_calls_ref.fetch_add(1, Ordering::SeqCst) + 1;
                Ok(SecretString::from(format!("gho_rotated_v{n}")))
            }));

            // First token verifies cleanly, succeeds once on /notifications, then fails with 401
            Mock::given(method("GET"))
                .and(path("/user"))
                .and(header("authorization", "token gho_rotated_v1"))
                .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                    "id": 42,
                    "login": "octocat"
                })))
                .expect(1)
                .mount(&server)
                .await;

            Mock::given(method("GET"))
                .and(path("/notifications"))
                .and(header("authorization", "token gho_rotated_v1"))
                .respond_with(ResponseTemplate::new(200).set_body_json(json!([])))
                .up_to_n_times(1)
                .mount(&server)
                .await;

            Mock::given(method("GET"))
                .and(path("/notifications"))
                .and(header("authorization", "token gho_rotated_v1"))
                .respond_with(
                    ResponseTemplate::new(401)
                        .set_body_json(json!({ "message": "Bad credentials" })),
                )
                .expect(1)
                .mount(&server)
                .await;

            // Second token after invalidation verifies cleanly and succeeds
            Mock::given(method("GET"))
                .and(path("/user"))
                .and(header("authorization", "token gho_rotated_v2"))
                .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                    "id": 42,
                    "login": "octocat"
                })))
                .expect(1)
                .mount(&server)
                .await;

            Mock::given(method("GET"))
                .and(path("/notifications"))
                .and(header("authorization", "token gho_rotated_v2"))
                .respond_with(ResponseTemplate::new(200).set_body_json(json!([])))
                .expect(1)
                .mount(&server)
                .await;

            // Third token for explicit invalidation check
            Mock::given(method("GET"))
                .and(path("/user"))
                .and(header("authorization", "token gho_rotated_v3"))
                .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                    "id": 42,
                    "login": "octocat"
                })))
                .expect(1)
                .mount(&server)
                .await;

            let identity = GitHubCliIdentity::Account {
                login: "octocat".to_string(),
            };
            let account = sample_gh_cli_account(identity.clone());
            let auth = ResolvedAuth::GitHubCli {
                identity: Some(identity.clone()),
            };
            let cancel = CancellationToken::new();

            // 1. Populates cache with v1
            adapter
                .list_notifications(&account, &auth, &default_opts(), &cancel)
                .await
                .expect("initial sync succeeds");
            assert_eq!(cli_calls.load(Ordering::SeqCst), 1);

            // 2. Reuses cached v1, gets 401 BadCredentials, immediately invalidates cache entry
            let err = adapter
                .list_notifications(&account, &auth, &default_opts(), &cancel)
                .await
                .expect_err("revoked cached token must return 401");
            assert_eq!(err.kind, ErrorKind::BadCredentials);
            assert_eq!(cli_calls.load(Ordering::SeqCst), 1);
            assert_eq!(
                adapter
                    .gh_cli_cache
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .len(),
                0
            );

            // 3. Next call re-resolves fresh v2 via CLI + GET /user and succeeds
            adapter
                .list_notifications(&account, &auth, &default_opts(), &cancel)
                .await
                .expect("fresh token succeeds after invalidation");
            assert_eq!(cli_calls.load(Ordering::SeqCst), 2);

            // 4. Explicit cache invalidation also forces fresh resolution (v3)
            let key = GhCliCacheKey::new("github.com", Some(&identity), Some("42"));
            adapter.invalidate_gh_cli_cache(&key);
            let h3 = adapter
                .resolve_auth_header("github.com", Some("42"), &auth, &cancel)
                .await
                .expect("fresh resolve after explicit invalidation");
            assert_eq!(h3.expose_secret(), "token gho_rotated_v3");
            assert_eq!(cli_calls.load(Ordering::SeqCst), 3);
        }

        #[tokio::test]
        async fn gh_cli_token_cache_evicts_expired_entries() {
            let server = MockServer::start().await;
            let base = Url::parse(&format!("{}/", server.uri())).expect("base url");
            let cli_calls = Arc::new(AtomicUsize::new(0));
            let cli_calls_ref = Arc::clone(&cli_calls);

            let mut adapter = GitHubAdapter::with_base_url_override(test_http(), base);
            adapter.gh_cli_cache_ttl = Duration::from_millis(30);
            adapter.gh_cli_token_resolver = Some(Arc::new(move |_host, _id| {
                let n = cli_calls_ref.fetch_add(1, Ordering::SeqCst) + 1;
                Ok(SecretString::from(format!("gho_ttl_v{n}")))
            }));

            Mock::given(method("GET"))
                .and(path("/user"))
                .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                    "id": 42,
                    "login": "octocat"
                })))
                .expect(2)
                .mount(&server)
                .await;

            let auth = ResolvedAuth::GitHubCli {
                identity: Some(GitHubCliIdentity::Environment),
            };
            let cancel = CancellationToken::new();

            // 1. Initial resolution populates cache
            let first = adapter
                .resolve_auth_header("github.com", Some("42"), &auth, &cancel)
                .await
                .expect("first resolve");
            assert_eq!(first.expose_secret(), "token gho_ttl_v1");
            assert_eq!(cli_calls.load(Ordering::SeqCst), 1);

            // 2. Immediate follow-up reuses cached entry
            let second = adapter
                .resolve_auth_header("GITHUB.COM", Some("42"), &auth, &cancel)
                .await
                .expect("cached resolve");
            assert_eq!(second.expose_secret(), "token gho_ttl_v1");
            assert_eq!(cli_calls.load(Ordering::SeqCst), 1);

            // 3. Wait past TTL -> expired entry is evicted on lookup and fresh token is resolved
            tokio::time::sleep(Duration::from_millis(50)).await;
            let key = GhCliCacheKey::new(
                "github.com",
                Some(&GitHubCliIdentity::Environment),
                Some("42"),
            );
            assert!(
                adapter
                    .get_cached_gh_cli_header(&key, Instant::now())
                    .is_none()
            );
            assert_eq!(
                adapter
                    .gh_cli_cache
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .len(),
                0
            );

            let third = adapter
                .resolve_auth_header("github.com", Some("42"), &auth, &cancel)
                .await
                .expect("fresh resolve after TTL");
            assert_eq!(third.expose_secret(), "token gho_ttl_v2");
            assert_eq!(cli_calls.load(Ordering::SeqCst), 2);
        }
    }
}

#[cfg(feature = "git-forges")]
pub use adapter_impl::GitHubAdapter;
#[cfg(feature = "git-forges")]
pub use rest::parse_sso_directive;
#[cfg(feature = "git-forges")]
pub use urls::notification_referrer_id;
