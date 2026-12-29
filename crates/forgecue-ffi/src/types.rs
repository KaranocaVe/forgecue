//! Thin UniFFI DTO records delegating all domain projection to `forgecue-bridge`.

use std::sync::Arc;

use forgecue_bridge::{
    BridgeAccount, BridgeAccountNotifications, BridgeAccountWebUrls, BridgeActionFailure,
    BridgeActionReport, BridgeCapabilities, BridgeCoalescedBatch, BridgeConfigStatus,
    BridgeContainerSummary, BridgeDeliveryPlan, BridgeDeviceFlowPollResult,
    BridgeDeviceFlowSession, BridgeDiscoveredGhCliAccount, BridgeEngineConfig, BridgeFacetCounts,
    BridgeFacetEntry, BridgeIssueField, BridgeLabel, BridgeLanguageDescriptor, BridgeNotification,
    BridgeNotificationGroup, BridgeOAuthScopeStatus, BridgeProviderDescriptor, BridgeQueryParams,
    BridgeReactionGroup, BridgeRepositoryGroup, BridgeReviewer, BridgeShortcut,
    BridgeStateSnapshot, BridgeSyncProgress, NotificationKey,
};

use crate::error::FfiErrorInfo;

/// Metadata describing a supported UI localization language.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FfiLanguageDescriptor {
    pub code: String,
    pub native_name: String,
    pub english_name: String,
    pub posix_locale: String,
    pub windows_tag: String,
    pub is_rtl: bool,
}

impl From<BridgeLanguageDescriptor> for FfiLanguageDescriptor {
    fn from(d: BridgeLanguageDescriptor) -> Self {
        Self {
            code: d.code,
            native_name: d.native_name,
            english_name: d.english_name,
            posix_locale: d.posix_locale,
            windows_tag: d.windows_tag,
            is_rtl: d.is_rtl,
        }
    }
}

/// Validated, normalized global keyboard shortcut metadata.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FfiShortcut {
    pub canonical: String,
    pub has_command_or_control: bool,
    pub has_control: bool,
    pub has_shift: bool,
    pub has_alt: bool,
    pub key: String,
}

impl From<BridgeShortcut> for FfiShortcut {
    fn from(s: BridgeShortcut) -> Self {
        Self {
            canonical: s.canonical,
            has_command_or_control: s.has_command_or_control,
            has_control: s.has_control,
            has_shift: s.has_shift,
            has_alt: s.has_alt,
            key: s.key,
        }
    }
}

/// Minimal notification identity passed into [`crate::ffi_plan_notification_delivery`].
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FfiNotificationKey {
    pub account_id: String,
    pub notification_id: String,
}

impl From<FfiNotificationKey> for NotificationKey {
    fn from(k: FfiNotificationKey) -> Self {
        Self {
            account_id: k.account_id,
            notification_id: k.notification_id,
        }
    }
}

/// Coalesced summary batch metadata returned inside [`FfiDeliveryPlan`].
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FfiCoalescedBatch {
    pub notification_id: String,
    pub count: u64,
    pub composite_keys: Vec<String>,
}

impl From<BridgeCoalescedBatch> for FfiCoalescedBatch {
    fn from(b: BridgeCoalescedBatch) -> Self {
        Self {
            notification_id: b.notification_id,
            count: b.count,
            composite_keys: b.composite_keys,
        }
    }
}

/// Deterministic desktop alert delivery & withdrawal plan produced via `BurstNotificationPlanner`.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FfiDeliveryPlan {
    pub individual_keys: Vec<String>,
    pub summary: Option<FfiCoalescedBatch>,
    pub withdraw_ids: Vec<String>,
    pub next_active_batch_keys: Vec<String>,
}

impl From<BridgeDeliveryPlan> for FfiDeliveryPlan {
    fn from(p: BridgeDeliveryPlan) -> Self {
        Self {
            individual_keys: p.individual_keys,
            summary: p.summary.map(FfiCoalescedBatch::from),
            withdraw_ids: p.withdraw_ids,
            next_active_batch_keys: p.next_active_batch_keys,
        }
    }
}

/// Startup configuration passed from native frontends into [`crate::FfiEngine::new`].
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FfiEngineConfig {
    pub storage_dir: Option<String>,
    pub config_path: Option<String>,
    pub in_memory_storage: bool,
    pub in_memory_credentials: bool,
    pub enable_background_scheduler: bool,
    #[uniffi(default = None)]
    pub github_api_base_override: Option<String>,
}

impl From<FfiEngineConfig> for BridgeEngineConfig {
    fn from(c: FfiEngineConfig) -> Self {
        Self {
            storage_dir: c.storage_dir,
            config_path: c.config_path,
            in_memory_storage: c.in_memory_storage,
            in_memory_credentials: c.in_memory_credentials,
            enable_background_scheduler: c.enable_background_scheduler,
            github_api_base_override: c.github_api_base_override,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FfiConfigStatus {
    pub path: String,
    pub valid: bool,
    pub read_only: bool,
    pub newer_schema: bool,
    pub error: Option<String>,
}

impl From<BridgeConfigStatus> for FfiConfigStatus {
    fn from(s: BridgeConfigStatus) -> Self {
        Self {
            path: s.path,
            valid: s.valid,
            read_only: s.read_only,
            newer_schema: s.newer_schema,
            error: s.error,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FfiProviderDescriptor {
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

impl From<BridgeProviderDescriptor> for FfiProviderDescriptor {
    fn from(d: BridgeProviderDescriptor) -> Self {
        Self {
            id: d.id,
            display_name: d.display_name,
            category: d.category,
            category_display_name: d.category_display_name,
            read_state_ownership: d.read_state_ownership,
            credential_requirement: d.credential_requirement,
            default_hostname: d.default_hostname,
            hostname_placeholder: d.hostname_placeholder,
            hostname_editable: d.hostname_editable,
            supports_device_flow: d.supports_device_flow,
            supports_cli_auth: d.supports_cli_auth,
            supports_mark_as_done: d.supports_mark_as_done,
            done_semantics: d.done_semantics,
            is_destructive_done: d.is_destructive_done,
            is_safe_for_auto_done: d.is_safe_for_auto_done,
            supports_remote_resolve: d.supports_remote_resolve,
            supports_unsubscribe: d.supports_unsubscribe,
            identifier_prefix: d.identifier_prefix,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FfiCapabilities {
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

impl From<BridgeCapabilities> for FfiCapabilities {
    fn from(c: BridgeCapabilities) -> Self {
        Self {
            read_state_ownership: c.read_state_ownership,
            mark_as_done: c.mark_as_done,
            done_semantics: c.done_semantics,
            is_destructive_done: c.is_destructive_done,
            is_safe_for_auto_done: c.is_safe_for_auto_done,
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

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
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

impl From<BridgeOAuthScopeStatus> for FfiScopeStatus {
    fn from(s: BridgeOAuthScopeStatus) -> Self {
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

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FfiAccountWebUrls {
    pub profile: Option<String>,
    pub settings: Option<String>,
    pub issues: Option<String>,
    pub pull_requests: Option<String>,
    pub notifications: Option<String>,
    pub pat_settings: Option<String>,
}

impl From<BridgeAccountWebUrls> for FfiAccountWebUrls {
    fn from(u: BridgeAccountWebUrls) -> Self {
        Self {
            profile: u.profile,
            settings: u.settings,
            issues: u.issues,
            pull_requests: u.pull_requests,
            notifications: u.notifications,
            pat_settings: u.pat_settings,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FfiAccount {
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
    pub capabilities: FfiCapabilities,
    pub scope_status: FfiScopeStatus,
}

impl From<BridgeAccount> for FfiAccount {
    fn from(a: BridgeAccount) -> Self {
        Self {
            id: a.id,
            forge: a.forge,
            method: a.method,
            method_compact: a.method_compact,
            method_slug: a.method_slug,
            platform: a.platform,
            hostname: a.hostname,
            version: a.version,
            user_id: a.user_id,
            login: a.login,
            display_name: a.display_name,
            avatar_url: a.avatar_url,
            scopes: a.scopes,
            is_primary: a.is_primary,
            include_in_badge: a.include_in_badge,
            notify_os: a.notify_os,
            min_notify_urgency: a.min_notify_urgency,
            capabilities: a.capabilities.into(),
            scope_status: a.scope_status.into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FfiLabel {
    pub name: String,
    pub color_hex: String,
}

impl From<BridgeLabel> for FfiLabel {
    fn from(l: BridgeLabel) -> Self {
        Self {
            name: l.name,
            color_hex: l.color_hex,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FfiReaction {
    pub content: String,
    pub emoji: String,
    pub count: u32,
}

impl From<BridgeReactionGroup> for FfiReaction {
    fn from(r: BridgeReactionGroup) -> Self {
        Self {
            content: r.content,
            emoji: r.emoji,
            count: r.count,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FfiReviewer {
    pub user: String,
    pub state: Option<String>,
    pub resolved_threads: u32,
    pub total_threads: u32,
}

impl From<BridgeReviewer> for FfiReviewer {
    fn from(r: BridgeReviewer) -> Self {
        Self {
            user: r.user,
            state: r.state,
            resolved_threads: r.resolved_threads,
            total_threads: r.total_threads,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FfiIssueField {
    pub name: String,
    pub value: String,
    pub fill_color: Option<String>,
}

impl From<BridgeIssueField> for FfiIssueField {
    fn from(f: BridgeIssueField) -> Self {
        Self {
            name: f.name,
            value: f.value,
            fill_color: f.fill_color,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FfiNotification {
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
    /// Unix timestamp in milliseconds for zero-parse native date rendering.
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

impl From<BridgeNotification> for FfiNotification {
    fn from(n: BridgeNotification) -> Self {
        Self {
            id: n.id,
            composite_key: n.composite_key,
            account_id: n.account_id,
            forge: n.forge,
            source_category: n.source_category,
            container_kind: n.container_kind,
            urgency: n.urgency,
            excerpt: n.excerpt,
            unread: n.unread,
            updated_at_iso: n.updated_at_iso,
            updated_at_epoch_ms: n.updated_at_epoch_ms,
            reason: n.reason,
            title: n.title,
            subject_type: n.subject_type,
            identifier: n.identifier,
            state: n.state,
            html_url: n.html_url,
            repo_name: n.repo_name,
            repo_full_name: n.repo_full_name,
            repo_html_url: n.repo_html_url,
            repo_owner_login: n.repo_owner_login,
            repo_owner_avatar_url: n.repo_owner_avatar_url,
            display_container_name: n.display_container_name,
            actor_login: n.actor_login,
            actor_name: n.actor_name,
            actor_avatar_url: n.actor_avatar_url,
            actor_is_bot: n.actor_is_bot,
            display_actor_label: n.display_actor_label,
            comment_count: n.comment_count,
            reactions_count: n.reactions_count,
            reactions: n.reactions.into_iter().map(FfiReaction::from).collect(),
            labels: n.labels.into_iter().map(FfiLabel::from).collect(),
            label_count: n.label_count,
            milestone_title: n.milestone_title,
            milestone_open: n.milestone_open,
            checks_status: n.checks_status,
            checks_passed: n.checks_passed,
            checks_failed: n.checks_failed,
            checks_total: n.checks_total,
            review_decision: n.review_decision,
            review_requested: n.review_requested,
            reviewers: n.reviewers.into_iter().map(FfiReviewer::from).collect(),
            issue_type_name: n.issue_type_name,
            issue_status_name: n.issue_status_name,
            issue_status_kind: n.issue_status_kind,
            issue_fields: n
                .issue_fields
                .into_iter()
                .map(FfiIssueField::from)
                .collect(),
            parent_issue_number: n.parent_issue_number,
            parent_issue_url: n.parent_issue_url,
            sub_issues_completed: n.sub_issues_completed,
            sub_issues_total: n.sub_issues_total,
            linked_issues_count: n.linked_issues_count,
            is_stacked: n.is_stacked,
            stack_position: n.stack_position,
            stack_depth: n.stack_depth,
            order: n.order,
            enriched: n.enriched,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FfiRepositoryGroup {
    pub account_id: String,
    pub repo_full_name: String,
    pub repo_html_url: String,
    pub notifications: Vec<FfiNotification>,
}

impl From<BridgeRepositoryGroup> for FfiRepositoryGroup {
    fn from(g: BridgeRepositoryGroup) -> Self {
        Self {
            account_id: g.account_id,
            repo_full_name: g.repo_full_name,
            repo_html_url: g.repo_html_url,
            notifications: g
                .notifications
                .into_iter()
                .map(FfiNotification::from)
                .collect(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FfiNotificationGroup {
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
    pub notifications: Vec<FfiNotification>,
}

impl From<BridgeNotificationGroup> for FfiNotificationGroup {
    fn from(g: BridgeNotificationGroup) -> Self {
        Self {
            key: g.key,
            group_by: g.group_by,
            title: g.title,
            subtitle: g.subtitle,
            account_id: g.account_id,
            forge: g.forge,
            source_category: g.source_category,
            container_kind: g.container_kind,
            html_url: g.html_url,
            unread_count: g.unread_count,
            latest_updated_at_epoch_ms: g.latest_updated_at_epoch_ms,
            notifications: g
                .notifications
                .into_iter()
                .map(FfiNotification::from)
                .collect(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FfiContainerSummary {
    pub account_id: String,
    pub forge: String,
    pub container_kind: String,
    pub full_name: String,
    pub display_name: String,
    pub html_url: String,
    pub total_count: u64,
    pub unread_count: u64,
}

impl From<BridgeContainerSummary> for FfiContainerSummary {
    fn from(c: BridgeContainerSummary) -> Self {
        Self {
            account_id: c.account_id,
            forge: c.forge,
            container_kind: c.container_kind,
            full_name: c.full_name,
            display_name: c.display_name,
            html_url: c.html_url,
            total_count: c.total_count,
            unread_count: c.unread_count,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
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

impl From<BridgeAccountNotifications> for FfiAccountNotifications {
    fn from(b: BridgeAccountNotifications) -> Self {
        Self {
            account_id: b.account_id,
            forge: b.forge,
            hostname: b.hostname,
            account_login: b.account_login,
            notifications: b
                .notifications
                .into_iter()
                .map(FfiNotification::from)
                .collect(),
            error: b.error.map(FfiErrorInfo::from),
            sso_required: b.sso_required,
            transport_failure: b.transport_failure,
            synced_at_iso: b.synced_at_iso,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FfiActionFailure {
    pub account_id: String,
    pub notification_id: String,
    pub action: String,
    pub error: FfiErrorInfo,
}

impl From<BridgeActionFailure> for FfiActionFailure {
    fn from(f: BridgeActionFailure) -> Self {
        Self {
            account_id: f.account_id,
            notification_id: f.notification_id,
            action: f.action,
            error: f.error.into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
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
    pub badge_count: u64,
    pub urgent_unread_count: u64,
    pub failed_account_count: u64,
    pub per_account_unread: Vec<FfiFacetEntry>,
    pub action_failures: Vec<FfiActionFailure>,
    pub config_status: FfiConfigStatus,
    pub last_sync_at_iso: Option<String>,
}

impl From<BridgeStateSnapshot> for FfiStateSnapshot {
    fn from(s: BridgeStateSnapshot) -> Self {
        Self {
            revision: s.revision,
            status: s.status,
            is_online: s.is_online,
            is_paused: s.is_paused,
            is_recovering: s.is_recovering,
            global_error: s.global_error.map(FfiErrorInfo::from),
            accounts: s.accounts.into_iter().map(FfiAccount::from).collect(),
            account_notifications: s
                .account_notifications
                .into_iter()
                .map(FfiAccountNotifications::from)
                .collect(),
            total_count: s.total_count,
            unread_count: s.unread_count,
            badge_count: s.badge_count,
            urgent_unread_count: s.urgent_unread_count,
            failed_account_count: s.failed_account_count,
            per_account_unread: s
                .per_account_unread
                .into_iter()
                .map(FfiFacetEntry::from)
                .collect(),
            action_failures: s
                .action_failures
                .into_iter()
                .map(FfiActionFailure::from)
                .collect(),
            config_status: s.config_status.into(),
            last_sync_at_iso: s.last_sync_at_iso,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FfiBulkActionReport {
    pub succeeded_ids: Vec<String>,
    pub failed_ids: Vec<String>,
    pub first_error: Option<FfiErrorInfo>,
}

impl From<BridgeActionReport> for FfiBulkActionReport {
    fn from(r: BridgeActionReport) -> Self {
        Self {
            succeeded_ids: r.succeeded_ids,
            failed_ids: r.failed_ids,
            first_error: r.first_error.map(FfiErrorInfo::from),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FfiQueryParams {
    pub search_query: Option<String>,
    pub account_ids: Vec<String>,
    pub unread_only: Option<bool>,
    /// Optional view-level reason codes (e.g., `["mention", "team_mention"]`).
    pub reasons: Vec<String>,
    /// Optional view-level provider IDs (e.g., `["github", "sentry"]`).
    pub forges: Vec<String>,
    /// Optional view-level source domain categories (e.g., `["observability", "feed"]`).
    pub source_categories: Vec<String>,
    /// Optional view-level urgency tiers (e.g., `["urgent", "high"]`).
    pub urgencies: Vec<String>,
    /// Optional exact case-insensitive repository/container filter (`owner/repo`).
    pub repository: Option<String>,
    /// Optional inbox category (`all`, `unread`, `reviews`, `mentions`, `alerts`, `tasks`, `feeds`).
    pub category: Option<String>,
    /// Optional grouping override (`REPOSITORY`, `DATE`, `ACCOUNT`, `SOURCE_CATEGORY`, `URGENCY`).
    pub group_by: Option<String>,
    pub sort_order: String,
    pub apply_account_filter: bool,
    pub deduplicate_by_url: bool,
    pub limit: Option<u32>,
    #[uniffi(default = None)]
    pub offset: Option<u32>,
}

impl From<FfiQueryParams> for BridgeQueryParams {
    fn from(p: FfiQueryParams) -> Self {
        Self {
            search_query: p.search_query,
            account_ids: p.account_ids,
            unread_only: p.unread_only,
            reasons: p.reasons,
            forges: p.forges,
            source_categories: p.source_categories,
            urgencies: p.urgencies,
            repository: p.repository,
            category: p.category,
            group_by: p.group_by,
            sort_order: p.sort_order,
            apply_account_filter: p.apply_account_filter,
            deduplicate_by_url: p.deduplicate_by_url,
            limit: p.limit,
            offset: p.offset,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FfiFacetEntry {
    pub key: String,
    pub count: u64,
}

impl From<BridgeFacetEntry> for FfiFacetEntry {
    fn from(e: BridgeFacetEntry) -> Self {
        Self {
            key: e.key,
            count: e.count,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FfiFacetCounts {
    pub user_types: Vec<FfiFacetEntry>,
    pub subject_types: Vec<FfiFacetEntry>,
    pub states: Vec<FfiFacetEntry>,
    pub issue_statuses: Vec<FfiFacetEntry>,
    pub reasons: Vec<FfiFacetEntry>,
    pub review_request_types: Vec<FfiFacetEntry>,
    pub accounts: Vec<FfiFacetEntry>,
    pub categories: Vec<FfiFacetEntry>,
    pub forges: Vec<FfiFacetEntry>,
    pub source_categories: Vec<FfiFacetEntry>,
    pub urgencies: Vec<FfiFacetEntry>,
}

impl From<BridgeFacetCounts> for FfiFacetCounts {
    fn from(f: BridgeFacetCounts) -> Self {
        let map = |v: Vec<BridgeFacetEntry>| v.into_iter().map(FfiFacetEntry::from).collect();
        Self {
            user_types: map(f.user_types),
            subject_types: map(f.subject_types),
            states: map(f.states),
            issue_statuses: map(f.issue_statuses),
            reasons: map(f.reasons),
            review_request_types: map(f.review_request_types),
            accounts: map(f.accounts),
            categories: map(f.categories),
            forges: map(f.forges),
            source_categories: map(f.source_categories),
            urgencies: map(f.urgencies),
        }
    }
}

/// Opaque UniFFI handle wrapping [`BridgeDeviceFlowSession`].
///
/// The confidential `device_code` stays strictly inside Rust memory and is never exposed
/// across FFI or formatted in `Debug`.
#[derive(Debug, uniffi::Object)]
pub struct FfiDeviceFlowSession {
    pub(crate) inner: BridgeDeviceFlowSession,
}

impl FfiDeviceFlowSession {
    pub(crate) fn from_bridge(session: BridgeDeviceFlowSession) -> Arc<Self> {
        Arc::new(Self { inner: session })
    }
}

#[uniffi::export]
impl FfiDeviceFlowSession {
    pub fn hostname(&self) -> String {
        self.inner.hostname()
    }

    pub fn client_id(&self) -> String {
        self.inner.client_id()
    }

    pub fn user_code(&self) -> String {
        self.inner.user_code()
    }

    pub fn verification_uri(&self) -> String {
        self.inner.verification_uri()
    }

    pub fn interval_secs(&self) -> u64 {
        self.inner.interval_secs()
    }

    pub fn expires_at_iso(&self) -> String {
        self.inner.expires_at_iso()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FfiDeviceFlowPollResult {
    pub authorized: bool,
    pub next_interval_secs: u64,
    pub account: Option<FfiAccount>,
}

impl From<BridgeDeviceFlowPollResult> for FfiDeviceFlowPollResult {
    fn from(r: BridgeDeviceFlowPollResult) -> Self {
        Self {
            authorized: r.authorized,
            next_interval_secs: r.next_interval_secs,
            account: r.account.map(FfiAccount::from),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FfiGhCliAccount {
    pub kind: String,
    pub login: Option<String>,
    pub active: bool,
    pub token_source: Option<String>,
}

impl From<BridgeDiscoveredGhCliAccount> for FfiGhCliAccount {
    fn from(a: BridgeDiscoveredGhCliAccount) -> Self {
        Self {
            kind: a.kind,
            login: a.login,
            active: a.active,
            token_source: a.token_source,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FfiSyncProgress {
    pub in_progress: bool,
    pub completed_accounts: u64,
    pub total_accounts: u64,
}

impl From<BridgeSyncProgress> for FfiSyncProgress {
    fn from(p: BridgeSyncProgress) -> Self {
        Self {
            in_progress: p.in_progress,
            completed_accounts: p.completed_accounts,
            total_accounts: p.total_accounts,
        }
    }
}
