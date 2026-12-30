//! Sync commits, 304 Not Modified reconciliation, and generation/epoch-guarded action outcomes.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use chrono::{DateTime, Utc};
use forgecue_models::{
    Account, AccountId, AccountNotifications, ActionFailure, ErrorInfo, InboxStatusInput,
    Notification, NotificationActionKind, StateEvent, derive_global_error_from_refs,
    derive_inbox_status_from_refs, matches_base_filters_with_providers, matches_detailed_filters,
};

use super::reconcile::{
    apply_local_watermarks, count_filtered, diff_bucket_cleared_keys,
    diff_bucket_new_notifications, reconcile_incoming_notifications, stabilize_buckets,
};
use super::{AccountBucket, InnerState, StateStore, status_refs};
use crate::storage::LocalWatermark;

/// Minimal SQLite mutation delta emitted by [`StateStore::apply_action_succeeded`] so single-item
/// read/done actions run targeted `UPDATE` / `DELETE` queries instead of full-account rewrites.
#[derive(Debug, Clone)]
pub(crate) enum ActionSqlDelta {
    /// Notifications removed from the account's active cached list.
    DeleteIds(Vec<String>),
    /// Notifications whose `unread` state changed in place (kept visible in cache).
    MarkRead(Vec<Notification>),
}

impl StateStore {
    /// Check whether `(account_id, expected_generation, expected_reset_epoch)` is still active.
    pub fn is_generation_current(
        &self,
        account_id: &AccountId,
        expected_generation: u64,
        expected_reset_epoch: u64,
    ) -> bool {
        let g = self.read_state();
        g.reset_epoch == expected_reset_epoch
            && g.credential_generations.get(account_id) == Some(&expected_generation)
    }

    /// Commit a failed sync attempt for an account WITHOUT wiping its cached notifications.
    ///
    /// Preserves offline/stale inbox readability during transient errors and prevents false
    /// `NotificationsCleared` / recovery `NewNotificationsArrived` alert storms.
    #[allow(clippy::too_many_arguments)]
    pub fn commit_account_error(
        &self,
        expected_generation: u64,
        expected_reset_epoch: u64,
        account_id: &AccountId,
        error: ErrorInfo,
        sso_required: bool,
        transport_failure: bool,
        synced_at: DateTime<Utc>,
    ) -> bool {
        let mut g = self.write_state();
        if g.reset_epoch != expected_reset_epoch {
            return false;
        }
        if g.credential_generations.get(account_id) != Some(&expected_generation) {
            return false;
        }

        if let Some(slot) = g
            .account_notifications
            .iter_mut()
            .find(|b| &b.account_id == account_id)
        {
            slot.error = Some(error);
            slot.sso_required = sso_required;
            slot.transport_failure = transport_failure;
            slot.synced_at = Some(synced_at);
        } else {
            return false;
        }

        g.revision += 1;
        let status = derive_inbox_status_from_refs(
            InboxStatusInput {
                is_online: g.is_online,
                is_loading: g.is_loading,
                is_paused: g.is_paused,
                is_recovering: g.is_recovering,
            },
            status_refs(&g.account_notifications),
        );
        let global_error =
            derive_global_error_from_refs(status, status_refs(&g.account_notifications));
        let _ = self.events_tx.send(StateEvent::StatusChanged {
            revision: g.revision,
            status,
            is_online: g.is_online,
            is_paused: g.is_paused,
            global_error,
        });
        true
    }

    /// Commit synchronized results for one account if and only if its `credential_generation`
    /// and `reset_epoch` still match. Any thread mutated locally AFTER `sync_started_mutation_seq`
    /// is protected from being overwritten/resurrected by the stale sync payload.
    ///
    /// Returns `Some(final_notifications)` (shared `Arc`) if committed, or `None` if discarded.
    pub fn commit_account_sync(
        &self,
        expected_generation: u64,
        expected_reset_epoch: u64,
        sync_started_mutation_seq: u64,
        mut incoming: AccountNotifications,
    ) -> Option<Arc<Vec<Notification>>> {
        let mut g = self.write_state();

        // 1. Guard: reset epoch matches, account still exists & credential generation matches!
        if g.reset_epoch != expected_reset_epoch {
            return None;
        }
        if g.credential_generations.get(&incoming.account_id) != Some(&expected_generation) {
            return None;
        }

        // O(1) Arc bump for the single target account's prior notifications (zero clones!)
        let prev_notifs: Option<Arc<Vec<Notification>>> = g
            .account_notifications
            .iter()
            .find(|b| b.account_id == incoming.account_id)
            .map(|b| Arc::clone(&b.notifications));

        // 2. Reconcile deduplication, carried review requests, and local mutation epochs
        if incoming.error.is_none() {
            let InnerState {
                ref mut mutation_epochs,
                ref mut carried_review_requests,
                ..
            } = *g;
            incoming.notifications = reconcile_incoming_notifications(
                &incoming.account_id,
                incoming.notifications,
                prev_notifs.as_deref().map(Vec::as_slice),
                sync_started_mutation_seq,
                mutation_epochs,
                carried_review_requests,
            );
        }

        // 3. Replace bucket in account order
        let target_account_id = incoming.account_id.clone();
        let incoming_bucket = AccountBucket::from_account_notifications(incoming);
        if let Some(slot) = g
            .account_notifications
            .iter_mut()
            .find(|b| b.account_id == target_account_id)
        {
            *slot = incoming_bucket;
        } else {
            g.account_notifications.push(incoming_bucket);
        }

        let group_by = g.config.ui.group_by;
        let providers = Arc::clone(&g.provider_descriptors);
        let prov_ref = (!providers.is_empty()).then_some(&*providers);
        stabilize_buckets(&mut g.account_notifications, group_by, prov_ref);

        // Prune action failures for threads no longer live on this account
        {
            let InnerState {
                ref account_notifications,
                ref mut action_failures,
                ..
            } = *g;
            let live_ids: HashSet<&str> = account_notifications
                .iter()
                .find(|b| b.account_id == target_account_id)
                .map(|b| b.notifications.iter().map(|n| n.id.as_str()).collect())
                .unwrap_or_default();
            action_failures.retain(|(aid, nid), _| {
                aid != &target_account_id || live_ids.contains(nid.as_str())
            });
        }

        let (new_notifs, synced_at, had_no_error) = g
            .account_notifications
            .iter()
            .find(|b| b.account_id == target_account_id)
            .map_or_else(
                || (Arc::new(Vec::new()), Utc::now(), false),
                |b| {
                    (
                        Arc::clone(&b.notifications),
                        b.synced_at.unwrap_or_else(Utc::now),
                        b.error.is_none(),
                    )
                },
            );
        g.last_sync_at = Some(synced_at);

        // Per-account initial sync alert suppression
        let suppress_initial = !g.synced_accounts.contains(&target_account_id);
        if had_no_error {
            g.synced_accounts.insert(target_account_id.clone());
        }

        let prev_slice = prev_notifs.as_deref().map_or(&[][..], Vec::as_slice);
        let next_slice = new_notifs.as_slice();
        let raw_new = diff_bucket_new_notifications(prev_slice, next_slice, suppress_initial);
        let delivery_policy = g
            .accounts
            .iter()
            .find(|a| a.id == target_account_id)
            .map(Account::effective_delivery_policy)
            .unwrap_or_default();
        let filtered_new: Vec<Notification> = if delivery_policy.notify_os {
            raw_new
                .into_iter()
                .filter(|n| {
                    matches_base_filters_with_providers(n, &g.config.filters, prov_ref)
                        && matches_detailed_filters(
                            n,
                            &g.config.filters,
                            g.config.settings.detailed_notifications,
                        )
                        && delivery_policy.min_notify_urgency.is_none_or(|min_u| {
                            n.effective_urgency_with_providers(prov_ref) >= min_u
                        })
                })
                .collect()
        } else {
            Vec::new()
        };
        let cleared_keys = diff_bucket_cleared_keys(prev_slice, next_slice);

        let (total_count, unread_count) = count_filtered(
            &g.account_notifications,
            &g.local_account_filters,
            &g.config,
            prov_ref,
        );
        g.revision += 1;
        let _ = self.events_tx.send(StateEvent::NotificationsUpdated {
            revision: g.revision,
            account_id: Some(target_account_id),
            total_count,
            unread_count,
        });
        if !filtered_new.is_empty() {
            g.revision += 1;
            let _ = self.events_tx.send(StateEvent::NewNotificationsArrived {
                revision: g.revision,
                notifications: filtered_new,
            });
        }
        if !cleared_keys.is_empty() {
            g.revision += 1;
            let _ = self.events_tx.send(StateEvent::NotificationsCleared {
                revision: g.revision,
                composite_keys: cleared_keys,
            });
        }

        Some(new_notifs)
    }

    /// Record a successful `304 Not Modified` poll for an account: clears any transient error
    /// state, updates `synced_at` / `last_sync_at`, re-applies any local watermarks, prunes
    /// settled delayed read/done rows on server-owned providers when `fetch_read_notifications` is
    /// `false`, and returns `Some(updated_notifications)` when the cached notification list changed
    /// and needs SQLite persistence.
    pub fn commit_account_not_modified(
        &self,
        expected_generation: u64,
        expected_reset_epoch: u64,
        sync_start_mutation_seq: u64,
        account_id: &AccountId,
        synced_at: DateTime<Utc>,
        watermarks: &HashMap<String, LocalWatermark>,
    ) -> Option<Arc<Vec<Notification>>> {
        let mut g = self.write_state();
        if g.reset_epoch != expected_reset_epoch {
            return None;
        }
        if g.credential_generations.get(account_id) != Some(&expected_generation) {
            return None;
        }

        let fetch_read = g.config.settings.fetch_read_notifications;
        let mut error_cleared = false;
        let mut list_changed = false;
        let mut cleared_keys = Vec::new();
        let mut persisted_list = None;

        {
            let InnerState {
                ref mut account_notifications,
                ref mut mutation_epochs,
                ref mut carried_review_requests,
                ref mut action_failures,
                ..
            } = *g;
            if let Some(slot) = account_notifications
                .iter_mut()
                .find(|b| &b.account_id == account_id)
            {
                if slot.error.is_some() || slot.transport_failure {
                    slot.error = None;
                    slot.transport_failure = false;
                    error_cleared = true;
                }
                slot.synced_at = Some(synced_at);

                if !watermarks.is_empty() && !slot.notifications.is_empty() {
                    let prev_arc = Arc::clone(&slot.notifications);
                    let next = apply_local_watermarks((*prev_arc).clone(), watermarks, fetch_read);
                    if next != *prev_arc {
                        let next_unread: HashSet<&str> = next
                            .iter()
                            .filter(|n| n.unread)
                            .map(|n| n.id.as_str())
                            .collect();
                        cleared_keys = prev_arc
                            .iter()
                            .filter(|n| n.unread && !next_unread.contains(n.id.as_str()))
                            .map(Notification::composite_key)
                            .collect();
                        let next_arc = Arc::new(next);
                        slot.notifications = Arc::clone(&next_arc);
                        list_changed = true;
                        persisted_list = Some(next_arc);
                    }
                } else if watermarks.is_empty() && !fetch_read && !slot.notifications.is_empty() {
                    let needs_prune = slot.notifications.iter().any(|n| {
                        !n.unread
                            && mutation_epochs
                                .get(&(account_id.clone(), n.id.clone()))
                                .is_none_or(|&ep| ep <= sync_start_mutation_seq)
                    });
                    if needs_prune {
                        let list = Arc::make_mut(&mut slot.notifications);
                        list.retain(|n| {
                            n.unread
                                || mutation_epochs
                                    .get(&(account_id.clone(), n.id.clone()))
                                    .is_some_and(|&ep| ep > sync_start_mutation_seq)
                        });
                        list_changed = true;
                        persisted_list = Some(Arc::clone(&slot.notifications));
                    }
                }

                if list_changed {
                    let live_ids: HashSet<&str> =
                        slot.notifications.iter().map(|n| n.id.as_str()).collect();
                    carried_review_requests.retain(|(aid, nid), _| {
                        aid != account_id || live_ids.contains(nid.as_str())
                    });
                    mutation_epochs.retain(|(aid, nid), &mut ep| {
                        aid != account_id
                            || ep > sync_start_mutation_seq
                            || live_ids.contains(nid.as_str())
                    });
                    action_failures.retain(|(aid, nid), _| {
                        aid != account_id || live_ids.contains(nid.as_str())
                    });
                }
            }
        }

        g.last_sync_at = Some(synced_at);
        g.synced_accounts.insert(account_id.clone());

        if error_cleared || list_changed {
            let group_by = g.config.ui.group_by;
            let providers = Arc::clone(&g.provider_descriptors);
            let prov_ref = (!providers.is_empty()).then_some(&*providers);
            stabilize_buckets(&mut g.account_notifications, group_by, prov_ref);
            // Refresh persisted_list handle after stabilization updates `order` fields.
            if list_changed
                && let Some(slot) = g
                    .account_notifications
                    .iter()
                    .find(|b| &b.account_id == account_id)
            {
                persisted_list = Some(Arc::clone(&slot.notifications));
            }
            let (total_count, unread_count) = count_filtered(
                &g.account_notifications,
                &g.local_account_filters,
                &g.config,
                prov_ref,
            );
            g.revision += 1;
            let _ = self.events_tx.send(StateEvent::NotificationsUpdated {
                revision: g.revision,
                account_id: Some(account_id.clone()),
                total_count,
                unread_count,
            });
            if !cleared_keys.is_empty() {
                g.revision += 1;
                let _ = self.events_tx.send(StateEvent::NotificationsCleared {
                    revision: g.revision,
                    composite_keys: cleared_keys,
                });
            }
        }
        persisted_list
    }

    /// Apply a completed local notification action (read / done / resolve / unsubscribe) respecting
    /// `delay_notification_state` and `fetch_read_notifications`, advancing per-thread mutation
    /// epochs ONLY if `expected_generation` and `expected_reset_epoch` still match.
    pub(crate) fn apply_action_succeeded(
        &self,
        account_id: &AccountId,
        expected_generation: u64,
        expected_reset_epoch: u64,
        notification_ids: &[String],
        action: NotificationActionKind,
    ) -> Option<ActionSqlDelta> {
        let mut g = self.write_state();
        if g.reset_epoch != expected_reset_epoch {
            return None;
        }
        if g.credential_generations.get(account_id) != Some(&expected_generation) {
            return None;
        }

        // Done/resolved notifications leave the inbox even when `fetch_read_notifications == true`,
        // unless `delay_notification_state` keeps rows visible until next poll.
        let remove_from_list = !g.config.settings.delay_notification_state
            && (!g.config.settings.fetch_read_notifications
                || matches!(
                    action,
                    NotificationActionKind::MarkAsDone | NotificationActionKind::Resolve
                ));

        g.global_mutation_seq += 1;
        let epoch = g.global_mutation_seq;
        let target_set: HashSet<&str> = notification_ids.iter().map(String::as_str).collect();
        let mut cleared_keys = Vec::with_capacity(notification_ids.len());

        for nid in notification_ids {
            let key = (account_id.clone(), nid.clone());
            g.mutation_epochs.insert(key.clone(), epoch);
            g.action_failures.remove(&key);
            cleared_keys.push(format!("{}:{nid}", account_id.as_str()));
        }

        let mut delta = if remove_from_list {
            ActionSqlDelta::DeleteIds(Vec::new())
        } else {
            ActionSqlDelta::MarkRead(Vec::new())
        };

        if let Some(bucket) = g
            .account_notifications
            .iter_mut()
            .find(|b| &b.account_id == account_id)
        {
            if remove_from_list {
                let removed: Vec<String> = bucket
                    .notifications
                    .iter()
                    .filter(|n| target_set.contains(n.id.as_str()))
                    .map(|n| n.id.clone())
                    .collect();
                if !removed.is_empty() {
                    Arc::make_mut(&mut bucket.notifications)
                        .retain(|n| !target_set.contains(n.id.as_str()));
                }
                delta = ActionSqlDelta::DeleteIds(removed);
            } else {
                let has_target = bucket
                    .notifications
                    .iter()
                    .any(|n| target_set.contains(n.id.as_str()));
                let mut updated = Vec::new();
                if has_target {
                    for n in Arc::make_mut(&mut bucket.notifications) {
                        if target_set.contains(n.id.as_str()) {
                            n.unread = false;
                            updated.push(n.clone());
                        }
                    }
                }
                delta = ActionSqlDelta::MarkRead(updated);
            }
        }

        let prov_ref = (!g.provider_descriptors.is_empty()).then_some(&*g.provider_descriptors);
        let (total_count, unread_count) = count_filtered(
            &g.account_notifications,
            &g.local_account_filters,
            &g.config,
            prov_ref,
        );
        g.revision += 1;
        let _ = self.events_tx.send(StateEvent::NotificationsUpdated {
            revision: g.revision,
            account_id: Some(account_id.clone()),
            total_count,
            unread_count,
        });
        if !cleared_keys.is_empty() {
            g.revision += 1;
            let _ = self.events_tx.send(StateEvent::NotificationsCleared {
                revision: g.revision,
                composite_keys: cleared_keys,
            });
        }
        Some(delta)
    }

    /// Record a failed notification action for hover/CLI error reporting ONLY if
    /// `expected_generation` and `expected_reset_epoch` still match.
    pub fn record_action_failure(
        &self,
        account_id: &AccountId,
        expected_generation: u64,
        expected_reset_epoch: u64,
        notification_id: &str,
        action: NotificationActionKind,
        error: ErrorInfo,
    ) -> bool {
        let mut g = self.write_state();
        if g.reset_epoch != expected_reset_epoch {
            return false;
        }
        if g.credential_generations.get(account_id) != Some(&expected_generation) {
            return false;
        }
        let failure = ActionFailure::new(account_id.as_str(), notification_id, action, error);
        g.action_failures.insert(
            (account_id.clone(), notification_id.to_string()),
            failure.clone(),
        );
        g.revision += 1;
        let _ = self.events_tx.send(StateEvent::ActionFailed {
            revision: g.revision,
            failure,
        });
        true
    }
}
