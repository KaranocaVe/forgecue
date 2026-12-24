//! Bitbucket Cloud Forge Adapter via Atlassian GraphQL Gateway.
//!
//! Improvements over upstream Gitify v8.4.0 (documented in `docs/FEATURE_PARITY.md`):
//! - Proper HTTP & GraphQL error classification (upstream mapped all to `UNKNOWN`)
//! - Strict SSRF/origin validation on `follow_url` (upstream sent Basic auth to any URL)
//! - Native GraphQL batch `MarkAsRead` (`markNotificationsByIdsAsRead(ids: [...])`)
//! - Cursor pagination (`endCursor` / `hasNextPage`) to prevent Jira/Confluence feed starvation
//! - Populates actor metadata from GraphQL response and uses robust `Url::parse` repo extraction
//! - UTF-8 safe Basic Auth encoding

use async_trait::async_trait;
use base64::Engine as _;
use chrono::{DateTime, Utc};
use forgecue_models::{
    Account, AuthenticatedUser, CoreError, ErrorKind, ForgeKind, Notification, NotificationReason,
    NotificationUser, PlatformKind, Repository, RepositoryOwner, Subject, SubjectType, UserType,
};
use reqwest::Method;
use reqwest::header::{ACCEPT, CACHE_CONTROL, CONTENT_TYPE, HeaderMap, HeaderValue};
use secrecy::ExposeSecret;
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;
use url::Url;

use crate::http::{ForgeHttpClient, classify_http_error, ensure_same_origin, insert_auth_header};
use crate::traits::{
    AccountWebUrls, ActionOutcome, AuthVerifyRequest, AuthenticatedAccountInfo, ForgeAdapter,
    ListNotificationsOptions, ListNotificationsOutcome, ResolvedAuth, UrlResolveIntent,
};

const ATLASSIAN_GRAPHQL_URL: &str = "https://api.atlassian.com/graphql";
const BITBUCKET_PAGE_SIZE: usize = 200;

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
                if username.trim().is_empty() {
                    return Err(CoreError::validation(
                        "Bitbucket Cloud requires your Atlassian account email",
                    ));
                }
                (username.trim(), token.expose_secret())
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
        cancel: &CancellationToken,
    ) -> Result<Value, CoreError> {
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
        if !status.is_success() {
            return Err(classify_http_error(
                "Bitbucket",
                status,
                &resp_headers,
                None,
            ));
        }

        let payload: Value = resp.json().await.map_err(|e| {
            CoreError::new(
                ErrorKind::Unknown,
                format!("invalid Atlassian GraphQL JSON: {e}"),
            )
        })?;

        if let Some(errors) = payload.get("errors").and_then(Value::as_array)
            && !errors.is_empty()
        {
            let joined: String = errors
                .iter()
                .filter_map(|e| e.get("message").and_then(Value::as_str))
                .collect::<Vec<_>>()
                .join("; ");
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
            return Err(CoreError::new(
                kind,
                format!("Atlassian GraphQL error: {joined}"),
            ));
        }

        payload.get("data").cloned().ok_or_else(|| {
            CoreError::new(
                ErrorKind::Unknown,
                "Atlassian GraphQL response missing 'data' field",
            )
        })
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
        let trimmed = hostname.trim().to_ascii_lowercase();
        if trimmed.is_empty() {
            return Ok("bitbucket.org".to_string());
        }
        if trimmed != "bitbucket.org" {
            return Err(CoreError::validation(
                "Bitbucket adapter currently supports Bitbucket Cloud (bitbucket.org) only",
            ));
        }
        Ok(trimmed)
    }

    fn validate_token(&self, token: &str) -> Result<(), CoreError> {
        if token.trim().is_empty() {
            return Err(CoreError::validation(
                "Atlassian API token must not be empty",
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
        let data = self
            .execute_graphql(&req.auth, QUERY_ME, json!({}), cancel)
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
                    .map(ToString::to_string),
                avatar_url: user_obj
                    .get("picture")
                    .and_then(Value::as_str)
                    .and_then(|s| Url::parse(s).ok()),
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

        for page in 1..=max_pages {
            let vars = json!({
                "first": BITBUCKET_PAGE_SIZE,
                "flat": true,
                "readState": read_state,
                "after": cursor,
            });
            let data = match self
                .execute_graphql(auth_val, QUERY_NOTIFICATIONS, vars, cancel)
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

            if !has_next || next_cursor.is_none() {
                break;
            }
            cursor = next_cursor;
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
        _account: &Account,
        auth_val: &ResolvedAuth,
        notification_ids: &[String],
        cancel: &CancellationToken,
    ) -> Vec<ActionOutcome> {
        if notification_ids.is_empty() {
            return Vec::new();
        }
        // Use native Atlassian GraphQL batch mutation!
        let batch_res = self
            .execute_graphql(
                auth_val,
                MUTATION_MARK_AS_READ,
                json!({ "notificationIDs": notification_ids }),
                cancel,
            )
            .await
            .map(|_| ());

        notification_ids
            .iter()
            .map(|id| ActionOutcome {
                notification_id: id.clone(),
                result: batch_res.clone(),
            })
            .collect()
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
        _intent: UrlResolveIntent,
        cancel: &CancellationToken,
    ) -> Result<Url, CoreError> {
        if let Some(html) = &notification.subject.html_url {
            return Ok(html.clone());
        }
        if let Some(api_url) = &notification.subject.api_url {
            // Strict SSRF protection (fixing upstream Bitbucket gap)
            let allowed_origin = Url::parse("https://api.bitbucket.org")
                .ok()
                .unwrap_or_else(|| unreachable!());
            ensure_same_origin(&allowed_origin, api_url, true)?;
            let headers = Self::build_auth_headers(auth_val)?;
            let resp = self
                .http
                .send(Method::GET, api_url.clone(), headers, None, cancel)
                .await?;
            if resp.status().is_success()
                && let Ok(val) = resp.json::<Value>().await
                && let Some(u) = val
                    .pointer("/links/html/href")
                    .or_else(|| val.get("html_url"))
                    .and_then(Value::as_str)
                    .and_then(|s| Url::parse(s).ok())
            {
                return Ok(u);
            }
        }
        Ok(notification.default_web_url())
    }

    fn account_web_urls(&self, _account: &Account) -> AccountWebUrls {
        let mk = |u: &str| Url::parse(u).ok().unwrap_or_else(|| unreachable!());
        AccountWebUrls {
            profile: mk("https://bitbucket.org/dashboard/overview"),
            settings: mk("https://id.atlassian.com/manage-profile/security/api-tokens"),
            issues: mk("https://bitbucket.org/dashboard/overview"),
            pull_requests: mk("https://bitbucket.org/dashboard/overview"),
            notifications: mk("https://bitbucket.org"),
            pat_settings: mk("https://id.atlassian.com/manage-profile/security/api-tokens"),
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
        .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
        .map_or_else(Utc::now, |dt| dt.with_timezone(&Utc));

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
    let entity_url = entity_url_str.and_then(|s| Url::parse(s).ok());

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
        let user = NotificationUser {
            login: display_name.to_string(),
            name: Some(display_name.to_string()),
            avatar_url: actor
                .get("avatarURL")
                .and_then(Value::as_str)
                .and_then(|s| Url::parse(s).ok()),
            html_url: None,
            user_type: UserType::User,
        };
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
    let default_url = Url::parse("https://bitbucket.org")
        .ok()
        .unwrap_or_else(|| unreachable!());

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
                    avatar_url: Url::parse(&format!("https://bitbucket.org/{workspace}/avatar"))
                        .ok(),
                    user_type: UserType::Organization,
                },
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
    }
}
