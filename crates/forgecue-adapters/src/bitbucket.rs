//! Bitbucket Cloud Forge Adapter via Atlassian GraphQL Gateway.
//!
//! Improvements over upstream Gitify v8.4.0 (documented in `docs/FEATURE_PARITY.md`):
//! - Proper HTTP & GraphQL error classification (upstream mapped all to `UNKNOWN`)
//! - Strict SSRF/origin validation on `follow_url` and RFC 7617 Basic Auth validation
//! - Chunked native GraphQL batch `MarkAsRead` (`markNotificationsByIdsAsRead(ids: [...])`)
//! - Loop-guarded cursor pagination (`endCursor` / `hasNextPage`)
//! - Bounded JSON decoding and safe web URL validation

use std::collections::HashSet;

use async_trait::async_trait;
use base64::Engine as _;
use chrono::{DateTime, Utc};
use forgecue_models::{
    Account, AuthenticatedUser, ContainerKind, CoreError, ErrorKind, ForgeKind, Notification,
    NotificationReason, NotificationUser, PlatformKind, Repository, RepositoryOwner, Subject,
    SubjectType, UserType,
};
use reqwest::Method;
use reqwest::header::{ACCEPT, CACHE_CONTROL, CONTENT_TYPE, HeaderMap, HeaderValue};
use secrecy::ExposeSecret;
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;
use url::Url;

use crate::http::{
    ForgeHttpClient, MAX_LIST_JSON_BYTES, MAX_METADATA_JSON_BYTES, classify_http_error,
    ensure_same_origin, insert_auth_header, parse_exhausted_rate_limit_reset,
    parse_rfc3339_or_epoch, parse_safe_web_url, read_json_bounded, sanitize_remote_message,
    static_url,
};
use crate::traits::{
    AccountWebUrls, ActionOutcome, AuthVerifyRequest, AuthenticatedAccountInfo, ForgeAdapter,
    ListNotificationsOptions, ListNotificationsOutcome, ResolvedAuth, UrlResolveIntent,
};

const ATLASSIAN_GRAPHQL_URL: &str = "https://api.atlassian.com/graphql";
const BITBUCKET_PAGE_SIZE: usize = 200;
const BITBUCKET_MUTATION_BATCH_SIZE: usize = 50;

/// Bitbucket Cloud adapter communicating with Atlassian's unified GraphQL notifications API.
#[derive(Debug, Clone)]
pub struct BitbucketAdapter {
    http: ForgeHttpClient,
    graphql_url_override: Option<Url>,
}

impl BitbucketAdapter {
    pub fn new(http: ForgeHttpClient) -> Self {
        Self {
            http,
            graphql_url_override: None,
        }
    }

    pub fn with_graphql_url_override(http: ForgeHttpClient, url: Url) -> Self {
        Self {
            http,
            graphql_url_override: Some(url),
        }
    }

    fn graphql_url(&self) -> Result<Url, CoreError> {
        if let Some(ov) = &self.graphql_url_override {
            return Ok(ov.clone());
        }
        Url::parse(ATLASSIAN_GRAPHQL_URL)
            .map_err(|e| CoreError::validation(format!("invalid Atlassian GraphQL URL: {e}")))
    }

    fn build_auth_headers(auth: &ResolvedAuth) -> Result<HeaderMap, CoreError> {
        let (username, token) = match auth {
            ResolvedAuth::Basic { username, token } => {
                let u = username.trim();
                let t = token.expose_secret().trim();
                if u.is_empty() || u.contains(':') || u.chars().any(char::is_control) {
                    return Err(CoreError::validation(
                        "Bitbucket Cloud requires a valid Atlassian email without ':' or control characters",
                    ));
                }
                if t.is_empty() || t.chars().any(|c| c.is_whitespace() || c.is_control()) {
                    return Err(CoreError::validation(
                        "Atlassian API token must not contain whitespace or control characters",
                    ));
                }
                (u, t)
            }
            _ => {
                return Err(CoreError::validation(
                    "Bitbucket Cloud requires Atlassian email + API token (Basic Auth)",
                ));
            }
        };

        let encoded =
            base64::engine::general_purpose::STANDARD.encode(format!("{username}:{token}"));
        let mut headers = HeaderMap::new();
        headers.insert(ACCEPT, HeaderValue::from_static("application/json"));
        headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));
        headers.insert(CACHE_CONTROL, HeaderValue::from_static("no-cache"));
        insert_auth_header(&mut headers, &format!("Basic {encoded}"))?;
        Ok(headers)
    }

    async fn execute_graphql(
        &self,
        auth: &ResolvedAuth,
        query: &str,
        variables: Value,
        max_bytes: usize,
        cancel: &CancellationToken,
    ) -> Result<(Value, Option<DateTime<Utc>>), CoreError> {
        let url = self.graphql_url()?;
        let headers = Self::build_auth_headers(auth)?;
        let body = serde_json::to_vec(&json!({
            "query": query,
            "variables": variables,
        }))
        .map_err(|e| CoreError::new(ErrorKind::Unknown, format!("serialize graphql: {e}")))?;

        let resp = self
            .http
            .send(Method::POST, url, headers, Some(body), cancel)
            .await?;
        let status = resp.status();
        let resp_headers = resp.headers().clone();
        let rl_reset = parse_exhausted_rate_limit_reset(&resp_headers);
        if !status.is_success() {
            return Err(classify_http_error(
                "Bitbucket",
                status,
                &resp_headers,
                None,
            ));
        }

        let payload: Value =
            read_json_bounded(resp, max_bytes, "Atlassian GraphQL", cancel).await?;

        if let Some(errors) = payload.get("errors").and_then(Value::as_array)
            && !errors.is_empty()
        {
            let joined_raw: String = errors
                .iter()
                .filter_map(|e| e.get("message").and_then(Value::as_str))
                .collect::<Vec<_>>()
                .join("; ");
            let joined = sanitize_remote_message(&joined_raw);
            let lower = joined.to_ascii_lowercase();
            let kind = if lower.contains("unauthorized")
                || lower.contains("unauthenticated")
                || lower.contains("invalid credentials")
            {
                ErrorKind::BadCredentials
            } else if lower.contains("rate limit") || lower.contains("too many requests") {
                ErrorKind::RateLimited
            } else if lower.contains("forbidden") {
                ErrorKind::ActionForbidden
            } else {
                ErrorKind::Unknown
            };
            let is_fatal = matches!(
                kind,
                ErrorKind::BadCredentials | ErrorKind::RateLimited | ErrorKind::ActionForbidden
            );
            if is_fatal || payload.get("data").and_then(Value::as_object).is_none() {
                return Err(CoreError::new(
                    kind,
                    format!("Atlassian GraphQL error: {joined}"),
                ));
            }
        }

        let data = payload.get("data").cloned().ok_or_else(|| {
            CoreError::new(
                ErrorKind::Unknown,
                "Atlassian GraphQL response missing 'data' field",
            )
        })?;
        Ok((data, rl_reset))
    }
}

const QUERY_ME: &str = r"
query Me {
  me {
    user {
      accountId
      name
      picture
    }
  }
}
";

const QUERY_NOTIFICATIONS: &str = r"
query MyNotifications($readState: InfluentsNotificationReadState, $flat: Boolean = true, $first: Int, $after: String) {
  notifications {
    unseenNotificationCount
    notificationFeed(flat: $flat, first: $first, after: $after, filter: { readStateFilter: $readState }) {
      pageInfo {
        hasNextPage
        endCursor
      }
      nodes {
        headNotification {
          notificationId
          readState
          category
          timestamp
          analyticsAttributes { key value }
          content {
            message
            url
            entity { title url }
            actor { displayName avatarURL }
          }
        }
      }
    }
  }
}
";

const MUTATION_MARK_AS_READ: &str = r"
mutation MarkAsRead($notificationIDs: [String!]!) {
  notifications {
    markNotificationsByIdsAsRead(ids: $notificationIDs)
  }
}
";

#[async_trait]
impl ForgeAdapter for BitbucketAdapter {
    fn forge_kind(&self) -> ForgeKind {
        ForgeKind::Bitbucket
    }

    fn validate_hostname(&self, hostname: &str) -> Result<String, CoreError> {
        let trimmed = hostname.trim().trim_end_matches('/').to_ascii_lowercase();
        let bare = trimmed.strip_prefix("https://").unwrap_or(&trimmed);
        if bare.is_empty() || bare == "bitbucket.org" {
            return Ok("bitbucket.org".to_string());
        }
        Err(CoreError::validation(
            "Bitbucket adapter currently supports Bitbucket Cloud (bitbucket.org) only",
        ))
    }

    fn validate_token(&self, token: &str) -> Result<(), CoreError> {
        let trimmed = token.trim();
        if trimmed.is_empty() || trimmed.chars().any(|c| c.is_whitespace() || c.is_control()) {
            return Err(CoreError::validation(
                "Atlassian API token must be non-empty without whitespace or control characters",
            ));
        }
        Ok(())
    }

    async fn fetch_authenticated_user(
        &self,
        req: &AuthVerifyRequest,
        cancel: &CancellationToken,
    ) -> Result<AuthenticatedAccountInfo, CoreError> {
        let _ = self.validate_hostname(&req.hostname)?;
        let (data, _) = self
            .execute_graphql(
                &req.auth,
                QUERY_ME,
                json!({}),
                MAX_METADATA_JSON_BYTES,
                cancel,
            )
            .await?;

        let user_obj = data.pointer("/me/user").ok_or_else(|| {
            CoreError::new(
                ErrorKind::BadCredentials,
                "failed to retrieve authenticated Bitbucket user",
            )
        })?;
        let account_id = user_obj
            .get("accountId")
            .and_then(Value::as_str)
            .ok_or_else(|| {
                CoreError::new(
                    ErrorKind::Unknown,
                    "Bitbucket Me response missing accountId",
                )
            })?
            .to_string();
        let email = match &req.auth {
            ResolvedAuth::Basic { username, .. } => username.trim().to_string(),
            _ => account_id.clone(),
        };

        Ok(AuthenticatedAccountInfo {
            user: AuthenticatedUser {
                id: account_id,
                login: email,
                name: user_obj
                    .get("name")
                    .and_then(Value::as_str)
                    .filter(|s| !s.trim().is_empty())
                    .map(ToString::to_string),
                avatar_url: user_obj
                    .get("picture")
                    .and_then(Value::as_str)
                    .and_then(parse_safe_web_url),
            },
            platform: PlatformKind::BitbucketCloud,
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
        let max_pages = if options.fetch_all_pages {
            options.max_pages.clamp(1, 5)
        } else {
            1
        };

        let read_state = if options.fetch_read {
            Value::Null
        } else {
            json!("unread")
        };

        let mut all = Vec::new();
        let mut cursor: Option<String> = None;
        let mut seen_cursors: HashSet<String> = HashSet::new();
        let mut rate_limit_reset_at = None;

        for page in 1..=max_pages {
            let vars = json!({
                "first": BITBUCKET_PAGE_SIZE,
                "flat": true,
                "readState": read_state,
                "after": cursor,
            });
            let (data, rl) = match self
                .execute_graphql(
                    auth_val,
                    QUERY_NOTIFICATIONS,
                    vars,
                    MAX_LIST_JSON_BYTES,
                    cancel,
                )
                .await
            {
                Ok(d) => d,
                Err(err) => {
                    return Err(if page > 1 {
                        err.with_page_error(true)
                    } else {
                        err
                    });
                }
            };
            if rl.is_some() {
                rate_limit_reset_at = rl;
            }

            let feed = data.pointer("/notifications/notificationFeed");
            if let Some(nodes) = feed.and_then(|f| f.get("nodes")).and_then(Value::as_array) {
                for node in nodes {
                    if let Some(head) = node.get("headNotification")
                        && is_bitbucket_product(head)
                        && let Some(notif) = transform_bitbucket_notification(account, head)
                    {
                        all.push(notif);
                    }
                }
            }

            let has_next = feed
                .and_then(|f| f.pointer("/pageInfo/hasNextPage"))
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let next_cursor = feed
                .and_then(|f| f.pointer("/pageInfo/endCursor"))
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
                .map(ToString::to_string);

            match next_cursor {
                Some(c) if has_next && seen_cursors.insert(c.clone()) => {
                    cursor = Some(c);
                }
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
        auth_val: &ResolvedAuth,
        notification_ids: &[String],
        cancel: &CancellationToken,
    ) -> Vec<ActionOutcome> {
        if notification_ids.is_empty() {
            return Vec::new();
        }
        let mut outcomes = Vec::with_capacity(notification_ids.len());
        for chunk in notification_ids.chunks(BITBUCKET_MUTATION_BATCH_SIZE) {
            if cancel.is_cancelled() {
                if let Some(first_id) = chunk.first() {
                    outcomes.push(ActionOutcome {
                        notification_id: first_id.clone(),
                        result: Err(CoreError::cancelled()),
                    });
                }
                break;
            }
            let batch_res = match self
                .execute_graphql(
                    auth_val,
                    MUTATION_MARK_AS_READ,
                    json!({ "notificationIDs": chunk }),
                    MAX_METADATA_JSON_BYTES,
                    cancel,
                )
                .await
            {
                Ok((data, _)) => {
                    let ok = data
                        .pointer("/notifications/markNotificationsByIdsAsRead")
                        .and_then(Value::as_bool)
                        .unwrap_or(true);
                    if ok {
                        Ok(())
                    } else {
                        Err(CoreError::new(
                            ErrorKind::ActionForbidden,
                            "Bitbucket rejected mark-as-read mutation",
                        ))
                    }
                }
                Err(e) => Err(e),
            };
            let was_cancelled = batch_res.as_ref().is_err_and(CoreError::is_cancelled);
            for id in chunk {
                outcomes.push(ActionOutcome {
                    notification_id: id.clone(),
                    result: batch_res.clone(),
                });
            }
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
            "Bitbucket Cloud does not support thread unsubscribe",
        ))
    }

    async fn resolve_notification_url(
        &self,
        _account: &Account,
        auth_val: &ResolvedAuth,
        notification: &Notification,
        intent: UrlResolveIntent,
        cancel: &CancellationToken,
    ) -> Result<Url, CoreError> {
        if let Some(html) = &notification.subject.html_url {
            return Ok(html.clone());
        }
        if let Some(api_url) = &notification.subject.api_url {
            // Strict SSRF protection (fixing upstream Bitbucket gap)
            let allowed_origin = static_url("https://api.bitbucket.org");
            ensure_same_origin(&allowed_origin, api_url, true)?;
            let headers = Self::build_auth_headers(auth_val)?;
            let resp = self
                .http
                .send(Method::GET, api_url.clone(), headers, None, cancel)
                .await;
            match resp {
                Ok(r) if r.status().is_success() => {
                    match read_json_bounded::<Value>(
                        r,
                        MAX_METADATA_JSON_BYTES,
                        "Bitbucket resource",
                        cancel,
                    )
                    .await
                    {
                        Ok(val) => {
                            if let Some(u) = val
                                .pointer("/links/html/href")
                                .or_else(|| val.get("html_url"))
                                .and_then(Value::as_str)
                                .and_then(parse_safe_web_url)
                            {
                                return Ok(u);
                            }
                        }
                        Err(e) if e.is_cancelled() || intent == UrlResolveIntent::Copy => {
                            return Err(e);
                        }
                        Err(_) => {}
                    }
                }
                Ok(r) if intent == UrlResolveIntent::Copy => {
                    return Err(classify_http_error(
                        "Bitbucket",
                        r.status(),
                        r.headers(),
                        None,
                    ));
                }
                Err(e) if e.is_cancelled() || intent == UrlResolveIntent::Copy => return Err(e),
                _ => {}
            }
        }
        Ok(notification.default_web_url())
    }

    fn account_web_urls(&self, _account: &Account) -> AccountWebUrls {
        AccountWebUrls {
            profile: Some(static_url("https://bitbucket.org/dashboard/overview")),
            settings: Some(static_url(
                "https://id.atlassian.com/manage-profile/security/api-tokens",
            )),
            issues: Some(static_url("https://bitbucket.org/dashboard/overview")),
            pull_requests: Some(static_url("https://bitbucket.org/dashboard/overview")),
            notifications: Some(static_url("https://bitbucket.org")),
            pat_settings: Some(static_url(
                "https://id.atlassian.com/manage-profile/security/api-tokens",
            )),
        }
    }
}

fn is_bitbucket_product(head: &Value) -> bool {
    head.get("analyticsAttributes")
        .and_then(Value::as_array)
        .is_some_and(|attrs| {
            attrs.iter().any(|attr| {
                attr.get("key").and_then(Value::as_str) == Some("registrationProduct")
                    && attr
                        .get("value")
                        .and_then(Value::as_str)
                        .is_some_and(|v| v.eq_ignore_ascii_case("bitbucket"))
            })
        })
}

fn transform_bitbucket_notification(account: &Account, head: &Value) -> Option<Notification> {
    let id = head.get("notificationId")?.as_str()?.to_string();
    let unread = head
        .get("readState")
        .and_then(Value::as_str)
        .is_some_and(|s| s.eq_ignore_ascii_case("unread"));
    let updated_at = head
        .get("timestamp")
        .and_then(Value::as_str)
        .map_or(DateTime::<Utc>::UNIX_EPOCH, parse_rfc3339_or_epoch);

    let reason = match head
        .get("category")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_ascii_lowercase()
        .as_str()
    {
        "direct" => NotificationReason::Assign,
        _ => NotificationReason::Subscribed,
    };

    let content = head.get("content");
    let entity_url_str = content
        .and_then(|c| c.pointer("/entity/url").and_then(Value::as_str))
        .or_else(|| content.and_then(|c| c.get("url").and_then(Value::as_str)));
    let entity_url = entity_url_str.and_then(parse_safe_web_url);

    let title = content
        .and_then(|c| c.pointer("/entity/title").and_then(Value::as_str))
        .or_else(|| content.and_then(|c| c.get("message").and_then(Value::as_str)))
        .unwrap_or_default()
        .to_string();

    let mut subject = Subject::base(title, SubjectType::BitbucketNotification, None, None);
    subject.html_url.clone_from(&entity_url);

    if let Some(actor) = content
        .and_then(|c| c.get("actor"))
        .and_then(Value::as_object)
        && let Some(display_name) = actor
            .get("displayName")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
    {
        let user_type = UserType::infer_from_login(display_name, None);
        let user = NotificationUser {
            login: display_name.to_string(),
            name: Some(display_name.to_string()),
            avatar_url: actor
                .get("avatarURL")
                .and_then(Value::as_str)
                .and_then(parse_safe_web_url),
            html_url: None,
            user_type,
        };
        subject.author = Some(user.clone());
        subject.user = Some(user);
    }

    let repository = extract_bitbucket_repository(entity_url.as_ref());

    Some(Notification {
        id,
        account_id: account.id.clone(),
        forge: ForgeKind::Bitbucket,
        unread,
        updated_at,
        reason,
        subject,
        repository,
        order: 0,
        forge_metadata: None,
    })
}

fn extract_bitbucket_repository(entity_url: Option<&Url>) -> Repository {
    let default_url = static_url("https://bitbucket.org");

    if let Some(url) = entity_url
        && url
            .host_str()
            .is_some_and(|h| h.eq_ignore_ascii_case("bitbucket.org"))
        && let Some(mut segs) = url.path_segments()
    {
        let workspace = segs.next().unwrap_or("");
        let repo = segs.next().unwrap_or("");
        let reserved = matches!(workspace, "" | "dashboard" | "account" | "product");
        if !reserved && !repo.is_empty() {
            let full_name = format!("{workspace}/{repo}");
            let html_url = Url::parse(&format!("https://bitbucket.org/{full_name}"))
                .unwrap_or_else(|_| default_url.clone());
            return Repository {
                name: repo.to_string(),
                full_name,
                html_url,
                owner: RepositoryOwner {
                    login: workspace.to_string(),
                    avatar_url: parse_safe_web_url(&format!(
                        "https://bitbucket.org/{workspace}/avatar"
                    )),
                    user_type: UserType::Organization,
                },
                kind: ContainerKind::Repository,
            };
        }
    }

    Repository {
        name: "bitbucket".to_string(),
        full_name: "bitbucket".to_string(),
        html_url: default_url,
        owner: RepositoryOwner {
            login: "bitbucket".to_string(),
            avatar_url: None,
            user_type: UserType::Organization,
        },
        kind: ContainerKind::Repository,
    }
}
