//! Complete notification filtering, search token parsing, and facet classification.
//!
//! Matches Gitify v8.4.0 filtering semantics exactly:
//! - Between distinct categories: logical AND.
//! - Within checkbox categories: logical OR (empty = unrestricted).
//! - Search qualifiers (`org:`, `repo:`, `title:`, `author:`, `commenter:`):
//!   per-qualifier `(include empty OR any include matches) AND (exclude empty OR no exclude matches)`,
//!   ANDed across distinct qualifiers.
//! - Base filters (`org:`, `repo:`, `title:`, `subject_types`, `reasons`) execute pre-enrichment;
//!   detailed filters (`author:`, `commenter:`, `user_types`, `states`, `issue_statuses`,
//!   `review_request_types`) execute post-enrichment and are bypassed when `detailed_notifications`
//!   is disabled.

use std::collections::HashMap;
use std::fmt;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::account::AccountId;
use crate::notification::{
    IssueStatusKind, Notification, NotificationReason, ReviewRequestType, SubjectState,
    SubjectType, UserType,
};

/// Search qualifier prefix supported by Gitify and ForgeCue.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum SearchQualifier {
    Author,
    Commenter,
    Org,
    Repo,
    Title,
}

impl SearchQualifier {
    pub const BASE: [Self; 3] = [Self::Org, Self::Repo, Self::Title];
    pub const DETAILED: [Self; 2] = [Self::Author, Self::Commenter];
    pub const ALL: [Self; 5] = [
        Self::Org,
        Self::Repo,
        Self::Title,
        Self::Author,
        Self::Commenter,
    ];

    pub const fn prefix(self) -> &'static str {
        match self {
            Self::Author => "author:",
            Self::Commenter => "commenter:",
            Self::Org => "org:",
            Self::Repo => "repo:",
            Self::Title => "title:",
        }
    }

    pub const fn requires_detailed(self) -> bool {
        matches!(self, Self::Author | Self::Commenter)
    }
}

/// Validated search token (e.g., `org:gitify-app`, `title:panic`).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(try_from = "String", into = "String")]
pub struct SearchToken {
    qualifier: SearchQualifier,
    value: String,
}

impl SearchToken {
    /// Parse and normalize raw user input matching Gitify's rules.
    ///
    /// - Trims surrounding whitespace.
    /// - Case-insensitive qualifier prefix.
    /// - Rejects control chars or empty values.
    /// - For `title:`, normalizes to first whitespace-delimited token (exact Gitify behavior).
    pub fn parse(raw: &str) -> Result<Self, String> {
        let trimmed = raw.trim();
        let lower = trimmed.to_ascii_lowercase();
        let mut matched = None;
        for q in SearchQualifier::ALL {
            if lower.starts_with(q.prefix()) {
                matched = Some((q, &trimmed[q.prefix().len()..]));
                break;
            }
        }
        let (qualifier, rest) =
            matched.ok_or_else(|| format!("unsupported search token qualifier in '{trimmed}'"))?;
        let val_trimmed = rest.trim();
        let normalized = match qualifier {
            SearchQualifier::Title => val_trimmed.split_whitespace().next().unwrap_or(""),
            _ => val_trimmed,
        };
        if normalized.is_empty() {
            return Err(format!(
                "search token '{}' has empty value",
                qualifier.prefix()
            ));
        }
        if normalized
            .chars()
            .any(|c| c.is_whitespace() || c.is_control())
        {
            return Err(format!(
                "search token '{}' contains invalid whitespace or control characters",
                qualifier.prefix()
            ));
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
        format!("{}{}", self.qualifier.prefix(), self.value)
    }

    /// Evaluate whether a notification matches this token.
    pub fn matches(&self, n: &Notification) -> bool {
        let needle = self.value.to_ascii_lowercase();
        match self.qualifier {
            SearchQualifier::Org => n.repository.owner.login.to_ascii_lowercase() == needle,
            SearchQualifier::Repo => n.repository.full_name.to_ascii_lowercase() == needle,
            SearchQualifier::Title => n.subject.title.to_ascii_lowercase().contains(&needle),
            SearchQualifier::Author => n
                .subject
                .author
                .as_ref()
                .is_some_and(|a| login_matches_token(&a.login, a.user_type, &needle)),
            SearchQualifier::Commenter => n
                .subject
                .commenter
                .as_ref()
                .is_some_and(|c| login_matches_token(&c.login, c.user_type, &needle)),
        }
    }
}

fn login_matches_token(login: &str, user_type: UserType, needle_lower: &str) -> bool {
    let login_lower = login.to_ascii_lowercase();
    if login_lower == needle_lower {
        return true;
    }
    if user_type == UserType::Bot {
        let bare_login = login_lower.strip_suffix("[bot]").unwrap_or(&login_lower);
        let bare_needle = needle_lower.strip_suffix("[bot]").unwrap_or(needle_lower);
        return bare_login == bare_needle;
    }
    false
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
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub enum UserTypeFilter {
    User,
    Bot,
    Organization,
    #[serde(rename = "other")]
    Other,
}

impl UserTypeFilter {
    pub fn classify(n: &Notification) -> Self {
        match n.subject.author.as_ref().map(|a| a.user_type) {
            Some(UserType::User | UserType::EnterpriseUserAccount) => Self::User,
            Some(UserType::Bot) => Self::Bot,
            Some(UserType::Organization) => Self::Organization,
            _ => Self::Other,
        }
    }
}

/// Unified subject state filter bucket.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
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
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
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
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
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

/// Portable filter configuration stored in `config.json` (8 filter arrays).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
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
}

impl PortableFilters {
    /// Deduplicate all filter vectors preserving first-seen order.
    pub fn deduplicate(&mut self) {
        dedup_preserve_order(&mut self.include_search_tokens);
        dedup_preserve_order(&mut self.exclude_search_tokens);
        dedup_preserve_order(&mut self.user_types);
        dedup_preserve_order(&mut self.subject_types);
        dedup_preserve_order(&mut self.states);
        dedup_preserve_order(&mut self.issue_statuses);
        dedup_preserve_order(&mut self.reasons);
        dedup_preserve_order(&mut self.review_request_types);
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
    }
}

/// Full runtime filter specification combining portable filters, device-local account filters,
/// and optional free-text search query.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FilterSet {
    pub portable: PortableFilters,
    /// Optional device-local account filter (empty = all accounts).
    #[serde(default)]
    pub accounts: Vec<AccountId>,
    /// Optional quick free-text search (case-insensitive substring over title, repo, owner, actor).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub search_query: Option<String>,
    /// Filter only unread items if `Some(true)`, or only read if `Some(false)`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unread_only: Option<bool>,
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
    }
}

fn passes_search_for_qualifier(
    n: &Notification,
    qualifier: SearchQualifier,
    includes: &[SearchToken],
    excludes: &[SearchToken],
) -> bool {
    let mut has_inc = false;
    let mut matched_inc = false;
    for tok in includes {
        if tok.qualifier() == qualifier {
            has_inc = true;
            if tok.matches(n) {
                matched_inc = true;
            }
        }
    }
    if has_inc && !matched_inc {
        return false;
    }

    for tok in excludes {
        if tok.qualifier() == qualifier && tok.matches(n) {
            return false;
        }
    }
    true
}

/// Evaluate base (pre-enrichment) filters: `org:`, `repo:`, `title:`, `subject_types`, `reasons`.
pub fn matches_base_filters(n: &Notification, filters: &PortableFilters) -> bool {
    for q in SearchQualifier::BASE {
        if !passes_search_for_qualifier(
            n,
            q,
            &filters.include_search_tokens,
            &filters.exclude_search_tokens,
        ) {
            return false;
        }
    }

    if !filters.subject_types.is_empty() && !filters.subject_types.contains(&n.subject.subject_type)
    {
        return false;
    }

    if !filters.reasons.is_empty() && !filters.reasons.contains(&n.reason) {
        return false;
    }

    true
}

/// Evaluate detailed (post-enrichment) filters. Bypassed when `detailed_enabled == false`.
pub fn matches_detailed_filters(
    n: &Notification,
    filters: &PortableFilters,
    detailed_enabled: bool,
) -> bool {
    if !detailed_enabled {
        return true;
    }

    for q in SearchQualifier::DETAILED {
        if !passes_search_for_qualifier(
            n,
            q,
            &filters.include_search_tokens,
            &filters.exclude_search_tokens,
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

/// Evaluate quick free-text search query (supports space-separated terms ANDed together).
pub fn matches_free_text(n: &Notification, query: &str) -> bool {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return true;
    }

    let title_lower = n.subject.title.to_ascii_lowercase();
    let repo_lower = n.repository.full_name.to_ascii_lowercase();
    let author_lower = n
        .subject
        .author
        .as_ref()
        .map(|u| u.login.to_ascii_lowercase());
    let user_lower = n
        .subject
        .user
        .as_ref()
        .map(|u| u.login.to_ascii_lowercase());
    let number_str = n.subject.number.map(|num| format!("#{num}"));

    trimmed.split_whitespace().all(|term| {
        if let Ok(token) = SearchToken::parse(term) {
            return token.matches(n);
        }
        let needle = term.to_ascii_lowercase();
        title_lower.contains(&needle)
            || repo_lower.contains(&needle)
            || author_lower.as_deref().is_some_and(|a| a.contains(&needle))
            || user_lower.as_deref().is_some_and(|u| u.contains(&needle))
            || number_str.as_deref().is_some_and(|s| s.contains(&needle))
            || n.subject
                .labels
                .iter()
                .any(|l| l.name.to_ascii_lowercase().contains(&needle))
    })
}

/// Evaluate all filters (account + base + detailed + unread + free-text search).
pub fn matches_filter_set(
    n: &Notification,
    filters: &FilterSet,
    detailed_enabled: bool,
    apply_account_filter: bool,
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

    if !matches_base_filters(n, &filters.portable) {
        return false;
    }

    if !matches_detailed_filters(n, &filters.portable, detailed_enabled) {
        return false;
    }

    if let Some(q) = &filters.search_query
        && !matches_free_text(n, q)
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
    notifications
        .iter()
        .filter(|n| matches_filter_set(n, filters, detailed_enabled, apply_account_filter))
        .cloned()
        .collect()
}

/// Mutually exclusive facet counts computed across unfiltered notifications for UI badges.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FilterFacetCounts {
    pub subject_types: HashMap<SubjectType, usize>,
    pub reasons: HashMap<NotificationReason, usize>,
    pub user_types: HashMap<UserTypeFilter, usize>,
    pub states: HashMap<StateFilter, usize>,
    pub issue_statuses: HashMap<IssueStatusFilter, usize>,
    pub review_request_types: HashMap<ReviewRequestFilter, usize>,
    pub accounts: HashMap<AccountId, usize>,
}

/// Compute facet counts over a collection of notifications.
pub fn compute_facet_counts(notifications: &[Notification]) -> FilterFacetCounts {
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
    }
    counts
}

fn dedup_preserve_order<T: Eq + std::hash::Hash + Clone>(items: &mut Vec<T>) {
    let mut seen = std::collections::HashSet::with_capacity(items.len());
    items.retain(|item| seen.insert(item.clone()));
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
