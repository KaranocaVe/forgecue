using System.Text.Json.Serialization;

namespace ForgeCue.Core;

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

    [JsonPropertyName("isDestructiveDone")]
    public bool IsDestructiveDone { get; init; }

    [JsonPropertyName("isSafeForAutoDone")]
    public bool IsSafeForAutoDone { get; init; }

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

    [JsonPropertyName("isDestructiveDone")]
    public bool IsDestructiveDone { get; init; }

    [JsonPropertyName("isSafeForAutoDone")]
    public bool IsSafeForAutoDone { get; init; }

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

    [JsonPropertyName("displayHandle")]
    public string DisplayHandle { get; init; } = string.Empty;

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

/* ---- Account & Authentication Request Payloads ---- */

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
