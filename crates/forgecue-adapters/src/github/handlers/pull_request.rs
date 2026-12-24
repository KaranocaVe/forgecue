//! GitHub Pull Request GraphQL enrichment handler.

use std::collections::BTreeMap;

use chrono::{DateTime, Utc};
use forgecue_models::{
    Account, CheckStatus, CheckSummary, LinkedIssue, NotificationUser, PullRequestReviewer,
    ReviewDecision, ReviewRequestType, ReviewState, Subject, SubjectState,
};
use serde_json::Value;

use super::common::{
    format_github_actor, parse_actor, parse_labels, parse_milestone, parse_reactions, parse_rfc3339,
};
use crate::http::parse_safe_web_url;

/// Apply a GraphQL `PullRequestDetails` fragment onto `subject`.
pub fn apply_pull_request_fragment(
    account: &Account,
    updated_at: DateTime<Utc>,
    subject: &mut Subject,
    node: &Value,
) {
    subject.number = node
        .get("number")
        .and_then(Value::as_u64)
        .or(subject.number);

    let pr_state = resolve_pr_state(node);
    subject.state = pr_state;

    // Review decision only set when PR state is OPEN (matching Gitify)
    subject.review_decision = if pr_state == Some(SubjectState::Open) {
        match node.get("reviewDecision").and_then(Value::as_str) {
            Some("APPROVED") => Some(ReviewDecision::Approved),
            Some("CHANGES_REQUESTED") => Some(ReviewDecision::ChangesRequested),
            Some("REVIEW_REQUIRED") => Some(ReviewDecision::ReviewRequired),
            _ => None,
        }
    } else {
        None
    };

    let author = node.get("author").and_then(parse_actor);
    let last_comment = node
        .pointer("/comments/nodes")
        .and_then(Value::as_array)
        .and_then(|arr| arr.last());
    let commenter = last_comment
        .and_then(|c| c.get("author"))
        .and_then(parse_actor);

    let activity = find_closest_activity(updated_at, last_comment, commenter.as_ref(), node);

    subject.author.clone_from(&author);
    subject.commenter.clone_from(&commenter);
    subject.user = activity.actor.or(commenter).or(author);
    subject.comment_count = node
        .pointer("/comments/totalCount")
        .and_then(Value::as_u64)
        .map(|v| v as u32);

    let html_url_str = activity
        .url
        .as_deref()
        .or_else(|| node.get("url").and_then(Value::as_str));
    if let Some(u) = html_url_str.and_then(parse_safe_web_url) {
        subject.html_url = Some(u);
    }

    subject.review_requested = collect_review_requests(account, node);
    subject.reviewers = collect_reviewers_and_threads(account, node);

    parse_labels(node, subject);
    subject.milestone = node.get("milestone").and_then(parse_milestone);
    subject.linked_issues = parse_linked_issues(node);
    apply_stack_info(node, subject);
    subject.checks = parse_check_summary(node);

    let reaction_source = if activity.is_comment {
        last_comment.unwrap_or(node)
    } else {
        node
    };
    parse_reactions(reaction_source, subject);

    subject.enriched = true;
}

/// Resolve PR state: closed/merged takes precedence over `isDraft` (GitHub keeps `isDraft: true`
/// on closed draft PRs).
fn resolve_pr_state(node: &Value) -> Option<SubjectState> {
    let base_state = node
        .get("state")
        .and_then(Value::as_str)
        .and_then(SubjectState::from_forge_str);
    if matches!(
        base_state,
        Some(SubjectState::Closed | SubjectState::Merged)
    ) {
        return base_state;
    }
    if node
        .get("isDraft")
        .and_then(Value::as_bool)
        .unwrap_or(false)
    {
        return Some(SubjectState::Draft);
    }
    if node
        .get("isInMergeQueue")
        .and_then(Value::as_bool)
        .unwrap_or(false)
    {
        return Some(SubjectState::MergeQueue);
    }
    base_state
}

struct ClosestActivity {
    actor: Option<NotificationUser>,
    url: Option<String>,
    is_comment: bool,
}

fn find_closest_activity(
    updated_at: DateTime<Utc>,
    last_comment: Option<&Value>,
    commenter: Option<&NotificationUser>,
    node: &Value,
) -> ClosestActivity {
    let mut best = ClosestActivity {
        actor: None,
        url: None,
        is_comment: false,
    };
    let mut best_delta = i64::MAX;

    if let Some(c) = last_comment
        && let Some(ts) = c
            .get("updatedAt")
            .and_then(Value::as_str)
            .and_then(parse_rfc3339)
    {
        best_delta = (updated_at - ts).num_milliseconds().abs();
        best.actor = commenter.cloned();
        best.url = c
            .get("url")
            .and_then(Value::as_str)
            .map(ToString::to_string);
        best.is_comment = true;
    }

    if let Some(reviews) = node.pointer("/reviews/nodes").and_then(Value::as_array) {
        for rev in reviews {
            if let Some(ts) = rev
                .get("submittedAt")
                .and_then(Value::as_str)
                .and_then(parse_rfc3339)
            {
                let delta = (updated_at - ts).num_milliseconds().abs();
                if delta < best_delta {
                    best_delta = delta;
                    best.actor = rev.get("author").and_then(parse_actor);
                    best.url = rev
                        .get("url")
                        .and_then(Value::as_str)
                        .map(ToString::to_string);
                    best.is_comment = false;
                }
            }
        }
    }

    best
}

fn collect_review_requests(account: &Account, node: &Value) -> Vec<ReviewRequestType> {
    let mut req_types = Vec::new();
    let Some(reqs) = node
        .pointer("/reviewRequests/nodes")
        .and_then(Value::as_array)
    else {
        return req_types;
    };
    for req in reqs {
        if let Some(rr) = req.get("requestedReviewer").and_then(Value::as_object) {
            match rr.get("__typename").and_then(Value::as_str) {
                Some("User")
                    if rr
                        .get("login")
                        .and_then(Value::as_str)
                        .is_some_and(|l| l.eq_ignore_ascii_case(&account.user.login)) =>
                {
                    if !req_types.contains(&ReviewRequestType::Direct) {
                        req_types.push(ReviewRequestType::Direct);
                    }
                }
                Some("Team") if !req_types.contains(&ReviewRequestType::Team) => {
                    req_types.push(ReviewRequestType::Team);
                }
                _ => {}
            }
        }
    }
    req_types
}

/// Merge reviews + review thread counts per formatted actor.
///
/// Sorts reviews chronologically by parsed timestamp and avoids letting a subsequent
/// `COMMENTED` review clobber an active `APPROVED` or `CHANGES_REQUESTED` decision.
fn collect_reviewers_and_threads(account: &Account, node: &Value) -> Vec<PullRequestReviewer> {
    let mut reviewer_map: BTreeMap<String, PullRequestReviewer> = BTreeMap::new();

    if let Some(reviews) = node.pointer("/reviews/nodes").and_then(Value::as_array) {
        let mut sorted: Vec<(DateTime<Utc>, &Value)> = reviews
            .iter()
            .map(|r| {
                let ts = r
                    .get("submittedAt")
                    .and_then(Value::as_str)
                    .and_then(parse_rfc3339)
                    .unwrap_or(DateTime::<Utc>::UNIX_EPOCH);
                (ts, r)
            })
            .collect();
        sorted.sort_by_key(|(ts, _)| *ts);

        for (_, rev) in sorted {
            if let Some(actor) = rev.get("author").and_then(parse_actor) {
                let display = format_github_actor(account, &actor);
                let next_state = match rev.get("state").and_then(Value::as_str) {
                    Some("APPROVED") => Some(ReviewState::Approved),
                    Some("CHANGES_REQUESTED") => Some(ReviewState::ChangesRequested),
                    Some("COMMENTED") => Some(ReviewState::Commented),
                    Some("DISMISSED") => Some(ReviewState::Dismissed),
                    Some("PENDING") => Some(ReviewState::Pending),
                    _ => None,
                };
                reviewer_map
                    .entry(display.clone())
                    .and_modify(|e| {
                        let keep_decision = matches!(
                            e.state,
                            Some(ReviewState::Approved | ReviewState::ChangesRequested)
                        ) && next_state == Some(ReviewState::Commented);
                        if !keep_decision && next_state.is_some() {
                            e.state = next_state;
                        }
                    })
                    .or_insert(PullRequestReviewer {
                        user: display,
                        state: next_state,
                        resolved_threads: 0,
                        total_threads: 0,
                    });
            }
        }
    }

    if let Some(threads) = node
        .pointer("/reviewThreads/nodes")
        .and_then(Value::as_array)
    {
        for thread in threads {
            let resolved = thread
                .get("isResolved")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let display = thread
                .pointer("/comments/nodes/0/author")
                .and_then(parse_actor)
                .map(|actor| format_github_actor(account, &actor))
                .or_else(|| {
                    thread
                        .pointer("/comments/nodes/0/author/login")
                        .and_then(Value::as_str)
                        .map(ToString::to_string)
                });
            if let Some(user_display) = display {
                let entry = reviewer_map.entry(user_display.clone()).or_insert_with(|| {
                    PullRequestReviewer {
                        user: user_display,
                        state: None,
                        resolved_threads: 0,
                        total_threads: 0,
                    }
                });
                entry.total_threads += 1;
                if resolved {
                    entry.resolved_threads += 1;
                }
            }
        }
    }

    reviewer_map.into_values().collect()
}

fn parse_linked_issues(node: &Value) -> Vec<LinkedIssue> {
    node.pointer("/closingIssuesReferences/nodes")
        .and_then(Value::as_array)
        .map(|linked| {
            linked
                .iter()
                .filter_map(|item| {
                    let number = item.get("number").and_then(Value::as_u64)?;
                    let url = item
                        .get("url")
                        .and_then(Value::as_str)
                        .and_then(parse_safe_web_url)?;
                    Some(LinkedIssue { number, url })
                })
                .collect()
        })
        .unwrap_or_default()
}

fn apply_stack_info(node: &Value, subject: &mut Subject) {
    if let Some(se) = node.get("stackEntry").and_then(Value::as_object) {
        subject.is_stacked = true;
        subject.stack_position = se.get("position").and_then(Value::as_u64).map(|v| v as u32);
        subject.stack_depth = se
            .get("stack")
            .and_then(|s| s.get("size"))
            .and_then(Value::as_u64)
            .map(|v| v as u32);
    }
}

fn parse_check_summary(node: &Value) -> Option<CheckSummary> {
    let contexts = node.pointer("/statusCheckRollup/contexts")?;
    let mut passed = 0u32;
    let mut failed = 0u32;
    let mut pending = 0u32;

    for key in ["checkRunCountsByState", "statusContextCountsByState"] {
        if let Some(arr) = contexts.get(key).and_then(Value::as_array) {
            for entry in arr {
                let count = entry.get("count").and_then(Value::as_u64).unwrap_or(0) as u32;
                match entry.get("state").and_then(Value::as_str).unwrap_or("") {
                    "SUCCESS" | "NEUTRAL" | "SKIPPED" => passed += count,
                    "FAILURE" | "ERROR" | "TIMED_OUT" | "STARTUP_FAILURE" | "ACTION_REQUIRED"
                    | "CANCELLED" => failed += count,
                    _ => pending += count,
                }
            }
        }
    }

    let total = passed + failed + pending;
    if total == 0 {
        return None;
    }
    let status = if failed > 0 {
        CheckStatus::Failure
    } else if pending > 0 {
        CheckStatus::Pending
    } else {
        CheckStatus::Success
    };
    Some(CheckSummary {
        status,
        passed,
        failed,
        pending,
        total,
    })
}
