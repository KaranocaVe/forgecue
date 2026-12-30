//! Localized UI display labels for `forgecue` domain enums and metadata descriptors.

use forgecue::{
    AuthMethod, CheckStatus, DoneSemantics, ErrorKind, ForgeKind, GroupBy, InboxCategory,
    NotificationReason, OpenPreference, PlatformKind, ReadStateOwnership, ReviewDecision,
    ReviewState, SortOrder, SourceCategory, SubjectState, SubjectType, Theme, Urgency,
};

use super::{tr, trc};

/// Localized label for a Smart View (`InboxCategory`).
pub(crate) fn smart_view_label(cat: InboxCategory) -> &'static str {
    match cat {
        InboxCategory::Unread => tr("Unread"),
        InboxCategory::Reviews => trc("smart-view", "Reviews"),
        InboxCategory::Mentions => tr("Mentions"),
        InboxCategory::Alerts => tr("Alerts"),
        InboxCategory::Tasks => tr("Tasks"),
        InboxCategory::Feeds => trc("smart-view", "Feeds"),
        // `InboxCategory::All` and any future category default to "All".
        _ => tr("All"),
    }
}

/// Localized label for a provider `SourceCategory`.
pub(crate) fn source_category_label(cat: SourceCategory) -> &'static str {
    match cat {
        SourceCategory::GitForge => tr("Git Forges"),
        SourceCategory::CodeReview => tr("Code Review"),
        SourceCategory::IssueTracker => tr("Issue Trackers"),
        SourceCategory::Community => tr("Developer Communities"),
        SourceCategory::Observability => tr("Observability & Alerts"),
        SourceCategory::PushRelay => tr("Push Relays"),
        SourceCategory::Feed => trc("source-category", "Feeds"),
        _ => tr("Other Sources"),
    }
}

/// Localized label for a `GroupBy` mode.
pub(crate) fn group_by_label(mode: GroupBy) -> &'static str {
    match mode {
        GroupBy::Date => tr("Date"),
        GroupBy::Account => tr("Account"),
        GroupBy::SourceCategory => tr("Source"),
        GroupBy::Urgency => trc("group-by", "Urgency"),
        // `GroupBy::Repository` and any future mode default to "Repository".
        _ => tr("Repository"),
    }
}

/// Localized label for a `SortOrder`.
pub(crate) fn sort_order_label(order: SortOrder) -> &'static str {
    match order {
        SortOrder::UpdatedDesc => tr("Newest First"),
        SortOrder::UpdatedAsc => tr("Oldest First"),
        SortOrder::UrgencyThenUpdated => trc("sort-order", "Urgency"),
        SortOrder::RepositoryAlpha => tr("Repository A–Z"),
        // `SortOrder::Stabilized` and any future order default to "Stabilized".
        _ => tr("Stabilized"),
    }
}

/// Localized label for a `Theme`.
pub(crate) fn theme_label(theme: Theme) -> &'static str {
    match theme {
        Theme::Light | Theme::LightColorblind | Theme::LightTritanopia => tr("Light"),
        Theme::Dark | Theme::DarkColorblind | Theme::DarkTritanopia | Theme::DarkDimmed => {
            tr("Dark")
        }
        // `Theme::System` and any future variant default to "Follow System".
        _ => tr("Follow System"),
    }
}

/// Localized label for `OpenPreference`.
pub(crate) fn open_preference_label(pref: OpenPreference) -> &'static str {
    match pref {
        OpenPreference::Background => tr("Background"),
        // `OpenPreference::Foreground` and any future variant default to "Foreground".
        _ => tr("Foreground"),
    }
}

/// Localized label for `Urgency`.
pub(crate) fn urgency_label(u: Urgency) -> &'static str {
    match u {
        Urgency::Urgent => tr("Urgent"),
        Urgency::High => tr("High"),
        Urgency::Low => tr("Low"),
        // `Urgency::Normal` and any future tier default to "Normal".
        _ => tr("Normal"),
    }
}

/// Localized label for `NotificationReason`.
pub(crate) fn reason_label(reason: NotificationReason) -> &'static str {
    match reason {
        NotificationReason::ReviewRequested => tr("Review requested"),
        NotificationReason::ApprovalRequested => tr("Approval requested"),
        NotificationReason::AttentionRequested => tr("Attention requested"),
        NotificationReason::Mention => tr("Mentioned"),
        NotificationReason::TeamMention => tr("Team mention"),
        NotificationReason::Assign => tr("Assigned"),
        NotificationReason::Author => tr("Author"),
        NotificationReason::Comment => tr("Comment"),
        NotificationReason::Reply => tr("Reply"),
        NotificationReason::CiActivity => tr("CI activity"),
        NotificationReason::SecurityAlert => tr("Security alert"),
        NotificationReason::SecurityAdvisoryCredit => tr("Security advisory"),
        NotificationReason::Alert => tr("Alert"),
        NotificationReason::StateChange => tr("State change"),
        NotificationReason::Subscribed => tr("Subscribed"),
        NotificationReason::Broadcast => tr("Feed"),
        NotificationReason::Invitation => tr("Invitation"),
        NotificationReason::Manual => tr("Manual"),
        NotificationReason::MemberFeatureRequested => tr("Feature request"),
        NotificationReason::AgentSessionFinished => tr("Agent finished"),
        _ => tr("Activity"),
    }
}

/// Localized label for `SubjectState`.
pub(crate) fn subject_state_label(state: SubjectState) -> &'static str {
    match state {
        SubjectState::Open => trc("subject-state", "Open"),
        SubjectState::Reopened => tr("Reopened"),
        SubjectState::Closed => tr("Closed"),
        SubjectState::Completed => tr("Completed"),
        SubjectState::Duplicate => tr("Duplicate"),
        SubjectState::NotPlanned => tr("Not Planned"),
        SubjectState::Resolved => tr("Resolved"),
        SubjectState::Merged => tr("Merged"),
        SubjectState::Draft => tr("Draft"),
        SubjectState::MergeQueue => tr("Merge Queue"),
        SubjectState::Answered => tr("Answered"),
        SubjectState::Outdated => tr("Outdated"),
        SubjectState::ActionRequired => tr("Action Required"),
        SubjectState::Cancelled => tr("Cancelled"),
        SubjectState::Failure => tr("Failed"),
        SubjectState::InProgress => tr("In Progress"),
        SubjectState::Pending => trc("subject-state", "Pending"),
        SubjectState::Queued => tr("Queued"),
        SubjectState::Requested => tr("Requested"),
        SubjectState::Skipped => tr("Skipped"),
        SubjectState::Stale => tr("Stale"),
        SubjectState::Success => tr("Passed"),
        SubjectState::TimedOut => tr("Timed Out"),
        SubjectState::Waiting => tr("Waiting"),
        _ => tr("Active"),
    }
}

/// Localized label for `SubjectType`.
pub(crate) fn subject_type_label(st: SubjectType) -> &'static str {
    match st {
        SubjectType::PullRequest => tr("Pull Request"),
        SubjectType::Issue => tr("Issue"),
        SubjectType::CheckSuite | SubjectType::WorkflowRun => tr("CI Workflow"),
        SubjectType::Discussion => tr("Discussion"),
        SubjectType::Release => tr("Release"),
        SubjectType::Commit => tr("Commit"),
        SubjectType::Alert => tr("Alert"),
        SubjectType::RepositoryVulnerabilityAlert
        | SubjectType::RepositoryDependabotAlertsThread
        | SubjectType::RepositoryAdvisory => tr("Security"),
        SubjectType::FeedEntry => tr("Feed Entry"),
        SubjectType::Message => tr("Push Message"),
        SubjectType::Task => tr("Task"),
        SubjectType::ChangeList => tr("Change"),
        SubjectType::Topic => tr("Topic"),
        SubjectType::GitLabTodo => tr("To-Do"),
        _ => tr("Notification"),
    }
}

/// Localized label for `DoneSemantics`.
pub(crate) fn done_action_label(semantics: DoneSemantics) -> Option<&'static str> {
    match semantics {
        DoneSemantics::ArchiveInbox => Some(tr("Done")),
        DoneSemantics::LocalDismiss => Some(tr("Dismiss")),
        DoneSemantics::DeleteRemote => Some(tr("Delete")),
        _ => None,
    }
}

/// Localized tooltip for `ReadStateOwnership`.
pub(crate) fn mark_read_tooltip(ownership: ReadStateOwnership) -> &'static str {
    match ownership {
        ReadStateOwnership::LocalWatermark => {
            tr("Mark as Read (tracked locally; resurfaces on remote updates)")
        }
        _ => tr("Mark as Read"),
    }
}

/// Localized label for `ReviewDecision`.
pub(crate) fn review_decision_label(decision: ReviewDecision) -> &'static str {
    match decision {
        ReviewDecision::Approved => tr("Approved"),
        ReviewDecision::ChangesRequested => trc("review-decision", "Changes requested"),
        ReviewDecision::ReviewRequired => tr("Review required"),
        _ => tr("In review"),
    }
}

/// Localized label for `ReviewState`.
pub(crate) fn review_state_label(state: ReviewState) -> &'static str {
    match state {
        ReviewState::Approved => tr("Approved"),
        ReviewState::ChangesRequested => trc("review-state", "Changes requested"),
        ReviewState::Commented => tr("Commented"),
        ReviewState::Dismissed => tr("Dismissed"),
        ReviewState::Pending => trc("review-state", "Pending"),
        _ => tr("Reviewed"),
    }
}

/// Localized label for `CheckStatus`.
pub(crate) fn check_status_label(status: CheckStatus) -> &'static str {
    match status {
        CheckStatus::Success => tr("All checks passed"),
        CheckStatus::Failure => tr("Checks failing"),
        CheckStatus::Pending => tr("Checks running"),
        _ => tr("Checks"),
    }
}

/// Localized label for an `AuthMethod`.
pub(crate) fn auth_method_label(method: AuthMethod) -> &'static str {
    match method {
        AuthMethod::OAuthDeviceFlow => tr("OAuth"),
        AuthMethod::CustomOAuthApp => tr("Custom OAuth"),
        AuthMethod::GitHubCli => tr("gh CLI"),
        AuthMethod::None => tr("Public"),
        // `AuthMethod::PersonalAccessToken` and any future method default to "Token".
        _ => trc("auth-method", "Token"),
    }
}

/// Localized display label for a `ForgeKind`, translating generic descriptors while preserving
/// brand names.
pub(crate) fn forge_label(forge: &ForgeKind) -> &str {
    match forge {
        ForgeKind::Feed => tr("Atom / RSS Feed"),
        _ => forge.display_name(),
    }
}

/// Localized display label for known adapter `issue_fields` keys, preserving custom forge field
/// names verbatim.
pub(crate) fn issue_field_label(name: &str) -> &str {
    match name.trim() {
        "Priority" => tr("Priority"),
        "Level" => tr("Level"),
        "Events" => tr("Events"),
        "Users" => tr("Users"),
        "Summary" => tr("Summary"),
        "Culprit" => tr("Culprit"),
        "Channel" => tr("Channel"),
        "Category" => tr("Category"),
        "Message" => tr("Message"),
        other => other,
    }
}

/// Localized user-facing description for a structured `forgecue::ErrorKind`.
pub(crate) fn error_description(kind: ErrorKind) -> &'static str {
    match kind {
        ErrorKind::BadCredentials => {
            tr("Authentication failed. Check your access token or sign in again.")
        }
        ErrorKind::MissingScopes => tr("Access token is missing required permissions."),
        ErrorKind::IpAllowlist => tr("Access blocked by your organization’s IP allow list."),
        ErrorKind::ActionForbidden => tr("Permission denied for this action."),
        ErrorKind::RateLimited => tr("API rate limit exceeded. Try again later."),
        ErrorKind::Network => tr("Network error while contacting the server."),
        ErrorKind::Offline => tr("You are currently offline."),
        ErrorKind::Cancelled => tr("Operation cancelled."),
        ErrorKind::ConfigInvalid => tr("Configuration file is invalid."),
        ErrorKind::ConfigReadOnly => tr("Configuration file is read-only."),
        ErrorKind::CredentialStoreUnavailable => tr("System keyring is unavailable."),
        ErrorKind::NotFound => tr("Requested item could not be found."),
        ErrorKind::NotRunning => tr("Sync engine is not running."),
        ErrorKind::UnsupportedCapability => tr("This action is not supported by this provider."),
        ErrorKind::Persistence => tr("Failed to save local data."),
        ErrorKind::Validation => tr("Invalid input. Check your settings and try again."),
        // `ErrorKind::Unknown` and any future variants.
        _ => tr("An unexpected error occurred."),
    }
}

/// Localized display label for a `PlatformKind`, translating generic deployment descriptors.
pub(crate) fn platform_label(platform: &PlatformKind) -> &str {
    match platform {
        PlatformKind::GitHubEnterpriseCloudDataResidency => {
            tr("GitHub Enterprise Cloud with Data Residency")
        }
        PlatformKind::GitHubEnterpriseServer => tr("GitHub Enterprise Server"),
        PlatformKind::GitLabSelfManaged => tr("GitLab Self-Managed"),
        PlatformKind::GiteeEnterprise => tr("Gitee Enterprise"),
        PlatformKind::Gerrit => tr("Gerrit Code Review"),
        PlatformKind::SentrySelfHosted => tr("Sentry Self-Hosted"),
        PlatformKind::NtfySelfHosted => tr("ntfy Self-Hosted"),
        PlatformKind::Feed => tr("Atom / RSS Feed"),
        _ => platform.display_name(),
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used)]

    use forgecue::Language;

    use super::*;
    use crate::i18n::{LANG_TEST_LOCK, set_language};

    #[test]
    fn descriptors_and_context_disambiguation_localize_cleanly() {
        let _guard = LANG_TEST_LOCK.lock().expect("lock test language mutex");
        set_language(Some(Language::ZhHans));

        assert_eq!(
            auth_method_label(AuthMethod::PersonalAccessToken),
            "访问令牌"
        );
        assert_eq!(auth_method_label(AuthMethod::GitHubCli), "gh CLI");
        assert_eq!(auth_method_label(AuthMethod::None), "公开");
        assert_eq!(forge_label(&ForgeKind::Feed), "Atom / RSS 订阅源");
        assert_eq!(
            platform_label(&PlatformKind::SentrySelfHosted),
            "Sentry 自托管"
        );
        assert_eq!(platform_label(&PlatformKind::Feed), "Atom / RSS 订阅源");

        // Context disambiguation preserves both Simplified Chinese variants.
        assert_eq!(smart_view_label(InboxCategory::Feeds), "订阅");
        assert_eq!(source_category_label(SourceCategory::Feed), "订阅源");
        assert_eq!(group_by_label(GroupBy::Urgency), "紧急程度");
        assert_eq!(sort_order_label(SortOrder::UrgencyThenUpdated), "按紧急度");
        assert_eq!(subject_state_label(SubjectState::Open), "开启");
        assert_eq!(trc("milestone-state", "Open"), "进行中");
        assert_eq!(
            review_decision_label(ReviewDecision::ChangesRequested),
            "需要修改"
        );
        assert_eq!(
            review_state_label(ReviewState::ChangesRequested),
            "请求修改"
        );

        set_language(Some(Language::En));
        assert_eq!(auth_method_label(AuthMethod::PersonalAccessToken), "Token");
        assert_eq!(forge_label(&ForgeKind::Feed), "Atom / RSS Feed");
    }

    #[test]
    fn issue_field_labels_localize_known_keys_and_preserve_custom_names() {
        let _guard = LANG_TEST_LOCK.lock().expect("lock test language mutex");
        set_language(Some(Language::ZhHans));
        assert_eq!(issue_field_label("Priority"), "优先级");
        assert_eq!(issue_field_label("Level"), "级别");
        assert_eq!(issue_field_label("Events"), "事件数");
        assert_eq!(issue_field_label("Users"), "影响用户");
        assert_eq!(issue_field_label("Summary"), "摘要");
        assert_eq!(issue_field_label("Culprit"), "故障位置");
        assert_eq!(issue_field_label("Channel"), "频道");
        assert_eq!(issue_field_label("Category"), "分类");
        assert_eq!(issue_field_label("Message"), "消息");
        assert_eq!(
            issue_field_label("Custom Squad Field"),
            "Custom Squad Field"
        );

        set_language(Some(Language::De));
        assert_eq!(issue_field_label("Priority"), "Priorität");
        assert_eq!(issue_field_label("Culprit"), "Auslöser");

        set_language(Some(Language::En));
        assert_eq!(issue_field_label("Priority"), "Priority");
    }

    #[test]
    fn done_semantics_labels_match_contract() {
        let _guard = LANG_TEST_LOCK.lock().expect("lock test language mutex");
        set_language(Some(Language::En));
        assert_eq!(done_action_label(DoneSemantics::ArchiveInbox), Some("Done"));
        assert_eq!(
            done_action_label(DoneSemantics::LocalDismiss),
            Some("Dismiss")
        );
        assert_eq!(
            done_action_label(DoneSemantics::DeleteRemote),
            Some("Delete")
        );
        assert_eq!(done_action_label(DoneSemantics::None), None);
    }

    #[test]
    fn error_descriptions_cover_all_error_kinds_and_localize() {
        let _guard = LANG_TEST_LOCK.lock().expect("lock test language mutex");
        let all_kinds = [
            ErrorKind::BadCredentials,
            ErrorKind::MissingScopes,
            ErrorKind::IpAllowlist,
            ErrorKind::ActionForbidden,
            ErrorKind::RateLimited,
            ErrorKind::Network,
            ErrorKind::Offline,
            ErrorKind::Cancelled,
            ErrorKind::ConfigInvalid,
            ErrorKind::ConfigReadOnly,
            ErrorKind::CredentialStoreUnavailable,
            ErrorKind::NotFound,
            ErrorKind::NotRunning,
            ErrorKind::UnsupportedCapability,
            ErrorKind::Persistence,
            ErrorKind::Validation,
            ErrorKind::Unknown,
        ];

        set_language(Some(Language::En));
        let en_labels: Vec<&'static str> =
            all_kinds.iter().map(|&k| error_description(k)).collect();
        for &label in &en_labels {
            assert_ne!(label.trim(), "");
        }

        set_language(Some(Language::ZhHans));
        for (&kind, &en) in all_kinds.iter().zip(en_labels.iter()) {
            let zh = error_description(kind);
            assert_ne!(zh.trim(), "");
            assert_ne!(zh, en, "{kind:?} should localize in zh_CN");
        }

        set_language(Some(Language::En));
    }
}
