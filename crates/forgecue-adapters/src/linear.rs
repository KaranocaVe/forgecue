//! Linear Issue Tracker Adapter via Linear GraphQL API (`https://api.linear.app/graphql`).
//!
//! Features:
//! - Supports both Linear Personal API Keys (`Authorization: <KEY>`, NO `Bearer` prefix)
//!   and OAuth tokens (`Authorization: Bearer <token>` passed through verbatim)
//! - Loop-guarded cursor pagination (`pageInfo.hasNextPage` / `endCursor`)
//! - Typed handling for `IssueNotification`, `ProjectNotification`, and unknown subtypes
//! - Native server-side `notificationUpdate` (mark read) and `notificationArchive` (mark done)
//! - Bounded JSON decoding, GraphQL error classification, and safe URL validation

use std::collections::HashSet;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use forgecue_models::{
    Account, AuthenticatedUser, ContainerKind, CoreError, ErrorKind, ForgeKind, IssueStatus,
    IssueStatusKind, Notification, NotificationReason, NotificationUser, PlatformKind, Repository,
    RepositoryOwner, Subject, SubjectState, SubjectType, Urgency, UserType,
};
use reqwest::Method;
use reqwest::header::{ACCEPT, CACHE_CONTROL, CONTENT_TYPE, HeaderMap, HeaderValue};
use secrecy::ExposeSecret;
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;
use url::Url;

use crate::http::{
    ForgeHttpClient, MAX_LIST_JSON_BYTES, MAX_METADATA_JSON_BYTES, append_path_segments,
    classify_http_error, insert_auth_header, parse_exhausted_rate_limit_reset,
    parse_rfc3339_or_epoch, parse_safe_web_url, read_json_bounded, sanitize_remote_message,
    static_url,
};
use crate::traits::{
    AccountWebUrls, ActionOutcome, AuthVerifyRequest, AuthenticatedAccountInfo, ForgeAdapter,
    ListNotificationsOptions, ListNotificationsOutcome, ResolvedAuth, UrlResolveIntent,
};

const LINEAR_GRAPHQL_URL: &str = "https://api.linear.app/graphql";
const LINEAR_PAGE_SIZE: usize = 50;
const LINEAR_MAX_PAGES: u32 = 10;

/// Linear adapter communicating with Linear's GraphQL API.
#[derive(Debug, Clone)]
pub struct LinearAdapter {
    http: ForgeHttpClient,
    graphql_url_override: Option<Url>,
}

impl LinearAdapter {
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
        Url::parse(LINEAR_GRAPHQL_URL)
            .map_err(|e| CoreError::validation(format!("invalid Linear GraphQL URL: {e}")))
    }

    /// Build Authorization header according to Linear's auth contract:
    /// - Personal API Key (`lin_api_...` or non-Bearer token): sent verbatim WITHOUT `Bearer `
    /// - OAuth token already prefixed with `Bearer `: sent as-is (`Authorization: Bearer <token>`)
    fn build_auth_headers(auth: &ResolvedAuth) -> Result<HeaderMap, CoreError> {
        let raw = match auth {
            ResolvedAuth::Token(secret) => secret.expose_secret().trim(),
            _ => {
                return Err(CoreError::validation(
                    "Linear requires a Personal API Key or OAuth Bearer token",
                ));
            }
        };
        let auth_value = validate_linear_auth_value(raw)?;

        let mut headers = HeaderMap::new();
        headers.insert(ACCEPT, HeaderValue::from_static("application/json"));
        headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));
        headers.insert(CACHE_CONTROL, HeaderValue::from_static("no-cache"));
        insert_auth_header(&mut headers, &auth_value)?;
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
            return Err(classify_http_error("Linear", status, &resp_headers, None));
        }

        let payload: Value = read_json_bounded(resp, max_bytes, "Linear GraphQL", cancel).await?;
        check_linear_graphql_errors(&payload)?;

        let data = payload.get("data").cloned().ok_or_else(|| {
            CoreError::new(
                ErrorKind::Unknown,
                "Linear GraphQL response missing 'data' field",
            )
        })?;
        Ok((data, rl_reset))
    }
}

fn validate_linear_auth_value(raw: &str) -> Result<String, CoreError> {
    let trimmed = raw.trim();
    if trimmed.eq_ignore_ascii_case("bearer") {
        return Err(CoreError::validation(
            "Linear OAuth Bearer token must include a non-empty token after 'Bearer '",
        ));
    }
    if let Some(rest) = trimmed.strip_prefix("Bearer ") {
        let token = rest.trim();
        if token.is_empty() || token.chars().any(|c| c.is_whitespace() || c.is_control()) {
            return Err(CoreError::validation(
                "Linear OAuth Bearer token must be non-empty without whitespace or control characters",
            ));
        }
        return Ok(format!("Bearer {token}"));
    }
    if trimmed.is_empty() || trimmed.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(CoreError::validation(
            "Linear API key must be non-empty without whitespace or control characters",
        ));
    }
    Ok(trimmed.to_string())
}

fn check_linear_graphql_errors(payload: &Value) -> Result<(), CoreError> {
    let Some(errors) = payload.get("errors").and_then(Value::as_array) else {
        return Ok(());
    };
    if errors.is_empty() {
        return Ok(());
    }

    let joined_raw: String = errors
        .iter()
        .filter_map(|e| e.get("message").and_then(Value::as_str))
        .collect::<Vec<_>>()
        .join("; ");
    let joined = sanitize_remote_message(&joined_raw);
    let lower = joined.to_ascii_lowercase();

    let has_code = |needle: &str| {
        errors.iter().any(|e| {
            e.pointer("/extensions/code")
                .and_then(Value::as_str)
                .is_some_and(|c| c.eq_ignore_ascii_case(needle))
        })
    };

    let kind = if has_code("AUTHENTICATION_ERROR")
        || lower.contains("authentication")
        || lower.contains("unauthorized")
        || lower.contains("unauthenticated")
        || lower.contains("invalid api key")
    {
        ErrorKind::BadCredentials
    } else if has_code("RATELIMITED")
        || lower.contains("rate limit")
        || lower.contains("too many requests")
    {
        ErrorKind::RateLimited
    } else if has_code("FORBIDDEN") || lower.contains("forbidden") {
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
            format!("Linear GraphQL error: {joined}"),
        ));
    }
    Ok(())
}

const QUERY_VIEWER: &str = r"
query Viewer {
  viewer {
    id
    name
    displayName
    email
    avatarUrl
  }
}
";

const QUERY_NOTIFICATIONS: &str = r"
query MyNotifications($first: Int!, $after: String, $includeArchived: Boolean!) {
  notifications(first: $first, after: $after, includeArchived: $includeArchived) {
    pageInfo { hasNextPage endCursor }
    nodes {
      __typename
      id
      type
      category
      readAt
      archivedAt
      createdAt
      updatedAt
      actor { id name displayName avatarUrl }
      ... on IssueNotification {
        issue {
          id
          identifier
          title
          url
          priority
          state { name type color }
          team { id key name }
        }
        comment { id url }
      }
      ... on ProjectNotification {
        project { id name url }
        comment { id url }
      }
    }
  }
}
";

const MUTATION_MARK_AS_READ: &str = r"
mutation MarkNotificationRead($id: String!, $readAt: DateTime!) {
  notificationUpdate(id: $id, input: { readAt: $readAt }) {
    success
  }
}
";

const MUTATION_ARCHIVE: &str = r"
mutation ArchiveNotification($id: String!) {
  notificationArchive(id: $id) {
    success
  }
}
";

#[async_trait]
impl ForgeAdapter for LinearAdapter {
    fn forge_kind(&self) -> ForgeKind {
        ForgeKind::Linear
    }

    fn validate_hostname(&self, hostname: &str) -> Result<String, CoreError> {
        let trimmed = hostname.trim().trim_end_matches('/').to_ascii_lowercase();
        let bare = trimmed.strip_prefix("https://").unwrap_or(&trimmed);
        if bare.is_empty() || bare == "linear.app" {
            return Ok("linear.app".to_string());
        }
        Err(CoreError::validation(
            "Linear adapter supports linear.app only",
        ))
    }

    fn validate_token(&self, token: &str) -> Result<(), CoreError> {
        validate_linear_auth_value(token).map(|_| ())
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
                QUERY_VIEWER,
                json!({}),
                MAX_METADATA_JSON_BYTES,
                cancel,
            )
            .await?;

        let viewer = data
            .get("viewer")
            .and_then(Value::as_object)
            .ok_or_else(|| {
                CoreError::new(
                    ErrorKind::BadCredentials,
                    "failed to retrieve authenticated Linear viewer",
                )
            })?;

        let id = viewer
            .get("id")
            .and_then(Value::as_str)
            .filter(|s| !s.trim().is_empty())
            .ok_or_else(|| CoreError::new(ErrorKind::Unknown, "Linear Viewer response missing id"))?
            .to_string();

        let display_name = non_empty_str(viewer.get("displayName"));
        let email = non_empty_str(viewer.get("email"));
        let name = non_empty_str(viewer.get("name"));

        let login = display_name
            .or(email)
            .or_else(|| name.clone())
            .unwrap_or_else(|| id.clone());

        let avatar_url = viewer
            .get("avatarUrl")
            .and_then(Value::as_str)
            .and_then(parse_safe_web_url);

        Ok(AuthenticatedAccountInfo {
            user: AuthenticatedUser {
                id,
                login,
                name,
                avatar_url,
            },
            platform: PlatformKind::Linear,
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
            options.max_pages.clamp(1, LINEAR_MAX_PAGES)
        } else {
            1
        };

        let mut all = Vec::new();
        let mut cursor: Option<String> = None;
        let mut seen_cursors: HashSet<String> = HashSet::new();
        let mut rate_limit_reset_at = None;

        for page in 1..=max_pages {
            let vars = json!({
                "first": LINEAR_PAGE_SIZE,
                "after": cursor,
                "includeArchived": options.fetch_read,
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

            let conn = data.get("notifications");
            if let Some(nodes) = conn.and_then(|c| c.get("nodes")).and_then(Value::as_array) {
                for node in nodes {
                    if let Some(notif) =
                        transform_linear_notification(account, node, options.fetch_read)
                    {
                        all.push(notif);
                    }
                }
            }

            let has_next = conn
                .and_then(|c| c.pointer("/pageInfo/hasNextPage"))
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let next_cursor = conn
                .and_then(|c| c.pointer("/pageInfo/endCursor"))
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
        let read_at = Utc::now().to_rfc3339();
        let mut outcomes = Vec::with_capacity(notification_ids.len());
        for id in notification_ids {
            if cancel.is_cancelled() {
                outcomes.push(ActionOutcome {
                    notification_id: id.clone(),
                    result: Err(CoreError::cancelled()),
                });
                break;
            }
            let res = match self
                .execute_graphql(
                    auth_val,
                    MUTATION_MARK_AS_READ,
                    json!({ "id": id, "readAt": read_at }),
                    MAX_METADATA_JSON_BYTES,
                    cancel,
                )
                .await
            {
                Ok((data, _)) => {
                    let ok = data
                        .pointer("/notificationUpdate/success")
                        .and_then(Value::as_bool)
                        .unwrap_or(false);
                    if ok {
                        Ok(())
                    } else {
                        Err(CoreError::new(
                            ErrorKind::ActionForbidden,
                            "Linear rejected mark-as-read mutation",
                        ))
                    }
                }
                Err(e) => Err(e),
            };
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
        _account: &Account,
        auth_val: &ResolvedAuth,
        notification_ids: &[String],
        cancel: &CancellationToken,
    ) -> Vec<ActionOutcome> {
        if notification_ids.is_empty() {
            return Vec::new();
        }
        let mut outcomes = Vec::with_capacity(notification_ids.len());
        for id in notification_ids {
            if cancel.is_cancelled() {
                outcomes.push(ActionOutcome {
                    notification_id: id.clone(),
                    result: Err(CoreError::cancelled()),
                });
                break;
            }
            let res = match self
                .execute_graphql(
                    auth_val,
                    MUTATION_ARCHIVE,
                    json!({ "id": id }),
                    MAX_METADATA_JSON_BYTES,
                    cancel,
                )
                .await
            {
                Ok((data, _)) => {
                    let ok = data
                        .pointer("/notificationArchive/success")
                        .and_then(Value::as_bool)
                        .unwrap_or(false);
                    if ok {
                        Ok(())
                    } else {
                        Err(CoreError::new(
                            ErrorKind::ActionForbidden,
                            "Linear rejected notification archive mutation",
                        ))
                    }
                }
                Err(e) => Err(e),
            };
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

    async fn unsubscribe(
        &self,
        _account: &Account,
        _auth_val: &ResolvedAuth,
        _notification_id: &str,
        _cancel: &CancellationToken,
    ) -> Result<(), CoreError> {
        Err(CoreError::unsupported(
            "Linear does not support thread unsubscribe",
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

    fn account_web_urls(&self, _account: &Account) -> AccountWebUrls {
        AccountWebUrls {
            profile: None,
            settings: Some(static_url("https://linear.app/settings/api")),
            issues: Some(static_url("https://linear.app/my-issues")),
            pull_requests: None,
            notifications: Some(static_url("https://linear.app/inbox")),
            pat_settings: Some(static_url("https://linear.app/settings/api")),
        }
    }
}

fn non_empty_str(val: Option<&Value>) -> Option<String> {
    val.and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
}

fn map_linear_reason(notif_type: &str) -> NotificationReason {
    match notif_type.trim() {
        "issueAssignedToYou" => NotificationReason::Assign,
        "issueMention" | "issueCommentMention" | "projectUpdateMention" | "documentMention" => {
            NotificationReason::Mention
        }
        "issueCommentReaction"
        | "issueNewComment"
        | "issueCommentReply"
        | "projectUpdateNewComment" => NotificationReason::Comment,
        "issueStatusChanged" => NotificationReason::StateChange,
        _ => NotificationReason::Subscribed,
    }
}

fn map_linear_issue_state(state_obj: &Value) -> (Option<IssueStatus>, SubjectState) {
    let state_type = state_obj
        .get("type")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    let state_name = non_empty_str(state_obj.get("name")).unwrap_or_else(|| state_type.clone());

    let status_kind = match state_type.as_str() {
        "backlog" => IssueStatusKind::Backlog,
        "unstarted" => IssueStatusKind::Todo,
        "started" => IssueStatusKind::InProgress,
        "completed" => IssueStatusKind::Done,
        "canceled" | "cancelled" => IssueStatusKind::NotPlanned,
        _ => IssueStatusKind::Unknown,
    };

    let subject_state = match state_type.as_str() {
        "completed" => SubjectState::Completed,
        "canceled" | "cancelled" => SubjectState::Closed,
        _ => SubjectState::Open,
    };

    let issue_status = if state_name.is_empty() {
        None
    } else {
        Some(IssueStatus {
            name: state_name,
            kind: status_kind,
        })
    };

    (issue_status, subject_state)
}

fn extract_linear_actor(node: &Value) -> Option<NotificationUser> {
    let actor = node.get("actor")?.as_object()?;
    let display_name = non_empty_str(actor.get("displayName"));
    let full_name = non_empty_str(actor.get("name"));
    let login = display_name.or_else(|| full_name.clone())?;
    let user_type = UserType::infer_from_login(&login, None);
    Some(NotificationUser {
        login,
        name: full_name,
        avatar_url: actor
            .get("avatarUrl")
            .and_then(Value::as_str)
            .and_then(parse_safe_web_url),
        html_url: None,
        user_type,
    })
}

fn linear_team_repository(team: Option<&Value>, issue_url: Option<&Url>) -> Repository {
    let default_url = static_url("https://linear.app/inbox");
    let key = team.and_then(|t| non_empty_str(t.get("key")));
    let name = team.and_then(|t| non_empty_str(t.get("name")));

    let repo_name = name
        .clone()
        .or_else(|| key.clone())
        .unwrap_or_else(|| "linear".to_string());
    let full_name = match (&key, &name) {
        (Some(k), Some(n)) if !k.eq_ignore_ascii_case(n) => format!("{k}/{n}"),
        (Some(k), _) => k.clone(),
        (None, Some(n)) => n.clone(),
        (None, None) => "linear".to_string(),
    };
    let owner_login = key.clone().or(name).unwrap_or_else(|| "linear".to_string());

    let html_url = key
        .as_deref()
        .and_then(|k| extract_linear_workspace_slug(issue_url).map(|ws| (ws, k)))
        .and_then(|(ws, k)| {
            append_path_segments(&static_url("https://linear.app"), &[&ws, "team", k]).ok()
        })
        .unwrap_or(default_url);

    Repository {
        name: repo_name,
        full_name,
        html_url,
        owner: RepositoryOwner {
            login: owner_login,
            avatar_url: None,
            user_type: UserType::Organization,
        },
        kind: ContainerKind::Team,
    }
}

fn extract_linear_workspace_slug(url: Option<&Url>) -> Option<String> {
    let url = url?;
    if !url
        .host_str()
        .is_some_and(|h| h.eq_ignore_ascii_case("linear.app"))
    {
        return None;
    }
    let first = url.path_segments()?.next()?;
    let reserved = matches!(first, "" | "inbox" | "my-issues" | "settings" | "issue");
    (!reserved).then(|| first.to_string())
}

fn build_issue_subject_and_repo(node: &Value, notif_type: &str) -> (Subject, Repository) {
    let issue = node.get("issue");
    let comment_url = node
        .pointer("/comment/url")
        .and_then(Value::as_str)
        .and_then(parse_safe_web_url);
    let issue_url = issue
        .and_then(|i| i.get("url"))
        .and_then(Value::as_str)
        .and_then(parse_safe_web_url);
    let html_url = comment_url.or_else(|| issue_url.clone());

    let title = issue
        .and_then(|i| non_empty_str(i.get("title")))
        .or_else(|| (!notif_type.is_empty()).then(|| notif_type.to_string()))
        .unwrap_or_else(|| "Linear issue".to_string());

    let mut subject = Subject::base(title, SubjectType::Task, None, None);
    subject.key = issue.and_then(|i| non_empty_str(i.get("identifier")));
    subject.html_url = html_url;
    subject.urgency = issue
        .and_then(|i| i.get("priority"))
        .and_then(Value::as_f64)
        .and_then(|p| match p.round() as i64 {
            1 => Some(Urgency::Urgent),
            2 => Some(Urgency::High),
            3 => Some(Urgency::Normal),
            4 => Some(Urgency::Low),
            _ => None,
        });

    if let Some(state_obj) = issue.and_then(|i| i.get("state")) {
        let (issue_status, subject_state) = map_linear_issue_state(state_obj);
        subject.issue_status = issue_status;
        subject.state = Some(subject_state);
    }

    let repository = linear_team_repository(issue.and_then(|i| i.get("team")), issue_url.as_ref());
    (subject, repository)
}

fn build_project_subject_and_repo(node: &Value, notif_type: &str) -> (Subject, Repository) {
    let project = node.get("project");
    let comment_url = node
        .pointer("/comment/url")
        .and_then(Value::as_str)
        .and_then(parse_safe_web_url);
    let project_url = project
        .and_then(|p| p.get("url"))
        .and_then(Value::as_str)
        .and_then(parse_safe_web_url);

    let project_name = project
        .and_then(|p| non_empty_str(p.get("name")))
        .or_else(|| (!notif_type.is_empty()).then(|| notif_type.to_string()))
        .unwrap_or_else(|| "Linear project".to_string());

    let mut subject = Subject::base(project_name.clone(), SubjectType::ProjectUpdate, None, None);
    subject.html_url = comment_url.or_else(|| project_url.clone());

    let repository = Repository {
        name: project_name.clone(),
        full_name: project_name,
        html_url: project_url.unwrap_or_else(|| static_url("https://linear.app/inbox")),
        owner: RepositoryOwner {
            login: "linear".to_string(),
            avatar_url: None,
            user_type: UserType::Organization,
        },
        kind: ContainerKind::Project,
    };
    (subject, repository)
}

fn build_fallback_subject_and_repo(notif_type: &str) -> (Subject, Repository) {
    let title = if notif_type.is_empty() {
        "Linear notification".to_string()
    } else {
        notif_type.to_string()
    };
    let mut subject = Subject::base(title, SubjectType::Other, None, None);
    subject.html_url = Some(static_url("https://linear.app/inbox"));
    let repository = Repository {
        name: "linear".to_string(),
        full_name: "linear".to_string(),
        html_url: static_url("https://linear.app/inbox"),
        owner: RepositoryOwner {
            login: "linear".to_string(),
            avatar_url: None,
            user_type: UserType::Organization,
        },
        kind: ContainerKind::Project,
    };
    (subject, repository)
}

fn transform_linear_notification(
    account: &Account,
    node: &Value,
    fetch_read: bool,
) -> Option<Notification> {
    let id = non_empty_str(node.get("id"))?;
    let read_at = non_empty_str(node.get("readAt"));
    let archived_at = non_empty_str(node.get("archivedAt"));

    if !fetch_read && (read_at.is_some() || archived_at.is_some()) {
        return None;
    }

    let unread = read_at.is_none() && archived_at.is_none();
    let updated_at = non_empty_str(node.get("updatedAt"))
        .or_else(|| non_empty_str(node.get("createdAt")))
        .map_or(DateTime::<Utc>::UNIX_EPOCH, |s| parse_rfc3339_or_epoch(&s));

    let notif_type = node
        .get("type")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();
    let reason = map_linear_reason(notif_type);

    let typename = node
        .get("__typename")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();

    let (mut subject, repository) = match typename {
        "IssueNotification" => build_issue_subject_and_repo(node, notif_type),
        "ProjectNotification" => build_project_subject_and_repo(node, notif_type),
        _ if node.get("issue").and_then(Value::as_object).is_some() => {
            build_issue_subject_and_repo(node, notif_type)
        }
        _ if node.get("project").and_then(Value::as_object).is_some() => {
            build_project_subject_and_repo(node, notif_type)
        }
        _ => build_fallback_subject_and_repo(notif_type),
    };

    let actor = extract_linear_actor(node);
    subject.author.clone_from(&actor);
    subject.user = actor;
    subject.enriched = subject.html_url.is_some() || subject.state.is_some();

    Some(Notification {
        id,
        account_id: account.id.clone(),
        forge: ForgeKind::Linear,
        unread,
        updated_at,
        reason,
        subject,
        repository,
        order: 0,
        forge_metadata: None,
    })
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used)]
    use super::*;
    use crate::http::RetryPolicy;

    #[test]
    fn validates_hostname_and_auth_tokens() {
        let http = ForgeHttpClient::new(RetryPolicy::default()).expect("http");
        let adapter = LinearAdapter::new(http);

        assert_eq!(adapter.validate_hostname("").expect("empty"), "linear.app");
        assert_eq!(
            adapter.validate_hostname("linear.app").expect("bare"),
            "linear.app"
        );
        assert_eq!(
            adapter
                .validate_hostname("https://LINEAR.APP/")
                .expect("https"),
            "linear.app"
        );
        assert!(
            adapter
                .validate_hostname("https://evil.example.com")
                .is_err()
        );

        assert_eq!(
            validate_linear_auth_value("lin_api_abc123").expect("api key"),
            "lin_api_abc123"
        );
        assert_eq!(
            validate_linear_auth_value("Bearer oauth_token_xyz").expect("oauth"),
            "Bearer oauth_token_xyz"
        );
        assert!(validate_linear_auth_value("Bearer ").is_err());
        assert!(validate_linear_auth_value("lin_api_has space").is_err());
    }
}
