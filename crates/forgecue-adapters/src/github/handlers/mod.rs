//! All 12 specialized GitHub subject enrichment handlers matching Gitify v8.4.0.
//!
//! - GraphQL-enriched: `Issue`, `PullRequest`, `Discussion`
//! - REST-enriched: `Commit`, `Release`
//! - Local synthesis: `AgentSessionThread`, `CheckSuite`, `WorkflowRun`
//! - Default pass-through: `RepositoryAdvisory`, `RepositoryDependabotAlertsThread`,
//!   `RepositoryInvitation`, `RepositoryVulnerabilityAlert`, `Other`

mod common;
mod discussion;
mod issue;
mod pull_request;

use forgecue_models::{
    Account, Notification, NotificationUser, Subject, SubjectState, SubjectType, UserType,
};
use serde_json::Value;

pub use common::format_github_actor;
pub use discussion::apply_discussion_fragment;
pub use issue::apply_issue_fragment;
pub use pull_request::apply_pull_request_fragment;

use crate::http::parse_safe_web_url;
use common::parse_rest_user;

/// Apply local non-API enrichments (`AgentSessionThread`, `CheckSuite`, `WorkflowRun`, etc.).
pub fn apply_local_enrichment(account: &Account, notification: &mut Notification) {
    match notification.subject.subject_type {
        SubjectType::AgentSessionThread => {
            let origin = account.origin_url();
            let copilot = NotificationUser {
                login: "copilot".to_string(),
                name: Some("Copilot".to_string()),
                avatar_url: parse_safe_web_url(&format!("{origin}/copilot.png")),
                html_url: parse_safe_web_url(&format!("{origin}/apps/copilot")),
                user_type: UserType::Bot,
            };
            notification.subject.author = Some(copilot.clone());
            notification.subject.user = Some(copilot);
            notification.subject.enriched = true;
        }
        SubjectType::CheckSuite => {
            if let Some(st) = parse_check_suite_status(&notification.subject.title) {
                notification.subject.state = Some(st);
                notification.subject.html_url = Some(notification.default_web_url());
            }
            notification.subject.enriched = true;
        }
        SubjectType::WorkflowRun => {
            if is_workflow_run_review_request(&notification.subject.title) {
                notification.subject.state = Some(SubjectState::Waiting);
                notification.subject.html_url = Some(notification.default_web_url());
            }
            notification.subject.enriched = true;
        }
        _ => {
            // RepositoryAdvisory, RepositoryDependabotAlertsThread, RepositoryInvitation,
            // RepositoryVulnerabilityAlert, and Other require no further network enrichment.
            notification.subject.enriched = true;
        }
    }
}

/// Parse GitHub CheckSuite notification title without regex:
/// `<workflow> workflow run[, Attempt #<digits>] <status> for <branch> branch`
fn parse_check_suite_status(title: &str) -> Option<SubjectState> {
    const WORKFLOW_MARKER: &str = " workflow run";
    let before_branch = title.strip_suffix(" branch")?;
    for (idx, _) in before_branch.match_indices(WORKFLOW_MARKER) {
        let after_workflow = &before_branch[idx + WORKFLOW_MARKER.len()..];
        let after_attempt = if let Some(rest) = after_workflow.strip_prefix(", Attempt #") {
            let digits_len = rest.bytes().take_while(u8::is_ascii_digit).count();
            if digits_len == 0 {
                continue;
            }
            &rest[digits_len..]
        } else {
            after_workflow
        };
        let Some(after_space) = after_attempt.strip_prefix(' ') else {
            continue;
        };
        let Some((status_raw, _branch)) = after_space.split_once(" for ") else {
            continue;
        };
        let parsed = match status_raw.to_ascii_lowercase().as_str() {
            "cancelled" => Some(SubjectState::Cancelled),
            "failed" | "failed at startup" => Some(SubjectState::Failure),
            "skipped" => Some(SubjectState::Skipped),
            "succeeded" => Some(SubjectState::Success),
            _ => None,
        };
        if parsed.is_some() {
            return parsed;
        }
    }
    None
}

/// Parse GitHub WorkflowRun review request notification title without regex:
/// `<user> requested your review to deploy to an environment`
fn is_workflow_run_review_request(title: &str) -> bool {
    let Some(before_deploy) = title.strip_suffix(" to deploy to an environment") else {
        return false;
    };
    before_deploy
        .rsplit_once(" requested your ")
        .is_some_and(|(_, status)| status.eq_ignore_ascii_case("review"))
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
    if let Some(u) = html_url_str.and_then(parse_safe_web_url) {
        subject.html_url = Some(u);
    }
    let author = commit.get("author").and_then(parse_rest_user).or_else(|| {
        commit
            .pointer("/commit/author/name")
            .and_then(Value::as_str)
            .filter(|s| !s.trim().is_empty())
            .map(|name| NotificationUser {
                login: name.to_string(),
                name: Some(name.to_string()),
                avatar_url: None,
                html_url: None,
                user_type: UserType::User,
            })
    });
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
        .and_then(parse_safe_web_url)
    {
        subject.html_url = Some(u);
    }
    let author = release.get("author").and_then(parse_rest_user);
    subject.author.clone_from(&author);
    subject.user = author;
    subject.enriched = true;
}

#[cfg(test)]
mod tests {
    use chrono::Utc;
    use forgecue_models::{
        AccountId, AuthMethod, AuthenticatedUser, ForgeKind, NotificationReason, PlatformKind,
        Repository, RepositoryOwner, ReviewState,
    };
    use url::Url;

    use super::*;

    fn sample_account() -> Account {
        Account {
            id: AccountId::from_raw("github:github.com:1:gh_cli"),
            forge: ForgeKind::GitHub,
            method: AuthMethod::GitHubCli,
            platform: PlatformKind::GitHubCloud,
            hostname: "github.com".to_string(),
            version: Some("latest".to_string()),
            client_id: None,
            username: None,
            cli_identity: None,
            user: AuthenticatedUser {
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
            delivery_policy: None,
        }
    }

    #[test]
    fn check_suite_and_workflow_run_regex_parsing_matches_upstream() {
        let acct = sample_account();
        let mut n = Notification {
            id: "1".to_string(),
            account_id: acct.id.clone(),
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
                kind: forgecue_models::ContainerKind::Repository,
            },
            order: 0,
            forge_metadata: None,
        };
        apply_local_enrichment(&acct, &mut n);
        assert_eq!(n.subject.state, Some(SubjectState::Failure));
        assert!(n.subject.enriched);

        n.subject = Subject::base(
            "octocat requested your review to deploy to an environment",
            SubjectType::WorkflowRun,
            None,
            None,
        );
        apply_local_enrichment(&acct, &mut n);
        assert_eq!(n.subject.state, Some(SubjectState::Waiting));
    }

    #[test]
    fn release_and_commit_rest_enrichment_populate_html_url_and_unlinked_git_author() {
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
                "author": null,
                "commit": { "author": { "name": "Linus" } }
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
        assert_eq!(
            commit.author.as_ref().map(|a| a.login.as_str()),
            Some("Linus")
        );
        assert_eq!(commit.user.as_ref().map(|u| u.login.as_str()), Some("bob"));
    }

    #[test]
    fn pr_enrichment_handles_closed_draft_reviewer_precedence_and_bot_merging() {
        let account = sample_account();
        let mut pr = Subject::base("Bump deps", SubjectType::PullRequest, None, None);
        let copilot = serde_json::json!({
            "login": "copilot-pull-request-reviewer",
            "htmlUrl": "https://github.com/apps/copilot-pull-request-reviewer",
            "type": "Bot"
        });
        let reviewer_bob = serde_json::json!({
            "login": "bob",
            "htmlUrl": "https://github.com/bob",
            "type": "User"
        });
        let node = serde_json::json!({
            "number": 8,
            "state": "CLOSED",
            "isDraft": true,
            "isInMergeQueue": false,
            "author": {
                "login": "dependabot",
                "htmlUrl": "https://github.com/apps/dependabot",
                "type": "Bot"
            },
            "url": "https://github.com/org/repo/pull/8",
            "comments": { "totalCount": 0, "nodes": [] },
            "reviews": {
                "totalCount": 3,
                "nodes": [
                    { "state": "COMMENTED", "submittedAt": "2026-12-24T10:00:00Z", "url": "https://github.com/org/repo/pull/8#pullrequestreview-1", "author": copilot },
                    { "state": "APPROVED", "submittedAt": "2026-12-24T11:00:00Z", "url": "https://github.com/org/repo/pull/8#pullrequestreview-2", "author": reviewer_bob },
                    { "state": "COMMENTED", "submittedAt": "2026-12-24T12:00:00Z", "url": "https://github.com/org/repo/pull/8#pullrequestreview-3", "author": reviewer_bob }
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
        // Closed draft PR must be Closed, NOT Draft
        assert_eq!(pr.state, Some(SubjectState::Closed));
        assert_eq!(
            pr.author.as_ref().map(|u| u.login.as_str()),
            Some("dependabot[bot]")
        );
        assert_eq!(pr.reviewers.len(), 2);
        let bob = pr.reviewers.iter().find(|r| r.user == "bob").expect("bob");
        // Follow-up COMMENTED review must not erase APPROVED
        assert_eq!(bob.state, Some(ReviewState::Approved));
        let cp = pr
            .reviewers
            .iter()
            .find(|r| r.user == "copilot[ai]")
            .expect("copilot");
        assert_eq!(cp.state, Some(ReviewState::Commented));
        assert_eq!(cp.resolved_threads, 1);
        assert_eq!(cp.total_threads, 2);
    }
}
