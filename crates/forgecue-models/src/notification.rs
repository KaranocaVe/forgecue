//! Unified notification domain model preserving forge-specific metadata.

use std::fmt;

use chrono::{DateTime, Utc};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use url::Url;

use crate::account::AccountId;
use crate::error::ErrorInfo;
use crate::forge::ForgeKind;

/// Actor / repository owner account classification.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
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
}

/// Repository owner metadata.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RepositoryOwner {
    pub login: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub avatar_url: Option<Url>,
    pub user_type: UserType,
}

/// Repository metadata attached to a notification.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Repository {
    pub name: String,
    pub full_name: String,
    pub html_url: Url,
    pub owner: RepositoryOwner,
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
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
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
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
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
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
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
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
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
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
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
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum CheckStatus {
    Success,
    Failure,
    Pending,
}

/// Enriched CI check counts for a Pull Request.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CheckSummary {
    pub status: CheckStatus,
    pub passed: u32,
    pub failed: u32,
    pub pending: u32,
    pub total: u32,
}

/// Pull request review state.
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
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ReviewDecision {
    Approved,
    ChangesRequested,
    ReviewRequired,
}

/// How the authenticated user was requested to review a PR.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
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

/// Grouped reaction count.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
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
            enriched: false,
        }
    }

    /// Reference identifier formatted consistently (`ENG-142`, `#123`, `!123` on GitLab MR,
    /// `CL 1756` on Gerrit, tag, or 7-char SHA).
    pub fn identifier(&self, forge: ForgeKind) -> Option<String> {
        if let Some(key) = &self.key
            && !key.is_empty()
        {
            return Some(key.clone());
        }
        if let Some(num) = self.number {
            if forge == ForgeKind::Gerrit {
                return Some(format!("CL {num}"));
            }
            let prefix =
                if forge == ForgeKind::GitLab && self.subject_type == SubjectType::PullRequest {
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
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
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
