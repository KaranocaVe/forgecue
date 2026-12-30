//! Single-source flat wire DTOs and single-pass domain projections shared across FFI & C-ABI.
//!
//! All cross-boundary records and [`BridgeStateEvent`] are declared once in
//! [`crate::for_each_bridge_dto!`] so `forgecue-bridge` emits the concrete Serde types and
//! `forgecue-ffi` binds them directly via UniFFI 0.33 `#[uniffi::remote]` with zero mirror structs
//! or `From` conversion boilerplate.

use std::collections::HashMap;
use std::hash::BuildHasher;

use forgecue::{
    Account, AccountId, AccountNotifications, ActionEligibility, ActionFailure, ActionReport,
    ConfigStatus, ContainerSummary, Engine, EngineStateSnapshot, FilterFacetCounts,
    ForgeCapabilities, ForgeKind, LanguageDescriptor, Notification, NotificationGroup,
    OAuthScopeStatus, ProviderDescriptor, RepositoryGroup, SemanticTone, StateEvent, SyncProgress,
    UserType, redact_hostname_for_display, semantic_tone_for_subject_state,
    semantic_tone_for_urgency,
};
use serde::{Deserialize, Serialize};

/// Single-source schema macro declaring every wire DTO shared between `forgecue-bridge`,
/// `forgecue-cabi` (Serde JSON), and `forgecue-ffi` (UniFFI `#[uniffi::remote]`).
///
/// Adding or editing a field here updates Serde JSON, C-ABI, UniFFI, and Swift bindings in lockstep.
#[macro_export]
macro_rules! for_each_bridge_dto {
    ($callback:ident) => {
        $callback! {
            records {
                /// Sanitized diagnostic error info embedded inside snapshots, state events, and action reports.
                serde(rename_all = "camelCase")
                struct BridgeErrorInfo => FfiErrorInfo ("FfiErrorInfo") {
                    kind: String,
                    message: String,
                    @serde(default, skip_serializing_if = "Option::is_none")
                    http_status: Option<u16>,
                    @serde(default, skip_serializing_if = "Option::is_none")
                    retry_after_secs: Option<u64>,
                    sso_required: bool,
                }

                /// Metadata describing a supported UI localization language.
                serde(rename_all = "camelCase")
                struct BridgeLanguageDescriptor => FfiLanguageDescriptor ("FfiLanguageDescriptor") {
                    code: String,
                    native_name: String,
                    english_name: String,
                    posix_locale: String,
                    windows_tag: String,
                    is_rtl: bool,
                }

                /// Validated, normalized global keyboard shortcut metadata.
                serde(rename_all = "camelCase")
                struct BridgeShortcut => FfiShortcut ("FfiShortcut") {
                    canonical: String,
                    has_command_or_control: bool,
                    has_control: bool,
                    has_shift: bool,
                    has_alt: bool,
                    key: String,
                }

                /// Minimal notification identity passed into notification delivery planning.
                serde(rename_all = "camelCase")
                struct NotificationKey => FfiNotificationKey ("FfiNotificationKey") {
                    account_id: String,
                    notification_id: String,
                }

                /// Coalesced summary batch metadata returned inside a delivery plan.
                serde(rename_all = "camelCase")
                struct BridgeCoalescedBatch => FfiCoalescedBatch ("FfiCoalescedBatch") {
                    notification_id: String,
                    count: u64,
                    composite_keys: Vec<String>,
                }

                /// Deterministic desktop alert delivery & withdrawal plan produced via `BurstNotificationPlanner`.
                serde(rename_all = "camelCase")
                struct BridgeDeliveryPlan => FfiDeliveryPlan ("FfiDeliveryPlan") {
                    individual_keys: Vec<String>,
                    summary: Option<BridgeCoalescedBatch>,
                    withdraw_ids: Vec<String>,
                    next_active_batch_keys: Vec<String>,
                }

                /// Startup configuration passed into engine construction.
                serde(rename_all = "camelCase", default)
                struct BridgeEngineConfig => FfiEngineConfig ("FfiEngineConfig") {
                    storage_dir: Option<String>,
                    config_path: Option<String>,
                    in_memory_storage: bool,
                    in_memory_credentials: bool,
                    enable_background_scheduler: bool,
                    /// Loopback-only (`http://127.0.0.1:<port>/` or `http://[::1]:<port>/`) GitHub API base URL
                    /// override for ephemeral real-engine tests; rejected unless strictly ephemeral.
                    @uniffi(default = None)
                    github_api_base_override: Option<String>,
                }

                /// Configuration file health status surfaced to frontends.
                serde(rename_all = "camelCase")
                struct BridgeConfigStatus => FfiConfigStatus ("FfiConfigStatus") {
                    path: String,
                    valid: bool,
                    read_only: bool,
                    newer_schema: bool,
                    error: Option<String>,
                }

                /// Self-describing notification provider descriptor.
                serde(rename_all = "camelCase")
                struct BridgeProviderDescriptor => FfiProviderDescriptor ("FfiProviderDescriptor") {
                    id: String,
                    display_name: String,
                    category: String,
                    category_display_name: String,
                    read_state_ownership: String,
                    credential_requirement: String,
                    default_hostname: Option<String>,
                    hostname_placeholder: String,
                    hostname_editable: bool,
                    supports_device_flow: bool,
                    supports_cli_auth: bool,
                    supports_mark_as_done: bool,
                    done_semantics: String,
                    is_destructive_done: bool,
                    is_safe_for_auto_done: bool,
                    supports_remote_resolve: bool,
                    supports_unsubscribe: bool,
                    identifier_prefix: Option<String>,
                }

                /// Effective capability matrix for an enrolled account.
                serde(rename_all = "camelCase")
                struct BridgeCapabilities => FfiCapabilities ("FfiCapabilities") {
                    read_state_ownership: String,
                    mark_as_done: bool,
                    done_semantics: String,
                    is_destructive_done: bool,
                    is_safe_for_auto_done: bool,
                    remote_resolve: bool,
                    unsubscribe_thread: bool,
                    detailed_enrichment: bool,
                    participating_filter: bool,
                    oauth_scopes: bool,
                    device_flow_auth: bool,
                    cli_auth: bool,
                }

                /// OAuth/token scope sufficiency evaluation for an enrolled account.
                serde(rename_all = "camelCase")
                struct BridgeOAuthScopeStatus => FfiScopeStatus ("FfiScopeStatus") {
                    applicable: bool,
                    has_required: bool,
                    has_recommended: bool,
                    has_alternate: bool,
                    externally_managed_cli: bool,
                    granted: Vec<String>,
                    missing_required: Vec<String>,
                    missing_recommended: Vec<String>,
                }

                /// Web shortcut URLs resolved for an enrolled account.
                serde(rename_all = "camelCase")
                struct BridgeAccountWebUrls => FfiAccountWebUrls ("FfiAccountWebUrls") {
                    profile: Option<String>,
                    settings: Option<String>,
                    issues: Option<String>,
                    pull_requests: Option<String>,
                    notifications: Option<String>,
                    pat_settings: Option<String>,
                }

                /// Enrolled notification source account with capabilities, scopes, and presentation handle.
                serde(rename_all = "camelCase")
                struct BridgeAccount => FfiAccount ("FfiAccount") {
                    id: String,
                    forge: String,
                    method: String,
                    method_compact: String,
                    method_slug: String,
                    platform: String,
                    hostname: String,
                    version: Option<String>,
                    user_id: String,
                    login: String,
                    display_name: Option<String>,
                    display_handle: String,
                    avatar_url: Option<String>,
                    scopes: Vec<String>,
                    is_primary: bool,
                    include_in_badge: bool,
                    notify_os: bool,
                    min_notify_urgency: Option<String>,
                    capabilities: BridgeCapabilities,
                    scope_status: BridgeOAuthScopeStatus,
                }

                /// Issue/PR label tag with hex color.
                serde(rename_all = "camelCase")
                struct BridgeLabel => FfiLabel ("FfiLabel") {
                    name: String,
                    color_hex: String,
                }

                /// Reaction emoji count group.
                serde(rename_all = "camelCase")
                struct BridgeReactionGroup => FfiReaction ("FfiReaction") {
                    content: String,
                    emoji: String,
                    count: u32,
                }

                /// Pull request reviewer status and review thread resolution count.
                serde(rename_all = "camelCase")
                struct BridgeReviewer => FfiReviewer ("FfiReviewer") {
                    user: String,
                    state: Option<String>,
                    resolved_threads: u32,
                    total_threads: u32,
                }

                /// Enriched custom issue field value.
                serde(rename_all = "camelCase")
                struct BridgeIssueField => FfiIssueField ("FfiIssueField") {
                    name: String,
                    value: String,
                    fill_color: Option<String>,
                }

                /// Canonical per-notification action eligibility derived from domain rules and account capabilities.
                serde(rename_all = "camelCase")
                struct BridgeActionEligibility => FfiActionEligibility ("FfiActionEligibility") {
                    can_mark_read: bool,
                    can_mark_done: bool,
                    is_destructive_done: bool,
                    is_safe_for_auto_done: bool,
                    done_semantics: String,
                    can_resolve: bool,
                    can_unsubscribe: bool,
                }

                /// Flat wire notification projection shared identically across all native frontends.
                serde(rename_all = "camelCase")
                struct BridgeNotification => FfiNotification ("FfiNotification") {
                    id: String,
                    composite_key: String,
                    account_id: String,
                    forge: String,
                    source_category: String,
                    container_kind: String,
                    urgency: String,
                    excerpt: Option<String>,
                    unread: bool,
                    updated_at_iso: String,
                    /// Unix timestamp in milliseconds for zero-parse native date rendering.
                    updated_at_epoch_ms: i64,
                    reason: String,
                    title: String,
                    subject_type: String,
                    identifier: Option<String>,
                    state: Option<String>,
                    html_url: String,
                    repo_name: String,
                    repo_full_name: String,
                    repo_html_url: String,
                    repo_owner_login: String,
                    repo_owner_avatar_url: Option<String>,
                    display_container_name: String,
                    actor_login: Option<String>,
                    actor_name: Option<String>,
                    actor_avatar_url: Option<String>,
                    actor_is_bot: bool,
                    display_actor_label: Option<String>,
                    comment_count: Option<u32>,
                    reactions_count: Option<u32>,
                    reactions: Vec<BridgeReactionGroup>,
                    labels: Vec<BridgeLabel>,
                    label_count: Option<u32>,
                    milestone_title: Option<String>,
                    milestone_open: Option<bool>,
                    checks_status: Option<String>,
                    checks_passed: u32,
                    checks_failed: u32,
                    checks_total: u32,
                    review_decision: Option<String>,
                    review_requested: Vec<String>,
                    reviewers: Vec<BridgeReviewer>,
                    issue_type_name: Option<String>,
                    issue_status_name: Option<String>,
                    issue_status_kind: Option<String>,
                    issue_fields: Vec<BridgeIssueField>,
                    parent_issue_number: Option<u64>,
                    parent_issue_url: Option<String>,
                    sub_issues_completed: Option<u32>,
                    sub_issues_total: Option<u32>,
                    linked_issues_count: u32,
                    is_stacked: bool,
                    stack_position: Option<u32>,
                    stack_depth: Option<u32>,
                    order: u64,
                    enriched: bool,
                    eligibility: BridgeActionEligibility,
                    state_tone: String,
                    urgency_tone: String,
                }

                /// Notifications grouped by repository/container.
                serde(rename_all = "camelCase")
                struct BridgeRepositoryGroup => FfiRepositoryGroup ("FfiRepositoryGroup") {
                    account_id: String,
                    repo_full_name: String,
                    repo_html_url: String,
                    notifications: Vec<BridgeNotification>,
                }

                /// Notifications grouped by any `GroupBy` axis (repository, date, account, source category, urgency).
                serde(rename_all = "camelCase")
                struct BridgeNotificationGroup => FfiNotificationGroup ("FfiNotificationGroup") {
                    key: String,
                    group_by: String,
                    title: String,
                    subtitle: Option<String>,
                    account_id: Option<String>,
                    forge: Option<String>,
                    source_category: Option<String>,
                    container_kind: Option<String>,
                    html_url: Option<String>,
                    unread_count: u64,
                    latest_updated_at_epoch_ms: i64,
                    notifications: Vec<BridgeNotification>,
                }

                /// Account-scoped container summary for sidebar/navigation lists.
                serde(rename_all = "camelCase")
                struct BridgeContainerSummary => FfiContainerSummary ("FfiContainerSummary") {
                    account_id: String,
                    forge: String,
                    container_kind: String,
                    full_name: String,
                    display_name: String,
                    html_url: String,
                    total_count: u64,
                    unread_count: u64,
                }

                /// Per-account notification bucket inside a state snapshot.
                serde(rename_all = "camelCase")
                struct BridgeAccountNotifications => FfiAccountNotifications ("FfiAccountNotifications") {
                    account_id: String,
                    forge: String,
                    hostname: String,
                    account_login: String,
                    notifications: Vec<BridgeNotification>,
                    error: Option<BridgeErrorInfo>,
                    sso_required: bool,
                    transport_failure: bool,
                    synced_at_iso: Option<String>,
                }

                /// Session-local failure recorded for an individual notification action.
                serde(rename_all = "camelCase")
                struct BridgeActionFailure => FfiActionFailure ("FfiActionFailure") {
                    account_id: String,
                    notification_id: String,
                    action: String,
                    error: BridgeErrorInfo,
                }

                /// Result summary for single or bulk notification mutations.
                serde(rename_all = "camelCase")
                struct BridgeActionReport => FfiBulkActionReport ("FfiBulkActionReport") {
                    succeeded_ids: Vec<String>,
                    failed_ids: Vec<String>,
                    first_error: Option<BridgeErrorInfo>,
                }

                /// Deterministic sorted `(key, count)` facet entry.
                serde(rename_all = "camelCase")
                struct BridgeFacetEntry => FfiFacetEntry ("FfiFacetEntry") {
                    key: String,
                    count: u64,
                }

                /// Authoritative filter facet counts for UI filter panels and sidebar badges.
                serde(rename_all = "camelCase")
                struct BridgeFacetCounts => FfiFacetCounts ("FfiFacetCounts") {
                    user_types: Vec<BridgeFacetEntry>,
                    subject_types: Vec<BridgeFacetEntry>,
                    states: Vec<BridgeFacetEntry>,
                    issue_statuses: Vec<BridgeFacetEntry>,
                    reasons: Vec<BridgeFacetEntry>,
                    review_request_types: Vec<BridgeFacetEntry>,
                    accounts: Vec<BridgeFacetEntry>,
                    categories: Vec<BridgeFacetEntry>,
                    forges: Vec<BridgeFacetEntry>,
                    source_categories: Vec<BridgeFacetEntry>,
                    urgencies: Vec<BridgeFacetEntry>,
                }

                /// Complete, immutable snapshot of engine state at a monotonic revision.
                serde(rename_all = "camelCase")
                struct BridgeStateSnapshot => FfiStateSnapshot ("FfiStateSnapshot") {
                    revision: u64,
                    status: String,
                    is_online: bool,
                    is_paused: bool,
                    is_recovering: bool,
                    global_error: Option<BridgeErrorInfo>,
                    accounts: Vec<BridgeAccount>,
                    account_notifications: Vec<BridgeAccountNotifications>,
                    total_count: u64,
                    unread_count: u64,
                    badge_count: u64,
                    urgent_unread_count: u64,
                    failed_account_count: u64,
                    per_account_unread: Vec<BridgeFacetEntry>,
                    action_failures: Vec<BridgeActionFailure>,
                    config_status: BridgeConfigStatus,
                    last_sync_at_iso: Option<String>,
                }

                /// Notification query filter, grouping, sorting, and pagination parameters.
                serde(rename_all = "camelCase", default)
                struct BridgeQueryParams => FfiQueryParams ("FfiQueryParams") {
                    search_query: Option<String>,
                    account_ids: Vec<String>,
                    unread_only: Option<bool>,
                    /// Optional view-level reason codes (e.g., `["mention", "team_mention"]`).
                    reasons: Vec<String>,
                    /// Optional view-level provider IDs (e.g., `["github", "sentry"]`).
                    forges: Vec<String>,
                    /// Optional view-level source domain categories (e.g., `["observability", "feed"]`).
                    source_categories: Vec<String>,
                    /// Optional view-level urgency tiers (e.g., `["urgent", "high"]`).
                    urgencies: Vec<String>,
                    /// Optional exact case-insensitive repository/container filter (`owner/repo`).
                    repository: Option<String>,
                    /// Optional inbox category (`all`, `unread`, `reviews`, `mentions`, `alerts`, `tasks`, `feeds`).
                    category: Option<String>,
                    /// Optional grouping override (`REPOSITORY`, `DATE`, `ACCOUNT`, `SOURCE_CATEGORY`, `URGENCY`).
                    group_by: Option<String>,
                    sort_order: String,
                    apply_account_filter: bool,
                    deduplicate_by_url: bool,
                    limit: Option<u32>,
                    @uniffi(default = None)
                    offset: Option<u32>,
                }

                /// Outcome of polling an in-flight GitHub OAuth Device Flow session.
                serde(rename_all = "camelCase")
                struct BridgeDeviceFlowPollResult => FfiDeviceFlowPollResult ("FfiDeviceFlowPollResult") {
                    authorized: bool,
                    next_interval_secs: u64,
                    account: Option<BridgeAccount>,
                }

                /// Local GitHub CLI (`gh`) identity discovered for one-click sign-in.
                serde(rename_all = "camelCase")
                struct BridgeDiscoveredGhCliAccount => FfiGhCliAccount ("FfiGhCliAccount") {
                    kind: String,
                    login: Option<String>,
                    active: bool,
                    token_source: Option<String>,
                }

                /// Coalescing account sync progress update.
                serde(rename_all = "camelCase")
                struct BridgeSyncProgress => FfiSyncProgress ("FfiSyncProgress") {
                    in_progress: bool,
                    completed_accounts: u64,
                    total_accounts: u64,
                }

                /// Per-item input to batch "Mark as Done / Dismiss / Delete" classification.
                serde(rename_all = "camelCase")
                struct BridgeBatchDoneItem => FfiBatchDoneItem ("FfiBatchDoneItem") {
                    account_id: String,
                    eligibility: BridgeActionEligibility,
                }

                /// Summary of batch `mark_as_done` eligibility and destructiveness across a selection.
                serde(rename_all = "camelCase")
                struct BridgeBatchDoneSummary => FfiBatchDoneSummary ("FfiBatchDoneSummary") {
                    eligible_count: u64,
                    destructive_count: u64,
                    safe_count: u64,
                    distinct_destructive_accounts: u64,
                    dominant_semantics: String,
                    is_mixed_destructive: bool,
                    requires_confirmation: bool,
                }

                /// Locale-independent relative time classification for notification timestamps.
                serde(rename_all = "camelCase")
                struct BridgeRelativeTime => FfiRelativeTime ("FfiRelativeTime") {
                    bucket: String,
                    count: u64,
                    year: i32,
                    month: u32,
                    day: u32,
                }

                /// Calendar bucket classification for `GroupBy::Date` section headers.
                serde(rename_all = "camelCase")
                struct BridgeDateGroup => FfiDateGroup ("FfiDateGroup") {
                    bucket: String,
                    year: i32,
                    month: u32,
                    day: u32,
                }

                /// 8-bit sRGB color triple returned by WCAG contrast adjustment.
                serde(rename_all = "camelCase")
                struct BridgeRgb => FfiRgb ("FfiRgb") {
                    r: u8,
                    g: u8,
                    b: u8,
                }
            }
            enums {
                /// Reliable state-change event delivered to native observers.
                serde(tag = "type", rename_all = "camelCase")
                enum BridgeStateEvent => FfiStateEvent ("FfiStateEvent") {
                    serde(rename_all = "camelCase")
                    EngineStarted { revision: u64 },
                    serde(rename_all = "camelCase")
                    EngineStopped { revision: u64 },
                    serde(rename_all = "camelCase")
                    StatusChanged {
                        revision: u64,
                        status: String,
                        is_online: bool,
                        is_paused: bool,
                        global_error: Option<BridgeErrorInfo>,
                    },
                    serde(rename_all = "camelCase")
                    AccountsChanged {
                        revision: u64,
                        account_ids: Vec<String>,
                    },
                    serde(rename_all = "camelCase")
                    NotificationsUpdated {
                        revision: u64,
                        account_id: Option<String>,
                        total_count: u64,
                        unread_count: u64,
                    },
                    serde(rename_all = "camelCase")
                    NewNotificationsArrived {
                        revision: u64,
                        notifications: Vec<BridgeNotification>,
                    },
                    serde(rename_all = "camelCase")
                    NotificationsCleared {
                        revision: u64,
                        composite_keys: Vec<String>,
                    },
                    serde(rename_all = "camelCase")
                    ActionFailed {
                        revision: u64,
                        failure: BridgeActionFailure,
                    },
                    serde(rename_all = "camelCase")
                    ConfigChanged {
                        revision: u64,
                        status: BridgeConfigStatus,
                    },
                }
            }
        }
    };
}

macro_rules! define_bridge_dtos {
    (
        records {
            $(
                $(#[doc = $sdoc:literal])*
                serde($($sserde:tt)*)
                struct $name:ident => $ffi_alias:ident ($ffi_name:literal) {
                    $(
                        $(#[doc = $fdoc:literal])*
                        $(@serde($($fserde:tt)*))?
                        $(@uniffi($($funiffi:tt)*))?
                        $field:ident : $fty:ty
                    ),* $(,)?
                }
            )*
        }
        enums {
            $(
                $(#[doc = $edoc:literal])*
                serde($($eserde:tt)*)
                enum $ename:ident => $effi_alias:ident ($effi_name:literal) {
                    $(
                        serde($($vserde:tt)*)
                        $variant:ident {
                            $(
                                $vfield:ident : $vfty:ty
                            ),* $(,)?
                        }
                    ),* $(,)?
                }
            )*
        }
    ) => {
        $(
            $(#[doc = $sdoc])*
            #[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
            #[serde($($sserde)*)]
            pub struct $name {
                $(
                    $(#[doc = $fdoc])*
                    $(#[serde($($fserde)*)])?
                    pub $field: $fty,
                )*
            }
        )*
        $(
            $(#[doc = $edoc])*
            #[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
            #[serde($($eserde)*)]
            pub enum $ename {
                $(
                    #[serde($($vserde)*)]
                    $variant {
                        $(
                            $vfield: $vfty,
                        )*
                    },
                )*
            }
        )*
    };
}

for_each_bridge_dto!(define_bridge_dtos);

/// Public device-flow verification metadata returned by C-ABI JSON endpoints.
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

impl From<ActionEligibility> for BridgeActionEligibility {
    fn from(e: ActionEligibility) -> Self {
        Self {
            can_mark_read: e.can_mark_read,
            can_mark_done: e.can_mark_done,
            is_destructive_done: e.is_destructive_done,
            is_safe_for_auto_done: e.is_safe_for_auto_done,
            done_semantics: e.done_semantics.as_str().to_string(),
            can_resolve: e.can_resolve,
            can_unsubscribe: e.can_unsubscribe,
        }
    }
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

impl From<&ActionFailure> for BridgeActionFailure {
    fn from(f: &ActionFailure) -> Self {
        Self {
            account_id: f.account_id.clone(),
            notification_id: f.notification_id.clone(),
            action: f.action.as_str().to_string(),
            error: BridgeErrorInfo::from(&f.error),
        }
    }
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

impl From<&FilterFacetCounts> for BridgeFacetCounts {
    fn from(f: &FilterFacetCounts) -> Self {
        fn map_entries<K>(
            map: &HashMap<K, usize>,
            key_fn: impl Fn(&K) -> &str,
        ) -> Vec<BridgeFacetEntry> {
            let mut entries: Vec<BridgeFacetEntry> = map
                .iter()
                .map(|(k, &count)| BridgeFacetEntry {
                    key: key_fn(k).to_string(),
                    count: count as u64,
                })
                .collect();
            entries.sort_by(|a, b| a.key.cmp(&b.key));
            entries
        }
        Self {
            user_types: map_entries(&f.user_types, |k| k.as_str()),
            subject_types: map_entries(&f.subject_types, |k| k.as_str()),
            states: map_entries(&f.states, |k| k.as_str()),
            issue_statuses: map_entries(&f.issue_statuses, |k| k.as_str()),
            reasons: map_entries(&f.reasons, |k| k.as_str()),
            review_request_types: map_entries(&f.review_request_types, |k| k.as_str()),
            accounts: map_entries(&f.accounts, AccountId::as_str),
            categories: map_entries(&f.categories, |k| k.as_str()),
            forges: map_entries(&f.forges, ForgeKind::as_str),
            source_categories: map_entries(&f.source_categories, |k| k.as_str()),
            urgencies: map_entries(&f.urgencies, |k| k.as_str()),
        }
    }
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

impl From<SyncProgress> for BridgeSyncProgress {
    fn from(p: SyncProgress) -> Self {
        Self {
            in_progress: p.in_progress,
            completed_accounts: p.completed_accounts as u64,
            total_accounts: p.total_accounts as u64,
        }
    }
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

/// Build an account-capability lookup map from all currently enrolled accounts.
pub(crate) fn build_account_caps_map(engine: &Engine) -> HashMap<AccountId, ForgeCapabilities> {
    engine
        .accounts()
        .list()
        .into_iter()
        .map(|a| {
            let caps = engine
                .capabilities()
                .for_account(&a.id)
                .unwrap_or_else(|_| a.capabilities());
            (a.id, caps)
        })
        .collect()
}

/// Single-pass account projection resolving per-account capabilities and OAuth scopes once.
pub fn map_account(engine: &Engine, a: &Account) -> BridgeAccount {
    let caps = engine
        .capabilities()
        .for_account(&a.id)
        .unwrap_or_else(|_| a.capabilities());
    map_account_with_caps(engine, a, caps)
}

fn map_account_with_caps(engine: &Engine, a: &Account, caps: ForgeCapabilities) -> BridgeAccount {
    let policy = a.effective_delivery_policy();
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
        display_handle: a.display_handle(),
        avatar_url: a.user.avatar_url.as_ref().map(ToString::to_string),
        scopes: a.scopes.clone(),
        is_primary: a.position == 0,
        include_in_badge: policy.include_in_badge,
        notify_os: policy.notify_os,
        min_notify_urgency: policy.min_notify_urgency.map(|u| u.as_str().to_string()),
        capabilities: caps.into(),
        scope_status,
    }
}

/// Project a domain [`Notification`] using optional registered provider descriptors and explicit
/// account capabilities (falling back to the registered or built-in provider's default capabilities).
pub fn map_notification_with_caps<S: BuildHasher>(
    n: &Notification,
    providers: Option<&HashMap<ForgeKind, ProviderDescriptor, S>>,
    explicit_caps: Option<&ForgeCapabilities>,
) -> BridgeNotification {
    let actor = n.subject.user.as_ref().or(n.subject.author.as_ref());
    let category = providers
        .and_then(|map| map.get(&n.forge))
        .map_or_else(|| n.forge.category(), |d| d.category);
    let effective_caps = explicit_caps.cloned().unwrap_or_else(|| {
        providers.and_then(|map| map.get(&n.forge)).map_or_else(
            || n.forge.descriptor().default_capabilities(),
            ProviderDescriptor::default_capabilities,
        )
    });
    let eligibility =
        BridgeActionEligibility::from(ActionEligibility::for_notification(n, &effective_caps));
    let effective_urgency = n.effective_urgency_with_providers(providers);
    let state_tone = n
        .subject
        .state
        .map_or(SemanticTone::Neutral, |s| {
            semantic_tone_for_subject_state(s, n.subject.subject_type)
        })
        .as_str()
        .to_string();
    let urgency_tone = semantic_tone_for_urgency(effective_urgency)
        .as_str()
        .to_string();

    BridgeNotification {
        id: n.id.clone(),
        composite_key: n.composite_key(),
        account_id: n.account_id.as_str().to_string(),
        forge: n.forge.as_str().to_string(),
        source_category: category.as_str().to_string(),
        container_kind: n.repository.kind.as_str().to_string(),
        urgency: effective_urgency.as_str().to_string(),
        excerpt: n.subject.excerpt.clone(),
        unread: n.unread,
        updated_at_iso: n.updated_at.to_rfc3339(),
        updated_at_epoch_ms: n.updated_at.timestamp_millis(),
        reason: n.reason.as_str().to_string(),
        title: n.subject.title.clone(),
        subject_type: n.subject.subject_type.as_str().to_string(),
        identifier: n.subject.identifier(&n.forge),
        state: n.subject.state.map(|s| s.as_slug().to_string()),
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
                content: g.content.as_slug().to_string(),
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
        checks_status: n.subject.checks.map(|c| c.status.as_slug().to_string()),
        checks_passed: n.subject.checks.map_or(0, |c| c.passed),
        checks_failed: n.subject.checks.map_or(0, |c| c.failed),
        checks_total: n.subject.checks.map_or(0, |c| c.total),
        review_decision: n.subject.review_decision.map(|d| d.as_slug().to_string()),
        review_requested: n
            .subject
            .review_requested
            .iter()
            .map(|r| r.as_str().to_string())
            .collect(),
        reviewers: n
            .subject
            .reviewers
            .iter()
            .map(|r| BridgeReviewer {
                user: r.user.clone(),
                state: r.state.map(|s| s.as_slug().to_string()),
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
            .map(|s| s.kind.as_str().to_string()),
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
        eligibility,
        state_tone,
        urgency_tone,
    }
}

/// Project a domain [`Notification`] using optional registered provider descriptors so custom
/// adapters receive their declared `source_category`, `effective_urgency_with_providers`, and
/// default action eligibility.
pub fn map_notification<S: BuildHasher>(
    n: &Notification,
    providers: Option<&HashMap<ForgeKind, ProviderDescriptor, S>>,
) -> BridgeNotification {
    map_notification_with_caps(n, providers, None)
}

pub(crate) fn map_repository_group_with_caps<S: BuildHasher>(
    g: &RepositoryGroup,
    providers: Option<&HashMap<ForgeKind, ProviderDescriptor, S>>,
    account_caps: &HashMap<AccountId, ForgeCapabilities>,
) -> BridgeRepositoryGroup {
    BridgeRepositoryGroup {
        account_id: g.account_id.as_str().to_string(),
        repo_full_name: g.repository_full_name.clone(),
        repo_html_url: g.repository_html_url.clone(),
        notifications: g
            .notifications
            .iter()
            .map(|n| map_notification_with_caps(n, providers, account_caps.get(&n.account_id)))
            .collect(),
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

pub(crate) fn map_notification_group_with_caps<S: BuildHasher>(
    g: &NotificationGroup,
    providers: Option<&HashMap<ForgeKind, ProviderDescriptor, S>>,
    account_caps: &HashMap<AccountId, ForgeCapabilities>,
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
            .map(|n| map_notification_with_caps(n, providers, account_caps.get(&n.account_id)))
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

pub(crate) fn map_account_notifications_with_caps<S: BuildHasher>(
    b: &AccountNotifications,
    providers: Option<&HashMap<ForgeKind, ProviderDescriptor, S>>,
    caps: Option<&ForgeCapabilities>,
) -> BridgeAccountNotifications {
    BridgeAccountNotifications {
        account_id: b.account_id.as_str().to_string(),
        forge: b.forge.as_str().to_string(),
        hostname: redact_hostname_for_display(&b.hostname),
        account_login: b.account_login.clone(),
        notifications: b
            .notifications
            .iter()
            .map(|n| map_notification_with_caps(n, providers, caps))
            .collect(),
        error: b.error.as_ref().map(BridgeErrorInfo::from),
        sso_required: b.sso_required,
        transport_failure: b.transport_failure,
        synced_at_iso: b.synced_at.map(|d| d.to_rfc3339()),
    }
}

pub fn map_account_notifications<S: BuildHasher>(
    b: &AccountNotifications,
    providers: Option<&HashMap<ForgeKind, ProviderDescriptor, S>>,
) -> BridgeAccountNotifications {
    map_account_notifications_with_caps(b, providers, None)
}

/// Single-pass snapshot projection resolving each account's capabilities once and passing
/// registered provider descriptors + per-account capabilities into every notification mapping.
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

    let mut account_caps: HashMap<&AccountId, ForgeCapabilities> =
        HashMap::with_capacity(s.accounts.len());
    let mut accounts = Vec::with_capacity(s.accounts.len());
    for a in &s.accounts {
        let caps = engine
            .capabilities()
            .for_account(&a.id)
            .unwrap_or_else(|_| a.capabilities());
        account_caps.insert(&a.id, caps.clone());
        accounts.push(map_account_with_caps(engine, a, caps));
    }

    let account_notifications = if let Some(p) = providers {
        s.account_notifications
            .iter()
            .map(|b| {
                map_account_notifications_with_caps(b, Some(p), account_caps.get(&b.account_id))
            })
            .collect()
    } else {
        let owned = build_provider_map(engine);
        s.account_notifications
            .iter()
            .map(|b| {
                map_account_notifications_with_caps(
                    b,
                    Some(&owned),
                    account_caps.get(&b.account_id),
                )
            })
            .collect()
    };

    BridgeStateSnapshot {
        revision: s.revision,
        status: s.status.as_str().to_string(),
        is_online: s.is_online,
        is_paused: s.is_paused,
        is_recovering: s.is_recovering,
        global_error: s.global_error.as_ref().map(BridgeErrorInfo::from),
        accounts,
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

/// Convert a core [`StateEvent`] into [`BridgeStateEvent`], optionally using an [`Engine`] to
/// resolve exact per-account capabilities for arriving notifications.
pub(crate) fn map_state_event_with_engine<S: BuildHasher>(
    engine: Option<&Engine>,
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
            status: status.as_str().to_string(),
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
        } => {
            let caps_map = engine.map(build_account_caps_map);
            BridgeStateEvent::NewNotificationsArrived {
                revision,
                notifications: notifications
                    .iter()
                    .map(|n| {
                        let caps = caps_map.as_ref().and_then(|m| m.get(&n.account_id));
                        map_notification_with_caps(n, providers, caps)
                    })
                    .collect(),
            }
        }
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

/// Convert a core [`StateEvent`] into [`BridgeStateEvent`], honoring custom provider descriptors
/// for arriving notifications and preserving `global_error` on `StatusChanged`.
pub fn map_state_event<S: BuildHasher>(
    e: StateEvent,
    providers: Option<&HashMap<ForgeKind, ProviderDescriptor, S>>,
) -> Option<BridgeStateEvent> {
    map_state_event_with_engine(None, e, providers)
}
