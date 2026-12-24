//! Notification mutations (read, done, unsubscribe, bulk repo/all) and URL resolution/open.

use forgecue_adapters::{ActionOutcome, UrlResolveIntent};
use forgecue_models::{AccountId, CoreError, ErrorKind, NotificationActionKind};
use tokio_util::sync::CancellationToken;
use tracing::warn;
use url::Url;

use super::{BulkActionReport, CoreEngine};

impl CoreEngine {
    /// Mark one or more notifications for an account as read with per-item partial settlement.
    pub async fn mark_as_read(
        &self,
        account_id: &AccountId,
        notification_ids: &[String],
        cancel: Option<&CancellationToken>,
    ) -> Result<BulkActionReport, CoreError> {
        self.ensure_not_shut_down()?;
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
        let auth = self.resolve_account_auth(&account).await?;
        let adapter = self.registry.get(account.forge)?;
        let c = self.scoped_cancel(cancel);

        let outcomes = adapter
            .mark_as_read(&account, &auth, notification_ids, c.token())
            .await;
        self.reconcile_action_outcomes(account_id, NotificationActionKind::MarkAsRead, outcomes)
            .await
    }

    /// Mark one or more notifications as done (falls back to read when forge lacks `mark_as_done`).
    pub async fn mark_as_done(
        &self,
        account_id: &AccountId,
        notification_ids: &[String],
        cancel: Option<&CancellationToken>,
    ) -> Result<BulkActionReport, CoreError> {
        self.ensure_not_shut_down()?;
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
        let auth = self.resolve_account_auth(&account).await?;
        let adapter = self.registry.get(account.forge)?;
        let c = self.scoped_cancel(cancel);

        let outcomes = adapter
            .mark_as_done(&account, &auth, notification_ids, c.token())
            .await;
        self.reconcile_action_outcomes(account_id, NotificationActionKind::MarkAsDone, outcomes)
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
        let account = self
            .state
            .find_account(account_id)
            .ok_or_else(|| CoreError::not_found(format!("account '{account_id}' not found")))?;
        if !account.capabilities().unsubscribe_thread {
            return Err(CoreError::unsupported(format!(
                "{} does not support thread unsubscribe",
                account.forge.display_name()
            )));
        }
        let auth = self.resolve_account_auth(&account).await?;
        let adapter = self.registry.get(account.forge)?;
        let c = self.scoped_cancel(cancel);

        if let Err(err) = adapter
            .unsubscribe(&account, &auth, notification_id, c.token())
            .await
        {
            self.state.record_action_failure(
                account_id,
                notification_id,
                NotificationActionKind::Unsubscribe,
                err.to_info(),
            );
            return Err(err);
        }

        let ids = vec![notification_id.to_string()];
        let report = if self.state.config().settings.mark_as_done_on_unsubscribe {
            self.mark_as_done(account_id, &ids, cancel).await?
        } else {
            self.mark_as_read(account_id, &ids, cancel).await?
        };
        if let Some((_, fail)) = report.failed.into_iter().next() {
            return Err(CoreError::new(fail.kind, fail.message));
        }
        Ok(())
    }

    /// Mark all unread notifications in a specific repository for an account as read or done.
    pub async fn mark_repository(
        &self,
        account_id: &AccountId,
        repository_full_name: &str,
        as_done: bool,
        cancel: Option<&CancellationToken>,
    ) -> Result<BulkActionReport, CoreError> {
        self.ensure_not_shut_down()?;
        let ids = self
            .state
            .unread_ids_for_repo(account_id, repository_full_name);
        if as_done {
            self.mark_as_done(account_id, &ids, cancel).await
        } else {
            self.mark_as_read(account_id, &ids, cancel).await
        }
    }

    /// Mark all unread notifications across all accounts as read (or done where supported).
    /// Continues across remaining accounts if a single account fails with auth/network errors.
    pub async fn mark_all(
        &self,
        as_done: bool,
        cancel: Option<&CancellationToken>,
    ) -> Result<BulkActionReport, CoreError> {
        self.ensure_not_shut_down()?;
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
            let res = if as_done {
                self.mark_as_done(&account_id, &ids, cancel).await
            } else {
                self.mark_as_read(&account_id, &ids, cancel).await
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
    ) -> Result<BulkActionReport, CoreError> {
        let mut succeeded_ids = Vec::new();
        let mut failed = Vec::new();

        for o in outcomes {
            match o.result {
                Ok(()) => succeeded_ids.push(o.notification_id),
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

        if !succeeded_ids.is_empty()
            && let Some(remaining) =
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
        let adapter = self.registry.get(account.forge)?;
        let c = self.scoped_cancel(cancel);
        adapter
            .resolve_notification_url(&account, &auth, &notif, intent, c.token())
            .await
    }

    /// Open a notification in the system browser and mark it read/done per settings.
    pub async fn open_notification(
        &self,
        account_id: &AccountId,
        notification_id: &str,
        cancel: Option<&CancellationToken>,
    ) -> Result<Url, CoreError> {
        self.ensure_not_shut_down()?;
        let url = self
            .resolve_notification_url(account_id, notification_id, UrlResolveIntent::Open, cancel)
            .await?;
        let pref = self.state.config().platform.open_links;
        self.url_opener.open_url(&url, pref)?;

        let ids = vec![notification_id.to_string()];
        let mark_res = if self.state.config().settings.mark_as_done_on_open {
            self.mark_as_done(account_id, &ids, cancel).await
        } else {
            self.mark_as_read(account_id, &ids, cancel).await
        };
        if let Err(err) = mark_res {
            warn!(account = %account_id, notification = %notification_id, error = %err, "post-open mark failed");
        }
        Ok(url)
    }
}
