//! GitHub Discussion GraphQL enrichment handler.

use chrono::{DateTime, Utc};
use forgecue_models::{Subject, SubjectState};
use serde_json::Value;

use super::common::{parse_actor, parse_labels, parse_reactions, parse_rfc3339};
use crate::http::parse_safe_web_url;

/// Apply a GraphQL `DiscussionDetails` fragment onto `subject`.
pub fn apply_discussion_fragment(updated_at: DateTime<Utc>, subject: &mut Subject, node: &Value) {
    subject.number = node
        .get("number")
        .and_then(Value::as_u64)
        .or(subject.number);

    let mut state = SubjectState::Open;
    if node.get("isAnswered").and_then(Value::as_bool) == Some(true) {
        state = SubjectState::Answered;
    }
    if let Some(reason) = node
        .get("stateReason")
        .and_then(Value::as_str)
        .and_then(SubjectState::from_forge_str)
    {
        state = reason;
    }
    subject.state = Some(state);

    let author = node.get("author").and_then(parse_actor);
    subject.comment_count = node
        .pointer("/comments/totalCount")
        .and_then(Value::as_u64)
        .map(|v| v as u32);

    // Find closest comment or reply to `notification.updated_at`
    let mut best_comment: Option<&Value> = None;
    let mut best_delta = i64::MAX;
    if let Some(comments) = node.pointer("/comments/nodes").and_then(Value::as_array) {
        for c in comments {
            if let Some(ts) = c
                .get("createdAt")
                .and_then(Value::as_str)
                .and_then(parse_rfc3339)
            {
                let d = (updated_at - ts).num_milliseconds().abs();
                if d < best_delta {
                    best_delta = d;
                    best_comment = Some(c);
                }
            }
            if let Some(replies) = c.pointer("/replies/nodes").and_then(Value::as_array) {
                for r in replies {
                    if let Some(ts) = r
                        .get("createdAt")
                        .and_then(Value::as_str)
                        .and_then(parse_rfc3339)
                    {
                        let d = (updated_at - ts).num_milliseconds().abs();
                        if d < best_delta {
                            best_delta = d;
                            best_comment = Some(r);
                        }
                    }
                }
            }
        }
    }

    let commenter = best_comment
        .and_then(|c| c.get("author"))
        .and_then(parse_actor);
    subject.author.clone_from(&author);
    subject.commenter.clone_from(&commenter);
    subject.user = commenter.or(author);

    let html_url_str = best_comment
        .and_then(|c| c.get("url"))
        .and_then(Value::as_str)
        .or_else(|| node.get("url").and_then(Value::as_str));
    if let Some(u) = html_url_str.and_then(parse_safe_web_url) {
        subject.html_url = Some(u);
    }

    parse_labels(node, subject);
    parse_reactions(best_comment.unwrap_or(node), subject);
    subject.enriched = true;
}
