//! Engine handle, private Tokio runtime, cancellation tokens, device-flow handle, and event loop.

use std::ffi::{c_char, c_void};
use std::path::PathBuf;
use std::ptr;
use std::str::FromStr;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::time::Duration;

use forgecue::{
    Account, AccountDeliveryPolicy, AccountId, CancellationToken, DeviceFlowPollResult,
    DeviceFlowSession, Engine, EngineConfig, EngineStateSnapshot, ErrorKind, EventStreamItem,
    EventSubscription, FilterSet, ForgeCueConfig, ForgeKind, GitHubCliIdentity, GitHubScopePreset,
    GroupBy, InboxCategory, NotificationQuery, NotificationReason, ProgressSubscription,
    SearchToken, SecretToken, SortOrder, SourceCategory, Urgency, UrlResolveIntent,
};
use serde::Serialize;
use tokio::runtime::{Handle, Runtime};
use tokio::task::JoinSet;
use tracing::warn;

use crate::error::{CabiError, to_c_string};
use crate::types::{
    AddAccountGhCliRequest, AddAccountPatRequest, AddAccountPublicRequest, CabiAccount,
    CabiAccountWebUrls, CabiBulkActionReport, CabiContainerSummary, CabiDeviceFlowInfo,
    CabiDeviceFlowPollResult, CabiEngineConfig, CabiFacetCounts, CabiGhCliAccount,
    CabiNotification, CabiNotificationGroup, CabiProviderDescriptor, CabiQueryParams,
    CabiRepositoryGroup, CabiStateEvent, CabiStateSnapshot, CabiSyncProgress,
    MarkRepositoryRequest, NotificationIdsRequest, SetDeliveryPolicyRequest,
    StartDeviceFlowRequest,
};

const OBSERVER_SHUTDOWN_TIMEOUT: Duration = Duration::from_secs(3);

pub(crate) static ACTIVE_CABI_ENGINE_INSTANCES: AtomicUsize = AtomicUsize::new(0);

/// Async JSON callback type matching `forgecue_cabi.h`.
pub type ForgeCueAsyncCallback = Option<
    unsafe extern "C" fn(
        user_data: *mut c_void,
        ok: i32,
        data_json: *const c_char,
        error_json: *const c_char,
    ),
>;

/// Async device-flow start callback type matching `forgecue_cabi.h`.
pub type ForgeCueDeviceFlowStartCallback = Option<
    unsafe extern "C" fn(
        user_data: *mut c_void,
        ok: i32,
        session: *mut ForgeCueDeviceFlowSession,
        info_json: *const c_char,
        error_json: *const c_char,
    ),
>;

/// State-event callback matching `forgecue_cabi.h`.
pub type ForgeCueEventCallback =
    Option<unsafe extern "C" fn(user_data: *mut c_void, event_json: *const c_char)>;

/// Coalescing progress callback matching `forgecue_cabi.h`.
pub type ForgeCueProgressCallback =
    Option<unsafe extern "C" fn(user_data: *mut c_void, progress_json: *const c_char)>;

/// Resync-required callback matching `forgecue_cabi.h`.
pub type ForgeCueResyncCallback =
    Option<unsafe extern "C" fn(user_data: *mut c_void, latest_revision: u64)>;

/// User-data finalizer invoked once after all observer callbacks complete.
pub type ForgeCueUserDataDrop = Option<unsafe extern "C" fn(user_data: *mut c_void)>;

/// Cooperative cancellation token exposed as an opaque C handle.
pub struct ForgeCueCancelToken {
    pub(crate) token: CancellationToken,
}

impl ForgeCueCancelToken {
    pub(crate) fn new() -> Self {
        Self {
            token: CancellationToken::new(),
        }
    }
}

/// Active event subscription exposed as an opaque C handle.
pub struct ForgeCueSubscription {
    pub(crate) initial_snapshot: CabiStateSnapshot,
    pub(crate) cancel: CancellationToken,
}

impl Drop for ForgeCueSubscription {
    fn drop(&mut self) {
        self.cancel.cancel();
    }
}

/// Shared interior state for [`ForgeCueDeviceFlowSession`], safely cloneable across `.await`.
pub(crate) struct DeviceFlowSessionInner {
    hostname: String,
    client_id: String,
    user_code: String,
    verification_uri: String,
    expires_at_iso: String,
    interval_secs: AtomicU64,
    pub(crate) session: tokio::sync::Mutex<DeviceFlowSession>,
}

impl DeviceFlowSessionInner {
    pub(crate) fn info(&self) -> CabiDeviceFlowInfo {
        CabiDeviceFlowInfo {
            hostname: self.hostname.clone(),
            client_id: self.client_id.clone(),
            user_code: self.user_code.clone(),
            verification_uri: self.verification_uri.clone(),
            interval_secs: self.interval_secs.load(Ordering::SeqCst),
            expires_at_iso: self.expires_at_iso.clone(),
        }
    }

    pub(crate) fn update_interval_secs(&self, secs: u64) {
        self.interval_secs.store(secs, Ordering::SeqCst);
    }
}

/// Opaque GitHub OAuth Device Flow handle keeping `device_code` strictly inside Rust memory.
pub struct ForgeCueDeviceFlowSession {
    pub(crate) inner: Arc<DeviceFlowSessionInner>,
}

impl ForgeCueDeviceFlowSession {
    pub(crate) fn from_core(session: DeviceFlowSession) -> Self {
        let hostname = session.hostname.clone();
        let client_id = session.client_id.clone();
        let user_code = session.user_code.clone();
        let verification_uri = session.verification_uri.to_string();
        let expires_at_iso = session.expires_at.to_rfc3339();
        let interval_secs = AtomicU64::new(session.interval_secs);
        Self {
            inner: Arc::new(DeviceFlowSessionInner {
                hostname,
                client_id,
                user_code,
                verification_uri,
                expires_at_iso,
                interval_secs,
                session: tokio::sync::Mutex::new(session),
            }),
        }
    }

    pub(crate) fn info(&self) -> CabiDeviceFlowInfo {
        self.inner.info()
    }
}

/// Shared interior state captured by background async tasks (intentionally excludes `Runtime`).
pub(crate) struct EngineInner {
    pub(crate) engine: Engine,
    pub(crate) observer_tasks: std::sync::Mutex<JoinSet<()>>,
    pub(crate) shutting_down: AtomicBool,
    pub(crate) shutdown_cancel: CancellationToken,
}

/// Primary opaque C handle owning a private Tokio runtime and shared interior engine state.
pub struct ForgeCueEngine {
    pub(crate) inner: Arc<EngineInner>,
    runtime: Option<Runtime>,
}

impl ForgeCueEngine {
    pub(crate) fn new(config: CabiEngineConfig) -> Result<Self, CabiError> {
        let github_override = parse_loopback_github_override(&config)?;
        let mut sdk_cfg = EngineConfig::new()
            .with_in_memory_storage(config.in_memory_storage)
            .with_in_memory_credentials(config.in_memory_credentials)
            .with_background_scheduler(config.enable_background_scheduler);
        if github_override.is_some() {
            sdk_cfg = sdk_cfg.with_in_memory_config(true);
        }
        if let Some(storage_dir) = config.storage_dir
            && !storage_dir.trim().is_empty()
        {
            sdk_cfg = sdk_cfg.with_storage_dir(PathBuf::from(storage_dir));
        }
        if let Some(config_path) = config.config_path
            && !config_path.trim().is_empty()
        {
            sdk_cfg = sdk_cfg.with_config_path(PathBuf::from(config_path));
        }

        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .thread_name("forgecue-cabi")
            .enable_all()
            .build()
            .map_err(|e| {
                CabiError::core(
                    ErrorKind::Unknown,
                    format!("failed to create async runtime: {e}"),
                )
            })?;

        let mut builder = Engine::builder().config(sdk_cfg);
        if let Some(base_url) = github_override {
            builder = builder.with_adapter_factory(move |http| {
                Arc::new(forgecue_adapters::GitHubAdapter::with_base_url_override(
                    http.clone(),
                    base_url,
                ))
            });
        }
        let engine = builder.build()?;
        ACTIVE_CABI_ENGINE_INSTANCES.fetch_add(1, Ordering::SeqCst);
        Ok(Self {
            inner: Arc::new(EngineInner {
                engine,
                observer_tasks: std::sync::Mutex::new(JoinSet::new()),
                shutting_down: AtomicBool::new(false),
                shutdown_cancel: CancellationToken::new(),
            }),
            runtime: Some(runtime),
        })
    }

    pub(crate) fn block_on<F: Future>(&self, fut: F) -> Result<F::Output, CabiError> {
        let Some(rt) = &self.runtime else {
            return Err(CabiError::not_running());
        };
        Ok(rt.block_on(fut))
    }

    pub(crate) fn spawn_json<F, Fut, T>(
        &self,
        cb: ForgeCueAsyncCallback,
        user_data: *mut c_void,
        op: F,
    ) where
        F: FnOnce(Arc<EngineInner>) -> Fut + Send + 'static,
        Fut: Future<Output = Result<T, CabiError>> + Send + 'static,
        T: Serialize + Send + 'static,
    {
        let mut guard = AsyncCallbackGuard::new(cb, user_data as usize);
        let Some(rt) = &self.runtime else {
            guard.deliver::<T>(Err(CabiError::not_running()));
            return;
        };
        let inner = Arc::clone(&self.inner);
        rt.spawn(async move {
            let res = op(inner).await;
            let slot = Arc::new(std::sync::Mutex::new(Some((guard, res))));
            let slot_bg = Arc::clone(&slot);
            if tokio::task::spawn_blocking(move || {
                if let Some((mut guard, res)) = slot_bg
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .take()
                {
                    guard.deliver(res);
                }
            })
            .await
            .is_err()
                && let Some((mut guard, res)) = slot
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .take()
            {
                guard.deliver(res);
            }
        });
    }

    pub(crate) fn spawn_device_flow_start(
        &self,
        req: StartDeviceFlowRequest,
        cancel: Option<CancellationToken>,
        cb: ForgeCueDeviceFlowStartCallback,
        user_data: *mut c_void,
    ) {
        let mut guard = DeviceFlowStartCallbackGuard::new(cb, user_data as usize);
        let Some(rt) = &self.runtime else {
            guard.deliver(Err(CabiError::not_running()));
            return;
        };
        let inner = Arc::clone(&self.inner);
        rt.spawn(async move {
            let preset = if req.full_scopes {
                GitHubScopePreset::Full
            } else {
                GitHubScopePreset::PublicOnly
            };
            let res = inner
                .engine
                .accounts()
                .start_github_device_flow(&req.hostname, &req.client_id, preset, cancel.as_ref())
                .await
                .map(ForgeCueDeviceFlowSession::from_core)
                .map_err(CabiError::from);
            let slot = Arc::new(std::sync::Mutex::new(Some((guard, res))));
            let slot_bg = Arc::clone(&slot);
            if tokio::task::spawn_blocking(move || {
                if let Some((mut guard, res)) = slot_bg
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .take()
                {
                    guard.deliver(res);
                }
            })
            .await
            .is_err()
                && let Some((mut guard, res)) = slot
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .take()
            {
                guard.deliver(res);
            }
        });
    }

    pub(crate) fn subscribe(
        &self,
        on_event: ForgeCueEventCallback,
        on_progress: ForgeCueProgressCallback,
        on_resync: ForgeCueResyncCallback,
        on_drop: ForgeCueUserDataDrop,
        user_data: *mut c_void,
    ) -> Result<ForgeCueSubscription, CabiError> {
        if self.inner.shutting_down.load(Ordering::SeqCst)
            || self.inner.shutdown_cancel.is_cancelled()
        {
            return Err(CabiError::not_running());
        }
        let Some(rt) = &self.runtime else {
            return Err(CabiError::not_running());
        };

        let (snap, sub) = self.inner.engine.events().subscribe_with_snapshot();
        let progress_rx = self.inner.engine.events().subscribe_progress();
        let initial_snapshot = self.inner.map_snapshot(&snap);

        let mut tasks = self
            .inner
            .observer_tasks
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        while tasks.try_join_next().is_some() {}
        if self.inner.shutting_down.load(Ordering::SeqCst)
            || self.inner.shutdown_cancel.is_cancelled()
        {
            return Err(CabiError::not_running());
        }

        let sub_cancel = CancellationToken::new();
        let child_cancel = sub_cancel.child_token();
        let shutdown = self.inner.shutdown_cancel.clone();
        let callbacks = Arc::new(ObserverCallbacks {
            on_event,
            on_progress,
            on_resync,
            on_drop,
            user_data: user_data as usize,
            runtime_handle: rt.handle().clone(),
        });

        tasks.spawn_on(
            run_observer_loop(sub, progress_rx, callbacks, child_cancel, shutdown),
            rt.handle(),
        );
        drop(tasks);

        Ok(ForgeCueSubscription {
            initial_snapshot,
            cancel: sub_cancel,
        })
    }
}

impl Drop for ForgeCueEngine {
    fn drop(&mut self) {
        self.inner.shutting_down.store(true, Ordering::SeqCst);
        self.inner.shutdown_cancel.cancel();
        self.inner.engine.request_shutdown();
        {
            let mut tasks = self
                .inner
                .observer_tasks
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            tasks.abort_all();
        }
        if let Some(rt) = self.runtime.take() {
            if tokio::runtime::Handle::try_current().is_ok() {
                rt.shutdown_background();
            } else {
                rt.shutdown_timeout(OBSERVER_SHUTDOWN_TIMEOUT);
            }
        }
        ACTIVE_CABI_ENGINE_INSTANCES.fetch_sub(1, Ordering::SeqCst);
    }
}

impl EngineInner {
    pub(crate) async fn shutdown(&self) -> Result<(), CabiError> {
        self.shutting_down.store(true, Ordering::SeqCst);
        let engine_res = self.engine.shutdown().await.map_err(CabiError::from);
        let mut tasks = {
            let mut guard = self
                .observer_tasks
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            std::mem::take(&mut *guard)
        };
        let drain = async {
            while let Some(res) = tasks.join_next().await {
                if let Err(err) = res
                    && !err.is_cancelled()
                {
                    warn!(error = %err, "C ABI observer task exited with join error");
                }
            }
        };
        if tokio::time::timeout(OBSERVER_SHUTDOWN_TIMEOUT, drain)
            .await
            .is_err()
        {
            warn!(
                "timed out waiting for C ABI observers during shutdown; aborting remaining tasks"
            );
            self.shutdown_cancel.cancel();
            tasks.abort_all();
        }
        self.shutdown_cancel.cancel();
        engine_res
    }

    pub(crate) fn map_account(&self, a: &Account) -> CabiAccount {
        let mut dto = CabiAccount::from(a);
        if let Ok(caps) = self.engine.capabilities().for_account(&a.id) {
            dto.capabilities = caps.into();
        }
        if let Ok(scopes) = self.engine.capabilities().scope_status(&a.id) {
            dto.scope_status = scopes.into();
        }
        dto
    }

    pub(crate) fn map_snapshot(&self, snap: &EngineStateSnapshot) -> CabiStateSnapshot {
        let mut dto = CabiStateSnapshot::from(snap);
        dto.accounts = snap.accounts.iter().map(|a| self.map_account(a)).collect();
        dto
    }

    pub(crate) fn list_providers(&self) -> Vec<CabiProviderDescriptor> {
        self.engine
            .capabilities()
            .providers()
            .iter()
            .map(CabiProviderDescriptor::from)
            .collect()
    }

    pub(crate) fn list_accounts(&self) -> Vec<CabiAccount> {
        self.engine
            .accounts()
            .list()
            .iter()
            .map(|a| self.map_account(a))
            .collect()
    }

    pub(crate) fn account_web_urls(
        &self,
        account_id: &str,
    ) -> Result<CabiAccountWebUrls, CabiError> {
        let urls = self
            .engine
            .capabilities()
            .web_urls(&AccountId::from_raw(account_id))?;
        Ok(CabiAccountWebUrls {
            profile: urls.profile.map(|u| u.to_string()),
            settings: urls.settings.map(|u| u.to_string()),
            issues: urls.issues.map(|u| u.to_string()),
            pull_requests: urls.pull_requests.map(|u| u.to_string()),
            notifications: urls.notifications.map(|u| u.to_string()),
            pat_settings: urls.pat_settings.map(|u| u.to_string()),
        })
    }

    pub(crate) fn query_notifications(
        &self,
        params: CabiQueryParams,
    ) -> Result<Vec<CabiNotification>, CabiError> {
        let query = self.build_query(params)?;
        Ok(self
            .engine
            .notifications()
            .query(&query)
            .iter()
            .map(CabiNotification::from)
            .collect())
    }

    pub(crate) fn query_grouped_notifications(
        &self,
        params: CabiQueryParams,
    ) -> Result<Vec<CabiRepositoryGroup>, CabiError> {
        let query = self.build_query(params)?;
        Ok(self
            .engine
            .notifications()
            .query_grouped(&query)
            .iter()
            .map(CabiRepositoryGroup::from)
            .collect())
    }

    pub(crate) fn query_groups(
        &self,
        params: CabiQueryParams,
    ) -> Result<Vec<CabiNotificationGroup>, CabiError> {
        let query = self.build_query(params)?;
        Ok(self
            .engine
            .notifications()
            .query_groups(&query)
            .iter()
            .map(CabiNotificationGroup::from)
            .collect())
    }

    pub(crate) fn container_summaries(&self) -> Vec<CabiContainerSummary> {
        self.engine
            .notifications()
            .container_summaries()
            .iter()
            .map(CabiContainerSummary::from)
            .collect()
    }

    pub(crate) fn facet_counts(&self) -> CabiFacetCounts {
        CabiFacetCounts::from(&self.engine.notifications().facet_counts())
    }

    pub(crate) fn get_config(&self) -> ForgeCueConfig {
        self.engine.config().get()
    }

    pub(crate) async fn update_config(&self, raw_json: &str) -> Result<ForgeCueConfig, CabiError> {
        let parsed: ForgeCueConfig = serde_json::from_str(raw_json)
            .map_err(|e| CabiError::invalid_input(format!("invalid configuration JSON: {e}")))?;
        self.engine
            .config()
            .update(&parsed)
            .await
            .map_err(CabiError::from)
    }

    pub(crate) async fn reload_config(&self) -> ForgeCueConfig {
        let (cfg, _) = self.engine.config().reload().await;
        cfg
    }

    pub(crate) fn config_path(&self) -> String {
        self.engine.config().path().display().to_string()
    }

    pub(crate) fn validate_search_token(raw: &str) -> Result<String, CabiError> {
        SearchToken::parse(raw)
            .map(|t| t.canonical())
            .map_err(CabiError::invalid_input)
    }

    pub(crate) async fn import_gitify_config(&self, path: &str) -> Result<Vec<String>, CabiError> {
        let (_, warnings) = self
            .engine
            .config()
            .import_gitify(&PathBuf::from(path))
            .await?;
        Ok(warnings)
    }

    pub(crate) async fn add_account_pat(
        &self,
        req: AddAccountPatRequest,
        cancel: Option<&CancellationToken>,
    ) -> Result<CabiAccount, CabiError> {
        let forge_kind = self.parse_forge_kind(&req.forge)?;
        let acct = self
            .engine
            .accounts()
            .add_personal_access_token(
                forge_kind,
                &req.hostname,
                SecretToken::from(req.token),
                req.username,
                cancel,
            )
            .await?;
        Ok(self.map_account(&acct))
    }

    pub(crate) async fn add_account_public(
        &self,
        req: AddAccountPublicRequest,
        cancel: Option<&CancellationToken>,
    ) -> Result<CabiAccount, CabiError> {
        let forge_kind = self.parse_forge_kind(&req.forge)?;
        let acct = self
            .engine
            .accounts()
            .add_public(forge_kind, &req.hostname, cancel)
            .await?;
        Ok(self.map_account(&acct))
    }

    pub(crate) async fn poll_github_device_flow(
        &self,
        session: &DeviceFlowSessionInner,
        is_custom_app: bool,
        cancel: Option<&CancellationToken>,
    ) -> Result<CabiDeviceFlowPollResult, CabiError> {
        let mut core_session = session.session.lock().await;
        let outcome = self
            .engine
            .accounts()
            .poll_github_device_flow(&mut core_session, is_custom_app, cancel)
            .await?;
        session.update_interval_secs(core_session.interval_secs);
        match outcome {
            DeviceFlowPollResult::Authorized(acct) => Ok(CabiDeviceFlowPollResult {
                authorized: true,
                next_interval_secs: 0,
                account: Some(self.map_account(acct.as_ref())),
            }),
            DeviceFlowPollResult::Pending { next_interval } => Ok(CabiDeviceFlowPollResult {
                authorized: false,
                next_interval_secs: next_interval.as_secs(),
                account: None,
            }),
            _ => Err(CabiError::core(
                ErrorKind::Unknown,
                "unexpected device flow poll outcome",
            )),
        }
    }

    pub(crate) async fn discover_github_cli_accounts(
        &self,
        hostname: &str,
        cancel: Option<&CancellationToken>,
    ) -> Result<Vec<CabiGhCliAccount>, CabiError> {
        let found = self
            .engine
            .accounts()
            .discover_github_cli_accounts(hostname, cancel)
            .await?;
        Ok(found
            .into_iter()
            .map(|a| match a.identity {
                GitHubCliIdentity::Account { login } => CabiGhCliAccount {
                    kind: "account".to_string(),
                    login: Some(login),
                    active: a.active,
                    token_source: a.token_source,
                },
                GitHubCliIdentity::Environment => CabiGhCliAccount {
                    kind: "environment".to_string(),
                    login: None,
                    active: a.active,
                    token_source: a.token_source,
                },
                _ => CabiGhCliAccount {
                    kind: "unknown".to_string(),
                    login: None,
                    active: a.active,
                    token_source: a.token_source,
                },
            })
            .collect())
    }

    pub(crate) async fn add_account_github_cli(
        &self,
        req: AddAccountGhCliRequest,
        cancel: Option<&CancellationToken>,
    ) -> Result<CabiAccount, CabiError> {
        let identity = match req.identity_kind.as_deref().map(str::trim) {
            None | Some("") => req
                .cli_login
                .map(|login| GitHubCliIdentity::Account { login }),
            Some(k) if k.eq_ignore_ascii_case("environment") => {
                Some(GitHubCliIdentity::Environment)
            }
            Some(k) if k.eq_ignore_ascii_case("account") => req
                .cli_login
                .map(|login| GitHubCliIdentity::Account { login }),
            Some(other) => {
                return Err(CabiError::invalid_input(format!(
                    "unknown GitHub CLI identity_kind '{other}' (expected 'account' or 'environment')"
                )));
            }
        };
        let acct = self
            .engine
            .accounts()
            .add_github_cli(&req.hostname, identity, cancel)
            .await?;
        Ok(self.map_account(&acct))
    }

    pub(crate) async fn set_account_delivery_policy(
        &self,
        req: SetDeliveryPolicyRequest,
    ) -> Result<CabiAccount, CabiError> {
        let min_u = match req.min_notify_urgency.as_deref().map(str::trim) {
            Some(s) if !s.is_empty() => {
                Some(Urgency::from_str(s).map_err(CabiError::invalid_input)?)
            }
            _ => None,
        };
        let acct = self
            .engine
            .accounts()
            .set_delivery_policy(
                &AccountId::from_raw(req.account_id),
                Some(AccountDeliveryPolicy {
                    include_in_badge: req.include_in_badge,
                    notify_os: req.notify_os,
                    min_notify_urgency: min_u,
                }),
            )
            .await?;
        Ok(self.map_account(&acct))
    }

    pub(crate) async fn mark_as_read(
        &self,
        req: NotificationIdsRequest,
        cancel: Option<&CancellationToken>,
    ) -> Result<CabiBulkActionReport, CabiError> {
        let report = self
            .engine
            .notifications()
            .mark_as_read(
                &AccountId::from_raw(req.account_id),
                &req.notification_ids,
                cancel,
            )
            .await?;
        Ok(report.into())
    }

    pub(crate) async fn mark_as_done(
        &self,
        req: NotificationIdsRequest,
        cancel: Option<&CancellationToken>,
    ) -> Result<CabiBulkActionReport, CabiError> {
        let report = self
            .engine
            .notifications()
            .mark_as_done(
                &AccountId::from_raw(req.account_id),
                &req.notification_ids,
                cancel,
            )
            .await?;
        Ok(report.into())
    }

    pub(crate) async fn resolve_notifications(
        &self,
        req: NotificationIdsRequest,
        cancel: Option<&CancellationToken>,
    ) -> Result<CabiBulkActionReport, CabiError> {
        let report = self
            .engine
            .notifications()
            .resolve(
                &AccountId::from_raw(req.account_id),
                &req.notification_ids,
                cancel,
            )
            .await?;
        Ok(report.into())
    }

    pub(crate) async fn mark_repository(
        &self,
        req: MarkRepositoryRequest,
        cancel: Option<&CancellationToken>,
    ) -> Result<CabiBulkActionReport, CabiError> {
        let report = self
            .engine
            .notifications()
            .mark_repository(
                &AccountId::from_raw(req.account_id),
                &req.repository_full_name,
                req.as_done,
                cancel,
            )
            .await?;
        Ok(report.into())
    }

    pub(crate) async fn resolve_notification_url(
        &self,
        account_id: &str,
        notification_id: &str,
        shareable: bool,
        cancel: Option<&CancellationToken>,
    ) -> Result<String, CabiError> {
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
                notification_id,
                intent,
                cancel,
            )
            .await?;
        Ok(url.to_string())
    }

    fn parse_forge_kind(&self, raw: &str) -> Result<ForgeKind, CabiError> {
        if let Ok(kind) = ForgeKind::from_str(raw) {
            return Ok(kind);
        }
        if let Ok(custom) = ForgeKind::custom(raw)
            && self.engine.capabilities().provider(&custom).is_some()
        {
            return Ok(custom);
        }
        Err(CabiError::invalid_input(format!(
            "unsupported forge '{raw}'"
        )))
    }

    fn build_query(&self, params: CabiQueryParams) -> Result<NotificationQuery, CabiError> {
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

        let mut extra_reasons = Vec::with_capacity(params.reasons.len());
        for code in &params.reasons {
            let trimmed = code.trim();
            let parsed = NotificationReason::from_code(trimmed);
            if parsed == NotificationReason::Other && !trimmed.eq_ignore_ascii_case("other") {
                return Err(CabiError::invalid_input(format!(
                    "unknown notification reason '{trimmed}'"
                )));
            }
            extra_reasons.push(parsed);
        }

        let mut forges = Vec::with_capacity(params.forges.len());
        for raw in &params.forges {
            forges.push(self.parse_forge_kind(raw)?);
        }

        let mut source_categories = Vec::with_capacity(params.source_categories.len());
        for raw in &params.source_categories {
            source_categories
                .push(SourceCategory::from_str(raw).map_err(CabiError::invalid_input)?);
        }

        let mut urgencies = Vec::with_capacity(params.urgencies.len());
        for raw in &params.urgencies {
            urgencies.push(Urgency::from_str(raw).map_err(CabiError::invalid_input)?);
        }

        let category = match params.category.as_deref().map(str::trim) {
            None | Some("") => None,
            Some(slug) => Some(InboxCategory::from_slug(slug).ok_or_else(|| {
                CabiError::invalid_input(format!("unknown inbox category '{slug}'"))
            })?),
        };

        let group_by = match params.group_by.as_deref().map(str::trim) {
            None | Some("") => cfg.ui.group_by,
            Some(raw) => GroupBy::from_str(raw).map_err(CabiError::invalid_input)?,
        };

        let sort_order = if params.sort_order.trim().is_empty() {
            SortOrder::Stabilized
        } else {
            SortOrder::from_str(&params.sort_order).map_err(CabiError::invalid_input)?
        };

        Ok(NotificationQuery {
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
        })
    }
}

struct AsyncCallbackGuard {
    cb: ForgeCueAsyncCallback,
    user_data_bits: usize,
    delivered: bool,
}

impl AsyncCallbackGuard {
    const fn new(cb: ForgeCueAsyncCallback, user_data_bits: usize) -> Self {
        Self {
            cb,
            user_data_bits,
            delivered: false,
        }
    }

    fn deliver<T: Serialize>(&mut self, res: Result<T, CabiError>) {
        if !self.delivered {
            self.delivered = true;
            deliver_async_result(self.cb, self.user_data_bits, res);
        }
    }
}

impl Drop for AsyncCallbackGuard {
    fn drop(&mut self) {
        if !self.delivered {
            self.delivered = true;
            let err = if std::thread::panicking() {
                CabiError::internal_panic()
            } else {
                CabiError::not_running()
            };
            deliver_async_result::<()>(self.cb, self.user_data_bits, Err(err));
        }
    }
}

struct DeviceFlowStartCallbackGuard {
    cb: ForgeCueDeviceFlowStartCallback,
    user_data_bits: usize,
    delivered: bool,
}

impl DeviceFlowStartCallbackGuard {
    const fn new(cb: ForgeCueDeviceFlowStartCallback, user_data_bits: usize) -> Self {
        Self {
            cb,
            user_data_bits,
            delivered: false,
        }
    }

    fn deliver(&mut self, res: Result<ForgeCueDeviceFlowSession, CabiError>) {
        if !self.delivered {
            self.delivered = true;
            deliver_device_flow_start(self.cb, self.user_data_bits, res);
        }
    }
}

impl Drop for DeviceFlowStartCallbackGuard {
    fn drop(&mut self) {
        if !self.delivered {
            self.delivered = true;
            let err = if std::thread::panicking() {
                CabiError::internal_panic()
            } else {
                CabiError::not_running()
            };
            deliver_device_flow_start(self.cb, self.user_data_bits, Err(err));
        }
    }
}

struct DropFinalizerGuard {
    on_drop: unsafe extern "C" fn(*mut c_void),
    user_data: usize,
    called: bool,
}

impl DropFinalizerGuard {
    const fn new(on_drop: unsafe extern "C" fn(*mut c_void), user_data: usize) -> Self {
        Self {
            on_drop,
            user_data,
            called: false,
        }
    }

    fn run(&mut self) {
        if !self.called {
            self.called = true;
            // SAFETY: Caller contract guarantees `on_drop` safely releases `user_data` once.
            unsafe { (self.on_drop)(self.user_data as *mut c_void) };
        }
    }
}

impl Drop for DropFinalizerGuard {
    fn drop(&mut self) {
        // Fallback when `spawn_blocking` drops the closure without running it (e.g. runtime shut down).
        self.run();
    }
}

struct ObserverCallbacks {
    on_event: ForgeCueEventCallback,
    on_progress: ForgeCueProgressCallback,
    on_resync: ForgeCueResyncCallback,
    on_drop: ForgeCueUserDataDrop,
    user_data: usize,
    runtime_handle: Handle,
}

impl Drop for ObserverCallbacks {
    fn drop(&mut self) {
        if let Some(drop_fn) = self.on_drop.take() {
            let mut guard = DropFinalizerGuard::new(drop_fn, self.user_data);
            drop(self.runtime_handle.spawn_blocking(move || {
                guard.run();
            }));
        }
    }
}

async fn run_observer_loop(
    mut sub: EventSubscription,
    mut progress_rx: ProgressSubscription,
    callbacks: Arc<ObserverCallbacks>,
    child_cancel: CancellationToken,
    shutdown: CancellationToken,
) {
    let mut progress_open = true;
    loop {
        tokio::select! {
            () = child_cancel.cancelled() => break,
            () = shutdown.cancelled() => break,
            item = sub.recv() => {
                match item {
                    Some(EventStreamItem::Event(ev)) => {
                        if let Some(cabi_ev) = CabiStateEvent::try_from_core(ev)
                            && let Ok(json) = serde_json::to_string(&cabi_ev)
                            && let Some(on_event) = callbacks.on_event
                        {
                            let cb_ref = Arc::clone(&callbacks);
                            let _ = tokio::task::spawn_blocking(move || {
                                let cstr = to_c_string(json);
                                // SAFETY: Borrowed CString pointer stays valid for call duration.
                                unsafe { on_event(cb_ref.user_data as *mut c_void, cstr.as_ptr()) };
                            }).await;
                        }
                    }
                    Some(EventStreamItem::ResyncRequired { latest_revision }) => {
                        if let Some(on_resync) = callbacks.on_resync {
                            let cb_ref = Arc::clone(&callbacks);
                            let _ = tokio::task::spawn_blocking(move || {
                                // SAFETY: Caller guarantees `on_resync` accepts `user_data`.
                                unsafe { on_resync(cb_ref.user_data as *mut c_void, latest_revision) };
                            }).await;
                        }
                    }
                    Some(_) => {}
                    None => break,
                }
            }
            changed = progress_rx.changed(), if progress_open => {
                match changed {
                    Some(p) => {
                        let dto = CabiSyncProgress::from(p);
                        if let Ok(json) = serde_json::to_string(&dto)
                            && let Some(on_progress) = callbacks.on_progress
                        {
                            let cb_ref = Arc::clone(&callbacks);
                            let _ = tokio::task::spawn_blocking(move || {
                                let cstr = to_c_string(json);
                                // SAFETY: Borrowed CString pointer stays valid for call duration.
                                unsafe { on_progress(cb_ref.user_data as *mut c_void, cstr.as_ptr()) };
                            }).await;
                        }
                    }
                    None => {
                        progress_open = false;
                    }
                }
            }
        }
    }

    // Offload `on_drop` to the blocking pool and await completion so graceful `shutdown()`
    // guarantees `on_drop` finishes before returning while never blocking a Tokio worker.
    if let Ok(mut cb) = Arc::try_unwrap(callbacks)
        && let Some(drop_fn) = cb.on_drop.take()
    {
        let mut guard = DropFinalizerGuard::new(drop_fn, cb.user_data);
        let _ = tokio::task::spawn_blocking(move || {
            guard.run();
        })
        .await;
    }
}

pub(crate) fn deliver_async_result<T: Serialize>(
    cb: ForgeCueAsyncCallback,
    user_data_bits: usize,
    res: Result<T, CabiError>,
) {
    let Some(cb) = cb else {
        return;
    };
    let ud = user_data_bits as *mut c_void;
    match res {
        Ok(val) => match serde_json::to_string(&val) {
            Ok(json) => {
                let cstr = to_c_string(json);
                // SAFETY: Borrowed CString pointer remains alive until `cb` returns.
                unsafe { cb(ud, 1, cstr.as_ptr(), ptr::null()) };
            }
            Err(e) => {
                let err = CabiError::core(
                    ErrorKind::Unknown,
                    format!("failed to serialize async response: {e}"),
                );
                let cstr = to_c_string(err.to_json());
                // SAFETY: Borrowed CString pointer remains alive until `cb` returns.
                unsafe { cb(ud, 0, ptr::null(), cstr.as_ptr()) };
            }
        },
        Err(err) => {
            let cstr = to_c_string(err.to_json());
            // SAFETY: Borrowed CString pointer remains alive until `cb` returns.
            unsafe { cb(ud, 0, ptr::null(), cstr.as_ptr()) };
        }
    }
}

fn deliver_device_flow_start(
    cb: ForgeCueDeviceFlowStartCallback,
    user_data_bits: usize,
    res: Result<ForgeCueDeviceFlowSession, CabiError>,
) {
    let Some(cb) = cb else {
        return;
    };
    let ud = user_data_bits as *mut c_void;
    match res {
        Ok(session) => {
            let info_json = serde_json::to_string(&session.info()).unwrap_or_else(|_| "{}".into());
            let info_cstr = to_c_string(info_json);
            let session_ptr = Box::into_raw(Box::new(session));
            // SAFETY: Transfers `session_ptr` ownership to caller; `info_cstr` is borrowed.
            unsafe { cb(ud, 1, session_ptr, info_cstr.as_ptr(), ptr::null()) };
        }
        Err(err) => {
            let err_cstr = to_c_string(err.to_json());
            // SAFETY: Borrowed error JSON pointer remains alive until `cb` returns.
            unsafe { cb(ud, 0, ptr::null_mut(), ptr::null(), err_cstr.as_ptr()) };
        }
    }
}

fn parse_loopback_github_override(
    config: &CabiEngineConfig,
) -> Result<Option<url::Url>, CabiError> {
    let Some(raw) = config
        .github_api_base_override
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    else {
        return Ok(None);
    };
    if !config.in_memory_storage || !config.in_memory_credentials {
        return Err(CabiError::invalid_input(
            "githubApiBaseOverride requires both inMemoryStorage and inMemoryCredentials",
        ));
    }
    if config
        .storage_dir
        .as_deref()
        .is_some_and(|s| !s.trim().is_empty())
        || config
            .config_path
            .as_deref()
            .is_some_and(|s| !s.trim().is_empty())
    {
        return Err(CabiError::invalid_input(
            "githubApiBaseOverride cannot be combined with storageDir or configPath",
        ));
    }
    let parsed = url::Url::parse(raw)
        .map_err(|e| CabiError::invalid_input(format!("invalid githubApiBaseOverride URL: {e}")))?;
    if parsed.scheme() != "http" {
        return Err(CabiError::invalid_input(
            "githubApiBaseOverride must use http:// on a loopback address",
        ));
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err(CabiError::invalid_input(
            "githubApiBaseOverride must not contain embedded credentials",
        ));
    }
    if parsed.query().is_some() || parsed.fragment().is_some() {
        return Err(CabiError::invalid_input(
            "githubApiBaseOverride must not contain query parameters or fragments",
        ));
    }
    if parsed.port().is_none() || parsed.port() == Some(0) {
        return Err(CabiError::invalid_input(
            "githubApiBaseOverride must specify an explicit non-zero port",
        ));
    }
    let is_numeric_loopback = matches!(
        parsed.host(),
        Some(url::Host::Ipv4(ip)) if ip.is_loopback()
    ) || matches!(
        parsed.host(),
        Some(url::Host::Ipv6(ip)) if ip.is_loopback()
    );
    if !is_numeric_loopback {
        return Err(CabiError::invalid_input(
            "githubApiBaseOverride must target a numeric loopback IP (127.0.0.1 or [::1])",
        ));
    }
    Ok(Some(parsed))
}
