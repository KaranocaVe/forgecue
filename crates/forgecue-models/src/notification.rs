//! Unified notification domain model preserving forge-specific metadata.

use std::fmt;
use std::str::FromStr;

use chrono::{DateTime, Utc};
#[cfg(feature = "schema")]
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use url::Url;

use crate::account::AccountId;
use crate::error::ErrorInfo;
use crate::forge::{ForgeKind, SourceCategory};

/// Normalized urgency / severity tier shared across observability alerts, push relays,
/// issue trackers, code review, and low-noise feeds.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Urgency {
    Low,
    Normal,
    High,
    Urgent,
}

impl Urgency {
    /// All urgency tiers ordered from highest to lowest priority.
    pub const ALL: &'static [Self] = &[Self::Urgent, Self::High, Self::Normal, Self::Low];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Low => "low",
            Self::Normal => "normal",
            Self::High => "high",
            Self::Urgent => "urgent",
        }
    }
}

impl fmt::Display for Urgency {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for Urgency {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_lowercase().as_str() {
            "low" | "min" | "info" | "debug" => Ok(Self::Low),
            "normal" | "default" | "medium" => Ok(Self::Normal),
            "high" | "warning" | "warn" | "error" => Ok(Self::High),
            "urgent" | "critical" | "fatal" | "max" => Ok(Self::Urgent),
            other => Err(format!("unknown urgency '{other}'")),
        }
    }
}

/// Semantic kind of the parent container (`Notification.repository`) across heterogeneous sources.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum ContainerKind {
    #[default]
    Repository,
    Project,
    Team,
    Forum,
    Application,
    Topic,
    Feed,
}

impl ContainerKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Repository => "repository",
            Self::Project => "project",
            Self::Team => "team",
            Self::Forum => "forum",
            Self::Application => "application",
            Self::Topic => "topic",
            Self::Feed => "feed",
        }
    }
}

impl fmt::Display for ContainerKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Actor / repository owner account classification.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
pub enum UserType {
    Bot,
    EnterpriseUserAccount,
    Mannequin,
    Organization,
    User,
}

impl UserType {
    /// Parse a GitHub/GraphQL typename or REST user type string.
    pub fn parse_forge_type(raw: &str) -> Self {
        match raw.trim() {
            "Bot" => Self::Bot,
            "EnterpriseUserAccount" => Self::EnterpriseUserAccount,
            "Mannequin" => Self::Mannequin,
            "Organization" => Self::Organization,
            _ => Self::User,
        }
    }

    /// Infer [`UserType`] from an optional upstream type string plus login conventions
    /// (`[bot]` suffix and well-known automation accounts) without false-positiving human names.
    pub fn infer_from_login(login: &str, raw_type: Option<&str>) -> Self {
        if let Some(raw) = raw_type {
            let parsed = Self::parse_forge_type(raw);
            if parsed != Self::User {
                return parsed;
            }
        }
        let lower = login.trim().to_ascii_lowercase();
        if lower.ends_with("[bot]")
            || matches!(
                lower.as_str(),
                "dependabot"
                    | "renovate"
                    | "mergify"
                    | "bors"
                    | "github-actions"
                    | "gitlab-bot"
                    | "snyk-bot"
                    | "codecov"
                    | "pre-commit-ci"
            )
        {
            Self::Bot
        } else {
            Self::User
        }
    }
}

/// Repository / container owner metadata.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RepositoryOwner {
    pub login: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub avatar_url: Option<Url>,
    pub user_type: UserType,
}

/// Parent container metadata attached to a notification (Git repository, Gerrit/Sentry project,
/// Linear team, Discourse forum, Gotify application, ntfy topic, or Atom/RSS feed).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Repository {
    pub name: String,
    pub full_name: String,
    pub html_url: Url,
    pub owner: RepositoryOwner,
    /// Semantic kind of this container across heterogeneous notification sources.
    #[serde(default)]
    pub kind: ContainerKind,
}

/// Thread actor (author, commenter, or trigger user).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NotificationUser {
    pub login: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub avatar_url: Option<Url>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub html_url: Option<Url>,
    pub user_type: UserType,
}

/// Notification reasons covering GitHub/Gitify plus multi-source engineering inboxes.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum NotificationReason {
    AgentSessionFinished,
    Alert,
    ApprovalRequested,
    Assign,
    AttentionRequested,
    Author,
    Broadcast,
    CiActivity,
    Comment,
    Invitation,
    Manual,
    MemberFeatureRequested,
    Mention,
    Reply,
    ReviewRequested,
    SecurityAdvisoryCredit,
    SecurityAlert,
    StateChange,
    Subscribed,
    TeamMention,
    #[serde(other)]
    Other,
}

impl NotificationReason {
    /// Parse an upstream reason code.
    pub fn from_code(code: &str) -> Self {
        match code.trim().to_ascii_lowercase().as_str() {
            "agent_session_finished" => Self::AgentSessionFinished,
            "alert" => Self::Alert,
            "approval_requested" => Self::ApprovalRequested,
            "assign" => Self::Assign,
            "attention_requested" => Self::AttentionRequested,
            "author" => Self::Author,
            "broadcast" => Self::Broadcast,
            "ci_activity" => Self::CiActivity,
            "comment" => Self::Comment,
            "invitation" => Self::Invitation,
            "manual" => Self::Manual,
            "member_feature_requested" => Self::MemberFeatureRequested,
            "mention" => Self::Mention,
            "reply" => Self::Reply,
            "review_requested" => Self::ReviewRequested,
            "security_advisory_credit" => Self::SecurityAdvisoryCredit,
            "security_alert" => Self::SecurityAlert,
            "state_change" => Self::StateChange,
            "subscribed" => Self::Subscribed,
            "team_mention" => Self::TeamMention,
            _ => Self::Other,
        }
    }

    pub const fn as_code(self) -> &'static str {
        match self {
            Self::AgentSessionFinished => "agent_session_finished",
            Self::Alert => "alert",
            Self::ApprovalRequested => "approval_requested",
            Self::Assign => "assign",
            Self::AttentionRequested => "attention_requested",
            Self::Author => "author",
            Self::Broadcast => "broadcast",
            Self::CiActivity => "ci_activity",
            Self::Comment => "comment",
            Self::Invitation => "invitation",
            Self::Manual => "manual",
            Self::MemberFeatureRequested => "member_feature_requested",
            Self::Mention => "mention",
            Self::Reply => "reply",
            Self::ReviewRequested => "review_requested",
            Self::SecurityAdvisoryCredit => "security_advisory_credit",
            Self::SecurityAlert => "security_alert",
            Self::StateChange => "state_change",
            Self::Subscribed => "subscribed",
            Self::TeamMention => "team_mention",
            Self::Other => "other",
        }
    }
}

impl fmt::Display for NotificationReason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_code())
    }
}

/// Unified notification subject types across Git forges, code review, trackers,
/// developer communities, observability alerts, push relays, and feeds.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
pub enum SubjectType {
    AgentSessionThread,
    Alert,
    BitbucketNotification,
    ChangeList,
    CheckSuite,
    Commit,
    Discussion,
    FeedEntry,
    GitLabTodo,
    Issue,
    Message,
    ProjectUpdate,
    PullRequest,
    Release,
    RepositoryAdvisory,
    RepositoryDependabotAlertsThread,
    RepositoryInvitation,
    RepositoryVulnerabilityAlert,
    Task,
    Topic,
    WorkflowRun,
    #[serde(other)]
    Other,
}

impl SubjectType {
    pub fn from_forge_str(raw: &str) -> Self {
        match raw.trim() {
            "AgentSessionThread" => Self::AgentSessionThread,
            "Alert" => Self::Alert,
            "BitbucketNotification" => Self::BitbucketNotification,
            "ChangeList" | "Change" => Self::ChangeList,
            "CheckSuite" => Self::CheckSuite,
            "Commit" => Self::Commit,
            "Discussion" => Self::Discussion,
            "FeedEntry" => Self::FeedEntry,
            "GitLabTodo" => Self::GitLabTodo,
            "Issue" => Self::Issue,
            "Message" => Self::Message,
            "ProjectUpdate" => Self::ProjectUpdate,
            "PullRequest" | "Pull" | "MergeRequest" => Self::PullRequest,
            "Release" => Self::Release,
            "RepositoryAdvisory" => Self::RepositoryAdvisory,
            "RepositoryDependabotAlertsThread" => Self::RepositoryDependabotAlertsThread,
            "RepositoryInvitation" => Self::RepositoryInvitation,
            "RepositoryVulnerabilityAlert" => Self::RepositoryVulnerabilityAlert,
            "Task" => Self::Task,
            "Topic" => Self::Topic,
            "WorkflowRun" => Self::WorkflowRun,
            _ => Self::Other,
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::AgentSessionThread => "AgentSessionThread",
            Self::Alert => "Alert",
            Self::BitbucketNotification => "BitbucketNotification",
            Self::ChangeList => "ChangeList",
            Self::CheckSuite => "CheckSuite",
            Self::Commit => "Commit",
            Self::Discussion => "Discussion",
            Self::FeedEntry => "FeedEntry",
            Self::GitLabTodo => "GitLabTodo",
            Self::Issue => "Issue",
            Self::Message => "Message",
            Self::ProjectUpdate => "ProjectUpdate",
            Self::PullRequest => "PullRequest",
            Self::Release => "Release",
            Self::RepositoryAdvisory => "RepositoryAdvisory",
            Self::RepositoryDependabotAlertsThread => "RepositoryDependabotAlertsThread",
            Self::RepositoryInvitation => "RepositoryInvitation",
            Self::RepositoryVulnerabilityAlert => "RepositoryVulnerabilityAlert",
            Self::Task => "Task",
            Self::Topic => "Topic",
            Self::WorkflowRun => "WorkflowRun",
            Self::Other => "Other",
        }
    }
}

/// Unified subject state across Issues, Pull Requests, Discussions, and CheckSuites.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum SubjectState {
    Open,
    Reopened,
    Closed,
    Completed,
    Duplicate,
    NotPlanned,
    Resolved,
    Merged,
    Draft,
    MergeQueue,
    Answered,
    Outdated,
    // CheckSuite / WorkflowRun states
    ActionRequired,
    Cancelled,
    Failure,
    InProgress,
    Pending,
    Queued,
    Requested,
    Skipped,
    Stale,
    Success,
    TimedOut,
    Waiting,
}

impl SubjectState {
    pub fn from_forge_str(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_uppercase().as_str() {
            "OPEN" | "OPENED" => Some(Self::Open),
            "REOPENED" => Some(Self::Reopened),
            "CLOSED" => Some(Self::Closed),
            "COMPLETED" => Some(Self::Completed),
            "DUPLICATE" => Some(Self::Duplicate),
            "NOT_PLANNED" => Some(Self::NotPlanned),
            "RESOLVED" => Some(Self::Resolved),
            "MERGED" => Some(Self::Merged),
            "DRAFT" => Some(Self::Draft),
            "MERGE_QUEUE" => Some(Self::MergeQueue),
            "ANSWERED" => Some(Self::Answered),
            "OUTDATED" => Some(Self::Outdated),
            "ACTION_REQUIRED" => Some(Self::ActionRequired),
            "CANCELLED" => Some(Self::Cancelled),
            "FAILURE" => Some(Self::Failure),
            "IN_PROGRESS" => Some(Self::InProgress),
            "PENDING" => Some(Self::Pending),
            "QUEUED" => Some(Self::Queued),
            "REQUESTED" => Some(Self::Requested),
            "SKIPPED" => Some(Self::Skipped),
            "STALE" => Some(Self::Stale),
            "SUCCESS" => Some(Self::Success),
            "TIMED_OUT" => Some(Self::TimedOut),
            "WAITING" => Some(Self::Waiting),
            _ => None,
        }
    }
}

/// GitHub Issue workflow status category.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum IssueStatusKind {
    Backlog,
    Todo,
    InProgress,
    InReview,
    Done,
    NotPlanned,
    Duplicate,
    Unknown,
}

/// Enriched GitHub issue status.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IssueStatus {
    pub name: String,
    pub kind: IssueStatusKind,
}

/// Semantic color hint for UI rendering (localization/theme independent).
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AccentColor {
    Gray,
    Green,
    Purple,
    Red,
    Yellow,
    Blue,
    Orange,
    Pink,
}

/// Enriched GitHub issue type.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IssueType {
    pub name: String,
    pub color: AccentColor,
}

/// Enriched GitHub custom issue field value.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IssueField {
    pub name: String,
    pub value: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fill_color: Option<String>,
}

/// Enriched parent issue reference.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ParentIssue {
    pub number: u64,
    pub title: String,
    pub url: Url,
}

/// Enriched sub-issue completion progress.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct SubIssueProgress {
    pub total: u32,
    pub completed: u32,
    pub percent_completed: u8,
}

/// Enriched linked closing issue reference on a PR.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LinkedIssue {
    pub number: u64,
    pub url: Url,
}

/// Enriched milestone summary.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Milestone {
    pub title: String,
    pub open: bool,
}

/// Overall CI check rollup status.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum CheckStatus {
    Success,
    Failure,
    Pending,
}

/// Enriched CI check counts for a Pull Request.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct CheckSummary {
    pub status: CheckStatus,
    pub passed: u32,
    pub failed: u32,
    pub pending: u32,
    pub total: u32,
}

/// Pull request review state.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ReviewState {
    Approved,
    ChangesRequested,
    Commented,
    Dismissed,
    Pending,
}

/// Pull request overall review decision.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ReviewDecision {
    Approved,
    ChangesRequested,
    ReviewRequired,
}

/// How the authenticated user was requested to review a PR.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum ReviewRequestType {
    Direct,
    Team,
}

/// Reviewer breakdown including review thread resolution progress.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PullRequestReviewer {
    pub user: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub state: Option<ReviewState>,
    pub resolved_threads: u32,
    pub total_threads: u32,
}

/// Reaction emoji kind.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ReactionContent {
    ThumbsUp,
    ThumbsDown,
    Laugh,
    Hooray,
    Confused,
    Heart,
    Rocket,
    Eyes,
}

impl ReactionContent {
    /// Canonical Unicode emoji glyph for this reaction kind (shared across all frontends).
    pub const fn emoji(self) -> &'static str {
        match self {
            Self::ThumbsUp => "👍",
            Self::ThumbsDown => "👎",
            Self::Laugh => "😄",
            Self::Hooray => "🎉",
            Self::Confused => "😕",
            Self::Heart => "❤️",
            Self::Rocket => "🚀",
            Self::Eyes => "👀",
        }
    }
}

/// Grouped reaction count.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ReactionGroup {
    pub content: ReactionContent,
    pub count: u32,
}

/// Issue / PR / Discussion label.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Label {
    pub name: String,
    pub color: String,
}

/// Subject payload of a notification (base fields + optional enriched fields).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Subject {
    pub title: String,
    pub subject_type: SubjectType,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub api_url: Option<Url>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub latest_comment_api_url: Option<Url>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub html_url: Option<Url>,
    /// Explicit human-readable key for non-numeric identifiers (e.g., Linear `"ENG-142"`, Sentry `"API-42"`, Gerrit `"CL 1756"`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub number: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tag_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub commit_sha: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub state: Option<SubjectState>,
    /// Most recent actor displayed on the row (commenter/reviewer falling back to author).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub user: Option<NotificationUser>,
    /// Original creator of the issue/PR/discussion/commit/release.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub author: Option<NotificationUser>,
    /// Author of the most recent comment.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub commenter: Option<NotificationUser>,
    #[serde(default)]
    pub review_requested: Vec<ReviewRequestType>,
    #[serde(default)]
    pub reviewers: Vec<PullRequestReviewer>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub review_decision: Option<ReviewDecision>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub checks: Option<CheckSummary>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub issue_type: Option<IssueType>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub issue_status: Option<IssueStatus>,
    #[serde(default)]
    pub issue_fields: Vec<IssueField>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parent_issue: Option<ParentIssue>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sub_issue_progress: Option<SubIssueProgress>,
    #[serde(default)]
    pub is_stacked: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stack_position: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stack_depth: Option<u32>,
    #[serde(default)]
    pub linked_issues: Vec<LinkedIssue>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub milestone: Option<Milestone>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub comment_count: Option<u32>,
    #[serde(default)]
    pub labels: Vec<Label>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label_count: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reactions_count: Option<u32>,
    #[serde(default)]
    pub reaction_groups: Vec<ReactionGroup>,
    /// Normalized urgency / severity tier reported by the source (Sentry level, ntfy/Gotify/Linear priority).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub urgency: Option<Urgency>,
    /// Short plain-text body snippet/excerpt for alerts, push relays, feed entries, and comments.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub excerpt: Option<String>,
    /// True once enrichment succeeded for this `(id, updated_at)`.
    #[serde(default)]
    pub enriched: bool,
}

impl Subject {
    /// Create a base (unenriched) subject.
    pub fn base(
        title: impl Into<String>,
        subject_type: SubjectType,
        api_url: Option<Url>,
        latest_comment_api_url: Option<Url>,
    ) -> Self {
        Self {
            title: title.into(),
            subject_type,
            api_url,
            latest_comment_api_url,
            html_url: None,
            key: None,
            number: None,
            tag_name: None,
            commit_sha: None,
            state: None,
            user: None,
            author: None,
            commenter: None,
            review_requested: Vec::new(),
            reviewers: Vec::new(),
            review_decision: None,
            checks: None,
            issue_type: None,
            issue_status: None,
            issue_fields: Vec::new(),
            parent_issue: None,
            sub_issue_progress: None,
            is_stacked: false,
            stack_position: None,
            stack_depth: None,
            linked_issues: Vec::new(),
            milestone: None,
            comment_count: None,
            labels: Vec::new(),
            label_count: None,
            reactions_count: None,
            reaction_groups: Vec::new(),
            urgency: None,
            excerpt: None,
            enriched: false,
        }
    }

    /// Reference identifier formatted consistently (`ENG-142`, `#123`, `!123` on GitLab MR,
    /// `CL 1756` on Gerrit, tag, or 7-char SHA).
    pub fn identifier(&self, forge: &ForgeKind) -> Option<String> {
        if let Some(key) = &self.key
            && !key.is_empty()
        {
            return Some(key.clone());
        }
        if let Some(num) = self.number {
            if *forge == ForgeKind::Gerrit {
                return Some(format!("CL {num}"));
            }
            let prefix =
                if *forge == ForgeKind::GitLab && self.subject_type == SubjectType::PullRequest {
                    '!'
                } else {
                    '#'
                };
            return Some(format!("{prefix}{num}"));
        }
        if let Some(tag) = &self.tag_name
            && !tag.is_empty()
        {
            return Some(tag.clone());
        }
        if let Some(sha) = &self.commit_sha {
            let short: String = sha.chars().take(7).collect();
            if !short.is_empty() {
                return Some(short);
            }
        }
        None
    }
}

/// Core unified notification record.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Notification {
    /// Forge-native thread/to-do/notification identifier.
    pub id: String,
    pub account_id: AccountId,
    pub forge: ForgeKind,
    pub unread: bool,
    pub updated_at: DateTime<Utc>,
    pub reason: NotificationReason,
    pub subject: Subject,
    pub repository: Repository,
    /// Stable presentation index assigned after fetch/grouping so rollbacks preserve order.
    #[serde(default)]
    pub order: u64,
    /// Preserves forge-specific extra payload fields when needed by adapters or third-party SDK users.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub forge_metadata: Option<serde_json::Value>,
}

impl Notification {
    /// Stable compound identity across multiple accounts: `<account_id>:<notification_id>`.
    pub fn composite_key(&self) -> String {
        format!("{}:{}", self.account_id.as_str(), self.id)
    }

    /// Primary human/bot actor associated with this notification (`author` falling back to `user`).
    pub fn effective_actor(&self) -> Option<&NotificationUser> {
        self.subject.author.as_ref().or(self.subject.user.as_ref())
    }

    /// Clean container display label for UI rows and desktop alerts.
    ///
    /// - For [`ContainerKind::Application`] (e.g. Gotify applications formatted as
    ///   `host/AppName` or `https://host/AppName`), strips the leading scheme and host prefix.
    /// - For all other container kinds (repositories, projects, teams, forums, topics, feeds),
    ///   preserves `repository.full_name` verbatim without stripping loopback hostnames.
    pub fn display_container_name(&self) -> String {
        let trimmed = self.repository.full_name.trim();
        if trimmed.is_empty() {
            let name = self.repository.name.trim();
            return if name.is_empty() {
                self.forge.display_name().to_string()
            } else {
                name.to_string()
            };
        }
        if self.repository.kind == ContainerKind::Application {
            let without_scheme = strip_http_scheme_ignore_ascii_case(trimmed);
            if let Some((_, rest)) = without_scheme.split_once('/') {
                let app_name = rest.trim();
                if !app_name.is_empty() {
                    return app_name.to_string();
                }
            }
            return without_scheme.to_string();
        }
        trimmed.to_string()
    }

    /// Canonical actor label for UI display.
    ///
    /// Suppresses the leading `@` prefix for [`ForgeKind::Feed`], email addresses, handles
    /// already prefixed with `@`, and multi-word display names containing whitespace; prefixes
    /// `@` for single-token handles.
    pub fn display_actor_label(&self) -> Option<String> {
        let actor = self.effective_actor()?;
        let trimmed = actor.login.trim();
        if trimmed.is_empty() {
            return None;
        }
        if self.forge == ForgeKind::Feed
            || trimmed.starts_with('@')
            || trimmed.contains('@')
            || trimmed.chars().any(char::is_whitespace)
        {
            Some(trimmed.to_string())
        } else {
            Some(format!("@{trimmed}"))
        }
    }

    /// Effective urgency tier for sorting, filtering, and OS alert thresholds.
    ///
    /// Uses the adapter's explicit [`Subject::urgency`] when supplied, otherwise infers a
    /// consistent semantic default from reason, subject type, and source category.
    pub fn effective_urgency(&self) -> Urgency {
        self.effective_urgency_with_providers::<std::collections::hash_map::RandomState>(None)
    }

    /// Like [`Self::effective_urgency`], honoring registered custom [`ProviderDescriptor`](crate::ProviderDescriptor) categories.
    pub fn effective_urgency_with_providers<S: std::hash::BuildHasher>(
        &self,
        providers: Option<
            &std::collections::HashMap<ForgeKind, crate::forge::ProviderDescriptor, S>,
        >,
    ) -> Urgency {
        if let Some(u) = self.subject.urgency {
            return u;
        }
        if matches!(
            self.reason,
            NotificationReason::SecurityAlert | NotificationReason::Alert
        ) || matches!(
            self.subject.subject_type,
            SubjectType::Alert
                | SubjectType::RepositoryVulnerabilityAlert
                | SubjectType::RepositoryDependabotAlertsThread
        ) {
            return Urgency::High;
        }
        if self.subject.checks.is_some_and(|c| c.failed > 0) {
            return Urgency::High;
        }
        let category = providers
            .and_then(|map| map.get(&self.forge))
            .map_or_else(|| self.forge.category(), |d| d.category);
        if category == SourceCategory::Feed
            || self.reason == NotificationReason::Broadcast
            || self.subject.subject_type == SubjectType::FeedEntry
        {
            return Urgency::Low;
        }
        Urgency::Normal
    }

    /// Normalized canonical external URL key for optional cross-source deduplication
    /// (lowercased scheme/host, stripped fragment & tracking parameters, trimmed trailing slash).
    pub fn canonical_url_key(&self) -> Option<String> {
        let raw = self.subject.html_url.as_ref()?;
        if !matches!(raw.scheme(), "http" | "https") {
            return None;
        }
        let host = raw.host_str()?.to_ascii_lowercase();
        let port_suffix = raw.port().map_or_else(String::new, |p| format!(":{p}"));
        let path = raw.path().trim_end_matches('/');
        let mut params: Vec<(String, String)> = raw
            .query_pairs()
            .filter(|(k, _)| {
                let kl = k.to_ascii_lowercase();
                kl != "notification_referrer_id"
                    && !kl.starts_with("utm_")
                    && kl != "fbclid"
                    && kl != "gclid"
            })
            .map(|(k, v)| (k.into_owned(), v.into_owned()))
            .collect();
        params.sort();
        let query = if params.is_empty() {
            String::new()
        } else {
            let joined: Vec<String> = params
                .into_iter()
                .map(|(k, v)| format!("{k}={v}"))
                .collect();
            format!("?{}", joined.join("&"))
        };
        Some(format!(
            "{}://{}{}{}{}",
            raw.scheme(),
            host,
            port_suffix,
            path,
            query
        ))
    }

    /// Default fallback web URL when enrichment and API URL resolution are unavailable.
    pub fn default_web_url(&self) -> Url {
        if let Some(html) = &self.subject.html_url {
            return html.clone();
        }
        let repo_str = self.repository.html_url.as_str().trim_end_matches('/');
        let suffix = match self.subject.subject_type {
            SubjectType::Issue => "/issues",
            SubjectType::PullRequest => match self.forge {
                ForgeKind::GitLab => "/-/merge_requests",
                ForgeKind::Bitbucket | ForgeKind::BitbucketDataCenter => "/pull-requests",
                ForgeKind::HuggingFace => "/discussions",
                _ => "/pulls",
            },
            SubjectType::Discussion => "/discussions",
            SubjectType::Release => "/releases",
            SubjectType::CheckSuite | SubjectType::WorkflowRun => "/actions",
            SubjectType::RepositoryAdvisory => "/security/advisories",
            SubjectType::RepositoryVulnerabilityAlert
            | SubjectType::RepositoryDependabotAlertsThread => "/security/dependabot",
            SubjectType::RepositoryInvitation => "/invitations",
            _ => "",
        };
        Url::parse(&format!("{repo_str}{suffix}"))
            .unwrap_or_else(|_| self.repository.html_url.clone())
    }
}

/// Notifications and error/SSO state bucket for a single enrolled account.
///
/// `Debug` redacts URL credentials and query strings in `hostname`.
#[non_exhaustive]
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccountNotifications {
    pub account_id: AccountId,
    pub forge: ForgeKind,
    pub hostname: String,
    pub account_login: String,
    pub notifications: Vec<Notification>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<ErrorInfo>,
    #[serde(default)]
    pub sso_required: bool,
    /// True only when page-1 transport failed (distinct from HTTP errors or page 2+ failures).
    #[serde(default)]
    pub transport_failure: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub synced_at: Option<DateTime<Utc>>,
}

impl std::fmt::Debug for AccountNotifications {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AccountNotifications")
            .field("account_id", &self.account_id)
            .field("forge", &self.forge)
            .field(
                "hostname",
                &crate::account::redact_hostname_for_display(&self.hostname),
            )
            .field("account_login", &self.account_login)
            .field("notifications_len", &self.notifications.len())
            .field("error", &self.error)
            .field("sso_required", &self.sso_required)
            .field("transport_failure", &self.transport_failure)
            .field("synced_at", &self.synced_at)
            .finish()
    }
}

impl AccountNotifications {
    /// Create a new empty bucket for an enrolled account.
    pub fn new(
        account_id: AccountId,
        forge: ForgeKind,
        hostname: impl Into<String>,
        account_login: impl Into<String>,
    ) -> Self {
        Self {
            account_id,
            forge,
            hostname: hostname.into(),
            account_login: account_login.into(),
            notifications: Vec::new(),
            error: None,
            sso_required: false,
            transport_failure: false,
            synced_at: None,
        }
    }

    /// Attach notification records to this bucket.
    pub fn with_notifications(mut self, notifications: Vec<Notification>) -> Self {
        self.notifications = notifications;
        self
    }

    /// Attach optional account sync error metadata.
    pub fn with_error(mut self, error: Option<ErrorInfo>) -> Self {
        self.error = error;
        self
    }

    /// Mark whether SSO authorization is required.
    pub const fn with_sso_required(mut self, sso_required: bool) -> Self {
        self.sso_required = sso_required;
        self
    }

    /// Mark whether page-1 transport failed.
    pub const fn with_transport_failure(mut self, transport_failure: bool) -> Self {
        self.transport_failure = transport_failure;
        self
    }

    /// Attach the timestamp of the last sync attempt.
    pub const fn with_synced_at(mut self, synced_at: Option<DateTime<Utc>>) -> Self {
        self.synced_at = synced_at;
        self
    }
}

fn strip_http_scheme_ignore_ascii_case(s: &str) -> &str {
    let bytes = s.as_bytes();
    if bytes.len() >= 8 && bytes[..8].eq_ignore_ascii_case(b"https://") {
        &s[8..]
    } else if bytes.len() >= 7 && bytes[..7].eq_ignore_ascii_case(b"http://") {
        &s[7..]
    } else {
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk_notif(forge: ForgeKind, kind: ContainerKind, full_name: &str) -> Notification {
        Notification {
            id: "1".to_string(),
            account_id: AccountId::from_raw("test:1"),
            forge,
            unread: true,
            updated_at: Utc::now(),
            reason: NotificationReason::Mention,
            subject: Subject::base("Hello", SubjectType::Issue, None, None),
            repository: Repository {
                name: "repo".to_string(),
                full_name: full_name.to_string(),
                html_url: Url::parse("https://example.com/repo").expect("url"),
                owner: RepositoryOwner {
                    login: "org".to_string(),
                    avatar_url: None,
                    user_type: UserType::Organization,
                },
                kind,
            },
            order: 0,
            forge_metadata: None,
        }
    }

    #[test]
    fn display_container_name_strips_host_only_for_application_containers() {
        let gotify = mk_notif(
            ForgeKind::Gotify,
            ContainerKind::Application,
            "push.example.com/Prod Cluster",
        );
        assert_eq!(gotify.display_container_name(), "Prod Cluster");

        let gotify_scheme = mk_notif(
            ForgeKind::Gotify,
            ContainerKind::Application,
            "HTTPS://push.example.com/Alert Manager",
        );
        assert_eq!(gotify_scheme.display_container_name(), "Alert Manager");

        let repo_loopback = mk_notif(
            ForgeKind::Gitea,
            ContainerKind::Repository,
            "localhost/my-repo",
        );
        assert_eq!(repo_loopback.display_container_name(), "localhost/my-repo");

        let repo_normal = mk_notif(
            ForgeKind::GitHub,
            ContainerKind::Repository,
            "forgecue/forgecue",
        );
        assert_eq!(repo_normal.display_container_name(), "forgecue/forgecue");
    }

    #[test]
    fn display_actor_label_applies_canonical_at_prefix_rules() {
        let mut gh = mk_notif(ForgeKind::GitHub, ContainerKind::Repository, "org/repo");
        assert_eq!(gh.display_actor_label(), None);

        gh.subject.author = Some(NotificationUser {
            login: "octocat".to_string(),
            name: None,
            avatar_url: None,
            html_url: None,
            user_type: UserType::User,
        });
        assert_eq!(gh.display_actor_label().as_deref(), Some("@octocat"));

        // Multi-word display name suppresses `@`
        let mut bb = mk_notif(ForgeKind::Bitbucket, ContainerKind::Repository, "ws/repo");
        bb.subject.author = Some(NotificationUser {
            login: "Ada Lovelace".to_string(),
            name: Some("Ada Lovelace".to_string()),
            avatar_url: None,
            html_url: None,
            user_type: UserType::User,
        });
        assert_eq!(bb.display_actor_label().as_deref(), Some("Ada Lovelace"));

        // Feed suppresses `@` even for single-token author names
        let mut feed = mk_notif(ForgeKind::Feed, ContainerKind::Feed, "Rust Blog");
        feed.subject.author = Some(NotificationUser {
            login: "rust-release-bot".to_string(),
            name: None,
            avatar_url: None,
            html_url: None,
            user_type: UserType::Bot,
        });
        assert_eq!(
            feed.display_actor_label().as_deref(),
            Some("rust-release-bot")
        );

        // Email addresses and already-prefixed handles never gain a second `@`
        let mut gerrit = mk_notif(ForgeKind::Gerrit, ContainerKind::Project, "platform/core");
        gerrit.subject.author = Some(NotificationUser {
            login: "alice@example.com".to_string(),
            name: None,
            avatar_url: None,
            html_url: None,
            user_type: UserType::User,
        });
        assert_eq!(
            gerrit.display_actor_label().as_deref(),
            Some("alice@example.com")
        );
    }

    #[test]
    fn reaction_content_emoji_covers_all_variants() {
        assert_eq!(ReactionContent::ThumbsUp.emoji(), "👍");
        assert_eq!(ReactionContent::ThumbsDown.emoji(), "👎");
        assert_eq!(ReactionContent::Laugh.emoji(), "😄");
        assert_eq!(ReactionContent::Hooray.emoji(), "🎉");
        assert_eq!(ReactionContent::Confused.emoji(), "😕");
        assert_eq!(ReactionContent::Heart.emoji(), "❤️");
        assert_eq!(ReactionContent::Rocket.emoji(), "🚀");
        assert_eq!(ReactionContent::Eyes.emoji(), "👀");
    }
}
