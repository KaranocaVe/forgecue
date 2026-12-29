//! Single-source flat wire DTOs and single-pass domain projections shared across FFI & C-ABI.

use std::collections::HashMap;
use std::hash::BuildHasher;

use forgecue::{
    Account, AccountNotifications, ActionFailure, ActionReport, CheckStatus, ConfigStatus,
    ContainerSummary, Engine, EngineStateSnapshot, FilterFacetCounts, ForgeCapabilities, ForgeKind,
    InboxStatus, IssueStatusKind, LanguageDescriptor, Notification, NotificationActionKind,
    NotificationGroup, OAuthScopeStatus, ProviderDescriptor, ReactionContent, RepositoryGroup,
    ReviewDecision, ReviewRequestType, ReviewState, StateEvent, SubjectState, SyncProgress,
    UserType, redact_hostname_for_display,
};
use serde::{Deserialize, Serialize};

use crate::error::BridgeErrorInfo;

/// Metadata describing a supported UI localization language.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BridgeLanguageDescriptor {
    pub code: String,
    pub native_name: String,
    pub english_name: String,
    pub posix_locale: String,
    pub windows_tag: String,
    pub is_rtl: bool,
}

impl From<LanguageDescriptor> for BridgeLanguageDescriptor {
    fn from(d: LanguageDescriptor) -> Self {
        Self {
            code: d.code.to_string(),
            native_name: d.native_name.to_string(),
            english_name: d.english_name.to_string(),
            posix_locale: d.posix_locale.to_string(),
            windows_tag: d.windows_tag.to_string(),
            is_rtl: d.is_rtl,
        }
    }
}

/// Validated, normalized global keyboard shortcut metadata.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BridgeShortcut {
    pub canonical: String,
    pub has_command_or_control: bool,
    pub has_control: bool,
    pub has_shift: bool,
    pub has_alt: bool,
    pub key: String,
}

/// Minimal notification identity passed into [`crate::plan_notification_delivery`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NotificationKey {
    pub account_id: String,
    pub notification_id: String,
}

impl NotificationKey {
    pub fn new(account_id: impl Into<String>, notification_id: impl Into<String>) -> Self {
        Self {
            account_id: account_id.into(),
            notification_id: notification_id.into(),
        }
    }

    pub fn composite_key(&self) -> String {
        format!("{}:{}", self.account_id, self.notification_id)
    }
}

/// Coalesced summary batch metadata returned inside [`BridgeDeliveryPlan`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BridgeCoalescedBatch {
    pub notification_id: String,
    pub count: u64,
    pub composite_keys: Vec<String>,
}

/// Deterministic desktop alert delivery & withdrawal plan produced via `BurstNotificationPlanner`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BridgeDeliveryPlan {
    pub individual_keys: Vec<String>,
    pub summary: Option<BridgeCoalescedBatch>,
    pub withdraw_ids: Vec<String>,
    pub next_active_batch_keys: Vec<String>,
}

/// Startup configuration passed into [`crate::BridgeEngine::new`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct BridgeEngineConfig {
    pub storage_dir: Option<String>,
    pub config_path: Option<String>,
    pub in_memory_storage: bool,
    pub in_memory_credentials: bool,
    pub enable_background_scheduler: bool,
    /// Loopback-only (`http://127.0.0.1:<port>/` or `http://[::1]:<port>/`) GitHub API base URL
    /// override for ephemeral real-engine tests; rejected unless strictly ephemeral.
    pub github_api_base_override: Option<String>,
}

impl Default for BridgeEngineConfig {
    fn default() -> Self {
        Self {
            storage_dir: None,
            config_path: None,
            in_memory_storage: false,
            in_memory_credentials: false,
            enable_background_scheduler: true,
            github_api_base_override: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BridgeConfigStatus {
    pub path: String,
    pub valid: bool,
    pub read_only: bool,
    pub newer_schema: bool,
    pub error: Option<String>,
}

impl From<&ConfigStatus> for BridgeConfigStatus {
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

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BridgeProviderDescriptor {
    pub id: String,
    pub display_name: String,
    pub category: String,
    pub category_display_name: String,
    pub read_state_ownership: String,
    pub credential_requirement: String,
    pub default_hostname: Option<String>,
    pub hostname_placeholder: String,
    pub hostname_editable: bool,
    pub supports_device_flow: bool,
    pub supports_cli_auth: bool,
    pub supports_mark_as_done: bool,
    pub done_semantics: String,
    pub is_destructive_done: bool,
    pub is_safe_for_auto_done: bool,
    pub supports_remote_resolve: bool,
    pub supports_unsubscribe: bool,
    pub identifier_prefix: Option<String>,
}

impl From<&ProviderDescriptor> for BridgeProviderDescriptor {
    fn from(d: &ProviderDescriptor) -> Self {
        Self {
            id: d.id.clone(),
            display_name: d.display_name.clone(),
            category: d.category.as_str().to_string(),
            category_display_name: d.category.display_name().to_string(),
            read_state_ownership: d.read_state_ownership.as_str().to_string(),
            credential_requirement: d.credential_requirement.as_str().to_string(),
            default_hostname: d.default_hostname.clone(),
            hostname_placeholder: d.hostname_placeholder.clone(),
            hostname_editable: d.hostname_editable,
            supports_device_flow: d.supports_device_flow,
            supports_cli_auth: d.supports_cli_auth,
            supports_mark_as_done: d.supports_mark_as_done,
            done_semantics: d.done_semantics.as_str().to_string(),
            is_destructive_done: d.is_destructive_done(),
            is_safe_for_auto_done: d.is_safe_for_auto_done(),
            supports_remote_resolve: d.supports_remote_resolve,
            supports_unsubscribe: d.supports_unsubscribe,
            identifier_prefix: d.identifier_prefix.clone(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BridgeCapabilities {
    pub read_state_ownership: String,
    pub mark_as_done: bool,
    pub done_semantics: String,
    pub is_destructive_done: bool,
    pub is_safe_for_auto_done: bool,
    pub remote_resolve: bool,
    pub unsubscribe_thread: bool,
    pub detailed_enrichment: bool,
    pub participating_filter: bool,
    pub oauth_scopes: bool,
    pub device_flow_auth: bool,
    pub cli_auth: bool,
}

impl From<ForgeCapabilities> for BridgeCapabilities {
    fn from(c: ForgeCapabilities) -> Self {
        Self {
            read_state_ownership: c.read_state_ownership.as_str().to_string(),
            mark_as_done: c.mark_as_done,
            done_semantics: c.done_semantics.as_str().to_string(),
            is_destructive_done: c.is_destructive_done(),
            is_safe_for_auto_done: c.is_safe_for_auto_done(),
            remote_resolve: c.remote_resolve,
            unsubscribe_thread: c.unsubscribe_thread,
            detailed_enrichment: c.detailed_enrichment,
            participating_filter: c.participating_filter,
            oauth_scopes: c.oauth_scopes,
            device_flow_auth: c.device_flow_auth,
            cli_auth: c.cli_auth,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BridgeOAuthScopeStatus {
    pub applicable: bool,
    pub has_required: bool,
    pub has_recommended: bool,
    pub has_alternate: bool,
    pub externally_managed_cli: bool,
    pub granted: Vec<String>,
    pub missing_required: Vec<String>,
    pub missing_recommended: Vec<String>,
}

impl From<OAuthScopeStatus> for BridgeOAuthScopeStatus {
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

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BridgeAccountWebUrls {
    pub profile: Option<String>,
    pub settings: Option<String>,
    pub issues: Option<String>,
    pub pull_requests: Option<String>,
    pub notifications: Option<String>,
    pub pat_settings: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BridgeAccount {
    pub id: String,
    pub forge: String,
    pub method: String,
    pub method_compact: String,
    pub method_slug: String,
    pub platform: String,
    pub hostname: String,
    pub version: Option<String>,
    pub user_id: String,
    pub login: String,
    pub display_name: Option<String>,
    pub avatar_url: Option<String>,
    pub scopes: Vec<String>,
    pub is_primary: bool,
    pub include_in_badge: bool,
    pub notify_os: bool,
    pub min_notify_urgency: Option<String>,
    pub capabilities: BridgeCapabilities,
    pub scope_status: BridgeOAuthScopeStatus,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BridgeLabel {
    pub name: String,
    pub color_hex: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BridgeReactionGroup {
    pub content: String,
    pub emoji: String,
    pub count: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BridgeReviewer {
    pub user: String,
    pub state: Option<String>,
    pub resolved_threads: u32,
    pub total_threads: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BridgeIssueField {
    pub name: String,
    pub value: String,
    pub fill_color: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BridgeNotification {
    pub id: String,
    pub composite_key: String,
    pub account_id: String,
    pub forge: String,
    pub source_category: String,
    pub container_kind: String,
    pub urgency: String,
    pub excerpt: Option<String>,
    pub unread: bool,
    pub updated_at_iso: String,
    pub updated_at_epoch_ms: i64,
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
    pub display_container_name: String,
    pub actor_login: Option<String>,
    pub actor_name: Option<String>,
    pub actor_avatar_url: Option<String>,
    pub actor_is_bot: bool,
    pub display_actor_label: Option<String>,
    pub comment_count: Option<u32>,
    pub reactions_count: Option<u32>,
    pub reactions: Vec<BridgeReactionGroup>,
    pub labels: Vec<BridgeLabel>,
    pub label_count: Option<u32>,
    pub milestone_title: Option<String>,
    pub milestone_open: Option<bool>,
    pub checks_status: Option<String>,
    pub checks_passed: u32,
    pub checks_failed: u32,
    pub checks_total: u32,
    pub review_decision: Option<String>,
    pub review_requested: Vec<String>,
    pub reviewers: Vec<BridgeReviewer>,
    pub issue_type_name: Option<String>,
    pub issue_status_name: Option<String>,
    pub issue_status_kind: Option<String>,
    pub issue_fields: Vec<BridgeIssueField>,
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

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BridgeRepositoryGroup {
    pub account_id: String,
    pub repo_full_name: String,
    pub repo_html_url: String,
    pub notifications: Vec<BridgeNotification>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BridgeNotificationGroup {
    pub key: String,
    pub group_by: String,
    pub title: String,
    pub subtitle: Option<String>,
    pub account_id: Option<String>,
    pub forge: Option<String>,
    pub source_category: Option<String>,
    pub container_kind: Option<String>,
    pub html_url: Option<String>,
    pub unread_count: u64,
    pub latest_updated_at_epoch_ms: i64,
    pub notifications: Vec<BridgeNotification>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BridgeContainerSummary {
    pub account_id: String,
    pub forge: String,
    pub container_kind: String,
    pub full_name: String,
    pub display_name: String,
    pub html_url: String,
    pub total_count: u64,
    pub unread_count: u64,
}

impl From<&ContainerSummary> for BridgeContainerSummary {
    fn from(c: &ContainerSummary) -> Self {
        Self {
            account_id: c.account_id.as_str().to_string(),
            forge: c.forge.as_str().to_string(),
            container_kind: c.container_kind.as_str().to_string(),
            full_name: c.full_name.clone(),
            display_name: c.display_name.clone(),
            html_url: c.html_url.clone(),
            total_count: c.total_count as u64,
            unread_count: c.unread_count as u64,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BridgeAccountNotifications {
    pub account_id: String,
    pub forge: String,
    pub hostname: String,
    pub account_login: String,
    pub notifications: Vec<BridgeNotification>,
    pub error: Option<BridgeErrorInfo>,
    pub sso_required: bool,
    pub transport_failure: bool,
    pub synced_at_iso: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BridgeActionFailure {
    pub account_id: String,
    pub notification_id: String,
    pub action: String,
    pub error: BridgeErrorInfo,
}

impl From<&ActionFailure> for BridgeActionFailure {
    fn from(f: &ActionFailure) -> Self {
        let action = match f.action {
            NotificationActionKind::MarkAsRead => "mark_as_read",
            NotificationActionKind::MarkAsDone => "mark_as_done",
            NotificationActionKind::Resolve => "resolve",
            NotificationActionKind::Unsubscribe => "unsubscribe",
            _ => "unknown",
        };
        Self {
            account_id: f.account_id.clone(),
            notification_id: f.notification_id.clone(),
            action: action.to_string(),
            error: BridgeErrorInfo::from(&f.error),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BridgeActionReport {
    pub succeeded_ids: Vec<String>,
    pub failed_ids: Vec<String>,
    pub first_error: Option<BridgeErrorInfo>,
}

impl From<ActionReport> for BridgeActionReport {
    fn from(r: ActionReport) -> Self {
        let first_error = r.failed.first().map(|(_, e)| BridgeErrorInfo::from(e));
        let failed_ids = r.failed.into_iter().map(|(id, _)| id).collect();
        Self {
            succeeded_ids: r.succeeded_ids,
            failed_ids,
            first_error,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BridgeFacetEntry {
    pub key: String,
    pub count: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BridgeFacetCounts {
    pub user_types: Vec<BridgeFacetEntry>,
    pub subject_types: Vec<BridgeFacetEntry>,
    pub states: Vec<BridgeFacetEntry>,
    pub issue_statuses: Vec<BridgeFacetEntry>,
    pub reasons: Vec<BridgeFacetEntry>,
    pub review_request_types: Vec<BridgeFacetEntry>,
    pub accounts: Vec<BridgeFacetEntry>,
    pub categories: Vec<BridgeFacetEntry>,
    pub forges: Vec<BridgeFacetEntry>,
    pub source_categories: Vec<BridgeFacetEntry>,
    pub urgencies: Vec<BridgeFacetEntry>,
}

impl From<&FilterFacetCounts> for BridgeFacetCounts {
    fn from(f: &FilterFacetCounts) -> Self {
        fn map_entries<K: Serialize>(map: &HashMap<K, usize>) -> Vec<BridgeFacetEntry> {
            let mut entries: Vec<BridgeFacetEntry> = map
                .iter()
                .filter_map(|(k, &count)| {
                    serde_json::to_value(k)
                        .ok()
                        .and_then(|v| v.as_str().map(ToString::to_string))
                        .map(|key| BridgeFacetEntry {
                            key,
                            count: count as u64,
                        })
                })
                .collect();
            entries.sort_by(|a, b| a.key.cmp(&b.key));
            entries
        }
        Self {
            user_types: map_entries(&f.user_types),
            subject_types: map_entries(&f.subject_types),
            states: map_entries(&f.states),
            issue_statuses: map_entries(&f.issue_statuses),
            reasons: map_entries(&f.reasons),
            review_request_types: map_entries(&f.review_request_types),
            accounts: map_entries(&f.accounts),
            categories: map_entries(&f.categories),
            forges: map_entries(&f.forges),
            source_categories: map_entries(&f.source_categories),
            urgencies: map_entries(&f.urgencies),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BridgeStateSnapshot {
    pub revision: u64,
    pub status: String,
    pub is_online: bool,
    pub is_paused: bool,
    pub is_recovering: bool,
    pub global_error: Option<BridgeErrorInfo>,
    pub accounts: Vec<BridgeAccount>,
    pub account_notifications: Vec<BridgeAccountNotifications>,
    pub total_count: u64,
    pub unread_count: u64,
    pub badge_count: u64,
    pub urgent_unread_count: u64,
    pub failed_account_count: u64,
    pub per_account_unread: Vec<BridgeFacetEntry>,
    pub action_failures: Vec<BridgeActionFailure>,
    pub config_status: BridgeConfigStatus,
    pub last_sync_at_iso: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct BridgeQueryParams {
    pub search_query: Option<String>,
    pub account_ids: Vec<String>,
    pub unread_only: Option<bool>,
    pub reasons: Vec<String>,
    pub forges: Vec<String>,
    pub source_categories: Vec<String>,
    pub urgencies: Vec<String>,
    pub repository: Option<String>,
    pub category: Option<String>,
    pub group_by: Option<String>,
    pub sort_order: String,
    pub apply_account_filter: bool,
    pub deduplicate_by_url: bool,
    pub limit: Option<u32>,
    pub offset: Option<u32>,
}

impl Default for BridgeQueryParams {
    fn default() -> Self {
        Self {
            search_query: None,
            account_ids: Vec::new(),
            unread_only: None,
            reasons: Vec::new(),
            forges: Vec::new(),
            source_categories: Vec::new(),
            urgencies: Vec::new(),
            repository: None,
            category: None,
            group_by: None,
            sort_order: String::new(),
            apply_account_filter: true,
            deduplicate_by_url: false,
            limit: None,
            offset: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BridgeDeviceFlowInfo {
    pub hostname: String,
    pub client_id: String,
    pub user_code: String,
    pub verification_uri: String,
    pub interval_secs: u64,
    pub expires_at_iso: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BridgeDeviceFlowPollResult {
    pub authorized: bool,
    pub next_interval_secs: u64,
    pub account: Option<BridgeAccount>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BridgeDiscoveredGhCliAccount {
    pub kind: String,
    pub login: Option<String>,
    pub active: bool,
    pub token_source: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BridgeSyncProgress {
    pub in_progress: bool,
    pub completed_accounts: u64,
    pub total_accounts: u64,
}

impl From<SyncProgress> for BridgeSyncProgress {
    fn from(p: SyncProgress) -> Self {
        Self {
            in_progress: p.in_progress,
            completed_accounts: p.completed_accounts as u64,
            total_accounts: p.total_accounts as u64,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum BridgeStateEvent {
    #[serde(rename_all = "camelCase")]
    EngineStarted { revision: u64 },
    #[serde(rename_all = "camelCase")]
    EngineStopped { revision: u64 },
    #[serde(rename_all = "camelCase")]
    StatusChanged {
        revision: u64,
        status: String,
        is_online: bool,
        is_paused: bool,
        global_error: Option<BridgeErrorInfo>,
    },
    #[serde(rename_all = "camelCase")]
    AccountsChanged {
        revision: u64,
        account_ids: Vec<String>,
    },
    #[serde(rename_all = "camelCase")]
    NotificationsUpdated {
        revision: u64,
        account_id: Option<String>,
        total_count: u64,
        unread_count: u64,
    },
    #[serde(rename_all = "camelCase")]
    NewNotificationsArrived {
        revision: u64,
        notifications: Vec<BridgeNotification>,
    },
    #[serde(rename_all = "camelCase")]
    NotificationsCleared {
        revision: u64,
        composite_keys: Vec<String>,
    },
    #[serde(rename_all = "camelCase")]
    ActionFailed {
        revision: u64,
        failure: BridgeActionFailure,
    },
    #[serde(rename_all = "camelCase")]
    ConfigChanged {
        revision: u64,
        status: BridgeConfigStatus,
    },
}

/// Build an immutable provider descriptor lookup map for custom-provider urgency & category resolution.
pub fn build_provider_map(engine: &Engine) -> HashMap<ForgeKind, ProviderDescriptor> {
    engine
        .capabilities()
        .providers()
        .into_iter()
        .map(|d| (d.forge.clone(), d))
        .collect()
}

/// Single-pass account projection resolving per-account capabilities and OAuth scopes once.
pub fn map_account(engine: &Engine, a: &Account) -> BridgeAccount {
    let policy = a.effective_delivery_policy();
    let capabilities = engine
        .capabilities()
        .for_account(&a.id)
        .unwrap_or_else(|_| a.capabilities())
        .into();
    let scope_status = engine
        .capabilities()
        .scope_status(&a.id)
        .unwrap_or_else(|_| a.scope_status())
        .into();

    BridgeAccount {
        id: a.id.as_str().to_string(),
        forge: a.forge.as_str().to_string(),
        method: a.method.display_name().to_string(),
        method_compact: a.method.compact_label().to_string(),
        method_slug: a.method.slug().to_string(),
        platform: a.platform.display_name().to_string(),
        hostname: redact_hostname_for_display(&a.hostname),
        version: a.version.clone(),
        user_id: a.user.id.clone(),
        login: a.user.login.clone(),
        display_name: a.user.name.clone(),
        avatar_url: a.user.avatar_url.as_ref().map(ToString::to_string),
        scopes: a.scopes.clone(),
        is_primary: a.position == 0,
        include_in_badge: policy.include_in_badge,
        notify_os: policy.notify_os,
        min_notify_urgency: policy.min_notify_urgency.map(|u| u.as_str().to_string()),
        capabilities,
        scope_status,
    }
}

/// Project a domain [`Notification`] using optional registered provider descriptors so custom
/// adapters receive their declared `source_category` and `effective_urgency_with_providers`.
pub fn map_notification<S: BuildHasher>(
    n: &Notification,
    providers: Option<&HashMap<ForgeKind, ProviderDescriptor, S>>,
) -> BridgeNotification {
    let actor = n.subject.user.as_ref().or(n.subject.author.as_ref());
    let category = providers
        .and_then(|map| map.get(&n.forge))
        .map_or_else(|| n.forge.category(), |d| d.category);
    let checks_status = n.subject.checks.map(|c| match c.status {
        CheckStatus::Success => "success".to_string(),
        CheckStatus::Failure => "failure".to_string(),
        CheckStatus::Pending => "pending".to_string(),
        _ => "unknown".to_string(),
    });
    let review_decision = n.subject.review_decision.map(|d| match d {
        ReviewDecision::Approved => "approved".to_string(),
        ReviewDecision::ChangesRequested => "changes_requested".to_string(),
        ReviewDecision::ReviewRequired => "review_required".to_string(),
        _ => "unknown".to_string(),
    });

    BridgeNotification {
        id: n.id.clone(),
        composite_key: n.composite_key(),
        account_id: n.account_id.as_str().to_string(),
        forge: n.forge.as_str().to_string(),
        source_category: category.as_str().to_string(),
        container_kind: n.repository.kind.as_str().to_string(),
        urgency: n
            .effective_urgency_with_providers(providers)
            .as_str()
            .to_string(),
        excerpt: n.subject.excerpt.clone(),
        unread: n.unread,
        updated_at_iso: n.updated_at.to_rfc3339(),
        updated_at_epoch_ms: n.updated_at.timestamp_millis(),
        reason: n.reason.as_code().to_string(),
        title: n.subject.title.clone(),
        subject_type: n.subject.subject_type.as_str().to_string(),
        identifier: n.subject.identifier(&n.forge),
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
        display_container_name: n.display_container_name(),
        actor_login: actor.map(|u| u.login.clone()),
        actor_name: actor.and_then(|u| u.name.clone()),
        actor_avatar_url: actor.and_then(|u| u.avatar_url.as_ref().map(ToString::to_string)),
        actor_is_bot: actor.is_some_and(|u| u.user_type == UserType::Bot),
        display_actor_label: n.display_actor_label(),
        comment_count: n.subject.comment_count,
        reactions_count: n.subject.reactions_count,
        reactions: n
            .subject
            .reaction_groups
            .iter()
            .map(|g| BridgeReactionGroup {
                content: reaction_slug(g.content),
                emoji: g.content.emoji().to_string(),
                count: g.count,
            })
            .collect(),
        labels: n
            .subject
            .labels
            .iter()
            .map(|l| BridgeLabel {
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
                _ => "unknown".to_string(),
            })
            .collect(),
        reviewers: n
            .subject
            .reviewers
            .iter()
            .map(|r| BridgeReviewer {
                user: r.user.clone(),
                state: r.state.map(|s| match s {
                    ReviewState::Approved => "approved".to_string(),
                    ReviewState::ChangesRequested => "changes_requested".to_string(),
                    ReviewState::Commented => "commented".to_string(),
                    ReviewState::Dismissed => "dismissed".to_string(),
                    ReviewState::Pending => "pending".to_string(),
                    _ => "unknown".to_string(),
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
            .map(|f| BridgeIssueField {
                name: f.name.clone(),
                value: f.value.clone(),
                fill_color: f.fill_color.clone(),
            })
            .collect(),
        parent_issue_number: n.subject.parent_issue.as_ref().map(|p| p.number),
        parent_issue_url: n.subject.parent_issue.as_ref().map(|p| p.url.to_string()),
        sub_issues_completed: n.subject.sub_issue_progress.map(|s| s.completed),
        sub_issues_total: n.subject.sub_issue_progress.map(|s| s.total),
        linked_issues_count: u32::try_from(n.subject.linked_issues.len()).unwrap_or(u32::MAX),
        is_stacked: n.subject.is_stacked,
        stack_position: n.subject.stack_position,
        stack_depth: n.subject.stack_depth,
        order: n.order,
        enriched: n.subject.enriched,
    }
}

pub fn map_repository_group<S: BuildHasher>(
    g: &RepositoryGroup,
    providers: Option<&HashMap<ForgeKind, ProviderDescriptor, S>>,
) -> BridgeRepositoryGroup {
    BridgeRepositoryGroup {
        account_id: g.account_id.as_str().to_string(),
        repo_full_name: g.repository_full_name.clone(),
        repo_html_url: g.repository_html_url.clone(),
        notifications: g
            .notifications
            .iter()
            .map(|n| map_notification(n, providers))
            .collect(),
    }
}

pub fn map_notification_group<S: BuildHasher>(
    g: &NotificationGroup,
    providers: Option<&HashMap<ForgeKind, ProviderDescriptor, S>>,
) -> BridgeNotificationGroup {
    BridgeNotificationGroup {
        key: g.key.clone(),
        group_by: g.group_by.as_str().to_string(),
        title: g.title.clone(),
        subtitle: g.subtitle.clone(),
        account_id: g.account_id.as_ref().map(|a| a.as_str().to_string()),
        forge: g.forge.as_ref().map(|f| f.as_str().to_string()),
        source_category: g.source_category.map(|c| c.as_str().to_string()),
        container_kind: g.container_kind.map(|k| k.as_str().to_string()),
        html_url: g.html_url.clone(),
        unread_count: g.unread_count as u64,
        latest_updated_at_epoch_ms: g.latest_updated_at.timestamp_millis(),
        notifications: g
            .notifications
            .iter()
            .map(|n| map_notification(n, providers))
            .collect(),
    }
}

pub fn map_account_notifications<S: BuildHasher>(
    b: &AccountNotifications,
    providers: Option<&HashMap<ForgeKind, ProviderDescriptor, S>>,
) -> BridgeAccountNotifications {
    BridgeAccountNotifications {
        account_id: b.account_id.as_str().to_string(),
        forge: b.forge.as_str().to_string(),
        hostname: redact_hostname_for_display(&b.hostname),
        account_login: b.account_login.clone(),
        notifications: b
            .notifications
            .iter()
            .map(|n| map_notification(n, providers))
            .collect(),
        error: b.error.as_ref().map(BridgeErrorInfo::from),
        sso_required: b.sso_required,
        transport_failure: b.transport_failure,
        synced_at_iso: b.synced_at.map(|d| d.to_rfc3339()),
    }
}

/// Single-pass snapshot projection resolving each account once and passing registered provider
/// descriptors into every notification mapping.
pub fn map_snapshot<S: BuildHasher>(
    engine: &Engine,
    s: &EngineStateSnapshot,
    providers: Option<&HashMap<ForgeKind, ProviderDescriptor, S>>,
) -> BridgeStateSnapshot {
    let mut per_account_unread: Vec<BridgeFacetEntry> = s
        .per_account_unread
        .iter()
        .map(|(aid, &count)| BridgeFacetEntry {
            key: aid.as_str().to_string(),
            count: count as u64,
        })
        .collect();
    per_account_unread.sort_by(|a, b| a.key.cmp(&b.key));

    let account_notifications = if let Some(p) = providers {
        s.account_notifications
            .iter()
            .map(|b| map_account_notifications(b, Some(p)))
            .collect()
    } else {
        let owned = build_provider_map(engine);
        s.account_notifications
            .iter()
            .map(|b| map_account_notifications(b, Some(&owned)))
            .collect()
    };

    BridgeStateSnapshot {
        revision: s.revision,
        status: inbox_status_slug(s.status),
        is_online: s.is_online,
        is_paused: s.is_paused,
        is_recovering: s.is_recovering,
        global_error: s.global_error.as_ref().map(BridgeErrorInfo::from),
        accounts: s.accounts.iter().map(|a| map_account(engine, a)).collect(),
        account_notifications,
        total_count: s.total_count as u64,
        unread_count: s.unread_count as u64,
        badge_count: s.badge_count as u64,
        urgent_unread_count: s.urgent_unread_count as u64,
        failed_account_count: s.failed_account_count as u64,
        per_account_unread,
        action_failures: s
            .action_failures
            .iter()
            .map(BridgeActionFailure::from)
            .collect(),
        config_status: BridgeConfigStatus::from(&s.config_status),
        last_sync_at_iso: s.last_sync_at.map(|d| d.to_rfc3339()),
    }
}

/// Convert a core [`StateEvent`] into [`BridgeStateEvent`], honoring custom provider descriptors
/// for arriving notifications and preserving `global_error` on `StatusChanged`.
pub fn map_state_event<S: BuildHasher>(
    e: StateEvent,
    providers: Option<&HashMap<ForgeKind, ProviderDescriptor, S>>,
) -> Option<BridgeStateEvent> {
    Some(match e {
        StateEvent::EngineStarted { revision } => BridgeStateEvent::EngineStarted { revision },
        StateEvent::EngineStopped { revision } => BridgeStateEvent::EngineStopped { revision },
        StateEvent::StatusChanged {
            revision,
            status,
            is_online,
            is_paused,
            global_error,
        } => BridgeStateEvent::StatusChanged {
            revision,
            status: inbox_status_slug(status),
            is_online,
            is_paused,
            global_error: global_error.as_ref().map(BridgeErrorInfo::from),
        },
        StateEvent::AccountsChanged {
            revision,
            account_ids,
        } => BridgeStateEvent::AccountsChanged {
            revision,
            account_ids: account_ids.into_iter().map(|id| id.to_string()).collect(),
        },
        StateEvent::NotificationsUpdated {
            revision,
            account_id,
            total_count,
            unread_count,
        } => BridgeStateEvent::NotificationsUpdated {
            revision,
            account_id: account_id.map(|id| id.to_string()),
            total_count: total_count as u64,
            unread_count: unread_count as u64,
        },
        StateEvent::NewNotificationsArrived {
            revision,
            notifications,
        } => BridgeStateEvent::NewNotificationsArrived {
            revision,
            notifications: notifications
                .iter()
                .map(|n| map_notification(n, providers))
                .collect(),
        },
        StateEvent::NotificationsCleared {
            revision,
            composite_keys,
        } => BridgeStateEvent::NotificationsCleared {
            revision,
            composite_keys,
        },
        StateEvent::ActionFailed { revision, failure } => BridgeStateEvent::ActionFailed {
            revision,
            failure: BridgeActionFailure::from(&failure),
        },
        StateEvent::ConfigChanged { revision, status } => BridgeStateEvent::ConfigChanged {
            revision,
            status: BridgeConfigStatus::from(&status),
        },
        _ => return None,
    })
}

pub fn inbox_status_slug(s: InboxStatus) -> String {
    match s {
        InboxStatus::Idle => "idle",
        InboxStatus::Loading => "loading",
        InboxStatus::Offline => "offline",
        InboxStatus::Paused => "paused",
        InboxStatus::Success => "success",
        InboxStatus::Error => "error",
        _ => "unknown",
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
        _ => "unknown",
    }
    .to_string()
}

fn issue_status_slug(k: IssueStatusKind) -> String {
    match k {
        IssueStatusKind::Backlog => "backlog",
        IssueStatusKind::Todo => "todo",
        IssueStatusKind::InProgress => "in_progress",
        IssueStatusKind::InReview => "in_review",
        IssueStatusKind::Done => "done",
        IssueStatusKind::NotPlanned => "not_planned",
        IssueStatusKind::Duplicate => "duplicate",
        IssueStatusKind::Unknown | _ => "unknown",
    }
    .to_string()
}

fn reaction_slug(c: ReactionContent) -> String {
    match c {
        ReactionContent::ThumbsUp => "thumbs_up",
        ReactionContent::ThumbsDown => "thumbs_down",
        ReactionContent::Laugh => "laugh",
        ReactionContent::Hooray => "hooray",
        ReactionContent::Confused => "confused",
        ReactionContent::Heart => "heart",
        ReactionContent::Rocket => "rocket",
        ReactionContent::Eyes => "eyes",
        _ => "unknown",
    }
    .to_string()
}
