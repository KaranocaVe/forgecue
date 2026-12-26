//! Thin UniFFI DTO records and pure conversions from `forgecue` public SDK domain models.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use forgecue::{
    Account, AccountNotifications, ActionFailure, ActionReport, CheckStatus, ConfigStatus,
    ContainerSummary, DeviceFlowSession, EngineStateSnapshot, FilterFacetCounts, ForgeCapabilities,
    InboxStatus, IssueStatusKind, LanguageDescriptor, Notification, NotificationActionKind,
    NotificationGroup, OAuthScopeStatus, ProviderDescriptor, ReactionContent, RepositoryGroup,
    ReviewDecision, ReviewRequestType, ReviewState, SubjectState, SyncProgress, UserType,
    redact_hostname_for_display,
};

use crate::error::FfiErrorInfo;

/// Metadata describing a supported UI localization language.
#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiLanguageDescriptor {
    pub code: String,
    pub native_name: String,
    pub english_name: String,
    pub posix_locale: String,
    pub windows_tag: String,
    pub is_rtl: bool,
}

impl From<LanguageDescriptor> for FfiLanguageDescriptor {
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

/// Startup configuration passed from native frontends into [`crate::FfiEngine::new`].
#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiEngineConfig {
    pub storage_dir: Option<String>,
    pub config_path: Option<String>,
    pub in_memory_storage: bool,
    pub in_memory_credentials: bool,
    pub enable_background_scheduler: bool,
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
    pub supports_remote_resolve: bool,
    pub supports_unsubscribe: bool,
    pub identifier_prefix: Option<String>,
}

impl From<&ProviderDescriptor> for FfiProviderDescriptor {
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
            supports_remote_resolve: d.supports_remote_resolve,
            supports_unsubscribe: d.supports_unsubscribe,
            identifier_prefix: d.identifier_prefix.clone(),
        }
    }
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiCapabilities {
    pub read_state_ownership: String,
    pub mark_as_done: bool,
    pub done_semantics: String,
    pub remote_resolve: bool,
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
            read_state_ownership: c.read_state_ownership.as_str().to_string(),
            mark_as_done: c.mark_as_done,
            done_semantics: c.done_semantics.as_str().to_string(),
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
    pub profile: Option<String>,
    pub settings: Option<String>,
    pub issues: Option<String>,
    pub pull_requests: Option<String>,
    pub notifications: Option<String>,
    pub pat_settings: Option<String>,
}

#[derive(Debug, Clone, uniffi::Record)]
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

impl From<&Account> for FfiAccount {
    fn from(a: &Account) -> Self {
        let policy = a.effective_delivery_policy();
        Self {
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
            _ => "unknown".to_string(),
        });
        let review_decision = n.subject.review_decision.map(|d| match d {
            ReviewDecision::Approved => "approved".to_string(),
            ReviewDecision::ChangesRequested => "changes_requested".to_string(),
            ReviewDecision::ReviewRequired => "review_required".to_string(),
            _ => "unknown".to_string(),
        });

        Self {
            id: n.id.clone(),
            composite_key: n.composite_key(),
            account_id: n.account_id.as_str().to_string(),
            forge: n.forge.as_str().to_string(),
            source_category: n.forge.category().as_str().to_string(),
            container_kind: n.repository.kind.as_str().to_string(),
            urgency: n.effective_urgency().as_str().to_string(),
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
                    _ => "unknown".to_string(),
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
            linked_issues_count: u32::try_from(n.subject.linked_issues.len()).unwrap_or(u32::MAX),
            is_stacked: n.subject.is_stacked,
            stack_position: n.subject.stack_position,
            stack_depth: n.subject.stack_depth,
            order: n.order,
            enriched: n.subject.enriched,
        }
    }
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiRepositoryGroup {
    pub account_id: String,
    pub repo_full_name: String,
    pub repo_html_url: String,
    pub notifications: Vec<FfiNotification>,
}

impl From<&RepositoryGroup> for FfiRepositoryGroup {
    fn from(g: &RepositoryGroup) -> Self {
        Self {
            account_id: g.account_id.as_str().to_string(),
            repo_full_name: g.repository_full_name.clone(),
            repo_html_url: g.repository_html_url.clone(),
            notifications: g.notifications.iter().map(FfiNotification::from).collect(),
        }
    }
}

#[derive(Debug, Clone, uniffi::Record)]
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

impl From<&NotificationGroup> for FfiNotificationGroup {
    fn from(g: &NotificationGroup) -> Self {
        Self {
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
            notifications: g.notifications.iter().map(FfiNotification::from).collect(),
        }
    }
}

#[derive(Debug, Clone, uniffi::Record)]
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

impl From<&ContainerSummary> for FfiContainerSummary {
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
            hostname: redact_hostname_for_display(&b.hostname),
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
            NotificationActionKind::Resolve => "resolve",
            NotificationActionKind::Unsubscribe => "unsubscribe",
            _ => "unknown",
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
    pub badge_count: u64,
    pub urgent_unread_count: u64,
    pub failed_account_count: u64,
    pub per_account_unread: Vec<FfiFacetEntry>,
    pub action_failures: Vec<FfiActionFailure>,
    pub config_status: FfiConfigStatus,
    pub last_sync_at_iso: Option<String>,
}

impl From<&EngineStateSnapshot> for FfiStateSnapshot {
    fn from(s: &EngineStateSnapshot) -> Self {
        let mut per_account_unread: Vec<FfiFacetEntry> = s
            .per_account_unread
            .iter()
            .map(|(aid, &count)| FfiFacetEntry {
                key: aid.as_str().to_string(),
                count: count as u64,
            })
            .collect();
        per_account_unread.sort_by(|a, b| a.key.cmp(&b.key));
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
            badge_count: s.badge_count as u64,
            urgent_unread_count: s.urgent_unread_count as u64,
            failed_account_count: s.failed_account_count as u64,
            per_account_unread,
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
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiFacetEntry {
    pub key: String,
    pub count: u64,
}

#[derive(Debug, Clone, uniffi::Record)]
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

impl From<&FilterFacetCounts> for FfiFacetCounts {
    fn from(f: &FilterFacetCounts) -> Self {
        fn map_entries<K: serde::Serialize>(
            map: &std::collections::HashMap<K, usize>,
        ) -> Vec<FfiFacetEntry> {
            let mut entries: Vec<FfiFacetEntry> = map
                .iter()
                .filter_map(|(k, &count)| {
                    serde_json::to_value(k)
                        .ok()
                        .and_then(|v| v.as_str().map(ToString::to_string))
                        .map(|key| FfiFacetEntry {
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

/// Opaque UniFFI handle wrapping a GitHub OAuth Device Flow session.
///
/// The confidential `device_code` stays strictly inside Rust memory and is never exposed
/// across FFI or formatted in `Debug`.
#[derive(uniffi::Object)]
pub struct FfiDeviceFlowSession {
    hostname: String,
    client_id: String,
    user_code: String,
    verification_uri: String,
    expires_at_iso: String,
    interval_secs: AtomicU64,
    pub(crate) inner: tokio::sync::Mutex<DeviceFlowSession>,
}

impl std::fmt::Debug for FfiDeviceFlowSession {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FfiDeviceFlowSession")
            .field("hostname", &self.hostname)
            .field("client_id", &self.client_id)
            .field("user_code", &self.user_code)
            .field("verification_uri", &self.verification_uri)
            .field("interval_secs", &self.interval_secs.load(Ordering::SeqCst))
            .field("expires_at_iso", &self.expires_at_iso)
            .finish_non_exhaustive()
    }
}

impl FfiDeviceFlowSession {
    pub(crate) fn from_core(session: DeviceFlowSession) -> Arc<Self> {
        let hostname = session.hostname.clone();
        let client_id = session.client_id.clone();
        let user_code = session.user_code.clone();
        let verification_uri = session.verification_uri.to_string();
        let expires_at_iso = session.expires_at.to_rfc3339();
        let interval_secs = AtomicU64::new(session.interval_secs);
        Arc::new(Self {
            hostname,
            client_id,
            user_code,
            verification_uri,
            expires_at_iso,
            interval_secs,
            inner: tokio::sync::Mutex::new(session),
        })
    }

    pub(crate) fn update_interval_secs(&self, secs: u64) {
        self.interval_secs.store(secs, Ordering::SeqCst);
    }
}

#[uniffi::export]
impl FfiDeviceFlowSession {
    pub fn hostname(&self) -> String {
        self.hostname.clone()
    }

    pub fn client_id(&self) -> String {
        self.client_id.clone()
    }

    pub fn user_code(&self) -> String {
        self.user_code.clone()
    }

    pub fn verification_uri(&self) -> String {
        self.verification_uri.clone()
    }

    pub fn interval_secs(&self) -> u64 {
        self.interval_secs.load(Ordering::SeqCst)
    }

    pub fn expires_at_iso(&self) -> String {
        self.expires_at_iso.clone()
    }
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

pub(crate) fn inbox_status_slug(s: InboxStatus) -> String {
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
