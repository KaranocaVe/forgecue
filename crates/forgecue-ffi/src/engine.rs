//! Primary UniFFI object wrapping [`forgecue::Engine`].

use std::path::PathBuf;
use std::str::FromStr;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use forgecue::auth::{DeviceFlowSession, GitHubScopePreset, UrlResolveIntent};
use forgecue::{
    AccountDeliveryPolicy, AccountId, Engine, EngineConfig, FilterSet, ForgeCueConfig, ForgeKind,
    GitHubCliIdentity, GroupBy, InboxCategory, NotificationQuery, NotificationReason, SearchToken,
    SecretToken, SortOrder, SourceCategory, Urgency,
};
use tokio::sync::Mutex;
use tokio::task::JoinSet;
use tokio_util::sync::CancellationToken;
use tracing::warn;

use crate::error::{FfiError, encode_json};
use crate::events::{FfiCancelToken, FfiEventObserver, FfiSubscription, run_observer_loop};
use crate::types::{
    FfiAccount, FfiAccountWebUrls, FfiBulkActionReport, FfiContainerSummary,
    FfiDeviceFlowPollResult, FfiDeviceFlowSession, FfiEngineConfig, FfiFacetCounts,
    FfiGhCliAccount, FfiNotification, FfiNotificationGroup, FfiProviderDescriptor, FfiQueryParams,
    FfiRepositoryGroup, FfiStateSnapshot,
};

const OBSERVER_SHUTDOWN_TIMEOUT: Duration = Duration::from_secs(3);

static ACTIVE_ENGINE_INSTANCES: AtomicUsize = AtomicUsize::new(0);

/// Returns count of currently allocated [`FfiEngine`] instances (for ARC <-> Rust `Arc` tests).
#[uniffi::export]
pub fn active_ffi_engine_count() -> u64 {
    ACTIVE_ENGINE_INSTANCES.load(Ordering::SeqCst) as u64
}

/// Primary UniFFI object wrapping [`forgecue::Engine`].
#[derive(uniffi::Object)]
pub struct FfiEngine {
    engine: Engine,
    observer_tasks: Mutex<JoinSet<()>>,
    shutdown_cancel: CancellationToken,
}

#[uniffi::export(async_runtime = "tokio")]
impl FfiEngine {
    #[uniffi::constructor]
    pub fn new(config: FfiEngineConfig) -> Result<Arc<Self>, FfiError> {
        let sdk_cfg = EngineConfig {
            storage_dir: config.storage_dir.map(PathBuf::from),
            config_path: config.config_path.map(PathBuf::from),
            database_path: None,
            in_memory_storage: config.in_memory_storage,
            in_memory_credentials: config.in_memory_credentials,
            enable_background_scheduler: config.enable_background_scheduler,
            ..EngineConfig::default()
        };
        let engine = Engine::builder().config(sdk_cfg).build()?;
        ACTIVE_ENGINE_INSTANCES.fetch_add(1, Ordering::SeqCst);
        Ok(Arc::new(Self {
            engine,
            observer_tasks: Mutex::new(JoinSet::new()),
            shutdown_cancel: CancellationToken::new(),
        }))
    }

    pub async fn start(&self) -> Result<(), FfiError> {
        self.engine.start().await.map_err(FfiError::from)
    }

    pub async fn shutdown(&self) -> Result<(), FfiError> {
        self.shutdown_cancel.cancel();
        {
            let mut tasks = self.observer_tasks.lock().await;
            let drain = async {
                while let Some(res) = tasks.join_next().await {
                    if let Err(err) = res
                        && !err.is_cancelled()
                    {
                        warn!(error = %err, "FFI observer task exited with join error");
                    }
                }
            };
            if tokio::time::timeout(OBSERVER_SHUTDOWN_TIMEOUT, drain)
                .await
                .is_err()
            {
                warn!(
                    "timed out waiting for FFI observers during shutdown; aborting remaining tasks"
                );
                tasks.abort_all();
            }
        }
        self.engine.shutdown().await.map_err(FfiError::from)
    }

    pub fn is_running(&self) -> bool {
        self.engine.is_running()
    }

    pub fn snapshot(&self) -> FfiStateSnapshot {
        FfiStateSnapshot::from(&self.engine.snapshot())
    }

    pub async fn subscribe(
        &self,
        observer: Arc<dyn FfiEventObserver>,
    ) -> Result<Arc<FfiSubscription>, FfiError> {
        if self.shutdown_cancel.is_cancelled() {
            return Err(FfiError::NotRunning);
        }

        let (snap, sub) = self.engine.events().subscribe_with_snapshot();
        let progress_rx = self.engine.events().subscribe_progress();

        let sub_cancel = CancellationToken::new();
        let child_cancel = sub_cancel.child_token();
        let shutdown = self.shutdown_cancel.clone();

        let mut tasks = self.observer_tasks.lock().await;
        // Reap finished observer handles to keep JoinSet bounded over long lifetimes.
        while tasks.try_join_next().is_some() {}
        if self.shutdown_cancel.is_cancelled() {
            return Err(FfiError::NotRunning);
        }

        tasks.spawn(run_observer_loop(
            sub,
            progress_rx,
            observer,
            child_cancel,
            shutdown,
        ));

        Ok(Arc::new(FfiSubscription {
            initial_snapshot: FfiStateSnapshot::from(&snap),
            cancel: sub_cancel,
        }))
    }

    // ---- Power & Network Hooks ----

    pub fn notify_system_sleep(&self) {
        self.engine.notify_system_sleep();
    }

    pub fn notify_system_wake(&self) {
        self.engine.notify_system_wake();
    }

    pub fn notify_network_change(&self, online: bool) {
        self.engine.notify_network_change(online);
    }

    pub async fn notify_window_focused(&self) -> Result<bool, FfiError> {
        self.engine
            .notify_window_focused()
            .await
            .map_err(FfiError::from)
    }

    // ---- Accounts & Providers ----

    pub fn list_providers(&self) -> Vec<FfiProviderDescriptor> {
        self.engine
            .capabilities()
            .providers()
            .iter()
            .map(FfiProviderDescriptor::from)
            .collect()
    }

    pub fn list_accounts(&self) -> Vec<FfiAccount> {
        self.engine
            .accounts()
            .list()
            .iter()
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
        let forge_kind: ForgeKind = forge
            .parse()
            .map_err(|msg| FfiError::InvalidInput { message: msg })?;
        let tok = cancel.as_ref().map(|c| &c.token);
        let acct = self
            .engine
            .accounts()
            .add_personal_access_token(
                forge_kind,
                &hostname,
                SecretToken::from(token),
                username,
                tok,
            )
            .await?;
        Ok(FfiAccount::from(&acct))
    }

    pub async fn start_github_device_flow(
        &self,
        hostname: String,
        client_id: String,
        full_scopes: bool,
        cancel: Option<Arc<FfiCancelToken>>,
    ) -> Result<FfiDeviceFlowSession, FfiError> {
        let preset = if full_scopes {
            GitHubScopePreset::Full
        } else {
            GitHubScopePreset::PublicOnly
        };
        let tok = cancel.as_ref().map(|c| &c.token);
        let session = self
            .engine
            .accounts()
            .start_github_device_flow(&hostname, &client_id, preset, tok)
            .await?;
        Ok(FfiDeviceFlowSession {
            hostname: session.hostname,
            client_id: session.client_id,
            device_code: session.device_code,
            user_code: session.user_code,
            verification_uri: session.verification_uri.to_string(),
            interval_secs: session.interval_secs,
            expires_at_iso: session.expires_at.to_rfc3339(),
        })
    }

    pub async fn poll_github_device_flow(
        &self,
        session: FfiDeviceFlowSession,
        is_custom_app: bool,
        cancel: Option<Arc<FfiCancelToken>>,
    ) -> Result<FfiDeviceFlowPollResult, FfiError> {
        let verification_uri =
            url::Url::parse(&session.verification_uri).map_err(|e| FfiError::InvalidInput {
                message: format!("invalid verification_uri: {e}"),
            })?;
        let expires_at = chrono::DateTime::parse_from_rfc3339(&session.expires_at_iso)
            .map(|d| d.with_timezone(&chrono::Utc))
            .map_err(|e| FfiError::InvalidInput {
                message: format!("invalid expires_at: {e}"),
            })?;
        let mut core_session = DeviceFlowSession {
            hostname: session.hostname,
            client_id: session.client_id,
            device_code: session.device_code,
            user_code: session.user_code,
            verification_uri,
            interval_secs: session.interval_secs,
            expires_at,
        };
        let tok = cancel.as_ref().map(|c| &c.token);
        match self
            .engine
            .accounts()
            .poll_github_device_flow(&mut core_session, is_custom_app, tok)
            .await?
        {
            Ok(acct) => Ok(FfiDeviceFlowPollResult {
                authorized: true,
                next_interval_secs: 0,
                account: Some(FfiAccount::from(&acct)),
            }),
            Err(delay) => Ok(FfiDeviceFlowPollResult {
                authorized: false,
                next_interval_secs: delay.as_secs(),
                account: None,
            }),
        }
    }

    pub async fn discover_github_cli_accounts(
        &self,
        hostname: String,
        cancel: Option<Arc<FfiCancelToken>>,
    ) -> Result<Vec<FfiGhCliAccount>, FfiError> {
        let tok = cancel.as_ref().map(|c| &c.token);
        let found = self
            .engine
            .accounts()
            .discover_github_cli_accounts(&hostname, tok)
            .await?;
        Ok(found
            .into_iter()
            .map(|a| match a.identity {
                GitHubCliIdentity::Account { login } => FfiGhCliAccount {
                    kind: "account".to_string(),
                    login: Some(login),
                    active: a.active,
                    token_source: a.token_source,
                },
                GitHubCliIdentity::Environment => FfiGhCliAccount {
                    kind: "environment".to_string(),
                    login: None,
                    active: a.active,
                    token_source: a.token_source,
                },
            })
            .collect())
    }

    pub async fn add_account_github_cli(
        &self,
        hostname: String,
        identity_kind: Option<String>,
        cli_login: Option<String>,
        cancel: Option<Arc<FfiCancelToken>>,
    ) -> Result<FfiAccount, FfiError> {
        let identity = match identity_kind.as_deref() {
            Some("environment") => Some(GitHubCliIdentity::Environment),
            _ => cli_login.map(|login| GitHubCliIdentity::Account { login }),
        };
        let tok = cancel.as_ref().map(|c| &c.token);
        let acct = self
            .engine
            .accounts()
            .add_github_cli(&hostname, identity, tok)
            .await?;
        Ok(FfiAccount::from(&acct))
    }

    pub async fn remove_account(&self, account_id: String) -> Result<bool, FfiError> {
        self.engine
            .accounts()
            .remove(&AccountId::from_raw(account_id))
            .await
            .map_err(FfiError::from)
    }

    pub async fn set_primary_account(&self, account_id: String) -> Result<(), FfiError> {
        self.engine
            .accounts()
            .set_primary(&AccountId::from_raw(account_id))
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
        let min_u = match min_notify_urgency.as_deref().map(str::trim) {
            Some(s) if !s.is_empty() => {
                Some(Urgency::from_str(s).map_err(|msg| FfiError::InvalidInput { message: msg })?)
            }
            _ => None,
        };
        let acct = self
            .engine
            .accounts()
            .set_delivery_policy(
                &AccountId::from_raw(account_id),
                Some(AccountDeliveryPolicy {
                    include_in_badge,
                    notify_os,
                    min_notify_urgency: min_u,
                }),
            )
            .await?;
        Ok(FfiAccount::from(&acct))
    }

    pub async fn refresh_account_metadata(
        &self,
        account_id: String,
        cancel: Option<Arc<FfiCancelToken>>,
    ) -> Result<FfiAccount, FfiError> {
        let tok = cancel.as_ref().map(|c| &c.token);
        let acct = self
            .engine
            .accounts()
            .refresh_metadata(&AccountId::from_raw(account_id), tok)
            .await?;
        Ok(FfiAccount::from(&acct))
    }

    pub fn account_web_urls(&self, account_id: String) -> Result<FfiAccountWebUrls, FfiError> {
        let urls = self
            .engine
            .capabilities()
            .web_urls(&AccountId::from_raw(account_id))?;
        Ok(FfiAccountWebUrls {
            profile: urls.profile.map(|u| u.to_string()),
            settings: urls.settings.map(|u| u.to_string()),
            issues: urls.issues.map(|u| u.to_string()),
            pull_requests: urls.pull_requests.map(|u| u.to_string()),
            notifications: urls.notifications.map(|u| u.to_string()),
            pat_settings: urls.pat_settings.map(|u| u.to_string()),
        })
    }

    // ---- Notifications ----

    pub fn query_notifications(&self, params: FfiQueryParams) -> Vec<FfiNotification> {
        let query = self.build_query(params);
        self.engine
            .notifications()
            .query(&query)
            .iter()
            .map(FfiNotification::from)
            .collect()
    }

    pub fn query_grouped_notifications(&self, params: FfiQueryParams) -> Vec<FfiRepositoryGroup> {
        let query = self.build_query(params);
        self.engine
            .notifications()
            .query_grouped(&query)
            .iter()
            .map(FfiRepositoryGroup::from)
            .collect()
    }

    pub fn query_groups(&self, params: FfiQueryParams) -> Vec<FfiNotificationGroup> {
        let query = self.build_query(params);
        self.engine
            .notifications()
            .query_groups(&query)
            .iter()
            .map(FfiNotificationGroup::from)
            .collect()
    }

    pub fn container_summaries(&self) -> Vec<FfiContainerSummary> {
        self.engine
            .notifications()
            .container_summaries()
            .iter()
            .map(FfiContainerSummary::from)
            .collect()
    }

    pub fn facet_counts(&self) -> FfiFacetCounts {
        FfiFacetCounts::from(&self.engine.notifications().facet_counts())
    }

    pub fn facet_counts_json(&self) -> Result<String, FfiError> {
        encode_json(&self.engine.notifications().facet_counts(), false, "facets")
    }

    pub async fn refresh(
        &self,
        force: bool,
        cancel: Option<Arc<FfiCancelToken>>,
    ) -> Result<FfiStateSnapshot, FfiError> {
        let tok = cancel.as_ref().map(|c| &c.token);
        let snap = self.engine.notifications().refresh(force, tok).await?;
        Ok(FfiStateSnapshot::from(&snap))
    }

    pub async fn mark_as_read(
        &self,
        account_id: String,
        notification_ids: Vec<String>,
        cancel: Option<Arc<FfiCancelToken>>,
    ) -> Result<FfiBulkActionReport, FfiError> {
        let tok = cancel.as_ref().map(|c| &c.token);
        let report = self
            .engine
            .notifications()
            .mark_as_read(&AccountId::from_raw(account_id), &notification_ids, tok)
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
            .engine
            .notifications()
            .mark_as_done(&AccountId::from_raw(account_id), &notification_ids, tok)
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
            .engine
            .notifications()
            .resolve(&AccountId::from_raw(account_id), &notification_ids, tok)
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
            .engine
            .notifications()
            .mark_repository(
                &AccountId::from_raw(account_id),
                &repository_full_name,
                as_done,
                tok,
            )
            .await?;
        Ok(report.into())
    }

    pub async fn mark_all(
        &self,
        as_done: bool,
        cancel: Option<Arc<FfiCancelToken>>,
    ) -> Result<FfiBulkActionReport, FfiError> {
        let tok = cancel.as_ref().map(|c| &c.token);
        let report = self.engine.notifications().mark_all(as_done, tok).await?;
        Ok(report.into())
    }

    pub async fn unsubscribe(
        &self,
        account_id: String,
        notification_id: String,
        cancel: Option<Arc<FfiCancelToken>>,
    ) -> Result<(), FfiError> {
        let tok = cancel.as_ref().map(|c| &c.token);
        self.engine
            .notifications()
            .unsubscribe(&AccountId::from_raw(account_id), &notification_id, tok)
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
        let intent = if shareable {
            UrlResolveIntent::Copy
        } else {
            UrlResolveIntent::Open
        };
        let url = self
            .engine
            .notifications()
            .resolve_url(
                &AccountId::from_raw(account_id),
                &notification_id,
                intent,
                tok,
            )
            .await?;
        Ok(url.to_string())
    }

    pub async fn open_notification(
        &self,
        account_id: String,
        notification_id: String,
        cancel: Option<Arc<FfiCancelToken>>,
    ) -> Result<String, FfiError> {
        let tok = cancel.as_ref().map(|c| &c.token);
        let url = self
            .engine
            .notifications()
            .open(&AccountId::from_raw(account_id), &notification_id, tok)
            .await?;
        Ok(url.to_string())
    }

    // ---- Configuration ----

    pub fn get_config_json(&self) -> Result<String, FfiError> {
        encode_json(&self.engine.config().get(), true, "config")
    }

    pub fn update_config_json(&self, json_str: &str) -> Result<String, FfiError> {
        let parsed: ForgeCueConfig =
            serde_json::from_str(json_str).map_err(|e| FfiError::InvalidInput {
                message: format!("invalid configuration JSON: {e}"),
            })?;
        let saved = self.engine.config().update(&parsed)?;
        encode_json(&saved, true, "config")
    }

    pub fn reload_config_json(&self) -> Result<String, FfiError> {
        let (cfg, _) = self.engine.config().reload();
        encode_json(&cfg, true, "config")
    }

    pub fn config_path(&self) -> String {
        self.engine.config().path().display().to_string()
    }

    pub fn config_check_json(&self) -> Result<String, FfiError> {
        encode_json(&self.engine.config().check_strict(), true, "config check")
    }

    pub fn local_account_filters(&self) -> Vec<String> {
        self.engine
            .config()
            .local_account_filters()
            .into_iter()
            .map(|id| id.to_string())
            .collect()
    }

    pub async fn set_local_account_filters(
        &self,
        account_ids: Vec<String>,
    ) -> Result<(), FfiError> {
        let ids = account_ids.into_iter().map(AccountId::from_raw).collect();
        self.engine
            .config()
            .set_local_account_filters(ids)
            .await
            .map_err(FfiError::from)
    }

    pub fn validate_search_token(&self, raw: &str) -> Result<String, FfiError> {
        SearchToken::parse(raw)
            .map(|t| t.canonical())
            .map_err(|msg| FfiError::InvalidInput { message: msg })
    }

    pub fn import_gitify_config(&self, path: String) -> Result<Vec<String>, FfiError> {
        let (_, warnings) = self.engine.config().import_gitify(&PathBuf::from(path))?;
        Ok(warnings)
    }

    pub fn reset_settings(&self) -> Result<String, FfiError> {
        let cfg = self.engine.config().reset_settings()?;
        encode_json(&cfg, true, "config")
    }

    pub fn reset_config_file(&self) -> Result<String, FfiError> {
        let cfg = self.engine.config().reset_file()?;
        encode_json(&cfg, true, "config")
    }

    pub async fn full_reset(&self) -> Result<(), FfiError> {
        self.engine
            .config()
            .full_reset()
            .await
            .map_err(FfiError::from)
    }
}

impl FfiEngine {
    fn build_query(&self, params: FfiQueryParams) -> NotificationQuery {
        let cfg = self.engine.config().get();
        let accounts = if params.account_ids.is_empty() {
            self.engine.config().local_account_filters()
        } else {
            params
                .account_ids
                .into_iter()
                .map(AccountId::from_raw)
                .collect()
        };
        let extra_reasons: Vec<NotificationReason> = params
            .reasons
            .iter()
            .map(|code| NotificationReason::from_code(code))
            .collect();
        let forges: Vec<ForgeKind> = params
            .forges
            .iter()
            .filter_map(|raw| ForgeKind::from_str(raw).ok())
            .collect();
        let source_categories: Vec<SourceCategory> = params
            .source_categories
            .iter()
            .filter_map(|raw| SourceCategory::from_str(raw).ok())
            .collect();
        let urgencies: Vec<Urgency> = params
            .urgencies
            .iter()
            .filter_map(|raw| Urgency::from_str(raw).ok())
            .collect();
        let category = params
            .category
            .as_deref()
            .and_then(InboxCategory::from_slug);
        let group_by = params
            .group_by
            .as_deref()
            .and_then(|s| GroupBy::from_str(s).ok())
            .unwrap_or(cfg.ui.group_by);
        let sort_order = SortOrder::from_str(&params.sort_order).unwrap_or(SortOrder::Stabilized);
        NotificationQuery {
            filters: FilterSet {
                portable: cfg.filters,
                accounts,
                search_query: params.search_query,
                unread_only: params.unread_only,
                extra_reasons,
                forges,
                source_categories,
                urgencies,
                repository: params.repository,
                category,
            },
            group_by,
            sort_order,
            apply_account_filter: params.apply_account_filter,
            deduplicate_by_url: params.deduplicate_by_url,
            limit: params.limit.map(|v| v as usize),
            offset: 0,
        }
    }
}

impl Drop for FfiEngine {
    fn drop(&mut self) {
        self.shutdown_cancel.cancel();
        self.engine.request_shutdown();
        if let Ok(mut tasks) = self.observer_tasks.try_lock() {
            tasks.abort_all();
        }
        ACTIVE_ENGINE_INSTANCES.fetch_sub(1, Ordering::SeqCst);
    }
}
