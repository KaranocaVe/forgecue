//! Shared command, query, device-flow, observer-loop, and lifecycle core for FFI and C-ABI.

use std::collections::HashMap;
use std::fmt;
use std::future::Future;
use std::hash::BuildHasher;
use std::path::PathBuf;
use std::str::FromStr;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;

use forgecue::{
    AccountDeliveryPolicy, AccountId, CancellationToken, ConfigCheck, DeviceFlowPollResult,
    DeviceFlowSession, Engine, EngineConfig, ErrorKind, EventStreamItem, EventSubscription,
    FilterFacetCounts, FilterSet, ForgeCueConfig, ForgeKind, GitHubCliIdentity, GitHubScopePreset,
    GroupBy, InboxCategory, JsonValue, NotificationQuery, NotificationReason, ProgressSubscription,
    ProviderDescriptor, SecretToken, SortOrder, SourceCategory, Urgency, Url, UrlResolveIntent,
};
use tokio::runtime::{Handle, Runtime};
use tokio::task::JoinSet;
use tracing::warn;

use crate::dto::{
    BridgeAccount, BridgeAccountWebUrls, BridgeActionReport, BridgeContainerSummary,
    BridgeDeviceFlowInfo, BridgeDeviceFlowPollResult, BridgeDiscoveredGhCliAccount,
    BridgeEngineConfig, BridgeFacetCounts, BridgeNotification, BridgeNotificationGroup,
    BridgeProviderDescriptor, BridgeQueryParams, BridgeRepositoryGroup, BridgeStateEvent,
    BridgeStateSnapshot, BridgeSyncProgress, build_account_caps_map, build_provider_map,
    map_account, map_notification_group_with_caps, map_notification_with_caps,
    map_repository_group_with_caps, map_snapshot, map_state_event_with_engine,
};
use crate::error::{BridgeError, encode_json};

/// Bounded shutdown drain timeout for foreign observer tasks.
pub const OBSERVER_SHUTDOWN_TIMEOUT: Duration = Duration::from_secs(3);

/// Observer callback abstraction implemented thinly by `forgecue-ffi` and `forgecue-cabi`.
pub trait BridgeObserver: Send + Sync + 'static {
    fn on_event(&self, event: BridgeStateEvent);
    fn on_progress(&self, progress: BridgeSyncProgress);
    fn on_resync_required(&self, latest_revision: u64);
    /// Invoked once on the blocking pool when the observer loop terminates cleanly.
    fn on_finished(&self) {}
}

/// Active subscription handle cancelling the observer loop on `unsubscribe()` or `Drop`.
pub struct BridgeSubscription {
    initial_snapshot: BridgeStateSnapshot,
    cancel: CancellationToken,
}

impl BridgeSubscription {
    pub fn initial_snapshot(&self) -> &BridgeStateSnapshot {
        &self.initial_snapshot
    }

    pub fn unsubscribe(&self) {
        self.cancel.cancel();
    }
}

impl Drop for BridgeSubscription {
    fn drop(&mut self) {
        self.cancel.cancel();
    }
}

struct BridgeDeviceFlowSessionInner {
    hostname: String,
    client_id: String,
    user_code: String,
    verification_uri: String,
    expires_at_iso: String,
    interval_secs: AtomicU64,
    session: tokio::sync::Mutex<DeviceFlowSession>,
}

/// Cloneable opaque handle wrapping [`DeviceFlowSession`].
///
/// The confidential `device_code` stays strictly inside Rust memory and is never exposed
/// across FFI/C-ABI or formatted in `Debug`.
#[derive(Clone)]
pub struct BridgeDeviceFlowSession {
    inner: Arc<BridgeDeviceFlowSessionInner>,
}

impl fmt::Debug for BridgeDeviceFlowSession {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("BridgeDeviceFlowSession")
            .field("hostname", &self.inner.hostname)
            .field("client_id", &self.inner.client_id)
            .field("user_code", &self.inner.user_code)
            .field("verification_uri", &self.inner.verification_uri)
            .field(
                "interval_secs",
                &self.inner.interval_secs.load(Ordering::SeqCst),
            )
            .field("expires_at_iso", &self.inner.expires_at_iso)
            .finish_non_exhaustive()
    }
}

impl BridgeDeviceFlowSession {
    pub fn from_core(session: DeviceFlowSession) -> Self {
        let hostname = session.hostname.clone();
        let client_id = session.client_id.clone();
        let user_code = session.user_code.clone();
        let verification_uri = session.verification_uri.to_string();
        let expires_at_iso = session.expires_at.to_rfc3339();
        let interval_secs = AtomicU64::new(session.interval_secs);
        Self {
            inner: Arc::new(BridgeDeviceFlowSessionInner {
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

    pub fn info(&self) -> BridgeDeviceFlowInfo {
        BridgeDeviceFlowInfo {
            hostname: self.inner.hostname.clone(),
            client_id: self.inner.client_id.clone(),
            user_code: self.inner.user_code.clone(),
            verification_uri: self.inner.verification_uri.clone(),
            interval_secs: self.inner.interval_secs.load(Ordering::SeqCst),
            expires_at_iso: self.inner.expires_at_iso.clone(),
        }
    }

    pub fn hostname(&self) -> String {
        self.inner.hostname.clone()
    }

    pub fn client_id(&self) -> String {
        self.inner.client_id.clone()
    }

    pub fn user_code(&self) -> String {
        self.inner.user_code.clone()
    }

    pub fn verification_uri(&self) -> String {
        self.inner.verification_uri.clone()
    }

    pub fn interval_secs(&self) -> u64 {
        self.inner.interval_secs.load(Ordering::SeqCst)
    }

    pub fn expires_at_iso(&self) -> String {
        self.inner.expires_at_iso.clone()
    }

    pub fn update_interval_secs(&self, secs: u64) {
        self.inner.interval_secs.store(secs, Ordering::SeqCst);
    }

    /// Lock the interior core device flow session (exposed for deterministic concurrency tests).
    pub fn try_lock_session(
        &self,
    ) -> Result<tokio::sync::MutexGuard<'_, DeviceFlowSession>, tokio::sync::TryLockError> {
        self.inner.session.try_lock()
    }
}

/// Shared interior engine state captured by async tasks (intentionally excludes `Runtime`).
pub struct BridgeEngineInner {
    engine: Arc<Engine>,
    providers: Arc<HashMap<ForgeKind, ProviderDescriptor>>,
    observer_tasks: std::sync::Mutex<JoinSet<()>>,
    shutting_down: AtomicBool,
    shutdown_cancel: CancellationToken,
}

impl BridgeEngineInner {
    fn from_engine(engine: Engine) -> Self {
        let providers = Arc::new(build_provider_map(&engine));
        Self {
            engine: Arc::new(engine),
            providers,
            observer_tasks: std::sync::Mutex::new(JoinSet::new()),
            shutting_down: AtomicBool::new(false),
            shutdown_cancel: CancellationToken::new(),
        }
    }

    pub fn engine(&self) -> &Engine {
        &self.engine
    }

    pub fn providers_map(&self) -> &HashMap<ForgeKind, ProviderDescriptor> {
        &self.providers
    }

    // ---- Lifecycle & System Hooks ----

    pub async fn start(&self) -> Result<(), BridgeError> {
        self.engine.start().await.map_err(BridgeError::from)
    }

    pub fn request_shutdown(&self) {
        self.shutting_down.store(true, Ordering::SeqCst);
        self.shutdown_cancel.cancel();
        self.engine.request_shutdown();
        let mut tasks = self
            .observer_tasks
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        tasks.abort_all();
    }

    pub async fn shutdown(&self) -> Result<(), BridgeError> {
        self.shutting_down.store(true, Ordering::SeqCst);
        let engine_res = self.engine.shutdown().await.map_err(BridgeError::from);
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
                    warn!(error = %err, "bridge observer task exited with join error");
                }
            }
        };
        if tokio::time::timeout(OBSERVER_SHUTDOWN_TIMEOUT, drain)
            .await
            .is_err()
        {
            warn!("timed out waiting for observers during shutdown; aborting remaining tasks");
            self.shutdown_cancel.cancel();
            tasks.abort_all();
        }
        self.shutdown_cancel.cancel();
        engine_res
    }

    pub fn is_running(&self) -> bool {
        self.engine.is_running()
    }

    pub fn snapshot(&self) -> BridgeStateSnapshot {
        map_snapshot(&self.engine, &self.engine.snapshot(), Some(&self.providers))
    }

    /// Subscribe to reliable state events and coalescing progress updates on the given runtime handle.
    ///
    /// `make_observer` is only called once shutdown checks succeed so callers never leak resources
    /// or fire drop finalizers on rejected subscriptions.
    pub fn subscribe_on<F>(
        &self,
        handle: &Handle,
        make_observer: F,
    ) -> Result<BridgeSubscription, BridgeError>
    where
        F: FnOnce() -> Arc<dyn BridgeObserver>,
    {
        if self.shutting_down.load(Ordering::SeqCst) || self.shutdown_cancel.is_cancelled() {
            return Err(BridgeError::not_running());
        }

        let (snap, sub) = self.engine.events().subscribe_with_snapshot();
        let progress_rx = self.engine.events().subscribe_progress();
        let initial_snapshot = map_snapshot(&self.engine, &snap, Some(&self.providers));

        let mut tasks = self
            .observer_tasks
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        while tasks.try_join_next().is_some() {}
        if self.shutting_down.load(Ordering::SeqCst) || self.shutdown_cancel.is_cancelled() {
            return Err(BridgeError::not_running());
        }

        let sub_cancel = CancellationToken::new();
        let child_cancel = sub_cancel.child_token();
        let shutdown = self.shutdown_cancel.clone();
        let providers = Arc::clone(&self.providers);
        let engine = Arc::clone(&self.engine);
        let observer = make_observer();

        tasks.spawn_on(
            run_observer_loop(
                engine,
                sub,
                progress_rx,
                providers,
                observer,
                child_cancel,
                shutdown,
            ),
            handle,
        );
        drop(tasks);

        Ok(BridgeSubscription {
            initial_snapshot,
            cancel: sub_cancel,
        })
    }

    /// Subscribe on the currently active Tokio runtime (for UniFFI `async_runtime = "tokio"`).
    pub fn subscribe_current(
        &self,
        observer: Arc<dyn BridgeObserver>,
    ) -> Result<BridgeSubscription, BridgeError> {
        let handle = Handle::try_current().map_err(|e| {
            BridgeError::core(
                ErrorKind::Unknown,
                format!("no active tokio runtime for subscription: {e}"),
            )
        })?;
        self.subscribe_on(&handle, move || observer)
    }

    pub fn notify_system_sleep(&self) {
        self.engine.notify_system_sleep();
    }

    pub fn notify_system_wake(&self) {
        self.engine.notify_system_wake();
    }

    pub fn notify_network_change(&self, online: bool) {
        self.engine.notify_network_change(online);
    }

    pub async fn notify_window_focused(&self) -> Result<bool, BridgeError> {
        self.engine
            .notify_window_focused()
            .await
            .map_err(BridgeError::from)
    }

    // ---- Providers & Accounts ----

    pub fn list_providers(&self) -> Vec<BridgeProviderDescriptor> {
        self.engine
            .capabilities()
            .providers()
            .iter()
            .map(BridgeProviderDescriptor::from)
            .collect()
    }

    pub fn list_accounts(&self) -> Vec<BridgeAccount> {
        self.engine
            .accounts()
            .list()
            .iter()
            .map(|a| map_account(&self.engine, a))
            .collect()
    }

    pub fn account_web_urls(&self, account_id: &str) -> Result<BridgeAccountWebUrls, BridgeError> {
        let urls = self
            .engine
            .capabilities()
            .web_urls(&AccountId::from_raw(account_id))?;
        Ok(BridgeAccountWebUrls {
            profile: urls.profile.map(|u| u.to_string()),
            settings: urls.settings.map(|u| u.to_string()),
            issues: urls.issues.map(|u| u.to_string()),
            pull_requests: urls.pull_requests.map(|u| u.to_string()),
            notifications: urls.notifications.map(|u| u.to_string()),
            pat_settings: urls.pat_settings.map(|u| u.to_string()),
        })
    }

    pub async fn add_account_pat(
        &self,
        forge: &str,
        hostname: &str,
        token: String,
        username: Option<String>,
        cancel: Option<&CancellationToken>,
    ) -> Result<BridgeAccount, BridgeError> {
        let forge_kind = self.parse_forge_kind(forge)?;
        let acct = self
            .engine
            .accounts()
            .add_personal_access_token(
                forge_kind,
                hostname,
                SecretToken::from(token),
                username,
                cancel,
            )
            .await?;
        Ok(map_account(&self.engine, &acct))
    }

    pub async fn add_account_public(
        &self,
        forge: &str,
        hostname: &str,
        cancel: Option<&CancellationToken>,
    ) -> Result<BridgeAccount, BridgeError> {
        let forge_kind = self.parse_forge_kind(forge)?;
        let acct = self
            .engine
            .accounts()
            .add_public(forge_kind, hostname, cancel)
            .await?;
        Ok(map_account(&self.engine, &acct))
    }

    pub async fn start_github_device_flow(
        &self,
        hostname: &str,
        client_id: &str,
        full_scopes: bool,
        cancel: Option<&CancellationToken>,
    ) -> Result<BridgeDeviceFlowSession, BridgeError> {
        let preset = if full_scopes {
            GitHubScopePreset::Full
        } else {
            GitHubScopePreset::PublicOnly
        };
        let session = self
            .engine
            .accounts()
            .start_github_device_flow(hostname, client_id, preset, cancel)
            .await?;
        Ok(BridgeDeviceFlowSession::from_core(session))
    }

    pub async fn poll_github_device_flow(
        &self,
        session: &BridgeDeviceFlowSession,
        is_custom_app: bool,
        cancel: Option<&CancellationToken>,
    ) -> Result<BridgeDeviceFlowPollResult, BridgeError> {
        let mut core_session = session.inner.session.lock().await;
        let outcome = self
            .engine
            .accounts()
            .poll_github_device_flow(&mut core_session, is_custom_app, cancel)
            .await?;
        session.update_interval_secs(core_session.interval_secs);
        match outcome {
            DeviceFlowPollResult::Authorized(acct) => Ok(BridgeDeviceFlowPollResult {
                authorized: true,
                next_interval_secs: 0,
                account: Some(map_account(&self.engine, acct.as_ref())),
            }),
            DeviceFlowPollResult::Pending { next_interval } => Ok(BridgeDeviceFlowPollResult {
                authorized: false,
                next_interval_secs: next_interval.as_secs(),
                account: None,
            }),
            _ => Err(BridgeError::core(
                ErrorKind::Unknown,
                "unexpected device flow poll outcome",
            )),
        }
    }

    pub async fn discover_github_cli_accounts(
        &self,
        hostname: &str,
        cancel: Option<&CancellationToken>,
    ) -> Result<Vec<BridgeDiscoveredGhCliAccount>, BridgeError> {
        let found = self
            .engine
            .accounts()
            .discover_github_cli_accounts(hostname, cancel)
            .await?;
        Ok(found
            .into_iter()
            .map(|a| match a.identity {
                GitHubCliIdentity::Account { login } => BridgeDiscoveredGhCliAccount {
                    kind: "account".to_string(),
                    login: Some(login),
                    active: a.active,
                    token_source: a.token_source,
                },
                GitHubCliIdentity::Environment => BridgeDiscoveredGhCliAccount {
                    kind: "environment".to_string(),
                    login: None,
                    active: a.active,
                    token_source: a.token_source,
                },
                _ => BridgeDiscoveredGhCliAccount {
                    kind: "unknown".to_string(),
                    login: None,
                    active: a.active,
                    token_source: a.token_source,
                },
            })
            .collect())
    }

    pub async fn add_account_github_cli(
        &self,
        hostname: &str,
        identity_kind: Option<&str>,
        cli_login: Option<String>,
        cancel: Option<&CancellationToken>,
    ) -> Result<BridgeAccount, BridgeError> {
        let identity = match identity_kind.map(str::trim) {
            None | Some("") => cli_login.map(|login| GitHubCliIdentity::Account { login }),
            Some(k) if k.eq_ignore_ascii_case("environment") => {
                Some(GitHubCliIdentity::Environment)
            }
            Some(k) if k.eq_ignore_ascii_case("account") => {
                cli_login.map(|login| GitHubCliIdentity::Account { login })
            }
            Some(other) => {
                return Err(BridgeError::invalid_input(format!(
                    "unknown GitHub CLI identity_kind '{other}' (expected 'account' or 'environment')"
                )));
            }
        };
        let acct = self
            .engine
            .accounts()
            .add_github_cli(hostname, identity, cancel)
            .await?;
        Ok(map_account(&self.engine, &acct))
    }

    pub async fn remove_account(&self, account_id: &str) -> Result<bool, BridgeError> {
        self.engine
            .accounts()
            .remove(&AccountId::from_raw(account_id))
            .await
            .map_err(BridgeError::from)
    }

    pub async fn set_primary_account(&self, account_id: &str) -> Result<(), BridgeError> {
        self.engine
            .accounts()
            .set_primary(&AccountId::from_raw(account_id))
            .await
            .map_err(BridgeError::from)
    }

    pub async fn set_account_delivery_policy(
        &self,
        account_id: &str,
        include_in_badge: bool,
        notify_os: bool,
        min_notify_urgency: Option<&str>,
    ) -> Result<BridgeAccount, BridgeError> {
        let min_u = match min_notify_urgency.map(str::trim) {
            Some(s) if !s.is_empty() => {
                Some(Urgency::from_str(s).map_err(BridgeError::invalid_input)?)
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
        Ok(map_account(&self.engine, &acct))
    }

    pub async fn reset_account_delivery_policy(
        &self,
        account_id: &str,
    ) -> Result<BridgeAccount, BridgeError> {
        let acct = self
            .engine
            .accounts()
            .set_delivery_policy(&AccountId::from_raw(account_id), None)
            .await?;
        Ok(map_account(&self.engine, &acct))
    }

    pub async fn refresh_account_metadata(
        &self,
        account_id: &str,
        cancel: Option<&CancellationToken>,
    ) -> Result<BridgeAccount, BridgeError> {
        let acct = self
            .engine
            .accounts()
            .refresh_metadata(&AccountId::from_raw(account_id), cancel)
            .await?;
        Ok(map_account(&self.engine, &acct))
    }

    // ---- Notifications ----

    pub fn get_notification(
        &self,
        account_id: &str,
        notification_id: &str,
    ) -> Option<BridgeNotification> {
        let aid = AccountId::from_raw(account_id);
        let n = self.engine.notifications().get(&aid, notification_id)?;
        let caps = self.engine.capabilities().for_account(&aid).ok();
        Some(map_notification_with_caps(
            &n,
            Some(&self.providers),
            caps.as_ref(),
        ))
    }

    pub fn query_notifications(
        &self,
        params: BridgeQueryParams,
    ) -> Result<Vec<BridgeNotification>, BridgeError> {
        let query = self.build_query(params)?;
        let account_caps = build_account_caps_map(&self.engine);
        Ok(self
            .engine
            .notifications()
            .query(&query)
            .iter()
            .map(|n| {
                map_notification_with_caps(
                    n,
                    Some(&self.providers),
                    account_caps.get(&n.account_id),
                )
            })
            .collect())
    }

    pub fn query_grouped_notifications(
        &self,
        params: BridgeQueryParams,
    ) -> Result<Vec<BridgeRepositoryGroup>, BridgeError> {
        let query = self.build_query(params)?;
        let account_caps = build_account_caps_map(&self.engine);
        Ok(self
            .engine
            .notifications()
            .query_grouped(&query)
            .iter()
            .map(|g| map_repository_group_with_caps(g, Some(&self.providers), &account_caps))
            .collect())
    }

    pub fn query_groups(
        &self,
        params: BridgeQueryParams,
    ) -> Result<Vec<BridgeNotificationGroup>, BridgeError> {
        let query = self.build_query(params)?;
        let account_caps = build_account_caps_map(&self.engine);
        Ok(self
            .engine
            .notifications()
            .query_groups(&query)
            .iter()
            .map(|g| map_notification_group_with_caps(g, Some(&self.providers), &account_caps))
            .collect())
    }

    pub fn container_summaries(&self) -> Vec<BridgeContainerSummary> {
        self.engine
            .notifications()
            .container_summaries()
            .iter()
            .map(BridgeContainerSummary::from)
            .collect()
    }

    pub fn facet_counts_filtered(&self, unread_only: Option<bool>) -> BridgeFacetCounts {
        BridgeFacetCounts::from(
            &self
                .engine
                .notifications()
                .facet_counts_filtered(unread_only),
        )
    }

    pub fn facet_counts(&self) -> BridgeFacetCounts {
        self.facet_counts_filtered(None)
    }

    pub fn facet_counts_raw(&self) -> FilterFacetCounts {
        self.engine.notifications().facet_counts()
    }

    pub async fn refresh(
        &self,
        force: bool,
        cancel: Option<&CancellationToken>,
    ) -> Result<BridgeStateSnapshot, BridgeError> {
        let snap = self.engine.notifications().refresh(force, cancel).await?;
        Ok(map_snapshot(&self.engine, &snap, Some(&self.providers)))
    }

    pub async fn refresh_account(
        &self,
        account_id: &str,
        force: bool,
        cancel: Option<&CancellationToken>,
    ) -> Result<(), BridgeError> {
        self.engine
            .notifications()
            .refresh_account(&AccountId::from_raw(account_id), force, cancel)
            .await
            .map_err(BridgeError::from)
    }

    pub async fn mark_as_read(
        &self,
        account_id: &str,
        notification_ids: &[String],
        cancel: Option<&CancellationToken>,
    ) -> Result<BridgeActionReport, BridgeError> {
        let report = self
            .engine
            .notifications()
            .mark_as_read(&AccountId::from_raw(account_id), notification_ids, cancel)
            .await?;
        Ok(report.into())
    }

    pub async fn mark_as_done(
        &self,
        account_id: &str,
        notification_ids: &[String],
        cancel: Option<&CancellationToken>,
    ) -> Result<BridgeActionReport, BridgeError> {
        let report = self
            .engine
            .notifications()
            .mark_as_done(&AccountId::from_raw(account_id), notification_ids, cancel)
            .await?;
        Ok(report.into())
    }

    pub async fn resolve_notifications(
        &self,
        account_id: &str,
        notification_ids: &[String],
        cancel: Option<&CancellationToken>,
    ) -> Result<BridgeActionReport, BridgeError> {
        let report = self
            .engine
            .notifications()
            .resolve(&AccountId::from_raw(account_id), notification_ids, cancel)
            .await?;
        Ok(report.into())
    }

    pub async fn mark_repository(
        &self,
        account_id: &str,
        repository_full_name: &str,
        as_done: bool,
        cancel: Option<&CancellationToken>,
    ) -> Result<BridgeActionReport, BridgeError> {
        let report = self
            .engine
            .notifications()
            .mark_repository(
                &AccountId::from_raw(account_id),
                repository_full_name,
                as_done,
                cancel,
            )
            .await?;
        Ok(report.into())
    }

    pub async fn mark_all(
        &self,
        as_done: bool,
        cancel: Option<&CancellationToken>,
    ) -> Result<BridgeActionReport, BridgeError> {
        let report = self
            .engine
            .notifications()
            .mark_all(as_done, cancel)
            .await?;
        Ok(report.into())
    }

    pub async fn unsubscribe(
        &self,
        account_id: &str,
        notification_id: &str,
        cancel: Option<&CancellationToken>,
    ) -> Result<(), BridgeError> {
        self.engine
            .notifications()
            .unsubscribe(&AccountId::from_raw(account_id), notification_id, cancel)
            .await
            .map_err(BridgeError::from)
    }

    pub async fn resolve_notification_url(
        &self,
        account_id: &str,
        notification_id: &str,
        shareable: bool,
        cancel: Option<&CancellationToken>,
    ) -> Result<String, BridgeError> {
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

    pub async fn open_notification(
        &self,
        account_id: &str,
        notification_id: &str,
        cancel: Option<&CancellationToken>,
    ) -> Result<String, BridgeError> {
        let url = self
            .engine
            .notifications()
            .open(&AccountId::from_raw(account_id), notification_id, cancel)
            .await?;
        Ok(url.to_string())
    }

    // ---- Configuration ----

    pub fn get_config(&self) -> ForgeCueConfig {
        self.engine.config().get()
    }

    pub fn get_config_json(&self) -> Result<String, BridgeError> {
        encode_json(&self.engine.config().get(), true, "config")
    }

    pub async fn update_config_json(&self, raw_json: &str) -> Result<ForgeCueConfig, BridgeError> {
        let parsed: ForgeCueConfig = serde_json::from_str(raw_json)
            .map_err(|e| BridgeError::invalid_input(format!("invalid configuration JSON: {e}")))?;
        self.engine
            .config()
            .update(&parsed)
            .await
            .map_err(BridgeError::from)
    }

    pub async fn patch_config_json(&self, patch_json: &str) -> Result<ForgeCueConfig, BridgeError> {
        self.engine
            .config()
            .patch_json(patch_json)
            .await
            .map_err(BridgeError::from)
    }

    pub async fn reload_config(&self) -> ForgeCueConfig {
        let (cfg, _) = self.engine.config().reload().await;
        cfg
    }

    pub fn config_path(&self) -> String {
        self.engine.config().path().display().to_string()
    }

    pub fn config_check(&self) -> ConfigCheck {
        self.engine.config().check_strict()
    }

    pub fn config_schema_value(&self) -> JsonValue {
        self.engine.config().schema_json()
    }

    pub fn config_schema_json(&self) -> Result<String, BridgeError> {
        encode_json(&self.config_schema_value(), true, "config schema")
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
    ) -> Result<(), BridgeError> {
        let mapped = account_ids.into_iter().map(AccountId::from_raw).collect();
        self.engine
            .config()
            .set_local_account_filters(mapped)
            .await
            .map_err(BridgeError::from)
    }

    pub async fn import_gitify_config(&self, path: &str) -> Result<Vec<String>, BridgeError> {
        let (_, warnings) = self
            .engine
            .config()
            .import_gitify(&PathBuf::from(path))
            .await?;
        Ok(warnings)
    }

    pub async fn reset_settings(&self) -> Result<ForgeCueConfig, BridgeError> {
        self.engine
            .config()
            .reset_settings()
            .await
            .map_err(BridgeError::from)
    }

    pub async fn reset_config_file(&self) -> Result<ForgeCueConfig, BridgeError> {
        self.engine
            .config()
            .reset_file()
            .await
            .map_err(BridgeError::from)
    }

    pub async fn full_reset(&self) -> Result<(), BridgeError> {
        self.engine
            .config()
            .full_reset()
            .await
            .map_err(BridgeError::from)
    }

    // ---- Shared Parsers & Query Builder ----

    pub fn parse_forge_kind(&self, raw: &str) -> Result<ForgeKind, BridgeError> {
        if let Ok(kind) = ForgeKind::from_str(raw) {
            return Ok(kind);
        }
        if let Ok(custom) = ForgeKind::custom(raw)
            && self.engine.capabilities().provider(&custom).is_some()
        {
            return Ok(custom);
        }
        Err(BridgeError::invalid_input(format!(
            "unsupported forge '{raw}'"
        )))
    }

    pub fn build_query(&self, params: BridgeQueryParams) -> Result<NotificationQuery, BridgeError> {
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

        let extra_reasons = parse_reasons(&params.reasons)?;
        let forges = params
            .forges
            .iter()
            .map(|raw| self.parse_forge_kind(raw))
            .collect::<Result<Vec<_>, _>>()?;
        let source_categories = params
            .source_categories
            .iter()
            .map(|raw| SourceCategory::from_str(raw).map_err(BridgeError::invalid_input))
            .collect::<Result<Vec<_>, _>>()?;
        let urgencies = params
            .urgencies
            .iter()
            .map(|raw| Urgency::from_str(raw).map_err(BridgeError::invalid_input))
            .collect::<Result<Vec<_>, _>>()?;

        let category = match params.category.as_deref().map(str::trim) {
            None | Some("") => None,
            Some(slug) => Some(InboxCategory::from_slug(slug).ok_or_else(|| {
                BridgeError::invalid_input(format!("unknown inbox category '{slug}'"))
            })?),
        };

        let group_by = match params.group_by.as_deref().map(str::trim) {
            None | Some("") => cfg.ui.group_by,
            Some(raw) => GroupBy::from_str(raw).map_err(BridgeError::invalid_input)?,
        };

        let sort_order = if params.sort_order.trim().is_empty() {
            SortOrder::Stabilized
        } else {
            SortOrder::from_str(&params.sort_order).map_err(BridgeError::invalid_input)?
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
            offset: params.offset.unwrap_or(0) as usize,
        })
    }
}

fn parse_reasons(raw_codes: &[String]) -> Result<Vec<NotificationReason>, BridgeError> {
    let mut out = Vec::with_capacity(raw_codes.len());
    for code in raw_codes {
        let trimmed = code.trim();
        let parsed = NotificationReason::from_code(trimmed);
        if parsed == NotificationReason::Other && !trimmed.eq_ignore_ascii_case("other") {
            return Err(BridgeError::invalid_input(format!(
                "unknown notification reason '{trimmed}'"
            )));
        }
        out.push(parsed);
    }
    Ok(out)
}

/// Owned bridge engine combining [`Arc<BridgeEngineInner>`] with an optional bounded 2-thread
/// Tokio runtime (owned for C-ABI; omitted when UniFFI manages the runtime externally).
pub struct BridgeEngine {
    inner: Arc<BridgeEngineInner>,
    runtime: Option<Runtime>,
}

impl BridgeEngine {
    /// Construct a [`BridgeEngine`] owning a bounded 2-thread Tokio runtime (for C-ABI callers).
    pub fn new(config: &BridgeEngineConfig) -> Result<Self, BridgeError> {
        let engine = build_sdk_engine(config)?;
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .thread_name("forgecue-bridge")
            .enable_all()
            .build()
            .map_err(|e| {
                BridgeError::core(
                    ErrorKind::Unknown,
                    format!("failed to create async runtime: {e}"),
                )
            })?;
        Ok(Self {
            inner: Arc::new(BridgeEngineInner::from_engine(engine)),
            runtime: Some(runtime),
        })
    }

    /// Construct a [`BridgeEngine`] without spawning a private Tokio runtime (for callers whose
    /// async bridge already provides a Tokio runtime, such as UniFFI `async_runtime = "tokio"`).
    pub fn new_with_external_runtime(config: &BridgeEngineConfig) -> Result<Self, BridgeError> {
        let engine = build_sdk_engine(config)?;
        Ok(Self {
            inner: Arc::new(BridgeEngineInner::from_engine(engine)),
            runtime: None,
        })
    }

    /// Wrap an already-built [`Engine`] (useful for unit tests registering custom adapters).
    pub fn from_engine(engine: Engine) -> Self {
        Self {
            inner: Arc::new(BridgeEngineInner::from_engine(engine)),
            runtime: None,
        }
    }

    pub fn inner(&self) -> &Arc<BridgeEngineInner> {
        &self.inner
    }

    pub fn runtime_handle(&self) -> Option<&Handle> {
        self.runtime.as_ref().map(Runtime::handle)
    }

    /// Run a future to completion on the owned Tokio runtime.
    pub fn block_on<F: Future>(&self, fut: F) -> Result<F::Output, BridgeError> {
        let Some(rt) = &self.runtime else {
            return Err(BridgeError::not_running());
        };
        Ok(rt.block_on(fut))
    }

    /// Subscribe to state events and progress updates on the owned Tokio runtime.
    pub fn subscribe<F>(&self, make_observer: F) -> Result<BridgeSubscription, BridgeError>
    where
        F: FnOnce(&Handle) -> Arc<dyn BridgeObserver>,
    {
        let Some(rt) = &self.runtime else {
            return Err(BridgeError::not_running());
        };
        let handle = rt.handle();
        self.inner.subscribe_on(handle, || make_observer(handle))
    }
}

impl Drop for BridgeEngine {
    fn drop(&mut self) {
        self.inner.request_shutdown();
        if let Some(rt) = self.runtime.take() {
            if Handle::try_current().is_ok() {
                rt.shutdown_background();
            } else {
                rt.shutdown_timeout(OBSERVER_SHUTDOWN_TIMEOUT);
            }
        }
    }
}

fn build_sdk_engine(config: &BridgeEngineConfig) -> Result<Engine, BridgeError> {
    let storage_dir = config
        .storage_dir
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(PathBuf::from);
    let config_path = config
        .config_path
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(PathBuf::from);
    let github_override = match config
        .github_api_base_override
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        Some(raw) => Some(Url::parse(raw).map_err(|e| {
            BridgeError::invalid_input(format!("invalid githubApiBaseOverride URL: {e}"))
        })?),
        None => None,
    };

    let mut sdk_cfg = EngineConfig::new()
        .with_in_memory_storage(config.in_memory_storage)
        .with_in_memory_credentials(config.in_memory_credentials)
        .with_background_scheduler(config.enable_background_scheduler);
    if github_override.is_some() {
        sdk_cfg = sdk_cfg.with_in_memory_config(true);
    }
    if let Some(dir) = storage_dir {
        sdk_cfg = sdk_cfg.with_storage_dir(dir);
    }
    if let Some(path) = config_path {
        sdk_cfg = sdk_cfg.with_config_path(path);
    }

    let mut builder = Engine::builder().config(sdk_cfg);
    if let Some(base_url) = github_override {
        builder = builder.with_github_api_base_override(base_url);
    }
    builder.build().map_err(BridgeError::from)
}

/// Drive one observer subscription in strict FIFO order on the blocking pool so slow foreign
/// callbacks never starve Tokio workers or deadlock graceful shutdown.
pub async fn run_observer_loop<S: BuildHasher>(
    engine: Arc<Engine>,
    mut sub: EventSubscription,
    mut progress_rx: ProgressSubscription,
    providers: Arc<HashMap<ForgeKind, ProviderDescriptor, S>>,
    observer: Arc<dyn BridgeObserver>,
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
                        if let Some(bridge_ev) =
                            map_state_event_with_engine(Some(&engine), ev, Some(&providers))
                        {
                            let obs = Arc::clone(&observer);
                            let _ = tokio::task::spawn_blocking(move || obs.on_event(bridge_ev)).await;
                        }
                    }
                    Some(EventStreamItem::ResyncRequired { latest_revision }) => {
                        let obs = Arc::clone(&observer);
                        let _ = tokio::task::spawn_blocking(move || {
                            obs.on_resync_required(latest_revision);
                        }).await;
                    }
                    Some(_) => {}
                    None => break,
                }
            }
            changed = progress_rx.changed(), if progress_open => {
                match changed {
                    Some(p) => {
                        let obs = Arc::clone(&observer);
                        let bridge_p = BridgeSyncProgress::from(p);
                        let _ = tokio::task::spawn_blocking(move || obs.on_progress(bridge_p)).await;
                    }
                    None => {
                        progress_open = false;
                    }
                }
            }
        }
    }

    let obs = Arc::clone(&observer);
    let _ = tokio::task::spawn_blocking(move || obs.on_finished()).await;
}
