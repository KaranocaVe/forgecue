//! Pure, zero-I/O domain models, configuration schema, filtering, sorting, grouping,
//! error taxonomy, and event types for ForgeCue.

#![forbid(unsafe_code)]

pub mod account;
pub mod config;
pub mod delivery;
pub mod error;
pub mod events;
pub mod filter;
pub mod forge;
pub mod notification;
pub mod presentation;
pub mod query;

pub use account::{
    Account, AccountDeliveryPolicy, AccountId, AuthenticatedUser, GitHubCliIdentity,
    OAuthScopeStatus, fnv1a_64, fnv1a_64_hex, has_http_scheme_ignore_ascii_case,
    has_url_query_secret, redact_hostname_for_display, redacted_url_identity,
    strip_url_secret_for_storage,
};
pub use config::{
    AutomaticUpdates, CONFIG_SCHEMA_VERSION, CrossPlatformSettings, DEFAULT_FETCH_INTERVAL_MS,
    DesignLanguage, FETCH_INTERVAL_STEP_MS, ForgeCueConfig, Language, LanguageDescriptor,
    MAX_CONFIG_FILE_BYTES, MAX_FETCH_INTERVAL_MS, MIN_FETCH_INTERVAL_MS, OpenPreference,
    PlatformSettings, PluralCategory, Shortcut, Theme, TrayIconAppearance, UiPreferences,
    is_valid_shortcut,
};
pub use delivery::{
    BATCH_NOTIFICATION_ID, BurstNotificationPlanner, CoalescedBatch, DeliveryPlan,
    MAX_INDIVIDUAL_NOTIFICATIONS,
};
pub use error::{ActionFailure, CoreError, ErrorInfo, ErrorKind, NotificationActionKind};
pub use events::{
    ConfigStatus, EngineStateSnapshot, EventStreamItem, InboxStatus, StateEvent, SyncProgress,
};
pub use filter::{
    FilterFacetCounts, FilterSet, InboxCategory, IssueStatusFilter, PortableFilters,
    ReviewRequestFilter, SearchQualifier, SearchToken, StateFilter, UserTypeFilter,
    compute_facet_counts, compute_facet_counts_with_providers, filter_notifications,
    filter_notifications_with_providers, matches_base_filters, matches_base_filters_with_providers,
    matches_detailed_filters, matches_filter_set, matches_free_text,
};
pub use forge::{
    AuthMethod, CredentialRequirement, DoneSemantics, ForgeCapabilities, ForgeKind,
    GitHubGraphQlCapabilities, PlatformKind, ProviderDescriptor, ReadStateOwnership,
    SourceCategory, compute_capabilities, parse_semver_lenient,
};
pub use notification::{
    AccentColor, AccountNotifications, CheckStatus, CheckSummary, ContainerKind, IssueField,
    IssueStatus, IssueStatusKind, IssueType, Label, LinkedIssue, Milestone, Notification,
    NotificationReason, NotificationUser, ParentIssue, PullRequestReviewer, ReactionContent,
    ReactionGroup, Repository, RepositoryOwner, ReviewDecision, ReviewRequestType, ReviewState,
    SubIssueProgress, Subject, SubjectState, SubjectType, Urgency, UserType,
};
pub use presentation::{
    ActionEligibility, BatchDoneSummary, DateGroupBucket, RelativeTimeBucket, SemanticTone,
    avatar_palette_index, classify_batch_done, classify_date_group, classify_relative_time,
    is_network_host_label, parse_filter_token_list, semantic_tone_for_check_status,
    semantic_tone_for_review_decision, semantic_tone_for_subject_state, semantic_tone_for_urgency,
    wcag_adjusted_label_rgb, wcag_contrast_ratio,
};
pub use query::{
    AccountStatusRef, ContainerSummary, GroupBy, InboxStatusInput, NotificationGroup,
    NotificationQuery, RepositoryGroup, SortOrder, all_accounts_have_errors,
    all_accounts_have_errors_refs, all_accounts_lost_connection, all_accounts_lost_connection_refs,
    compute_container_summaries, compute_container_summaries_iter, deduplicate_by_canonical_url,
    deduplicate_by_canonical_url_with_providers, deduplicate_notifications, derive_global_error,
    derive_global_error_from_refs, derive_inbox_status, derive_inbox_status_from_refs,
    diff_cleared_notification_keys, diff_new_notifications, group_by_repository,
    group_by_repository_with_providers, group_notifications, group_notifications_with_providers,
    into_groups_with_providers, into_repository_groups_with_providers, sort_notifications,
    sort_notifications_with_providers, stabilize_order, stabilize_order_with_providers,
};

/// Domain schema version constant.
pub const DOMAIN_SCHEMA_VERSION: u32 = CONFIG_SCHEMA_VERSION;

#[cfg(test)]
mod enum_wire_tests {
    use serde::Serialize;
    use serde::de::DeserializeOwned;
    use serde_json::Value;

    use super::*;

    fn assert_enum_wire_roundtrip<T>(variants: &[T], as_str: impl Fn(&T) -> &str)
    where
        T: Serialize + DeserializeOwned + PartialEq + std::fmt::Debug,
    {
        for variant in variants {
            let expected = as_str(variant);
            let value = serde_json::to_value(variant).expect("serialize variant");
            assert_eq!(
                value,
                Value::String(expected.to_string()),
                "as_str() mismatch for {variant:?}"
            );
            let roundtrip: T =
                serde_json::from_value(value).expect("deserialize variant from wire string");
            assert_eq!(&roundtrip, variant, "roundtrip mismatch for {variant:?}");
        }
    }

    #[test]
    fn all_domain_enums_as_str_match_serde_wire_values() {
        assert_enum_wire_roundtrip(SourceCategory::ALL, |v| v.as_str());
        assert_enum_wire_roundtrip(
            &[
                ContainerKind::Repository,
                ContainerKind::Project,
                ContainerKind::Team,
                ContainerKind::Forum,
                ContainerKind::Application,
                ContainerKind::Topic,
                ContainerKind::Feed,
            ],
            |v| v.as_str(),
        );
        assert_enum_wire_roundtrip(Urgency::ALL, |v| v.as_str());
        assert_enum_wire_roundtrip(
            &[
                UserType::Bot,
                UserType::EnterpriseUserAccount,
                UserType::Mannequin,
                UserType::Organization,
                UserType::User,
            ],
            |v| v.as_str(),
        );
        assert_enum_wire_roundtrip(
            &[
                NotificationReason::AgentSessionFinished,
                NotificationReason::Alert,
                NotificationReason::ApprovalRequested,
                NotificationReason::Assign,
                NotificationReason::AttentionRequested,
                NotificationReason::Author,
                NotificationReason::Broadcast,
                NotificationReason::CiActivity,
                NotificationReason::Comment,
                NotificationReason::Invitation,
                NotificationReason::Manual,
                NotificationReason::MemberFeatureRequested,
                NotificationReason::Mention,
                NotificationReason::Reply,
                NotificationReason::ReviewRequested,
                NotificationReason::SecurityAdvisoryCredit,
                NotificationReason::SecurityAlert,
                NotificationReason::StateChange,
                NotificationReason::Subscribed,
                NotificationReason::TeamMention,
                NotificationReason::Other,
            ],
            |v| v.as_str(),
        );
        assert_enum_wire_roundtrip(
            &[
                SubjectType::AgentSessionThread,
                SubjectType::Alert,
                SubjectType::BitbucketNotification,
                SubjectType::ChangeList,
                SubjectType::CheckSuite,
                SubjectType::Commit,
                SubjectType::Discussion,
                SubjectType::FeedEntry,
                SubjectType::GitLabTodo,
                SubjectType::Issue,
                SubjectType::Message,
                SubjectType::ProjectUpdate,
                SubjectType::PullRequest,
                SubjectType::Release,
                SubjectType::RepositoryAdvisory,
                SubjectType::RepositoryDependabotAlertsThread,
                SubjectType::RepositoryInvitation,
                SubjectType::RepositoryVulnerabilityAlert,
                SubjectType::Task,
                SubjectType::Topic,
                SubjectType::WorkflowRun,
                SubjectType::Other,
            ],
            |v| v.as_str(),
        );
        assert_enum_wire_roundtrip(
            &[
                SubjectState::Open,
                SubjectState::Reopened,
                SubjectState::Closed,
                SubjectState::Completed,
                SubjectState::Duplicate,
                SubjectState::NotPlanned,
                SubjectState::Resolved,
                SubjectState::Merged,
                SubjectState::Draft,
                SubjectState::MergeQueue,
                SubjectState::Answered,
                SubjectState::Outdated,
                SubjectState::ActionRequired,
                SubjectState::Cancelled,
                SubjectState::Failure,
                SubjectState::InProgress,
                SubjectState::Pending,
                SubjectState::Queued,
                SubjectState::Requested,
                SubjectState::Skipped,
                SubjectState::Stale,
                SubjectState::Success,
                SubjectState::TimedOut,
                SubjectState::Waiting,
            ],
            |v| v.as_str(),
        );
        assert_enum_wire_roundtrip(
            &[
                IssueStatusKind::Backlog,
                IssueStatusKind::Todo,
                IssueStatusKind::InProgress,
                IssueStatusKind::InReview,
                IssueStatusKind::Done,
                IssueStatusKind::NotPlanned,
                IssueStatusKind::Duplicate,
                IssueStatusKind::Unknown,
            ],
            |v| v.as_str(),
        );
        assert_enum_wire_roundtrip(
            &[
                AccentColor::Gray,
                AccentColor::Green,
                AccentColor::Purple,
                AccentColor::Red,
                AccentColor::Yellow,
                AccentColor::Blue,
                AccentColor::Orange,
                AccentColor::Pink,
            ],
            |v| v.as_str(),
        );
        assert_enum_wire_roundtrip(
            &[
                CheckStatus::Success,
                CheckStatus::Failure,
                CheckStatus::Pending,
            ],
            |v| v.as_str(),
        );
        assert_enum_wire_roundtrip(
            &[
                ReviewState::Approved,
                ReviewState::ChangesRequested,
                ReviewState::Commented,
                ReviewState::Dismissed,
                ReviewState::Pending,
            ],
            |v| v.as_str(),
        );
        assert_enum_wire_roundtrip(
            &[
                ReviewDecision::Approved,
                ReviewDecision::ChangesRequested,
                ReviewDecision::ReviewRequired,
            ],
            |v| v.as_str(),
        );
        assert_enum_wire_roundtrip(&[ReviewRequestType::Direct, ReviewRequestType::Team], |v| {
            v.as_str()
        });
        assert_enum_wire_roundtrip(
            &[
                ReactionContent::ThumbsUp,
                ReactionContent::ThumbsDown,
                ReactionContent::Laugh,
                ReactionContent::Hooray,
                ReactionContent::Confused,
                ReactionContent::Heart,
                ReactionContent::Rocket,
                ReactionContent::Eyes,
            ],
            |v| v.as_str(),
        );
        assert_enum_wire_roundtrip(
            &[
                DoneSemantics::None,
                DoneSemantics::ArchiveInbox,
                DoneSemantics::LocalDismiss,
                DoneSemantics::DeleteRemote,
            ],
            |v| v.as_str(),
        );
        assert_enum_wire_roundtrip(
            &[
                ReadStateOwnership::Server,
                ReadStateOwnership::LocalWatermark,
            ],
            |v| v.as_str(),
        );
        assert_enum_wire_roundtrip(
            &[
                CredentialRequirement::TokenRequired,
                CredentialRequirement::BasicRequired,
                CredentialRequirement::TokenWithOptionalUsername,
                CredentialRequirement::Optional,
            ],
            |v| v.as_str(),
        );
        assert_enum_wire_roundtrip(
            &[
                InboxStatus::Idle,
                InboxStatus::Loading,
                InboxStatus::Offline,
                InboxStatus::Paused,
                InboxStatus::Success,
                InboxStatus::Error,
            ],
            |v| v.as_str(),
        );
        assert_enum_wire_roundtrip(
            &[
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
            ],
            |v| v.as_str(),
        );
        assert_enum_wire_roundtrip(
            &[
                NotificationActionKind::MarkAsRead,
                NotificationActionKind::MarkAsDone,
                NotificationActionKind::Resolve,
                NotificationActionKind::Unsubscribe,
            ],
            |v| v.as_str(),
        );
        assert_enum_wire_roundtrip(
            &[
                GroupBy::Repository,
                GroupBy::Date,
                GroupBy::Account,
                GroupBy::SourceCategory,
                GroupBy::Urgency,
            ],
            |v| v.as_str(),
        );
        assert_enum_wire_roundtrip(
            &[
                SortOrder::Stabilized,
                SortOrder::UpdatedDesc,
                SortOrder::UpdatedAsc,
                SortOrder::RepositoryAlpha,
                SortOrder::UrgencyThenUpdated,
            ],
            |v| v.as_str(),
        );
        assert_enum_wire_roundtrip(
            &[
                PluralCategory::One,
                PluralCategory::Few,
                PluralCategory::Many,
                PluralCategory::Other,
            ],
            |v| v.as_str(),
        );
        assert_enum_wire_roundtrip(Language::ALL, |v| v.as_str());
        assert_enum_wire_roundtrip(&[DesignLanguage::Classic, DesignLanguage::Glass], |v| {
            v.as_str()
        });
        assert_enum_wire_roundtrip(
            &[
                Theme::System,
                Theme::Light,
                Theme::LightColorblind,
                Theme::LightTritanopia,
                Theme::Dark,
                Theme::DarkColorblind,
                Theme::DarkTritanopia,
                Theme::DarkDimmed,
            ],
            |v| v.as_str(),
        );
        assert_enum_wire_roundtrip(
            &[
                TrayIconAppearance::Auto,
                TrayIconAppearance::Light,
                TrayIconAppearance::Dark,
            ],
            |v| v.as_str(),
        );
        assert_enum_wire_roundtrip(
            &[OpenPreference::Foreground, OpenPreference::Background],
            |v| v.as_str(),
        );
        assert_enum_wire_roundtrip(
            &[
                AutomaticUpdates::Default,
                AutomaticUpdates::Enabled,
                AutomaticUpdates::Disabled,
            ],
            |v| v.as_str(),
        );
        assert_enum_wire_roundtrip(
            &[
                AuthMethod::OAuthDeviceFlow,
                AuthMethod::CustomOAuthApp,
                AuthMethod::GitHubCli,
                AuthMethod::PersonalAccessToken,
                AuthMethod::None,
            ],
            |v| v.as_str(),
        );
        assert_enum_wire_roundtrip(SearchQualifier::ALL, |v| v.as_str());
        assert_enum_wire_roundtrip(
            &[
                UserTypeFilter::User,
                UserTypeFilter::Bot,
                UserTypeFilter::Organization,
                UserTypeFilter::Other,
            ],
            |v| v.as_str(),
        );
        assert_enum_wire_roundtrip(
            &[
                StateFilter::Open,
                StateFilter::Closed,
                StateFilter::Merged,
                StateFilter::Draft,
                StateFilter::Other,
            ],
            |v| v.as_str(),
        );
        assert_enum_wire_roundtrip(
            &[
                IssueStatusFilter::Backlog,
                IssueStatusFilter::Todo,
                IssueStatusFilter::InProgress,
                IssueStatusFilter::InReview,
                IssueStatusFilter::Done,
                IssueStatusFilter::NotPlanned,
                IssueStatusFilter::Duplicate,
                IssueStatusFilter::Other,
            ],
            |v| v.as_str(),
        );
        assert_enum_wire_roundtrip(
            &[
                ReviewRequestFilter::Direct,
                ReviewRequestFilter::Team,
                ReviewRequestFilter::Other,
            ],
            |v| v.as_str(),
        );
        assert_enum_wire_roundtrip(InboxCategory::ALL, |v| v.as_str());
        assert_enum_wire_roundtrip(
            &[
                SemanticTone::Neutral,
                SemanticTone::Accent,
                SemanticTone::Positive,
                SemanticTone::Warning,
                SemanticTone::Critical,
                SemanticTone::Merged,
            ],
            |v| v.as_str(),
        );

        let mut forges: Vec<ForgeKind> = ForgeKind::ALL.to_vec();
        forges.push(ForgeKind::custom("jira_cloud").expect("custom forge"));
        assert_enum_wire_roundtrip(&forges, ForgeKind::as_str);

        assert_enum_wire_roundtrip(
            &[
                PlatformKind::GitHubCloud,
                PlatformKind::GitHubEnterpriseCloudDataResidency,
                PlatformKind::GitHubEnterpriseServer,
                PlatformKind::GitLabCloud,
                PlatformKind::GitLabSelfManaged,
                PlatformKind::Gitea,
                PlatformKind::Forgejo,
                PlatformKind::BitbucketCloud,
                PlatformKind::BitbucketDataCenter,
                PlatformKind::GiteeCloud,
                PlatformKind::GiteeEnterprise,
                PlatformKind::GitCode,
                PlatformKind::HuggingFaceHub,
                PlatformKind::Gerrit,
                PlatformKind::Linear,
                PlatformKind::Discourse,
                PlatformKind::SentryCloud,
                PlatformKind::SentrySelfHosted,
                PlatformKind::Gotify,
                PlatformKind::NtfyCloud,
                PlatformKind::NtfySelfHosted,
                PlatformKind::Feed,
                PlatformKind::custom("jira-cloud").expect("custom platform"),
            ],
            PlatformKind::as_str,
        );
    }
}
