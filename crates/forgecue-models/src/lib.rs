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
pub mod query;

pub use account::{
    Account, AccountDeliveryPolicy, AccountId, AuthenticatedUser, GitHubCliIdentity,
    OAuthScopeStatus, has_http_scheme_ignore_ascii_case, has_url_query_secret,
    redact_hostname_for_display, redacted_url_identity, strip_url_secret_for_storage,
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
pub use query::{
    ContainerSummary, GroupBy, InboxStatusInput, NotificationGroup, NotificationQuery,
    RepositoryGroup, SortOrder, all_accounts_have_errors, all_accounts_lost_connection,
    compute_container_summaries, deduplicate_by_canonical_url,
    deduplicate_by_canonical_url_with_providers, deduplicate_notifications, derive_global_error,
    derive_inbox_status, diff_cleared_notification_keys, diff_new_notifications,
    group_by_repository, group_by_repository_with_providers, group_notifications,
    group_notifications_with_providers, sort_notifications, sort_notifications_with_providers,
    stabilize_order, stabilize_order_with_providers,
};

/// Domain schema version constant.
pub const DOMAIN_SCHEMA_VERSION: u32 = CONFIG_SCHEMA_VERSION;
