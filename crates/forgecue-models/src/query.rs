//! Grouping, sorting, deduplication, order stabilization, diffing, and status derivation.

use std::collections::{HashMap, HashSet};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::account::AccountId;
use crate::error::{ErrorInfo, ErrorKind};
use crate::events::InboxStatus;
use crate::filter::FilterSet;
use crate::notification::{AccountNotifications, Notification};

/// Inbox grouping mode (exact Gitify values).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum GroupBy {
    #[default]
    Repository,
    Date,
}

/// Deterministic notification sort mode.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SortOrder {
    /// Preserve stabilized order (or API response order).
    #[default]
    Stabilized,
    /// Most recently updated first (`updated_at` DESC, tie-broken by `id` ASC).
    UpdatedDesc,
    /// Oldest updated first (`updated_at` ASC, tie-broken by `id` ASC).
    UpdatedAsc,
    /// Grouped alphabetically by `repository.full_name`, then `updated_at` DESC.
    RepositoryAlpha,
}

/// Query specification passed to `engine.notifications().query(...)`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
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
    /// Optional pagination limit for large datasets.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<usize>,
    #[serde(default)]
    pub offset: usize,
}

const fn default_true() -> bool {
    true
}

/// Repository bucket preserving insertion order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RepositoryGroup {
    pub account_id: AccountId,
    pub repository_full_name: String,
    pub repository_html_url: String,
    pub notifications: Vec<Notification>,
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

/// Group notifications by `repository.full_name` preserving first-seen repository order.
pub fn group_by_repository(notifications: &[Notification]) -> Vec<RepositoryGroup> {
    let mut groups: Vec<RepositoryGroup> = Vec::new();
    let mut group_idx: HashMap<(AccountId, String), usize> = HashMap::new();

    for n in notifications {
        if n.repository.full_name.is_empty() {
            continue;
        }
        let key = (n.account_id.clone(), n.repository.full_name.clone());
        if let Some(&idx) = group_idx.get(&key) {
            groups[idx].notifications.push(n.clone());
        } else {
            let idx = groups.len();
            group_idx.insert(key, idx);
            groups.push(RepositoryGroup {
                account_id: n.account_id.clone(),
                repository_full_name: n.repository.full_name.clone(),
                repository_html_url: n.repository.html_url.to_string(),
                notifications: vec![n.clone()],
            });
        }
    }

    groups
}

/// Sort notifications deterministically according to `SortOrder`.
pub fn sort_notifications(notifications: &mut [Notification], order: SortOrder) {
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
    }
}

/// Assign a single monotonic `order` across all account buckets matching Gitify's
/// `stabilizeNotificationsOrder` (so rollbacks never scramble visible row positions).
///
/// Zero-clone implementation: groups indices by repository in first-seen order, assigns
/// monotonic `order` values in place, and sorts without cloning any `Notification`.
pub fn stabilize_order(accounts: &mut [AccountNotifications], group_by: GroupBy) {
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

/// True if there is at least one account and every account has an error.
pub fn all_accounts_have_errors(accounts: &[AccountNotifications]) -> bool {
    !accounts.is_empty() && accounts.iter().all(|a| a.error.is_some())
}

/// True if there is at least one account and every account suffered a page-1 transport failure.
pub fn all_accounts_lost_connection(accounts: &[AccountNotifications]) -> bool {
    !accounts.is_empty() && accounts.iter().all(|a| a.transport_failure)
}

/// Inputs used to derive the global [`InboxStatus`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InboxStatusInput {
    pub is_online: bool,
    pub is_loading: bool,
    pub is_paused: bool,
    pub is_recovering: bool,
}

/// Derive global inbox status matching Gitify's exact precedence (`status.ts`).
pub fn derive_inbox_status(
    input: InboxStatusInput,
    accounts: &[AccountNotifications],
) -> InboxStatus {
    if !input.is_online {
        return InboxStatus::Offline;
    }

    let has_error = all_accounts_have_errors(accounts);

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

/// Derive global error banner info matching Gitify's `deriveGlobalError`.
pub fn derive_global_error(
    status: InboxStatus,
    accounts: &[AccountNotifications],
) -> Option<ErrorInfo> {
    if status == InboxStatus::Offline {
        return Some(ErrorInfo::new(ErrorKind::Offline, "device is offline"));
    }
    if status != InboxStatus::Error || accounts.is_empty() {
        return None;
    }
    if all_accounts_have_errors(accounts) {
        let first = accounts[0].error.as_ref()?;
        let all_same_kind = accounts
            .iter()
            .all(|a| a.error.as_ref().is_some_and(|e| e.kind == first.kind));
        if all_same_kind {
            return Some(first.clone());
        }
    }
    Some(ErrorInfo::new(
        ErrorKind::Unknown,
        "all accounts reported errors",
    ))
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
}
