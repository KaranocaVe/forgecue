//! Filter classification buckets, semantic inbox categories, and facet count computation.

use std::collections::HashMap;
use std::fmt;

#[cfg(feature = "schema")]
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::effective_source_category;
use crate::account::AccountId;
use crate::forge::{ForgeKind, ProviderDescriptor, SourceCategory};
use crate::notification::{
    CheckStatus, IssueStatusKind, Notification, NotificationReason, ReviewRequestType,
    SubjectState, SubjectType, Urgency, UserType,
};

/// User type filter bucket (matches `subject.author.user_type`).
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
pub enum UserTypeFilter {
    User,
    Bot,
    Organization,
    #[serde(rename = "other")]
    Other,
}

impl UserTypeFilter {
    /// Canonical wire string matching Serde serialization.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::User => "User",
            Self::Bot => "Bot",
            Self::Organization => "Organization",
            Self::Other => "other",
        }
    }

    pub fn classify(n: &Notification) -> Self {
        match n.effective_actor().map(|a| a.user_type) {
            Some(UserType::User | UserType::EnterpriseUserAccount) => Self::User,
            Some(UserType::Bot) => Self::Bot,
            Some(UserType::Organization) => Self::Organization,
            _ => Self::Other,
        }
    }
}

impl fmt::Display for UserTypeFilter {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Unified subject state filter bucket.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(rename_all = "lowercase")]
pub enum StateFilter {
    Open,
    Closed,
    Merged,
    Draft,
    Other,
}

impl StateFilter {
    /// Canonical `lowercase` wire string matching Serde serialization.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::Closed => "closed",
            Self::Merged => "merged",
            Self::Draft => "draft",
            Self::Other => "other",
        }
    }

    pub fn classify(n: &Notification) -> Self {
        match n.subject.state {
            Some(SubjectState::Open | SubjectState::Reopened) => Self::Open,
            Some(
                SubjectState::Closed
                | SubjectState::Completed
                | SubjectState::Duplicate
                | SubjectState::NotPlanned
                | SubjectState::Resolved,
            ) => Self::Closed,
            Some(SubjectState::Merged | SubjectState::MergeQueue) => Self::Merged,
            Some(SubjectState::Draft) => Self::Draft,
            _ => Self::Other,
        }
    }
}

impl fmt::Display for StateFilter {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Issue status filter bucket (workflow order preserved).
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum IssueStatusFilter {
    Backlog,
    Todo,
    InProgress,
    InReview,
    Done,
    NotPlanned,
    Duplicate,
    Other,
}

impl IssueStatusFilter {
    /// Canonical `snake_case` wire string matching Serde serialization.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Backlog => "backlog",
            Self::Todo => "todo",
            Self::InProgress => "in_progress",
            Self::InReview => "in_review",
            Self::Done => "done",
            Self::NotPlanned => "not_planned",
            Self::Duplicate => "duplicate",
            Self::Other => "other",
        }
    }

    pub fn classify(n: &Notification) -> Self {
        match n.subject.issue_status.as_ref().map(|s| s.kind) {
            Some(IssueStatusKind::Backlog) => Self::Backlog,
            Some(IssueStatusKind::Todo) => Self::Todo,
            Some(IssueStatusKind::InProgress) => Self::InProgress,
            Some(IssueStatusKind::InReview) => Self::InReview,
            Some(IssueStatusKind::Done) => Self::Done,
            Some(IssueStatusKind::NotPlanned) => Self::NotPlanned,
            Some(IssueStatusKind::Duplicate) => Self::Duplicate,
            Some(IssueStatusKind::Unknown) | None => Self::Other,
        }
    }
}

impl fmt::Display for IssueStatusFilter {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Review request filter bucket.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(rename_all = "lowercase")]
pub enum ReviewRequestFilter {
    Direct,
    Team,
    Other,
}

impl ReviewRequestFilter {
    /// Canonical `lowercase` wire string matching Serde serialization.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Direct => "direct",
            Self::Team => "team",
            Self::Other => "other",
        }
    }

    /// Matching predicate: a dual-requested PR matches BOTH `Direct` and `Team`.
    pub fn matches(self, n: &Notification) -> bool {
        let reqs = &n.subject.review_requested;
        match self {
            Self::Direct => reqs.contains(&ReviewRequestType::Direct),
            Self::Team => reqs.contains(&ReviewRequestType::Team),
            Self::Other => reqs.is_empty(),
        }
    }

    /// Mutually exclusive facet classification for badge counts (`Direct` beats `Team`).
    pub fn classify(n: &Notification) -> Self {
        let reqs = &n.subject.review_requested;
        if reqs.contains(&ReviewRequestType::Direct) {
            Self::Direct
        } else if reqs.contains(&ReviewRequestType::Team) {
            Self::Team
        } else {
            Self::Other
        }
    }
}

impl fmt::Display for ReviewRequestFilter {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// High-level semantic inbox category spanning all heterogeneous notification sources.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum InboxCategory {
    All,
    Unread,
    Reviews,
    Mentions,
    #[serde(alias = "checks")]
    Alerts,
    Tasks,
    Feeds,
}

impl InboxCategory {
    /// All built-in inbox categories in display order.
    pub const ALL: &'static [Self] = &[
        Self::All,
        Self::Unread,
        Self::Reviews,
        Self::Mentions,
        Self::Alerts,
        Self::Tasks,
        Self::Feeds,
    ];

    /// Canonical `snake_case` wire string matching Serde serialization (alias for [`Self::as_slug`]).
    pub const fn as_str(self) -> &'static str {
        self.as_slug()
    }

    pub const fn as_slug(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Unread => "unread",
            Self::Reviews => "reviews",
            Self::Mentions => "mentions",
            Self::Alerts => "alerts",
            Self::Tasks => "tasks",
            Self::Feeds => "feeds",
        }
    }

    /// Parse a category slug (case-insensitive; accepts `"checks"` as a compatibility alias for `"alerts"`).
    pub fn from_slug(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "all" => Some(Self::All),
            "unread" => Some(Self::Unread),
            "reviews" | "review" => Some(Self::Reviews),
            "mentions" | "mention" => Some(Self::Mentions),
            "alerts" | "alert" | "checks" | "ci" => Some(Self::Alerts),
            "tasks" | "task" | "assigned" => Some(Self::Tasks),
            "feeds" | "feed" | "broadcasts" => Some(Self::Feeds),
            _ => None,
        }
    }

    /// Evaluate whether a notification belongs to this semantic inbox category.
    pub fn matches(self, n: &Notification) -> bool {
        match self {
            Self::All => true,
            Self::Unread => n.unread,
            Self::Reviews => {
                matches!(
                    n.reason,
                    NotificationReason::ReviewRequested
                        | NotificationReason::ApprovalRequested
                        | NotificationReason::AttentionRequested
                ) || n.subject.subject_type == SubjectType::ChangeList
                    || !n.subject.review_requested.is_empty()
                    || n.subject.review_decision.is_some()
            }
            Self::Mentions => matches!(
                n.reason,
                NotificationReason::Mention
                    | NotificationReason::TeamMention
                    | NotificationReason::Reply
            ),
            Self::Alerts => {
                matches!(
                    n.reason,
                    NotificationReason::CiActivity
                        | NotificationReason::SecurityAlert
                        | NotificationReason::SecurityAdvisoryCredit
                        | NotificationReason::Alert
                ) || matches!(
                    n.subject.subject_type,
                    SubjectType::CheckSuite
                        | SubjectType::WorkflowRun
                        | SubjectType::Alert
                        | SubjectType::RepositoryVulnerabilityAlert
                        | SubjectType::RepositoryDependabotAlertsThread
                        | SubjectType::RepositoryAdvisory
                ) || n.subject.checks.is_some_and(|c| {
                    c.failed > 0 || matches!(c.status, CheckStatus::Failure | CheckStatus::Pending)
                }) || n.subject.urgency.is_some_and(|u| u >= Urgency::High)
            }
            Self::Tasks => {
                n.reason == NotificationReason::Assign
                    || matches!(
                        n.subject.subject_type,
                        SubjectType::Task | SubjectType::Issue | SubjectType::ProjectUpdate
                    )
            }
            Self::Feeds => Self::matches_feeds_with_category(n, n.forge.category()),
        }
    }

    /// Evaluate category membership with optional registered provider metadata.
    pub fn matches_with_providers<S: std::hash::BuildHasher>(
        self,
        n: &Notification,
        providers: Option<&HashMap<ForgeKind, ProviderDescriptor, S>>,
    ) -> bool {
        if self == Self::Feeds {
            let cat = effective_source_category(&n.forge, providers);
            return Self::matches_feeds_with_category(n, cat);
        }
        self.matches(n)
    }

    fn matches_feeds_with_category(n: &Notification, source_category: SourceCategory) -> bool {
        source_category == SourceCategory::Feed
            || ((n.reason == NotificationReason::Broadcast
                || matches!(
                    n.subject.subject_type,
                    SubjectType::FeedEntry
                        | SubjectType::Release
                        | SubjectType::Message
                        | SubjectType::Topic
                ))
                && !Self::Alerts.matches(n)
                && !Self::Mentions.matches(n))
    }
}

impl fmt::Display for InboxCategory {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Facet counts computed across notifications for authoritative UI/CLI badges.
#[non_exhaustive]
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FilterFacetCounts {
    pub subject_types: HashMap<SubjectType, usize>,
    pub reasons: HashMap<NotificationReason, usize>,
    pub user_types: HashMap<UserTypeFilter, usize>,
    pub states: HashMap<StateFilter, usize>,
    pub issue_statuses: HashMap<IssueStatusFilter, usize>,
    pub review_request_types: HashMap<ReviewRequestFilter, usize>,
    pub accounts: HashMap<AccountId, usize>,
    #[serde(default)]
    pub categories: HashMap<InboxCategory, usize>,
    #[serde(default)]
    pub forges: HashMap<ForgeKind, usize>,
    #[serde(default)]
    pub source_categories: HashMap<SourceCategory, usize>,
    #[serde(default)]
    pub urgencies: HashMap<Urgency, usize>,
}

/// Compute facet counts over a collection of notifications.
pub fn compute_facet_counts(notifications: &[Notification]) -> FilterFacetCounts {
    compute_facet_counts_with_providers::<std::collections::hash_map::RandomState>(
        notifications,
        None,
    )
}

/// Compute facet counts using registered provider metadata for custom [`ForgeKind::Custom`] sources.
pub fn compute_facet_counts_with_providers<S: std::hash::BuildHasher>(
    notifications: &[Notification],
    providers: Option<&HashMap<ForgeKind, ProviderDescriptor, S>>,
) -> FilterFacetCounts {
    let mut counts = FilterFacetCounts::default();
    for n in notifications {
        *counts
            .subject_types
            .entry(n.subject.subject_type)
            .or_insert(0) += 1;
        *counts.reasons.entry(n.reason).or_insert(0) += 1;
        *counts
            .user_types
            .entry(UserTypeFilter::classify(n))
            .or_insert(0) += 1;
        *counts.states.entry(StateFilter::classify(n)).or_insert(0) += 1;
        *counts
            .issue_statuses
            .entry(IssueStatusFilter::classify(n))
            .or_insert(0) += 1;
        *counts
            .review_request_types
            .entry(ReviewRequestFilter::classify(n))
            .or_insert(0) += 1;
        *counts.accounts.entry(n.account_id.clone()).or_insert(0) += 1;
        *counts.forges.entry(n.forge.clone()).or_insert(0) += 1;
        *counts
            .source_categories
            .entry(effective_source_category(&n.forge, providers))
            .or_insert(0) += 1;
        *counts
            .urgencies
            .entry(n.effective_urgency_with_providers(providers))
            .or_insert(0) += 1;
        for &cat in InboxCategory::ALL {
            if cat.matches_with_providers(n, providers) {
                *counts.categories.entry(cat).or_insert(0) += 1;
            }
        }
    }
    counts
}
