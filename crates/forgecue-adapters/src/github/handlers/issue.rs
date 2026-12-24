//! GitHub Issue GraphQL enrichment handler.

use forgecue_models::{
    IssueField, IssueStatus, IssueStatusKind, IssueType, ParentIssue, SubIssueProgress, Subject,
    SubjectState,
};
use serde_json::Value;

use super::common::{
    map_accent_color, parse_actor, parse_labels, parse_milestone, parse_reactions,
};
use crate::http::parse_safe_web_url;

/// Apply a GraphQL `IssueDetails` fragment onto `subject`.
pub fn apply_issue_fragment(subject: &mut Subject, node: &Value) {
    subject.number = node
        .get("number")
        .and_then(Value::as_u64)
        .or(subject.number);

    // State precedence: status.category.stateReason ?? status.category.state ?? stateReason ?? state
    let state_str = node
        .pointer("/status/category/stateReason")
        .and_then(Value::as_str)
        .or_else(|| {
            node.pointer("/status/category/state")
                .and_then(Value::as_str)
        })
        .or_else(|| node.get("stateReason").and_then(Value::as_str))
        .or_else(|| node.get("state").and_then(Value::as_str));
    if let Some(s) = state_str.and_then(SubjectState::from_forge_str) {
        subject.state = Some(s);
    }

    let author = node.get("author").and_then(parse_actor);
    let last_comment = node
        .pointer("/comments/nodes")
        .and_then(Value::as_array)
        .and_then(|arr| arr.last());
    let commenter = last_comment
        .and_then(|c| c.get("author"))
        .and_then(parse_actor);

    subject.author.clone_from(&author);
    subject.commenter.clone_from(&commenter);
    subject.user = commenter.or(author);
    subject.comment_count = node
        .pointer("/comments/totalCount")
        .and_then(Value::as_u64)
        .map(|v| v as u32);

    let html_url_str = last_comment
        .and_then(|c| c.get("url"))
        .and_then(Value::as_str)
        .or_else(|| node.get("url").and_then(Value::as_str));
    if let Some(u) = html_url_str.and_then(parse_safe_web_url) {
        subject.html_url = Some(u);
    }

    parse_labels(node, subject);
    subject.milestone = node.get("milestone").and_then(parse_milestone);
    apply_issue_type_and_status(node, subject);
    apply_issue_hierarchy(node, subject);
    subject.issue_fields = parse_issue_fields(node);

    // Comment reactions override issue reactions (exact Gitify rule)
    parse_reactions(last_comment.unwrap_or(node), subject);
    subject.enriched = true;
}

fn apply_issue_type_and_status(node: &Value, subject: &mut Subject) {
    if let Some(it) = node.get("issueType").and_then(Value::as_object)
        && let Some(name) = it.get("name").and_then(Value::as_str)
    {
        subject.issue_type = Some(IssueType {
            name: name.to_string(),
            color: map_accent_color(it.get("color").and_then(Value::as_str)),
        });
    }

    if let Some(st) = node.get("status").and_then(Value::as_object)
        && let Some(name) = st.get("name").and_then(Value::as_str)
    {
        let key = st
            .get("category")
            .and_then(|c| c.get("key"))
            .and_then(Value::as_str)
            .unwrap_or("");
        let kind = match key.to_ascii_lowercase().as_str() {
            "backlog" => IssueStatusKind::Backlog,
            "planned" | "todo" => IssueStatusKind::Todo,
            "started" => {
                if name.eq_ignore_ascii_case("in review") {
                    IssueStatusKind::InReview
                } else {
                    IssueStatusKind::InProgress
                }
            }
            "completed" | "done" => IssueStatusKind::Done,
            "not_planned" => IssueStatusKind::NotPlanned,
            "duplicate" => IssueStatusKind::Duplicate,
            _ => IssueStatusKind::Unknown,
        };
        subject.issue_status = Some(IssueStatus {
            name: name.to_string(),
            kind,
        });
    }
}

fn apply_issue_hierarchy(node: &Value, subject: &mut Subject) {
    if let Some(parent) = node.get("parent").and_then(Value::as_object)
        && let (Some(num), Some(title), Some(url)) = (
            parent.get("number").and_then(Value::as_u64),
            parent.get("title").and_then(Value::as_str),
            parent
                .get("url")
                .and_then(Value::as_str)
                .and_then(parse_safe_web_url),
        )
    {
        subject.parent_issue = Some(ParentIssue {
            number: num,
            title: title.to_string(),
            url,
        });
    }

    if let Some(sub) = node.get("subIssuesSummary").and_then(Value::as_object) {
        let total = sub.get("total").and_then(Value::as_u64).unwrap_or(0) as u32;
        if total > 0 {
            let completed = sub.get("completed").and_then(Value::as_u64).unwrap_or(0) as u32;
            let pct = sub
                .get("percentCompleted")
                .and_then(Value::as_u64)
                .unwrap_or(0)
                .min(100) as u8;
            subject.sub_issue_progress = Some(SubIssueProgress {
                total,
                completed,
                percent_completed: pct,
            });
        }
    }
}

fn parse_issue_fields(node: &Value) -> Vec<IssueField> {
    let Some(nodes) = node
        .pointer("/issueFieldValues/nodes")
        .and_then(Value::as_array)
    else {
        return Vec::new();
    };

    let mut out = Vec::new();
    for item in nodes {
        let field_name = item
            .pointer("/field/name")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        if field_name.is_empty() {
            continue;
        }
        match item.get("__typename").and_then(Value::as_str) {
            Some("IssueFieldSingleSelectValue") => {
                if let Some(v) = item.get("name").and_then(Value::as_str) {
                    out.push(IssueField {
                        name: field_name,
                        value: v.to_string(),
                        fill_color: item
                            .get("color")
                            .and_then(Value::as_str)
                            .map(ToString::to_string),
                    });
                }
            }
            Some("IssueFieldMultiSelectValue") => {
                if let Some(opts) = item.get("options").and_then(Value::as_array) {
                    for opt in opts {
                        if let Some(v) = opt.get("name").and_then(Value::as_str) {
                            out.push(IssueField {
                                name: field_name.clone(),
                                value: v.to_string(),
                                fill_color: opt
                                    .get("color")
                                    .and_then(Value::as_str)
                                    .map(ToString::to_string),
                            });
                        }
                    }
                }
            }
            Some("IssueFieldTextValue") => {
                if let Some(v) = item.get("textValue").and_then(Value::as_str) {
                    out.push(IssueField {
                        name: field_name,
                        value: v.to_string(),
                        fill_color: None,
                    });
                }
            }
            Some("IssueFieldNumberValue") => {
                if let Some(v) = item.get("numberValue") {
                    out.push(IssueField {
                        name: field_name,
                        value: v.to_string(),
                        fill_color: None,
                    });
                }
            }
            Some("IssueFieldDateValue") => {
                if let Some(v) = item.get("dateValue").and_then(Value::as_str) {
                    out.push(IssueField {
                        name: field_name,
                        value: v.to_string(),
                        fill_color: None,
                    });
                }
            }
            _ => {}
        }
    }
    out
}
