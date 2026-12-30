//! Account notification reconciliation, mutation-epoch conflict resolution, order stabilization,
//! watermark filtering, diffing, and count helpers.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use chrono::{DateTime, Utc};
use forgecue_models::{
    Account, AccountId, ForgeCueConfig, ForgeKind, GroupBy, Notification, NotificationReason,
    ProviderDescriptor, ReviewRequestType, Urgency, deduplicate_notifications,
    matches_base_filters_with_providers, matches_detailed_filters,
};

use super::AccountBucket;
use crate::storage::LocalWatermark;

/// Apply locally persisted read/dismiss watermarks to incoming notifications.
pub(crate) fn apply_local_watermarks(
    notifications: Vec<Notification>,
    watermarks: &HashMap<String, LocalWatermark>,
    fetch_read_notifications: bool,
) -> Vec<Notification> {
    let mut out = Vec::with_capacity(notifications.len());
    for mut n in notifications {
        if let Some(wm) = watermarks.get(&n.id) {
            if wm.dismissed_updated_at.is_some_and(|d| d >= n.updated_at) {
                continue;
            }
            if wm.read_updated_at.is_some_and(|r| r >= n.updated_at) {
                n.unread = false;
                if !fetch_read_notifications {
                    continue;
                }
            }
        }
        out.push(n);
    }
    out
}

/// Reconcile an incoming account notification list against concurrent local mutations
/// and carried review-request metadata, pruning stale per-account bookkeeping entries.
pub(super) fn reconcile_incoming_notifications(
    account_id: &AccountId,
    incoming: Vec<Notification>,
    existing_notifications: Option<&[Notification]>,
    sync_started_mutation_seq: u64,
    mutation_epochs: &mut HashMap<(AccountId, String), u64>,
    carried_review_requests: &mut HashMap<(AccountId, String), Vec<ReviewRequestType>>,
) -> Vec<Notification> {
    let mut deduped = deduplicate_notifications(incoming);

    // 1. Carry forward review-request classifications across polls (exact Gitify behavior)
    for n in &mut deduped {
        let key = (account_id.clone(), n.id.clone());
        if !n.subject.review_requested.is_empty() {
            carried_review_requests.insert(key, n.subject.review_requested.clone());
        } else if n.reason == NotificationReason::ReviewRequested
            && let Some(prev_reqs) = carried_review_requests.get(&key)
        {
            n.subject.review_requested.clone_from(prev_reqs);
        }
    }

    // 2. Guard against stale sync overwriting concurrent local user mutations
    let existing_by_id: HashMap<&str, &Notification> = existing_notifications
        .map(|list| list.iter().map(|n| (n.id.as_str(), n)).collect())
        .unwrap_or_default();

    let mut reconciled = Vec::with_capacity(deduped.len());
    for n in deduped {
        let mkey = (account_id.clone(), n.id.clone());
        let mutated_after_sync_start = mutation_epochs
            .get(&mkey)
            .is_some_and(|&ep| ep > sync_started_mutation_seq);
        if mutated_after_sync_start {
            // Preserve the local post-mutation state (if removed locally, drop it;
            // if kept as read, preserve the local read copy).
            if let Some(&local_n) = existing_by_id.get(n.id.as_str()) {
                reconciled.push(local_n.clone());
            }
        } else {
            reconciled.push(n);
        }
    }

    // 3. Reclaim obsolete entries for threads no longer live on this account
    let live_ids: HashSet<&str> = reconciled.iter().map(|n| n.id.as_str()).collect();
    carried_review_requests
        .retain(|(aid, nid), _| aid != account_id || live_ids.contains(nid.as_str()));
    mutation_epochs.retain(|(aid, nid), &mut ep| {
        aid != account_id || ep > sync_started_mutation_seq || live_ids.contains(nid.as_str())
    });

    reconciled
}

/// Stabilize display ordering across Copy-on-Write buckets using the same rules as
/// `forgecue_models::stabilize_order_with_providers`, honoring custom provider urgency metadata.
///
/// Inspects every bucket via shared reference first and ONLY calls `Arc::make_mut` on buckets
/// whose element order or assigned `order` indices actually changed, preserving `Arc::ptr_eq`
/// on untouched sibling accounts.
pub(super) fn stabilize_buckets(
    buckets: &mut [AccountBucket],
    group_by: GroupBy,
    providers: Option<&HashMap<ForgeKind, ProviderDescriptor>>,
) {
    match group_by {
        GroupBy::Date | GroupBy::SourceCategory | GroupBy::Urgency => {
            let mut refs: Vec<(usize, usize, Urgency, DateTime<Utc>, &str)> = Vec::new();
            for (ai, b) in buckets.iter().enumerate() {
                for (ni, n) in b.notifications.iter().enumerate() {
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

            let mut per_bucket: Vec<Vec<(usize, u64)>> = buckets
                .iter()
                .map(|b| Vec::with_capacity(b.notifications.len()))
                .collect();
            for (ord, (ai, ni, _, _, _)) in refs.into_iter().enumerate() {
                per_bucket[ai].push((ni, ord as u64));
            }

            for (b, plan) in buckets.iter_mut().zip(per_bucket) {
                let unchanged = plan.iter().enumerate().all(|(pos, &(orig_idx, ord))| {
                    orig_idx == pos && b.notifications[orig_idx].order == ord
                });
                if unchanged {
                    continue;
                }
                let order_in_place = plan
                    .iter()
                    .enumerate()
                    .all(|(pos, &(orig_idx, _))| orig_idx == pos);
                let list = Arc::make_mut(&mut b.notifications);
                if order_in_place {
                    for (n, (_, ord)) in list.iter_mut().zip(plan) {
                        n.order = ord;
                    }
                } else {
                    for (orig_idx, ord) in plan {
                        list[orig_idx].order = ord;
                    }
                    list.sort_by_key(|n| n.order);
                }
            }
        }
        GroupBy::Repository | GroupBy::Account | _ => {
            let mut cursor: u64 = 0;
            for b in buckets.iter_mut() {
                let base = cursor;
                let len = b.notifications.len();
                cursor += len as u64;
                if len == 0 {
                    continue;
                }

                if group_by == GroupBy::Repository {
                    let mut repo_groups: Vec<Vec<usize>> = Vec::new();
                    let mut group_idx: HashMap<&str, usize> = HashMap::new();
                    let mut empty_repo_indices: Vec<usize> = Vec::new();

                    for (idx, n) in b.notifications.iter().enumerate() {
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
                    let mut order_in_place = true;
                    let mut exact_match = true;
                    for (pos, idx) in repo_groups
                        .into_iter()
                        .flatten()
                        .chain(empty_repo_indices)
                        .enumerate()
                    {
                        let ord = base + pos as u64;
                        orders[idx] = ord;
                        if idx != pos {
                            order_in_place = false;
                            exact_match = false;
                        } else if b.notifications[idx].order != ord {
                            exact_match = false;
                        }
                    }
                    drop(group_idx);

                    if exact_match {
                        continue;
                    }
                    let list = Arc::make_mut(&mut b.notifications);
                    for (n, ord) in list.iter_mut().zip(orders) {
                        n.order = ord;
                    }
                    if !order_in_place {
                        list.sort_by_key(|n| n.order);
                    }
                } else {
                    let exact_match = b
                        .notifications
                        .iter()
                        .enumerate()
                        .all(|(k, n)| n.order == base + k as u64);
                    if exact_match {
                        continue;
                    }
                    let list = Arc::make_mut(&mut b.notifications);
                    for (k, n) in list.iter_mut().enumerate() {
                        n.order = base + k as u64;
                    }
                }
            }
        }
    }
}

/// Compute newly arrived unread notifications for a single account without cloning full buckets.
pub(super) fn diff_bucket_new_notifications(
    previous: &[Notification],
    current: &[Notification],
    suppress_initial: bool,
) -> Vec<Notification> {
    if suppress_initial {
        return Vec::new();
    }
    let prev_map: HashMap<&str, chrono::DateTime<chrono::Utc>> = previous
        .iter()
        .map(|n| (n.id.as_str(), n.updated_at))
        .collect();
    let mut newly_arrived = Vec::new();
    for n in current {
        if !n.unread {
            continue;
        }
        match prev_map.get(n.id.as_str()) {
            None => newly_arrived.push(n.clone()),
            Some(&prev_ts) if n.updated_at > prev_ts => newly_arrived.push(n.clone()),
            Some(_) => {}
        }
    }
    newly_arrived
}

/// Compute composite keys of previously unread notifications that are now read or gone.
pub(super) fn diff_bucket_cleared_keys(
    previous: &[Notification],
    current: &[Notification],
) -> Vec<String> {
    let current_unread: HashSet<&str> = current
        .iter()
        .filter(|n| n.unread)
        .map(|n| n.id.as_str())
        .collect();
    previous
        .iter()
        .filter(|n| n.unread && !current_unread.contains(n.id.as_str()))
        .map(Notification::composite_key)
        .collect()
}

/// Aggregated counts derived consistently across all enrolled accounts.
#[derive(Debug, Default)]
pub(super) struct SnapshotMetrics {
    pub total_count: usize,
    pub unread_count: usize,
    pub badge_count: usize,
    pub urgent_unread_count: usize,
    pub failed_account_count: usize,
    pub per_account_unread: HashMap<AccountId, usize>,
}

pub(super) fn compute_snapshot_metrics(
    accounts: &[Account],
    buckets: &[AccountBucket],
    local_account_filters: &[AccountId],
    cfg: &ForgeCueConfig,
    providers: Option<&HashMap<ForgeKind, ProviderDescriptor>>,
) -> SnapshotMetrics {
    let mut metrics = SnapshotMetrics::default();
    let policy_by_account: HashMap<&AccountId, bool> = accounts
        .iter()
        .map(|a| (&a.id, a.effective_delivery_policy().include_in_badge))
        .collect();

    for b in buckets {
        if b.error.is_some() {
            metrics.failed_account_count += 1;
        }
        let account_selected =
            local_account_filters.is_empty() || local_account_filters.contains(&b.account_id);
        let include_in_badge = account_selected
            && policy_by_account
                .get(&b.account_id)
                .copied()
                .unwrap_or(true);

        let mut acct_unread = 0usize;
        for n in b.notifications.iter() {
            if matches_base_filters_with_providers(n, &cfg.filters, providers)
                && matches_detailed_filters(n, &cfg.filters, cfg.settings.detailed_notifications)
            {
                if n.unread {
                    acct_unread += 1;
                }
                if account_selected {
                    metrics.total_count += 1;
                    if n.unread {
                        metrics.unread_count += 1;
                        if include_in_badge {
                            metrics.badge_count += 1;
                        }
                        if n.effective_urgency_with_providers(providers) >= Urgency::High {
                            metrics.urgent_unread_count += 1;
                        }
                    }
                }
            }
        }
        if acct_unread > 0 {
            metrics
                .per_account_unread
                .insert(b.account_id.clone(), acct_unread);
        }
    }

    metrics
}

pub(super) fn count_filtered(
    buckets: &[AccountBucket],
    local_account_filters: &[AccountId],
    cfg: &ForgeCueConfig,
    providers: Option<&HashMap<ForgeKind, ProviderDescriptor>>,
) -> (usize, usize) {
    let mut total = 0usize;
    let mut unread = 0usize;
    for b in buckets {
        if !local_account_filters.is_empty() && !local_account_filters.contains(&b.account_id) {
            continue;
        }
        for n in b.notifications.iter() {
            if matches_base_filters_with_providers(n, &cfg.filters, providers)
                && matches_detailed_filters(n, &cfg.filters, cfg.settings.detailed_notifications)
            {
                total += 1;
                if n.unread {
                    unread += 1;
                }
            }
        }
    }
    (total, unread)
}
