//! Portable/runtime filter sets, free-text query parsing, and notification filter evaluation.

use std::collections::{HashMap, HashSet};

#[cfg(feature = "schema")]
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::facets::{
    InboxCategory, IssueStatusFilter, ReviewRequestFilter, StateFilter, UserTypeFilter,
};
use super::tokens::{SearchQualifier, SearchToken, contains_ascii_case_insensitive};
use super::{effective_display_name, effective_source_category};
use crate::account::AccountId;
use crate::forge::{ForgeKind, ProviderDescriptor, SourceCategory};
use crate::notification::{Notification, NotificationReason, SubjectType, Urgency};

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
    providers: Option<&HashMap<ForgeKind, ProviderDescriptor, S>>,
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
    providers: Option<&HashMap<ForgeKind, ProviderDescriptor, S>>,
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
        providers: Option<&HashMap<ForgeKind, ProviderDescriptor, S>>,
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
                    || providers
                        .map_or_else(
                            || n.subject.identifier(&n.forge),
                            |p| n.subject.identifier_with_providers(&n.forge, p),
                        )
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
    providers: Option<&HashMap<ForgeKind, ProviderDescriptor, S>>,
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
    providers: Option<&HashMap<ForgeKind, ProviderDescriptor, S>>,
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

fn dedup_preserve_order<T: Eq + std::hash::Hash + Clone>(items: &mut Vec<T>) {
    let mut seen = HashSet::with_capacity(items.len());
    items.retain(|item| seen.insert(item.clone()));
}

fn dedup_search_tokens_preserve_order(items: &mut Vec<SearchToken>) {
    let mut seen = HashSet::with_capacity(items.len());
    items.retain(|item| seen.insert((item.qualifier(), item.value().to_ascii_lowercase())));
}
