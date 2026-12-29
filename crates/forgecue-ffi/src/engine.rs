//! Primary UniFFI object delegating all operations to [`forgecue_bridge::BridgeEngine`].

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use forgecue_bridge::{BridgeEngine, encode_json, validate_search_token};

use crate::error::FfiError;
use crate::events::{FfiCancelToken, FfiEventObserver, FfiObserverAdapter, FfiSubscription};
use crate::types::{
    FfiAccount, FfiAccountWebUrls, FfiBulkActionReport, FfiContainerSummary,
    FfiDeviceFlowPollResult, FfiDeviceFlowSession, FfiEngineConfig, FfiFacetCounts,
    FfiGhCliAccount, FfiNotification, FfiNotificationGroup, FfiProviderDescriptor, FfiQueryParams,
    FfiRepositoryGroup, FfiStateSnapshot,
};

static ACTIVE_ENGINE_INSTANCES: AtomicUsize = AtomicUsize::new(0);

/// Returns count of currently allocated [`FfiEngine`] instances (for ARC <-> Rust `Arc` tests).
#[uniffi::export]
pub fn active_ffi_engine_count() -> u64 {
    ACTIVE_ENGINE_INSTANCES.load(Ordering::SeqCst) as u64
}

/// Primary UniFFI object wrapping [`BridgeEngine`].
#[derive(uniffi::Object)]
pub struct FfiEngine {
    bridge: BridgeEngine,
}

#[uniffi::export(async_runtime = "tokio")]
impl FfiEngine {
    #[uniffi::constructor]
    pub fn new(config: FfiEngineConfig) -> Result<Arc<Self>, FfiError> {
        let bridge_cfg: forgecue_bridge::BridgeEngineConfig = config.into();
        let bridge = BridgeEngine::new_with_external_runtime(&bridge_cfg)?;
        ACTIVE_ENGINE_INSTANCES.fetch_add(1, Ordering::SeqCst);
        Ok(Arc::new(Self { bridge }))
    }

    pub async fn start(&self) -> Result<(), FfiError> {
        self.bridge.inner().start().await.map_err(FfiError::from)
    }

    pub async fn shutdown(&self) -> Result<(), FfiError> {
        self.bridge.inner().shutdown().await.map_err(FfiError::from)
    }

    pub fn is_running(&self) -> bool {
        self.bridge.inner().is_running()
    }

    pub fn snapshot(&self) -> FfiStateSnapshot {
        self.bridge.inner().snapshot().into()
    }

    // Kept `async` so UniFFI executes inside its Tokio runtime (providing `Handle::try_current()`)
    // and preserves Swift's `try await engine.subscribe(...)` contract.
    #[allow(unknown_lints, clippy::unused_async, clippy::unused_async_trait_impl)]
    pub async fn subscribe(
        &self,
        observer: Arc<dyn FfiEventObserver>,
    ) -> Result<Arc<FfiSubscription>, FfiError> {
        let sub = self
            .bridge
            .inner()
            .subscribe_current(FfiObserverAdapter::new(observer))?;
        Ok(Arc::new(FfiSubscription { inner: sub }))
    }

    // ---- Power & Network Hooks ----

    pub fn notify_system_sleep(&self) {
        self.bridge.inner().notify_system_sleep();
    }

    pub fn notify_system_wake(&self) {
        self.bridge.inner().notify_system_wake();
    }

    pub fn notify_network_change(&self, online: bool) {
        self.bridge.inner().notify_network_change(online);
    }

    pub async fn notify_window_focused(&self) -> Result<bool, FfiError> {
        self.bridge
            .inner()
            .notify_window_focused()
            .await
            .map_err(FfiError::from)
    }

    // ---- Accounts & Providers ----

    pub fn list_providers(&self) -> Vec<FfiProviderDescriptor> {
        self.bridge
            .inner()
            .list_providers()
            .into_iter()
            .map(FfiProviderDescriptor::from)
            .collect()
    }

    pub fn list_accounts(&self) -> Vec<FfiAccount> {
        self.bridge
            .inner()
            .list_accounts()
            .into_iter()
            .map(FfiAccount::from)
            .collect()
    }

    pub async fn add_account_pat(
        &self,
        forge: String,
        hostname: String,
        token: String,
        username: Option<String>,
        cancel: Option<Arc<FfiCancelToken>>,
    ) -> Result<FfiAccount, FfiError> {
        let tok = cancel.as_ref().map(|c| &c.token);
        let acct = self
            .bridge
            .inner()
            .add_account_pat(&forge, &hostname, token, username, tok)
            .await?;
        Ok(acct.into())
    }

    pub async fn add_account_public(
        &self,
        forge: String,
        hostname: String,
        cancel: Option<Arc<FfiCancelToken>>,
    ) -> Result<FfiAccount, FfiError> {
        let tok = cancel.as_ref().map(|c| &c.token);
        let acct = self
            .bridge
            .inner()
            .add_account_public(&forge, &hostname, tok)
            .await?;
        Ok(acct.into())
    }

    pub async fn start_github_device_flow(
        &self,
        hostname: String,
        client_id: String,
        full_scopes: bool,
        cancel: Option<Arc<FfiCancelToken>>,
    ) -> Result<Arc<FfiDeviceFlowSession>, FfiError> {
        let tok = cancel.as_ref().map(|c| &c.token);
        let session = self
            .bridge
            .inner()
            .start_github_device_flow(&hostname, &client_id, full_scopes, tok)
            .await?;
        Ok(FfiDeviceFlowSession::from_bridge(session))
    }

    pub async fn poll_github_device_flow(
        &self,
        session: Arc<FfiDeviceFlowSession>,
        is_custom_app: bool,
        cancel: Option<Arc<FfiCancelToken>>,
    ) -> Result<FfiDeviceFlowPollResult, FfiError> {
        let tok = cancel.as_ref().map(|c| &c.token);
        let res = self
            .bridge
            .inner()
            .poll_github_device_flow(&session.inner, is_custom_app, tok)
            .await?;
        Ok(res.into())
    }

    pub async fn discover_github_cli_accounts(
        &self,
        hostname: String,
        cancel: Option<Arc<FfiCancelToken>>,
    ) -> Result<Vec<FfiGhCliAccount>, FfiError> {
        let tok = cancel.as_ref().map(|c| &c.token);
        let found = self
            .bridge
            .inner()
            .discover_github_cli_accounts(&hostname, tok)
            .await?;
        Ok(found.into_iter().map(FfiGhCliAccount::from).collect())
    }

    pub async fn add_account_github_cli(
        &self,
        hostname: String,
        identity_kind: Option<String>,
        cli_login: Option<String>,
        cancel: Option<Arc<FfiCancelToken>>,
    ) -> Result<FfiAccount, FfiError> {
        let tok = cancel.as_ref().map(|c| &c.token);
        let acct = self
            .bridge
            .inner()
            .add_account_github_cli(&hostname, identity_kind.as_deref(), cli_login, tok)
            .await?;
        Ok(acct.into())
    }

    pub async fn remove_account(&self, account_id: String) -> Result<bool, FfiError> {
        self.bridge
            .inner()
            .remove_account(&account_id)
            .await
            .map_err(FfiError::from)
    }

    pub async fn set_primary_account(&self, account_id: String) -> Result<(), FfiError> {
        self.bridge
            .inner()
            .set_primary_account(&account_id)
            .await
            .map_err(FfiError::from)
    }

    pub async fn set_account_delivery_policy(
        &self,
        account_id: String,
        include_in_badge: bool,
        notify_os: bool,
        min_notify_urgency: Option<String>,
    ) -> Result<FfiAccount, FfiError> {
        let acct = self
            .bridge
            .inner()
            .set_account_delivery_policy(
                &account_id,
                include_in_badge,
                notify_os,
                min_notify_urgency.as_deref(),
            )
            .await?;
        Ok(acct.into())
    }

    pub async fn reset_account_delivery_policy(
        &self,
        account_id: String,
    ) -> Result<FfiAccount, FfiError> {
        let acct = self
            .bridge
            .inner()
            .reset_account_delivery_policy(&account_id)
            .await?;
        Ok(acct.into())
    }

    pub async fn refresh_account_metadata(
        &self,
        account_id: String,
        cancel: Option<Arc<FfiCancelToken>>,
    ) -> Result<FfiAccount, FfiError> {
        let tok = cancel.as_ref().map(|c| &c.token);
        let acct = self
            .bridge
            .inner()
            .refresh_account_metadata(&account_id, tok)
            .await?;
        Ok(acct.into())
    }

    pub fn account_web_urls(&self, account_id: &str) -> Result<FfiAccountWebUrls, FfiError> {
        Ok(self.bridge.inner().account_web_urls(account_id)?.into())
    }

    // ---- Notifications ----

    pub fn get_notification(
        &self,
        account_id: &str,
        notification_id: &str,
    ) -> Option<FfiNotification> {
        self.bridge
            .inner()
            .get_notification(account_id, notification_id)
            .map(FfiNotification::from)
    }

    pub fn query_notifications(
        &self,
        params: FfiQueryParams,
    ) -> Result<Vec<FfiNotification>, FfiError> {
        Ok(self
            .bridge
            .inner()
            .query_notifications(params.into())?
            .into_iter()
            .map(FfiNotification::from)
            .collect())
    }

    pub fn query_grouped_notifications(
        &self,
        params: FfiQueryParams,
    ) -> Result<Vec<FfiRepositoryGroup>, FfiError> {
        Ok(self
            .bridge
            .inner()
            .query_grouped_notifications(params.into())?
            .into_iter()
            .map(FfiRepositoryGroup::from)
            .collect())
    }

    pub fn query_groups(
        &self,
        params: FfiQueryParams,
    ) -> Result<Vec<FfiNotificationGroup>, FfiError> {
        Ok(self
            .bridge
            .inner()
            .query_groups(params.into())?
            .into_iter()
            .map(FfiNotificationGroup::from)
            .collect())
    }

    pub fn container_summaries(&self) -> Vec<FfiContainerSummary> {
        self.bridge
            .inner()
            .container_summaries()
            .into_iter()
            .map(FfiContainerSummary::from)
            .collect()
    }

    pub fn facet_counts(&self) -> FfiFacetCounts {
        self.bridge.inner().facet_counts().into()
    }

    pub fn facet_counts_json(&self) -> Result<String, FfiError> {
        encode_json(&self.bridge.inner().facet_counts_raw(), false, "facets")
            .map_err(FfiError::from)
    }

    pub async fn refresh(
        &self,
        force: bool,
        cancel: Option<Arc<FfiCancelToken>>,
    ) -> Result<FfiStateSnapshot, FfiError> {
        let tok = cancel.as_ref().map(|c| &c.token);
        let snap = self.bridge.inner().refresh(force, tok).await?;
        Ok(snap.into())
    }

    pub async fn refresh_account(
        &self,
        account_id: String,
        force: bool,
        cancel: Option<Arc<FfiCancelToken>>,
    ) -> Result<(), FfiError> {
        let tok = cancel.as_ref().map(|c| &c.token);
        self.bridge
            .inner()
            .refresh_account(&account_id, force, tok)
            .await
            .map_err(FfiError::from)
    }

    pub async fn mark_as_read(
        &self,
        account_id: String,
        notification_ids: Vec<String>,
        cancel: Option<Arc<FfiCancelToken>>,
    ) -> Result<FfiBulkActionReport, FfiError> {
        let tok = cancel.as_ref().map(|c| &c.token);
        let report = self
            .bridge
            .inner()
            .mark_as_read(&account_id, &notification_ids, tok)
            .await?;
        Ok(report.into())
    }

    pub async fn mark_as_done(
        &self,
        account_id: String,
        notification_ids: Vec<String>,
        cancel: Option<Arc<FfiCancelToken>>,
    ) -> Result<FfiBulkActionReport, FfiError> {
        let tok = cancel.as_ref().map(|c| &c.token);
        let report = self
            .bridge
            .inner()
            .mark_as_done(&account_id, &notification_ids, tok)
            .await?;
        Ok(report.into())
    }

    pub async fn resolve_notifications(
        &self,
        account_id: String,
        notification_ids: Vec<String>,
        cancel: Option<Arc<FfiCancelToken>>,
    ) -> Result<FfiBulkActionReport, FfiError> {
        let tok = cancel.as_ref().map(|c| &c.token);
        let report = self
            .bridge
            .inner()
            .resolve_notifications(&account_id, &notification_ids, tok)
            .await?;
        Ok(report.into())
    }

    pub async fn mark_repository(
        &self,
        account_id: String,
        repository_full_name: String,
        as_done: bool,
        cancel: Option<Arc<FfiCancelToken>>,
    ) -> Result<FfiBulkActionReport, FfiError> {
        let tok = cancel.as_ref().map(|c| &c.token);
        let report = self
            .bridge
            .inner()
            .mark_repository(&account_id, &repository_full_name, as_done, tok)
            .await?;
        Ok(report.into())
    }

    pub async fn mark_all(
        &self,
        as_done: bool,
        cancel: Option<Arc<FfiCancelToken>>,
    ) -> Result<FfiBulkActionReport, FfiError> {
        let tok = cancel.as_ref().map(|c| &c.token);
        let report = self.bridge.inner().mark_all(as_done, tok).await?;
        Ok(report.into())
    }

    pub async fn unsubscribe(
        &self,
        account_id: String,
        notification_id: String,
        cancel: Option<Arc<FfiCancelToken>>,
    ) -> Result<(), FfiError> {
        let tok = cancel.as_ref().map(|c| &c.token);
        self.bridge
            .inner()
            .unsubscribe(&account_id, &notification_id, tok)
            .await
            .map_err(FfiError::from)
    }

    pub async fn resolve_notification_url(
        &self,
        account_id: String,
        notification_id: String,
        shareable: bool,
        cancel: Option<Arc<FfiCancelToken>>,
    ) -> Result<String, FfiError> {
        let tok = cancel.as_ref().map(|c| &c.token);
        self.bridge
            .inner()
            .resolve_notification_url(&account_id, &notification_id, shareable, tok)
            .await
            .map_err(FfiError::from)
    }

    pub async fn open_notification(
        &self,
        account_id: String,
        notification_id: String,
        cancel: Option<Arc<FfiCancelToken>>,
    ) -> Result<String, FfiError> {
        let tok = cancel.as_ref().map(|c| &c.token);
        self.bridge
            .inner()
            .open_notification(&account_id, &notification_id, tok)
            .await
            .map_err(FfiError::from)
    }

    // ---- Configuration ----

    pub fn get_config_json(&self) -> Result<String, FfiError> {
        self.bridge
            .inner()
            .get_config_json()
            .map_err(FfiError::from)
    }

    pub async fn update_config_json(&self, json_str: &str) -> Result<String, FfiError> {
        let saved = self.bridge.inner().update_config_json(json_str).await?;
        encode_json(&saved, true, "config").map_err(FfiError::from)
    }

    pub async fn patch_config_json(&self, patch_json: &str) -> Result<String, FfiError> {
        let saved = self.bridge.inner().patch_config_json(patch_json).await?;
        encode_json(&saved, true, "config").map_err(FfiError::from)
    }

    pub async fn reload_config_json(&self) -> Result<String, FfiError> {
        let cfg = self.bridge.inner().reload_config().await;
        encode_json(&cfg, true, "config").map_err(FfiError::from)
    }

    pub fn config_path(&self) -> String {
        self.bridge.inner().config_path()
    }

    pub fn config_check_json(&self) -> Result<String, FfiError> {
        encode_json(&self.bridge.inner().config_check(), true, "config check")
            .map_err(FfiError::from)
    }

    pub fn config_schema_json(&self) -> Result<String, FfiError> {
        self.bridge
            .inner()
            .config_schema_json()
            .map_err(FfiError::from)
    }

    pub fn local_account_filters(&self) -> Vec<String> {
        self.bridge.inner().local_account_filters()
    }

    pub async fn set_local_account_filters(
        &self,
        account_ids: Vec<String>,
    ) -> Result<(), FfiError> {
        self.bridge
            .inner()
            .set_local_account_filters(account_ids)
            .await
            .map_err(FfiError::from)
    }

    pub fn validate_search_token(&self, raw: &str) -> Result<String, FfiError> {
        validate_search_token(raw).map_err(FfiError::from)
    }

    pub async fn import_gitify_config(&self, path: String) -> Result<Vec<String>, FfiError> {
        self.bridge
            .inner()
            .import_gitify_config(&path)
            .await
            .map_err(FfiError::from)
    }

    pub async fn reset_settings(&self) -> Result<String, FfiError> {
        let cfg = self.bridge.inner().reset_settings().await?;
        encode_json(&cfg, true, "config").map_err(FfiError::from)
    }

    pub async fn reset_config_file(&self) -> Result<String, FfiError> {
        let cfg = self.bridge.inner().reset_config_file().await?;
        encode_json(&cfg, true, "config").map_err(FfiError::from)
    }

    pub async fn full_reset(&self) -> Result<(), FfiError> {
        self.bridge
            .inner()
            .full_reset()
            .await
            .map_err(FfiError::from)
    }
}

impl Drop for FfiEngine {
    fn drop(&mut self) {
        ACTIVE_ENGINE_INSTANCES.fetch_sub(1, Ordering::SeqCst);
    }
}
