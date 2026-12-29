//! GitHub REST DTOs, paginated sync, notification transformation, and thread mutations.

use std::sync::Arc;

use chrono::{DateTime, Utc};
use forgecue_models::{
    Account, AuthMethod, ContainerKind, CoreError, ForgeKind, Notification, NotificationReason,
    Repository, RepositoryOwner, Subject, SubjectType, UserType,
};
use reqwest::header::{
    ACCEPT, ETAG, HeaderMap, HeaderValue, IF_MODIFIED_SINCE, IF_NONE_MATCH, LAST_MODIFIED,
};
use reqwest::{Method, StatusCode};
use secrecy::{ExposeSecret, SecretString};
use serde::Deserialize;
use serde_json::Value;
use tokio::sync::Semaphore;
use tokio::task::JoinSet;
use tokio_util::sync::CancellationToken;
use tracing::warn;
use url::Url;

use super::GitHubAdapter;
use crate::http::{
    ForgeHttpClient, MAX_ERROR_JSON_BYTES, MAX_LIST_JSON_BYTES, MAX_METADATA_JSON_BYTES,
    append_path_segments, classify_http_error, ensure_same_origin, extract_trailing_number,
    insert_auth_header, insert_header, parse_exhausted_rate_limit_reset,
    parse_next_link_header_with_base, parse_poll_interval_secs, parse_rfc3339_or_epoch,
    parse_safe_web_url, read_error_json_or_cancel, read_json_bounded, static_url,
};
use crate::traits::{
    ActionOutcome, ListNotificationsOptions, ListNotificationsOutcome, ResolvedAuth,
};

const GITHUB_PAGE_SIZE: usize = 50;
pub(super) const MAX_CONCURRENT_GITHUB_REQUESTS: usize = 6;

#[derive(Debug, Deserialize)]
pub(super) struct GitHubUserDto {
    pub id: u64,
    pub login: String,
    pub name: Option<String>,
    pub avatar_url: Option<String>,
}

#[derive(Debug, Deserialize)]
pub(super) struct GitHubNotificationDto {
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
pub(super) struct GitHubApiErrorBody {
    pub message: Option<String>,
}

/// Extract ONLY the directive before the first `;` from `x-github-sso` (never persists/opens SSO URLs).
pub fn parse_sso_directive(headers: &HeaderMap) -> Option<String> {
    let raw = headers.get("x-github-sso")?.to_str().ok()?;
    let directive = raw.split(';').next()?.trim().to_ascii_lowercase();
    (!directive.is_empty()).then_some(directive)
}

impl GitHubAdapter {
    pub(super) async fn follow_json(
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
        read_json_bounded(resp, MAX_METADATA_JSON_BYTES, "GitHub resource", cancel).await
    }

    pub(super) async fn list_notifications_impl(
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
            if page_num > 1
                && let Err(err) = ensure_same_origin(&rest_base, &url, require_https)
            {
                return Err(err.with_page_error(true));
            }

            let mut headers = HeaderMap::new();
            headers.insert(
                ACCEPT,
                HeaderValue::from_static("application/vnd.github+json"),
            );
            insert_auth_header(&mut headers, auth_header.expose_secret())?;

            // Conditional headers apply strictly to page 1; drop corrupt cached validators with warning.
            if page_num == 1 {
                if let Some(etag) = &options.if_none_match
                    && insert_header(&mut headers, IF_NONE_MATCH, etag).is_err()
                {
                    warn!("ignoring malformed cached ETag validator");
                }
                if let Some(lm) = &options.if_modified_since
                    && insert_header(&mut headers, IF_MODIFIED_SINCE, lm).is_err()
                {
                    warn!("ignoring malformed cached Last-Modified validator");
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
                let reason = read_error_json_or_cancel::<GitHubApiErrorBody>(
                    resp,
                    MAX_ERROR_JSON_BYTES,
                    "GitHub error",
                    cancel,
                )
                .await?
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

            let items: Vec<GitHubNotificationDto> =
                match read_json_bounded(resp, MAX_LIST_JSON_BYTES, "GitHub notifications", cancel)
                    .await
                {
                    Ok(v) => v,
                    Err(err) => {
                        return Err(if page_num > 1 {
                            err.with_page_error(true)
                        } else {
                            err
                        });
                    }
                };

            for dto in items {
                all_notifications.push(transform_github_notification(account, dto));
            }

            if options.fetch_all_pages && page_num < options.max_pages {
                next_url = parse_next_link_header_with_base(&resp_headers, Some(&rest_base));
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

    pub(super) async fn mutate_threads(
        &self,
        account: &Account,
        auth_val: &ResolvedAuth,
        notification_ids: &[String],
        method: Method,
        cancel: &CancellationToken,
    ) -> Vec<ActionOutcome> {
        if notification_ids.is_empty() {
            return Vec::new();
        }
        let auth_header = match self
            .resolve_auth_header(&account.hostname, Some(&account.user.id), auth_val, cancel)
            .await
        {
            Ok(h) => h,
            Err(e) => return ActionOutcome::all_failed(notification_ids, &e),
        };
        let rest_base = match self.rest_base_url(&account.hostname) {
            Ok(u) => u,
            Err(e) => return ActionOutcome::all_failed(notification_ids, &e),
        };

        let semaphore = Arc::new(Semaphore::new(MAX_CONCURRENT_GITHUB_REQUESTS));
        let mut join_set: JoinSet<(usize, ActionOutcome)> = JoinSet::new();
        let mut slots: Vec<Option<ActionOutcome>> = vec![None; notification_ids.len()];

        for (idx, id) in notification_ids.iter().enumerate() {
            if cancel.is_cancelled() {
                slots[idx] = Some(ActionOutcome {
                    notification_id: id.clone(),
                    result: Err(CoreError::cancelled()),
                });
                break;
            }
            let permit = tokio::select! {
                () = cancel.cancelled() => {
                    slots[idx] = Some(ActionOutcome {
                        notification_id: id.clone(),
                        result: Err(CoreError::cancelled()),
                    });
                    break;
                }
                acquired = Arc::clone(&semaphore).acquire_owned() => match acquired {
                    Ok(p) => p,
                    Err(_) => break,
                },
            };

            let http = self.http.clone();
            let rest_base = rest_base.clone();
            let auth_header = auth_header.clone();
            let method = method.clone();
            let id = id.clone();
            let task_cancel = cancel.clone();
            join_set.spawn(async move {
                let _permit = permit;
                let res = mutate_single_thread(
                    &http,
                    &rest_base,
                    &auth_header,
                    &method,
                    &id,
                    &task_cancel,
                )
                .await;
                (
                    idx,
                    ActionOutcome {
                        notification_id: id,
                        result: res,
                    },
                )
            });
        }

        while let Some(joined) = join_set.join_next().await {
            if let Ok((idx, outcome)) = joined {
                slots[idx] = Some(outcome);
            }
        }

        slots.into_iter().flatten().collect()
    }
}

async fn mutate_single_thread(
    http: &ForgeHttpClient,
    rest_base: &Url,
    auth_header: &SecretString,
    method: &Method,
    id: &str,
    cancel: &CancellationToken,
) -> Result<(), CoreError> {
    let url = append_path_segments(rest_base, &["notifications", "threads", id])?;
    let mut headers = HeaderMap::new();
    headers.insert(
        ACCEPT,
        HeaderValue::from_static("application/vnd.github+json"),
    );
    insert_auth_header(&mut headers, auth_header.expose_secret())?;
    let resp = http
        .send(method.clone(), url, headers, None, cancel)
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

fn transform_github_notification(account: &Account, dto: GitHubNotificationDto) -> Notification {
    let updated_at = parse_rfc3339_or_epoch(&dto.updated_at);
    let subject_type = SubjectType::from_forge_str(&dto.subject.subject_type);
    let api_url = dto.subject.url.as_deref().and_then(parse_safe_web_url);
    let latest_comment_api_url = dto
        .subject
        .latest_comment_url
        .as_deref()
        .and_then(parse_safe_web_url);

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
    ) && let Some(num) = subject.api_url.as_ref().and_then(extract_trailing_number)
    {
        subject.number = Some(num);
    }

    let fallback_repo_url = Url::parse(&format!(
        "{}/{}",
        account.origin_url(),
        dto.repository.full_name
    ))
    .unwrap_or_else(|_| static_url("https://github.com"));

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
            html_url: parse_safe_web_url(&dto.repository.html_url).unwrap_or(fallback_repo_url),
            owner: RepositoryOwner {
                login: dto.repository.owner.login,
                avatar_url: dto
                    .repository
                    .owner
                    .avatar_url
                    .as_deref()
                    .and_then(parse_safe_web_url),
                user_type: UserType::parse_forge_type(
                    dto.repository.owner.user_type.as_deref().unwrap_or("User"),
                ),
            },
            kind: ContainerKind::Repository,
        },
        order: 0,
        forge_metadata: None,
    }
}
