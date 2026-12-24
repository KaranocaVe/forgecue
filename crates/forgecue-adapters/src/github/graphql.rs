//! GitHub GraphQL `MergeQueryBuilder` with capability gating and adaptive batch splitting.
//!
//! Matches Gitify v8.4.0 enrichment efficiency:
//! - Batches up to 50 Issues, Pull Requests, and Discussions into one aliased query
//! - Strips schema-gated selections (`stackedPullRequests`, `answeredDiscussion`,
//!   `subIssues`, `issueFields`, `issueStatuses`) based on platform/GHES version
//! - Attaches `GraphQL-Features` header (`sub_issues`, `issue_fields`) when supported
//! - Splits batches (`50 -> 25`) automatically on `"Resource limits for this query exceeded"`

use std::collections::HashMap;
use std::fmt::Write as _;

use forgecue_models::{CoreError, ErrorKind, GitHubGraphQlCapabilities, Notification, SubjectType};
use reqwest::Method;
use reqwest::header::{ACCEPT, CONTENT_TYPE, HeaderMap, HeaderName, HeaderValue};
use serde_json::{Map, Value, json};
use tokio_util::sync::CancellationToken;
use tracing::warn;
use url::Url;

use crate::http::{ForgeHttpClient, classify_http_error, insert_auth_header, insert_header};

/// Default batch size matching Gitify's `GITHUB_API_MERGE_BATCH_SIZE = 50`.
pub const MERGE_BATCH_SIZE: usize = 50;
/// Minimum batch size before stopping adaptive splits (`MIN_SPLIT_BATCH_SIZE = 25`).
pub const MIN_SPLIT_BATCH_SIZE: usize = 25;

/// Target reference extracted from a notification's REST API subject URL.
#[derive(Debug, Clone)]
pub struct GraphQlNodeTarget {
    pub notification_id: String,
    pub owner: String,
    pub repo_name: String,
    pub number: u64,
    pub subject_type: SubjectType,
}

/// Extract `(owner, repo, number)` from a GitHub Issue / PR / Discussion notification.
pub fn extract_graphql_target(notification: &Notification) -> Option<GraphQlNodeTarget> {
    if !matches!(
        notification.subject.subject_type,
        SubjectType::Issue | SubjectType::PullRequest | SubjectType::Discussion
    ) {
        return None;
    }

    let number = notification.subject.number.or_else(|| {
        notification
            .subject
            .api_url
            .as_ref()
            .and_then(|u| u.path_segments()?.next_back()?.parse::<u64>().ok())
    })?;

    let mut parts = notification.repository.full_name.splitn(2, '/');
    let owner = parts.next()?.trim().to_string();
    let repo_name = parts.next()?.trim().to_string();
    if owner.is_empty() || repo_name.is_empty() {
        return None;
    }

    Some(GraphQlNodeTarget {
        notification_id: notification.id.clone(),
        owner,
        repo_name,
        number,
        subject_type: notification.subject.subject_type,
    })
}

/// Build the `GraphQL-Features` header value for supported GitHub capabilities.
pub fn graphql_features_header(caps: GitHubGraphQlCapabilities) -> Option<String> {
    let mut feats = Vec::new();
    if caps.sub_issues {
        feats.push("sub_issues");
    }
    if caps.issue_fields {
        feats.push("issue_fields");
    }
    if feats.is_empty() {
        None
    } else {
        Some(feats.join(","))
    }
}

/// Dynamically assemble a merged GraphQL query and variables map for a slice of targets.
///
/// Only declares operation variables and helper fragments that are actually referenced
/// by the target subject types in this batch — GitHub's GraphQL validator strictly
/// rejects unused variables or unused fragment definitions.
pub fn build_merged_query(
    targets: &[GraphQlNodeTarget],
    caps: GitHubGraphQlCapabilities,
) -> (String, Value) {
    let mut include_issue_frag = false;
    let mut include_pr_frag = false;
    let mut include_disc_frag = false;

    for t in targets {
        match t.subject_type {
            SubjectType::Issue => include_issue_frag = true,
            SubjectType::PullRequest => include_pr_frag = true,
            SubjectType::Discussion => include_disc_frag = true,
            _ => {}
        }
    }

    let mut var_defs = Vec::new();
    let mut vars = Map::new();

    if include_issue_frag || include_pr_frag || include_disc_frag {
        var_defs.push("$firstLabels: Int!".to_string());
        vars.insert("firstLabels".to_string(), json!(25));
    }
    if include_issue_frag || include_pr_frag {
        var_defs.push("$lastComments: Int!".to_string());
        vars.insert("lastComments".to_string(), json!(1));
    }
    if include_issue_frag && caps.issue_fields {
        var_defs.push("$firstIssueFieldValues: Int!".to_string());
        vars.insert("firstIssueFieldValues".to_string(), json!(25));
    }
    if include_pr_frag {
        var_defs.push("$firstClosingIssues: Int!".to_string());
        var_defs.push("$lastReviews: Int!".to_string());
        var_defs.push("$firstReviewThreads: Int!".to_string());
        vars.insert("firstClosingIssues".to_string(), json!(10));
        vars.insert("lastReviews".to_string(), json!(25));
        vars.insert("firstReviewThreads".to_string(), json!(25));
    }
    if include_disc_frag {
        var_defs.push("$lastThreadedComments: Int!".to_string());
        var_defs.push("$lastReplies: Int!".to_string());
        vars.insert("lastThreadedComments".to_string(), json!(5));
        vars.insert("lastReplies".to_string(), json!(5));
    }

    let mut body_nodes = String::new();
    for (idx, t) in targets.iter().enumerate() {
        let field = match t.subject_type {
            SubjectType::Issue => format!("issue(number: $number{idx}) {{ ...IssueDetails }}"),
            SubjectType::PullRequest => {
                format!("pullRequest(number: $number{idx}) {{ ...PullRequestDetails }}")
            }
            SubjectType::Discussion => {
                format!("discussion(number: $number{idx}) {{ ...DiscussionDetails }}")
            }
            _ => continue,
        };

        var_defs.push(format!("$owner{idx}: String!"));
        var_defs.push(format!("$name{idx}: String!"));
        var_defs.push(format!("$number{idx}: Int!"));
        vars.insert(format!("owner{idx}"), json!(t.owner));
        vars.insert(format!("name{idx}"), json!(t.repo_name));
        vars.insert(format!("number{idx}"), json!(t.number));

        let _ = writeln!(
            body_nodes,
            "  node{idx}: repository(owner: $owner{idx}, name: $name{idx}) {{ {field} }}"
        );
    }

    let mut query = format!(
        "query FetchMergedNotifications({}) {{\n{}}}\n\n{}",
        var_defs.join(", "),
        body_nodes,
        COMMON_FRAGMENTS
    );

    if include_issue_frag || include_pr_frag {
        query.push('\n');
        query.push_str(MILESTONE_FRAGMENT);
    }
    if include_issue_frag {
        query.push('\n');
        query.push_str(&build_issue_fragment(caps));
    }
    if include_pr_frag {
        query.push('\n');
        query.push_str(&build_pr_fragment(caps));
    }
    if include_disc_frag {
        query.push('\n');
        query.push_str(&build_discussion_fragment(caps));
    }

    (query, Value::Object(vars))
}

/// Execute batched GraphQL enrichment with adaptive splitting (`50 -> 25`) on resource limits
/// and individual per-item fallback if a batch still fails.
pub async fn fetch_merged_fragments(
    http: &ForgeHttpClient,
    graphql_url: &Url,
    auth_header: &str,
    caps: GitHubGraphQlCapabilities,
    targets: &[GraphQlNodeTarget],
    cancel: &CancellationToken,
) -> HashMap<String, Value> {
    let mut results = HashMap::with_capacity(targets.len());
    if targets.is_empty() {
        return results;
    }

    for chunk in targets.chunks(MERGE_BATCH_SIZE) {
        if cancel.is_cancelled() {
            break;
        }
        let chunk_map =
            fetch_batch_adaptive(http, graphql_url, auth_header, caps, chunk, cancel).await;
        results.extend(chunk_map);
    }

    // Fallback to individual single-node query for any missing items (matching Gitify)
    for target in targets {
        if cancel.is_cancelled() {
            break;
        }
        if !results.contains_key(&target.notification_id)
            && let Ok(mut single) = execute_graphql_batch(
                http,
                graphql_url,
                auth_header,
                caps,
                std::slice::from_ref(target),
                cancel,
            )
            .await
            && let Some(val) = single.remove(&target.notification_id)
        {
            results.insert(target.notification_id.clone(), val);
        }
    }

    results
}

fn fetch_batch_adaptive<'a>(
    http: &'a ForgeHttpClient,
    graphql_url: &'a Url,
    auth_header: &'a str,
    caps: GitHubGraphQlCapabilities,
    batch: &'a [GraphQlNodeTarget],
    cancel: &'a CancellationToken,
) -> std::pin::Pin<Box<dyn std::future::Future<Output = HashMap<String, Value>> + Send + 'a>> {
    Box::pin(async move {
        match execute_graphql_batch(http, graphql_url, auth_header, caps, batch, cancel).await {
            Ok(map) => map,
            Err(err)
                if err
                    .message
                    .contains("Resource limits for this query exceeded")
                    && batch.len() > MIN_SPLIT_BATCH_SIZE =>
            {
                let mid = batch.len().div_ceil(2);
                let (left, right) = batch.split_at(mid);
                let (mut lmap, rmap) = futures::future::join(
                    fetch_batch_adaptive(http, graphql_url, auth_header, caps, left, cancel),
                    fetch_batch_adaptive(http, graphql_url, auth_header, caps, right, cancel),
                )
                .await;
                lmap.extend(rmap);
                lmap
            }
            Err(err) => {
                warn!(
                    batch_size = batch.len(),
                    error = %err,
                    "GitHub GraphQL merged batch failed; will fall back per-item"
                );
                HashMap::new()
            }
        }
    })
}

async fn execute_graphql_batch(
    http: &ForgeHttpClient,
    graphql_url: &Url,
    auth_header: &str,
    caps: GitHubGraphQlCapabilities,
    batch: &[GraphQlNodeTarget],
    cancel: &CancellationToken,
) -> Result<HashMap<String, Value>, CoreError> {
    let (query, variables) = build_merged_query(batch, caps);
    let payload = serde_json::to_vec(&json!({
        "query": query,
        "variables": variables,
    }))
    .map_err(|e| CoreError::new(ErrorKind::Unknown, format!("serialize graphql: {e}")))?;

    let mut headers = HeaderMap::new();
    headers.insert(ACCEPT, HeaderValue::from_static("application/json"));
    headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));
    insert_auth_header(&mut headers, auth_header)?;
    if let Some(features) = graphql_features_header(caps) {
        insert_header(
            &mut headers,
            HeaderName::from_static("graphql-features"),
            &features,
        )?;
    }

    let resp = http
        .send(
            Method::POST,
            graphql_url.clone(),
            headers,
            Some(payload),
            cancel,
        )
        .await?;
    let status = resp.status();
    let resp_headers = resp.headers().clone();
    if !status.is_success() {
        return Err(classify_http_error(
            "GitHub GraphQL",
            status,
            &resp_headers,
            None,
        ));
    }

    let json: Value = resp.json().await.map_err(|e| {
        CoreError::new(
            ErrorKind::Unknown,
            format!("invalid GraphQL JSON response: {e}"),
        )
    })?;

    if let Some(errors) = json.get("errors").and_then(Value::as_array)
        && !errors.is_empty()
    {
        let joined: String = errors
            .iter()
            .filter_map(|e| e.get("message").and_then(Value::as_str))
            .collect::<Vec<_>>()
            .join("; ");
        if joined.contains("Resource limits for this query exceeded") {
            return Err(CoreError::new(ErrorKind::RateLimited, joined));
        }
        // If partial `data` is still returned alongside non-fatal errors (e.g. one deleted repo),
        // extract available nodes cleanly instead of dropping the whole batch.
        if json.get("data").and_then(Value::as_object).is_none() {
            let kind = if joined.contains("Bad credentials") {
                ErrorKind::BadCredentials
            } else if joined.to_ascii_lowercase().contains("rate limit") {
                ErrorKind::RateLimited
            } else {
                ErrorKind::Unknown
            };
            return Err(CoreError::new(
                kind,
                format!("GitHub GraphQL error: {joined}"),
            ));
        }
    }

    let mut out = HashMap::with_capacity(batch.len());
    if let Some(data) = json.get("data").and_then(Value::as_object) {
        for (idx, target) in batch.iter().enumerate() {
            let alias = format!("node{idx}");
            if let Some(repo_obj) = data.get(&alias).and_then(Value::as_object) {
                let inner_key = match target.subject_type {
                    SubjectType::Issue => "issue",
                    SubjectType::PullRequest => "pullRequest",
                    SubjectType::Discussion => "discussion",
                    _ => continue,
                };
                if let Some(val) = repo_obj.get(inner_key)
                    && !val.is_null()
                {
                    out.insert(target.notification_id.clone(), val.clone());
                }
            }
        }
    }

    Ok(out)
}

const COMMON_FRAGMENTS: &str = r"
fragment AuthorFields on Actor {
  login
  htmlUrl: url
  avatarUrl
  type: __typename
  ... on EnterpriseUserAccount { name }
  ... on User { name }
}

fragment ReactionGroupFields on ReactionGroup {
  content
  reactors { totalCount }
}

fragment LabelFields on Label {
  name
  color
}
";

const MILESTONE_FRAGMENT: &str = r"
fragment MilestoneFields on Milestone {
  state
  title
}
";

fn build_issue_fragment(caps: GitHubGraphQlCapabilities) -> String {
    let mut extra = String::new();
    if caps.issue_statuses {
        extra.push_str("\n  status { name category { key state stateReason } }");
    }
    if caps.sub_issues {
        extra.push_str(
            "\n  parent { number title url }\n  subIssuesSummary { total completed percentCompleted }",
        );
    }
    if caps.issue_fields {
        extra.push_str(
            r"
  issueFieldValues(first: $firstIssueFieldValues) {
    nodes {
      __typename
      ... on IssueFieldSingleSelectValue { name color field { ... on IssueFieldSingleSelect { name } } }
      ... on IssueFieldMultiSelectValue { options { name color } field { ... on IssueFieldMultiSelect { name } } }
      ... on IssueFieldTextValue { textValue: value field { ... on IssueFieldText { name } } }
      ... on IssueFieldNumberValue { numberValue: value field { ... on IssueFieldNumber { name } } }
      ... on IssueFieldDateValue { dateValue: value field { ... on IssueFieldDate { name } } }
    }
  }",
        );
    }
    format!(
        r"fragment IssueDetails on Issue {{
  __typename
  number
  title
  url
  state
  stateReason
  milestone {{ ...MilestoneFields }}
  author {{ ...AuthorFields }}
  comments(last: $lastComments) {{
    totalCount
    nodes {{
      url
      author {{ ...AuthorFields }}
      reactions {{ totalCount }}
      reactionGroups {{ ...ReactionGroupFields }}
    }}
  }}
  labels(first: $firstLabels) {{
    totalCount
    nodes {{ ...LabelFields }}
  }}
  issueType {{ name color }}{extra}
  reactions {{ totalCount }}
  reactionGroups {{ ...ReactionGroupFields }}
}}"
    )
}

fn build_pr_fragment(caps: GitHubGraphQlCapabilities) -> String {
    let stack = if caps.stacked_pull_requests {
        "\n  stackEntry { position stack { size } }"
    } else {
        ""
    };
    format!(
        r"fragment PullRequestDetails on PullRequest {{
  __typename
  number
  title
  url
  state
  merged
  isDraft
  isInMergeQueue
  reviewDecision
  milestone {{ ...MilestoneFields }}
  author {{ ...AuthorFields }}
  comments(last: $lastComments) {{
    totalCount
    nodes {{
      updatedAt
      url
      author {{ ...AuthorFields }}
      reactions {{ totalCount }}
      reactionGroups {{ ...ReactionGroupFields }}
    }}
  }}
  reviewRequests(first: 10) {{
    nodes {{
      requestedReviewer {{
        __typename
        ... on User {{ login }}
        ... on Team {{ __typename }}
      }}
    }}
  }}
  reviews(last: $lastReviews) {{
    totalCount
    nodes {{
      state
      submittedAt
      url
      author {{ ...AuthorFields }}
    }}
  }}
  reviewThreads(first: $firstReviewThreads) {{
    nodes {{
      isResolved
      comments(first: 1) {{
        nodes {{
          author {{ ...AuthorFields }}
        }}
      }}
    }}
  }}
  labels(first: $firstLabels) {{
    totalCount
    nodes {{ ...LabelFields }}
  }}
  closingIssuesReferences(first: $firstClosingIssues) {{
    nodes {{ number url }}
  }}{stack}
  reactions {{ totalCount }}
  reactionGroups {{ ...ReactionGroupFields }}
  statusCheckRollup {{
    state
    contexts {{
      checkRunCountsByState {{ state count }}
      statusContextCountsByState {{ state count }}
    }}
  }}
}}"
    )
}

fn build_discussion_fragment(caps: GitHubGraphQlCapabilities) -> String {
    let answered = if caps.answered_discussion {
        "\n  isAnswered"
    } else {
        ""
    };
    format!(
        r"fragment DiscussionDetails on Discussion {{
  __typename
  number
  title
  stateReason{answered}
  url
  author {{ ...AuthorFields }}
  comments(last: $lastThreadedComments) {{
    totalCount
    nodes {{
      createdAt
      url
      author {{ ...AuthorFields }}
      reactions {{ totalCount }}
      reactionGroups {{ ...ReactionGroupFields }}
      replies(last: $lastReplies) {{
        totalCount
        nodes {{
          createdAt
          url
          author {{ ...AuthorFields }}
          reactions {{ totalCount }}
          reactionGroups {{ ...ReactionGroupFields }}
        }}
      }}
    }}
  }}
  labels(first: $firstLabels) {{
    totalCount
    nodes {{ ...LabelFields }}
  }}
  reactions {{ totalCount }}
  reactionGroups {{ ...ReactionGroupFields }}
}}"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gated_capabilities_strip_unsupported_fields_for_ghes_311() {
        let caps = GitHubGraphQlCapabilities {
            stacked_pull_requests: false,
            answered_discussion: false,
            sub_issues: false,
            issue_fields: false,
            issue_statuses: false,
        };
        let targets = vec![
            GraphQlNodeTarget {
                notification_id: "1".to_string(),
                owner: "org".to_string(),
                repo_name: "repo".to_string(),
                number: 42,
                subject_type: SubjectType::Issue,
            },
            GraphQlNodeTarget {
                notification_id: "2".to_string(),
                owner: "org".to_string(),
                repo_name: "repo".to_string(),
                number: 7,
                subject_type: SubjectType::PullRequest,
            },
            GraphQlNodeTarget {
                notification_id: "3".to_string(),
                owner: "org".to_string(),
                repo_name: "repo".to_string(),
                number: 9,
                subject_type: SubjectType::Discussion,
            },
        ];
        let (query, vars) = build_merged_query(&targets, caps);
        assert!(!query.contains("stackEntry"));
        assert!(!query.contains("isAnswered"));
        assert!(!query.contains("subIssuesSummary"));
        assert!(!query.contains("issueFieldValues"));
        assert!(!query.contains("firstIssueFieldValues"));
        assert!(vars.get("firstIssueFieldValues").is_none());
        assert!(graphql_features_header(caps).is_none());
    }

    #[test]
    fn merged_query_declares_only_variables_and_fragments_used_by_batch() {
        let caps =
            GitHubGraphQlCapabilities::for_github(forgecue_models::PlatformKind::GitHubCloud, None);

        let issue_only = vec![GraphQlNodeTarget {
            notification_id: "1".to_string(),
            owner: "org".to_string(),
            repo_name: "repo".to_string(),
            number: 1,
            subject_type: SubjectType::Issue,
        }];
        let (q_issue, v_issue) = build_merged_query(&issue_only, caps);
        assert!(!q_issue.contains("$lastThreadedComments"));
        assert!(!q_issue.contains("$lastReplies"));
        assert!(!q_issue.contains("$lastReviews"));
        assert!(!q_issue.contains("$firstClosingIssues"));
        assert!(v_issue.get("lastThreadedComments").is_none());
        assert!(q_issue.contains("MilestoneFields"));

        let disc_only = vec![GraphQlNodeTarget {
            notification_id: "3".to_string(),
            owner: "org".to_string(),
            repo_name: "repo".to_string(),
            number: 3,
            subject_type: SubjectType::Discussion,
        }];
        let (q_disc, v_disc) = build_merged_query(&disc_only, caps);
        assert!(q_disc.contains("$lastThreadedComments"));
        assert!(q_disc.contains("$lastReplies"));
        assert!(!q_disc.contains("$lastComments"));
        assert!(!q_disc.contains("MilestoneFields"));
        assert!(v_disc.get("lastComments").is_none());
    }
}
