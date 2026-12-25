//! Gerrit Code Review Adapter (Attention Set REST API).
//!
//! Supports context-path deployments (e.g. `https://gerrit.corp.com/r`), HTTP Basic Auth
//! (Gerrit HTTP password / 3.13 auth token) and Bearer OAuth2 tokens, mandatory XSSI
//! `)]}'\n` prefix stripping on all JSON responses, Gerrit UTC nanosecond timestamp parsing,
//! `_more_changes` offset pagination, and Attention Set removal via
//! `POST /a/changes/{id}/attention/self/delete`.

use std::collections::HashMap;
use std::fmt::Write as _;

use async_trait::async_trait;
use chrono::{DateTime, NaiveDateTime, Utc};
use forgecue_models::{
    Account, AuthenticatedUser, ContainerKind, CoreError, ErrorKind, ForgeKind, Notification,
    NotificationReason, NotificationUser, PlatformKind, Repository, RepositoryOwner,
    ReviewRequestType, Subject, SubjectState, SubjectType, UserType,
};
use reqwest::header::{ACCEPT, CONTENT_TYPE, HeaderMap, HeaderValue};
use reqwest::{Method, Response};
use secrecy::ExposeSecret;
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::json;
use tokio_util::sync::CancellationToken;
use url::Url;

use crate::http::{
    ForgeHttpClient, MAX_LIST_JSON_BYTES, MAX_METADATA_JSON_BYTES, append_path_segments,
    build_basic_auth_header_value, classify_http_error, insert_auth_header, normalize_base_url,
    normalize_service_base_url, parse_exhausted_rate_limit_reset, parse_safe_web_url,
    read_bytes_bounded, static_url, strip_gerrit_xssi_prefix, validate_path_segment,
};
use crate::traits::{
    AccountWebUrls, ActionOutcome, AuthVerifyRequest, AuthenticatedAccountInfo, ForgeAdapter,
    ListNotificationsOptions, ListNotificationsOutcome, ResolvedAuth, UrlResolveIntent,
};

const GERRIT_PAGE_SIZE: usize = 50;
const GERRIT_DEFAULT_MAX_PAGES: u32 = 50;
const GERRIT_FALLBACK_ORIGIN: &str = "https://gerrit-review.googlesource.com";
const GERRIT_ATTENTION_DELETE_REASON: &str = "Removed from attention set in ForgeCue";

/// Gerrit Code Review adapter (`/a/`).
#[derive(Debug, Clone)]
pub struct GerritAdapter {
    http: ForgeHttpClient,
    api_base_override: Option<Url>,
}

impl GerritAdapter {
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
        let normalized = normalize_service_base_url(hostname, "Gerrit")?;
        Url::parse(&format!("{normalized}/"))
            .map_err(|e| CoreError::validation(format!("invalid Gerrit base URL: {e}")))
    }

    fn build_headers(auth: &ResolvedAuth) -> Result<HeaderMap, CoreError> {
        let auth_value = match auth {
            ResolvedAuth::Basic { username, token } => {
                build_basic_auth_header_value(username, token.expose_secret(), "Gerrit")?
            }
            ResolvedAuth::Token(secret) => {
                let token = secret.expose_secret().trim();
                validate_gerrit_token(token)?;
                format!("Bearer {token}")
            }
            _ => {
                return Err(CoreError::validation(
                    "Gerrit requires HTTP Basic credentials (username + token) or a Bearer token",
                ));
            }
        };

        let mut headers = HeaderMap::new();
        headers.insert(ACCEPT, HeaderValue::from_static("application/json"));
        insert_auth_header(&mut headers, &auth_value)?;
        Ok(headers)
    }

    async fn remove_from_attention_set(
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
        let mut headers = match Self::build_headers(auth_val) {
            Ok(h) => h,
            Err(e) => return ActionOutcome::all_failed(notification_ids, &e),
        };
        headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));

        let body = match serde_json::to_vec(&json!({
            "reason": GERRIT_ATTENTION_DELETE_REASON,
            "notify": "NONE",
        })) {
            Ok(b) => b,
            Err(e) => {
                let err = CoreError::new(
                    ErrorKind::Unknown,
                    format!("serialize Gerrit attention delete body: {e}"),
                );
                return ActionOutcome::all_failed(notification_ids, &err);
            }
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
                let clean_id = validate_path_segment(id)?;
                let url = append_path_segments(
                    &base,
                    &["a", "changes", clean_id, "attention", "self", "delete"],
                )?;
                let resp = self
                    .http
                    .send(
                        Method::POST,
                        url,
                        headers.clone(),
                        Some(body.clone()),
                        cancel,
                    )
                    .await?;
                if !resp.status().is_success() {
                    return Err(classify_http_error(
                        "Gerrit",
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
}

fn validate_gerrit_token(token: &str) -> Result<(), CoreError> {
    let trimmed = token.trim();
    if trimmed.is_empty() || trimmed.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(CoreError::validation(
            "Gerrit token must be non-empty without whitespace or control characters",
        ));
    }
    Ok(())
}

/// Read a bounded Gerrit HTTP response, stripping any XSSI `)]}'\n` prefix before JSON decoding.
async fn read_gerrit_json_bounded<T: DeserializeOwned>(
    resp: Response,
    max_bytes: usize,
    label: &str,
    cancel: &CancellationToken,
) -> Result<T, CoreError> {
    let bytes = read_bytes_bounded(resp, max_bytes, label, cancel).await?;
    let stripped = strip_gerrit_xssi_prefix(&bytes);
    serde_json::from_slice(stripped).map_err(|e| {
        CoreError::new(
            ErrorKind::Unknown,
            format!("invalid {label} JSON payload: {e}"),
        )
    })
}

/// Parse Gerrit UTC timestamps (`"YYYY-MM-DD HH:MM:SS.fffffffff"`), falling back to RFC 3339
/// and finally `UNIX_EPOCH`.
pub fn parse_gerrit_timestamp(raw: &str) -> DateTime<Utc> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return DateTime::<Utc>::UNIX_EPOCH;
    }
    if let Ok(naive) = NaiveDateTime::parse_from_str(trimmed, "%Y-%m-%d %H:%M:%S%.f") {
        return naive.and_utc();
    }
    if let Ok(dt) = DateTime::parse_from_rfc3339(trimmed) {
        return dt.with_timezone(&Utc);
    }
    DateTime::<Utc>::UNIX_EPOCH
}

#[derive(Debug, Deserialize)]
struct GerritAccountInfoDto {
    #[serde(rename = "_account_id", default)]
    account_id: Option<i64>,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    display_name: Option<String>,
    #[serde(default)]
    username: Option<String>,
    #[serde(default)]
    email: Option<String>,
    #[serde(default)]
    avatars: Vec<GerritAvatarInfoDto>,
}

#[derive(Debug, Deserialize)]
struct GerritAvatarInfoDto {
    url: String,
    #[serde(default)]
    height: u32,
    #[serde(default)]
    width: u32,
}

#[derive(Debug, Deserialize)]
struct GerritChangeInfoDto {
    id: String,
    project: String,
    #[serde(default)]
    branch: Option<String>,
    subject: String,
    #[serde(default)]
    status: Option<String>,
    #[serde(default)]
    updated: Option<String>,
    #[serde(default)]
    created: Option<String>,
    #[serde(rename = "_number")]
    number: u64,
    #[serde(default)]
    work_in_progress: Option<bool>,
    #[serde(default)]
    submittable: Option<bool>,
    #[serde(default)]
    total_comment_count: Option<u32>,
    #[serde(default)]
    current_revision: Option<String>,
    #[serde(default)]
    owner: Option<GerritAccountInfoDto>,
    #[serde(default)]
    attention_set: HashMap<String, GerritAttentionSetEntryDto>,
    #[serde(rename = "_more_changes", default)]
    more_changes: Option<bool>,
}

#[derive(Debug, Deserialize)]
struct GerritAttentionSetEntryDto {
    #[serde(default)]
    last_update: Option<String>,
    #[serde(default)]
    reason: Option<String>,
    #[serde(default)]
    reason_account: Option<GerritAccountInfoDto>,
}

#[async_trait]
impl ForgeAdapter for GerritAdapter {
    fn forge_kind(&self) -> ForgeKind {
        ForgeKind::Gerrit
    }

    fn validate_hostname(&self, hostname: &str) -> Result<String, CoreError> {
        normalize_service_base_url(hostname, "Gerrit")
    }

    fn validate_token(&self, token: &str) -> Result<(), CoreError> {
        validate_gerrit_token(token)
    }

    async fn fetch_authenticated_user(
        &self,
        req: &AuthVerifyRequest,
        cancel: &CancellationToken,
    ) -> Result<AuthenticatedAccountInfo, CoreError> {
        let normalized = self.validate_hostname(&req.hostname)?;
        let base = self.api_base_url(&normalized)?;
        let headers = Self::build_headers(&req.auth)?;

        let self_url = append_path_segments(&base, &["a", "accounts", "self"])?;
        let ver_url = append_path_segments(&base, &["a", "config", "server", "version"])?;

        let (self_res, ver_res) = tokio::join!(
            self.http
                .send(Method::GET, self_url, headers.clone(), None, cancel),
            self.http.send(Method::GET, ver_url, headers, None, cancel),
        );

        let self_resp = self_res?;
        if !self_resp.status().is_success() {
            return Err(classify_http_error(
                "Gerrit",
                self_resp.status(),
                self_resp.headers(),
                None,
            ));
        }

        let account_dto: GerritAccountInfoDto = read_gerrit_json_bounded(
            self_resp,
            MAX_METADATA_JSON_BYTES,
            "Gerrit /a/accounts/self",
            cancel,
        )
        .await?;

        let version = match ver_res {
            Ok(r) if r.status().is_success() => read_gerrit_json_bounded::<String>(
                r,
                MAX_METADATA_JSON_BYTES,
                "Gerrit /a/config/server/version",
                cancel,
            )
            .await
            .ok()
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty()),
            _ => None,
        };

        let id = account_dto
            .account_id
            .map(|n| n.to_string())
            .or_else(|| {
                account_dto
                    .username
                    .clone()
                    .filter(|s| !s.trim().is_empty())
            })
            .or_else(|| account_dto.email.clone().filter(|s| !s.trim().is_empty()))
            .unwrap_or_else(|| "self".to_string());

        let login = account_dto
            .username
            .filter(|s| !s.trim().is_empty())
            .or_else(|| account_dto.email.filter(|s| !s.trim().is_empty()))
            .or_else(|| {
                account_dto
                    .display_name
                    .clone()
                    .filter(|s| !s.trim().is_empty())
            })
            .or_else(|| account_dto.name.clone().filter(|s| !s.trim().is_empty()))
            .unwrap_or_else(|| id.clone());

        let name = account_dto
            .display_name
            .filter(|s| !s.trim().is_empty())
            .or_else(|| account_dto.name.filter(|s| !s.trim().is_empty()));

        let avatar_url = pick_best_gerrit_avatar(&account_dto.avatars);

        Ok(AuthenticatedAccountInfo {
            user: AuthenticatedUser {
                id,
                login,
                name,
                avatar_url,
            },
            platform: PlatformKind::Gerrit,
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
            options.max_pages.clamp(1, GERRIT_DEFAULT_MAX_PAGES)
        } else {
            1
        };

        let mut all = Vec::new();
        let mut start: usize = 0;
        let mut rate_limit_reset_at: Option<DateTime<Utc>> = None;

        for page in 1..=max_pages {
            let url = build_gerrit_changes_url(&base, start)?;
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
                let mut err = classify_http_error("Gerrit", resp.status(), &resp_headers, None);
                if page > 1 {
                    err = err.with_page_error(true);
                }
                return Err(err);
            }

            let batch: Vec<GerritChangeInfoDto> = match read_gerrit_json_bounded(
                resp,
                MAX_LIST_JSON_BYTES,
                "Gerrit /a/changes",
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

            let batch_len = batch.len();
            let more_changes = batch.last().and_then(|c| c.more_changes).unwrap_or(false);

            for change in batch {
                all.push(transform_gerrit_change(account, change));
            }

            start = start.saturating_add(batch_len);
            if !(options.fetch_all_pages && page < max_pages && more_changes && batch_len > 0) {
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
        account: &Account,
        auth_val: &ResolvedAuth,
        notification_ids: &[String],
        cancel: &CancellationToken,
    ) -> Vec<ActionOutcome> {
        self.remove_from_attention_set(account, auth_val, notification_ids, cancel)
            .await
    }

    async fn mark_as_done(
        &self,
        account: &Account,
        auth_val: &ResolvedAuth,
        notification_ids: &[String],
        cancel: &CancellationToken,
    ) -> Vec<ActionOutcome> {
        self.remove_from_attention_set(account, auth_val, notification_ids, cancel)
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
            "Gerrit does not support thread unsubscribe",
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
        let base_str = normalize_service_base_url(&account.hostname, "Gerrit")
            .unwrap_or_else(|_| GERRIT_FALLBACK_ORIGIN.to_string());
        let base_url = Url::parse(&format!("{base_str}/"))
            .unwrap_or_else(|_| static_url(GERRIT_FALLBACK_ORIGIN));

        let dashboard = append_path_segments(&base_url, &["dashboard", "self"])
            .unwrap_or_else(|_| base_url.clone());
        let settings = Url::parse(&format!("{base_str}/settings/#HTTPCredentials"))
            .unwrap_or_else(|_| base_url.clone());

        AccountWebUrls {
            profile: Some(dashboard.clone()),
            settings: Some(settings.clone()),
            issues: None,
            pull_requests: Some(dashboard.clone()),
            notifications: Some(dashboard),
            pat_settings: Some(settings),
        }
    }
}

fn build_gerrit_changes_url(base: &Url, start: usize) -> Result<Url, CoreError> {
    let mut url = base
        .join("a/changes/")
        .map_err(|e| CoreError::validation(format!("invalid Gerrit /a/changes URL: {e}")))?;
    {
        let mut qp = url.query_pairs_mut();
        qp.append_pair("q", "attention:self is:open");
        qp.append_pair("o", "DETAILED_ACCOUNTS");
        qp.append_pair("o", "CURRENT_REVISION");
        qp.append_pair("o", "SUBMITTABLE");
        qp.append_pair("n", &GERRIT_PAGE_SIZE.to_string());
        qp.append_pair("S", &start.to_string());
    }
    Ok(url)
}

fn pick_best_gerrit_avatar(avatars: &[GerritAvatarInfoDto]) -> Option<Url> {
    avatars
        .iter()
        .filter_map(|a| {
            let url = parse_safe_web_url(&a.url)?;
            let size = a.height.max(a.width);
            Some((size, a.height, a.width, url))
        })
        .max_by_key(|(size, h, w, _)| (*size, *h, *w))
        .map(|(_, _, _, url)| url)
}

fn gerrit_account_to_user(dto: &GerritAccountInfoDto) -> NotificationUser {
    let login = dto
        .username
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .or_else(|| dto.email.as_deref().filter(|s| !s.trim().is_empty()))
        .or_else(|| dto.display_name.as_deref().filter(|s| !s.trim().is_empty()))
        .or_else(|| dto.name.as_deref().filter(|s| !s.trim().is_empty()))
        .map(ToString::to_string)
        .or_else(|| dto.account_id.map(|id| id.to_string()))
        .unwrap_or_else(|| "unknown".to_string());

    let name = dto
        .display_name
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .or_else(|| dto.name.as_deref().filter(|s| !s.trim().is_empty()))
        .map(ToString::to_string);

    let user_type = UserType::infer_from_login(&login, None);
    NotificationUser {
        login,
        name,
        avatar_url: pick_best_gerrit_avatar(&dto.avatars),
        html_url: None,
        user_type,
    }
}

fn percent_encode_gerrit_project(project: &str) -> String {
    let mut out = String::with_capacity(project.len());
    for byte in project.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(char::from(byte));
        } else {
            let _ = write!(out, "%{byte:02X}");
        }
    }
    out
}

fn build_gerrit_change_web_url(web_base: &Url, project: &str, number: u64) -> Option<Url> {
    let num_str = number.to_string();
    let mut segs: Vec<&str> = Vec::new();
    segs.push("c");
    for part in project.split('/').filter(|s| !s.is_empty()) {
        segs.push(part);
    }
    segs.push("+");
    segs.push(&num_str);
    append_path_segments(web_base, &segs)
        .ok()
        .and_then(|u| parse_safe_web_url(u.as_str()))
}

fn transform_gerrit_change(account: &Account, change: GerritChangeInfoDto) -> Notification {
    let base_str = normalize_service_base_url(&account.hostname, "Gerrit")
        .unwrap_or_else(|_| GERRIT_FALLBACK_ORIGIN.to_string());
    let web_base =
        Url::parse(&format!("{base_str}/")).unwrap_or_else(|_| static_url(GERRIT_FALLBACK_ORIGIN));

    let project_name = change
        .project
        .rsplit('/')
        .find(|s| !s.is_empty())
        .unwrap_or(&change.project)
        .to_string();
    let owner_login = change
        .project
        .split_once('/')
        .map_or("gerrit", |(first, _)| first)
        .to_string();

    let encoded_project = percent_encode_gerrit_project(&change.project);
    let repo_url = parse_safe_web_url(&format!("{base_str}/q/project:{encoded_project}"))
        .unwrap_or_else(|| web_base.clone());

    let repository = Repository {
        name: project_name,
        full_name: change.project.clone(),
        html_url: repo_url,
        owner: RepositoryOwner {
            login: owner_login,
            avatar_url: None,
            user_type: UserType::Organization,
        },
        kind: ContainerKind::Project,
    };

    let state = if change.work_in_progress == Some(true) {
        SubjectState::Draft
    } else {
        match change
            .status
            .as_deref()
            .map(str::to_ascii_uppercase)
            .as_deref()
        {
            Some("MERGED") => SubjectState::Merged,
            Some("ABANDONED") => SubjectState::Closed,
            _ => SubjectState::Open,
        }
    };

    let author = change.owner.as_ref().map(gerrit_account_to_user);
    let self_attention = change.attention_set.get(&account.user.id);
    let attention_actor = self_attention
        .and_then(|entry| entry.reason_account.as_ref())
        .map(gerrit_account_to_user);

    let mut subject = Subject::base(change.subject, SubjectType::ChangeList, None, None);
    subject.number = Some(change.number);
    subject.state = Some(state);
    subject.html_url = build_gerrit_change_web_url(&web_base, &change.project, change.number);
    subject.commit_sha = change.current_revision;
    subject.review_requested = vec![ReviewRequestType::Direct];
    subject.author.clone_from(&author);
    subject.user = attention_actor.or(author);
    subject.excerpt = self_attention
        .and_then(|e| e.reason.as_deref())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string);
    subject.comment_count = change.total_comment_count;
    subject.enriched = true;

    let ts_raw = change
        .updated
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .or_else(|| {
            self_attention
                .and_then(|e| e.last_update.as_deref())
                .filter(|s| !s.trim().is_empty())
        })
        .or_else(|| change.created.as_deref().filter(|s| !s.trim().is_empty()))
        .unwrap_or("");

    let metadata = json!({
        "change_id": change.id,
        "project": change.project,
        "branch": change.branch,
        "submittable": change.submittable,
        "attention_reason": self_attention.and_then(|e| e.reason.clone()),
    });

    Notification {
        id: change.number.to_string(),
        account_id: account.id.clone(),
        forge: ForgeKind::Gerrit,
        unread: true,
        updated_at: parse_gerrit_timestamp(ts_raw),
        reason: NotificationReason::AttentionRequested,
        subject,
        repository,
        order: 0,
        forge_metadata: Some(metadata),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Timelike as _;

    #[test]
    fn parses_gerrit_nanosecond_and_rfc3339_timestamps() {
        let dt = parse_gerrit_timestamp("2026-12-24 10:15:30.123456789");
        assert_eq!(
            dt.format("%Y-%m-%d %H:%M:%S").to_string(),
            "2026-12-24 10:15:30"
        );
        assert_eq!(dt.nanosecond(), 123_456_789);

        let no_frac = parse_gerrit_timestamp("2026-12-24 10:15:30");
        assert_eq!(no_frac.nanosecond(), 0);

        let rfc = parse_gerrit_timestamp("2026-12-24T10:15:30Z");
        assert_eq!(rfc, no_frac);

        assert_eq!(
            parse_gerrit_timestamp("not-a-date"),
            DateTime::<Utc>::UNIX_EPOCH
        );
        assert_eq!(parse_gerrit_timestamp(""), DateTime::<Utc>::UNIX_EPOCH);
    }

    #[test]
    fn gerrit_context_path_change_and_project_urls() {
        let base = Url::parse("https://gerrit.corp.com/r/").expect("url");
        let change_url = build_gerrit_change_web_url(&base, "platform/frameworks/base", 1756)
            .expect("change url");
        assert_eq!(
            change_url.as_str(),
            "https://gerrit.corp.com/r/c/platform/frameworks/base/+/1756"
        );
        assert_eq!(
            percent_encode_gerrit_project("platform/frameworks/base"),
            "platform%2Fframeworks%2Fbase"
        );
    }
}
