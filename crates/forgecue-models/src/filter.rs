//! Complete notification filtering, search token parsing, and facet classification.
//!
//! Covers full Gitify v8.4.0 filtering semantics plus generalized multi-source dimensions:
//! - Between distinct categories: logical AND.
//! - Within checkbox categories: logical OR (empty = unrestricted).
//! - Search qualifiers (`org:`, `repo:`, `title:`, `author:`, `commenter:`, `source:`, `urgency:`):
//!   per-qualifier `(include empty OR any include matches) AND (exclude empty OR no exclude matches)`,
//!   ANDed across distinct qualifiers (supports quoted multi-word values).
//! - Base filters (`org:`, `repo:`, `title:`, `source:`, `urgency:`, `forges`, `source_categories`,
//!   `urgencies`, `subject_types`, `reasons`) execute pre-enrichment;
//!   detailed filters (`author:`, `commenter:`, `user_types`, `hide_bots`, `states`,
//!   `issue_statuses`, `review_request_types`) execute post-enrichment and are bypassed only when
//!   `detailed_notifications` is disabled **and** `!n.subject.enriched` (natively enriched
//!   non-GitHub items always honor detailed filters).

use std::collections::HashMap;
use std::fmt;
use std::str::FromStr;

#[cfg(feature = "schema")]
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::account::AccountId;
use crate::forge::{ForgeKind, SourceCategory};
use crate::notification::{
    CheckStatus, IssueStatusKind, Notification, NotificationReason, ReviewRequestType,
    SubjectState, SubjectType, Urgency, UserType,
};

/// Search qualifier prefix supported by Gitify and ForgeCue.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(rename_all = "lowercase")]
pub enum SearchQualifier {
    Author,
    Commenter,
    Org,
    Repo,
    Source,
    Title,
    Urgency,
}

impl SearchQualifier {
    /// Qualifiers that execute pre-enrichment against base notification fields.
    pub const BASE: &'static [Self] = &[
        Self::Org,
        Self::Repo,
        Self::Title,
        Self::Source,
        Self::Urgency,
    ];
    /// Qualifiers requiring enriched or natively populated actor details.
    pub const DETAILED: &'static [Self] = &[Self::Author, Self::Commenter];
    /// All supported search token qualifiers.
    pub const ALL: &'static [Self] = &[
        Self::Org,
        Self::Repo,
        Self::Title,
        Self::Source,
        Self::Urgency,
        Self::Author,
        Self::Commenter,
    ];

    pub const fn prefix(self) -> &'static str {
        match self {
            Self::Author => "author:",
            Self::Commenter => "commenter:",
            Self::Org => "org:",
            Self::Repo => "repo:",
            Self::Source => "source:",
            Self::Title => "title:",
            Self::Urgency => "urgency:",
        }
    }

    pub const fn requires_detailed(self) -> bool {
        matches!(self, Self::Author | Self::Commenter)
    }
}

/// Validated search token (e.g., `org:gitify-app`, `repo:"Release notes from forgecue"`, `source:sentry`).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(try_from = "String", into = "String")]
pub struct SearchToken {
    qualifier: SearchQualifier,
    value: String,
}

impl SearchToken {
    /// Parse and normalize raw user input matching Gitify's rules while supporting quoted
    /// multi-word container/title values (`repo:"Release notes from forgecue"`) and
    /// multi-source qualifiers (`source:sentry`, `urgency:high`).
    pub fn parse(raw: &str) -> Result<Self, String> {
        let trimmed = raw.trim();
        let lower = trimmed.to_ascii_lowercase();
        let mut matched = None;
        for &q in SearchQualifier::ALL {
            if lower.starts_with(q.prefix()) {
                matched = Some((q, &trimmed[q.prefix().len()..]));
                break;
            }
        }
        let (qualifier, rest) =
            matched.ok_or_else(|| format!("unsupported search token qualifier in '{trimmed}'"))?;
        let val_trimmed = rest.trim();

        let (normalized, was_quoted) =
            if val_trimmed.len() >= 2 && val_trimmed.starts_with('"') && val_trimmed.ends_with('"')
            {
                (val_trimmed[1..val_trimmed.len() - 1].trim(), true)
            } else {
                let val = match qualifier {
                    SearchQualifier::Title => val_trimmed.split_whitespace().next().unwrap_or(""),
                    _ => val_trimmed,
                };
                (val, false)
            };

        if normalized.is_empty() {
            return Err(format!(
                "search token '{}' has empty value",
                qualifier.prefix()
            ));
        }
        if normalized.chars().any(char::is_control) {
            return Err(format!(
                "search token '{}' contains invalid control characters",
                qualifier.prefix()
            ));
        }
        if !was_quoted && normalized.chars().any(char::is_whitespace) {
            return Err(format!(
                "search token '{}' contains whitespace (wrap multi-word values in quotes)",
                qualifier.prefix()
            ));
        }

        if qualifier == SearchQualifier::Source
            && ForgeKind::from_str(normalized).is_err()
            && SourceCategory::from_str(normalized).is_err()
            && ForgeKind::custom(normalized).is_err()
        {
            return Err(format!("unknown source qualifier value '{normalized}'"));
        }
        if qualifier == SearchQualifier::Urgency && Urgency::from_str(normalized).is_err() {
            return Err(format!("unknown urgency qualifier value '{normalized}'"));
        }

        Ok(Self {
            qualifier,
            value: normalized.to_string(),
        })
    }

    pub const fn qualifier(&self) -> SearchQualifier {
        self.qualifier
    }

    pub fn value(&self) -> &str {
        &self.value
    }

    pub fn canonical(&self) -> String {
        if self.value.chars().any(char::is_whitespace) {
            format!("{}\"{}\"", self.qualifier.prefix(), self.value)
        } else {
            format!("{}{}", self.qualifier.prefix(), self.value)
        }
    }

    /// Evaluate whether a notification matches this token (zero-allocation for exact qualifiers).
    pub fn matches(&self, n: &Notification) -> bool {
        self.matches_with_providers::<std::collections::hash_map::RandomState>(n, None)
    }

    /// Evaluate this search token with optional registered provider metadata (so custom
    /// [`ForgeKind::Custom`] sources resolve their true [`SourceCategory`]).
    pub fn matches_with_providers<S: std::hash::BuildHasher>(
        &self,
        n: &Notification,
        providers: Option<&HashMap<ForgeKind, crate::forge::ProviderDescriptor, S>>,
    ) -> bool {
        match self.qualifier {
            SearchQualifier::Org => n.repository.owner.login.eq_ignore_ascii_case(&self.value),
            SearchQualifier::Repo => {
                n.repository.full_name.eq_ignore_ascii_case(&self.value)
                    || n.repository.name.eq_ignore_ascii_case(&self.value)
            }
            SearchQualifier::Title => {
                contains_ascii_case_insensitive(&n.subject.title, &self.value)
            }
            SearchQualifier::Source => {
                let effective_cat = providers
                    .and_then(|map| map.get(&n.forge))
                    .map_or_else(|| n.forge.category(), |d| d.category);
                n.forge.as_str().eq_ignore_ascii_case(&self.value)
                    || ForgeKind::from_str(&self.value).is_ok_and(|k| k == n.forge)
                    || SourceCategory::from_str(&self.value).is_ok_and(|c| c == effective_cat)
            }
            SearchQualifier::Urgency => Urgency::from_str(&self.value)
                .is_ok_and(|u| u == n.effective_urgency_with_providers(providers)),
            SearchQualifier::Author => n
                .effective_actor()
                .is_some_and(|a| login_matches_token(&a.login, a.user_type, &self.value)),
            SearchQualifier::Commenter => n
                .subject
                .commenter
                .as_ref()
                .is_some_and(|c| login_matches_token(&c.login, c.user_type, &self.value)),
        }
    }
}

fn strip_bot_suffix(s: &str) -> &str {
    let len = s.len();
    if len >= 5 && s.as_bytes()[len - 5..].eq_ignore_ascii_case(b"[bot]") {
        &s[..len - 5]
    } else {
        s
    }
}

fn login_matches_token(login: &str, user_type: UserType, needle: &str) -> bool {
    if login.eq_ignore_ascii_case(needle) {
        return true;
    }
    if user_type == UserType::Bot {
        return strip_bot_suffix(login).eq_ignore_ascii_case(strip_bot_suffix(needle));
    }
    false
}

fn contains_ascii_case_insensitive(haystack: &str, needle: &str) -> bool {
    if needle.is_empty() {
        return true;
    }
    if needle.is_ascii() {
        let nb = needle.as_bytes();
        let hb = haystack.as_bytes();
        if nb.len() > hb.len() {
            return false;
        }
        return hb.windows(nb.len()).any(|w| w.eq_ignore_ascii_case(nb));
    }
    haystack.to_lowercase().contains(&needle.to_lowercase())
}

impl fmt::Display for SearchToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.canonical())
    }
}

impl TryFrom<String> for SearchToken {
    type Error = String;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::parse(&value)
    }
}

impl From<SearchToken> for String {
    fn from(token: SearchToken) -> Self {
        token.canonical()
    }
}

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
    pub fn classify(n: &Notification) -> Self {
        match n.effective_actor().map(|a| a.user_type) {
            Some(UserType::User | UserType::EnterpriseUserAccount) => Self::User,
            Some(UserType::Bot) => Self::Bot,
            Some(UserType::Organization) => Self::Organization,
            _ => Self::Other,
        }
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

/// Portable filter configuration stored in `config.json`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(rename_all = "camelCase", default)]
pub struct PortableFilters {
    pub include_search_tokens: Vec<SearchToken>,
    pub exclude_search_tokens: Vec<SearchToken>,
    pub user_types: Vec<UserTypeFilter>,
    pub subject_types: Vec<SubjectType>,
    pub states: Vec<StateFilter>,
    pub issue_statuses: Vec<IssueStatusFilter>,
    pub reasons: Vec<NotificationReason>,
    pub review_request_types: Vec<ReviewRequestFilter>,
    /// Optional provider filter (empty = all providers).
    pub forges: Vec<ForgeKind>,
    /// Optional source domain category filter (empty = all domains).
    pub source_categories: Vec<SourceCategory>,
    /// Optional urgency tier filter (empty = all urgencies).
    pub urgencies: Vec<Urgency>,
    /// Exclude notifications authored/triggered by recognized bots without swallowing
    /// system-generated observability alerts or push relays.
    pub hide_bots: bool,
}

impl PortableFilters {
    /// Deduplicate all filter vectors preserving first-seen order (case-insensitive for search tokens).
    pub fn deduplicate(&mut self) {
        dedup_search_tokens_preserve_order(&mut self.include_search_tokens);
        dedup_search_tokens_preserve_order(&mut self.exclude_search_tokens);
        dedup_preserve_order(&mut self.user_types);
        dedup_preserve_order(&mut self.subject_types);
        dedup_preserve_order(&mut self.states);
        dedup_preserve_order(&mut self.issue_statuses);
        dedup_preserve_order(&mut self.reasons);
        dedup_preserve_order(&mut self.review_request_types);
        dedup_preserve_order(&mut self.forges);
        dedup_preserve_order(&mut self.source_categories);
        dedup_preserve_order(&mut self.urgencies);
    }

    pub fn is_empty(&self) -> bool {
        self.include_search_tokens.is_empty()
            && self.exclude_search_tokens.is_empty()
            && self.user_types.is_empty()
            && self.subject_types.is_empty()
            && self.states.is_empty()
            && self.issue_statuses.is_empty()
            && self.reasons.is_empty()
            && self.review_request_types.is_empty()
            && self.forges.is_empty()
            && self.source_categories.is_empty()
            && self.urgencies.is_empty()
            && !self.hide_bots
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
        providers: Option<&HashMap<ForgeKind, crate::forge::ProviderDescriptor, S>>,
    ) -> bool {
        if self == Self::Feeds {
            let cat = providers
                .and_then(|map| map.get(&n.forge))
                .map_or_else(|| n.forge.category(), |d| d.category);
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

fn effective_source_category<S: std::hash::BuildHasher>(
    forge: &ForgeKind,
    providers: Option<&HashMap<ForgeKind, crate::forge::ProviderDescriptor, S>>,
) -> SourceCategory {
    providers
        .and_then(|map| map.get(forge))
        .map_or_else(|| forge.category(), |d| d.category)
}

fn effective_display_name<'a, S: std::hash::BuildHasher>(
    forge: &'a ForgeKind,
    providers: Option<&'a HashMap<ForgeKind, crate::forge::ProviderDescriptor, S>>,
) -> &'a str {
    providers
        .and_then(|map| map.get(forge))
        .map_or_else(|| forge.display_name(), |d| d.display_name.as_str())
}

/// Full runtime filter specification combining portable filters, device-local account filters,
/// optional view-level source/category/urgency/reason/repository filters, and free-text search.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FilterSet {
    pub portable: PortableFilters,
    /// Optional device-local account filter (empty = all accounts).
    #[serde(default)]
    pub accounts: Vec<AccountId>,
    /// Optional quick free-text search (case-insensitive substring over title, repo, owner, actor, excerpt, key).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub search_query: Option<String>,
    /// Filter only unread items if `Some(true)`, or only read if `Some(false)`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unread_only: Option<bool>,
    /// Optional view-level reason filter (OR within list, ANDed with portable filters).
    #[serde(default)]
    pub extra_reasons: Vec<NotificationReason>,
    /// Optional view-level provider filter (OR within list, ANDed with portable filters).
    #[serde(default)]
    pub forges: Vec<ForgeKind>,
    /// Optional view-level source category filter (OR within list, ANDed with portable filters).
    #[serde(default)]
    pub source_categories: Vec<SourceCategory>,
    /// Optional view-level urgency filter (OR within list, ANDed with portable filters).
    #[serde(default)]
    pub urgencies: Vec<Urgency>,
    /// Optional exact case-insensitive repository/container filter (`owner/repo`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repository: Option<String>,
    /// Optional high-level inbox category filter.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub category: Option<InboxCategory>,
}

impl FilterSet {
    pub fn has_active_filters(&self) -> bool {
        !self.portable.is_empty()
            || !self.accounts.is_empty()
            || self
                .search_query
                .as_deref()
                .is_some_and(|s| !s.trim().is_empty())
            || self.unread_only.is_some()
            || !self.extra_reasons.is_empty()
            || !self.forges.is_empty()
            || !self.source_categories.is_empty()
            || !self.urgencies.is_empty()
            || self.repository.is_some()
            || self.category.is_some_and(|c| c != InboxCategory::All)
    }
}

fn passes_search_for_qualifier<S: std::hash::BuildHasher>(
    n: &Notification,
    qualifier: SearchQualifier,
    includes: &[SearchToken],
    excludes: &[SearchToken],
    providers: Option<&HashMap<ForgeKind, crate::forge::ProviderDescriptor, S>>,
) -> bool {
    let mut has_inc = false;
    let mut matched_inc = false;
    for tok in includes {
        if tok.qualifier() == qualifier {
            has_inc = true;
            if !matched_inc && tok.matches_with_providers(n, providers) {
                matched_inc = true;
            }
        }
    }
    if has_inc && !matched_inc {
        return false;
    }

    for tok in excludes {
        if tok.qualifier() == qualifier && tok.matches_with_providers(n, providers) {
            return false;
        }
    }
    true
}

/// Evaluate base (pre-enrichment) filters: `org:`, `repo:`, `title:`, `source:`, `urgency:`,
/// `subject_types`, `reasons`, `forges`, `source_categories`, `urgencies`, and `hide_bots`.
pub fn matches_base_filters(n: &Notification, filters: &PortableFilters) -> bool {
    matches_base_filters_with_providers::<std::collections::hash_map::RandomState>(n, filters, None)
}

/// Evaluate base filters with optional registered provider metadata for custom sources.
pub fn matches_base_filters_with_providers<S: std::hash::BuildHasher>(
    n: &Notification,
    filters: &PortableFilters,
    providers: Option<&HashMap<ForgeKind, crate::forge::ProviderDescriptor, S>>,
) -> bool {
    for &q in SearchQualifier::BASE {
        if !passes_search_for_qualifier(
            n,
            q,
            &filters.include_search_tokens,
            &filters.exclude_search_tokens,
            providers,
        ) {
            return false;
        }
    }

    if !filters.forges.is_empty() && !filters.forges.contains(&n.forge) {
        return false;
    }

    if !filters.source_categories.is_empty()
        && !filters
            .source_categories
            .contains(&effective_source_category(&n.forge, providers))
    {
        return false;
    }

    if !filters.urgencies.is_empty()
        && !filters
            .urgencies
            .contains(&n.effective_urgency_with_providers(providers))
    {
        return false;
    }

    if !filters.subject_types.is_empty() && !filters.subject_types.contains(&n.subject.subject_type)
    {
        return false;
    }

    if !filters.reasons.is_empty() && !filters.reasons.contains(&n.reason) {
        return false;
    }

    if filters.hide_bots && UserTypeFilter::classify(n) == UserTypeFilter::Bot {
        return false;
    }

    true
}

/// Evaluate detailed (post-enrichment) filters.
///
/// Only bypassed when `detailed_enabled == false` AND the notification itself was not natively
/// enriched by its source (`!n.subject.enriched`), so natively rich sources (Linear, Gerrit,
/// Sentry, GitLab, Bitbucket DC, etc.) remain filterable even when GitHub GraphQL enrichment is off.
pub fn matches_detailed_filters(
    n: &Notification,
    filters: &PortableFilters,
    detailed_enabled: bool,
) -> bool {
    if !detailed_enabled && !n.subject.enriched {
        return true;
    }

    for &q in SearchQualifier::DETAILED {
        if !passes_search_for_qualifier::<std::collections::hash_map::RandomState>(
            n,
            q,
            &filters.include_search_tokens,
            &filters.exclude_search_tokens,
            None,
        ) {
            return false;
        }
    }

    if !filters.user_types.is_empty() && !filters.user_types.contains(&UserTypeFilter::classify(n))
    {
        return false;
    }

    if !filters.states.is_empty() && !filters.states.contains(&StateFilter::classify(n)) {
        return false;
    }

    if !filters.issue_statuses.is_empty()
        && !filters
            .issue_statuses
            .contains(&IssueStatusFilter::classify(n))
    {
        return false;
    }

    if !filters.review_request_types.is_empty()
        && !filters.review_request_types.iter().any(|rf| rf.matches(n))
    {
        return false;
    }

    true
}

/// Pre-parsed free-text search term (avoids re-parsing qualifiers on every notification).
enum ParsedSearchTerm<'a> {
    Qualifier(SearchToken),
    NegatedQualifier(SearchToken),
    Text(&'a str),
}

impl ParsedSearchTerm<'_> {
    fn matches<S: std::hash::BuildHasher>(
        &self,
        n: &Notification,
        providers: Option<&HashMap<ForgeKind, crate::forge::ProviderDescriptor, S>>,
    ) -> bool {
        match self {
            Self::Qualifier(token) => token.matches_with_providers(n, providers),
            Self::NegatedQualifier(token) => !token.matches_with_providers(n, providers),
            Self::Text(needle) => {
                contains_ascii_case_insensitive(&n.subject.title, needle)
                    || contains_ascii_case_insensitive(&n.repository.full_name, needle)
                    || contains_ascii_case_insensitive(&n.repository.owner.login, needle)
                    || contains_ascii_case_insensitive(n.forge.as_str(), needle)
                    || contains_ascii_case_insensitive(
                        effective_display_name(&n.forge, providers),
                        needle,
                    )
                    || n.subject
                        .excerpt
                        .as_deref()
                        .is_some_and(|e| contains_ascii_case_insensitive(e, needle))
                    || n.subject
                        .author
                        .as_ref()
                        .is_some_and(|a| contains_ascii_case_insensitive(&a.login, needle))
                    || n.subject
                        .user
                        .as_ref()
                        .is_some_and(|u| contains_ascii_case_insensitive(&u.login, needle))
                    || n.subject
                        .key
                        .as_deref()
                        .is_some_and(|k| contains_ascii_case_insensitive(k, needle))
                    || n.subject
                        .identifier(&n.forge)
                        .as_deref()
                        .is_some_and(|id| contains_ascii_case_insensitive(id, needle))
                    || n.subject.number.is_some_and(|num| {
                        let num_s = format!("#{num}");
                        contains_ascii_case_insensitive(&num_s, needle)
                    })
                    || n.subject
                        .labels
                        .iter()
                        .any(|l| contains_ascii_case_insensitive(&l.name, needle))
            }
        }
    }
}

/// Split a free-text query on ASCII whitespace while keeping double-quoted substrings intact
/// (e.g. `repo:"Release notes from rust" "lock timeout"`).
fn tokenize_free_text(query: &str) -> Vec<&str> {
    let mut tokens = Vec::new();
    let mut in_quotes = false;
    let mut token_start: Option<usize> = None;

    for (idx, ch) in query.char_indices() {
        if ch == '"' {
            if token_start.is_none() {
                token_start = Some(idx);
            }
            in_quotes = !in_quotes;
        } else if ch.is_whitespace() && !in_quotes {
            if let Some(start) = token_start.take() {
                tokens.push(&query[start..idx]);
            }
        } else if token_start.is_none() {
            token_start = Some(idx);
        }
    }
    if let Some(start) = token_start {
        tokens.push(&query[start..]);
    }
    tokens
}

fn parse_free_text_terms(query: &str) -> Vec<ParsedSearchTerm<'_>> {
    tokenize_free_text(query)
        .into_iter()
        .filter_map(|raw| {
            if let Some(rest) = raw.strip_prefix('-')
                && let Ok(tok) = SearchToken::parse(rest)
            {
                return Some(ParsedSearchTerm::NegatedQualifier(tok));
            }
            if let Ok(tok) = SearchToken::parse(raw) {
                return Some(ParsedSearchTerm::Qualifier(tok));
            }
            let unquoted = raw
                .strip_prefix('"')
                .and_then(|s| s.strip_suffix('"'))
                .unwrap_or(raw)
                .trim();
            (!unquoted.is_empty()).then_some(ParsedSearchTerm::Text(unquoted))
        })
        .collect()
}

/// Evaluate quick free-text search query (supports space-separated terms ANDed together).
pub fn matches_free_text(n: &Notification, query: &str) -> bool {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return true;
    }
    let terms = parse_free_text_terms(trimmed);
    terms
        .iter()
        .all(|term| term.matches::<std::collections::hash_map::RandomState>(n, None))
}

/// Evaluate all filters (account + base + detailed + unread + free-text search).
pub fn matches_filter_set(
    n: &Notification,
    filters: &FilterSet,
    detailed_enabled: bool,
    apply_account_filter: bool,
) -> bool {
    let pre_parsed = filters
        .search_query
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(parse_free_text_terms);
    matches_filter_set_with_terms::<std::collections::hash_map::RandomState>(
        n,
        filters,
        pre_parsed.as_deref(),
        detailed_enabled,
        apply_account_filter,
        None,
    )
}

fn matches_filter_set_with_terms<S: std::hash::BuildHasher>(
    n: &Notification,
    filters: &FilterSet,
    pre_parsed_terms: Option<&[ParsedSearchTerm<'_>]>,
    detailed_enabled: bool,
    apply_account_filter: bool,
    providers: Option<&HashMap<ForgeKind, crate::forge::ProviderDescriptor, S>>,
) -> bool {
    if apply_account_filter
        && !filters.accounts.is_empty()
        && !filters.accounts.contains(&n.account_id)
    {
        return false;
    }

    if let Some(want_unread) = filters.unread_only
        && n.unread != want_unread
    {
        return false;
    }

    if !filters.extra_reasons.is_empty() && !filters.extra_reasons.contains(&n.reason) {
        return false;
    }

    if !filters.forges.is_empty() && !filters.forges.contains(&n.forge) {
        return false;
    }

    if !filters.source_categories.is_empty()
        && !filters
            .source_categories
            .contains(&effective_source_category(&n.forge, providers))
    {
        return false;
    }

    if !filters.urgencies.is_empty()
        && !filters
            .urgencies
            .contains(&n.effective_urgency_with_providers(providers))
    {
        return false;
    }

    if let Some(repo) = &filters.repository
        && !n.repository.full_name.eq_ignore_ascii_case(repo)
    {
        return false;
    }

    if let Some(cat) = filters.category
        && !cat.matches_with_providers(n, providers)
    {
        return false;
    }

    if !matches_base_filters_with_providers(n, &filters.portable, providers) {
        return false;
    }

    if !matches_detailed_filters(n, &filters.portable, detailed_enabled) {
        return false;
    }

    if let Some(terms) = pre_parsed_terms
        && !terms.iter().all(|term| term.matches(n, providers))
    {
        return false;
    }

    true
}

/// Filter a slice of notifications returning cloned matches in input order.
pub fn filter_notifications(
    notifications: &[Notification],
    filters: &FilterSet,
    detailed_enabled: bool,
    apply_account_filter: bool,
) -> Vec<Notification> {
    filter_notifications_with_providers::<std::collections::hash_map::RandomState>(
        notifications,
        filters,
        detailed_enabled,
        apply_account_filter,
        None,
    )
}

/// Filter notifications using registered provider descriptors so custom [`ForgeKind::Custom`]
/// sources resolve their true [`SourceCategory`] and display name.
pub fn filter_notifications_with_providers<S: std::hash::BuildHasher>(
    notifications: &[Notification],
    filters: &FilterSet,
    detailed_enabled: bool,
    apply_account_filter: bool,
    providers: Option<&HashMap<ForgeKind, crate::forge::ProviderDescriptor, S>>,
) -> Vec<Notification> {
    let pre_parsed = filters
        .search_query
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(parse_free_text_terms);
    notifications
        .iter()
        .filter(|n| {
            matches_filter_set_with_terms(
                n,
                filters,
                pre_parsed.as_deref(),
                detailed_enabled,
                apply_account_filter,
                providers,
            )
        })
        .cloned()
        .collect()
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
    providers: Option<&HashMap<ForgeKind, crate::forge::ProviderDescriptor, S>>,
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

fn dedup_preserve_order<T: Eq + std::hash::Hash + Clone>(items: &mut Vec<T>) {
    let mut seen = std::collections::HashSet::with_capacity(items.len());
    items.retain(|item| seen.insert(item.clone()));
}

fn dedup_search_tokens_preserve_order(items: &mut Vec<SearchToken>) {
    let mut seen = std::collections::HashSet::with_capacity(items.len());
    items.retain(|item| seen.insert((item.qualifier(), item.value().to_ascii_lowercase())));
}

#[cfg(test)]
mod tests {
    use chrono::Utc;
    use proptest::prelude::*;
    use url::Url;

    use super::*;
    use crate::forge::ForgeKind;
    use crate::notification::{NotificationUser, Repository, RepositoryOwner, Subject};

    fn sample_notification(
        org: &str,
        repo: &str,
        title: &str,
        author: &str,
        is_bot: bool,
    ) -> Notification {
        let mut subject = Subject::base(title, SubjectType::PullRequest, None, None);
        subject.state = Some(SubjectState::Open);
        subject.author = Some(NotificationUser {
            login: author.to_string(),
            name: None,
            avatar_url: None,
            html_url: None,
            user_type: if is_bot {
                UserType::Bot
            } else {
                UserType::User
            },
        });
        subject.review_requested = vec![ReviewRequestType::Direct, ReviewRequestType::Team];

        Notification {
            id: "100".to_string(),
            account_id: AccountId::from_raw("github:github.com:1:pat"),
            forge: ForgeKind::GitHub,
            unread: true,
            updated_at: Utc::now(),
            reason: NotificationReason::ReviewRequested,
            subject,
            repository: Repository {
                name: repo.to_string(),
                full_name: format!("{org}/{repo}"),
                html_url: Url::parse("https://github.com/org/repo").expect("static valid url"),
                owner: RepositoryOwner {
                    login: org.to_string(),
                    avatar_url: None,
                    user_type: UserType::Organization,
                },
                kind: crate::notification::ContainerKind::Repository,
            },
            order: 0,
            forge_metadata: None,
        }
    }

    #[test]
    fn search_token_or_within_qualifier_and_across_qualifiers_and_exclude_wins() {
        let n = sample_notification("forgecue", "core", "Fix race condition", "alice", false);
        let mut filters = PortableFilters::default();
        filters
            .include_search_tokens
            .push(SearchToken::parse("org:other").expect("valid"));
        filters
            .include_search_tokens
            .push(SearchToken::parse("org:ForgeCue").expect("valid"));
        filters
            .include_search_tokens
            .push(SearchToken::parse("title:race extra").expect("valid"));
        assert!(matches_base_filters(&n, &filters));

        // Exclude overrides include for the same qualifier
        filters
            .exclude_search_tokens
            .push(SearchToken::parse("org:forgecue").expect("valid"));
        assert!(!matches_base_filters(&n, &filters));
    }

    #[test]
    fn dual_review_request_matches_both_but_classifies_as_direct() {
        let n = sample_notification("org", "repo", "PR", "alice", false);
        assert!(ReviewRequestFilter::Direct.matches(&n));
        assert!(ReviewRequestFilter::Team.matches(&n));
        assert_eq!(
            ReviewRequestFilter::classify(&n),
            ReviewRequestFilter::Direct
        );
    }

    #[test]
    fn bot_filter_and_detailed_bypass_semantics() {
        let bot_n = sample_notification("org", "repo", "Bump deps", "dependabot[bot]", true);
        let filters = PortableFilters {
            user_types: vec![UserTypeFilter::User],
            ..PortableFilters::default()
        };
        assert!(!matches_detailed_filters(&bot_n, &filters, true));
        // When detailed_notifications is false, detailed filters are bypassed
        assert!(matches_detailed_filters(&bot_n, &filters, false));

        // Both `author:dependabot` and `author:dependabot[bot]` match bot authors seamlessly
        assert!(
            SearchToken::parse("author:dependabot")
                .expect("valid")
                .matches(&bot_n)
        );
        assert!(
            SearchToken::parse("author:dependabot[bot]")
                .expect("valid")
                .matches(&bot_n)
        );
    }

    #[test]
    fn multi_source_semantic_filters_quoted_containers_hide_bots_and_categories() {
        // 1. Quoted multi-word container & source/urgency qualifiers
        let mut feed_n = sample_notification(
            "github.com",
            "Release notes from forgecue",
            "v0.3.1",
            "github-actions[bot]",
            true,
        );
        feed_n.forge = ForgeKind::Feed;
        feed_n.reason = NotificationReason::Broadcast;
        feed_n.subject.subject_type = SubjectType::Release;
        feed_n.subject.urgency = Some(Urgency::Low);
        feed_n.subject.excerpt = Some("Rust core multi-source release notes".to_string());
        feed_n.subject.enriched = true;
        feed_n.repository.full_name = "Release notes from forgecue".to_string();
        feed_n.repository.name = "Release notes from forgecue".to_string();

        let repo_tok =
            SearchToken::parse(r#"repo:"Release notes from forgecue""#).expect("quoted repo");
        assert!(repo_tok.matches(&feed_n));
        assert_eq!(
            repo_tok.canonical(),
            r#"repo:"Release notes from forgecue""#
        );
        assert!(
            SearchToken::parse("source:feed")
                .expect("source")
                .matches(&feed_n)
        );
        assert!(
            SearchToken::parse("urgency:low")
                .expect("urgency")
                .matches(&feed_n)
        );
        assert!(matches_free_text(&feed_n, "multi-source"));
        assert!(InboxCategory::Feeds.matches(&feed_n));
        assert!(!InboxCategory::Alerts.matches(&feed_n));

        // 2. System alert (Sentry, author=None) survives `hide_bots = true` while bot Feed item is hidden!
        let mut sentry_n = sample_notification("acme", "api", "Crash in checkout", "ops", false);
        sentry_n.forge = ForgeKind::Sentry;
        sentry_n.reason = NotificationReason::Alert;
        sentry_n.subject.subject_type = SubjectType::Alert;
        sentry_n.subject.author = None;
        sentry_n.subject.user = None;
        sentry_n.subject.urgency = Some(Urgency::Urgent);
        sentry_n.subject.enriched = true;

        let hide_bots_filters = PortableFilters {
            hide_bots: true,
            ..PortableFilters::default()
        };
        assert!(!matches_base_filters(&feed_n, &hide_bots_filters));
        assert!(matches_base_filters(&sentry_n, &hide_bots_filters));
        assert!(InboxCategory::Alerts.matches(&sentry_n));
        assert!(
            SearchToken::parse("source:observability")
                .expect("cat")
                .matches(&sentry_n)
        );
        assert!(
            SearchToken::parse("urgency:urgent")
                .expect("u")
                .matches(&sentry_n)
        );

        // 3. Natively enriched sources honor detailed filters even when `detailed_notifications == false`
        let closed_filter = PortableFilters {
            states: vec![StateFilter::Closed],
            ..PortableFilters::default()
        };
        assert!(!matches_detailed_filters(&sentry_n, &closed_filter, false));

        // 4. `effective_actor` fallback ensures sources with only `subject.user` match `UserTypeFilter::User`
        let mut linear_n = sample_notification("ENG", "Engineering", "Fix login", "alice", false);
        linear_n.forge = ForgeKind::Linear;
        linear_n.reason = NotificationReason::Assign;
        linear_n.subject.subject_type = SubjectType::Task;
        linear_n.subject.user = linear_n.subject.author.take();
        assert_eq!(UserTypeFilter::classify(&linear_n), UserTypeFilter::User);
        assert!(
            SearchToken::parse("author:alice")
                .expect("author")
                .matches(&linear_n)
        );
        assert!(InboxCategory::Tasks.matches(&linear_n));

        // 5. Facet counts populate authoritative categories, forges, source_categories, urgencies
        let facets = compute_facet_counts(&[feed_n, sentry_n, linear_n]);
        assert_eq!(facets.categories.get(&InboxCategory::Alerts), Some(&1));
        assert_eq!(facets.categories.get(&InboxCategory::Tasks), Some(&1));
        assert_eq!(facets.categories.get(&InboxCategory::Feeds), Some(&1));
        assert_eq!(facets.forges.get(&ForgeKind::Linear), Some(&1));
        assert_eq!(facets.urgencies.get(&Urgency::Urgent), Some(&1));
    }

    #[test]
    fn free_text_search_supports_quoted_multiword_tokens_and_non_github_identifiers() {
        let mut feed = sample_notification(
            "blog",
            "Release notes from forgecue",
            "ForgeCue 0.4.0 shipped",
            "maintainers",
            false,
        );
        feed.forge = ForgeKind::Feed;
        feed.repository.full_name = "Release notes from forgecue".to_string();

        assert!(matches_free_text(
            &feed,
            r#"repo:"Release notes from forgecue" "0.4.0 shipped""#
        ));
        assert!(!matches_free_text(
            &feed,
            r#"-repo:"Release notes from forgecue""#
        ));
        assert!(matches_free_text(&feed, r#"-repo:"Other feed""#));

        let mut gl_mr = sample_notification("org", "repo", "Update transport", "alice", false);
        gl_mr.forge = ForgeKind::GitLab;
        gl_mr.subject.subject_type = SubjectType::PullRequest;
        gl_mr.subject.number = Some(42);
        assert!(matches_free_text(&gl_mr, "!42"));

        let mut gerrit_cl = sample_notification("org", "repo", "Refactor sync", "bob", false);
        gerrit_cl.forge = ForgeKind::Gerrit;
        gerrit_cl.subject.subject_type = SubjectType::ChangeList;
        gerrit_cl.subject.number = Some(1756);
        assert!(matches_free_text(&gerrit_cl, r#""CL 1756""#));
    }

    #[test]
    fn custom_provider_urgency_search_uses_registered_provider_category() {
        let custom_kind = ForgeKind::custom("custom-rss").expect("custom kind");
        let desc = crate::forge::ProviderDescriptor::custom(
            custom_kind.clone(),
            "Custom RSS",
            SourceCategory::Feed,
        );
        let mut providers = HashMap::new();
        providers.insert(custom_kind.clone(), desc);

        let mut n = sample_notification("news", "digest", "Weekly roundup", "editor", false);
        n.forge = custom_kind;
        n.reason = NotificationReason::Subscribed;
        n.subject.subject_type = SubjectType::Other;
        n.subject.urgency = None;

        // Without provider metadata, unknown custom kind defaults to GitForge -> Normal.
        assert_eq!(n.effective_urgency(), Urgency::Normal);
        assert_eq!(
            n.effective_urgency_with_providers(Some(&providers)),
            Urgency::Low
        );

        let low_tok = SearchToken::parse("urgency:low").expect("urgency:low");
        let normal_tok = SearchToken::parse("urgency:normal").expect("urgency:normal");
        assert!(low_tok.matches_with_providers(&n, Some(&providers)));
        assert!(!normal_tok.matches_with_providers(&n, Some(&providers)));

        let filters = FilterSet {
            search_query: Some("urgency:low".to_string()),
            urgencies: vec![Urgency::Low],
            ..FilterSet::default()
        };
        let matched = filter_notifications_with_providers(
            std::slice::from_ref(&n),
            &filters,
            true,
            false,
            Some(&providers),
        );
        assert_eq!(matched.len(), 1);

        let facets = compute_facet_counts_with_providers(&[n], Some(&providers));
        assert_eq!(facets.urgencies.get(&Urgency::Low), Some(&1));
        assert_eq!(facets.urgencies.get(&Urgency::Normal), None);
    }

    proptest! {
        #[test]
        fn filter_result_is_always_subset_and_idempotent(
            include_title in "[a-z]{1,4}",
            exclude_title in "[a-z]{1,4}",
            titles in prop::collection::vec("[a-z ]{1,16}", 0..25),
        ) {
            let items: Vec<Notification> = titles
                .iter()
                .enumerate()
                .map(|(i, t)| {
                    let mut n = sample_notification("org", "repo", t, "alice", i % 2 == 0);
                    n.id = i.to_string();
                    n
                })
                .collect();

            let filters = FilterSet {
                portable: PortableFilters {
                    include_search_tokens: vec![SearchToken::parse(&format!("title:{include_title}")).expect("valid")],
                    exclude_search_tokens: vec![SearchToken::parse(&format!("title:{exclude_title}")).expect("valid")],
                    ..PortableFilters::default()
                },
                ..FilterSet::default()
            };

            let once = filter_notifications(&items, &filters, true, true);
            let twice = filter_notifications(&once, &filters, true, true);
            prop_assert!(once.len() <= items.len());
            prop_assert_eq!(once, twice);
        }
    }
}
