//! Grouping, sorting, deduplication, order stabilization, diffing, and status derivation.

use std::collections::{HashMap, HashSet};
use std::str::FromStr;

use chrono::{DateTime, Utc};
#[cfg(feature = "schema")]
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::account::AccountId;
use crate::error::{ErrorInfo, ErrorKind};
use crate::events::InboxStatus;
use crate::filter::FilterSet;
use crate::forge::{ForgeKind, ReadStateOwnership, SourceCategory};
use crate::notification::{AccountNotifications, ContainerKind, Notification, Urgency};

/// Inbox grouping mode supporting both Gitify modes and heterogeneous multi-source aggregation.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum GroupBy {
    /// Group by parent container (repository, project, team, forum, app, topic, or feed).
    #[default]
    #[serde(alias = "CONTAINER")]
    Repository,
    /// Chronological stream grouped by date (or flat newest-first).
    Date,
    /// Group by enrolled source account.
    Account,
    /// Group by functional domain (`Git Forges`, `Code Review`, `Issue Trackers`, `Observability`, etc.).
    SourceCategory,
    /// Group by normalized urgency tier (`Urgent`, `High`, `Normal`, `Low`).
    Urgency,
}

impl GroupBy {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Repository => "REPOSITORY",
            Self::Date => "DATE",
            Self::Account => "ACCOUNT",
            Self::SourceCategory => "SOURCE_CATEGORY",
            Self::Urgency => "URGENCY",
        }
    }
}

impl FromStr for GroupBy {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_lowercase().replace('-', "_").as_str() {
            "repository" | "repo" | "container" => Ok(Self::Repository),
            "date" | "time" | "chronological" => Ok(Self::Date),
            "account" | "source" => Ok(Self::Account),
            "source_category" | "category" | "domain" => Ok(Self::SourceCategory),
            "urgency" | "priority" | "severity" => Ok(Self::Urgency),
            other => Err(format!("unknown group_by mode '{other}'")),
        }
    }
}

/// Deterministic notification sort mode.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum SortOrder {
    /// Preserve stabilized order (or API response order).
    #[default]
    Stabilized,
    /// Most recently updated first (`updated_at` DESC, tie-broken by `account_id`, `id` ASC).
    UpdatedDesc,
    /// Oldest updated first (`updated_at` ASC, tie-broken by `account_id`, `id` ASC).
    UpdatedAsc,
    /// Grouped alphabetically by `repository.full_name`, then `updated_at` DESC.
    #[serde(alias = "repository")]
    RepositoryAlpha,
    /// Highest urgency first (`Urgent > High > Normal > Low`), then most recently updated DESC.
    #[serde(alias = "urgency_desc")]
    UrgencyThenUpdated,
}

impl SortOrder {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Stabilized => "stabilized",
            Self::UpdatedDesc => "updated_desc",
            Self::UpdatedAsc => "updated_asc",
            Self::RepositoryAlpha => "repository_alpha",
            Self::UrgencyThenUpdated => "urgency_then_updated",
        }
    }
}

impl FromStr for SortOrder {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_lowercase().replace('-', "_").as_str() {
            "stabilized" => Ok(Self::Stabilized),
            "updated_desc" | "newest" => Ok(Self::UpdatedDesc),
            "updated_asc" | "oldest" => Ok(Self::UpdatedAsc),
            "repository" | "repository_alpha" | "container" => Ok(Self::RepositoryAlpha),
            "urgency" | "urgency_desc" | "urgency_then_updated" | "priority" => {
                Ok(Self::UrgencyThenUpdated)
            }
            other => Err(format!("unknown sort_order '{other}'")),
        }
    }
}

/// Query specification passed to `engine.notifications().query(...)` and `query_groups(...)`.
///
/// `Default` sets `apply_account_filter = true` to match Serde's default and respect
/// `filters.accounts` out of the box.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NotificationQuery {
    #[serde(default)]
    pub filters: FilterSet,
    #[serde(default)]
    pub group_by: GroupBy,
    #[serde(default)]
    pub sort_order: SortOrder,
    /// Apply `filters.accounts` (true for inbox views; false for global tray counts).
    #[serde(default = "default_true")]
    pub apply_account_filter: bool,
    /// Optionally collapse cross-source duplicates sharing the same canonical external URL
    /// (retaining the richest/server-backed source).
    #[serde(default)]
    pub deduplicate_by_url: bool,
    /// Optional pagination limit for large datasets.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<usize>,
    #[serde(default)]
    pub offset: usize,
}

impl Default for NotificationQuery {
    fn default() -> Self {
        Self {
            filters: FilterSet::default(),
            group_by: GroupBy::default(),
            sort_order: SortOrder::default(),
            apply_account_filter: true,
            deduplicate_by_url: false,
            limit: None,
            offset: 0,
        }
    }
}

impl NotificationQuery {
    /// Construct a default query (`apply_account_filter = true`).
    pub fn new() -> Self {
        Self::default()
    }

    /// Filter by free-text search query.
    pub fn with_search(mut self, query: impl Into<String>) -> Self {
        self.filters.search_query = Some(query.into());
        self
    }

    /// Restrict results to a single enrolled account.
    pub fn with_account(mut self, account_id: AccountId) -> Self {
        self.filters.accounts.push(account_id);
        self.apply_account_filter = true;
        self
    }

    /// Restrict results to the specified enrolled accounts.
    pub fn with_accounts(mut self, account_ids: impl IntoIterator<Item = AccountId>) -> Self {
        self.filters.accounts.extend(account_ids);
        self.apply_account_filter = true;
        self
    }

    /// Filter to a semantic [`crate::InboxCategory`].
    pub const fn with_category(mut self, category: crate::filter::InboxCategory) -> Self {
        self.filters.category = Some(category);
        self
    }

    /// Filter to notifications from a specific provider.
    pub fn with_forge(mut self, forge: ForgeKind) -> Self {
        self.filters.forges.push(forge);
        self
    }

    /// Filter to notifications from a specific [`SourceCategory`].
    pub fn with_source_category(mut self, category: SourceCategory) -> Self {
        self.filters.source_categories.push(category);
        self
    }

    /// Filter to notifications matching a specific [`Urgency`] tier.
    pub fn with_urgency(mut self, urgency: Urgency) -> Self {
        self.filters.urgencies.push(urgency);
        self
    }

    /// Filter to a specific repository / container (`owner/repo`).
    pub fn with_repository(mut self, repository: impl Into<String>) -> Self {
        self.filters.repository = Some(repository.into());
        self
    }

    /// Apply portable configuration filters.
    pub fn with_portable_filters(mut self, portable: crate::filter::PortableFilters) -> Self {
        self.filters.portable = portable;
        self
    }

    /// Restrict results to unread notifications only.
    pub const fn unread_only(mut self) -> Self {
        self.filters.unread_only = Some(true);
        self
    }

    /// Choose grouping dimension for [`group_notifications`] / `query_groups`.
    pub const fn with_group_by(mut self, group_by: GroupBy) -> Self {
        self.group_by = group_by;
        self
    }

    /// Choose deterministic sort order.
    pub const fn with_sort(mut self, sort_order: SortOrder) -> Self {
        self.sort_order = sort_order;
        self
    }

    /// Control whether `filters.accounts` is applied.
    pub const fn with_apply_account_filter(mut self, apply: bool) -> Self {
        self.apply_account_filter = apply;
        self
    }

    /// Enable cross-source deduplication by canonical external URL.
    pub const fn deduplicate_by_url(mut self) -> Self {
        self.deduplicate_by_url = true;
        self
    }

    /// Set optional result limit.
    pub const fn with_limit(mut self, limit: usize) -> Self {
        self.limit = Some(limit);
        self
    }

    /// Set pagination offset.
    pub const fn with_offset(mut self, offset: usize) -> Self {
        self.offset = offset;
        self
    }
}

const fn default_true() -> bool {
    true
}

/// Repository bucket preserving insertion order (backwards-compatible container group).
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RepositoryGroup {
    pub account_id: AccountId,
    pub repository_full_name: String,
    pub repository_html_url: String,
    pub notifications: Vec<Notification>,
}

/// Generalized aggregation group produced by [`group_notifications`] for any [`GroupBy`] mode.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NotificationGroup {
    pub key: String,
    pub group_by: GroupBy,
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subtitle: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub account_id: Option<AccountId>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub forge: Option<ForgeKind>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_category: Option<SourceCategory>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub container_kind: Option<ContainerKind>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub html_url: Option<String>,
    pub unread_count: usize,
    pub latest_updated_at: DateTime<Utc>,
    pub notifications: Vec<Notification>,
}

/// Account-scoped container summary for sidebar navigation (prevents cross-account name collisions).
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContainerSummary {
    pub account_id: AccountId,
    pub forge: ForgeKind,
    pub container_kind: ContainerKind,
    pub full_name: String,
    pub display_name: String,
    pub html_url: String,
    pub total_count: usize,
    pub unread_count: usize,
}

/// Deduplicate notifications by `(account_id, id)`.
///
/// When duplicates exist, keeps the entry with the newer `updated_at` (or later occurrence on tie),
/// preserving deterministic output order.
pub fn deduplicate_notifications(items: Vec<Notification>) -> Vec<Notification> {
    let mut index_by_key: HashMap<(AccountId, String), usize> = HashMap::with_capacity(items.len());
    let mut result: Vec<Notification> = Vec::with_capacity(items.len());

    for item in items {
        let key = (item.account_id.clone(), item.id.clone());
        if let Some(&idx) = index_by_key.get(&key) {
            if item.updated_at >= result[idx].updated_at {
                result[idx] = item;
            }
        } else {
            let idx = result.len();
            index_by_key.insert(key, idx);
            result.push(item);
        }
    }

    result
}

/// Collapse cross-source duplicate notifications sharing the same canonical external URL.
///
/// When duplicates exist across different sources (e.g., a GitHub Release notification plus
/// the same repository's Atom feed entry), prefers:
/// 1. Server-owned read state over `LocalWatermark` feeds;
/// 2. Higher `effective_urgency()`;
/// 3. Newer `updated_at`;
/// 4. Unread over read.
pub fn deduplicate_by_canonical_url(items: Vec<Notification>) -> Vec<Notification> {
    deduplicate_by_canonical_url_with_providers::<std::collections::hash_map::RandomState>(
        items, None,
    )
}

/// Collapse cross-source duplicate notifications sharing the same canonical external URL,
/// honoring custom [`crate::ProviderDescriptor`] read-state ownership metadata.
pub fn deduplicate_by_canonical_url_with_providers<S: std::hash::BuildHasher>(
    items: Vec<Notification>,
    providers: Option<&HashMap<ForgeKind, crate::forge::ProviderDescriptor, S>>,
) -> Vec<Notification> {
    let mut index_by_url: HashMap<String, usize> = HashMap::with_capacity(items.len());
    let mut result: Vec<Notification> = Vec::with_capacity(items.len());

    for item in items {
        let Some(url_key) = item.canonical_url_key() else {
            result.push(item);
            continue;
        };
        if let Some(&idx) = index_by_url.get(&url_key) {
            if notification_richness_rank(&item, providers)
                > notification_richness_rank(&result[idx], providers)
            {
                result[idx] = item;
            }
        } else {
            let idx = result.len();
            index_by_url.insert(url_key, idx);
            result.push(item);
        }
    }

    result
}

fn notification_richness_rank<S: std::hash::BuildHasher>(
    n: &Notification,
    providers: Option<&HashMap<ForgeKind, crate::forge::ProviderDescriptor, S>>,
) -> (u8, Urgency, DateTime<Utc>, u8) {
    let ownership = providers.and_then(|map| map.get(&n.forge)).map_or_else(
        || n.forge.read_state_ownership(),
        |d| d.read_state_ownership,
    );
    let ownership_score = u8::from(ownership == ReadStateOwnership::Server);
    let unread_score = u8::from(n.unread);
    (
        ownership_score,
        n.effective_urgency_with_providers(providers),
        n.updated_at,
        unread_score,
    )
}

/// Group notifications by `repository.full_name` preserving first-seen repository order.
pub fn group_by_repository(notifications: &[Notification]) -> Vec<RepositoryGroup> {
    group_by_repository_with_providers::<std::collections::hash_map::RandomState>(
        notifications,
        None,
    )
}

/// Like [`group_by_repository`], honoring registered custom [`ProviderDescriptor`](crate::ProviderDescriptor) display names.
pub fn group_by_repository_with_providers<S: std::hash::BuildHasher>(
    notifications: &[Notification],
    providers: Option<&HashMap<ForgeKind, crate::forge::ProviderDescriptor, S>>,
) -> Vec<RepositoryGroup> {
    into_repository_groups_with_providers(notifications.to_vec(), providers)
}

/// Consuming variant of [`group_by_repository_with_providers`] that moves each
/// [`Notification`] into its [`RepositoryGroup`] without cloning notifications a second time.
pub fn into_repository_groups_with_providers<S: std::hash::BuildHasher>(
    notifications: Vec<Notification>,
    providers: Option<&HashMap<ForgeKind, crate::forge::ProviderDescriptor, S>>,
) -> Vec<RepositoryGroup> {
    let mut groups: Vec<RepositoryGroup> = Vec::new();
    let mut group_idx: HashMap<(AccountId, String), usize> = HashMap::new();

    for n in notifications {
        let repo_name = if n.repository.full_name.is_empty() {
            providers.and_then(|map| map.get(&n.forge)).map_or_else(
                || n.forge.display_name().to_string(),
                |d| d.display_name.clone(),
            )
        } else {
            n.repository.full_name.clone()
        };
        let key = (n.account_id.clone(), repo_name.clone());
        if let Some(&idx) = group_idx.get(&key) {
            groups[idx].notifications.push(n);
        } else {
            let idx = groups.len();
            let account_id = n.account_id.clone();
            let html_url = n.repository.html_url.to_string();
            group_idx.insert(key, idx);
            groups.push(RepositoryGroup {
                account_id,
                repository_full_name: repo_name,
                repository_html_url: html_url,
                notifications: vec![n],
            });
        }
    }

    groups
}

/// Group notifications according to any [`GroupBy`] mode, returning rich [`NotificationGroup`]s
/// with authoritative unread counts, latest timestamp, and semantic container metadata.
pub fn group_notifications(
    notifications: &[Notification],
    group_by: GroupBy,
) -> Vec<NotificationGroup> {
    group_notifications_with_providers::<std::collections::hash_map::RandomState>(
        notifications,
        group_by,
        None,
    )
}

/// Group notifications according to any [`GroupBy`] mode using registered provider descriptors so
/// custom [`ForgeKind::Custom`] sources use their true [`SourceCategory`] and display name.
pub fn group_notifications_with_providers<S: std::hash::BuildHasher>(
    notifications: &[Notification],
    group_by: GroupBy,
    providers: Option<&HashMap<ForgeKind, crate::forge::ProviderDescriptor, S>>,
) -> Vec<NotificationGroup> {
    into_groups_with_providers(notifications.to_vec(), group_by, providers)
}

/// Consuming variant of [`group_notifications_with_providers`] that moves each
/// [`Notification`] into its [`NotificationGroup`] without cloning notifications a second time.
pub fn into_groups_with_providers<S: std::hash::BuildHasher>(
    notifications: Vec<Notification>,
    group_by: GroupBy,
    providers: Option<&HashMap<ForgeKind, crate::forge::ProviderDescriptor, S>>,
) -> Vec<NotificationGroup> {
    let mut groups: Vec<NotificationGroup> = Vec::new();
    let mut idx_by_key: HashMap<String, usize> = HashMap::new();

    for n in notifications {
        let desc = providers.and_then(|map| map.get(&n.forge));
        let display_name = desc.map_or_else(|| n.forge.display_name(), |d| d.display_name.as_str());
        let src_category = desc.map_or_else(|| n.forge.category(), |d| d.category);

        let (key, title, subtitle, acct, forge, src_cat, container_kind, html_url) = match group_by
        {
            GroupBy::Repository => {
                let repo_name = if n.repository.full_name.is_empty() {
                    display_name.to_string()
                } else {
                    n.repository.full_name.clone()
                };
                (
                    format!("{}:{}", n.account_id.as_str(), repo_name),
                    repo_name,
                    Some(display_name.to_string()),
                    Some(n.account_id.clone()),
                    Some(n.forge.clone()),
                    Some(src_category),
                    Some(n.repository.kind),
                    Some(n.repository.html_url.to_string()),
                )
            }
            GroupBy::Date => {
                let day = n.updated_at.format("%Y-%m-%d").to_string();
                (
                    format!("date:{day}"),
                    day,
                    None,
                    None,
                    None,
                    None,
                    None,
                    None,
                )
            }
            GroupBy::Account => (
                format!("account:{}", n.account_id.as_str()),
                n.account_id.as_str().to_string(),
                Some(display_name.to_string()),
                Some(n.account_id.clone()),
                Some(n.forge.clone()),
                Some(src_category),
                None,
                None,
            ),
            GroupBy::SourceCategory => {
                let cat = src_category;
                (
                    format!("category:{}", cat.as_str()),
                    cat.display_name().to_string(),
                    None,
                    None,
                    None,
                    Some(cat),
                    None,
                    None,
                )
            }
            GroupBy::Urgency => {
                let u = n.effective_urgency_with_providers(providers);
                let label = match u {
                    Urgency::Urgent => "Urgent",
                    Urgency::High => "High",
                    Urgency::Normal => "Normal",
                    Urgency::Low => "Low",
                };
                (
                    format!("urgency:{}", u.as_str()),
                    label.to_string(),
                    None,
                    None,
                    None,
                    None,
                    None,
                    None,
                )
            }
        };

        if let Some(&idx) = idx_by_key.get(&key) {
            let g = &mut groups[idx];
            if n.unread {
                g.unread_count += 1;
            }
            if n.updated_at > g.latest_updated_at {
                g.latest_updated_at = n.updated_at;
            }
            g.notifications.push(n);
        } else {
            let idx = groups.len();
            let unread_count = usize::from(n.unread);
            let latest_updated_at = n.updated_at;
            idx_by_key.insert(key.clone(), idx);
            groups.push(NotificationGroup {
                key,
                group_by,
                title,
                subtitle,
                account_id: acct,
                forge,
                source_category: src_cat,
                container_kind,
                html_url,
                unread_count,
                latest_updated_at,
                notifications: vec![n],
            });
        }
    }

    if group_by == GroupBy::Urgency {
        groups.sort_by(|a, b| {
            let rank = |k: &str| match k {
                "urgency:urgent" => 0u8,
                "urgency:high" => 1,
                "urgency:normal" => 2,
                _ => 3,
            };
            rank(&a.key).cmp(&rank(&b.key))
        });
    } else if group_by == GroupBy::Date {
        groups.sort_by(|a, b| b.title.cmp(&a.title));
    }

    groups
}

/// Compute account-scoped container summaries for sidebar navigation without cross-account collisions.
pub fn compute_container_summaries(notifications: &[Notification]) -> Vec<ContainerSummary> {
    compute_container_summaries_iter(notifications)
}

/// Iterator-based variant of [`compute_container_summaries`] avoiding intermediate
/// [`Notification`] cloning when filtering across account buckets.
pub fn compute_container_summaries_iter<'a>(
    notifications: impl IntoIterator<Item = &'a Notification>,
) -> Vec<ContainerSummary> {
    let mut summaries: Vec<ContainerSummary> = Vec::new();
    let mut idx_by_key: HashMap<(&'a str, &'a str), usize> = HashMap::new();

    for n in notifications {
        if n.repository.full_name.is_empty() {
            continue;
        }
        let key = (n.account_id.as_str(), n.repository.full_name.as_str());
        if let Some(&idx) = idx_by_key.get(&key) {
            summaries[idx].total_count += 1;
            if n.unread {
                summaries[idx].unread_count += 1;
            }
        } else {
            let idx = summaries.len();
            idx_by_key.insert(key, idx);
            summaries.push(ContainerSummary {
                account_id: n.account_id.clone(),
                forge: n.forge.clone(),
                container_kind: n.repository.kind,
                full_name: n.repository.full_name.clone(),
                display_name: n.repository.full_name.clone(),
                html_url: n.repository.html_url.to_string(),
                total_count: 1,
                unread_count: usize::from(n.unread),
            });
        }
    }

    summaries
}

/// Sort notifications deterministically according to `SortOrder`.
pub fn sort_notifications(notifications: &mut [Notification], order: SortOrder) {
    sort_notifications_with_providers::<std::collections::hash_map::RandomState>(
        notifications,
        order,
        None,
    );
}

/// Sort notifications deterministically according to `SortOrder`, honoring registered custom
/// [`ProviderDescriptor`](crate::ProviderDescriptor) urgency metadata.
pub fn sort_notifications_with_providers<S: std::hash::BuildHasher>(
    notifications: &mut [Notification],
    order: SortOrder,
    providers: Option<&HashMap<ForgeKind, crate::forge::ProviderDescriptor, S>>,
) {
    match order {
        SortOrder::Stabilized => {
            notifications.sort_by(|a, b| {
                a.order
                    .cmp(&b.order)
                    .then_with(|| b.updated_at.cmp(&a.updated_at))
                    .then_with(|| a.id.cmp(&b.id))
            });
        }
        SortOrder::UpdatedDesc => {
            notifications.sort_by(|a, b| {
                b.updated_at
                    .cmp(&a.updated_at)
                    .then_with(|| a.account_id.cmp(&b.account_id))
                    .then_with(|| a.id.cmp(&b.id))
            });
        }
        SortOrder::UpdatedAsc => {
            notifications.sort_by(|a, b| {
                a.updated_at
                    .cmp(&b.updated_at)
                    .then_with(|| a.account_id.cmp(&b.account_id))
                    .then_with(|| a.id.cmp(&b.id))
            });
        }
        SortOrder::RepositoryAlpha => {
            notifications.sort_by(|a, b| {
                a.repository
                    .full_name
                    .bytes()
                    .map(|byte| byte.to_ascii_lowercase())
                    .cmp(
                        b.repository
                            .full_name
                            .bytes()
                            .map(|byte| byte.to_ascii_lowercase()),
                    )
                    .then_with(|| b.updated_at.cmp(&a.updated_at))
                    .then_with(|| a.id.cmp(&b.id))
            });
        }
        SortOrder::UrgencyThenUpdated => {
            notifications.sort_by(|a, b| {
                b.effective_urgency_with_providers(providers)
                    .cmp(&a.effective_urgency_with_providers(providers))
                    .then_with(|| b.updated_at.cmp(&a.updated_at))
                    .then_with(|| a.account_id.cmp(&b.account_id))
                    .then_with(|| a.id.cmp(&b.id))
            });
        }
    }
}

/// Assign a single monotonic `order` across all account buckets so rollbacks never scramble
/// visible row positions.
///
/// - For `GroupBy::Repository` and `GroupBy::Account`: preserves per-account container clustering.
/// - For cross-account global modes (`GroupBy::Date`, `GroupBy::SourceCategory`, `GroupBy::Urgency`):
///   assigns global `order` across all accounts by recency (or urgency-then-recency) so newer or
///   higher-urgency notifications in later accounts are never buried beneath older items in Account 0.
pub fn stabilize_order(accounts: &mut [AccountNotifications], group_by: GroupBy) {
    stabilize_order_with_providers::<std::collections::hash_map::RandomState>(
        accounts, group_by, None,
    );
}

/// Like [`stabilize_order`], honoring registered custom
/// [`ProviderDescriptor`](crate::ProviderDescriptor) urgency metadata under [`GroupBy::Urgency`].
pub fn stabilize_order_with_providers<S: std::hash::BuildHasher>(
    accounts: &mut [AccountNotifications],
    group_by: GroupBy,
    providers: Option<&HashMap<ForgeKind, crate::forge::ProviderDescriptor, S>>,
) {
    match group_by {
        GroupBy::Date | GroupBy::SourceCategory | GroupBy::Urgency => {
            let mut refs: Vec<(usize, usize, Urgency, DateTime<Utc>, &str)> = Vec::new();
            for (ai, acct) in accounts.iter().enumerate() {
                for (ni, n) in acct.notifications.iter().enumerate() {
                    refs.push((
                        ai,
                        ni,
                        n.effective_urgency_with_providers(providers),
                        n.updated_at,
                        n.id.as_str(),
                    ));
                }
            }
            if group_by == GroupBy::Urgency {
                refs.sort_by(|a, b| {
                    b.2.cmp(&a.2)
                        .then_with(|| b.3.cmp(&a.3))
                        .then_with(|| a.4.cmp(b.4))
                });
            } else {
                refs.sort_by(|a, b| b.3.cmp(&a.3).then_with(|| a.4.cmp(b.4)));
            }
            let assigned: Vec<(usize, usize, u64)> = refs
                .into_iter()
                .enumerate()
                .map(|(ord, (ai, ni, _, _, _))| (ai, ni, ord as u64))
                .collect();
            for (ai, ni, ord) in assigned {
                accounts[ai].notifications[ni].order = ord;
            }
            for acct in accounts {
                acct.notifications.sort_by_key(|n| n.order);
            }
        }
        GroupBy::Repository | GroupBy::Account => {
            let mut cursor: u64 = 0;
            for acct in accounts {
                if group_by == GroupBy::Repository {
                    let len = acct.notifications.len();
                    let mut repo_groups: Vec<Vec<usize>> = Vec::new();
                    let mut group_idx: HashMap<&str, usize> = HashMap::new();
                    let mut empty_repo_indices: Vec<usize> = Vec::new();

                    for (idx, n) in acct.notifications.iter().enumerate() {
                        if n.repository.full_name.is_empty() {
                            empty_repo_indices.push(idx);
                        } else if let Some(&gi) = group_idx.get(n.repository.full_name.as_str()) {
                            repo_groups[gi].push(idx);
                        } else {
                            let gi = repo_groups.len();
                            group_idx.insert(n.repository.full_name.as_str(), gi);
                            repo_groups.push(vec![idx]);
                        }
                    }

                    let mut orders = vec![0u64; len];
                    for group in repo_groups {
                        for idx in group {
                            orders[idx] = cursor;
                            cursor += 1;
                        }
                    }
                    for idx in empty_repo_indices {
                        orders[idx] = cursor;
                        cursor += 1;
                    }
                    for (n, ord) in acct.notifications.iter_mut().zip(orders) {
                        n.order = ord;
                    }
                    acct.notifications.sort_by_key(|n| n.order);
                } else {
                    for n in &mut acct.notifications {
                        n.order = cursor;
                        cursor += 1;
                    }
                }
            }
        }
    }
}

/// Compute newly arrived unread notifications compared against previous state.
///
/// Matches Gitify's alert diffing: a notification is considered "new" if it is `unread`
/// and was either absent previously or had a strictly older `updated_at` timestamp.
/// When `suppress_initial` is `true`, returns empty so initial account sync never floods alerts.
pub fn diff_new_notifications(
    previous: &[AccountNotifications],
    current: &[AccountNotifications],
    suppress_initial: bool,
) -> Vec<Notification> {
    if suppress_initial {
        return Vec::new();
    }

    let mut prev_map: HashMap<(&AccountId, &str), chrono::DateTime<chrono::Utc>> = HashMap::new();
    for acct in previous {
        for n in &acct.notifications {
            prev_map.insert((&acct.account_id, n.id.as_str()), n.updated_at);
        }
    }

    let mut newly_arrived = Vec::new();
    for acct in current {
        for n in &acct.notifications {
            if !n.unread {
                continue;
            }
            match prev_map.get(&(&acct.account_id, n.id.as_str())) {
                None => newly_arrived.push(n.clone()),
                Some(&prev_ts) if n.updated_at > prev_ts => newly_arrived.push(n.clone()),
                Some(_) => {}
            }
        }
    }

    newly_arrived
}

/// Compute composite keys of notifications that were previously unread and are now read or gone.
pub fn diff_cleared_notification_keys(
    previous: &[AccountNotifications],
    current: &[AccountNotifications],
) -> Vec<String> {
    let current_unread: HashSet<(&AccountId, &str)> = current
        .iter()
        .flat_map(|a| a.notifications.iter())
        .filter(|n| n.unread)
        .map(|n| (&n.account_id, n.id.as_str()))
        .collect();

    previous
        .iter()
        .flat_map(|a| a.notifications.iter())
        .filter(|n| n.unread && !current_unread.contains(&(&n.account_id, n.id.as_str())))
        .map(Notification::composite_key)
        .collect()
}

/// Zero-copy borrowed view of an account notification bucket's sync/error state,
/// allowing inbox status and global error derivation without cloning strings,
/// [`ErrorInfo`], or notification vectors.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AccountStatusRef<'a> {
    pub error: Option<&'a ErrorInfo>,
    pub transport_failure: bool,
}

impl<'a> AccountStatusRef<'a> {
    /// Construct a lightweight borrowed status view for one account bucket.
    pub const fn new(error: Option<&'a ErrorInfo>, transport_failure: bool) -> Self {
        Self {
            error,
            transport_failure,
        }
    }
}

impl<'a> From<&'a AccountNotifications> for AccountStatusRef<'a> {
    fn from(bucket: &'a AccountNotifications) -> Self {
        Self {
            error: bucket.error.as_ref(),
            transport_failure: bucket.transport_failure,
        }
    }
}

/// Zero-copy version of [`all_accounts_have_errors`].
pub fn all_accounts_have_errors_refs<'a>(
    accounts: impl IntoIterator<Item = AccountStatusRef<'a>>,
) -> bool {
    let mut any = false;
    for a in accounts {
        any = true;
        if a.error.is_none() {
            return false;
        }
    }
    any
}

/// Zero-copy version of [`all_accounts_lost_connection`].
pub fn all_accounts_lost_connection_refs<'a>(
    accounts: impl IntoIterator<Item = AccountStatusRef<'a>>,
) -> bool {
    let mut any = false;
    for a in accounts {
        any = true;
        if !a.transport_failure {
            return false;
        }
    }
    any
}

/// True if there is at least one account and every account has an error.
pub fn all_accounts_have_errors(accounts: &[AccountNotifications]) -> bool {
    all_accounts_have_errors_refs(accounts.iter().map(AccountStatusRef::from))
}

/// True if there is at least one account and every account suffered a page-1 transport failure.
pub fn all_accounts_lost_connection(accounts: &[AccountNotifications]) -> bool {
    all_accounts_lost_connection_refs(accounts.iter().map(AccountStatusRef::from))
}

/// Inputs used to derive the global [`InboxStatus`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InboxStatusInput {
    pub is_online: bool,
    pub is_loading: bool,
    pub is_paused: bool,
    pub is_recovering: bool,
}

/// Zero-copy version of [`derive_inbox_status`] matching Gitify's exact precedence (`status.ts`).
pub fn derive_inbox_status_from_refs<'a>(
    input: InboxStatusInput,
    accounts: impl IntoIterator<Item = AccountStatusRef<'a>>,
) -> InboxStatus {
    if !input.is_online {
        return InboxStatus::Offline;
    }

    let has_error = all_accounts_have_errors_refs(accounts);

    if input.is_paused {
        return if has_error {
            InboxStatus::Paused
        } else {
            InboxStatus::Success
        };
    }

    if input.is_loading || (input.is_recovering && has_error) {
        return InboxStatus::Loading;
    }

    if has_error {
        InboxStatus::Error
    } else {
        InboxStatus::Success
    }
}

/// Derive global inbox status matching Gitify's exact precedence (`status.ts`).
pub fn derive_inbox_status(
    input: InboxStatusInput,
    accounts: &[AccountNotifications],
) -> InboxStatus {
    derive_inbox_status_from_refs(input, accounts.iter().map(AccountStatusRef::from))
}

/// Zero-copy version of [`derive_global_error`] matching Gitify's `deriveGlobalError`.
pub fn derive_global_error_from_refs<'a>(
    status: InboxStatus,
    accounts: impl IntoIterator<Item = AccountStatusRef<'a>>,
) -> Option<ErrorInfo> {
    if status == InboxStatus::Offline {
        return Some(ErrorInfo::new(ErrorKind::Offline, "device is offline"));
    }
    if status != InboxStatus::Error {
        return None;
    }

    let mut iter = accounts.into_iter();
    let first_acct = iter.next()?;
    let first_err = first_acct.error;
    let mut all_have_errors = first_err.is_some();
    let mut all_same_kind = first_err.is_some();

    for acct in iter {
        if let (Some(first), Some(err)) = (first_err, acct.error) {
            if err.kind != first.kind {
                all_same_kind = false;
            }
        } else {
            all_have_errors = false;
            all_same_kind = false;
        }
    }

    if all_have_errors
        && all_same_kind
        && let Some(first) = first_err
    {
        return Some(first.clone());
    }
    Some(ErrorInfo::new(
        ErrorKind::Unknown,
        "all accounts reported errors",
    ))
}

/// Derive global error banner info matching Gitify's `deriveGlobalError`.
pub fn derive_global_error(
    status: InboxStatus,
    accounts: &[AccountNotifications],
) -> Option<ErrorInfo> {
    derive_global_error_from_refs(status, accounts.iter().map(AccountStatusRef::from))
}

#[cfg(test)]
mod tests {
    use chrono::{Duration, Utc};
    use proptest::prelude::*;
    use url::Url;

    use super::*;
    use crate::forge::ForgeKind;
    use crate::notification::{
        NotificationReason, Repository, RepositoryOwner, Subject, SubjectType, UserType,
    };

    fn mk_notif(id: &str, repo: &str, secs_offset: i64, unread: bool) -> Notification {
        let base = Utc::now();
        Notification {
            id: id.to_string(),
            account_id: AccountId::from_raw("github:github.com:1:pat"),
            forge: ForgeKind::GitHub,
            unread,
            updated_at: base + Duration::seconds(secs_offset),
            reason: NotificationReason::Mention,
            subject: Subject::base(format!("Title {id}"), SubjectType::Issue, None, None),
            repository: Repository {
                name: repo.to_string(),
                full_name: format!("org/{repo}"),
                html_url: Url::parse("https://github.com/org/repo").expect("valid url"),
                owner: RepositoryOwner {
                    login: "org".to_string(),
                    avatar_url: None,
                    user_type: UserType::Organization,
                },
                kind: ContainerKind::Repository,
            },
            order: 0,
            forge_metadata: None,
        }
    }

    proptest! {
        #[test]
        fn deduplication_produces_unique_keys_and_keeps_latest(
            entries in prop::collection::vec((0u8..10, -1000i64..1000i64), 0..40)
        ) {
            let items: Vec<Notification> = entries
                .iter()
                .map(|(id, ts)| mk_notif(&id.to_string(), "r", *ts, true))
                .collect();

            let deduped = deduplicate_notifications(items.clone());
            let mut seen = HashSet::new();
            for n in &deduped {
                prop_assert!(seen.insert(n.id.clone()));
                let max_ts = items
                    .iter()
                    .filter(|orig| orig.id == n.id)
                    .map(|orig| orig.updated_at)
                    .max();
                prop_assert_eq!(Some(n.updated_at), max_ts);
            }
        }

        #[test]
        fn updated_desc_sort_is_monotonic_and_idempotent(
            entries in prop::collection::vec((0u16..500, -10000i64..10000i64), 0..50)
        ) {
            let mut items: Vec<Notification> = entries
                .iter()
                .map(|(id, ts)| mk_notif(&id.to_string(), "r", *ts, true))
                .collect();

            sort_notifications(&mut items, SortOrder::UpdatedDesc);
            for w in items.windows(2) {
                prop_assert!(w[0].updated_at >= w[1].updated_at);
            }
            let once = items.clone();
            sort_notifications(&mut items, SortOrder::UpdatedDesc);
            prop_assert_eq!(once, items);
        }
    }

    #[test]
    fn group_by_repo_preserves_first_seen_order() {
        let items = vec![
            mk_notif("1", "beta", 10, true),
            mk_notif("2", "alpha", 20, true),
            mk_notif("3", "beta", 30, true),
        ];
        let groups = group_by_repository(&items);
        assert_eq!(groups.len(), 2);
        assert_eq!(groups[0].repository_full_name, "org/beta");
        assert_eq!(groups[0].notifications.len(), 2);
        assert_eq!(groups[1].repository_full_name, "org/alpha");
    }

    #[test]
    fn global_stabilize_order_and_url_dedup_and_multi_mode_grouping() {
        let mut old_acct_item = mk_notif("old-1", "alpha", -3600, true);
        old_acct_item.account_id = AccountId::from_raw("github:github.com:1:pat");
        old_acct_item.subject.html_url =
            Some(Url::parse("https://github.com/org/alpha/releases/tag/v1.0").expect("url"));

        let mut feed_dup = mk_notif("feed-1", "alpha", -3500, true);
        feed_dup.account_id =
            AccountId::from_raw("feed:https://github.com/org/alpha/releases.atom:u:public");
        feed_dup.forge = ForgeKind::Feed;
        feed_dup.reason = NotificationReason::Broadcast;
        feed_dup.subject.subject_type = SubjectType::Release;
        feed_dup.subject.html_url = Some(
            Url::parse("https://GITHUB.COM/org/alpha/releases/tag/v1.0/?utm_source=rss#top")
                .expect("url"),
        );

        let mut urgent_later_acct = mk_notif("sentry-1", "api", 10, true);
        urgent_later_acct.account_id = AccountId::from_raw("sentry:sentry.io:9:pat");
        urgent_later_acct.forge = ForgeKind::Sentry;
        urgent_later_acct.reason = NotificationReason::Alert;
        urgent_later_acct.subject.subject_type = SubjectType::Alert;
        urgent_later_acct.subject.urgency = Some(Urgency::Urgent);

        // 1. Canonical URL dedup prefers Server-owned GitHub notification over LocalWatermark Feed
        let deduped = deduplicate_by_canonical_url(vec![
            feed_dup.clone(),
            old_acct_item.clone(),
            urgent_later_acct.clone(),
        ]);
        assert_eq!(deduped.len(), 2);
        assert!(deduped.iter().any(|n| n.forge == ForgeKind::GitHub));
        assert!(!deduped.iter().any(|n| n.forge == ForgeKind::Feed));

        // 2. Global stabilize_order under GroupBy::Urgency puts later account's Urgent alert at order 0!
        let mut buckets = vec![
            AccountNotifications {
                account_id: old_acct_item.account_id.clone(),
                forge: ForgeKind::GitHub,
                hostname: "github.com".to_string(),
                account_login: "u1".to_string(),
                notifications: vec![old_acct_item.clone()],
                error: None,
                sso_required: false,
                transport_failure: false,
                synced_at: None,
            },
            AccountNotifications {
                account_id: urgent_later_acct.account_id.clone(),
                forge: ForgeKind::Sentry,
                hostname: "sentry.io".to_string(),
                account_login: "ops".to_string(),
                notifications: vec![urgent_later_acct.clone()],
                error: None,
                sso_required: false,
                transport_failure: false,
                synced_at: None,
            },
        ];
        stabilize_order(&mut buckets, GroupBy::Urgency);
        assert_eq!(buckets[1].notifications[0].order, 0);
        assert_eq!(buckets[0].notifications[0].order, 1);

        // 3. group_notifications orders Urgency groups Urgent -> High -> Normal -> Low
        let groups = group_notifications(
            &[feed_dup, old_acct_item, urgent_later_acct],
            GroupBy::Urgency,
        );
        assert_eq!(groups[0].key, "urgency:urgent");
        assert_eq!(groups[1].key, "urgency:normal");
        assert_eq!(groups[2].key, "urgency:low");
    }

    #[test]
    fn sort_order_as_str_matches_serde_roundtrip_and_accepts_legacy_aliases() {
        for order in [
            SortOrder::Stabilized,
            SortOrder::UpdatedDesc,
            SortOrder::UpdatedAsc,
            SortOrder::RepositoryAlpha,
            SortOrder::UrgencyThenUpdated,
        ] {
            let json = serde_json::to_string(&order).expect("serialize");
            assert_eq!(json, format!("\"{}\"", order.as_str()));
            let roundtrip: SortOrder = serde_json::from_str(&json).expect("deserialize");
            assert_eq!(roundtrip, order);
            assert_eq!(
                order.as_str().parse::<SortOrder>().expect("from_str"),
                order
            );
        }
        assert_eq!(
            serde_json::from_str::<SortOrder>("\"repository\"").expect("alias"),
            SortOrder::RepositoryAlpha
        );
        assert_eq!(
            serde_json::from_str::<SortOrder>("\"urgency_desc\"").expect("alias"),
            SortOrder::UrgencyThenUpdated
        );
    }

    #[test]
    fn custom_provider_urgency_propagates_across_dedup_group_sort_and_stabilize() {
        let custom_feed = ForgeKind::custom("custom-rss").expect("custom feed");
        let desc = crate::forge::ProviderDescriptor::custom(
            custom_feed.clone(),
            "Custom RSS",
            SourceCategory::Feed,
        );
        let mut providers = HashMap::new();
        providers.insert(custom_feed.clone(), desc);

        let shared_url = Url::parse("https://example.com/posts/1").expect("url");

        let mut custom_item = mk_notif("custom-1", "news", 100, true);
        custom_item.account_id = AccountId::from_raw("custom-rss:example.com:1:public");
        custom_item.forge = custom_feed.clone();
        custom_item.reason = NotificationReason::Subscribed;
        custom_item.subject.subject_type = SubjectType::Other;
        custom_item.subject.html_url = Some(shared_url.clone());

        let mut github_item = mk_notif("gh-1", "repo", 50, true);
        github_item.subject.html_url = Some(shared_url);

        // 1. Dedup richness rank uses provider urgency: both are Server-owned here, but
        //    custom-rss resolves to Low urgency while GitHub resolves to Normal urgency -> GitHub wins!
        let deduped = deduplicate_by_canonical_url_with_providers(
            vec![custom_item.clone(), github_item.clone()],
            Some(&providers),
        );
        assert_eq!(deduped.len(), 1);
        assert_eq!(deduped[0].forge, ForgeKind::GitHub);

        // 2. Grouping by Urgency classifies custom-rss as Low rather than Normal
        let groups = group_notifications_with_providers(
            &[custom_item.clone(), github_item.clone()],
            GroupBy::Urgency,
            Some(&providers),
        );
        assert_eq!(groups.len(), 2);
        assert_eq!(groups[0].key, "urgency:normal");
        assert_eq!(groups[1].key, "urgency:low");
        assert_eq!(groups[1].notifications[0].id, "custom-1");

        // 3. Sorting by UrgencyThenUpdated places Normal GitHub item ahead of newer Low custom-rss item
        let mut to_sort = vec![custom_item.clone(), github_item.clone()];
        sort_notifications_with_providers(
            &mut to_sort,
            SortOrder::UrgencyThenUpdated,
            Some(&providers),
        );
        assert_eq!(to_sort[0].id, "gh-1");
        assert_eq!(to_sort[1].id, "custom-1");

        // 4. Stabilize order under GroupBy::Urgency assigns order 0 to Normal GitHub over newer Low custom-rss
        let mut buckets = vec![
            AccountNotifications::new(
                custom_item.account_id.clone(),
                custom_feed,
                "example.com",
                "rss",
            )
            .with_notifications(vec![custom_item]),
            AccountNotifications::new(
                github_item.account_id.clone(),
                ForgeKind::GitHub,
                "github.com",
                "octo",
            )
            .with_notifications(vec![github_item]),
        ];
        stabilize_order_with_providers(&mut buckets, GroupBy::Urgency, Some(&providers));
        assert_eq!(buckets[1].notifications[0].order, 0);
        assert_eq!(buckets[0].notifications[0].order, 1);
    }

    #[test]
    fn zero_copy_status_refs_and_consuming_group_helpers_match_slice_variants() {
        let net_err = ErrorInfo::new(ErrorKind::Network, "timeout");
        let auth_err = ErrorInfo::new(ErrorKind::BadCredentials, "expired");

        let refs_same = [
            AccountStatusRef::new(Some(&net_err), true),
            AccountStatusRef::new(Some(&net_err), true),
        ];
        assert!(all_accounts_have_errors_refs(refs_same));
        assert!(all_accounts_lost_connection_refs(refs_same));
        assert_eq!(
            derive_inbox_status_from_refs(
                InboxStatusInput {
                    is_online: true,
                    is_loading: false,
                    is_paused: false,
                    is_recovering: false,
                },
                refs_same,
            ),
            InboxStatus::Error
        );
        assert_eq!(
            derive_global_error_from_refs(InboxStatus::Error, refs_same),
            Some(net_err.clone())
        );

        let refs_mixed = [
            AccountStatusRef::new(Some(&net_err), true),
            AccountStatusRef::new(Some(&auth_err), false),
        ];
        assert!(all_accounts_have_errors_refs(refs_mixed));
        assert!(!all_accounts_lost_connection_refs(refs_mixed));
        assert_eq!(
            derive_global_error_from_refs(InboxStatus::Error, refs_mixed).map(|e| e.kind),
            Some(ErrorKind::Unknown)
        );
        assert_eq!(
            derive_global_error_from_refs(InboxStatus::Error, std::iter::empty()),
            None
        );
        assert!(!all_accounts_have_errors_refs(std::iter::empty()));
        assert!(!all_accounts_lost_connection_refs(std::iter::empty()));

        // Consuming group helpers and iterator container summaries match slice helpers exactly
        let items = vec![
            mk_notif("1", "beta", 10, true),
            mk_notif("2", "alpha", 20, false),
            mk_notif("3", "beta", 30, true),
        ];
        let expected_repo_groups = group_by_repository_with_providers::<
            std::collections::hash_map::RandomState,
        >(&items, None);
        assert_eq!(
            into_repository_groups_with_providers::<std::collections::hash_map::RandomState>(
                items.clone(),
                None,
            ),
            expected_repo_groups
        );
        let expected_groups = group_notifications_with_providers::<
            std::collections::hash_map::RandomState,
        >(&items, GroupBy::Repository, None);
        assert_eq!(
            into_groups_with_providers::<std::collections::hash_map::RandomState>(
                items.clone(),
                GroupBy::Repository,
                None,
            ),
            expected_groups
        );
        assert_eq!(
            compute_container_summaries_iter(items.iter()),
            compute_container_summaries(&items)
        );
    }
}
