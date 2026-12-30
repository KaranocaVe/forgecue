using System.Text.Json.Serialization;

namespace ForgeCue.Core;

public sealed record CabiLabel
{
    [JsonPropertyName("name")]
    public string Name { get; init; } = string.Empty;

    [JsonPropertyName("colorHex")]
    public string ColorHex { get; init; } = "6e7781";
}

public sealed record CabiReaction
{
    [JsonPropertyName("content")]
    public string Content { get; init; } = string.Empty;

    [JsonPropertyName("emoji")]
    public string Emoji { get; init; } = string.Empty;

    [JsonPropertyName("count")]
    public uint Count { get; init; }
}

public sealed record CabiReviewer
{
    [JsonPropertyName("user")]
    public string User { get; init; } = string.Empty;

    [JsonPropertyName("state")]
    public string? State { get; init; }

    [JsonPropertyName("resolvedThreads")]
    public uint ResolvedThreads { get; init; }

    [JsonPropertyName("totalThreads")]
    public uint TotalThreads { get; init; }
}

public sealed record CabiIssueField
{
    [JsonPropertyName("name")]
    public string Name { get; init; } = string.Empty;

    [JsonPropertyName("value")]
    public string Value { get; init; } = string.Empty;

    [JsonPropertyName("fillColor")]
    public string? FillColor { get; init; }
}

public sealed record CabiActionEligibility
{
    [JsonPropertyName("canMarkRead")]
    public bool CanMarkRead { get; init; }

    [JsonPropertyName("canMarkDone")]
    public bool CanMarkDone { get; init; }

    [JsonPropertyName("isDestructiveDone")]
    public bool IsDestructiveDone { get; init; }

    [JsonPropertyName("isSafeForAutoDone")]
    public bool IsSafeForAutoDone { get; init; }

    [JsonPropertyName("doneSemantics")]
    public string DoneSemantics { get; init; } = "none";

    [JsonPropertyName("canResolve")]
    public bool CanResolve { get; init; }

    [JsonPropertyName("canUnsubscribe")]
    public bool CanUnsubscribe { get; init; }
}

public sealed record CabiNotification
{
    [JsonPropertyName("id")]
    public string Id { get; init; } = string.Empty;

    [JsonPropertyName("compositeKey")]
    public string CompositeKey { get; init; } = string.Empty;

    [JsonPropertyName("accountId")]
    public string AccountId { get; init; } = string.Empty;

    [JsonPropertyName("forge")]
    public string Forge { get; init; } = string.Empty;

    [JsonPropertyName("sourceCategory")]
    public string SourceCategory { get; init; } = string.Empty;

    [JsonPropertyName("containerKind")]
    public string ContainerKind { get; init; } = string.Empty;

    [JsonPropertyName("urgency")]
    public string Urgency { get; init; } = "normal";

    [JsonPropertyName("excerpt")]
    public string? Excerpt { get; init; }

    [JsonPropertyName("unread")]
    public bool Unread { get; init; }

    [JsonPropertyName("updatedAtIso")]
    public string UpdatedAtIso { get; init; } = string.Empty;

    [JsonPropertyName("updatedAtEpochMs")]
    public long UpdatedAtEpochMs { get; init; }

    [JsonPropertyName("reason")]
    public string Reason { get; init; } = string.Empty;

    [JsonPropertyName("title")]
    public string Title { get; init; } = string.Empty;

    [JsonPropertyName("subjectType")]
    public string SubjectType { get; init; } = string.Empty;

    [JsonPropertyName("identifier")]
    public string? Identifier { get; init; }

    [JsonPropertyName("state")]
    public string? State { get; init; }

    [JsonPropertyName("htmlUrl")]
    public string HtmlUrl { get; init; } = string.Empty;

    [JsonPropertyName("repoName")]
    public string RepoName { get; init; } = string.Empty;

    [JsonPropertyName("repoFullName")]
    public string RepoFullName { get; init; } = string.Empty;

    [JsonPropertyName("repoHtmlUrl")]
    public string RepoHtmlUrl { get; init; } = string.Empty;

    [JsonPropertyName("repoOwnerLogin")]
    public string RepoOwnerLogin { get; init; } = string.Empty;

    [JsonPropertyName("repoOwnerAvatarUrl")]
    public string? RepoOwnerAvatarUrl { get; init; }

    [JsonPropertyName("displayContainerName")]
    public string DisplayContainerName { get; init; } = string.Empty;

    [JsonPropertyName("actorLogin")]
    public string? ActorLogin { get; init; }

    [JsonPropertyName("actorName")]
    public string? ActorName { get; init; }

    [JsonPropertyName("actorAvatarUrl")]
    public string? ActorAvatarUrl { get; init; }

    [JsonPropertyName("actorIsBot")]
    public bool ActorIsBot { get; init; }

    [JsonPropertyName("displayActorLabel")]
    public string? DisplayActorLabel { get; init; }

    [JsonPropertyName("commentCount")]
    public uint? CommentCount { get; init; }

    [JsonPropertyName("reactionsCount")]
    public uint? ReactionsCount { get; init; }

    [JsonPropertyName("reactions")]
    public List<CabiReaction> Reactions { get; init; } = [];

    [JsonPropertyName("labels")]
    public List<CabiLabel> Labels { get; init; } = [];

    [JsonPropertyName("labelCount")]
    public uint? LabelCount { get; init; }

    [JsonPropertyName("milestoneTitle")]
    public string? MilestoneTitle { get; init; }

    [JsonPropertyName("milestoneOpen")]
    public bool? MilestoneOpen { get; init; }

    [JsonPropertyName("checksStatus")]
    public string? ChecksStatus { get; init; }

    [JsonPropertyName("checksPassed")]
    public uint ChecksPassed { get; init; }

    [JsonPropertyName("checksFailed")]
    public uint ChecksFailed { get; init; }

    [JsonPropertyName("checksTotal")]
    public uint ChecksTotal { get; init; }

    [JsonPropertyName("reviewDecision")]
    public string? ReviewDecision { get; init; }

    [JsonPropertyName("reviewRequested")]
    public List<string> ReviewRequested { get; init; } = [];

    [JsonPropertyName("reviewers")]
    public List<CabiReviewer> Reviewers { get; init; } = [];

    [JsonPropertyName("issueTypeName")]
    public string? IssueTypeName { get; init; }

    [JsonPropertyName("issueStatusName")]
    public string? IssueStatusName { get; init; }

    [JsonPropertyName("issueStatusKind")]
    public string? IssueStatusKind { get; init; }

    [JsonPropertyName("issueFields")]
    public List<CabiIssueField> IssueFields { get; init; } = [];

    [JsonPropertyName("parentIssueNumber")]
    public ulong? ParentIssueNumber { get; init; }

    [JsonPropertyName("parentIssueUrl")]
    public string? ParentIssueUrl { get; init; }

    [JsonPropertyName("subIssuesCompleted")]
    public uint? SubIssuesCompleted { get; init; }

    [JsonPropertyName("subIssuesTotal")]
    public uint? SubIssuesTotal { get; init; }

    [JsonPropertyName("linkedIssuesCount")]
    public uint LinkedIssuesCount { get; init; }

    [JsonPropertyName("isStacked")]
    public bool IsStacked { get; init; }

    [JsonPropertyName("stackPosition")]
    public uint? StackPosition { get; init; }

    [JsonPropertyName("stackDepth")]
    public uint? StackDepth { get; init; }

    [JsonPropertyName("order")]
    public ulong Order { get; init; }

    [JsonPropertyName("enriched")]
    public bool Enriched { get; init; }

    [JsonPropertyName("eligibility")]
    public CabiActionEligibility Eligibility { get; init; } = new();

    [JsonPropertyName("stateTone")]
    public string StateTone { get; init; } = "neutral";

    [JsonPropertyName("urgencyTone")]
    public string UrgencyTone { get; init; } = "neutral";
}

public sealed record CabiRepositoryGroup
{
    [JsonPropertyName("accountId")]
    public string AccountId { get; init; } = string.Empty;

    [JsonPropertyName("repoFullName")]
    public string RepoFullName { get; init; } = string.Empty;

    [JsonPropertyName("repoHtmlUrl")]
    public string RepoHtmlUrl { get; init; } = string.Empty;

    [JsonPropertyName("notifications")]
    public List<CabiNotification> Notifications { get; init; } = [];
}

public sealed record CabiNotificationGroup
{
    [JsonPropertyName("key")]
    public string Key { get; init; } = string.Empty;

    [JsonPropertyName("groupBy")]
    public string GroupBy { get; init; } = string.Empty;

    [JsonPropertyName("title")]
    public string Title { get; init; } = string.Empty;

    [JsonPropertyName("subtitle")]
    public string? Subtitle { get; init; }

    [JsonPropertyName("accountId")]
    public string? AccountId { get; init; }

    [JsonPropertyName("forge")]
    public string? Forge { get; init; }

    [JsonPropertyName("sourceCategory")]
    public string? SourceCategory { get; init; }

    [JsonPropertyName("containerKind")]
    public string? ContainerKind { get; init; }

    [JsonPropertyName("htmlUrl")]
    public string? HtmlUrl { get; init; }

    [JsonPropertyName("unreadCount")]
    public ulong UnreadCount { get; init; }

    [JsonPropertyName("latestUpdatedAtEpochMs")]
    public long LatestUpdatedAtEpochMs { get; init; }

    [JsonPropertyName("notifications")]
    public List<CabiNotification> Notifications { get; init; } = [];
}

public sealed record CabiContainerSummary
{
    [JsonPropertyName("accountId")]
    public string AccountId { get; init; } = string.Empty;

    [JsonPropertyName("forge")]
    public string Forge { get; init; } = string.Empty;

    [JsonPropertyName("containerKind")]
    public string ContainerKind { get; init; } = string.Empty;

    [JsonPropertyName("fullName")]
    public string FullName { get; init; } = string.Empty;

    [JsonPropertyName("displayName")]
    public string DisplayName { get; init; } = string.Empty;

    [JsonPropertyName("htmlUrl")]
    public string HtmlUrl { get; init; } = string.Empty;

    [JsonPropertyName("totalCount")]
    public ulong TotalCount { get; init; }

    [JsonPropertyName("unreadCount")]
    public ulong UnreadCount { get; init; }
}

public sealed record CabiAccountNotifications
{
    [JsonPropertyName("accountId")]
    public string AccountId { get; init; } = string.Empty;

    [JsonPropertyName("forge")]
    public string Forge { get; init; } = string.Empty;

    [JsonPropertyName("hostname")]
    public string Hostname { get; init; } = string.Empty;

    [JsonPropertyName("accountLogin")]
    public string AccountLogin { get; init; } = string.Empty;

    [JsonPropertyName("notifications")]
    public List<CabiNotification> Notifications { get; init; } = [];

    [JsonPropertyName("error")]
    public CabiErrorInfo? Error { get; init; }

    [JsonPropertyName("ssoRequired")]
    public bool SsoRequired { get; init; }

    [JsonPropertyName("transportFailure")]
    public bool TransportFailure { get; init; }

    [JsonPropertyName("syncedAtIso")]
    public string? SyncedAtIso { get; init; }
}

public sealed record CabiActionFailure
{
    [JsonPropertyName("accountId")]
    public string AccountId { get; init; } = string.Empty;

    [JsonPropertyName("notificationId")]
    public string NotificationId { get; init; } = string.Empty;

    [JsonPropertyName("action")]
    public string Action { get; init; } = string.Empty;

    [JsonPropertyName("error")]
    public CabiErrorInfo Error { get; init; } = new();
}

public sealed record CabiFacetEntry
{
    [JsonPropertyName("key")]
    public string Key { get; init; } = string.Empty;

    [JsonPropertyName("count")]
    public ulong Count { get; init; }
}

public sealed record CabiBulkActionReport
{
    [JsonPropertyName("succeededIds")]
    public List<string> SucceededIds { get; init; } = [];

    [JsonPropertyName("failedIds")]
    public List<string> FailedIds { get; init; } = [];

    [JsonPropertyName("firstError")]
    public CabiErrorInfo? FirstError { get; init; }
}

public sealed record CabiQueryParams
{
    [JsonPropertyName("searchQuery")]
    public string? SearchQuery { get; init; }

    [JsonPropertyName("accountIds")]
    public List<string> AccountIds { get; init; } = [];

    [JsonPropertyName("unreadOnly")]
    public bool? UnreadOnly { get; init; }

    [JsonPropertyName("reasons")]
    public List<string> Reasons { get; init; } = [];

    [JsonPropertyName("forges")]
    public List<string> Forges { get; init; } = [];

    [JsonPropertyName("sourceCategories")]
    public List<string> SourceCategories { get; init; } = [];

    [JsonPropertyName("urgencies")]
    public List<string> Urgencies { get; init; } = [];

    [JsonPropertyName("repository")]
    public string? Repository { get; init; }

    [JsonPropertyName("category")]
    public string? Category { get; init; }

    [JsonPropertyName("groupBy")]
    public string? GroupBy { get; init; }

    [JsonPropertyName("sortOrder")]
    public string SortOrder { get; init; } = "stabilized";

    [JsonPropertyName("applyAccountFilter")]
    public bool ApplyAccountFilter { get; init; } = true;

    [JsonPropertyName("deduplicateByUrl")]
    public bool DeduplicateByUrl { get; init; }

    [JsonPropertyName("limit")]
    public uint? Limit { get; init; }

    [JsonPropertyName("offset")]
    public uint? Offset { get; init; }
}

public sealed record CabiFacetCounts
{
    [JsonPropertyName("userTypes")]
    public List<CabiFacetEntry> UserTypes { get; init; } = [];

    [JsonPropertyName("subjectTypes")]
    public List<CabiFacetEntry> SubjectTypes { get; init; } = [];

    [JsonPropertyName("states")]
    public List<CabiFacetEntry> States { get; init; } = [];

    [JsonPropertyName("issueStatuses")]
    public List<CabiFacetEntry> IssueStatuses { get; init; } = [];

    [JsonPropertyName("reasons")]
    public List<CabiFacetEntry> Reasons { get; init; } = [];

    [JsonPropertyName("reviewRequestTypes")]
    public List<CabiFacetEntry> ReviewRequestTypes { get; init; } = [];

    [JsonPropertyName("accounts")]
    public List<CabiFacetEntry> Accounts { get; init; } = [];

    [JsonPropertyName("categories")]
    public List<CabiFacetEntry> Categories { get; init; } = [];

    [JsonPropertyName("forges")]
    public List<CabiFacetEntry> Forges { get; init; } = [];

    [JsonPropertyName("sourceCategories")]
    public List<CabiFacetEntry> SourceCategories { get; init; } = [];

    [JsonPropertyName("urgencies")]
    public List<CabiFacetEntry> Urgencies { get; init; } = [];
}

/* ---- Notification Action & Delivery Planning Payloads ---- */

public sealed record NotificationIdsRequest
{
    [JsonPropertyName("accountId")]
    public required string AccountId { get; init; }

    [JsonPropertyName("notificationIds")]
    public required IReadOnlyList<string> NotificationIds { get; init; }
}

public sealed record MarkRepositoryRequest
{
    [JsonPropertyName("accountId")]
    public required string AccountId { get; init; }

    [JsonPropertyName("repositoryFullName")]
    public required string RepositoryFullName { get; init; }

    [JsonPropertyName("asDone")]
    public bool AsDone { get; init; }
}

public sealed record CabiNotificationKey
{
    [JsonPropertyName("accountId")]
    public required string AccountId { get; init; }

    [JsonPropertyName("notificationId")]
    public required string NotificationId { get; init; }
}

public sealed record PlanNotificationDeliveryRequest
{
    [JsonPropertyName("newItems")]
    public IReadOnlyList<CabiNotificationKey> NewItems { get; init; } = [];

    [JsonPropertyName("activeBatchKeys")]
    public IReadOnlyList<string> ActiveBatchKeys { get; init; } = [];

    [JsonPropertyName("removedKeys")]
    public IReadOnlyList<string> RemovedKeys { get; init; } = [];

    [JsonPropertyName("hasRemainingUnread")]
    public bool HasRemainingUnread { get; init; } = true;
}

public sealed record CabiBatchDoneItem
{
    [JsonPropertyName("accountId")]
    public required string AccountId { get; init; }

    [JsonPropertyName("eligibility")]
    public required CabiActionEligibility Eligibility { get; init; }
}

public sealed record CabiBatchDoneSummary
{
    [JsonPropertyName("eligibleCount")]
    public ulong EligibleCount { get; init; }

    [JsonPropertyName("destructiveCount")]
    public ulong DestructiveCount { get; init; }

    [JsonPropertyName("safeCount")]
    public ulong SafeCount { get; init; }

    [JsonPropertyName("distinctDestructiveAccounts")]
    public ulong DistinctDestructiveAccounts { get; init; }

    [JsonPropertyName("dominantSemantics")]
    public string DominantSemantics { get; init; } = "none";

    [JsonPropertyName("isMixedDestructive")]
    public bool IsMixedDestructive { get; init; }

    [JsonPropertyName("requiresConfirmation")]
    public bool RequiresConfirmation { get; init; }
}

public sealed record CabiRelativeTime
{
    [JsonPropertyName("bucket")]
    public string Bucket { get; init; } = "just_now";

    [JsonPropertyName("count")]
    public ulong Count { get; init; }

    [JsonPropertyName("year")]
    public int Year { get; init; }

    [JsonPropertyName("month")]
    public uint Month { get; init; }

    [JsonPropertyName("day")]
    public uint Day { get; init; }
}

public sealed record CabiDateGroup
{
    [JsonPropertyName("bucket")]
    public string Bucket { get; init; } = string.Empty;

    [JsonPropertyName("year")]
    public int Year { get; init; }

    [JsonPropertyName("month")]
    public uint Month { get; init; }

    [JsonPropertyName("day")]
    public uint Day { get; init; }
}

public sealed record CabiRgb
{
    [JsonPropertyName("r")]
    public byte R { get; init; }

    [JsonPropertyName("g")]
    public byte G { get; init; }

    [JsonPropertyName("b")]
    public byte B { get; init; }
}

public sealed record CabiCoalescedBatch
{
    [JsonPropertyName("notificationId")]
    public string NotificationId { get; init; } = string.Empty;

    [JsonPropertyName("count")]
    public ulong Count { get; init; }

    [JsonPropertyName("compositeKeys")]
    public List<string> CompositeKeys { get; init; } = [];
}

public sealed record CabiDeliveryPlan
{
    [JsonPropertyName("individualKeys")]
    public List<string> IndividualKeys { get; init; } = [];

    [JsonPropertyName("summary")]
    public CabiCoalescedBatch? Summary { get; init; }

    [JsonPropertyName("withdrawIds")]
    public List<string> WithdrawIds { get; init; } = [];

    [JsonPropertyName("nextActiveBatchKeys")]
    public List<string> NextActiveBatchKeys { get; init; } = [];
}
