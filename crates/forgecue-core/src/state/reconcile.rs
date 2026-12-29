//! Account notification reconciliation, mutation-epoch conflict resolution, order stabilization,
//! watermark filtering, diffing, and count helpers.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use forgecue_models::{
    Account, AccountId, AccountNotifications, ForgeCueConfig, ForgeKind, GroupBy, Notification,
    NotificationReason, ProviderDescriptor, ReviewRequestType, Urgency, deduplicate_notifications,
    matches_base_filters_with_providers, matches_detailed_filters, stabilize_order_with_providers,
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

/// Stabilize display ordering across Copy-on-Write buckets using `forgecue-models` as the
/// single source of truth, honoring custom provider urgency metadata.
pub(super) fn stabilize_buckets(
    buckets: &mut [AccountBucket],
    group_by: GroupBy,
    providers: Option<&HashMap<ForgeKind, ProviderDescriptor>>,
) {
    let mut temp: Vec<AccountNotifications> = buckets
        .iter_mut()
        .map(|b| {
            let notifs = std::mem::take(Arc::make_mut(&mut b.notifications));
            AccountNotifications::new(
                b.account_id.clone(),
                b.forge.clone(),
                b.hostname.clone(),
                b.account_login.clone(),
            )
            .with_notifications(notifs)
            .with_sso_required(b.sso_required)
            .with_synced_at(b.synced_at)
        })
        .collect();
    stabilize_order_with_providers(&mut temp, group_by, providers);
    for (b, an) in buckets.iter_mut().zip(temp) {
        b.notifications = Arc::new(an.notifications);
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
