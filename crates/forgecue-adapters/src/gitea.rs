//! Gitea / Forgejo / Codeberg Forge Adapter.
//!
//! Improvements over upstream Gitify v8.4.0 (documented in `docs/FEATURE_PARITY.md`):
//! - Populates `subject.html_url`, `latest_comment_html_url`, and `subject.state` directly
//!   from `/api/v1/notifications` when present (avoiding extra click-time GET round-trips)
//! - Probes `/api/v1/version` best-effort to detect Forgejo vs Gitea cleanly
//! - Honors RFC 8288 `Link: rel="next"` and default Gitea `MAX_RESPONSE_ITEMS = 50` page caps
//! - Enforces path-segment validation, bounded JSON decoding, and proper HTTP error classification

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use forgecue_models::{
    Account, AuthenticatedUser, ContainerKind, CoreError, ForgeKind, Notification,
    NotificationReason, PlatformKind, Repository, RepositoryOwner, Subject, SubjectState,
    SubjectType, UserType,
};
use reqwest::Method;
use reqwest::header::{ACCEPT, HeaderMap, HeaderValue};
use secrecy::ExposeSecret;
use serde::Deserialize;
use tokio_util::sync::CancellationToken;
use url::Url;

use crate::http::{
    ForgeHttpClient, MAX_LIST_JSON_BYTES, MAX_METADATA_JSON_BYTES, append_path_segments,
    classify_http_error, ensure_same_origin, extract_trailing_number, insert_auth_header,
    normalize_base_url, normalize_instance_origin, parse_exhausted_rate_limit_reset,
    parse_next_link_header_with_base, parse_rfc3339_or_epoch, parse_safe_web_url,
    read_json_bounded, static_url,
};
use crate::traits::{
    AccountWebUrls, ActionOutcome, AuthVerifyRequest, AuthenticatedAccountInfo, ForgeAdapter,
    ListNotificationsOptions, ListNotificationsOutcome, ResolvedAuth, UrlResolveIntent,
};

/// Matches Gitea/Forgejo default `MAX_RESPONSE_ITEMS = 50` so pagination never truncates at page 1.
const GITEA_PAGE_SIZE: usize = 50;

/// Gitea, Forgejo, and Codeberg adapter (`/api/v1/`).
#[derive(Debug, Clone)]
pub struct GiteaAdapter {
    http: ForgeHttpClient,
    api_base_override: Option<Url>,
}

impl GiteaAdapter {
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
        let origin = parse_gitea_origin(hostname)?;
        Url::parse(&format!("{origin}/api/v1/"))
            .map_err(|e| CoreError::validation(format!("invalid Gitea API URL: {e}")))
    }

    fn build_headers(auth: &ResolvedAuth) -> Result<HeaderMap, CoreError> {
        let token = match auth {
            ResolvedAuth::Token(secret) => secret.expose_secret().trim(),
            _ => {
                return Err(CoreError::validation(
                    "Gitea/Forgejo requires a Personal Access Token",
                ));
            }
        };
        let mut headers = HeaderMap::new();
        headers.insert(ACCEPT, HeaderValue::from_static("application/json"));
        insert_auth_header(&mut headers, &format!("token {token}"))?;
        Ok(headers)
    }
}

/// Parse flexible Gitea/Forgejo hostname or origin (optional `http(s)://`, port, bare host, IPv4, IPv6).
/// Rejects subpaths, query strings, fragments, and embedded credentials.
pub fn parse_gitea_origin(raw: &str) -> Result<String, CoreError> {
    normalize_instance_origin(raw, "Gitea")
}

#[derive(Debug, Deserialize)]
struct GiteaUserDto {
    id: u64,
    login: String,
    full_name: Option<String>,
    avatar_url: Option<String>,
}

#[derive(Debug, Deserialize)]
struct GiteaVersionDto {
    version: Option<String>,
}

#[derive(Debug, Deserialize)]
struct GiteaNotificationDto {
    id: u64,
    unread: bool,
    updated_at: String,
    subject: Option<GiteaSubjectDto>,
    repository: Option<GiteaRepoDto>,
}

#[derive(Debug, Deserialize)]
struct GiteaSubjectDto {
    title: String,
    #[serde(rename = "type")]
    subject_type: String,
    url: Option<String>,
    html_url: Option<String>,
    latest_comment_url: Option<String>,
    latest_comment_html_url: Option<String>,
    state: Option<String>,
}

#[derive(Debug, Deserialize)]
struct GiteaRepoDto {
    name: String,
    full_name: String,
    html_url: String,
    owner: Option<GiteaOwnerDto>,
}

#[derive(Debug, Deserialize)]
struct GiteaOwnerDto {
    login: String,
    avatar_url: Option<String>,
}

#[async_trait]
impl ForgeAdapter for GiteaAdapter {
    fn forge_kind(&self) -> ForgeKind {
        ForgeKind::Gitea
    }

    fn validate_hostname(&self, hostname: &str) -> Result<String, CoreError> {
        parse_gitea_origin(hostname)
    }

    fn validate_token(&self, token: &str) -> Result<(), CoreError> {
        let trimmed = token.trim();
        let valid = trimmed.len() == 40
            && trimmed
                .bytes()
                .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
        if !valid {
            return Err(CoreError::validation(
                "Gitea/Forgejo token must be a 40-character lowercase hexadecimal string",
            ));
        }
        Ok(())
    }

    async fn fetch_authenticated_user(
        &self,
        req: &AuthVerifyRequest,
        cancel: &CancellationToken,
    ) -> Result<AuthenticatedAccountInfo, CoreError> {
        let origin = self.validate_hostname(&req.hostname)?;
        let base = self.api_base_url(&origin)?;
        let headers = Self::build_headers(&req.auth)?;

        let user_url = base
            .join("user")
            .map_err(|e| CoreError::validation(format!("invalid Gitea /user URL: {e}")))?;
        let ver_url = base
            .join("version")
            .map_err(|e| CoreError::validation(format!("invalid Gitea /version URL: {e}")))?;

        let (user_res, ver_res) = tokio::join!(
            self.http
                .send(Method::GET, user_url, headers.clone(), None, cancel),
            self.http.send(Method::GET, ver_url, headers, None, cancel),
        );

        let user_resp = user_res?;
        if !user_resp.status().is_success() {
            return Err(classify_http_error(
                "Gitea",
                user_resp.status(),
                user_resp.headers(),
                None,
            ));
        }
        let user_dto: GiteaUserDto =
            read_json_bounded(user_resp, MAX_METADATA_JSON_BYTES, "Gitea /user", cancel).await?;

        let version = match ver_res {
            Ok(r) if r.status().is_success() => read_json_bounded::<GiteaVersionDto>(
                r,
                MAX_METADATA_JSON_BYTES,
                "Gitea /version",
                cancel,
            )
            .await
            .ok()
            .and_then(|v| v.version),
            _ => None,
        };

        let mut platform = PlatformKind::detect(&ForgeKind::Gitea, &origin);
        if version
            .as_deref()
            .is_some_and(|v| v.to_ascii_lowercase().contains("forgejo"))
        {
            platform = PlatformKind::Forgejo;
        }

        Ok(AuthenticatedAccountInfo {
            user: AuthenticatedUser {
                id: user_dto.id.to_string(),
                login: user_dto.login,
                name: user_dto.full_name.filter(|s| !s.trim().is_empty()),
                avatar_url: user_dto.avatar_url.as_deref().and_then(parse_safe_web_url),
            },
            platform,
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
        let max_pages = if options.fetch_all_pages {
            options.max_pages.clamp(1, 50)
        } else {
            1
        };

        let mut first_url = base
            .join("notifications")
            .map_err(|e| CoreError::validation(format!("invalid Gitea URL: {e}")))?;
        {
            let mut qp = first_url.query_pairs_mut();
            qp.append_pair("limit", &GITEA_PAGE_SIZE.to_string());
            qp.append_pair("status-types", "unread");
            if options.fetch_read {
                qp.append_pair("status-types", "read");
            }
            qp.append_pair("page", "1");
        }

        let mut next_url = Some(first_url);
        let mut page: u32 = 0;
        let mut all = Vec::new();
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
                let mut err = classify_http_error("Gitea", resp.status(), &resp_headers, None);
                if page > 1 {
                    err = err.with_page_error(true);
                }
                return Err(err);
            }

            let batch: Vec<GiteaNotificationDto> =
                match read_json_bounded(resp, MAX_LIST_JSON_BYTES, "Gitea notifications", cancel)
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
            let count = batch.len();
            for dto in batch {
                all.push(transform_gitea_notification(account, dto));
            }

            if options.fetch_all_pages && page < max_pages {
                if let Some(link_next) =
                    parse_next_link_header_with_base(&resp_headers, Some(&base))
                {
                    next_url = Some(link_next);
                } else if count >= GITEA_PAGE_SIZE {
                    let mut fallback = base
                        .join("notifications")
                        .map_err(|e| CoreError::validation(format!("invalid Gitea URL: {e}")))?;
                    {
                        let mut qp = fallback.query_pairs_mut();
                        qp.append_pair("limit", &GITEA_PAGE_SIZE.to_string());
                        qp.append_pair("status-types", "unread");
                        if options.fetch_read {
                            qp.append_pair("status-types", "read");
                        }
                        qp.append_pair("page", &(page + 1).to_string());
                    }
                    next_url = Some(fallback);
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
                let mut url = append_path_segments(&base, &["notifications", "threads", id])?;
                url.query_pairs_mut().append_pair("to-status", "read");
                let resp = self
                    .http
                    .send(Method::PATCH, url, headers.clone(), None, cancel)
                    .await?;
                if !resp.status().is_success() {
                    return Err(classify_http_error(
                        "Gitea",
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
            "Gitea/Forgejo does not support thread unsubscribe",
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
        let base = self.api_base_url(&account.hostname)?;
        let headers = Self::build_headers(auth_val)?;

        let mut targets = Vec::new();
        if let Some(c) = &notification.subject.latest_comment_api_url {
            targets.push(c);
        }
        if let Some(u) = &notification.subject.api_url
            && targets.first().copied() != Some(u)
        {
            targets.push(u);
        }

        for (idx, target) in targets.iter().enumerate() {
            ensure_same_origin(&base, target, base.scheme() == "https")?;
            let resp = self
                .http
                .send(
                    Method::GET,
                    (*target).clone(),
                    headers.clone(),
                    None,
                    cancel,
                )
                .await;
            match resp {
                Ok(r) if r.status().is_success() => {
                    match read_json_bounded::<serde_json::Value>(
                        r,
                        MAX_METADATA_JSON_BYTES,
                        "Gitea resource",
                        cancel,
                    )
                    .await
                    {
                        Ok(val) => {
                            if let Some(u) = val
                                .get("html_url")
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
                Ok(r) if matches!(r.status().as_u16(), 404 | 410) && idx + 1 < targets.len() => {
                    // Deleted comment fallthrough for BOTH Open and Copy
                }
                Ok(r) if intent == UrlResolveIntent::Copy => {
                    return Err(classify_http_error("Gitea", r.status(), r.headers(), None));
                }
                Err(e) if e.is_cancelled() || intent == UrlResolveIntent::Copy => return Err(e),
                _ => break,
            }
        }

        Ok(notification.default_web_url())
    }

    fn account_web_urls(&self, account: &Account) -> AccountWebUrls {
        let origin = Url::parse(&account.origin_url())
            .unwrap_or_else(|_| static_url("https://codeberg.org"));
        let mk =
            |segs: &[&str]| append_path_segments(&origin, segs).unwrap_or_else(|_| origin.clone());
        let apps = mk(&["user", "settings", "applications"]);
        AccountWebUrls {
            profile: Some(mk(&[account.user.login.as_str()])),
            settings: Some(apps.clone()),
            issues: Some(mk(&["issues"])),
            pull_requests: Some(mk(&["pulls"])),
            notifications: Some(mk(&["notifications"])),
            pat_settings: Some(apps),
        }
    }
}

fn transform_gitea_notification(account: &Account, dto: GiteaNotificationDto) -> Notification {
    let origin = account.origin_url();
    let fallback_origin =
        Url::parse(&origin).unwrap_or_else(|_| static_url("https://codeberg.org"));

    let repository = match dto.repository {
        Some(repo) => Repository {
            name: repo.name,
            full_name: repo.full_name,
            html_url: parse_safe_web_url(&repo.html_url).unwrap_or_else(|| fallback_origin.clone()),
            owner: RepositoryOwner {
                login: repo
                    .owner
                    .as_ref()
                    .map_or_else(|| "unknown".to_string(), |o| o.login.clone()),
                avatar_url: repo
                    .owner
                    .and_then(|o| o.avatar_url)
                    .as_deref()
                    .and_then(parse_safe_web_url),
                user_type: UserType::User,
            },
            kind: ContainerKind::Repository,
        },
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

    let mut subject = match dto.subject {
        Some(sub) => {
            let stype = match sub.subject_type.as_str() {
                "Issue" => SubjectType::Issue,
                "Pull" => SubjectType::PullRequest,
                "Commit" => SubjectType::Commit,
                "Release" => SubjectType::Release,
                _ => SubjectType::Other,
            };
            let mut s = Subject::base(
                sub.title,
                stype,
                sub.url.as_deref().and_then(parse_safe_web_url),
                sub.latest_comment_url
                    .as_deref()
                    .and_then(parse_safe_web_url),
            );
            // Use html_url & state directly from Gitea API when provided!
            s.html_url = sub
                .latest_comment_html_url
                .as_deref()
                .filter(|u| !u.is_empty())
                .or(sub.html_url.as_deref().filter(|u| !u.is_empty()))
                .and_then(parse_safe_web_url);
            s.state = sub.state.as_deref().and_then(SubjectState::from_forge_str);
            s.enriched = s.html_url.is_some() || s.state.is_some();
            s
        }
        None => Subject::base("", SubjectType::Other, None, None),
    };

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
        id: dto.id.to_string(),
        account_id: account.id.clone(),
        forge: ForgeKind::Gitea,
        unread: dto.unread,
        updated_at: parse_rfc3339_or_epoch(&dto.updated_at),
        reason: NotificationReason::Subscribed,
        subject,
        repository,
        order: 0,
        forge_metadata: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gitea_origin_parser_handles_http_ports_ipv4_ipv6_and_rejects_subpaths() {
        assert_eq!(
            parse_gitea_origin("codeberg.org").expect("ok"),
            "https://codeberg.org"
        );
        assert_eq!(
            parse_gitea_origin("http://git.internal:3000/").expect("ok"),
            "http://git.internal:3000"
        );
        assert_eq!(
            parse_gitea_origin("http://[::1]:3000").expect("ok"),
            "http://[::1]:3000"
        );
        assert!(parse_gitea_origin("https://example.com/gitea").is_err());
        assert!(parse_gitea_origin("https://user:pass@example.com").is_err());
    }

    #[tokio::test]
    async fn resolve_notification_url_open_propagates_cancellation() {
        use std::time::Duration;

        use forgecue_models::{AccountId, AuthMethod};
        use secrecy::SecretString;
        use wiremock::matchers::{method, path};
        use wiremock::{Mock, MockServer, ResponseTemplate};

        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/api/v1/repos/org/repo/issues/7"))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_delay(Duration::from_secs(5))
                    .set_body_json(serde_json::json!({
                        "html_url": "https://codeberg.org/org/repo/issues/7"
                    })),
            )
            .mount(&server)
            .await;

        let base = Url::parse(&format!("{}/api/v1/", server.uri())).expect("base");
        let http = ForgeHttpClient::new(crate::http::RetryPolicy::default()).expect("http");
        let adapter = GiteaAdapter::with_base_url_override(http, base.clone());
        let account = Account {
            id: AccountId::from_raw("gitea:test:1:pat"),
            forge: ForgeKind::Gitea,
            method: AuthMethod::PersonalAccessToken,
            platform: PlatformKind::Gitea,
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
        let auth = ResolvedAuth::Token(SecretString::from("a".repeat(40)));
        let api_url = base.join("repos/org/repo/issues/7").expect("api url");
        let notif = Notification {
            id: "77".to_string(),
            account_id: account.id.clone(),
            forge: ForgeKind::Gitea,
            unread: true,
            updated_at: Utc::now(),
            reason: NotificationReason::Subscribed,
            subject: Subject::base("Slow Gitea issue", SubjectType::Issue, Some(api_url), None),
            repository: Repository {
                name: "repo".to_string(),
                full_name: "org/repo".to_string(),
                html_url: Url::parse("https://codeberg.org/org/repo").expect("url"),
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

        let err2 = adapter
            .resolve_notification_url(&account, &auth, &notif, UrlResolveIntent::Open, &cancel)
            .await
            .expect_err("pre-cancelled token must return Cancelled");
        assert!(err2.is_cancelled());
    }
}
