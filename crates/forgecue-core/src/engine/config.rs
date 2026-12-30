//! Configuration loading/updating, RFC 7396 merge patching, Gitify import,
//! device-local account filters, and 3-level reset coordination.

use std::collections::HashSet;
use std::path::Path;
use std::sync::atomic::Ordering;

use forgecue_models::{AccountId, ConfigStatus, CoreError, ErrorKind, ForgeCueConfig};
use tracing::{debug, warn};

use super::{CoreEngine, LifecycleState, SchedulerWake};
use crate::config_service::ConfigCheckReport;
use crate::storage::Storage;

pub(super) fn classify_config_wake(
    old: &ForgeCueConfig,
    new: &ForgeCueConfig,
) -> Option<SchedulerWake> {
    let os = &old.settings;
    let ns = &new.settings;
    let scope_changed = os.participating != ns.participating
        || os.fetch_all_notifications != ns.fetch_all_notifications
        || os.fetch_read_notifications != ns.fetch_read_notifications
        || os.max_pages_per_sync != ns.max_pages_per_sync;
    let detailed_changed = os.detailed_notifications != ns.detailed_notifications;

    if scope_changed || (!os.detailed_notifications && ns.detailed_notifications) {
        Some(SchedulerWake::SyncForceOnce)
    } else if detailed_changed {
        Some(SchedulerWake::SyncNormal)
    } else if os.fetch_interval_ms != ns.fetch_interval_ms {
        Some(SchedulerWake::RescheduleOnly)
    } else {
        None
    }
}

impl CoreEngine {
    pub(super) fn notify_scheduler_for_config_change(
        &self,
        old: &ForgeCueConfig,
        new: &ForgeCueConfig,
    ) {
        if old.settings.fetch_interval_ms != new.settings.fetch_interval_ms {
            self.reschedule_all_poll_deadlines(new.settings.fetch_interval_ms);
        }
        if let Some(wake) = classify_config_wake(old, new) {
            self.wake_scheduler(wake);
        }
    }

    // ---- Configuration & 3-Level Reset (async disk I/O serialized via `config_lock`) ----

    pub fn config(&self) -> ForgeCueConfig {
        self.state.config()
    }

    pub fn config_status(&self) -> ConfigStatus {
        self.state.config_status()
    }

    pub fn config_path(&self) -> &Path {
        self.config_service.path()
    }

    pub fn config_check_strict(&self) -> ConfigCheckReport {
        self.config_service.check_strict()
    }

    pub async fn update_config(
        &self,
        config: &ForgeCueConfig,
    ) -> Result<ForgeCueConfig, CoreError> {
        self.ensure_not_shut_down()?;
        let _guard = self.config_lock.lock().await;
        self.ensure_not_shut_down()?;
        let old_cfg = self.state.config();
        let next = config.clone();
        let config_service = self.config_service.clone();
        let (normalized, status) = tokio::task::spawn_blocking(move || config_service.save(&next))
            .await
            .map_err(|e| CoreError::persistence(format!("config save task failed: {e}")))??;
        self.state.set_config(normalized.clone(), status);
        self.notify_scheduler_for_config_change(&old_cfg, &normalized);
        Ok(normalized)
    }

    /// Atomically read-modify-validate-persist configuration under a single async serialization lock
    /// (offloading blocking `fsync` to Tokio's blocking pool), eliminating lost-update races.
    pub async fn modify_config<F>(&self, mutate: F) -> Result<ForgeCueConfig, CoreError>
    where
        F: FnOnce(&mut ForgeCueConfig),
    {
        self.ensure_not_shut_down()?;
        let _guard = self.config_lock.lock().await;
        self.ensure_not_shut_down()?;
        let old_cfg = self.state.config();
        let mut next = old_cfg.clone();
        mutate(&mut next);
        let config_service = self.config_service.clone();
        let (normalized, status) = tokio::task::spawn_blocking(move || config_service.save(&next))
            .await
            .map_err(|e| CoreError::persistence(format!("config save task failed: {e}")))??;
        self.state.set_config(normalized.clone(), status);
        self.notify_scheduler_for_config_change(&old_cfg, &normalized);
        Ok(normalized)
    }

    /// Apply an RFC 7396 JSON Merge Patch asynchronously, preserving unknown forward-compatible
    /// keys on disk and validating before atomic persistence.
    pub async fn patch_config_json(&self, patch_json: &str) -> Result<ForgeCueConfig, CoreError> {
        self.ensure_not_shut_down()?;
        let _guard = self.config_lock.lock().await;
        self.ensure_not_shut_down()?;
        let old_cfg = self.state.config();
        let fallback_cfg = old_cfg.clone();
        let patch = patch_json.to_string();
        let config_service = self.config_service.clone();
        let (normalized, status) =
            tokio::task::spawn_blocking(move || config_service.patch_json(&patch, &fallback_cfg))
                .await
                .map_err(|e| CoreError::persistence(format!("config patch task failed: {e}")))??;
        self.state.set_config(normalized.clone(), status);
        self.notify_scheduler_for_config_change(&old_cfg, &normalized);
        Ok(normalized)
    }

    pub async fn reload_config(&self) -> (ForgeCueConfig, ConfigStatus) {
        if self.lifecycle_state() == LifecycleState::ShutDown {
            return (self.state.config(), self.state.config_status());
        }
        let _guard = self.config_lock.lock().await;
        if self.lifecycle_state() == LifecycleState::ShutDown {
            return (self.state.config(), self.state.config_status());
        }
        let old_cfg = self.state.config();
        let config_service = self.config_service.clone();
        let (cfg, status) = match tokio::task::spawn_blocking(move || config_service.load()).await {
            Ok(res) => res,
            Err(e) => {
                let status = ConfigStatus::new(
                    self.config_service.path().display().to_string(),
                    false,
                    true,
                    false,
                    Some(format!("config reload task failed: {e}")),
                );
                self.state.set_config_status(status.clone());
                return (old_cfg, status);
            }
        };
        if status.valid {
            self.state.set_config(cfg.clone(), status.clone());
            self.notify_scheduler_for_config_change(&old_cfg, &cfg);
        } else {
            // Surface broken/unreadable config file error to UI while keeping last valid config active
            self.state.set_config_status(status.clone());
        }
        (cfg, status)
    }

    pub fn local_account_filters(&self) -> Vec<AccountId> {
        self.state.local_account_filters()
    }

    /// Persist and apply device-local account filter IDs, filtering against currently enrolled
    /// active accounts (deduplicated, preserving order) so SQLite and `StateStore` never diverge.
    pub async fn set_local_account_filters(&self, ids: Vec<AccountId>) -> Result<(), CoreError> {
        self.ensure_not_shut_down()?;
        let _acct_guard = self.account_write_lock.lock().await;
        self.ensure_not_shut_down()?;
        let active: HashSet<AccountId> = self.state.accounts().into_iter().map(|a| a.id).collect();
        let mut seen = HashSet::with_capacity(ids.len());
        let sanitized: Vec<AccountId> = ids
            .into_iter()
            .filter(|id| active.contains(id) && seen.insert(id.clone()))
            .collect();
        let to_save = sanitized.clone();
        self.storage
            .run(move |s| s.save_local_account_filters(&to_save))
            .await?;
        self.state.set_local_account_filters(sanitized);
        Ok(())
    }

    pub async fn import_gitify_config(
        &self,
        gitify_config_path: &Path,
    ) -> Result<(ForgeCueConfig, Vec<String>), CoreError> {
        self.ensure_not_shut_down()?;
        let _guard = self.config_lock.lock().await;
        self.ensure_not_shut_down()?;
        let old_cfg = self.state.config();
        let path = gitify_config_path.to_path_buf();
        let config_service = self.config_service.clone();
        let (cfg, status, warnings) =
            tokio::task::spawn_blocking(move || config_service.import_gitify_file(&path))
                .await
                .map_err(|e| CoreError::persistence(format!("gitify import task failed: {e}")))??;
        self.state.set_config(cfg.clone(), status);
        self.notify_scheduler_for_config_change(&old_cfg, &cfg);
        Ok((cfg, warnings))
    }

    /// Level 1 Reset: resets preferences to defaults while keeping language, filters, and accounts.
    pub async fn reset_settings(&self) -> Result<ForgeCueConfig, CoreError> {
        self.modify_config(ForgeCueConfig::reset_settings_preserving_language_and_filters)
            .await
    }

    /// Level 2 Reset: resets `config.json` (settings, language, portable filters); keeps accounts.
    pub async fn reset_config_file(&self) -> Result<ForgeCueConfig, CoreError> {
        self.ensure_not_shut_down()?;
        let _guard = self.config_lock.lock().await;
        self.ensure_not_shut_down()?;
        let old_cfg = self.state.config();
        let config_service = self.config_service.clone();
        let (cfg, status) = tokio::task::spawn_blocking(move || config_service.reset_file())
            .await
            .map_err(|e| CoreError::persistence(format!("config reset task failed: {e}")))??;
        self.state.set_config(cfg.clone(), status);
        self.notify_scheduler_for_config_change(&old_cfg, &cfg);
        Ok(cfg)
    }

    /// Level 3 Full Reset: signs out all accounts, deletes secrets (including tokenized URLs),
    /// wipes SQLite, bumps monotonic `reset_epoch`, and resets writable configuration.
    pub async fn full_reset(&self) -> Result<(), CoreError> {
        self.ensure_not_shut_down()?;
        let _acct_guard = self.account_write_lock.lock().await;
        self.ensure_not_shut_down()?;

        let accounts = self.state.accounts();
        let account_ids: Vec<AccountId> = accounts.iter().map(|a| a.id.clone()).collect();

        // Strict lock hierarchy: `account_write_lock` -> ALL per-account persistence mutexes
        // acquired in deterministic ascending `AccountId` order (deadlock-free!), guaranteeing
        // no overlapping sync/action SQLite write can race with `clear_all_data()`.
        {
            let _persist_guards = self.persistence_locks.lock_all_sorted(&account_ids).await;

            for acct in &accounts {
                if let Some(key) = acct.credential_key()
                    && let Err(err) = self.credentials.delete_secret(&key).await
                {
                    warn!(account = %acct.id, error = %err, "failed to delete credential during full_reset");
                }
                if forgecue_models::has_http_scheme_ignore_ascii_case(&acct.hostname)
                    || acct.has_isolated_url_secret()
                {
                    let url_key = acct.url_credential_key();
                    if let Err(err) = self.credentials.delete_secret(&url_key).await
                        && err.kind != ErrorKind::CredentialStoreUnavailable
                    {
                        warn!(account = %acct.id, error = %err, "failed to delete secret URL during full_reset");
                    }
                }
            }

            self.storage.run(Storage::clear_all_data).await?;
            let new_epoch = self.state.clear_all();
            self.reset_epoch.store(new_epoch, Ordering::Release);

            {
                let mut p = self.lock_power();
                p.server_poll_intervals.clear();
                p.last_poll_at.clear();
                p.next_poll_at.clear();
                p.recovering_since = None;
                p.last_wake_at = None;
                p.last_enrichment_invalidation = Some(self.clock.now());
                p.pending_wake = None;
            }
            {
                let mut inflight = self.lock_in_flight_syncs();
                for entry in inflight.values_mut() {
                    entry.pending_force = false;
                }
            }
        }

        self.persistence_locks.prune_all_unreferenced();

        // Offload blocking filesystem `fsync` + atomic rename to Tokio blocking pool,
        // updating StateStore WHILE `config_lock` is held to prevent out-of-order overwrites.
        let _cfg_guard = self.config_lock.lock().await;
        let config_service = self.config_service.clone();
        match tokio::task::spawn_blocking(move || config_service.reset_file())
            .await
            .map_err(|e| CoreError::persistence(format!("config reset task failed: {e}")))?
        {
            Ok((cfg, status)) => {
                self.state.set_config(cfg, status);
                Ok(())
            }
            Err(err) if err.kind == ErrorKind::ConfigReadOnly => {
                debug!("full_reset preserved read-only configuration file");
                Ok(())
            }
            Err(err) => Err(err),
        }
    }
}

#[cfg(test)]
mod tests {
    use forgecue_models::{Language, SearchToken, Theme};

    use super::*;

    #[test]
    fn classify_config_wake_distinguishes_ui_interval_and_fetch_changes() {
        let base = ForgeCueConfig::default();

        // Purely UI, platform, portable filter, and action-only changes never wake the scheduler.
        let mut ui_only = base.clone();
        ui_only.ui.language = Some(Language::ZhHans);
        ui_only.ui.theme = Theme::Dark;
        ui_only.ui.wrap_notification_title = true;
        ui_only.platform.notification_volume = 50;
        ui_only.platform.show_notifications_count_in_tray = false;
        ui_only.filters.hide_bots = true;
        ui_only
            .filters
            .include_search_tokens
            .push(SearchToken::parse("org:acme").expect("token"));
        ui_only.settings.delay_notification_state = true;
        ui_only.settings.mark_as_done_on_open = true;
        assert_eq!(classify_config_wake(&base, &ui_only), None);

        // Changing only fetch_interval_ms reschedules without forcing an immediate sync.
        let mut interval_only = base.clone();
        interval_only.settings.fetch_interval_ms = 180_000;
        assert_eq!(
            classify_config_wake(&base, &interval_only),
            Some(SchedulerWake::RescheduleOnly)
        );

        // Disabling detailed_notifications alone triggers a normal conditional sync.
        let mut detailed_off = base.clone();
        detailed_off.settings.detailed_notifications = false;
        assert_eq!(
            classify_config_wake(&base, &detailed_off),
            Some(SchedulerWake::SyncNormal)
        );

        // Enabling detailed_notifications (false -> true) forces ETag bypass once to enrich.
        assert_eq!(
            classify_config_wake(&detailed_off, &base),
            Some(SchedulerWake::SyncForceOnce)
        );

        // Sync scope changes always force ETag bypass once so cached lists stay consistent.
        let mut participating = base.clone();
        participating.settings.participating = true;
        assert_eq!(
            classify_config_wake(&base, &participating),
            Some(SchedulerWake::SyncForceOnce)
        );

        let mut fetch_all = base.clone();
        fetch_all.settings.fetch_all_notifications = false;
        assert_eq!(
            classify_config_wake(&base, &fetch_all),
            Some(SchedulerWake::SyncForceOnce)
        );

        let mut fetch_read = base.clone();
        fetch_read.settings.fetch_read_notifications = true;
        assert_eq!(
            classify_config_wake(&base, &fetch_read),
            Some(SchedulerWake::SyncForceOnce)
        );

        let mut max_pages = base.clone();
        max_pages.settings.max_pages_per_sync = 5;
        assert_eq!(
            classify_config_wake(&base, &max_pages),
            Some(SchedulerWake::SyncForceOnce)
        );

        // Coalescing priority ordering: SyncForceOnce > SyncNormal > RescheduleOnly.
        assert!(SchedulerWake::SyncForceOnce > SchedulerWake::SyncNormal);
        assert!(SchedulerWake::SyncNormal > SchedulerWake::RescheduleOnly);
    }
}
