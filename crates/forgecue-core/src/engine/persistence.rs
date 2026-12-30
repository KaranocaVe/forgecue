//! Per-account SQLite persistence lock registry enforcing deadlock-free lock ordering.
//!
//! # Lock Hierarchy
//!
//! Whenever multiple locks are held simultaneously inside [`super::CoreEngine`], they MUST be
//! acquired in the following strict order:
//!
//! 1. `lifecycle_lock` (`start` / `shutdown`)
//! 2. `account_write_lock` (account enrollment, removal, reorder, local account filters,
//!    legacy URL secret migration, `full_reset`)
//! 3. `AccountPersistenceLocks` per-account mutexes — single-account writes acquire one lock via
//!    [`AccountPersistenceLocks::lock_for`]; multi-account operations such as `full_reset` MUST
//!    acquire all locks in deterministic ascending [`AccountId`] order via
//!    [`AccountPersistenceLocks::lock_all_sorted`]
//! 4. `config_lock` (config load, save, merge-patch, import, and reset)
//! 5. Short-lived leaf `std::sync::Mutex` / `RwLock` guards (`StateStore`, `power`,
//!    `in_flight_syncs`, and this registry's internal map) — NEVER held across `.await` points.

use std::collections::HashMap;
use std::sync::{Arc, Mutex as StdMutex};

use forgecue_models::AccountId;
use tokio::sync::{Mutex, OwnedMutexGuard};

/// Registry of per-account async SQLite persistence mutexes with deterministic deadlock-free
/// multi-account lock acquisition and safe refcount-guarded pruning.
#[derive(Default)]
pub(super) struct AccountPersistenceLocks {
    locks: StdMutex<HashMap<AccountId, Arc<Mutex<()>>>>,
}

impl AccountPersistenceLocks {
    pub(super) fn new() -> Self {
        Self::default()
    }

    /// Return (or lazily create) the async persistence mutex for `account_id`.
    pub(super) fn lock_for(&self, account_id: &AccountId) -> Arc<Mutex<()>> {
        let mut map = self
            .locks
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        Arc::clone(
            map.entry(account_id.clone())
                .or_insert_with(|| Arc::new(Mutex::new(()))),
        )
    }

    /// Acquire every currently tracked per-account persistence mutex — plus any additional
    /// `account_ids` — in deterministic ascending [`AccountId`] order.
    ///
    /// Guarantees deadlock-freedom when serializing `full_reset()` against concurrent per-account
    /// sync or action SQLite writes.
    pub(super) async fn lock_all_sorted(
        &self,
        account_ids: &[AccountId],
    ) -> Vec<OwnedMutexGuard<()>> {
        let mut entries: Vec<(AccountId, Arc<Mutex<()>>)> = {
            let mut map = self
                .locks
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            for id in account_ids {
                map.entry(id.clone())
                    .or_insert_with(|| Arc::new(Mutex::new(())));
            }
            map.iter()
                .map(|(id, lock)| (id.clone(), Arc::clone(lock)))
                .collect()
        };
        entries.sort_by(|(a, _), (b, _)| a.cmp(b));

        let mut guards = Vec::with_capacity(entries.len());
        for (_, lock) in entries {
            guards.push(lock.lock_owned().await);
        }
        guards
    }

    /// Remove the entry for `account_id` only if no external task still holds a handle to it.
    pub(super) fn prune_if_unreferenced(&self, account_id: &AccountId) {
        let mut map = self
            .locks
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if map
            .get(account_id)
            .is_some_and(|lock| Arc::strong_count(lock) == 1)
        {
            map.remove(account_id);
        }
    }

    /// Remove all entries with no external `Arc` references; never drops an entry still held by
    /// an in-flight sync or action task.
    pub(super) fn prune_all_unreferenced(&self) {
        let mut map = self
            .locks
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        map.retain(|_, lock| Arc::strong_count(lock) > 1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn lock_all_sorted_and_refcount_pruning_preserve_in_use_entries() {
        let reg = AccountPersistenceLocks::new();
        let a = AccountId::from_raw("github:github.com:a:pat");
        let b = AccountId::from_raw("github:github.com:b:pat");

        let held_a = reg.lock_for(&a);
        let guards = reg.lock_all_sorted(&[b.clone(), a.clone()]).await;
        assert_eq!(guards.len(), 2);
        drop(guards);

        // `held_a` keeps `a` alive (strong_count = 2), while `b` has no external handle and prunes.
        reg.prune_all_unreferenced();
        {
            let map = reg.locks.lock().expect("lock");
            assert!(map.contains_key(&a));
            assert!(!map.contains_key(&b));
        }

        drop(held_a);
        reg.prune_if_unreferenced(&a);
        assert!(reg.locks.lock().expect("lock").is_empty());
    }
}
