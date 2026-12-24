//! Thin UniFFI 0.33 adapter layer exposing the public `forgecue` Rust SDK to native frontends.
//!
//! Strict architectural rules:
//! - Depends ONLY on the public `forgecue` SDK crate.
//! - Zero notification business logic (filtering, sorting, sync, retries live in Core).
//! - Zero panics across FFI; every fallible operation maps into [`FfiError`].
//! - Never blocks Swift `MainActor`; async methods execute on Tokio.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use forgecue::auth::{DeviceFlowSession, GitHubScopePreset, UrlResolveIntent};
use forgecue::{
    Account, AccountId, AccountNotifications, ActionFailure, ActionReport, AuthMethod, CheckStatus,
    ConfigStatus, Engine, EngineConfig, EngineStateSnapshot, ErrorInfo, ErrorKind, EventStreamItem,
    FilterSet, ForgeCapabilities, ForgeCueConfig, ForgeCueError, ForgeKind, GitHubCliIdentity,
    GroupBy, InboxStatus, Notification, NotificationActionKind, NotificationQuery,
    NotificationReason, OAuthScopeStatus, PortableFilters, ReviewDecision, ReviewRequestType,
    ReviewState, SearchToken, SecretToken, SortOrder, StateEvent, SubjectState, SubjectType,
    SyncProgress, UserType,
};
use tokio::sync::Mutex;
use tokio::task::JoinSet;
use tokio_util::sync::CancellationToken;

uniffi::setup_scaffolding!();

/// Binary FFI contract version (tracked independently from Rust SDK source compatibility).
#[uniffi::export]
pub fn ffi_contract_version() -> String {
    "0.1.0".to_string()
}

static ACTIVE_ENGINE_INSTANCES: AtomicUsize = AtomicUsize::new(0);

/// Returns count of currently allocated [`FfiEngine`] instances (for ARC <-> Rust `Arc` tests).
#[uniffi::export]
pub fn active_ffi_engine_count() -> u64 {
    ACTIVE_ENGINE_INSTANCES.load(Ordering::SeqCst) as u64
}

/// Structured error mapped across the FFI boundary (localized by native frontends using `kind`).
#[derive(Debug, thiserror::Error, uniffi::Error)]
pub enum FfiError {
    #[error("[{kind}] {message}")]
    Core {
        kind: String,
        message: String,
        http_status: Option<u16>,
        retry_after_secs: Option<u64>,
        sso_required: bool,
    },
    #[error("Invalid input: {message}")]
    InvalidInput { message: String },
    #[error("Operation cancelled")]
    Cancelled,
    #[error("Engine is not running")]
    NotRunning,
}

impl From<ForgeCueError> for FfiError {
    fn from(err: ForgeCueError) -> Self {
        match err.kind {
            ErrorKind::Cancelled => Self::Cancelled,
            ErrorKind::NotRunning => Self::NotRunning,
            ErrorKind::Validation => Self::InvalidInput {
                message: err.message,
            },
            kind => Self::Core {
                kind: kind.to_string(),
                message: err.message,
                http_status: err.http_status,
                retry_after_secs: err.retry_after.map(|d| d.as_secs()),
                sso_required: err.sso_required,
            },
        }
    }
}

/// Startup configuration passed from Swift into [`FfiEngine::new`].
#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiEngineConfig {
    pub storage_dir: Option<String>,
    pub config_path: Option<String>,
    pub in_memory_storage: bool,
    pub in_memory_credentials: bool,
    pub enable_background_scheduler: bool,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiErrorInfo {
    pub kind: String,
    pub message: String,
    pub http_status: Option<u16>,
    pub retry_after_secs: Option<u64>,
    pub sso_required: bool,
}

impl From<&ErrorInfo> for FfiErrorInfo {
    fn from(e: &ErrorInfo) -> Self {
        Self {
            kind: e.kind.to_string(),
            message: e.message.clone(),
            http_status: e.http_status,
            retry_after_secs: e.retry_after_secs,
            sso_required: e.sso_required,
        }
    }
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiConfigStatus {
    pub path: String,
    pub valid: bool,
    pub read_only: bool,
    pub newer_schema: bool,
    pub error: Option<String>,
}

impl From<&ConfigStatus> for FfiConfigStatus {
    fn from(s: &ConfigStatus) -> Self {
        Self {
            path: s.path.clone(),
            valid: s.valid,
            read_only: s.read_only,
            newer_schema: s.newer_schema,
            error: s.error.clone(),
        }
    }
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiCapabilities {
    pub mark_as_done: bool,
    pub unsubscribe_thread: bool,
    pub detailed_enrichment: bool,
    pub participating_filter: bool,
    pub oauth_scopes: bool,
    pub device_flow_auth: bool,
    pub cli_auth: bool,
}

impl From<ForgeCapabilities> for FfiCapabilities {
    fn from(c: ForgeCapabilities) -> Self {
        Self {
            mark_as_done: c.mark_as_done,
            unsubscribe_thread: c.unsubscribe_thread,
            detailed_enrichment: c.detailed_enrichment,
            participating_filter: c.participating_filter,
            oauth_scopes: c.oauth_scopes,
            device_flow_auth: c.device_flow_auth,
            cli_auth: c.cli_auth,
        }
    }
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiScopeStatus {
    pub applicable: bool,
    pub has_required: bool,
    pub has_recommended: bool,
    pub has_alternate: bool,
    pub externally_managed_cli: bool,
    pub granted: Vec<String>,
    pub missing_required: Vec<String>,
    pub missing_recommended: Vec<String>,
}

impl From<OAuthScopeStatus> for FfiScopeStatus {
    fn from(s: OAuthScopeStatus) -> Self {
        Self {
            applicable: s.applicable,
            has_required: s.has_required,
            has_recommended: s.has_recommended,
            has_alternate: s.has_alternate,
            externally_managed_cli: s.externally_managed_cli,
            granted: s.granted,
            missing_required: s.missing_required,
            missing_recommended: s.missing_recommended,
        }
    }
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiAccountWebUrls {
    pub profile: String,
    pub settings: String,
    pub issues: String,
    pub pull_requests: String,
    pub notifications: String,
    pub pat_settings: String,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiAccount {
    pub id: String,
    pub forge: String,
    pub method: String,
    pub method_compact: String,
    pub platform: String,
    pub hostname: String,
    pub version: Option<String>,
    pub user_id: String,
    pub login: String,
    pub display_name: Option<String>,
    pub avatar_url: Option<String>,
    pub scopes: Vec<String>,
    pub is_primary: bool,
    pub capabilities: FfiCapabilities,
    pub scope_status: FfiScopeStatus,
}

impl From<&Account> for FfiAccount {
    fn from(a: &Account) -> Self {
        Self {
            id: a.id.as_str().to_string(),
            forge: a.forge.as_str().to_string(),
            method: a.method.display_name().to_string(),
            method_compact: a.method.compact_label().to_string(),
            platform: a.platform.display_name().to_string(),
            hostname: a.hostname.clone(),
            version: a.version.clone(),
            user_id: a.user.id.clone(),
            login: a.user.login.clone(),
            display_name: a.user.name.clone(),
            avatar_url: a.user.avatar_url.as_ref().map(ToString::to_string),
            scopes: a.scopes.clone(),
            is_primary: a.position == 0,
            capabilities: a.capabilities().into(),
            scope_status: a.scope_status().into(),
        }
    }
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiLabel {
    pub name: String,
    pub color_hex: String,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiReaction {
    pub content: String,
    pub count: u32,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiReviewer {
    pub user: String,
    pub state: Option<String>,
    pub resolved_threads: u32,
    pub total_threads: u32,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiIssueField {
    pub name: String,
    pub value: String,
    pub fill_color: Option<String>,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiNotification {
    pub id: String,
    pub composite_key: String,
    pub account_id: String,
    pub forge: String,
    pub unread: bool,
    pub updated_at_iso: String,
    pub reason: String,
    pub title: String,
    pub subject_type: String,
    pub identifier: Option<String>,
    pub state: Option<String>,
    pub html_url: String,
    pub repo_name: String,
    pub repo_full_name: String,
    pub repo_html_url: String,
    pub repo_owner_login: String,
    pub repo_owner_avatar_url: Option<String>,
    pub actor_login: Option<String>,
    pub actor_name: Option<String>,
    pub actor_avatar_url: Option<String>,
    pub actor_is_bot: bool,
    pub comment_count: Option<u32>,
    pub reactions_count: Option<u32>,
    pub reactions: Vec<FfiReaction>,
    pub labels: Vec<FfiLabel>,
    pub label_count: Option<u32>,
    pub milestone_title: Option<String>,
    pub milestone_open: Option<bool>,
    pub checks_status: Option<String>,
    pub checks_passed: u32,
    pub checks_failed: u32,
    pub checks_total: u32,
    pub review_decision: Option<String>,
    pub review_requested: Vec<String>,
    pub reviewers: Vec<FfiReviewer>,
    pub issue_type_name: Option<String>,
    pub issue_status_name: Option<String>,
    pub issue_status_kind: Option<String>,
    pub issue_fields: Vec<FfiIssueField>,
    pub parent_issue_number: Option<u64>,
    pub parent_issue_url: Option<String>,
    pub sub_issues_completed: Option<u32>,
    pub sub_issues_total: Option<u32>,
    pub linked_issues_count: u32,
    pub is_stacked: bool,
    pub stack_position: Option<u32>,
    pub stack_depth: Option<u32>,
    pub order: u64,
    pub enriched: bool,
}

impl From<&Notification> for FfiNotification {
    fn from(n: &Notification) -> Self {
        let actor = n.subject.user.as_ref().or(n.subject.author.as_ref());
        let checks_status = n.subject.checks.map(|c| match c.status {
            CheckStatus::Success => "success".to_string(),
            CheckStatus::Failure => "failure".to_string(),
            CheckStatus::Pending => "pending".to_string(),
        });
        let review_decision = n.subject.review_decision.map(|d| match d {
            ReviewDecision::Approved => "approved".to_string(),
            ReviewDecision::ChangesRequested => "changes_requested".to_string(),
            ReviewDecision::ReviewRequired => "review_required".to_string(),
        });

        Self {
            id: n.id.clone(),
            composite_key: n.composite_key(),
            account_id: n.account_id.as_str().to_string(),
            forge: n.forge.as_str().to_string(),
            unread: n.unread,
            updated_at_iso: n.updated_at.to_rfc3339(),
            reason: n.reason.as_code().to_string(),
            title: n.subject.title.clone(),
            subject_type: n.subject.subject_type.as_str().to_string(),
            identifier: n.subject.identifier(n.forge),
            state: n.subject.state.map(state_slug),
            html_url: n.default_web_url().to_string(),
            repo_name: n.repository.name.clone(),
            repo_full_name: n.repository.full_name.clone(),
            repo_html_url: n.repository.html_url.to_string(),
            repo_owner_login: n.repository.owner.login.clone(),
            repo_owner_avatar_url: n
                .repository
                .owner
                .avatar_url
                .as_ref()
                .map(ToString::to_string),
            actor_login: actor.map(|u| u.login.clone()),
            actor_name: actor.and_then(|u| u.name.clone()),
            actor_avatar_url: actor.and_then(|u| u.avatar_url.as_ref().map(ToString::to_string)),
            actor_is_bot: actor.is_some_and(|u| u.user_type == UserType::Bot),
            comment_count: n.subject.comment_count,
            reactions_count: n.subject.reactions_count,
            reactions: n
                .subject
                .reaction_groups
                .iter()
                .map(|g| FfiReaction {
                    content: reaction_slug(g.content),
                    count: g.count,
                })
                .collect(),
            labels: n
                .subject
                .labels
                .iter()
                .map(|l| FfiLabel {
                    name: l.name.clone(),
                    color_hex: l.color.clone(),
                })
                .collect(),
            label_count: n.subject.label_count,
            milestone_title: n.subject.milestone.as_ref().map(|m| m.title.clone()),
            milestone_open: n.subject.milestone.as_ref().map(|m| m.open),
            checks_status,
            checks_passed: n.subject.checks.map_or(0, |c| c.passed),
            checks_failed: n.subject.checks.map_or(0, |c| c.failed),
            checks_total: n.subject.checks.map_or(0, |c| c.total),
            review_decision,
            review_requested: n
                .subject
                .review_requested
                .iter()
                .map(|r| match r {
                    ReviewRequestType::Direct => "direct".to_string(),
                    ReviewRequestType::Team => "team".to_string(),
                })
                .collect(),
            reviewers: n
                .subject
                .reviewers
                .iter()
                .map(|r| FfiReviewer {
                    user: r.user.clone(),
                    state: r.state.map(|s| match s {
                        ReviewState::Approved => "approved".to_string(),
                        ReviewState::ChangesRequested => "changes_requested".to_string(),
                        ReviewState::Commented => "commented".to_string(),
                        ReviewState::Dismissed => "dismissed".to_string(),
                        ReviewState::Pending => "pending".to_string(),
                    }),
                    resolved_threads: r.resolved_threads,
                    total_threads: r.total_threads,
                })
                .collect(),
            issue_type_name: n.subject.issue_type.as_ref().map(|t| t.name.clone()),
            issue_status_name: n.subject.issue_status.as_ref().map(|s| s.name.clone()),
            issue_status_kind: n
                .subject
                .issue_status
                .as_ref()
                .map(|s| issue_status_slug(s.kind)),
            issue_fields: n
                .subject
                .issue_fields
                .iter()
                .map(|f| FfiIssueField {
                    name: f.name.clone(),
                    value: f.value.clone(),
                    fill_color: f.fill_color.clone(),
                })
                .collect(),
            parent_issue_number: n.subject.parent_issue.as_ref().map(|p| p.number),
            parent_issue_url: n.subject.parent_issue.as_ref().map(|p| p.url.to_string()),
            sub_issues_completed: n.subject.sub_issue_progress.map(|s| s.completed),
            sub_issues_total: n.subject.sub_issue_progress.map(|s| s.total),
            linked_issues_count: n.subject.linked_issues.len() as u32,
            is_stacked: n.subject.is_stacked,
            stack_position: n.subject.stack_position,
            stack_depth: n.subject.stack_depth,
            order: n.order,
            enriched: n.subject.enriched,
        }
    }
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiAccountNotifications {
    pub account_id: String,
    pub forge: String,
    pub hostname: String,
    pub account_login: String,
    pub notifications: Vec<FfiNotification>,
    pub error: Option<FfiErrorInfo>,
    pub sso_required: bool,
    pub transport_failure: bool,
    pub synced_at_iso: Option<String>,
}

impl From<&AccountNotifications> for FfiAccountNotifications {
    fn from(b: &AccountNotifications) -> Self {
        Self {
            account_id: b.account_id.as_str().to_string(),
            forge: b.forge.as_str().to_string(),
            hostname: b.hostname.clone(),
            account_login: b.account_login.clone(),
            notifications: b.notifications.iter().map(FfiNotification::from).collect(),
            error: b.error.as_ref().map(FfiErrorInfo::from),
            sso_required: b.sso_required,
            transport_failure: b.transport_failure,
            synced_at_iso: b.synced_at.map(|d| d.to_rfc3339()),
        }
    }
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiActionFailure {
    pub account_id: String,
    pub notification_id: String,
    pub action: String,
    pub error: FfiErrorInfo,
}

impl From<&ActionFailure> for FfiActionFailure {
    fn from(f: &ActionFailure) -> Self {
        let action = match f.action {
            NotificationActionKind::MarkAsRead => "mark_as_read",
            NotificationActionKind::MarkAsDone => "mark_as_done",
            NotificationActionKind::Unsubscribe => "unsubscribe",
        };
        Self {
            account_id: f.account_id.clone(),
            notification_id: f.notification_id.clone(),
            action: action.to_string(),
            error: FfiErrorInfo::from(&f.error),
        }
    }
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiStateSnapshot {
    pub revision: u64,
    pub status: String,
    pub is_online: bool,
    pub is_paused: bool,
    pub is_recovering: bool,
    pub global_error: Option<FfiErrorInfo>,
    pub accounts: Vec<FfiAccount>,
    pub account_notifications: Vec<FfiAccountNotifications>,
    pub total_count: u64,
    pub unread_count: u64,
    pub action_failures: Vec<FfiActionFailure>,
    pub config_status: FfiConfigStatus,
    pub last_sync_at_iso: Option<String>,
}

impl From<&EngineStateSnapshot> for FfiStateSnapshot {
    fn from(s: &EngineStateSnapshot) -> Self {
        Self {
            revision: s.revision,
            status: inbox_status_slug(s.status),
            is_online: s.is_online,
            is_paused: s.is_paused,
            is_recovering: s.is_recovering,
            global_error: s.global_error.as_ref().map(FfiErrorInfo::from),
            accounts: s.accounts.iter().map(FfiAccount::from).collect(),
            account_notifications: s
                .account_notifications
                .iter()
                .map(FfiAccountNotifications::from)
                .collect(),
            total_count: s.total_count as u64,
            unread_count: s.unread_count as u64,
            action_failures: s
                .action_failures
                .iter()
                .map(FfiActionFailure::from)
                .collect(),
            config_status: FfiConfigStatus::from(&s.config_status),
            last_sync_at_iso: s.last_sync_at.map(|d| d.to_rfc3339()),
        }
    }
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiBulkActionReport {
    pub succeeded_ids: Vec<String>,
    pub failed_ids: Vec<String>,
    pub first_error: Option<FfiErrorInfo>,
}

impl From<ActionReport> for FfiBulkActionReport {
    fn from(r: ActionReport) -> Self {
        let first_error = r.failed.first().map(|(_, e)| FfiErrorInfo::from(e));
        let failed_ids = r.failed.into_iter().map(|(id, _)| id).collect();
        Self {
            succeeded_ids: r.succeeded_ids,
            failed_ids,
            first_error,
        }
    }
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiQueryParams {
    pub search_query: Option<String>,
    pub account_ids: Vec<String>,
    pub unread_only: Option<bool>,
    pub sort_order: String,
    pub apply_account_filter: bool,
    pub limit: Option<u32>,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiDeviceFlowSession {
    pub hostname: String,
    pub client_id: String,
    pub device_code: String,
    pub user_code: String,
    pub verification_uri: String,
    pub interval_secs: u64,
    pub expires_at_iso: String,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiDeviceFlowPollResult {
    pub authorized: bool,
    pub next_interval_secs: u64,
    pub account: Option<FfiAccount>,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiGhCliAccount {
    pub kind: String,
    pub login: Option<String>,
    pub active: bool,
    pub token_source: Option<String>,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiSyncProgress {
    pub in_progress: bool,
    pub completed_accounts: u64,
    pub total_accounts: u64,
}

impl From<SyncProgress> for FfiSyncProgress {
    fn from(p: SyncProgress) -> Self {
        Self {
            in_progress: p.in_progress,
            completed_accounts: p.completed_accounts as u64,
            total_accounts: p.total_accounts as u64,
        }
    }
}

/// Reliable state-change event delivered to Swift observers.
#[derive(Debug, Clone, uniffi::Enum)]
pub enum FfiStateEvent {
    EngineStarted {
        revision: u64,
    },
    EngineStopped {
        revision: u64,
    },
    StatusChanged {
        revision: u64,
        status: String,
        is_online: bool,
        is_paused: bool,
    },
    AccountsChanged {
        revision: u64,
        account_ids: Vec<String>,
    },
    NotificationsUpdated {
        revision: u64,
        account_id: Option<String>,
        total_count: u64,
        unread_count: u64,
    },
    NewNotificationsArrived {
        revision: u64,
        notifications: Vec<FfiNotification>,
    },
    NotificationsCleared {
        revision: u64,
        composite_keys: Vec<String>,
    },
    ActionFailed {
        revision: u64,
        failure: FfiActionFailure,
    },
    ConfigChanged {
        revision: u64,
        status: FfiConfigStatus,
    },
}

impl From<StateEvent> for FfiStateEvent {
    fn from(e: StateEvent) -> Self {
        match e {
            StateEvent::EngineStarted { revision } => Self::EngineStarted { revision },
            StateEvent::EngineStopped { revision } => Self::EngineStopped { revision },
            StateEvent::StatusChanged {
                revision,
                status,
                is_online,
                is_paused,
                ..
            } => Self::StatusChanged {
                revision,
                status: inbox_status_slug(status),
                is_online,
                is_paused,
            },
            StateEvent::AccountsChanged {
                revision,
                account_ids,
            } => Self::AccountsChanged {
                revision,
                account_ids: account_ids.into_iter().map(|id| id.to_string()).collect(),
            },
            StateEvent::NotificationsUpdated {
                revision,
                account_id,
                total_count,
                unread_count,
            } => Self::NotificationsUpdated {
                revision,
                account_id: account_id.map(|id| id.to_string()),
                total_count: total_count as u64,
                unread_count: unread_count as u64,
            },
            StateEvent::NewNotificationsArrived {
                revision,
                notifications,
            } => Self::NewNotificationsArrived {
                revision,
                notifications: notifications.iter().map(FfiNotification::from).collect(),
            },
            StateEvent::NotificationsCleared {
                revision,
                composite_keys,
            } => Self::NotificationsCleared {
                revision,
                composite_keys,
            },
            StateEvent::ActionFailed { revision, failure } => Self::ActionFailed {
                revision,
                failure: FfiActionFailure::from(&failure),
            },
            StateEvent::ConfigChanged { revision, status } => Self::ConfigChanged {
                revision,
                status: FfiConfigStatus::from(&status),
            },
        }
    }
}

/// Foreign callback interface implemented by native frontends (Swift / Kotlin / C#).
#[uniffi::export(with_foreign)]
pub trait FfiEventObserver: Send + Sync {
    fn on_event(&self, event: FfiStateEvent);
    fn on_progress(&self, progress: FfiSyncProgress);
    fn on_resync_required(&self, latest_revision: u64);
}

/// Cooperative cancellation token passed from Swift into async Rust calls.
#[derive(uniffi::Object)]
pub struct FfiCancelToken {
    token: CancellationToken,
}

#[uniffi::export]
impl FfiCancelToken {
    #[uniffi::constructor]
    pub fn new() -> Arc<Self> {
        Arc::new(Self {
            token: CancellationToken::new(),
        })
    }

    pub fn cancel(&self) {
        self.token.cancel();
    }

    pub fn is_cancelled(&self) -> bool {
        self.token.is_cancelled()
    }
}

/// Subscription handle; cancels listener tasks on explicit `unsubscribe()` or Swift `deinit`.
#[derive(uniffi::Object)]
pub struct FfiSubscription {
    initial_snapshot: FfiStateSnapshot,
    cancel: CancellationToken,
}

#[uniffi::export]
impl FfiSubscription {
    pub fn initial_snapshot(&self) -> FfiStateSnapshot {
        self.initial_snapshot.clone()
    }

    pub fn unsubscribe(&self) {
        self.cancel.cancel();
    }
}

impl Drop for FfiSubscription {
    fn drop(&mut self) {
        self.cancel.cancel();
    }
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
        let mut tasks = self.observer_tasks.lock().await;
        while tasks.join_next().await.is_some() {}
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
        let (snap, mut sub) = self.engine.events().subscribe_with_snapshot();
        let mut progress_rx = self.engine.events().subscribe_progress();

        let sub_cancel = CancellationToken::new();
        let child_cancel = sub_cancel.child_token();
        let shutdown = self.shutdown_cancel.clone();

        let mut tasks = self.observer_tasks.lock().await;
        tasks.spawn(async move {
            loop {
                tokio::select! {
                    () = child_cancel.cancelled() => break,
                    () = shutdown.cancelled() => break,
                    item = sub.recv() => {
                        match item {
                            Some(EventStreamItem::Event(ev)) => observer.on_event(ev.into()),
                            Some(EventStreamItem::ResyncRequired { latest_revision }) => {
                                observer.on_resync_required(latest_revision);
                            }
                            None => break,
                        }
                    }
                    changed = progress_rx.changed() => {
                        if changed.is_ok() {
                            let p = progress_rx.borrow().clone();
                            observer.on_progress(p.into());
                        }
                    }
                }
            }
        });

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

    // ---- Accounts ----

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
            Some("account") => cli_login.map(|login| GitHubCliIdentity::Account { login }),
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
            profile: urls.profile.to_string(),
            settings: urls.settings.to_string(),
            issues: urls.issues.to_string(),
            pull_requests: urls.pull_requests.to_string(),
            notifications: urls.notifications.to_string(),
            pat_settings: urls.pat_settings.to_string(),
        })
    }

    // ---- Notifications ----

    pub fn query_notifications(&self, params: FfiQueryParams) -> Vec<FfiNotification> {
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
        let sort_order = match params.sort_order.as_str() {
            "updated_desc" => SortOrder::UpdatedDesc,
            "updated_asc" => SortOrder::UpdatedAsc,
            "repository" => SortOrder::RepositoryAlpha,
            _ => SortOrder::Stabilized,
        };
        let query = NotificationQuery {
            filters: FilterSet {
                portable: cfg.filters,
                accounts,
                search_query: params.search_query,
                unread_only: params.unread_only,
            },
            group_by: cfg.ui.group_by,
            sort_order,
            apply_account_filter: params.apply_account_filter,
            limit: params.limit.map(|v| v as usize),
            offset: 0,
        };
        self.engine
            .notifications()
            .query(&query)
            .iter()
            .map(FfiNotification::from)
            .collect()
    }

    pub fn facet_counts_json(&self) -> String {
        serde_json::to_string(&self.engine.notifications().facet_counts())
            .unwrap_or_else(|_| "{}".to_string())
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

    pub fn get_config_json(&self) -> String {
        serde_json::to_string_pretty(&self.engine.config().get())
            .unwrap_or_else(|_| "{}".to_string())
    }

    pub fn update_config_json(&self, json_str: &str) -> Result<String, FfiError> {
        let parsed: ForgeCueConfig =
            serde_json::from_str(json_str).map_err(|e| FfiError::InvalidInput {
                message: format!("invalid configuration JSON: {e}"),
            })?;
        let saved = self.engine.config().update(parsed)?;
        Ok(serde_json::to_string_pretty(&saved).unwrap_or_else(|_| "{}".to_string()))
    }

    pub fn reload_config_json(&self) -> String {
        let (cfg, _) = self.engine.config().reload();
        serde_json::to_string_pretty(&cfg).unwrap_or_else(|_| "{}".to_string())
    }

    pub fn config_path(&self) -> String {
        self.engine.config().path().display().to_string()
    }

    pub fn config_check_json(&self) -> String {
        serde_json::to_string_pretty(&self.engine.config().check_strict())
            .unwrap_or_else(|_| "{}".to_string())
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
        Ok(serde_json::to_string_pretty(&cfg).unwrap_or_else(|_| "{}".to_string()))
    }

    pub fn reset_config_file(&self) -> Result<String, FfiError> {
        let cfg = self.engine.config().reset_file()?;
        Ok(serde_json::to_string_pretty(&cfg).unwrap_or_else(|_| "{}".to_string()))
    }

    pub async fn full_reset(&self) -> Result<(), FfiError> {
        self.engine
            .config()
            .full_reset()
            .await
            .map_err(FfiError::from)
    }
}

impl Drop for FfiEngine {
    fn drop(&mut self) {
        self.shutdown_cancel.cancel();
        ACTIVE_ENGINE_INSTANCES.fetch_sub(1, Ordering::SeqCst);
    }
}

fn inbox_status_slug(s: InboxStatus) -> String {
    match s {
        InboxStatus::Idle => "idle",
        InboxStatus::Loading => "loading",
        InboxStatus::Offline => "offline",
        InboxStatus::Paused => "paused",
        InboxStatus::Success => "success",
        InboxStatus::Error => "error",
    }
    .to_string()
}

fn state_slug(s: SubjectState) -> String {
    match s {
        SubjectState::Open => "open",
        SubjectState::Reopened => "reopened",
        SubjectState::Closed => "closed",
        SubjectState::Completed => "completed",
        SubjectState::Duplicate => "duplicate",
        SubjectState::NotPlanned => "not_planned",
        SubjectState::Resolved => "resolved",
        SubjectState::Merged => "merged",
        SubjectState::Draft => "draft",
        SubjectState::MergeQueue => "merge_queue",
        SubjectState::Answered => "answered",
        SubjectState::Outdated => "outdated",
        SubjectState::ActionRequired => "action_required",
        SubjectState::Cancelled => "cancelled",
        SubjectState::Failure => "failure",
        SubjectState::InProgress => "in_progress",
        SubjectState::Pending => "pending",
        SubjectState::Queued => "queued",
        SubjectState::Requested => "requested",
        SubjectState::Skipped => "skipped",
        SubjectState::Stale => "stale",
        SubjectState::Success => "success",
        SubjectState::TimedOut => "timed_out",
        SubjectState::Waiting => "waiting",
    }
    .to_string()
}

fn issue_status_slug(k: forgecue::IssueStatusKind) -> String {
    match k {
        forgecue::IssueStatusKind::Backlog => "backlog",
        forgecue::IssueStatusKind::Todo => "todo",
        forgecue::IssueStatusKind::InProgress => "in_progress",
        forgecue::IssueStatusKind::InReview => "in_review",
        forgecue::IssueStatusKind::Done => "done",
        forgecue::IssueStatusKind::NotPlanned => "not_planned",
        forgecue::IssueStatusKind::Duplicate => "duplicate",
        forgecue::IssueStatusKind::Unknown => "unknown",
    }
    .to_string()
}

fn reaction_slug(c: forgecue::ReactionContent) -> String {
    match c {
        forgecue::ReactionContent::ThumbsUp => "thumbs_up",
        forgecue::ReactionContent::ThumbsDown => "thumbs_down",
        forgecue::ReactionContent::Laugh => "laugh",
        forgecue::ReactionContent::Hooray => "hooray",
        forgecue::ReactionContent::Confused => "confused",
        forgecue::ReactionContent::Heart => "heart",
        forgecue::ReactionContent::Rocket => "rocket",
        forgecue::ReactionContent::Eyes => "eyes",
    }
    .to_string()
}

// Keep unused imports clean in case future FFI surfaces reference them
#[allow(dead_code)]
fn _assert_types_wired(
    _m: AuthMethod,
    _g: GroupBy,
    _p: PortableFilters,
    _r: NotificationReason,
    _st: SubjectType,
) {
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn ffi_engine_ephemeral_lifecycle_and_config_roundtrip() {
        let engine = FfiEngine::new(FfiEngineConfig {
            storage_dir: None,
            config_path: None,
            in_memory_storage: true,
            in_memory_credentials: true,
            enable_background_scheduler: false,
        })
        .expect("new ffi engine");

        engine.start().await.expect("start");
        assert!(engine.is_running());

        let snap = engine.snapshot();
        assert_eq!(snap.total_count, 0);
        assert_eq!(snap.accounts.len(), 0);

        let token = engine
            .validate_search_token("ORG:ForgeCue")
            .expect("valid token");
        assert_eq!(token, "org:ForgeCue");

        engine.shutdown().await.expect("shutdown");
        assert!(!engine.is_running());
    }
}
