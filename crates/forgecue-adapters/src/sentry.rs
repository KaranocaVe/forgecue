//! Sentry Observability & Alert Queue Adapter (`/api/0/`).
//!
//! Features:
//! - Supports SaaS multi-region (`sentry.io`, `us.sentry.io`, `de.sentry.io`), self-hosted
//!   instances (`https://sentry.corp.com`), and optional pinned organization suffixes
//!   (`sentry.io/my-org` or `https://sentry.corp.com/my-org`)
//! - Strict SSRF protection on `links.regionUrl` and `forge_metadata.region_base`
//!   (allows same-origin or HTTPS `*.sentry.io`, blocks arbitrary external hosts)
//! - RFC 5988 `Link` header pagination requiring BOTH `rel="next"` AND `results="true"`
//! - Local watermark read/dismiss state (`ReadStateOwnership::LocalWatermark`, `DoneSemantics::LocalDismiss`)
//!   for non-destructive inbox triage, plus explicit opt-in server-side resolve via
//!   `resolve_notifications` (`PUT .../issues/{id}/` `{"status": "resolved"}`)

use std::collections::HashSet;
use std::fmt::Write as _;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use forgecue_models::{
    Account, AuthenticatedUser, ContainerKind, CoreError, ErrorKind, ForgeKind, IssueField,
    Notification, NotificationReason, PlatformKind, Repository, RepositoryOwner, Subject,
    SubjectState, SubjectType, Urgency, UserType,
};
use reqwest::Method;
use reqwest::header::{ACCEPT, CONTENT_TYPE, HeaderMap, HeaderValue};
use secrecy::ExposeSecret;
use serde::{Deserialize, Deserializer};
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;
use url::Url;

use crate::http::{
    ForgeHttpClient, MAX_LIST_JSON_BYTES, MAX_METADATA_JSON_BYTES, append_path_segments,
    classify_http_error, ensure_same_origin, insert_auth_header, normalize_base_url,
    parse_exhausted_rate_limit_reset, parse_rfc3339_or_epoch, parse_safe_web_url,
    parse_sentry_next_link, read_json_bounded, static_url, validate_path_segment,
};
use crate::traits::{
    AccountWebUrls, ActionOutcome, AuthVerifyRequest, AuthenticatedAccountInfo, ForgeAdapter,
    ListNotificationsOptions, ListNotificationsOutcome, ResolvedAuth, UrlResolveIntent,
};

const SENTRY_PAGE_SIZE: usize = 50;
const SENTRY_MAX_PAGES: u32 = 10;
const SENTRY_MAX_ORGS: usize = 10;

/// Sentry Cloud & Self-Hosted adapter (`/api/0/`).
#[derive(Debug, Clone)]
pub struct SentryAdapter {
    http: ForgeHttpClient,
    api_base_override: Option<Url>,
}

impl SentryAdapter {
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

    fn api_base_and_org(&self, hostname: &str) -> Result<(Url, Option<String>), CoreError> {
        let (origin, pinned_org) = parse_sentry_host(hostname)?;
        if let Some(ov) = &self.api_base_override {
            return Ok((ov.clone(), pinned_org));
        }
        let api_base = Url::parse(&format!("{origin}/api/0/"))
            .map_err(|e| CoreError::validation(format!("invalid Sentry API URL: {e}")))?;
        Ok((api_base, pinned_org))
    }

    fn build_headers(auth: &ResolvedAuth) -> Result<HeaderMap, CoreError> {
        let token = match auth {
            ResolvedAuth::Token(secret) => secret.expose_secret().trim(),
            _ => {
                return Err(CoreError::validation(
                    "Sentry requires a User Auth Token (Bearer)",
                ));
            }
        };
        if token.is_empty() || token.chars().any(|c| c.is_whitespace() || c.is_control()) {
            return Err(CoreError::validation(
                "Sentry auth token must be non-empty without whitespace or control characters",
            ));
        }
        let mut headers = HeaderMap::new();
        headers.insert(ACCEPT, HeaderValue::from_static("application/json"));
        insert_auth_header(&mut headers, &format!("Bearer {token}"))?;
        Ok(headers)
    }

    async fn fetch_organizations(
        &self,
        api_base: &Url,
        headers: &HeaderMap,
        cancel: &CancellationToken,
    ) -> Result<Vec<SentryOrgDto>, CoreError> {
        let orgs_url = ensure_trailing_slash(append_path_segments(api_base, &["organizations"])?);
        let resp = self
            .http
            .send(Method::GET, orgs_url, headers.clone(), None, cancel)
            .await?;
        if !resp.status().is_success() {
            return Err(classify_http_error(
                "Sentry",
                resp.status(),
                resp.headers(),
                None,
            ));
        }
        read_json_bounded(
            resp,
            MAX_METADATA_JSON_BYTES,
            "Sentry /organizations/",
            cancel,
        )
        .await
    }

    #[allow(clippy::too_many_arguments)]
    async fn list_org_issues(
        &self,
        account: &Account,
        default_origin: &Url,
        org: &SentryOrgDto,
        org_api_base: &Url,
        headers: &HeaderMap,
        options: &ListNotificationsOptions,
        max_pages: u32,
        is_followup_org: bool,
        cancel: &CancellationToken,
    ) -> Result<(Vec<Notification>, Option<DateTime<Utc>>), CoreError> {
        let clean_slug = validate_path_segment(&org.slug)?;
        let mut first_url = ensure_trailing_slash(append_path_segments(
            org_api_base,
            &["organizations", clean_slug, "issues"],
        )?);
        let query = if options.fetch_read {
            "assigned:me"
        } else {
            "is:unresolved assigned:me"
        };
        {
            let mut qp = first_url.query_pairs_mut();
            qp.append_pair("query", query);
            qp.append_pair("limit", &SENTRY_PAGE_SIZE.to_string());
            qp.append_pair("sort", "date");
        }

        let mut seen_urls: HashSet<String> = HashSet::new();
        seen_urls.insert(first_url.as_str().to_string());
        let mut next_url = Some(first_url);
        let mut page: u32 = 0;
        let mut items = Vec::new();
        let mut rate_limit_reset_at = None;

        while let Some(url) = next_url.take() {
            page += 1;
            let followup = page > 1 || is_followup_org;
            if page > 1
                && let Err(err) =
                    ensure_same_origin(org_api_base, &url, org_api_base.scheme() == "https")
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
                    return Err(if followup {
                        err.with_page_error(true)
                    } else {
                        err
                    });
                }
            };

            let resp_headers = resp.headers().clone();
            if let Some(rl) = parse_sentry_rate_limit_reset(&resp_headers) {
                rate_limit_reset_at = Some(rl);
            }

            if !resp.status().is_success() {
                let mut err = classify_http_error("Sentry", resp.status(), &resp_headers, None);
                if followup {
                    err = err.with_page_error(true);
                }
                return Err(err);
            }

            let batch: Vec<SentryIssueDto> = match read_json_bounded(
                resp,
                MAX_LIST_JSON_BYTES,
                "Sentry organization issues",
                cancel,
            )
            .await
            {
                Ok(v) => v,
                Err(err) => {
                    return Err(if followup {
                        err.with_page_error(true)
                    } else {
                        err
                    });
                }
            };

            for issue in batch {
                items.push(transform_sentry_issue(
                    account,
                    default_origin,
                    org,
                    org_api_base,
                    issue,
                ));
            }

            if options.fetch_all_pages
                && page < max_pages
                && let Some(link_next) = parse_sentry_next_link(&resp_headers, Some(org_api_base))
                && seen_urls.insert(link_next.as_str().to_string())
            {
                next_url = Some(link_next);
            }
        }

        Ok((items, rate_limit_reset_at))
    }

    async fn resolve_single_issue(
        &self,
        api_base: &Url,
        headers: &HeaderMap,
        org_slug: &str,
        issue_id: &str,
        cancel: &CancellationToken,
    ) -> Result<(), CoreError> {
        let url = ensure_trailing_slash(append_path_segments(
            api_base,
            &["organizations", org_slug, "issues", issue_id],
        )?);
        let body = serde_json::to_vec(&json!({ "status": "resolved" })).map_err(|e| {
            CoreError::new(
                ErrorKind::Unknown,
                format!("serialize Sentry resolve payload: {e}"),
            )
        })?;
        let resp = self
            .http
            .send(Method::PUT, url, headers.clone(), Some(body), cancel)
            .await?;
        if !resp.status().is_success() {
            return Err(classify_http_error(
                "Sentry",
                resp.status(),
                resp.headers(),
                None,
            ));
        }
        Ok(())
    }
}

/// Parse Sentry hostname/URL with optional pinned organization suffix:
/// - `""` -> `("https://sentry.io", None)`
/// - `"sentry.io"`, `"us.sentry.io"`, `"de.sentry.io"` -> `("https://<host>", None)`
/// - `"sentry.io/my-org"` -> `("https://sentry.io", Some("my-org"))`
/// - `"https://sentry.corp.com/my-org"` -> `("https://sentry.corp.com", Some("my-org"))`
pub fn parse_sentry_host(raw: &str) -> Result<(String, Option<String>), CoreError> {
    let trimmed = raw.trim().trim_end_matches('/');
    if trimmed.is_empty() {
        return Ok(("https://sentry.io".to_string(), None));
    }
    if trimmed.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(CoreError::validation(
            "Sentry hostname must not contain whitespace or control characters",
        ));
    }
    let with_scheme = if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        trimmed.to_string()
    } else {
        format!("https://{trimmed}")
    };
    let parsed = Url::parse(&with_scheme)
        .map_err(|e| CoreError::validation(format!("invalid Sentry URL: {e}")))?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err(CoreError::validation("Sentry URL must use http or https"));
    }
    let host = parsed
        .host_str()
        .filter(|h| !h.is_empty())
        .ok_or_else(|| CoreError::validation("Sentry URL missing host"))?;
    if parsed.port() == Some(0) {
        return Err(CoreError::validation("Sentry port must not be 0"));
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err(CoreError::validation(
            "Sentry URL must not include userinfo credentials",
        ));
    }
    if parsed.query().is_some() || parsed.fragment().is_some() {
        return Err(CoreError::validation(
            "Sentry host must not include query parameters or fragments",
        ));
    }

    let mut origin = format!("{}://{}", parsed.scheme(), host.to_ascii_lowercase());
    if let Some(port) = parsed.port() {
        let _ = write!(origin, ":{port}");
    }

    let segments: Vec<&str> = parsed
        .path_segments()
        .map(|it| it.filter(|s| !s.is_empty()).collect())
        .unwrap_or_default();

    let pinned_org = match segments.as_slice() {
        [] => None,
        [org] => Some(validate_path_segment(org)?.to_string()),
        _ => {
            return Err(CoreError::validation(
                "Sentry host may include at most one organization slug (e.g. sentry.io/my-org)",
            ));
        }
    };

    Ok((origin, pinned_org))
}

/// Validate a Sentry multi-region URL (`links.regionUrl` or cached `region_base`) against SSRF.
///
/// Permits ONLY:
/// - Same origin as `base_origin` (enforcing HTTPS if `base_origin` is HTTPS), OR
/// - Trusted Sentry Cloud HTTPS hosts (`sentry.io` or `*.sentry.io` on default HTTPS port 443).
pub fn validate_sentry_region_url(
    base_origin: &Url,
    raw_region_url: &str,
) -> Result<Url, CoreError> {
    let parsed = parse_safe_web_url(raw_region_url).ok_or_else(|| {
        CoreError::validation("Sentry region URL is invalid or uses an unsafe scheme")
    })?;

    if ensure_same_origin(base_origin, &parsed, base_origin.scheme() == "https").is_ok() {
        return region_url_to_api_base(&parsed);
    }

    let host = parsed.host_str().unwrap_or_default().to_ascii_lowercase();
    let is_trusted_sentry_cloud = parsed.scheme() == "https"
        && parsed.port_or_known_default() == Some(443)
        && (host == "sentry.io"
            || (host.ends_with(".sentry.io") && !host.starts_with('.') && host.len() > 10));

    if is_trusted_sentry_cloud {
        return region_url_to_api_base(&parsed);
    }

    Err(CoreError::validation(
        "refusing to route Sentry credentials to untrusted region host",
    ))
}

fn region_url_to_api_base(validated: &Url) -> Result<Url, CoreError> {
    let mut origin = format!(
        "{}://{}",
        validated.scheme(),
        validated
            .host_str()
            .unwrap_or_default()
            .to_ascii_lowercase()
    );
    if let Some(port) = validated.port() {
        let _ = write!(origin, ":{port}");
    }
    Url::parse(&format!("{origin}/api/0/"))
        .map_err(|e| CoreError::validation(format!("invalid Sentry region API base URL: {e}")))
}

fn ensure_trailing_slash(url: Url) -> Url {
    normalize_base_url(url)
}

fn parse_sentry_rate_limit_reset(headers: &HeaderMap) -> Option<DateTime<Utc>> {
    if let Some(rl) = parse_exhausted_rate_limit_reset(headers) {
        return Some(rl);
    }
    let remaining = headers
        .get("x-sentry-rate-limit-remaining")?
        .to_str()
        .ok()?
        .trim()
        .parse::<u64>()
        .ok()?;
    if remaining > 0 {
        return None;
    }
    let epoch = headers
        .get("x-sentry-rate-limit-reset")?
        .to_str()
        .ok()?
        .trim()
        .parse::<i64>()
        .ok()?;
    DateTime::from_timestamp(epoch, 0)
}

fn deserialize_string_or_int<'de, D>(deserializer: D) -> Result<String, D::Error>
where
    D: Deserializer<'de>,
{
    let val = Value::deserialize(deserializer)?;
    match val {
        Value::String(s) => Ok(s),
        Value::Number(n) => Ok(n.to_string()),
        _ => Err(serde::de::Error::custom("expected string or number")),
    }
}

fn deserialize_opt_string_or_int<'de, D>(deserializer: D) -> Result<Option<String>, D::Error>
where
    D: Deserializer<'de>,
{
    let val = Option::<Value>::deserialize(deserializer)?;
    Ok(match val {
        Some(Value::String(s)) if !s.trim().is_empty() => Some(s),
        Some(Value::Number(n)) => Some(n.to_string()),
        _ => None,
    })
}

#[derive(Debug, Deserialize)]
struct SentryUserDto {
    #[serde(deserialize_with = "deserialize_string_or_int")]
    id: String,
    name: Option<String>,
    username: Option<String>,
    email: Option<String>,
    #[serde(rename = "avatarUrl")]
    avatar_url: Option<String>,
}

#[derive(Debug, Deserialize)]
struct SentryOrgLinksDto {
    #[serde(rename = "regionUrl")]
    region_url: Option<String>,
    #[serde(rename = "organizationUrl")]
    organization_url: Option<String>,
}

#[derive(Debug, Deserialize)]
struct SentryOrgDto {
    slug: String,
    links: Option<SentryOrgLinksDto>,
}

#[derive(Debug, Deserialize)]
struct SentryProjectDto {
    slug: String,
}

#[derive(Debug, Deserialize)]
struct SentryIssueDto {
    #[serde(deserialize_with = "deserialize_string_or_int")]
    id: String,
    #[serde(rename = "shortId")]
    short_id: Option<String>,
    title: String,
    culprit: Option<String>,
    permalink: Option<String>,
    level: Option<String>,
    status: Option<String>,
    #[serde(default, deserialize_with = "deserialize_opt_string_or_int")]
    count: Option<String>,
    #[serde(rename = "userCount")]
    user_count: Option<u64>,
    #[serde(rename = "lastSeen")]
    last_seen: Option<String>,
    #[serde(rename = "firstSeen")]
    first_seen: Option<String>,
    project: Option<SentryProjectDto>,
}

#[async_trait]
impl ForgeAdapter for SentryAdapter {
    fn forge_kind(&self) -> ForgeKind {
        ForgeKind::Sentry
    }

    fn validate_hostname(&self, hostname: &str) -> Result<String, CoreError> {
        let (origin, pinned_org) = parse_sentry_host(hostname)?;
        Ok(match pinned_org {
            Some(org) => format!("{origin}/{org}"),
            None => origin,
        })
    }

    fn validate_token(&self, token: &str) -> Result<(), CoreError> {
        let trimmed = token.trim();
        if trimmed.is_empty() || trimmed.chars().any(|c| c.is_whitespace() || c.is_control()) {
            return Err(CoreError::validation(
                "Sentry auth token must be non-empty without whitespace or control characters",
            ));
        }
        Ok(())
    }

    async fn fetch_authenticated_user(
        &self,
        req: &AuthVerifyRequest,
        cancel: &CancellationToken,
    ) -> Result<AuthenticatedAccountInfo, CoreError> {
        let norm_host = self.validate_hostname(&req.hostname)?;
        let (api_base, pinned_org) = self.api_base_and_org(&norm_host)?;
        let headers = Self::build_headers(&req.auth)?;

        let me_url = ensure_trailing_slash(append_path_segments(&api_base, &["users", "me"])?);
        let orgs_url = ensure_trailing_slash(append_path_segments(&api_base, &["organizations"])?);

        let (me_res, orgs_res) = tokio::join!(
            self.http
                .send(Method::GET, me_url, headers.clone(), None, cancel),
            self.http.send(Method::GET, orgs_url, headers, None, cancel),
        );

        let me_resp = me_res?;
        if !me_resp.status().is_success() {
            return Err(classify_http_error(
                "Sentry",
                me_resp.status(),
                me_resp.headers(),
                None,
            ));
        }
        let user_dto: SentryUserDto = read_json_bounded(
            me_resp,
            MAX_METADATA_JSON_BYTES,
            "Sentry /users/me/",
            cancel,
        )
        .await?;

        let orgs_resp = orgs_res?;
        if !orgs_resp.status().is_success() {
            return Err(classify_http_error(
                "Sentry",
                orgs_resp.status(),
                orgs_resp.headers(),
                None,
            ));
        }
        let orgs: Vec<SentryOrgDto> = read_json_bounded(
            orgs_resp,
            MAX_METADATA_JSON_BYTES,
            "Sentry /organizations/",
            cancel,
        )
        .await?;

        if let Some(target_org) = pinned_org
            && !orgs
                .iter()
                .any(|o| o.slug.eq_ignore_ascii_case(&target_org))
        {
            return Err(CoreError::not_found(format!(
                "Sentry organization '{target_org}' not found or not accessible"
            )));
        }

        let login = non_empty(user_dto.username.as_deref())
            .or_else(|| non_empty(user_dto.email.as_deref()))
            .or_else(|| non_empty(user_dto.name.as_deref()))
            .unwrap_or_else(|| user_dto.id.clone());

        Ok(AuthenticatedAccountInfo {
            user: AuthenticatedUser {
                id: user_dto.id,
                login,
                name: non_empty(user_dto.name.as_deref()),
                avatar_url: user_dto.avatar_url.as_deref().and_then(parse_safe_web_url),
            },
            platform: PlatformKind::detect(&ForgeKind::Sentry, &norm_host),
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
        let (origin_str, _) = parse_sentry_host(&account.hostname)?;
        let default_origin =
            Url::parse(&origin_str).unwrap_or_else(|_| static_url("https://sentry.io"));
        let (api_base, pinned_org) = self.api_base_and_org(&account.hostname)?;
        let headers = Self::build_headers(auth_val)?;

        let orgs = self
            .fetch_organizations(&api_base, &headers, cancel)
            .await?;
        let selected_orgs: Vec<SentryOrgDto> = orgs
            .into_iter()
            .filter(|o| {
                pinned_org
                    .as_deref()
                    .is_none_or(|p| o.slug.eq_ignore_ascii_case(p))
            })
            .take(SENTRY_MAX_ORGS)
            .collect();

        let max_pages = if options.fetch_all_pages {
            options.max_pages.clamp(1, SENTRY_MAX_PAGES)
        } else {
            1
        };

        let mut all = Vec::new();
        let mut rate_limit_reset_at = None;

        for (idx, org) in selected_orgs.iter().enumerate() {
            let org_api_base = if self.api_base_override.is_none()
                && let Some(region_url) = org
                    .links
                    .as_ref()
                    .and_then(|l| l.region_url.as_deref())
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
            {
                validate_sentry_region_url(&api_base, region_url)?
            } else {
                api_base.clone()
            };

            let (mut org_items, rl) = self
                .list_org_issues(
                    account,
                    &default_origin,
                    org,
                    &org_api_base,
                    &headers,
                    options,
                    max_pages,
                    idx > 0,
                    cancel,
                )
                .await?;
            if rl.is_some() {
                rate_limit_reset_at = rl;
            }
            all.append(&mut org_items);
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
        // Done is strictly non-destructive LocalDismiss for Sentry (never auto-resolves
        // production issues); explicit remote resolution uses `resolve_notifications`.
        ActionOutcome::all_ok(notification_ids)
    }

    async fn mark_notifications_done(
        &self,
        _account: &Account,
        _auth_val: &ResolvedAuth,
        notifications: &[Notification],
        _cancel: &CancellationToken,
    ) -> Vec<ActionOutcome> {
        let ids: Vec<String> = notifications.iter().map(|n| n.id.clone()).collect();
        ActionOutcome::all_ok(&ids)
    }

    async fn resolve_notifications(
        &self,
        account: &Account,
        auth_val: &ResolvedAuth,
        notifications: &[Notification],
        cancel: &CancellationToken,
    ) -> Vec<ActionOutcome> {
        if notifications.is_empty() {
            return Vec::new();
        }
        let ids: Vec<String> = notifications.iter().map(|n| n.id.clone()).collect();
        let (default_api_base, pinned_org) = match self.api_base_and_org(&account.hostname) {
            Ok(v) => v,
            Err(e) => return ActionOutcome::all_failed(&ids, &e),
        };
        let mut headers = match Self::build_headers(auth_val) {
            Ok(h) => h,
            Err(e) => return ActionOutcome::all_failed(&ids, &e),
        };
        headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));

        let mut outcomes = Vec::with_capacity(notifications.len());
        for notif in notifications {
            if cancel.is_cancelled() {
                outcomes.push(ActionOutcome {
                    notification_id: notif.id.clone(),
                    result: Err(CoreError::cancelled()),
                });
                break;
            }
            let res = async {
                let meta = notif.forge_metadata.as_ref();
                let org_slug = meta
                    .and_then(|m| m.get("org_slug"))
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .or(pinned_org.as_deref())
                    .ok_or_else(|| {
                        CoreError::validation(
                            "Sentry resolve requires org_slug in notification metadata",
                        )
                    })?;

                let target_api_base = if let Some(region_base) = meta
                    .and_then(|m| m.get("region_base"))
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                {
                    let validated = validate_sentry_region_url(&default_api_base, region_base)?;
                    if self.api_base_override.is_some()
                        && ensure_same_origin(
                            &default_api_base,
                            &validated,
                            default_api_base.scheme() == "https",
                        )
                        .is_ok()
                    {
                        default_api_base.clone()
                    } else {
                        validated
                    }
                } else {
                    default_api_base.clone()
                };

                self.resolve_single_issue(&target_api_base, &headers, org_slug, &notif.id, cancel)
                    .await
            }
            .await;

            let was_cancelled = res.as_ref().is_err_and(CoreError::is_cancelled);
            outcomes.push(ActionOutcome {
                notification_id: notif.id.clone(),
                result: res,
            });
            if was_cancelled {
                break;
            }
        }
        outcomes
    }

    async fn unsubscribe(
        &self,
        _account: &Account,
        _auth_val: &ResolvedAuth,
        _notification_id: &str,
        _cancel: &CancellationToken,
    ) -> Result<(), CoreError> {
        Err(CoreError::unsupported(
            "Sentry does not support thread unsubscribe",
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
        let origin = parse_sentry_host(&account.hostname)
            .map_or_else(|_| "https://sentry.io".to_string(), |(o, _)| o);
        let mk_raw = |suffix: &str| Url::parse(&format!("{origin}{suffix}")).ok();
        let tokens = mk_raw("/settings/account/api/auth-tokens/");
        AccountWebUrls {
            profile: None,
            settings: tokens.clone(),
            issues: mk_raw("/issues/"),
            pull_requests: None,
            notifications: mk_raw("/issues/?query=is%3Aunresolved+assigned%3Ame"),
            pat_settings: tokens,
        }
    }
}

fn non_empty(s: Option<&str>) -> Option<String> {
    s.map(str::trim)
        .filter(|v| !v.is_empty())
        .map(ToString::to_string)
}

fn map_sentry_state(status: Option<&str>) -> Option<SubjectState> {
    match status?.trim().to_ascii_lowercase().as_str() {
        "unresolved" => Some(SubjectState::Open),
        "resolved" => Some(SubjectState::Resolved),
        "ignored" => Some(SubjectState::Closed),
        other => SubjectState::from_forge_str(other),
    }
}

fn sentry_level_color(level: &str) -> Option<String> {
    match level.to_ascii_lowercase().as_str() {
        "fatal" | "error" => Some("#e5534b".to_string()),
        "warning" => Some("#d29922".to_string()),
        "info" => Some("#539bf5".to_string()),
        _ => None,
    }
}

fn build_sentry_issue_fields(issue: &SentryIssueDto) -> Vec<IssueField> {
    let mut fields = Vec::new();
    if let Some(level) = non_empty(issue.level.as_deref()) {
        let fill_color = sentry_level_color(&level);
        fields.push(IssueField {
            name: "Level".to_string(),
            value: level,
            fill_color,
        });
    }
    if let Some(count) = non_empty(issue.count.as_deref()) {
        fields.push(IssueField {
            name: "Events".to_string(),
            value: count,
            fill_color: None,
        });
    }
    if let Some(user_count) = issue.user_count {
        fields.push(IssueField {
            name: "Users".to_string(),
            value: user_count.to_string(),
            fill_color: None,
        });
    }
    if let Some(culprit) = non_empty(issue.culprit.as_deref()) {
        fields.push(IssueField {
            name: "Culprit".to_string(),
            value: culprit,
            fill_color: None,
        });
    }
    fields
}

fn sentry_level_urgency(level: Option<&str>) -> Urgency {
    match level.map(str::trim).map(str::to_ascii_lowercase).as_deref() {
        Some("fatal") => Urgency::Urgent,
        Some("warning" | "warn") => Urgency::Normal,
        Some("info" | "debug") => Urgency::Low,
        // "error" and unrecognized levels default to High urgency
        _ => Urgency::High,
    }
}

fn transform_sentry_issue(
    account: &Account,
    default_origin: &Url,
    org: &SentryOrgDto,
    org_api_base: &Url,
    issue: SentryIssueDto,
) -> Notification {
    let unread = issue
        .status
        .as_deref()
        .is_some_and(|s| s.eq_ignore_ascii_case("unresolved"));
    let updated_at = issue
        .last_seen
        .as_deref()
        .or(issue.first_seen.as_deref())
        .map_or(DateTime::<Utc>::UNIX_EPOCH, parse_rfc3339_or_epoch);

    let mut subject = Subject::base(issue.title.clone(), SubjectType::Alert, None, None);
    subject.key = non_empty(issue.short_id.as_deref());
    subject.html_url = issue.permalink.as_deref().and_then(parse_safe_web_url);
    subject.state = map_sentry_state(issue.status.as_deref());
    subject.urgency = Some(sentry_level_urgency(issue.level.as_deref()));
    subject.excerpt = non_empty(issue.culprit.as_deref());
    subject.issue_fields = build_sentry_issue_fields(&issue);
    subject.enriched = true;

    let project_slug = issue
        .project
        .as_ref()
        .map(|p| p.slug.trim())
        .filter(|s| !s.is_empty())
        .unwrap_or("sentry");

    let repo_url = org
        .links
        .as_ref()
        .and_then(|l| l.organization_url.as_deref())
        .and_then(parse_safe_web_url)
        .or_else(|| {
            append_path_segments(
                default_origin,
                &["organizations", &org.slug, "projects", project_slug],
            )
            .ok()
        })
        .unwrap_or_else(|| default_origin.clone());

    let repository = Repository {
        name: project_slug.to_string(),
        full_name: format!("{}/{project_slug}", org.slug),
        html_url: repo_url,
        owner: RepositoryOwner {
            login: org.slug.clone(),
            avatar_url: None,
            user_type: UserType::Organization,
        },
        kind: ContainerKind::Project,
    };

    Notification {
        id: issue.id,
        account_id: account.id.clone(),
        forge: ForgeKind::Sentry,
        unread,
        updated_at,
        reason: NotificationReason::Alert,
        subject,
        repository,
        order: 0,
        forge_metadata: Some(json!({
            "org_slug": org.slug,
            "region_base": org_api_base.as_str(),
        })),
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used)]
    use super::*;

    #[test]
    fn parses_sentry_hosts_and_optional_org() {
        assert_eq!(
            parse_sentry_host("").expect("empty"),
            ("https://sentry.io".to_string(), None)
        );
        assert_eq!(
            parse_sentry_host("de.sentry.io").expect("de"),
            ("https://de.sentry.io".to_string(), None)
        );
        assert_eq!(
            parse_sentry_host("sentry.io/acme").expect("pinned"),
            ("https://sentry.io".to_string(), Some("acme".to_string()))
        );
        assert_eq!(
            parse_sentry_host("https://sentry.corp.com/platform/").expect("self-hosted org"),
            (
                "https://sentry.corp.com".to_string(),
                Some("platform".to_string())
            )
        );
        assert!(parse_sentry_host("https://sentry.corp.com/a/b").is_err());
        assert!(parse_sentry_host("https://user:pass@sentry.io").is_err());
    }

    #[test]
    fn region_url_ssrf_guard_allows_sentry_cloud_and_blocks_evil_hosts() {
        let base = Url::parse("https://sentry.io/api/0/").expect("base");
        assert_eq!(
            validate_sentry_region_url(&base, "https://us.sentry.io")
                .expect("us")
                .as_str(),
            "https://us.sentry.io/api/0/"
        );
        assert_eq!(
            validate_sentry_region_url(&base, "https://de.sentry.io")
                .expect("de")
                .as_str(),
            "https://de.sentry.io/api/0/"
        );
        assert!(validate_sentry_region_url(&base, "http://us.sentry.io").is_err());
        assert!(validate_sentry_region_url(&base, "https://evil.invalid").is_err());
        assert!(validate_sentry_region_url(&base, "https://sentry.io.evil.invalid").is_err());
        assert!(validate_sentry_region_url(&base, "https://u:p@us.sentry.io").is_err());
    }
}
