using System.Text.Json;
using System.Text.Json.Serialization;

namespace ForgeCue.Core;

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

    [JsonPropertyName("globalError")]
    public CabiErrorInfo? GlobalError { get; init; }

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
