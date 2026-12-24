//! All 12 specialized GitHub subject enrichment handlers matching Gitify v8.4.0.
//!
//! - GraphQL-enriched: `Issue`, `PullRequest`, `Discussion`
//! - REST-enriched: `Commit`, `Release`
//! - Local synthesis / regex: `AgentSessionThread`, `CheckSuite`, `WorkflowRun`
//! - Default pass-through: `RepositoryAdvisory`, `RepositoryDependabotAlertsThread`,
//!   `RepositoryInvitation`, `RepositoryVulnerabilityAlert`, `Other`

use std::collections::BTreeMap;
use std::sync::OnceLock;

use chrono::{DateTime, Utc};
use forgecue_models::{
    AccentColor, Account, CheckStatus, CheckSummary, IssueField, IssueStatus, IssueStatusKind,
    IssueType, Label, LinkedIssue, Milestone, Notification, NotificationUser, ParentIssue,
    PullRequestReviewer, ReactionContent, ReactionGroup, ReviewDecision, ReviewRequestType,
    ReviewState, SubIssueProgress, Subject, SubjectState, SubjectType, UserType,
};
use regex::Regex;
use serde_json::Value;
use url::Url;

/// Format a GitHub notification actor display name (Bots & EMU accounts).
pub fn format_github_actor(account: &Account, user: &NotificationUser) -> String {
    if user.user_type == UserType::Bot
        && let Some(url) = &user.html_url
        && let Some(slug) = url
            .path()
            .strip_prefix("/apps/")
            .map(|s| s.trim_end_matches('/'))
            .filter(|s| !s.is_empty())
    {
        if slug == "copilot-pull-request-reviewer" {
            return "copilot[ai]".to_string();
        }
        return format!("{slug}[bot]");
    }

    let account_emu_suffix = account
        .user
        .login
        .rfind('_')
        .map(|idx| &account.user.login[idx..]);
    let is_emu = user.user_type == UserType::EnterpriseUserAccount
        || account_emu_suffix.is_some_and(|suf| user.login.ends_with(suf));
    if is_emu && let Some(name) = user.name.as_deref().filter(|n| !n.trim().is_empty()) {
        return format!("{name} ({})", user.login);
    }

    user.login.clone()
}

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
    if let Some(u) = html_url_str.and_then(|s| Url::parse(s).ok()) {
        subject.html_url = Some(u);
    }

    parse_labels(node, subject);
    subject.milestone = node.get("milestone").and_then(parse_milestone);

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

    if let Some(parent) = node.get("parent").and_then(Value::as_object)
        && let (Some(num), Some(title), Some(url)) = (
            parent.get("number").and_then(Value::as_u64),
            parent.get("title").and_then(Value::as_str),
            parent
                .get("url")
                .and_then(Value::as_str)
                .and_then(|u| Url::parse(u).ok()),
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

    subject.issue_fields = parse_issue_fields(node);

    // Comment reactions override issue reactions (exact Gitify rule)
    let reaction_source = last_comment.unwrap_or(node);
    parse_reactions(reaction_source, subject);

    subject.enriched = true;
}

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

    let is_draft = node
        .get("isDraft")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let in_merge_queue = node
        .get("isInMergeQueue")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let pr_state = if is_draft {
        Some(SubjectState::Draft)
    } else if in_merge_queue {
        Some(SubjectState::MergeQueue)
    } else {
        node.get("state")
            .and_then(Value::as_str)
            .and_then(SubjectState::from_forge_str)
    };
    subject.state = pr_state;

    // Review decision only set when PR state is OPEN (matching Gitify)
    if pr_state == Some(SubjectState::Open) {
        subject.review_decision = match node.get("reviewDecision").and_then(Value::as_str) {
            Some("APPROVED") => Some(ReviewDecision::Approved),
            Some("CHANGES_REQUESTED") => Some(ReviewDecision::ChangesRequested),
            Some("REVIEW_REQUIRED") => Some(ReviewDecision::ReviewRequired),
            _ => None,
        };
    } else {
        subject.review_decision = None;
    }

    let author = node.get("author").and_then(parse_actor);
    let last_comment = node
        .pointer("/comments/nodes")
        .and_then(Value::as_array)
        .and_then(|arr| arr.last());
    let commenter = last_comment
        .and_then(|c| c.get("author"))
        .and_then(parse_actor);

    // Determine closest activity (comment vs review) to notification.updated_at
    let mut best_activity_actor: Option<NotificationUser> = None;
    let mut best_activity_url: Option<String> = None;
    let mut best_activity_is_comment = false;
    let mut best_delta = i64::MAX;

    if let Some(c) = last_comment
        && let Some(ts) = c
            .get("updatedAt")
            .and_then(Value::as_str)
            .and_then(parse_rfc3339)
    {
        best_delta = (updated_at - ts).num_milliseconds().abs();
        best_activity_actor.clone_from(&commenter);
        best_activity_url = c
            .get("url")
            .and_then(Value::as_str)
            .map(ToString::to_string);
        best_activity_is_comment = true;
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
                    best_activity_actor = rev.get("author").and_then(parse_actor);
                    best_activity_url = rev
                        .get("url")
                        .and_then(Value::as_str)
                        .map(ToString::to_string);
                    best_activity_is_comment = false;
                }
            }
        }
    }

    subject.author.clone_from(&author);
    subject.commenter.clone_from(&commenter);
    subject.user = best_activity_actor.or(commenter).or(author);
    subject.comment_count = node
        .pointer("/comments/totalCount")
        .and_then(Value::as_u64)
        .map(|v| v as u32);

    let html_url_str = best_activity_url
        .as_deref()
        .or_else(|| node.get("url").and_then(Value::as_str));
    if let Some(u) = html_url_str.and_then(|s| Url::parse(s).ok()) {
        subject.html_url = Some(u);
    }

    // Review requests (direct vs team)
    let mut req_types = Vec::new();
    if let Some(reqs) = node
        .pointer("/reviewRequests/nodes")
        .and_then(Value::as_array)
    {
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
    }
    subject.review_requested = req_types;

    // Reviewers + thread resolution counts (newest review per reviewer wins; sorted alphabetically)
    let mut reviewer_map: BTreeMap<String, PullRequestReviewer> = BTreeMap::new();
    if let Some(reviews) = node.pointer("/reviews/nodes").and_then(Value::as_array) {
        let mut sorted_reviews: Vec<&Value> = reviews.iter().collect();
        sorted_reviews.sort_by_key(|r| r.get("submittedAt").and_then(Value::as_str).unwrap_or(""));
        for rev in sorted_reviews {
            if let Some(actor) = rev.get("author").and_then(parse_actor) {
                let display = format_github_actor(account, &actor);
                let state = match rev.get("state").and_then(Value::as_str) {
                    Some("APPROVED") => Some(ReviewState::Approved),
                    Some("CHANGES_REQUESTED") => Some(ReviewState::ChangesRequested),
                    Some("COMMENTED") => Some(ReviewState::Commented),
                    Some("DISMISSED") => Some(ReviewState::Dismissed),
                    Some("PENDING") => Some(ReviewState::Pending),
                    _ => None,
                };
                reviewer_map
                    .entry(display.clone())
                    .and_modify(|e| e.state = state)
                    .or_insert(PullRequestReviewer {
                        user: display,
                        state,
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
    subject.reviewers = reviewer_map.into_values().collect();

    parse_labels(node, subject);
    subject.milestone = node.get("milestone").and_then(parse_milestone);

    if let Some(linked) = node
        .pointer("/closingIssuesReferences/nodes")
        .and_then(Value::as_array)
    {
        subject.linked_issues = linked
            .iter()
            .filter_map(|item| {
                let number = item.get("number").and_then(Value::as_u64)?;
                let url = Url::parse(item.get("url").and_then(Value::as_str)?).ok()?;
                Some(LinkedIssue { number, url })
            })
            .collect();
    }

    if let Some(se) = node.get("stackEntry").and_then(Value::as_object) {
        subject.is_stacked = true;
        subject.stack_position = se.get("position").and_then(Value::as_u64).map(|v| v as u32);
        subject.stack_depth = se
            .get("stack")
            .and_then(|s| s.get("size"))
            .and_then(Value::as_u64)
            .map(|v| v as u32);
    }

    subject.checks = parse_check_summary(node);

    let reaction_source = if best_activity_is_comment {
        last_comment.unwrap_or(node)
    } else {
        node
    };
    parse_reactions(reaction_source, subject);

    subject.enriched = true;
}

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
    if let Some(u) = html_url_str.and_then(|s| Url::parse(s).ok()) {
        subject.html_url = Some(u);
    }

    parse_labels(node, subject);
    parse_reactions(best_comment.unwrap_or(node), subject);
    subject.enriched = true;
}

/// Apply local non-API enrichments (`AgentSessionThread`, `CheckSuite`, `WorkflowRun`, etc.).
pub fn apply_local_enrichment(notification: &mut Notification) {
    match notification.subject.subject_type {
        SubjectType::AgentSessionThread => {
            let copilot = NotificationUser {
                login: "copilot".to_string(),
                name: Some("Copilot".to_string()),
                avatar_url: Url::parse("https://github.com/copilot.png").ok(),
                html_url: Url::parse("https://github.com/apps/copilot").ok(),
                user_type: UserType::Bot,
            };
            notification.subject.author = Some(copilot.clone());
            notification.subject.user = Some(copilot);
            notification.subject.enriched = true;
        }
        SubjectType::CheckSuite => {
            static CHECK_RE: OnceLock<Option<Regex>> = OnceLock::new();
            let re = CHECK_RE.get_or_init(|| {
                Regex::new(r"^(?P<workflow>.*?) workflow run(?:, Attempt #(?P<attempt>\d+))? (?P<status>.*?) for (?P<branch>.*?) branch$").ok()
            });
            if let Some(regex) = re
                && let Some(caps) = regex.captures(&notification.subject.title)
                && let Some(status_raw) =
                    caps.name("status").map(|m| m.as_str().to_ascii_lowercase())
            {
                let parsed = match status_raw.as_str() {
                    "cancelled" => Some(SubjectState::Cancelled),
                    "failed" | "failed at startup" => Some(SubjectState::Failure),
                    "skipped" => Some(SubjectState::Skipped),
                    "succeeded" => Some(SubjectState::Success),
                    _ => None,
                };
                if let Some(st) = parsed {
                    notification.subject.state = Some(st);
                    notification.subject.html_url = Some(notification.default_web_url());
                }
            }
            notification.subject.enriched = true;
        }
        SubjectType::WorkflowRun => {
            static WF_RE: OnceLock<Option<Regex>> = OnceLock::new();
            let re = WF_RE.get_or_init(|| {
                Regex::new(
                    r"^(?P<user>.*?) requested your (?P<status>.*?) to deploy to an environment$",
                )
                .ok()
            });
            if let Some(regex) = re
                && let Some(caps) = regex.captures(&notification.subject.title)
                && caps
                    .name("status")
                    .is_some_and(|m| m.as_str().eq_ignore_ascii_case("review"))
            {
                notification.subject.state = Some(SubjectState::Waiting);
                notification.subject.html_url = Some(notification.default_web_url());
            }
            notification.subject.enriched = true;
        }
        SubjectType::RepositoryAdvisory
        | SubjectType::RepositoryDependabotAlertsThread
        | SubjectType::RepositoryInvitation
        | SubjectType::RepositoryVulnerabilityAlert => {
            notification.subject.enriched = true;
        }
        _ => {}
    }
}

/// Apply REST `Commit` (+ optional comment) JSON onto `subject`.
pub fn apply_commit_rest(subject: &mut Subject, commit: &Value, comment: Option<&Value>) {
    if let Some(sha) = commit.get("sha").and_then(Value::as_str) {
        subject.commit_sha = Some(sha.to_string());
    }
    let html_url_str = comment
        .and_then(|c| c.get("html_url"))
        .and_then(Value::as_str)
        .or_else(|| commit.get("html_url").and_then(Value::as_str));
    if let Some(u) = html_url_str.and_then(|s| Url::parse(s).ok()) {
        subject.html_url = Some(u);
    }
    let author = commit.get("author").and_then(parse_rest_user);
    let commenter = comment
        .and_then(|c| c.get("user"))
        .and_then(parse_rest_user);
    subject.author.clone_from(&author);
    subject.commenter.clone_from(&commenter);
    subject.user = commenter.or(author);
    subject.enriched = true;
}

/// Apply REST `Release` JSON onto `subject`.
pub fn apply_release_rest(subject: &mut Subject, release: &Value) {
    if let Some(tag) = release.get("tag_name").and_then(Value::as_str) {
        subject.tag_name = Some(tag.to_string());
    }
    if let Some(u) = release
        .get("html_url")
        .and_then(Value::as_str)
        .and_then(|s| Url::parse(s).ok())
    {
        subject.html_url = Some(u);
    }
    let author = release.get("author").and_then(parse_rest_user);
    subject.author.clone_from(&author);
    subject.user = author;
    subject.enriched = true;
}

fn parse_actor(v: &Value) -> Option<NotificationUser> {
    let obj = v.as_object()?;
    let raw_login = obj.get("login").and_then(Value::as_str)?;
    let html_url = obj
        .get("htmlUrl")
        .and_then(Value::as_str)
        .and_then(|s| Url::parse(s).ok());
    let user_type =
        UserType::parse_forge_type(obj.get("type").and_then(Value::as_str).unwrap_or("User"));
    // Align GraphQL Bot logins (`dependabot`) with GitHub REST & search syntax (`dependabot[bot]`).
    let login = if user_type == UserType::Bot
        && !raw_login.ends_with("[bot]")
        && !raw_login.ends_with("[ai]")
    {
        format!("{raw_login}[bot]")
    } else {
        raw_login.to_string()
    };
    Some(NotificationUser {
        login,
        name: obj
            .get("name")
            .and_then(Value::as_str)
            .filter(|s| !s.trim().is_empty())
            .map(ToString::to_string),
        avatar_url: obj
            .get("avatarUrl")
            .and_then(Value::as_str)
            .and_then(|s| Url::parse(s).ok()),
        html_url,
        user_type,
    })
}

fn parse_rest_user(v: &Value) -> Option<NotificationUser> {
    let obj = v.as_object()?;
    let login = obj.get("login").and_then(Value::as_str)?.to_string();
    Some(NotificationUser {
        login,
        name: obj
            .get("name")
            .and_then(Value::as_str)
            .map(ToString::to_string),
        avatar_url: obj
            .get("avatar_url")
            .and_then(Value::as_str)
            .and_then(|s| Url::parse(s).ok()),
        html_url: obj
            .get("html_url")
            .and_then(Value::as_str)
            .and_then(|s| Url::parse(s).ok()),
        user_type: UserType::parse_forge_type(
            obj.get("type").and_then(Value::as_str).unwrap_or("User"),
        ),
    })
}

fn parse_milestone(v: &Value) -> Option<Milestone> {
    let obj = v.as_object()?;
    let title = obj.get("title").and_then(Value::as_str)?.to_string();
    let open = obj
        .get("state")
        .and_then(Value::as_str)
        .is_some_and(|s| s.eq_ignore_ascii_case("OPEN"));
    Some(Milestone { title, open })
}

fn parse_labels(node: &Value, subject: &mut Subject) {
    subject.label_count = node
        .pointer("/labels/totalCount")
        .and_then(Value::as_u64)
        .map(|v| v as u32);
    if let Some(arr) = node.pointer("/labels/nodes").and_then(Value::as_array) {
        subject.labels = arr
            .iter()
            .filter_map(|item| {
                let name = item.get("name").and_then(Value::as_str)?.to_string();
                let color = item
                    .get("color")
                    .and_then(Value::as_str)
                    .unwrap_or("ededed")
                    .to_string();
                Some(Label { name, color })
            })
            .collect();
    }
}

fn parse_reactions(source: &Value, subject: &mut Subject) {
    subject.reactions_count = source
        .pointer("/reactions/totalCount")
        .and_then(Value::as_u64)
        .map(|v| v as u32);
    if let Some(groups) = source.get("reactionGroups").and_then(Value::as_array) {
        subject.reaction_groups = groups
            .iter()
            .filter_map(|g| {
                let count = g.pointer("/reactors/totalCount").and_then(Value::as_u64)? as u32;
                if count == 0 {
                    return None;
                }
                let content = match g.get("content").and_then(Value::as_str)? {
                    "THUMBS_UP" => ReactionContent::ThumbsUp,
                    "THUMBS_DOWN" => ReactionContent::ThumbsDown,
                    "LAUGH" => ReactionContent::Laugh,
                    "HOORAY" => ReactionContent::Hooray,
                    "CONFUSED" => ReactionContent::Confused,
                    "HEART" => ReactionContent::Heart,
                    "ROCKET" => ReactionContent::Rocket,
                    "EYES" => ReactionContent::Eyes,
                    _ => return None,
                };
                Some(ReactionGroup { content, count })
            })
            .collect();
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

fn map_accent_color(raw: Option<&str>) -> AccentColor {
    match raw.unwrap_or("").to_ascii_uppercase().as_str() {
        "GREEN" => AccentColor::Green,
        "PURPLE" => AccentColor::Purple,
        "RED" => AccentColor::Red,
        "YELLOW" => AccentColor::Yellow,
        "BLUE" => AccentColor::Blue,
        "ORANGE" => AccentColor::Orange,
        "PINK" => AccentColor::Pink,
        _ => AccentColor::Gray,
    }
}

fn parse_rfc3339(raw: &str) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(raw)
        .ok()
        .map(|dt| dt.with_timezone(&Utc))
}

#[cfg(test)]
mod tests {
    use forgecue_models::{AccountId, ForgeKind, NotificationReason, Repository, RepositoryOwner};

    use super::*;

    #[test]
    fn check_suite_and_workflow_run_regex_parsing_matches_upstream() {
        let mut n = Notification {
            id: "1".to_string(),
            account_id: AccountId::from_raw("github:github.com:1:pat"),
            forge: ForgeKind::GitHub,
            unread: true,
            updated_at: Utc::now(),
            reason: NotificationReason::CiActivity,
            subject: Subject::base(
                "CI workflow run, Attempt #2 failed for main branch",
                SubjectType::CheckSuite,
                None,
                None,
            ),
            repository: Repository {
                name: "repo".to_string(),
                full_name: "org/repo".to_string(),
                html_url: Url::parse("https://github.com/org/repo").expect("url"),
                owner: RepositoryOwner {
                    login: "org".to_string(),
                    avatar_url: None,
                    user_type: UserType::Organization,
                },
            },
            order: 0,
            forge_metadata: None,
        };
        apply_local_enrichment(&mut n);
        assert_eq!(n.subject.state, Some(SubjectState::Failure));
        assert!(n.subject.enriched);

        n.subject = Subject::base(
            "octocat requested your review to deploy to an environment",
            SubjectType::WorkflowRun,
            None,
            None,
        );
        apply_local_enrichment(&mut n);
        assert_eq!(n.subject.state, Some(SubjectState::Waiting));
    }

    #[test]
    fn release_and_commit_rest_enrichment_populate_html_url() {
        let mut rel = Subject::base("v1.2.0", SubjectType::Release, None, None);
        apply_release_rest(
            &mut rel,
            &serde_json::json!({
                "tag_name": "v1.2.0",
                "html_url": "https://github.com/org/repo/releases/tag/v1.2.0",
                "author": { "login": "github-actions[bot]", "type": "Bot" }
            }),
        );
        assert_eq!(rel.tag_name.as_deref(), Some("v1.2.0"));
        assert_eq!(
            rel.html_url.as_ref().map(Url::as_str),
            Some("https://github.com/org/repo/releases/tag/v1.2.0")
        );

        let mut commit = Subject::base("fix bug", SubjectType::Commit, None, None);
        apply_commit_rest(
            &mut commit,
            &serde_json::json!({
                "sha": "abcdef1234567890",
                "html_url": "https://github.com/org/repo/commit/abcdef1234567890",
                "author": { "login": "alice", "type": "User" }
            }),
            Some(&serde_json::json!({
                "html_url": "https://github.com/org/repo/commit/abcdef1234567890#commitcomment-42",
                "user": { "login": "bob", "type": "User" }
            })),
        );
        assert_eq!(
            commit.html_url.as_ref().map(Url::as_str),
            Some("https://github.com/org/repo/commit/abcdef1234567890#commitcomment-42")
        );
    }

    #[test]
    fn pr_enrichment_merges_bot_reviewer_state_and_threads_and_normalizes_bot_login() {
        let account = Account {
            id: AccountId::from_raw("github:github.com:1:gh_cli"),
            forge: ForgeKind::GitHub,
            method: forgecue_models::AuthMethod::GitHubCli,
            platform: forgecue_models::PlatformKind::GitHubCloud,
            hostname: "github.com".to_string(),
            version: Some("latest".to_string()),
            client_id: None,
            username: None,
            cli_identity: None,
            user: forgecue_models::AuthenticatedUser {
                id: "1".to_string(),
                login: "alice".to_string(),
                name: None,
                avatar_url: None,
            },
            scopes: vec![],
            credential_generation: 1,
            position: 0,
            created_at: Utc::now(),
            last_refreshed_at: None,
        };
        let mut pr = Subject::base("Bump deps", SubjectType::PullRequest, None, None);
        let copilot = serde_json::json!({
            "login": "copilot-pull-request-reviewer",
            "htmlUrl": "https://github.com/apps/copilot-pull-request-reviewer",
            "type": "Bot"
        });
        let node = serde_json::json!({
            "number": 8,
            "state": "MERGED",
            "isDraft": false,
            "isInMergeQueue": false,
            "author": {
                "login": "dependabot",
                "htmlUrl": "https://github.com/apps/dependabot",
                "type": "Bot"
            },
            "url": "https://github.com/org/repo/pull/8",
            "comments": { "totalCount": 0, "nodes": [] },
            "reviews": {
                "totalCount": 1,
                "nodes": [
                    { "state": "COMMENTED", "submittedAt": "2026-12-24T10:00:00Z", "url": "https://github.com/org/repo/pull/8#pullrequestreview-1", "author": copilot }
                ]
            },
            "reviewThreads": {
                "nodes": [
                    { "isResolved": true, "comments": { "nodes": [{ "author": copilot }] } },
                    { "isResolved": false, "comments": { "nodes": [{ "author": copilot }] } }
                ]
            },
            "labels": { "totalCount": 0, "nodes": [] },
            "reactions": { "totalCount": 0 },
            "reactionGroups": []
        });

        apply_pull_request_fragment(&account, Utc::now(), &mut pr, &node);
        assert_eq!(
            pr.author.as_ref().map(|u| u.login.as_str()),
            Some("dependabot[bot]")
        );
        assert_eq!(pr.reviewers.len(), 1);
        assert_eq!(pr.reviewers[0].user, "copilot[ai]");
        assert_eq!(pr.reviewers[0].state, Some(ReviewState::Commented));
        assert_eq!(pr.reviewers[0].resolved_threads, 1);
        assert_eq!(pr.reviewers[0].total_threads, 2);
    }
}
