//! Bitbucket Data Center / Server Adapter (`/rest/api/1.0/`).
//!
//! Features:
//! - Context-path deployment support (`https://git.corp.com/bitbucket`)
//! - Supports both Personal HTTP Access Tokens (`Authorization: Bearer <token>`)
//!   and HTTP Basic Auth (`ResolvedAuth::Basic`)
//! - Strict `X-AUSERNAME` / `X-AUSERID` authentication verification (rejects missing or `anonymous`)
//! - Best-effort `/application-properties` version probe and `/users?filter=...&avatarSize=64` lookup
//! - Loop-guarded `isLastPage` / `nextPageStart` pagination over `/inbox/pull-requests`
//! - Local watermark read-state ownership (`ReadStateOwnership::LocalWatermark`)

use std::collections::HashSet;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use forgecue_models::{
    Account, AuthenticatedUser, ContainerKind, CoreError, ErrorKind, ForgeKind, Notification,
    NotificationReason, NotificationUser, PlatformKind, PullRequestReviewer, Repository,
    RepositoryOwner, ReviewRequestType, ReviewState, Subject, SubjectState, SubjectType, UserType,
};
use reqwest::Method;
use reqwest::header::{ACCEPT, HeaderMap, HeaderValue};
use secrecy::ExposeSecret;
use serde::Deserialize;
use tokio_util::sync::CancellationToken;
use url::Url;

use crate::http::{
    ForgeHttpClient, MAX_LIST_JSON_BYTES, MAX_METADATA_JSON_BYTES, append_path_segments,
    build_basic_auth_header_value, classify_http_error, insert_auth_header, normalize_base_url,
    normalize_service_base_url, parse_exhausted_rate_limit_reset, parse_safe_web_url,
    read_json_bounded, static_url,
};
use crate::traits::{
    AccountWebUrls, ActionOutcome, AuthVerifyRequest, AuthenticatedAccountInfo, ForgeAdapter,
    ListNotificationsOptions, ListNotificationsOutcome, ResolvedAuth, UrlResolveIntent,
};

const BBDC_PAGE_SIZE: usize = 50;
const BBDC_MAX_PAGES: u32 = 20;

/// Bitbucket Data Center / Server adapter (`/rest/api/1.0/`).
#[derive(Debug, Clone)]
pub struct BitbucketDataCenterAdapter {
    http: ForgeHttpClient,
    api_base_override: Option<Url>,
}

impl BitbucketDataCenterAdapter {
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
        let base = normalize_service_base_url(hostname, "Bitbucket Data Center")?;
        Url::parse(&format!("{base}/rest/api/1.0/")).map_err(|e| {
            CoreError::validation(format!("invalid Bitbucket Data Center API URL: {e}"))
        })
    }

    fn build_headers(auth: &ResolvedAuth) -> Result<HeaderMap, CoreError> {
        let mut headers = HeaderMap::new();
        headers.insert(ACCEPT, HeaderValue::from_static("application/json"));

        match auth {
            ResolvedAuth::Token(secret) => {
                let token = secret.expose_secret().trim();
                if token.is_empty() || token.chars().any(|c| c.is_whitespace() || c.is_control()) {
                    return Err(CoreError::validation(
                        "Bitbucket Data Center HTTP Access Token must be non-empty without whitespace or control characters",
                    ));
                }
                insert_auth_header(&mut headers, &format!("Bearer {token}"))?;
            }
            ResolvedAuth::Basic { username, token } => {
                let value = build_basic_auth_header_value(
                    username,
                    token.expose_secret(),
                    "Bitbucket Data Center",
                )?;
                insert_auth_header(&mut headers, &value)?;
            }
            _ => {
                return Err(CoreError::validation(
                    "Bitbucket Data Center requires an HTTP Access Token or Basic credentials",
                ));
            }
        }
        Ok(headers)
    }

    async fn lookup_user_profile(
        &self,
        api_base: &Url,
        headers: HeaderMap,
        x_ausername: &str,
        x_auserid: Option<&str>,
        cancel: &CancellationToken,
    ) -> Option<BbdcUserDto> {
        let mut url = append_path_segments(api_base, &["users"]).ok()?;
        {
            let mut qp = url.query_pairs_mut();
            qp.append_pair("filter", x_ausername);
            qp.append_pair("avatarSize", "64");
        }
        let resp = self
            .http
            .send(Method::GET, url, headers, None, cancel)
            .await
            .ok()?;
        if !resp.status().is_success() {
            return None;
        }
        let page: BbdcPageDto<BbdcUserDto> = read_json_bounded(
            resp,
            MAX_METADATA_JSON_BYTES,
            "Bitbucket Data Center /users",
            cancel,
        )
        .await
        .ok()?;

        page.values.into_iter().find(|u| {
            u.name == x_ausername
                || x_auserid
                    .is_some_and(|uid| u.id.map(|id| id.to_string()).as_deref() == Some(uid))
        })
    }
}

const fn default_true() -> bool {
    true
}

#[derive(Debug, Deserialize)]
struct BbdcAppPropertiesDto {
    version: Option<String>,
}

#[derive(Debug, Deserialize)]
struct BbdcPageDto<T> {
    #[serde(default = "Vec::new")]
    values: Vec<T>,
    #[serde(rename = "isLastPage", default = "default_true")]
    is_last_page: bool,
    #[serde(rename = "nextPageStart")]
    next_page_start: Option<u64>,
}

#[derive(Debug, Deserialize)]
struct BbdcLinkDto {
    href: String,
}

#[derive(Debug, Default, Deserialize)]
struct BbdcLinksDto {
    #[serde(rename = "self", default)]
    self_links: Vec<BbdcLinkDto>,
}

#[derive(Debug, Deserialize)]
struct BbdcUserDto {
    id: Option<u64>,
    name: String,
    slug: Option<String>,
    #[serde(rename = "displayName")]
    display_name: Option<String>,
    #[serde(rename = "avatarUrl")]
    avatar_url: Option<String>,
    #[serde(default)]
    links: BbdcLinksDto,
}

#[derive(Debug, Deserialize)]
struct BbdcParticipantDto {
    user: BbdcUserDto,
    status: Option<String>,
    approved: Option<bool>,
}

#[derive(Debug, Deserialize)]
struct BbdcProjectDto {
    key: String,
}

#[derive(Debug, Deserialize)]
struct BbdcRepoDto {
    slug: String,
    project: BbdcProjectDto,
    #[serde(default)]
    links: BbdcLinksDto,
}

#[derive(Debug, Deserialize)]
struct BbdcRefDto {
    repository: BbdcRepoDto,
}

#[derive(Debug, Deserialize)]
struct BbdcPullRequestDto {
    id: u64,
    title: String,
    state: Option<String>,
    #[serde(rename = "createdDate")]
    created_date: Option<i64>,
    #[serde(rename = "updatedDate")]
    updated_date: Option<i64>,
    #[serde(rename = "toRef")]
    to_ref: BbdcRefDto,
    author: Option<BbdcParticipantDto>,
    #[serde(default)]
    reviewers: Vec<BbdcParticipantDto>,
    #[serde(default)]
    links: BbdcLinksDto,
}

#[async_trait]
impl ForgeAdapter for BitbucketDataCenterAdapter {
    fn forge_kind(&self) -> ForgeKind {
        ForgeKind::BitbucketDataCenter
    }

    fn validate_hostname(&self, hostname: &str) -> Result<String, CoreError> {
        normalize_service_base_url(hostname, "Bitbucket Data Center")
    }

    fn validate_token(&self, token: &str) -> Result<(), CoreError> {
        let trimmed = token.trim();
        if trimmed.is_empty() || trimmed.chars().any(|c| c.is_whitespace() || c.is_control()) {
            return Err(CoreError::validation(
                "Bitbucket Data Center token must be non-empty without whitespace or control characters",
            ));
        }
        Ok(())
    }

    async fn fetch_authenticated_user(
        &self,
        req: &AuthVerifyRequest,
        cancel: &CancellationToken,
    ) -> Result<AuthenticatedAccountInfo, CoreError> {
        let norm_base = self.validate_hostname(&req.hostname)?;
        let api_base = self.api_base_url(&norm_base)?;
        let web_base = Url::parse(&format!("{norm_base}/")).unwrap_or_else(|_| api_base.clone());
        let headers = Self::build_headers(&req.auth)?;

        let mut inbox_url = append_path_segments(&api_base, &["inbox", "pull-requests"])?;
        inbox_url.query_pairs_mut().append_pair("limit", "1");
        let props_url = append_path_segments(&api_base, &["application-properties"])?;

        let (inbox_res, props_res) = tokio::join!(
            self.http
                .send(Method::GET, inbox_url, headers.clone(), None, cancel),
            self.http
                .send(Method::GET, props_url, headers.clone(), None, cancel),
        );

        let inbox_resp = inbox_res?;
        if !inbox_resp.status().is_success() {
            return Err(classify_http_error(
                "Bitbucket Data Center",
                inbox_resp.status(),
                inbox_resp.headers(),
                None,
            ));
        }

        let x_ausername = inbox_resp
            .headers()
            .get("x-ausername")
            .and_then(|v| v.to_str().ok())
            .map(str::trim)
            .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("anonymous"))
            .map(ToString::to_string)
            .ok_or_else(|| {
                CoreError::new(
                    ErrorKind::BadCredentials,
                    "Bitbucket Data Center did not return an authenticated X-AUSERNAME header",
                )
            })?;

        let x_auserid = inbox_resp
            .headers()
            .get("x-auserid")
            .and_then(|v| v.to_str().ok())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string);

        let version = match props_res {
            Ok(r) if r.status().is_success() => read_json_bounded::<BbdcAppPropertiesDto>(
                r,
                MAX_METADATA_JSON_BYTES,
                "Bitbucket Data Center /application-properties",
                cancel,
            )
            .await
            .ok()
            .and_then(|p| p.version)
            .filter(|v| !v.trim().is_empty()),
            _ => None,
        };

        let profile = self
            .lookup_user_profile(
                &api_base,
                headers,
                &x_ausername,
                x_auserid.as_deref(),
                cancel,
            )
            .await;

        let (id, login, name, avatar_url) = match profile {
            Some(u) => (
                u.id.map(|i| i.to_string())
                    .or(x_auserid)
                    .unwrap_or_else(|| x_ausername.clone()),
                u.slug
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or(x_ausername),
                u.display_name.filter(|s| !s.trim().is_empty()),
                resolve_bbdc_avatar_url(&web_base, u.avatar_url.as_deref()),
            ),
            None => (
                x_auserid.unwrap_or_else(|| x_ausername.clone()),
                x_ausername,
                None,
                None,
            ),
        };

        Ok(AuthenticatedAccountInfo {
            user: AuthenticatedUser {
                id,
                login,
                name,
                avatar_url,
            },
            platform: PlatformKind::BitbucketDataCenter,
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
        let api_base = self.api_base_url(&account.hostname)?;
        let web_base = Url::parse(&format!("{}/", account.origin_url().trim_end_matches('/')))
            .unwrap_or_else(|_| api_base.clone());
        let headers = Self::build_headers(auth_val)?;

        let max_pages = if options.fetch_all_pages {
            options.max_pages.clamp(1, BBDC_MAX_PAGES)
        } else {
            1
        };

        let mut all = Vec::new();
        let mut start: u64 = 0;
        let mut seen_starts: HashSet<u64> = HashSet::new();
        seen_starts.insert(0);
        let mut rate_limit_reset_at: Option<DateTime<Utc>> = None;

        for page in 1..=max_pages {
            let mut url = append_path_segments(&api_base, &["inbox", "pull-requests"])?;
            {
                let mut qp = url.query_pairs_mut();
                qp.append_pair("role", "REVIEWER");
                qp.append_pair("start", &start.to_string());
                qp.append_pair("limit", &BBDC_PAGE_SIZE.to_string());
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
                let mut err = classify_http_error(
                    "Bitbucket Data Center",
                    resp.status(),
                    &resp_headers,
                    None,
                );
                if page > 1 {
                    err = err.with_page_error(true);
                }
                return Err(err);
            }

            let page_dto: BbdcPageDto<BbdcPullRequestDto> = match read_json_bounded(
                resp,
                MAX_LIST_JSON_BYTES,
                "Bitbucket Data Center inbox pull requests",
                cancel,
            )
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

            for pr in page_dto.values {
                all.push(transform_bbdc_pr(account, &web_base, pr));
            }

            if !options.fetch_all_pages || page_dto.is_last_page {
                break;
            }
            match page_dto.next_page_start {
                Some(next) if seen_starts.insert(next) => start = next,
                _ => break,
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
        // ReadStateOwnership is LocalWatermark; CoreEngine persists local watermarks.
        ActionOutcome::all_ok(notification_ids)
    }

    async fn mark_as_done(
        &self,
        _account: &Account,
        _auth_val: &ResolvedAuth,
        notification_ids: &[String],
        _cancel: &CancellationToken,
    ) -> Vec<ActionOutcome> {
        ActionOutcome::all_ok(notification_ids)
    }

    async fn unsubscribe(
        &self,
        _account: &Account,
        _auth_val: &ResolvedAuth,
        _notification_id: &str,
        _cancel: &CancellationToken,
    ) -> Result<(), CoreError> {
        Err(CoreError::unsupported(
            "Bitbucket Data Center does not support thread unsubscribe",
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
        if let Some(html) = &notification.subject.html_url {
            return Ok(html.clone());
        }
        Ok(notification.default_web_url())
    }

    fn account_web_urls(&self, account: &Account) -> AccountWebUrls {
        let base = Url::parse(&account.origin_url())
            .unwrap_or_else(|_| static_url("https://bitbucket.example.com"));
        let mk = |segs: &[&str]| append_path_segments(&base, segs).unwrap_or_else(|_| base.clone());
        let tokens = mk(&["plugins", "servlet", "access-tokens", "manage"]);
        let dashboard = mk(&["dashboard"]);
        AccountWebUrls {
            profile: Some(mk(&["profile"])),
            settings: Some(tokens.clone()),
            issues: None,
            pull_requests: Some(dashboard.clone()),
            notifications: Some(dashboard),
            pat_settings: Some(tokens),
        }
    }
}

fn resolve_bbdc_avatar_url(web_base: &Url, raw: Option<&str>) -> Option<Url> {
    let raw = raw?.trim();
    if raw.is_empty() {
        return None;
    }
    if let Some(abs) = parse_safe_web_url(raw) {
        return Some(abs);
    }
    web_base
        .join(raw)
        .ok()
        .and_then(|u| parse_safe_web_url(u.as_str()))
}

fn map_bbdc_pr_state(state: Option<&str>) -> Option<SubjectState> {
    match state?.trim().to_ascii_uppercase().as_str() {
        "OPEN" => Some(SubjectState::Open),
        "MERGED" => Some(SubjectState::Merged),
        "DECLINED" => Some(SubjectState::Closed),
        other => SubjectState::from_forge_str(other),
    }
}

fn map_bbdc_review_state(status: Option<&str>, approved: Option<bool>) -> ReviewState {
    match status.map(|s| s.trim().to_ascii_uppercase()).as_deref() {
        Some("APPROVED") => ReviewState::Approved,
        Some("NEEDS_WORK") => ReviewState::ChangesRequested,
        Some("UNAPPROVED") => ReviewState::Pending,
        _ => match approved {
            Some(true) => ReviewState::Approved,
            Some(false) | None => ReviewState::Pending,
        },
    }
}

fn map_bbdc_user(web_base: &Url, u: &BbdcUserDto) -> NotificationUser {
    let login = u
        .slug
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(u.name.as_str())
        .to_string();
    let html_url = u
        .links
        .self_links
        .first()
        .and_then(|l| parse_safe_web_url(&l.href));
    let user_type = UserType::infer_from_login(&login, None);
    NotificationUser {
        login,
        name: u
            .display_name
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string),
        avatar_url: resolve_bbdc_avatar_url(web_base, u.avatar_url.as_deref()),
        html_url,
        user_type,
    }
}

fn transform_bbdc_pr(account: &Account, web_base: &Url, pr: BbdcPullRequestDto) -> Notification {
    let project_key = pr.to_ref.repository.project.key;
    let repo_slug = pr.to_ref.repository.slug;
    let id = format!("{project_key}:{repo_slug}:{}", pr.id);

    let updated_at = pr
        .updated_date
        .and_then(DateTime::from_timestamp_millis)
        .or_else(|| pr.created_date.and_then(DateTime::from_timestamp_millis))
        .unwrap_or(DateTime::<Utc>::UNIX_EPOCH);

    let repo_fallback =
        Url::parse(web_base.as_str().trim_end_matches('/')).unwrap_or_else(|_| web_base.clone());
    let repo_html_url = pr
        .to_ref
        .repository
        .links
        .self_links
        .first()
        .and_then(|l| parse_safe_web_url(&l.href))
        .unwrap_or(repo_fallback);

    let pr_html_url = pr
        .links
        .self_links
        .first()
        .and_then(|l| parse_safe_web_url(&l.href));

    let mut subject = Subject::base(pr.title, SubjectType::PullRequest, None, None);
    subject.number = Some(pr.id);
    subject.state = map_bbdc_pr_state(pr.state.as_deref());
    subject.html_url = pr_html_url;
    subject.review_requested = vec![ReviewRequestType::Direct];

    if let Some(author) = &pr.author {
        let user = map_bbdc_user(web_base, &author.user);
        subject.author = Some(user.clone());
        subject.user = Some(user);
    }

    subject.reviewers = pr
        .reviewers
        .iter()
        .map(|r| {
            let reviewer_login = r
                .user
                .slug
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or(r.user.name.as_str())
                .to_string();
            PullRequestReviewer {
                user: reviewer_login,
                state: Some(map_bbdc_review_state(r.status.as_deref(), r.approved)),
                resolved_threads: 0,
                total_threads: 0,
            }
        })
        .collect();
    subject.enriched = true;

    let repository = Repository {
        name: repo_slug.clone(),
        full_name: format!("{project_key}/{repo_slug}"),
        html_url: repo_html_url,
        owner: RepositoryOwner {
            login: project_key,
            avatar_url: None,
            user_type: UserType::Organization,
        },
        kind: ContainerKind::Repository,
    };

    Notification {
        id,
        account_id: account.id.clone(),
        forge: ForgeKind::BitbucketDataCenter,
        unread: true,
        updated_at,
        reason: NotificationReason::ReviewRequested,
        subject,
        repository,
        order: 0,
        forge_metadata: None,
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used)]
    use super::*;
    use crate::http::RetryPolicy;

    #[test]
    fn context_path_api_base_and_avatar_resolution() {
        let http = ForgeHttpClient::new(RetryPolicy::default()).expect("http");
        let adapter = BitbucketDataCenterAdapter::new(http);
        let api = adapter
            .api_base_url("https://git.corp.com/bitbucket")
            .expect("api base");
        assert_eq!(api.as_str(), "https://git.corp.com/bitbucket/rest/api/1.0/");

        let web_base = Url::parse("https://git.corp.com/bitbucket/").expect("web base");
        let av = resolve_bbdc_avatar_url(&web_base, Some("/bitbucket/users/alice/avatar.png?s=64"))
            .expect("avatar");
        assert_eq!(
            av.as_str(),
            "https://git.corp.com/bitbucket/users/alice/avatar.png?s=64"
        );
    }
}
