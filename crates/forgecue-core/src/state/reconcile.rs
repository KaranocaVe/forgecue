//! Account notification reconciliation, mutation-epoch conflict resolution, and count helpers.

use std::collections::{HashMap, HashSet};

use forgecue_models::{
    Account, AccountId, AccountNotifications, ForgeCueConfig, ForgeKind, Notification,
    NotificationReason, ProviderDescriptor, ReviewRequestType, Urgency, deduplicate_notifications,
    matches_base_filters_with_providers, matches_detailed_filters,
};

/// Reconcile an incoming account notification list against concurrent local mutations
/// and carried review-request metadata, pruning stale per-account bookkeeping entries.
pub(super) fn reconcile_incoming_notifications(
    account_id: &AccountId,
    incoming: Vec<Notification>,
    existing_bucket: Option<&AccountNotifications>,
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
    let existing_by_id: HashMap<&str, &Notification> = existing_bucket
        .map(|b| b.notifications.iter().map(|n| (n.id.as_str(), n)).collect())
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
    buckets: &[AccountNotifications],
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
        for n in &b.notifications {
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
    buckets: &[AccountNotifications],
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
        for n in &b.notifications {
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
