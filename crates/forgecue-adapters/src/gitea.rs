//! Gitea / Forgejo / Codeberg Forge Adapter.
//!
//! Improvements over upstream Gitify v8.4.0 (documented in `docs/FEATURE_PARITY.md`):
//! - Populates `subject.html_url`, `latest_comment_html_url`, and `subject.state` directly
//!   from `/api/v1/notifications` when present (avoiding extra click-time GET round-trips)
//! - Probes `/api/v1/version` best-effort to detect Forgejo vs Gitea cleanly
//! - Enforces bounded `max_pages` safety cap (preventing unbounded pagination)
//! - Proper HTTP 401/403/429/5xx error classification

use std::fmt::Write as _;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use forgecue_models::{
    Account, AuthenticatedUser, CoreError, ErrorKind, ForgeKind, Notification, NotificationReason,
    PlatformKind, Repository, RepositoryOwner, Subject, SubjectState, SubjectType, UserType,
};
use reqwest::Method;
use reqwest::header::{ACCEPT, HeaderMap, HeaderValue};
use secrecy::ExposeSecret;
use serde::Deserialize;
use tokio_util::sync::CancellationToken;
use url::Url;

use crate::http::{ForgeHttpClient, classify_http_error, ensure_same_origin, insert_auth_header};
use crate::traits::{
    AccountWebUrls, ActionOutcome, AuthVerifyRequest, AuthenticatedAccountInfo, ForgeAdapter,
    ListNotificationsOptions, ListNotificationsOutcome, ResolvedAuth, UrlResolveIntent,
};

const GITEA_PAGE_SIZE: usize = 100;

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
            api_base_override: Some(base_url),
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
            ResolvedAuth::Token(secret) => secret.expose_secret(),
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
    let trimmed = raw.trim().trim_end_matches('/');
    if trimmed.is_empty() || trimmed.chars().any(char::is_whitespace) {
        return Err(CoreError::validation("Gitea hostname must not be empty"));
    }
    let with_scheme = if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        trimmed.to_string()
    } else {
        format!("https://{trimmed}")
    };
    let parsed = Url::parse(&with_scheme)
        .map_err(|e| CoreError::validation(format!("invalid Gitea origin: {e}")))?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err(CoreError::validation("Gitea origin must use http or https"));
    }
    let host = parsed
        .host_str()
        .filter(|h| !h.is_empty())
        .ok_or_else(|| CoreError::validation("Gitea origin missing host"))?;
    if parsed.port() == Some(0) {
        return Err(CoreError::validation("Gitea port must not be 0"));
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err(CoreError::validation(
            "Gitea origin must not include userinfo credentials",
        ));
    }
    if (parsed.path() != "/" && !parsed.path().is_empty())
        || parsed.query().is_some()
        || parsed.fragment().is_some()
    {
        return Err(CoreError::validation(
            "Gitea origin must not include subpath, query, or fragment",
        ));
    }
    let mut origin = format!("{}://{}", parsed.scheme(), host.to_ascii_lowercase());
    if let Some(port) = parsed.port() {
        let _ = write!(origin, ":{port}");
    }
    Ok(origin)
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

        let (user_res, ver_res) = futures::future::join(
            self.http
                .send(Method::GET, user_url, headers.clone(), None, cancel),
            self.http.send(Method::GET, ver_url, headers, None, cancel),
        )
        .await;

        let user_resp = user_res?;
        if !user_resp.status().is_success() {
            return Err(classify_http_error(
                "Gitea",
                user_resp.status(),
                user_resp.headers(),
                None,
            ));
        }
        let user_dto: GiteaUserDto = user_resp.json().await.map_err(|e| {
            CoreError::new(
                ErrorKind::Unknown,
                format!("invalid Gitea /user payload: {e}"),
            )
        })?;

        let version = match ver_res {
            Ok(r) if r.status().is_success() => r
                .json::<GiteaVersionDto>()
                .await
                .ok()
                .and_then(|v| v.version),
            _ => None,
        };

        let mut platform = PlatformKind::detect(ForgeKind::Gitea, &origin);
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
                name: user_dto.full_name.filter(|s| !s.is_empty()),
                avatar_url: user_dto.avatar_url.and_then(|u| Url::parse(&u).ok()),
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
            options.max_pages.max(1)
        } else {
            1
        };

        let mut all = Vec::new();
        for page in 1..=max_pages {
            let mut url = base
                .join("notifications")
                .map_err(|e| CoreError::validation(format!("invalid Gitea URL: {e}")))?;
            {
                let mut qp = url.query_pairs_mut();
                qp.append_pair("limit", &GITEA_PAGE_SIZE.to_string());
                qp.append_pair("status-types", "unread");
                if options.fetch_read {
                    qp.append_pair("status-types", "read");
                }
                qp.append_pair("page", &page.to_string());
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

            if !resp.status().is_success() {
                let mut err = classify_http_error("Gitea", resp.status(), resp.headers(), None);
                if page > 1 {
                    err = err.with_page_error(true);
                }
                return Err(err);
            }

            let batch: Vec<GiteaNotificationDto> = resp.json().await.map_err(|e| {
                CoreError::new(
                    ErrorKind::Unknown,
                    format!("invalid Gitea notifications JSON: {e}"),
                )
            })?;
            let count = batch.len();
            for dto in batch {
                all.push(transform_gitea_notification(account, dto));
            }
            if count < GITEA_PAGE_SIZE {
                break;
            }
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
                let mut url = base
                    .join(&format!("notifications/threads/{id}"))
                    .map_err(|e| CoreError::validation(format!("invalid Gitea thread URL: {e}")))?;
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
            ensure_same_origin(&base, target, false)?;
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
                    if let Ok(val) = r.json::<serde_json::Value>().await
                        && let Some(u) = val
                            .get("html_url")
                            .and_then(serde_json::Value::as_str)
                            .and_then(|s| Url::parse(s).ok())
                    {
                        return Ok(u);
                    }
                }
                Ok(r)
                    if intent == UrlResolveIntent::Copy
                        && matches!(r.status().as_u16(), 404 | 410)
                        && idx + 1 < targets.len() =>
                {
                    // Fall through from deleted comment to subject URL
                }
                Ok(r) if intent == UrlResolveIntent::Copy => {
                    return Err(classify_http_error("Gitea", r.status(), r.headers(), None));
                }
                Err(e) if intent == UrlResolveIntent::Copy => return Err(e),
                _ => break,
            }
        }

        Ok(notification.default_web_url())
    }

    fn account_web_urls(&self, account: &Account) -> AccountWebUrls {
        let origin = account.origin_url();
        let fallback = Url::parse("https://codeberg.org")
            .ok()
            .unwrap_or_else(|| unreachable!());
        let mk = |p: &str| Url::parse(&format!("{origin}{p}")).unwrap_or_else(|_| fallback.clone());
        AccountWebUrls {
            profile: mk(&format!("/{}", account.user.login)),
            settings: mk("/user/settings/applications"),
            issues: mk("/issues"),
            pull_requests: mk("/pulls"),
            notifications: mk("/notifications"),
            pat_settings: mk("/user/settings/applications"),
        }
    }
}

fn transform_gitea_notification(account: &Account, dto: GiteaNotificationDto) -> Notification {
    let origin = account.origin_url();
    let fallback_origin = Url::parse(&origin).unwrap_or_else(|_| {
        Url::parse("https://codeberg.org")
            .ok()
            .unwrap_or_else(|| unreachable!())
    });

    let repository = match dto.repository {
        Some(repo) => Repository {
            name: repo.name,
            full_name: repo.full_name,
            html_url: Url::parse(&repo.html_url).unwrap_or_else(|_| fallback_origin.clone()),
            owner: RepositoryOwner {
                login: repo
                    .owner
                    .as_ref()
                    .map_or_else(|| "unknown".to_string(), |o| o.login.clone()),
                avatar_url: repo
                    .owner
                    .and_then(|o| o.avatar_url)
                    .and_then(|u| Url::parse(&u).ok()),
                user_type: UserType::User,
            },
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
        },
    };

    let mut subject = match dto.subject {
        Some(sub) => {
            let stype = match sub.subject_type.as_str() {
                "Pull" => SubjectType::PullRequest,
                "Commit" => SubjectType::Commit,
                "Release" => SubjectType::Release,
                _ => SubjectType::Issue,
            };
            let mut s = Subject::base(
                sub.title,
                stype,
                sub.url.as_deref().and_then(|u| Url::parse(u).ok()),
                sub.latest_comment_url
                    .as_deref()
                    .and_then(|u| Url::parse(u).ok()),
            );
            // Use html_url & state directly from Gitea API when provided!
            s.html_url = sub
                .latest_comment_html_url
                .as_deref()
                .filter(|u| !u.is_empty())
                .or(sub.html_url.as_deref().filter(|u| !u.is_empty()))
                .and_then(|u| Url::parse(u).ok());
            s.state = sub.state.as_deref().and_then(SubjectState::from_forge_str);
            s.enriched = s.html_url.is_some() || s.state.is_some();
            s
        }
        None => Subject::base("", SubjectType::Issue, None, None),
    };

    if matches!(
        subject.subject_type,
        SubjectType::Issue | SubjectType::PullRequest
    ) && subject.number.is_none()
        && let Some(num) = subject
            .api_url
            .as_ref()
            .or(subject.html_url.as_ref())
            .and_then(|u| u.path_segments()?.next_back()?.parse::<u64>().ok())
    {
        subject.number = Some(num);
    }

    let updated_at = DateTime::parse_from_rfc3339(&dto.updated_at)
        .map_or_else(|_| Utc::now(), |dt| dt.with_timezone(&Utc));

    Notification {
        id: dto.id.to_string(),
        account_id: account.id.clone(),
        forge: ForgeKind::Gitea,
        unread: dto.unread,
        updated_at,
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
}
