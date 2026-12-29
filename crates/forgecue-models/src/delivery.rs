//! Pure, zero-I/O burst notification delivery planner shared across native desktop frontends.
//!
//! Decides whether newly arrived unread notifications should be delivered as individual OS
//! alerts (up to [`MAX_INDIVIDUAL_NOTIFICATIONS`]) or coalesced into a single summary banner
//! identified by [`BATCH_NOTIFICATION_ID`], and tracks active keys so cleared notifications
//! and stale summary banners are withdrawn deterministically.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use crate::notification::Notification;

/// Maximum number of new notifications posted individually before coalescing into a summary batch.
pub const MAX_INDIVIDUAL_NOTIFICATIONS: usize = 3;

/// Stable OS notification identifier used for coalesced summary batches.
pub const BATCH_NOTIFICATION_ID: &str = "forgecue-batch";

/// Coalesced summary notification emitted when a burst exceeds [`MAX_INDIVIDUAL_NOTIFICATIONS`].
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CoalescedBatch {
    /// Stable OS notification identifier (defaults to [`BATCH_NOTIFICATION_ID`]).
    pub notification_id: String,
    /// Number of newly arrived notifications summarized in this batch.
    pub count: usize,
    /// Composite keys of every notification represented by this batch in arrival order.
    pub composite_keys: Vec<String>,
}

/// Deterministic desktop notification delivery and withdrawal plan produced by
/// [`BurstNotificationPlanner`].
#[non_exhaustive]
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeliveryPlan {
    /// Individual OS notifications to post (keyed by [`Notification::composite_key`]).
    pub individual: Vec<Notification>,
    /// Optional coalesced summary batch to post instead of flooding individual alerts.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub summary: Option<CoalescedBatch>,
    /// Exact OS notification identifiers to withdraw (individual composite keys and/or
    /// [`BATCH_NOTIFICATION_ID`]).
    pub withdraw_ids: Vec<String>,
}

impl DeliveryPlan {
    /// Returns `true` when there are no notifications to post and no identifiers to withdraw.
    pub fn is_empty(&self) -> bool {
        self.individual.is_empty() && self.summary.is_none() && self.withdraw_ids.is_empty()
    }
}

/// Stateful, zero-I/O planner that coalesces notification bursts and computes exact OS
/// notification withdrawal IDs as items are read, dismissed, or cleared.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BurstNotificationPlanner {
    max_individual: usize,
    batch_id: String,
    active_individual_keys: HashSet<String>,
    active_batch_keys: HashSet<String>,
}

impl Default for BurstNotificationPlanner {
    fn default() -> Self {
        Self::new()
    }
}

impl BurstNotificationPlanner {
    /// Construct a planner with the default burst threshold ([`MAX_INDIVIDUAL_NOTIFICATIONS`] = 3)
    /// and default summary identifier ([`BATCH_NOTIFICATION_ID`]).
    pub fn new() -> Self {
        Self {
            max_individual: MAX_INDIVIDUAL_NOTIFICATIONS,
            batch_id: BATCH_NOTIFICATION_ID.to_string(),
            active_individual_keys: HashSet::new(),
            active_batch_keys: HashSet::new(),
        }
    }

    /// Construct a planner with a custom maximum individual notification threshold.
    pub fn with_max_individual(max_individual: usize) -> Self {
        Self {
            max_individual,
            ..Self::new()
        }
    }

    /// Override the OS notification identifier used for coalesced summary batches.
    pub fn with_batch_id(mut self, batch_id: impl Into<String>) -> Self {
        let id = batch_id.into();
        if !id.trim().is_empty() {
            self.batch_id = id;
        }
        self
    }

    /// Pre-populate tracked active batch keys (used when reconstructing planner state across FFI/C-ABI).
    pub fn with_active_batch_keys(mut self, keys: impl IntoIterator<Item = String>) -> Self {
        self.active_batch_keys = keys.into_iter().filter(|k| !k.is_empty()).collect();
        self
    }

    /// Configured maximum number of individual notifications posted per burst.
    pub const fn max_individual(&self) -> usize {
        self.max_individual
    }

    /// Configured summary batch notification identifier.
    pub fn batch_id(&self) -> &str {
        &self.batch_id
    }

    /// Composite keys currently tracked as active individual OS notifications.
    pub const fn active_individual_keys(&self) -> &HashSet<String> {
        &self.active_individual_keys
    }

    /// Composite keys currently tracked as represented by the active summary batch.
    pub const fn active_batch_keys(&self) -> &HashSet<String> {
        &self.active_batch_keys
    }

    /// Returns `true` if a coalesced summary batch is currently tracked as active.
    pub fn has_active_batch(&self) -> bool {
        !self.active_batch_keys.is_empty()
    }

    /// Clear all tracked active notification keys.
    pub fn reset(&mut self) {
        self.active_individual_keys.clear();
        self.active_batch_keys.clear();
    }

    /// Plan OS alert delivery for a batch of newly arrived eligible unread notifications.
    ///
    /// - Deduplicates `incoming` by [`Notification::composite_key`] preserving first-seen order.
    /// - Posts individual notifications when `1..=max_individual` unique items arrive.
    /// - Coalesces into a single [`CoalescedBatch`] when `> max_individual` items arrive,
    ///   withdrawing any stale individual alerts for keys now covered by the summary batch.
    pub fn plan_arrival(&mut self, incoming: &[Notification]) -> DeliveryPlan {
        let mut seen = HashSet::with_capacity(incoming.len());
        let mut unique: Vec<Notification> = Vec::with_capacity(incoming.len());
        for item in incoming {
            let key = item.composite_key();
            if seen.insert(key) {
                unique.push(item.clone());
            }
        }

        if unique.is_empty() {
            return DeliveryPlan::default();
        }

        if unique.len() <= self.max_individual {
            for item in &unique {
                let key = item.composite_key();
                self.active_batch_keys.remove(&key);
                self.active_individual_keys.insert(key);
            }
            return DeliveryPlan {
                individual: unique,
                summary: None,
                withdraw_ids: Vec::new(),
            };
        }

        let mut withdraw_ids = Vec::new();
        let mut composite_keys = Vec::with_capacity(unique.len());
        for item in &unique {
            let key = item.composite_key();
            if self.active_individual_keys.remove(&key) {
                withdraw_ids.push(key.clone());
            }
            composite_keys.push(key);
        }

        self.active_batch_keys.clear();
        self.active_batch_keys
            .extend(composite_keys.iter().cloned());

        DeliveryPlan {
            individual: Vec::new(),
            summary: Some(CoalescedBatch {
                notification_id: self.batch_id.clone(),
                count: composite_keys.len(),
                composite_keys,
            }),
            withdraw_ids,
        }
    }

    /// Plan OS notification withdrawals when notifications are read, dismissed, or cleared.
    ///
    /// Withdraws every cleared composite key (preserving order, deduplicated), withdraws any
    /// remaining tracked individual alerts when `has_remaining_unread == false`, and withdraws
    /// the coalesced summary batch identifier once every batch item has been cleared or no unread
    /// notifications remain.
    pub fn plan_withdrawal(
        &mut self,
        cleared_keys: &[String],
        has_remaining_unread: bool,
    ) -> DeliveryPlan {
        let mut withdraw_ids = Vec::new();
        let mut seen = HashSet::with_capacity(cleared_keys.len() + 1);
        let had_batch = !self.active_batch_keys.is_empty();

        for key in cleared_keys {
            self.active_individual_keys.remove(key);
            self.active_batch_keys.remove(key);
            if seen.insert(key.clone()) {
                withdraw_ids.push(key.clone());
            }
        }

        if !has_remaining_unread {
            let mut leftover: Vec<String> = self.active_individual_keys.drain().collect();
            leftover.sort();
            for key in leftover {
                if seen.insert(key.clone()) {
                    withdraw_ids.push(key);
                }
            }
            self.active_batch_keys.clear();
            if (had_batch || !withdraw_ids.is_empty()) && seen.insert(self.batch_id.clone()) {
                withdraw_ids.push(self.batch_id.clone());
            }
        } else if had_batch
            && self.active_batch_keys.is_empty()
            && seen.insert(self.batch_id.clone())
        {
            withdraw_ids.push(self.batch_id.clone());
        }

        DeliveryPlan {
            individual: Vec::new(),
            summary: None,
            withdraw_ids,
        }
    }

    /// Combined planning helper for a sync cycle carrying both cleared keys and new arrivals.
    ///
    /// Processes withdrawals first, then arrivals, ensuring any identifier being freshly posted
    /// in this plan is not also listed in `withdraw_ids`.
    pub fn plan(
        &mut self,
        incoming: &[Notification],
        cleared_keys: &[String],
        has_remaining_unread: bool,
    ) -> DeliveryPlan {
        let effective_has_unread = has_remaining_unread || !incoming.is_empty();
        let withdrawal = self.plan_withdrawal(cleared_keys, effective_has_unread);
        let arrival = self.plan_arrival(incoming);

        let mut posted_ids: HashSet<String> = arrival
            .individual
            .iter()
            .map(Notification::composite_key)
            .collect();
        if let Some(batch) = &arrival.summary {
            posted_ids.insert(batch.notification_id.clone());
        }

        let mut withdraw_ids = Vec::new();
        let mut seen = HashSet::new();
        for id in withdrawal
            .withdraw_ids
            .into_iter()
            .chain(arrival.withdraw_ids)
        {
            if !posted_ids.contains(&id) && seen.insert(id.clone()) {
                withdraw_ids.push(id);
            }
        }

        DeliveryPlan {
            individual: arrival.individual,
            summary: arrival.summary,
            withdraw_ids,
        }
    }

    /// Key-only arrival and withdrawal planning sharing the exact burst threshold, deduplication,
    /// and batch-withdrawal rules of [`Self::plan`] without requiring full [`Notification`] payloads.
    pub fn plan_keys(
        &mut self,
        incoming_keys: &[String],
        cleared_keys: &[String],
        has_remaining_unread: bool,
    ) -> (Vec<String>, Option<CoalescedBatch>, Vec<String>) {
        let effective_has_unread = has_remaining_unread || !incoming_keys.is_empty();
        let withdrawal = self.plan_withdrawal(cleared_keys, effective_has_unread);

        let mut seen = HashSet::with_capacity(incoming_keys.len());
        let mut unique: Vec<String> = Vec::with_capacity(incoming_keys.len());
        for key in incoming_keys {
            if !key.is_empty() && seen.insert(key.clone()) {
                unique.push(key.clone());
            }
        }

        let (individual_keys, summary, arrival_withdraws) = if unique.is_empty() {
            (Vec::new(), None, Vec::new())
        } else if unique.len() <= self.max_individual {
            for key in &unique {
                self.active_batch_keys.remove(key);
                self.active_individual_keys.insert(key.clone());
            }
            (unique, None, Vec::new())
        } else {
            let mut w = Vec::new();
            for key in &unique {
                if self.active_individual_keys.remove(key) {
                    w.push(key.clone());
                }
            }
            self.active_batch_keys.clear();
            self.active_batch_keys.extend(unique.iter().cloned());
            let batch = CoalescedBatch {
                notification_id: self.batch_id.clone(),
                count: unique.len(),
                composite_keys: unique,
            };
            (Vec::new(), Some(batch), w)
        };

        let mut posted_ids: HashSet<String> = individual_keys.iter().cloned().collect();
        if let Some(batch) = &summary {
            posted_ids.insert(batch.notification_id.clone());
        }

        let mut withdraw_ids = Vec::new();
        let mut seen_w = HashSet::new();
        for id in withdrawal.withdraw_ids.into_iter().chain(arrival_withdraws) {
            if !posted_ids.contains(&id) && seen_w.insert(id.clone()) {
                withdraw_ids.push(id);
            }
        }

        (individual_keys, summary, withdraw_ids)
    }
}

#[cfg(test)]
mod tests {
    use chrono::Utc;
    use url::Url;

    use super::*;
    use crate::account::AccountId;
    use crate::forge::ForgeKind;
    use crate::notification::{
        ContainerKind, NotificationReason, Repository, RepositoryOwner, Subject, SubjectType,
        UserType,
    };

    fn mk_notif(id: &str) -> Notification {
        Notification {
            id: id.to_string(),
            account_id: AccountId::from_raw("github:github.com:1:pat"),
            forge: ForgeKind::GitHub,
            unread: true,
            updated_at: Utc::now(),
            reason: NotificationReason::Mention,
            subject: Subject::base(format!("Issue {id}"), SubjectType::Issue, None, None),
            repository: Repository {
                name: "repo".to_string(),
                full_name: "org/repo".to_string(),
                html_url: Url::parse("https://github.com/org/repo").expect("url"),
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

    #[test]
    fn posts_up_to_three_individually_and_coalesces_four_or_more() {
        let mut planner = BurstNotificationPlanner::new();
        assert_eq!(planner.max_individual(), MAX_INDIVIDUAL_NOTIFICATIONS);
        assert!(planner.plan_arrival(&[]).is_empty());

        let small = vec![mk_notif("1"), mk_notif("2"), mk_notif("3")];
        let plan_small = planner.plan_arrival(&small);
        assert_eq!(plan_small.individual.len(), 3);
        assert!(plan_small.summary.is_none());
        assert_eq!(plan_small.withdraw_ids.len(), 0);
        assert_eq!(planner.active_individual_keys().len(), 3);
        assert!(!planner.has_active_batch());

        // Burst of 4 coalesces into summary batch and withdraws any overlapping individual keys
        let burst = vec![mk_notif("2"), mk_notif("4"), mk_notif("5"), mk_notif("6")];
        let plan_burst = planner.plan_arrival(&burst);
        assert_eq!(plan_burst.individual.len(), 0);
        let summary = plan_burst.summary.expect("coalesced batch");
        assert_eq!(summary.notification_id, BATCH_NOTIFICATION_ID);
        assert_eq!(summary.count, 4);
        assert_eq!(summary.composite_keys.len(), 4);
        assert_eq!(plan_burst.withdraw_ids, vec![mk_notif("2").composite_key()]);
        assert!(planner.has_active_batch());
    }

    #[test]
    fn deduplicates_duplicate_arrivals_before_threshold_check() {
        let mut planner = BurstNotificationPlanner::new();
        let dupes = vec![mk_notif("1"), mk_notif("1"), mk_notif("2"), mk_notif("2")];
        let plan = planner.plan_arrival(&dupes);
        assert_eq!(plan.individual.len(), 2);
        assert!(plan.summary.is_none());
    }

    #[test]
    fn withdraws_batch_once_all_batch_keys_cleared_or_inbox_empty() {
        let mut planner = BurstNotificationPlanner::new();
        let burst = vec![mk_notif("1"), mk_notif("2"), mk_notif("3"), mk_notif("4")];
        let keys: Vec<String> = burst.iter().map(Notification::composite_key).collect();
        let _ = planner.plan_arrival(&burst);

        // Clearing 2 of 4 while unread remain keeps the summary banner alive
        let partial = planner.plan_withdrawal(&keys[..2], true);
        assert_eq!(partial.withdraw_ids, keys[..2]);
        assert!(planner.has_active_batch());

        // Clearing the final 2 withdraws both keys AND the batch notification ID
        let rest = planner.plan_withdrawal(&keys[2..], true);
        assert_eq!(
            rest.withdraw_ids,
            vec![
                keys[2].clone(),
                keys[3].clone(),
                BATCH_NOTIFICATION_ID.to_string(),
            ]
        );
        assert!(!planner.has_active_batch());
    }

    #[test]
    fn inbox_zero_withdraws_leftover_tracked_individuals_and_batch() {
        let mut planner = BurstNotificationPlanner::new();
        let _ = planner.plan_arrival(&[mk_notif("1"), mk_notif("2")]);
        let burst = vec![mk_notif("3"), mk_notif("4"), mk_notif("5"), mk_notif("6")];
        let _ = planner.plan_arrival(&burst);

        let cleared = planner.plan_withdrawal(&[mk_notif("3").composite_key()], false);
        assert!(
            cleared
                .withdraw_ids
                .contains(&mk_notif("1").composite_key())
        );
        assert!(
            cleared
                .withdraw_ids
                .contains(&mk_notif("2").composite_key())
        );
        assert!(
            cleared
                .withdraw_ids
                .contains(&mk_notif("3").composite_key())
        );
        assert!(
            cleared
                .withdraw_ids
                .contains(&BATCH_NOTIFICATION_ID.to_string())
        );
        assert!(planner.active_individual_keys().is_empty());
        assert!(!planner.has_active_batch());
    }

    #[test]
    fn combined_plan_never_withdraws_freshly_posted_notification() {
        let mut planner = BurstNotificationPlanner::new();
        let n1 = mk_notif("1");
        let n2 = mk_notif("2");
        let _ = planner.plan_arrival(&[n1.clone(), n2.clone()]);

        // n1 re-arrives (updated_at advanced) while n2 was cleared
        let combined = planner.plan(
            std::slice::from_ref(&n1),
            &[n1.composite_key(), n2.composite_key()],
            true,
        );
        assert_eq!(combined.individual.len(), 1);
        assert_eq!(combined.individual[0].id, "1");
        assert_eq!(combined.withdraw_ids, vec![n2.composite_key()]);
    }
}
