//! Notification querying, syncing, URL resolution, and mutation API facade.

use std::sync::Arc;

use forgecue_core::CoreEngine;

use crate::{
    AccountId, ActionReport, CancellationToken, ContainerSummary, EngineStateSnapshot,
    FilterFacetCounts, FilterSet, ForgeCueError, Notification, NotificationGroup,
    NotificationQuery, RepositoryGroup, SortOrder, Url, UrlResolveIntent,
};

/// Notification querying, syncing, and mutation API.
#[derive(Debug, Clone, Copy)]
pub struct NotificationsApi<'a> {
    inner: &'a Arc<CoreEngine>,
}

impl<'a> NotificationsApi<'a> {
    pub(crate) const fn new(inner: &'a Arc<CoreEngine>) -> Self {
        Self { inner }
    }

    /// Look up a single cached notification by account and notification ID.
    #[must_use]
    pub fn get(&self, account_id: &AccountId, notification_id: &str) -> Option<Notification> {
        self.inner.get_notification(account_id, notification_id)
    }

    /// List all cached notifications matching active portable configuration filters.
    #[must_use]
    pub fn list(&self) -> Vec<Notification> {
        let cfg = self.inner.config();
        let query = NotificationQuery {
            filters: FilterSet {
                portable: cfg.filters,
                accounts: self.inner.local_account_filters(),
                ..FilterSet::default()
            },
            group_by: cfg.ui.group_by,
            sort_order: SortOrder::Stabilized,
            apply_account_filter: true,
            deduplicate_by_url: false,
            limit: None,
            offset: 0,
        };
        self.inner.query_notifications(&query)
    }

    /// Query notifications with custom filters, search query, sorting, and pagination.
    #[must_use]
    pub fn query(&self, query: &NotificationQuery) -> Vec<Notification> {
        self.inner.query_notifications(query)
    }

    /// Query notifications grouped by repository preserving first-seen order.
    #[must_use]
    pub fn query_grouped(&self, query: &NotificationQuery) -> Vec<RepositoryGroup> {
        self.inner.query_grouped_notifications(query)
    }

    /// Query notifications grouped by any [`crate::GroupBy`] mode (Container, Date, Account, SourceCategory, Urgency).
    #[must_use]
    pub fn query_groups(&self, query: &NotificationQuery) -> Vec<NotificationGroup> {
        self.inner.query_groups(query)
    }

    /// Compute account-scoped container summaries for navigation without cross-account collisions.
    #[must_use]
    pub fn container_summaries(&self) -> Vec<ContainerSummary> {
        self.inner.container_summaries()
    }

    /// Compute mutually exclusive filter facet counts for UI filter panels.
    #[must_use]
    pub fn facet_counts(&self) -> FilterFacetCounts {
        self.inner.facet_counts()
    }

    /// Compute filter facet counts optionally restricted to unread (`Some(true)`) or read
    /// (`Some(false)`) notifications in a single zero-clone pass.
    #[must_use]
    pub fn facet_counts_filtered(&self, unread_only: Option<bool>) -> FilterFacetCounts {
        self.inner.facet_counts_filtered(unread_only)
    }

    /// Synchronize all accounts (pass `force_refresh = true` to bypass conditional ETag cache).
    pub async fn refresh(
        &self,
        force_refresh: bool,
        cancel: Option<&CancellationToken>,
    ) -> Result<EngineStateSnapshot, ForgeCueError> {
        self.inner.sync_all(force_refresh, cancel).await
    }

    /// Synchronize a single account.
    pub async fn refresh_account(
        &self,
        account_id: &AccountId,
        force_refresh: bool,
        cancel: Option<&CancellationToken>,
    ) -> Result<(), ForgeCueError> {
        self.inner
            .sync_account(account_id, force_refresh, cancel)
            .await
    }

    /// Mark one or more notifications as read.
    pub async fn mark_as_read(
        &self,
        account_id: &AccountId,
        notification_ids: &[String],
        cancel: Option<&CancellationToken>,
    ) -> Result<ActionReport, ForgeCueError> {
        self.inner
            .mark_as_read(account_id, notification_ids, cancel)
            .await
    }

    /// Mark one or more notifications as done (non-destructive inbox archive or local dismiss;
    /// explicit delete for destructive relays).
    pub async fn mark_as_done(
        &self,
        account_id: &AccountId,
        notification_ids: &[String],
        cancel: Option<&CancellationToken>,
    ) -> Result<ActionReport, ForgeCueError> {
        self.inner
            .mark_as_done(account_id, notification_ids, cancel)
            .await
    }

    /// Explicitly resolve one or more remote issues/alerts on supported providers (e.g., Sentry).
    pub async fn resolve(
        &self,
        account_id: &AccountId,
        notification_ids: &[String],
        cancel: Option<&CancellationToken>,
    ) -> Result<ActionReport, ForgeCueError> {
        self.inner
            .resolve_notifications(account_id, notification_ids, cancel)
            .await
    }

    /// Unsubscribe from a thread (chains mark-as-done or mark-as-read per settings).
    pub async fn unsubscribe(
        &self,
        account_id: &AccountId,
        notification_id: &str,
        cancel: Option<&CancellationToken>,
    ) -> Result<(), ForgeCueError> {
        self.inner
            .unsubscribe(account_id, notification_id, cancel)
            .await
    }

    /// Bulk mark all unread notifications in one repository as read or done.
    pub async fn mark_repository(
        &self,
        account_id: &AccountId,
        repository_full_name: &str,
        as_done: bool,
        cancel: Option<&CancellationToken>,
    ) -> Result<ActionReport, ForgeCueError> {
        self.inner
            .mark_repository(account_id, repository_full_name, as_done, cancel)
            .await
    }

    /// Bulk mark all unread notifications across all accounts as read or done.
    pub async fn mark_all(
        &self,
        as_done: bool,
        cancel: Option<&CancellationToken>,
    ) -> Result<ActionReport, ForgeCueError> {
        self.inner.mark_all(as_done, cancel).await
    }

    /// Resolve a notification's web URL (`Open` includes GitHub referrer ID; `Copy` strips it).
    pub async fn resolve_url(
        &self,
        account_id: &AccountId,
        notification_id: &str,
        intent: UrlResolveIntent,
        cancel: Option<&CancellationToken>,
    ) -> Result<Url, ForgeCueError> {
        self.inner
            .resolve_notification_url(account_id, notification_id, intent, cancel)
            .await
    }

    /// Open a notification in the system browser and mark it read/done per settings.
    pub async fn open(
        &self,
        account_id: &AccountId,
        notification_id: &str,
        cancel: Option<&CancellationToken>,
    ) -> Result<Url, ForgeCueError> {
        self.inner
            .open_notification(account_id, notification_id, cancel)
            .await
    }
}
