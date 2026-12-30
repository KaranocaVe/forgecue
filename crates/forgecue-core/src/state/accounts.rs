//! Enrolled account mutations (upsert, metadata refresh, delivery policy, removal, reordering).

use chrono::{DateTime, Utc};
use forgecue_models::{Account, AccountDeliveryPolicy, AccountId, StateEvent};

use super::reconcile::count_filtered;
use super::{AccountBucket, StateStore};

impl StateStore {
    /// Preview the `(position, credential_generation, existing_created_at, existing_delivery_policy)`
    /// that `upsert_account` will preserve/assign so SQLite can be persisted BEFORE mutating
    /// in-memory state without clobbering user delivery preferences or original `created_at`.
    pub fn preview_account_upsert(
        &self,
        account_id: &AccountId,
    ) -> (
        usize,
        u64,
        Option<DateTime<Utc>>,
        Option<AccountDeliveryPolicy>,
    ) {
        let g = self.read_state();
        let highest = g
            .highest_credential_generations
            .get(account_id)
            .copied()
            .unwrap_or(0);
        if let Some(existing) = g.accounts.iter().find(|a| &a.id == account_id) {
            (
                existing.position,
                existing.credential_generation.max(highest) + 1,
                Some(existing.created_at),
                existing.delivery_policy.clone(),
            )
        } else {
            let next_gen = g
                .credential_generations
                .get(account_id)
                .copied()
                .unwrap_or(0)
                .max(highest)
                + 1;
            (g.accounts.len(), next_gen, None, None)
        }
    }

    /// Preview the reordered account ID list if `account_id` is promoted to primary (index 0).
    pub fn preview_primary_order(&self, account_id: &AccountId) -> Option<Vec<AccountId>> {
        let g = self.read_state();
        let pos = g.accounts.iter().position(|a| &a.id == account_id)?;
        let mut ids: Vec<AccountId> = g.accounts.iter().map(|a| a.id.clone()).collect();
        let item = ids.remove(pos);
        ids.insert(0, item);
        Some(ids)
    }

    /// Add or re-authenticate an enrolled account (bumping `credential_generation` monotonically
    /// so any in-flight sync or action from a previous credential or removed account is discarded).
    pub fn upsert_account(&self, mut account: Account) -> Account {
        let mut g = self.write_state();
        let highest = g
            .highest_credential_generations
            .get(&account.id)
            .copied()
            .unwrap_or(0);
        if let Some(existing) = g.accounts.iter_mut().find(|a| a.id == account.id) {
            account.position = existing.position;
            account.credential_generation = existing.credential_generation.max(highest) + 1;
            account.created_at = existing.created_at;
            if existing.delivery_policy.is_some() {
                account
                    .delivery_policy
                    .clone_from(&existing.delivery_policy);
            }
            *existing = account.clone();
        } else {
            account.position = g.accounts.len();
            account.credential_generation = g
                .credential_generations
                .get(&account.id)
                .copied()
                .unwrap_or(0)
                .max(highest)
                + 1;
            g.accounts.push(account.clone());
        }
        g.credential_generations
            .insert(account.id.clone(), account.credential_generation);
        g.highest_credential_generations
            .insert(account.id.clone(), account.credential_generation);

        // Clear stale SSO warning or old errors for re-authenticated account
        if let Some(bucket) = g
            .account_notifications
            .iter_mut()
            .find(|b| b.account_id == account.id)
        {
            bucket.sso_required = false;
            bucket.error = None;
            bucket.transport_failure = false;
            bucket.hostname.clone_from(&account.hostname);
            bucket.account_login.clone_from(&account.user.login);
        } else {
            g.account_notifications.push(AccountBucket::empty(
                account.id.clone(),
                account.forge.clone(),
                account.hostname.clone(),
                account.user.login.clone(),
            ));
        }

        g.revision += 1;
        let _ = self.events_tx.send(StateEvent::AccountsChanged {
            revision: g.revision,
            account_ids: g.accounts.iter().map(|a| a.id.clone()).collect(),
        });
        account
    }

    /// Update non-credential account metadata (profile, version, scopes, `last_refreshed_at`)
    /// WITHOUT rotating `credential_generation` or clearing active SSO/error flags.
    pub fn update_account_metadata(&self, updated: Account) -> Option<Account> {
        let mut g = self.write_state();
        let existing = g.accounts.iter_mut().find(|a| a.id == updated.id)?;
        existing.user = updated.user;
        existing.platform = updated.platform;
        existing.version = updated.version;
        existing.scopes = updated.scopes;
        if updated.cli_identity.is_some() {
            existing.cli_identity = updated.cli_identity;
        }
        existing.last_refreshed_at = updated.last_refreshed_at;
        let stored = existing.clone();

        if let Some(bucket) = g
            .account_notifications
            .iter_mut()
            .find(|b| b.account_id == stored.id)
        {
            bucket.account_login.clone_from(&stored.user.login);
        }

        g.revision += 1;
        let _ = self.events_tx.send(StateEvent::AccountsChanged {
            revision: g.revision,
            account_ids: g.accounts.iter().map(|a| a.id.clone()).collect(),
        });
        Some(stored)
    }

    /// Update an account's stored hostname in-place (used during startup legacy URL secret
    /// migration) without rotating `credential_generation` or clearing sync state.
    pub(crate) fn update_account_hostname(&self, account_id: &AccountId, hostname: String) -> bool {
        let mut g = self.write_state();
        let Some(existing) = g.accounts.iter_mut().find(|a| &a.id == account_id) else {
            return false;
        };
        if existing.hostname == hostname {
            return false;
        }
        existing.hostname.clone_from(&hostname);
        if let Some(bucket) = g
            .account_notifications
            .iter_mut()
            .find(|b| &b.account_id == account_id)
        {
            bucket.hostname = hostname;
        }
        g.revision += 1;
        let _ = self.events_tx.send(StateEvent::AccountsChanged {
            revision: g.revision,
            account_ids: g.accounts.iter().map(|a| a.id.clone()).collect(),
        });
        true
    }

    /// Update an account's delivery & badge policy and notify subscribers.
    pub fn set_account_delivery_policy(
        &self,
        account_id: &AccountId,
        policy: Option<AccountDeliveryPolicy>,
    ) -> Option<Account> {
        let mut g = self.write_state();
        let existing = g.accounts.iter_mut().find(|a| &a.id == account_id)?;
        existing.delivery_policy = policy;
        let stored = existing.clone();

        g.revision += 1;
        let _ = self.events_tx.send(StateEvent::AccountsChanged {
            revision: g.revision,
            account_ids: g.accounts.iter().map(|a| a.id.clone()).collect(),
        });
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
        Some(stored)
    }

    /// Remove an account, clearing its active generation, notifications, failures, and local filters
    /// while preserving `highest_credential_generations` so immediate re-enrollment gets generation+1.
    pub fn remove_account(&self, account_id: &AccountId) -> bool {
        let mut g = self.write_state();
        let before = g.accounts.len();
        g.accounts.retain(|a| &a.id != account_id);
        if g.accounts.len() == before {
            return false;
        }
        for (idx, acct) in g.accounts.iter_mut().enumerate() {
            acct.position = idx;
        }
        g.credential_generations.remove(account_id);
        g.synced_accounts.remove(account_id);
        g.account_notifications
            .retain(|b| &b.account_id != account_id);
        g.local_account_filters.retain(|id| id != account_id);
        g.action_failures.retain(|(aid, _), _| aid != account_id);
        g.mutation_epochs.retain(|(aid, _), _| aid != account_id);
        g.carried_review_requests
            .retain(|(aid, _), _| aid != account_id);

        g.revision += 1;
        let rev1 = g.revision;
        let ids: Vec<AccountId> = g.accounts.iter().map(|a| a.id.clone()).collect();
        let _ = self.events_tx.send(StateEvent::AccountsChanged {
            revision: rev1,
            account_ids: ids,
        });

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
        true
    }

    /// Reorder accounts (e.g., promote an account to index 0 primary).
    pub fn set_primary_account(&self, account_id: &AccountId) -> Option<Vec<AccountId>> {
        let mut g = self.write_state();
        let pos = g.accounts.iter().position(|a| &a.id == account_id)?;
        let acct = g.accounts.remove(pos);
        g.accounts.insert(0, acct);
        for (idx, a) in g.accounts.iter_mut().enumerate() {
            a.position = idx;
        }
        if let Some(bpos) = g
            .account_notifications
            .iter()
            .position(|b| &b.account_id == account_id)
        {
            let bucket = g.account_notifications.remove(bpos);
            g.account_notifications.insert(0, bucket);
        }
        let ordered: Vec<AccountId> = g.accounts.iter().map(|a| a.id.clone()).collect();
        g.revision += 1;
        let _ = self.events_tx.send(StateEvent::AccountsChanged {
            revision: g.revision,
            account_ids: ordered.clone(),
        });
        Some(ordered)
    }
}
