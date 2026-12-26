//! Notification mutations (read, done, resolve, unsubscribe, bulk repo/all) and URL resolution/open.

use std::sync::Arc;
use std::time::Duration;

use chrono::{DateTime, Utc};
use forgecue_adapters::{ActionOutcome, UrlResolveIntent};
use forgecue_models::{
    AccountId, CoreError, DoneSemantics, ErrorKind, Notification, NotificationActionKind,
    ReadStateOwnership,
};
use tokio_util::sync::CancellationToken;
use tracing::warn;
use url::Url;

use super::{BulkActionReport, CoreEngine};
use crate::storage::LocalWatermarkUpdate;

fn is_item_local_read_only(notification: &Notification) -> bool {
    notification
        .forge_metadata
        .as_ref()
        .and_then(|m| m.get("local_read_only"))
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false)
}

impl CoreEngine {
    /// Mark one or more notifications for an account as read with per-item partial settlement.
    pub async fn mark_as_read(
        &self,
        account_id: &AccountId,
        notification_ids: &[String],
        cancel: Option<&CancellationToken>,
    ) -> Result<BulkActionReport, CoreError> {
        self.ensure_not_shut_down()?;
        let c = self.scoped_cancel(cancel);
        if c.token().is_cancelled() {
            return Err(CoreError::cancelled());
        }
        if notification_ids.is_empty() {
            return Ok(BulkActionReport {
                succeeded_ids: Vec::new(),
                failed: Vec::new(),
            });
        }
        let account = self
            .state
            .find_account(account_id)
            .ok_or_else(|| CoreError::not_found(format!("account '{account_id}' not found")))?;
        let caps = self.capabilities_for(&account);
        let now = self.clock.now();

        let mut local_updates: Vec<LocalWatermarkUpdate> = Vec::new();
        let mut local_outcomes: Vec<ActionOutcome> = Vec::new();
        let mut remote_notifications: Vec<Notification> = Vec::new();
        let mut remote_unmatched_ids: Vec<String> = Vec::new();

        for id in notification_ids {
            let cached = self.state.find_notification(account_id, id);
            let local_only = caps.read_state_ownership == ReadStateOwnership::LocalWatermark
                || cached.as_ref().is_some_and(is_item_local_read_only);
            if local_only {
                let ts = cached.as_ref().map_or(now, |n| n.updated_at);
                local_updates.push(LocalWatermarkUpdate {
                    notification_id: id.clone(),
                    read_updated_at: Some(ts),
                    dismissed_updated_at: None,
                });
                local_outcomes.push(ActionOutcome {
                    notification_id: id.clone(),
                    result: Ok(()),
                });
            } else if let Some(n) = cached {
                remote_notifications.push(n);
            } else {
                remote_unmatched_ids.push(id.clone());
            }
        }

        let has_remote = !remote_notifications.is_empty() || !remote_unmatched_ids.is_empty();
        // Resolve auth and adapter BEFORE writing any SQLite local watermarks on mixed batches
        // so an auth failure never leaves partial local watermark writes behind.
        let remote_ctx = if has_remote {
            if c.token().is_cancelled() {
                return Err(CoreError::cancelled());
            }
            let auth = self.resolve_account_auth(&account).await?;
            let adapter = self.registry.get(&account.forge)?;
            Some((auth, adapter))
        } else {
            None
        };

        if !local_updates.is_empty() {
            if c.token().is_cancelled() {
                return Err(CoreError::cancelled());
            }
            let aid = account_id.clone();
            self.storage
                .run(move |s| s.upsert_local_watermarks(&aid, &local_updates, now))
                .await?;
        }

        let mut outcomes = local_outcomes;
        if let Some((auth, adapter)) = remote_ctx {
            if c.token().is_cancelled() {
                return self
                    .reconcile_action_outcomes(
                        account_id,
                        NotificationActionKind::MarkAsRead,
                        outcomes,
                        true,
                    )
                    .await;
            }

            if !remote_notifications.is_empty() {
                outcomes.extend(
                    adapter
                        .mark_notifications_read(&account, &auth, &remote_notifications, c.token())
                        .await,
                );
            }
            if !remote_unmatched_ids.is_empty() && !c.token().is_cancelled() {
                outcomes.extend(
                    adapter
                        .mark_as_read(&account, &auth, &remote_unmatched_ids, c.token())
                        .await,
                );
            }
        }

        self.reconcile_action_outcomes(
            account_id,
            NotificationActionKind::MarkAsRead,
            outcomes,
            c.token().is_cancelled(),
        )
        .await
    }

    /// Mark one or more notifications as done (falls back to read/local dismiss when source
    /// lacks a distinct remote done action).
    pub async fn mark_as_done(
        &self,
        account_id: &AccountId,
        notification_ids: &[String],
        cancel: Option<&CancellationToken>,
    ) -> Result<BulkActionReport, CoreError> {
        self.ensure_not_shut_down()?;
        let c = self.scoped_cancel(cancel);
        if c.token().is_cancelled() {
            return Err(CoreError::cancelled());
        }
        if notification_ids.is_empty() {
            return Ok(BulkActionReport {
                succeeded_ids: Vec::new(),
                failed: Vec::new(),
            });
        }
        let account = self
            .state
            .find_account(account_id)
            .ok_or_else(|| CoreError::not_found(format!("account '{account_id}' not found")))?;
        let caps = self.capabilities_for(&account);
        let now = self.clock.now();

        let is_local_only_done = caps.done_semantics == DoneSemantics::LocalDismiss
            || (caps.read_state_ownership == ReadStateOwnership::LocalWatermark
                && !caps.mark_as_done);

        let mut local_updates: Vec<LocalWatermarkUpdate> = Vec::new();
        let mut local_outcomes: Vec<ActionOutcome> = Vec::new();
        let mut remote_notifications: Vec<Notification> = Vec::new();
        let mut remote_unmatched_ids: Vec<String> = Vec::new();
        let mut ts_by_id: std::collections::HashMap<String, DateTime<Utc>> =
            std::collections::HashMap::with_capacity(notification_ids.len());

        for id in notification_ids {
            let cached = self.state.find_notification(account_id, id);
            let ts = cached.as_ref().map_or(now, |n| n.updated_at);
            ts_by_id.insert(id.clone(), ts);

            let local_only =
                is_local_only_done || cached.as_ref().is_some_and(is_item_local_read_only);
            if local_only {
                local_updates.push(LocalWatermarkUpdate {
                    notification_id: id.clone(),
                    read_updated_at: Some(ts),
                    dismissed_updated_at: Some(ts),
                });
                local_outcomes.push(ActionOutcome {
                    notification_id: id.clone(),
                    result: Ok(()),
                });
            } else if let Some(n) = cached {
                remote_notifications.push(n);
            } else {
                remote_unmatched_ids.push(id.clone());
            }
        }

        let mut outcomes = local_outcomes;
        if !remote_notifications.is_empty() || !remote_unmatched_ids.is_empty() {
            let auth = self.resolve_account_auth(&account).await?;
            let adapter = self.registry.get(&account.forge)?;

            let mut remote_outcomes = Vec::new();
            if !remote_notifications.is_empty() {
                remote_outcomes.extend(
                    adapter
                        .mark_notifications_done(&account, &auth, &remote_notifications, c.token())
                        .await,
                );
            }
            if !remote_unmatched_ids.is_empty() && !c.token().is_cancelled() {
                remote_outcomes.extend(
                    adapter
                        .mark_as_done(&account, &auth, &remote_unmatched_ids, c.token())
                        .await,
                );
            }

            if caps.read_state_ownership == ReadStateOwnership::LocalWatermark {
                for outcome in &remote_outcomes {
                    if outcome.result.is_ok() {
                        let ts = ts_by_id
                            .get(&outcome.notification_id)
                            .copied()
                            .unwrap_or(now);
                        local_updates.push(LocalWatermarkUpdate {
                            notification_id: outcome.notification_id.clone(),
                            read_updated_at: Some(ts),
                            dismissed_updated_at: Some(ts),
                        });
                    }
                }
            }
            outcomes.extend(remote_outcomes);
        }

        if !local_updates.is_empty() {
            // If all items were local-only and cancelled before SQLite write, abort cleanly.
            if remote_notifications.is_empty()
                && remote_unmatched_ids.is_empty()
                && c.token().is_cancelled()
            {
                return Err(CoreError::cancelled());
            }
            let aid = account_id.clone();
            self.storage
                .run(move |s| s.upsert_local_watermarks(&aid, &local_updates, now))
                .await?;
        }

        // Providers with `DoneSemantics::None` (GitLab, Gitea, Bitbucket Cloud, Gitee, GitCode,
        // Discourse, GHES < 3.13) fall back to server-side `mark_as_read`; reconcile them as
        // `MarkAsRead` so `fetch_read_notifications = true` never prunes an item locally only for
        // it to reappear on the next poll.
        let effective_action = if caps.done_semantics == DoneSemantics::None && !is_local_only_done
        {
            NotificationActionKind::MarkAsRead
        } else {
            NotificationActionKind::MarkAsDone
        };

        self.reconcile_action_outcomes(
            account_id,
            effective_action,
            outcomes,
            c.token().is_cancelled(),
        )
        .await
    }

    /// Explicitly resolve one or more remote issues/alerts (e.g., Sentry `PUT .../issues/{id}/`
    /// with `{"status": "resolved"}`).
    ///
    /// Strictly opt-in: never triggered implicitly by `open_notification` or `mark_all(done)`.
    pub async fn resolve_notifications(
        &self,
        account_id: &AccountId,
        notification_ids: &[String],
        cancel: Option<&CancellationToken>,
    ) -> Result<BulkActionReport, CoreError> {
        self.ensure_not_shut_down()?;
        let c = self.scoped_cancel(cancel);
        if c.token().is_cancelled() {
            return Err(CoreError::cancelled());
        }
        if notification_ids.is_empty() {
            return Ok(BulkActionReport {
                succeeded_ids: Vec::new(),
                failed: Vec::new(),
            });
        }
        let account = self
            .state
            .find_account(account_id)
            .ok_or_else(|| CoreError::not_found(format!("account '{account_id}' not found")))?;
        let caps = self.capabilities_for(&account);
        if !caps.remote_resolve {
            let label = self.registry.descriptor(&account.forge).map_or_else(
                || account.forge.display_name().to_string(),
                |d| d.display_name,
            );
            return Err(CoreError::unsupported(format!(
                "{label} does not support explicit remote issue resolution"
            )));
        }

        let now = self.clock.now();
        let mut target_notifications = Vec::with_capacity(notification_ids.len());
        let mut missing_outcomes = Vec::new();
        let mut ts_by_id: std::collections::HashMap<String, DateTime<Utc>> =
            std::collections::HashMap::with_capacity(notification_ids.len());

        for id in notification_ids {
            if let Some(n) = self.state.find_notification(account_id, id) {
                ts_by_id.insert(id.clone(), n.updated_at);
                target_notifications.push(n);
            } else {
                missing_outcomes.push(ActionOutcome {
                    notification_id: id.clone(),
                    result: Err(CoreError::not_found(format!(
                        "notification '{id}' not found in cache"
                    ))),
                });
            }
        }

        let mut outcomes = missing_outcomes;
        if !target_notifications.is_empty() {
            let auth = self.resolve_account_auth(&account).await?;
            let adapter = self.registry.get(&account.forge)?;
            let remote_outcomes = adapter
                .resolve_notifications(&account, &auth, &target_notifications, c.token())
                .await;

            let mut local_updates = Vec::new();
            for outcome in &remote_outcomes {
                if outcome.result.is_ok() {
                    let ts = ts_by_id
                        .get(&outcome.notification_id)
                        .copied()
                        .unwrap_or(now);
                    local_updates.push(LocalWatermarkUpdate {
                        notification_id: outcome.notification_id.clone(),
                        read_updated_at: Some(ts),
                        dismissed_updated_at: Some(ts),
                    });
                }
            }
            if !local_updates.is_empty() {
                let aid = account_id.clone();
                self.storage
                    .run(move |s| s.upsert_local_watermarks(&aid, &local_updates, now))
                    .await?;
            }
            outcomes.extend(remote_outcomes);
        }

        self.reconcile_action_outcomes(
            account_id,
            NotificationActionKind::Resolve,
            outcomes,
            c.token().is_cancelled(),
        )
        .await
    }

    /// Unsubscribe from a thread, chaining mark-as-done or mark-as-read per configuration.
    pub async fn unsubscribe(
        &self,
        account_id: &AccountId,
        notification_id: &str,
        cancel: Option<&CancellationToken>,
    ) -> Result<(), CoreError> {
        self.ensure_not_shut_down()?;
        let c = self.scoped_cancel(cancel);
        if c.token().is_cancelled() {
            return Err(CoreError::cancelled());
        }
        let account = self
            .state
            .find_account(account_id)
            .ok_or_else(|| CoreError::not_found(format!("account '{account_id}' not found")))?;
        if !self.capabilities_for(&account).unsubscribe_thread {
            let label = self.registry.descriptor(&account.forge).map_or_else(
                || account.forge.display_name().to_string(),
                |d| d.display_name,
            );
            return Err(CoreError::unsupported(format!(
                "{label} does not support thread unsubscribe"
            )));
        }
        let auth = self.resolve_account_auth(&account).await?;
        let adapter = self.registry.get(&account.forge)?;

        if let Err(err) = adapter
            .unsubscribe(&account, &auth, notification_id, c.token())
            .await
        {
            if !err.is_cancelled() {
                self.state.record_action_failure(
                    account_id,
                    notification_id,
                    NotificationActionKind::Unsubscribe,
                    err.to_info(),
                );
            }
            return Err(err);
        }

        let ids = vec![notification_id.to_string()];
        let safe_for_done = self.state.config().settings.mark_as_done_on_unsubscribe
            && self
                .capabilities_for(&account)
                .done_semantics
                .is_safe_for_auto_done();
        let report = if safe_for_done {
            self.mark_as_done(account_id, &ids, cancel).await?
        } else {
            self.mark_as_read(account_id, &ids, cancel).await?
        };
        if let Some((_, fail)) = report.failed.into_iter().next() {
            let mut err =
                CoreError::new(fail.kind, fail.message).with_sso_required(fail.sso_required);
            if let Some(status) = fail.http_status {
                err = err.with_status(status);
            }
            if let Some(secs) = fail.retry_after_secs {
                err = err.with_retry_after(Duration::from_secs(secs));
            }
            return Err(err);
        }
        Ok(())
    }

    /// Mark all unread notifications in a specific repository/container for an account as read or done.
    pub async fn mark_repository(
        &self,
        account_id: &AccountId,
        repository_full_name: &str,
        as_done: bool,
        cancel: Option<&CancellationToken>,
    ) -> Result<BulkActionReport, CoreError> {
        self.ensure_not_shut_down()?;
        let c = self.scoped_cancel(cancel);
        if c.token().is_cancelled() {
            return Err(CoreError::cancelled());
        }
        let ids = self
            .state
            .unread_ids_for_repo(account_id, repository_full_name);
        // Never trigger destructive remote deletion (e.g., Gotify DELETE) from container-level
        // bulk Done; safely degrade those accounts to non-destructive mark-as-read.
        let safe_for_done = as_done
            && self.state.find_account(account_id).is_some_and(|a| {
                self.capabilities_for(&a)
                    .done_semantics
                    .is_safe_for_auto_done()
            });
        if safe_for_done {
            self.mark_as_done(account_id, &ids, cancel).await
        } else {
            self.mark_as_read(account_id, &ids, cancel).await
        }
    }

    /// Mark all unread notifications across all accounts as read (or done where supported).
    /// Continues across remaining accounts if a single account fails with auth/network errors,
    /// and stops immediately on cooperative cancellation or shutdown.
    pub async fn mark_all(
        &self,
        as_done: bool,
        cancel: Option<&CancellationToken>,
    ) -> Result<BulkActionReport, CoreError> {
        self.ensure_not_shut_down()?;
        let c = self.scoped_cancel(cancel);
        if c.token().is_cancelled() {
            return Err(CoreError::cancelled());
        }
        let per_account = self.state.unread_ids_by_account();
        let mut combined = BulkActionReport {
            succeeded_ids: Vec::new(),
            failed: Vec::new(),
        };
        let action_kind = if as_done {
            NotificationActionKind::MarkAsDone
        } else {
            NotificationActionKind::MarkAsRead
        };

        for (account_id, ids) in per_account {
            self.ensure_not_shut_down()?;
            if c.token().is_cancelled() {
                return Err(CoreError::cancelled());
            }
            // Never trigger destructive remote mutations (e.g., Gotify DELETE) from global bulk Done;
            // safely degrade those accounts to non-destructive mark-as-read.
            let safe_for_done = as_done
                && self.state.find_account(&account_id).is_some_and(|a| {
                    self.capabilities_for(&a)
                        .done_semantics
                        .is_safe_for_auto_done()
                });
            let res = if safe_for_done {
                self.mark_as_done(&account_id, &ids, Some(c.token())).await
            } else {
                self.mark_as_read(&account_id, &ids, Some(c.token())).await
            };
            match res {
                Ok(rep) => {
                    combined.succeeded_ids.extend(rep.succeeded_ids);
                    combined.failed.extend(rep.failed);
                }
                Err(err) if matches!(err.kind, ErrorKind::Cancelled | ErrorKind::NotRunning) => {
                    return Err(err);
                }
                Err(err) => {
                    let info = err.to_info();
                    for id in ids {
                        self.state.record_action_failure(
                            &account_id,
                            &id,
                            action_kind,
                            info.clone(),
                        );
                        combined.failed.push((id, info.clone()));
                    }
                }
            }
        }
        Ok(combined)
    }

    async fn reconcile_action_outcomes(
        &self,
        account_id: &AccountId,
        kind: NotificationActionKind,
        outcomes: Vec<ActionOutcome>,
        token_cancelled: bool,
    ) -> Result<BulkActionReport, CoreError> {
        let mut succeeded_ids = Vec::new();
        let mut failed = Vec::new();
        let mut saw_cancelled = token_cancelled;

        for o in outcomes {
            match o.result {
                Ok(()) => succeeded_ids.push(o.notification_id),
                Err(err) if err.is_cancelled() => {
                    saw_cancelled = true;
                }
                Err(err) => {
                    let info = err.to_info();
                    self.state.record_action_failure(
                        account_id,
                        &o.notification_id,
                        kind,
                        info.clone(),
                    );
                    failed.push((o.notification_id, info));
                }
            }
        }

        if !succeeded_ids.is_empty() {
            let persist_lock = self.per_account_persist_lock(account_id);
            let _persist_guard = persist_lock.lock().await;
            if let Some(remaining) =
                self.state
                    .apply_action_succeeded(account_id, &succeeded_ids, kind)
            {
                let aid = account_id.clone();
                if let Err(err) = self
                    .storage
                    .run(move |s| s.replace_account_notifications(&aid, &remaining))
                    .await
                {
                    warn!(account = %account_id, error = %err, "failed to persist notifications after action");
                    return Err(err);
                }
            }
        }

        if saw_cancelled {
            return Err(CoreError::cancelled());
        }

        Ok(BulkActionReport {
            succeeded_ids,
            failed,
        })
    }

    // ---- URL Resolution & Open ----

    /// Resolve a notification's web URL (`Open` includes GitHub referrer ID; `Copy` strips it).
    pub async fn resolve_notification_url(
        &self,
        account_id: &AccountId,
        notification_id: &str,
        intent: UrlResolveIntent,
        cancel: Option<&CancellationToken>,
    ) -> Result<Url, CoreError> {
        self.ensure_not_shut_down()?;
        let c = self.scoped_cancel(cancel);
        if c.token().is_cancelled() {
            return Err(CoreError::cancelled());
        }
        let account = self
            .state
            .find_account(account_id)
            .ok_or_else(|| CoreError::not_found(format!("account '{account_id}' not found")))?;
        let notif = self
            .state
            .find_notification(account_id, notification_id)
            .ok_or_else(|| {
                CoreError::not_found(format!("notification '{notification_id}' not found"))
            })?;
        let auth = self.resolve_account_auth(&account).await?;
        let adapter = self.registry.get(&account.forge)?;
        adapter
            .resolve_notification_url(&account, &auth, &notif, intent, c.token())
            .await
    }

    /// Open a notification in the system browser (offloaded via `spawn_blocking`) and mark it
    /// read/done per settings. Respects cooperative cancellation before launching the browser.
    pub async fn open_notification(
        &self,
        account_id: &AccountId,
        notification_id: &str,
        cancel: Option<&CancellationToken>,
    ) -> Result<Url, CoreError> {
        self.ensure_not_shut_down()?;
        let c = self.scoped_cancel(cancel);
        if c.token().is_cancelled() {
            return Err(CoreError::cancelled());
        }
        let url = self
            .resolve_notification_url(
                account_id,
                notification_id,
                UrlResolveIntent::Open,
                Some(c.token()),
            )
            .await?;
        if c.token().is_cancelled() {
            return Err(CoreError::cancelled());
        }

        let pref = self.state.config().platform.open_links;
        let opener = Arc::clone(&self.url_opener);
        let url_to_open = url.clone();
        tokio::task::spawn_blocking(move || opener.open_url(&url_to_open, pref))
            .await
            .map_err(|e| {
                CoreError::new(ErrorKind::Unknown, format!("browser open task failed: {e}"))
            })??;

        let ids = vec![notification_id.to_string()];
        let safe_done_on_open = self.state.config().settings.mark_as_done_on_open
            && self.state.find_account(account_id).is_some_and(|a| {
                self.capabilities_for(&a)
                    .done_semantics
                    .is_safe_for_auto_done()
            });
        let mark_res = if safe_done_on_open {
            self.mark_as_done(account_id, &ids, Some(c.token())).await
        } else {
            self.mark_as_read(account_id, &ids, Some(c.token())).await
        };
        match mark_res {
            Ok(report) if !report.failed.is_empty() => {
                warn!(account = %account_id, notification = %notification_id, failed = ?report.failed, "post-open mark reported item failure");
            }
            Ok(_) => {}
            Err(err) if err.is_cancelled() => {}
            Err(err) => {
                warn!(account = %account_id, notification = %notification_id, error = %err, "post-open mark failed");
            }
        }
        Ok(url)
    }
}
