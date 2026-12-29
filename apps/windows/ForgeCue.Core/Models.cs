using System.Text.Json;
using System.Text.Json.Serialization;

namespace ForgeCue.Core;

public static class ForgeCueJson
{
    public static readonly JsonSerializerOptions ReadOptions = new(JsonSerializerDefaults.Web)
    {
        PropertyNameCaseInsensitive = true,
    };

    public static readonly JsonSerializerOptions WriteOptions = new(JsonSerializerDefaults.Web)
    {
        DefaultIgnoreCondition = JsonIgnoreCondition.WhenWritingNull,
    };
}

public sealed record CabiLanguageDescriptor
{
    [JsonPropertyName("code")]
    public string Code { get; init; } = string.Empty;

    [JsonPropertyName("nativeName")]
    public string NativeName { get; init; } = string.Empty;

    [JsonPropertyName("englishName")]
    public string EnglishName { get; init; } = string.Empty;

    [JsonPropertyName("posixLocale")]
    public string PosixLocale { get; init; } = string.Empty;

    [JsonPropertyName("windowsTag")]
    public string WindowsTag { get; init; } = string.Empty;

    [JsonPropertyName("isRtl")]
    public bool IsRtl { get; init; }
}

public sealed record CabiEngineConfig
{
    [JsonPropertyName("storageDir")]
    public string? StorageDir { get; init; }

    [JsonPropertyName("configPath")]
    public string? ConfigPath { get; init; }

    [JsonPropertyName("inMemoryStorage")]
    public bool InMemoryStorage { get; init; }

    [JsonPropertyName("inMemoryCredentials")]
    public bool InMemoryCredentials { get; init; }

    [JsonPropertyName("enableBackgroundScheduler")]
    public bool EnableBackgroundScheduler { get; init; } = true;

    [JsonPropertyName("githubApiBaseOverride")]
    [JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)]
    public string? GithubApiBaseOverride { get; init; }
}

public sealed record CabiError
{
    [JsonPropertyName("code")]
    public string Code { get; init; } = "core";

    [JsonPropertyName("kind")]
    public string Kind { get; init; } = "unknown";

    [JsonPropertyName("message")]
    public string Message { get; init; } = string.Empty;

    [JsonPropertyName("httpStatus")]
    public ushort? HttpStatus { get; init; }

    [JsonPropertyName("retryAfterSecs")]
    public ulong? RetryAfterSecs { get; init; }

    [JsonPropertyName("ssoRequired")]
    public bool SsoRequired { get; init; }
}

public sealed record CabiErrorInfo
{
    [JsonPropertyName("kind")]
    public string Kind { get; init; } = "unknown";

    [JsonPropertyName("message")]
    public string Message { get; init; } = string.Empty;

    [JsonPropertyName("httpStatus")]
    public ushort? HttpStatus { get; init; }

    [JsonPropertyName("retryAfterSecs")]
    public ulong? RetryAfterSecs { get; init; }

    [JsonPropertyName("ssoRequired")]
    public bool SsoRequired { get; init; }
}

public sealed record CabiConfigStatus
{
    [JsonPropertyName("path")]
    public string Path { get; init; } = string.Empty;

    [JsonPropertyName("valid")]
    public bool Valid { get; init; }

    [JsonPropertyName("readOnly")]
    public bool ReadOnly { get; init; }

    [JsonPropertyName("newerSchema")]
    public bool NewerSchema { get; init; }

    [JsonPropertyName("error")]
    public string? Error { get; init; }
}

public sealed record CabiConfigCheckReport
{
    [JsonPropertyName("path")]
    public string Path { get; init; } = string.Empty;

    [JsonPropertyName("valid")]
    public bool Valid { get; init; }

    [JsonPropertyName("readOnly")]
    public bool ReadOnly { get; init; }

    [JsonPropertyName("newerSchema")]
    public bool NewerSchema { get; init; }

    [JsonPropertyName("error")]
    public string? Error { get; init; }

    [JsonPropertyName("detail")]
    public string? Detail { get; init; }
}

public sealed record CabiProviderDescriptor
{
    [JsonPropertyName("id")]
    public string Id { get; init; } = string.Empty;

    [JsonPropertyName("displayName")]
    public string DisplayName { get; init; } = string.Empty;

    [JsonPropertyName("category")]
    public string Category { get; init; } = string.Empty;

    [JsonPropertyName("categoryDisplayName")]
    public string CategoryDisplayName { get; init; } = string.Empty;

    [JsonPropertyName("readStateOwnership")]
    public string ReadStateOwnership { get; init; } = "server";

    [JsonPropertyName("credentialRequirement")]
    public string CredentialRequirement { get; init; } = "token_required";

    [JsonPropertyName("defaultHostname")]
    public string? DefaultHostname { get; init; }

    [JsonPropertyName("hostnamePlaceholder")]
    public string HostnamePlaceholder { get; init; } = string.Empty;

    [JsonPropertyName("hostnameEditable")]
    public bool HostnameEditable { get; init; }

    [JsonPropertyName("supportsDeviceFlow")]
    public bool SupportsDeviceFlow { get; init; }

    [JsonPropertyName("supportsCliAuth")]
    public bool SupportsCliAuth { get; init; }

    [JsonPropertyName("supportsMarkAsDone")]
    public bool SupportsMarkAsDone { get; init; }

    [JsonPropertyName("doneSemantics")]
    public string DoneSemantics { get; init; } = "none";

    [JsonPropertyName("supportsRemoteResolve")]
    public bool SupportsRemoteResolve { get; init; }

    [JsonPropertyName("supportsUnsubscribe")]
    public bool SupportsUnsubscribe { get; init; }

    [JsonPropertyName("identifierPrefix")]
    public string? IdentifierPrefix { get; init; }
}

public sealed record CabiCapabilities
{
    [JsonPropertyName("readStateOwnership")]
    public string ReadStateOwnership { get; init; } = "server";

    [JsonPropertyName("markAsDone")]
    public bool MarkAsDone { get; init; }

    [JsonPropertyName("doneSemantics")]
    public string DoneSemantics { get; init; } = "none";

    [JsonPropertyName("remoteResolve")]
    public bool RemoteResolve { get; init; }

    [JsonPropertyName("unsubscribeThread")]
    public bool UnsubscribeThread { get; init; }

    [JsonPropertyName("detailedEnrichment")]
    public bool DetailedEnrichment { get; init; }

    [JsonPropertyName("participatingFilter")]
    public bool ParticipatingFilter { get; init; }

    [JsonPropertyName("oauthScopes")]
    public bool OAuthScopes { get; init; }

    [JsonPropertyName("deviceFlowAuth")]
    public bool DeviceFlowAuth { get; init; }

    [JsonPropertyName("cliAuth")]
    public bool CliAuth { get; init; }
}

public sealed record CabiScopeStatus
{
    [JsonPropertyName("applicable")]
    public bool Applicable { get; init; }

    [JsonPropertyName("hasRequired")]
    public bool HasRequired { get; init; }

    [JsonPropertyName("hasRecommended")]
    public bool HasRecommended { get; init; }

    [JsonPropertyName("hasAlternate")]
    public bool HasAlternate { get; init; }

    [JsonPropertyName("externallyManagedCli")]
    public bool ExternallyManagedCli { get; init; }

    [JsonPropertyName("granted")]
    public List<string> Granted { get; init; } = [];

    [JsonPropertyName("missingRequired")]
    public List<string> MissingRequired { get; init; } = [];

    [JsonPropertyName("missingRecommended")]
    public List<string> MissingRecommended { get; init; } = [];
}

public sealed record CabiAccountWebUrls
{
    [JsonPropertyName("profile")]
    public string? Profile { get; init; }

    [JsonPropertyName("settings")]
    public string? Settings { get; init; }

    [JsonPropertyName("issues")]
    public string? Issues { get; init; }

    [JsonPropertyName("pullRequests")]
    public string? PullRequests { get; init; }

    [JsonPropertyName("notifications")]
    public string? Notifications { get; init; }

    [JsonPropertyName("patSettings")]
    public string? PatSettings { get; init; }
}

public sealed record CabiAccount
{
    [JsonPropertyName("id")]
    public string Id { get; init; } = string.Empty;

    [JsonPropertyName("forge")]
    public string Forge { get; init; } = string.Empty;

    [JsonPropertyName("method")]
    public string Method { get; init; } = string.Empty;

    [JsonPropertyName("methodCompact")]
    public string MethodCompact { get; init; } = string.Empty;

    [JsonPropertyName("methodSlug")]
    public string MethodSlug { get; init; } = string.Empty;

    [JsonPropertyName("platform")]
    public string Platform { get; init; } = string.Empty;

    [JsonPropertyName("hostname")]
    public string Hostname { get; init; } = string.Empty;

    [JsonPropertyName("version")]
    public string? Version { get; init; }

    [JsonPropertyName("userId")]
    public string UserId { get; init; } = string.Empty;

    [JsonPropertyName("login")]
    public string Login { get; init; } = string.Empty;

    [JsonPropertyName("displayName")]
    public string? DisplayName { get; init; }

    [JsonPropertyName("avatarUrl")]
    public string? AvatarUrl { get; init; }

    [JsonPropertyName("scopes")]
    public List<string> Scopes { get; init; } = [];

    [JsonPropertyName("isPrimary")]
    public bool IsPrimary { get; init; }

    [JsonPropertyName("includeInBadge")]
    public bool IncludeInBadge { get; init; }

    [JsonPropertyName("notifyOs")]
    public bool NotifyOs { get; init; }

    [JsonPropertyName("minNotifyUrgency")]
    public string? MinNotifyUrgency { get; init; }

    [JsonPropertyName("capabilities")]
    public CabiCapabilities Capabilities { get; init; } = new();

    [JsonPropertyName("scopeStatus")]
    public CabiScopeStatus ScopeStatus { get; init; } = new();
}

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

    [JsonPropertyName("actorLogin")]
    public string? ActorLogin { get; init; }

    [JsonPropertyName("actorName")]
    public string? ActorName { get; init; }

    [JsonPropertyName("actorAvatarUrl")]
    public string? ActorAvatarUrl { get; init; }

    [JsonPropertyName("actorIsBot")]
    public bool ActorIsBot { get; init; }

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

public sealed record CabiStateSnapshot
{
    [JsonPropertyName("revision")]
    public ulong Revision { get; init; }

    [JsonPropertyName("status")]
    public string Status { get; init; } = "idle";

    [JsonPropertyName("isOnline")]
    public bool IsOnline { get; init; }

    [JsonPropertyName("isPaused")]
    public bool IsPaused { get; init; }

    [JsonPropertyName("isRecovering")]
    public bool IsRecovering { get; init; }

    [JsonPropertyName("globalError")]
    public CabiErrorInfo? GlobalError { get; init; }

    [JsonPropertyName("accounts")]
    public List<CabiAccount> Accounts { get; init; } = [];

    [JsonPropertyName("accountNotifications")]
    public List<CabiAccountNotifications> AccountNotifications { get; init; } = [];

    [JsonPropertyName("totalCount")]
    public ulong TotalCount { get; init; }

    [JsonPropertyName("unreadCount")]
    public ulong UnreadCount { get; init; }

    [JsonPropertyName("badgeCount")]
    public ulong BadgeCount { get; init; }

    [JsonPropertyName("urgentUnreadCount")]
    public ulong UrgentUnreadCount { get; init; }

    [JsonPropertyName("failedAccountCount")]
    public ulong FailedAccountCount { get; init; }

    [JsonPropertyName("perAccountUnread")]
    public List<CabiFacetEntry> PerAccountUnread { get; init; } = [];

    [JsonPropertyName("actionFailures")]
    public List<CabiActionFailure> ActionFailures { get; init; } = [];

    [JsonPropertyName("configStatus")]
    public CabiConfigStatus ConfigStatus { get; init; } = new();

    [JsonPropertyName("lastSyncAtIso")]
    public string? LastSyncAtIso { get; init; }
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

public sealed record CabiDeviceFlowInfo
{
    [JsonPropertyName("hostname")]
    public string Hostname { get; init; } = string.Empty;

    [JsonPropertyName("clientId")]
    public string ClientId { get; init; } = string.Empty;

    [JsonPropertyName("userCode")]
    public string UserCode { get; init; } = string.Empty;

    [JsonPropertyName("verificationUri")]
    public string VerificationUri { get; init; } = string.Empty;

    [JsonPropertyName("intervalSecs")]
    public ulong IntervalSecs { get; init; }

    [JsonPropertyName("expiresAtIso")]
    public string ExpiresAtIso { get; init; } = string.Empty;
}

public sealed record CabiDeviceFlowPollResult
{
    [JsonPropertyName("authorized")]
    public bool Authorized { get; init; }

    [JsonPropertyName("nextIntervalSecs")]
    public ulong NextIntervalSecs { get; init; }

    [JsonPropertyName("account")]
    public CabiAccount? Account { get; init; }
}

public sealed record CabiGhCliAccount
{
    [JsonPropertyName("kind")]
    public string Kind { get; init; } = string.Empty;

    [JsonPropertyName("login")]
    public string? Login { get; init; }

    [JsonPropertyName("active")]
    public bool Active { get; init; }

    [JsonPropertyName("tokenSource")]
    public string? TokenSource { get; init; }
}

public sealed record CabiSyncProgress
{
    [JsonPropertyName("inProgress")]
    public bool InProgress { get; init; }

    [JsonPropertyName("completedAccounts")]
    public ulong CompletedAccounts { get; init; }

    [JsonPropertyName("totalAccounts")]
    public ulong TotalAccounts { get; init; }
}

public sealed record CabiStateEvent
{
    [JsonPropertyName("type")]
    public string Type { get; init; } = string.Empty;

    [JsonPropertyName("revision")]
    public ulong Revision { get; init; }

    [JsonPropertyName("status")]
    public JsonElement? RawStatus { get; init; }

    [JsonPropertyName("isOnline")]
    public bool? IsOnline { get; init; }

    [JsonPropertyName("isPaused")]
    public bool? IsPaused { get; init; }

    [JsonPropertyName("accountIds")]
    public List<string>? AccountIds { get; init; }

    [JsonPropertyName("accountId")]
    public string? AccountId { get; init; }

    [JsonPropertyName("totalCount")]
    public ulong? TotalCount { get; init; }

    [JsonPropertyName("unreadCount")]
    public ulong? UnreadCount { get; init; }

    [JsonPropertyName("notifications")]
    public List<CabiNotification>? Notifications { get; init; }

    [JsonPropertyName("compositeKeys")]
    public List<string>? CompositeKeys { get; init; }

    [JsonPropertyName("failure")]
    public CabiActionFailure? Failure { get; init; }

    [JsonIgnore]
    public string? StatusSlug =>
        RawStatus is { ValueKind: JsonValueKind.String } el ? el.GetString() : null;

    [JsonIgnore]
    public CabiConfigStatus? ConfigStatus =>
        RawStatus is { ValueKind: JsonValueKind.Object } el
            ? el.Deserialize<CabiConfigStatus>(ForgeCueJson.ReadOptions)
            : null;
}

/* ---- Request Payloads ---- */

public sealed record AddAccountPatRequest
{
    [JsonPropertyName("forge")]
    public required string Forge { get; init; }

    [JsonPropertyName("hostname")]
    public required string Hostname { get; init; }

    [JsonPropertyName("token")]
    public required string Token { get; init; }

    [JsonPropertyName("username")]
    public string? Username { get; init; }
}

public sealed record AddAccountPublicRequest
{
    [JsonPropertyName("forge")]
    public required string Forge { get; init; }

    [JsonPropertyName("hostname")]
    public required string Hostname { get; init; }
}

public sealed record StartDeviceFlowRequest
{
    [JsonPropertyName("hostname")]
    public required string Hostname { get; init; }

    [JsonPropertyName("clientId")]
    public required string ClientId { get; init; }

    [JsonPropertyName("fullScopes")]
    public bool FullScopes { get; init; } = true;
}

public sealed record AddAccountGhCliRequest
{
    [JsonPropertyName("hostname")]
    public required string Hostname { get; init; }

    [JsonPropertyName("identityKind")]
    public string? IdentityKind { get; init; }

    [JsonPropertyName("cliLogin")]
    public string? CliLogin { get; init; }
}

public sealed record SetDeliveryPolicyRequest
{
    [JsonPropertyName("accountId")]
    public required string AccountId { get; init; }

    [JsonPropertyName("includeInBadge")]
    public bool IncludeInBadge { get; init; } = true;

    [JsonPropertyName("notifyOs")]
    public bool NotifyOs { get; init; } = true;

    [JsonPropertyName("minNotifyUrgency")]
    public string? MinNotifyUrgency { get; init; }
}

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

/* ---- Portable Configuration Document (`config.json`) ---- */

public sealed class ForgeCueConfigDocument
{
    [JsonPropertyName("$schema")]
    public string? Schema { get; set; }

    [JsonPropertyName("schemaVersion")]
    public uint SchemaVersion { get; set; } = 1;

    [JsonPropertyName("settings")]
    public CrossPlatformSettingsDto Settings { get; set; } = new();

    [JsonPropertyName("ui")]
    public UiPreferencesDto Ui { get; set; } = new();

    [JsonPropertyName("platform")]
    public PlatformSettingsDto Platform { get; set; } = new();

    [JsonPropertyName("filters")]
    public PortableFiltersDto Filters { get; set; } = new();

    [JsonExtensionData]
    public Dictionary<string, JsonElement>? ExtensionData { get; set; }
}

public sealed class CrossPlatformSettingsDto
{
    [JsonPropertyName("fetchIntervalMs")]
    public ulong FetchIntervalMs { get; set; } = 60_000;

    [JsonPropertyName("fetchAllNotifications")]
    public bool FetchAllNotifications { get; set; } = true;

    [JsonPropertyName("detailedNotifications")]
    public bool DetailedNotifications { get; set; } = true;

    [JsonPropertyName("participating")]
    public bool Participating { get; set; }

    [JsonPropertyName("fetchReadNotifications")]
    public bool FetchReadNotifications { get; set; }

    [JsonPropertyName("markAsDoneOnOpen")]
    public bool MarkAsDoneOnOpen { get; set; }

    [JsonPropertyName("markAsDoneOnUnsubscribe")]
    public bool MarkAsDoneOnUnsubscribe { get; set; }

    [JsonPropertyName("delayNotificationState")]
    public bool DelayNotificationState { get; set; }

    [JsonPropertyName("maxConcurrentRequests")]
    public int MaxConcurrentRequests { get; set; } = 6;

    [JsonPropertyName("maxPagesPerSync")]
    public uint MaxPagesPerSync { get; set; } = 20;

    [JsonExtensionData]
    public Dictionary<string, JsonElement>? ExtensionData { get; set; }
}

public sealed class UiPreferencesDto
{
    [JsonPropertyName("language")]
    public string? Language { get; set; }

    [JsonPropertyName("designLanguage")]
    public string DesignLanguage { get; set; } = "glass";

    [JsonPropertyName("theme")]
    public string Theme { get; set; } = "SYSTEM";

    [JsonPropertyName("increaseContrast")]
    public bool IncreaseContrast { get; set; }

    [JsonPropertyName("showStatusIconColors")]
    public bool ShowStatusIconColors { get; set; } = true;

    [JsonPropertyName("zoomPercentage")]
    public byte ZoomPercentage { get; set; } = 100;

    [JsonPropertyName("showAccountHeader")]
    public bool ShowAccountHeader { get; set; }

    [JsonPropertyName("wrapNotificationTitle")]
    public bool WrapNotificationTitle { get; set; }

    [JsonPropertyName("groupBy")]
    public string GroupBy { get; set; } = "REPOSITORY";

    [JsonPropertyName("stickyRepositoryHeaders")]
    public bool StickyRepositoryHeaders { get; set; } = true;

    [JsonPropertyName("showPills")]
    public bool ShowPills { get; set; } = true;

    [JsonPropertyName("showNumber")]
    public bool ShowNumber { get; set; } = true;

    [JsonExtensionData]
    public Dictionary<string, JsonElement>? ExtensionData { get; set; }
}

public sealed class PlatformSettingsDto
{
    [JsonPropertyName("showNotifications")]
    public bool ShowNotifications { get; set; } = true;

    [JsonPropertyName("playSound")]
    public bool PlaySound { get; set; } = true;

    [JsonPropertyName("notificationVolume")]
    public byte NotificationVolume { get; set; } = 20;

    [JsonPropertyName("showNotificationsCountInTray")]
    public bool ShowNotificationsCountInTray { get; set; } = true;

    [JsonPropertyName("useUnreadActiveIcon")]
    public bool UseUnreadActiveIcon { get; set; } = true;

    [JsonPropertyName("trayIconAppearance")]
    public string TrayIconAppearance { get; set; } = "auto";

    [JsonPropertyName("openLinks")]
    public string OpenLinks { get; set; } = "FOREGROUND";

    [JsonPropertyName("keyboardShortcut")]
    public bool KeyboardShortcut { get; set; } = false;

    [JsonPropertyName("openShortcut")]
    public string OpenShortcut { get; set; } = "CommandOrControl+Shift+Alt+G";

    [JsonPropertyName("keepWindowOnBlur")]
    public bool KeepWindowOnBlur { get; set; }

    [JsonPropertyName("automaticUpdates")]
    public string AutomaticUpdates { get; set; } = "default";

    [JsonPropertyName("showUpdateNotifications")]
    public bool ShowUpdateNotifications { get; set; } = true;

    [JsonExtensionData]
    public Dictionary<string, JsonElement>? ExtensionData { get; set; }
}

public sealed class PortableFiltersDto
{
    [JsonPropertyName("includeSearchTokens")]
    public List<string> IncludeSearchTokens { get; set; } = [];

    [JsonPropertyName("excludeSearchTokens")]
    public List<string> ExcludeSearchTokens { get; set; } = [];

    [JsonPropertyName("userTypes")]
    public List<string> UserTypes { get; set; } = [];

    [JsonPropertyName("subjectTypes")]
    public List<string> SubjectTypes { get; set; } = [];

    [JsonPropertyName("states")]
    public List<string> States { get; set; } = [];

    [JsonPropertyName("issueStatuses")]
    public List<string> IssueStatuses { get; set; } = [];

    [JsonPropertyName("reasons")]
    public List<string> Reasons { get; set; } = [];

    [JsonPropertyName("reviewRequestTypes")]
    public List<string> ReviewRequestTypes { get; set; } = [];

    [JsonPropertyName("forges")]
    public List<string> Forges { get; set; } = [];

    [JsonPropertyName("sourceCategories")]
    public List<string> SourceCategories { get; set; } = [];

    [JsonPropertyName("urgencies")]
    public List<string> Urgencies { get; set; } = [];

    [JsonPropertyName("hideBots")]
    public bool HideBots { get; set; }

    [JsonExtensionData]
    public Dictionary<string, JsonElement>? ExtensionData { get; set; }
}
