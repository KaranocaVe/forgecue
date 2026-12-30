namespace ForgeCue.Core;

/// <summary>
/// Maps structured Rust Core <c>ErrorKind</c> slugs to Windows MRT resource keys across all
/// supported locales so raw English diagnostic strings are never dumped directly into UI banners.
/// </summary>
public static class ErrorKindLocalization
{
    public const string BadCredentialsKey = "Error_BadCredentials";
    public const string MissingScopesKey = "Error_MissingScopes";
    public const string SsoRequiredKey = "Error_SsoRequired";
    public const string IpAllowlistKey = "Error_IpAllowlist";
    public const string ActionForbiddenKey = "Error_ActionForbidden";
    public const string RateLimitedKey = "Error_RateLimited";
    public const string RateLimitedRetryKey = "Error_RateLimitedRetry";
    public const string NetworkKey = "Error_Network";
    public const string OfflineKey = "Error_Offline";
    public const string TimeoutKey = "Error_Timeout";
    public const string ServerErrorKey = "Error_ServerError";
    public const string NotFoundKey = "Error_NotFound";
    public const string ValidationKey = "Error_Validation";
    public const string StorageKey = "Error_Storage";
    public const string CredentialStoreKey = "Error_CredentialStore";
    public const string ConfigKey = "Error_Config";
    public const string ConfigReadOnlyKey = "Error_ConfigReadOnly";
    public const string NotRunningKey = "Error_NotRunning";
    public const string CancelledKey = "Error_Cancelled";
    public const string UnsupportedKey = "Error_Unsupported";
    public const string UnknownKey = "Error_Unknown";

    /// <summary>
    /// All localized error resource keys expected to exist across every <c>Resources.resw</c> catalog.
    /// </summary>
    public static IReadOnlyList<string> AllResourceKeys { get; } =
    [
        BadCredentialsKey,
        MissingScopesKey,
        SsoRequiredKey,
        IpAllowlistKey,
        ActionForbiddenKey,
        RateLimitedKey,
        RateLimitedRetryKey,
        NetworkKey,
        OfflineKey,
        TimeoutKey,
        ServerErrorKey,
        NotFoundKey,
        ValidationKey,
        StorageKey,
        CredentialStoreKey,
        ConfigKey,
        ConfigReadOnlyKey,
        NotRunningKey,
        CancelledKey,
        UnsupportedKey,
        UnknownKey,
    ];

    public static string ResolveResourceKey(
        string? kind,
        bool ssoRequired = false,
        ushort? httpStatus = null)
    {
        if (ssoRequired)
        {
            return SsoRequiredKey;
        }

        string normalized = (kind ?? string.Empty).Trim().ToLowerInvariant();
        if (normalized == "network" && httpStatus is >= 500)
        {
            return ServerErrorKey;
        }

        return normalized switch
        {
            "bad_credentials" => BadCredentialsKey,
            "missing_scopes" => MissingScopesKey,
            "sso_required" => SsoRequiredKey,
            "ip_allowlist" => IpAllowlistKey,
            "action_forbidden" => ActionForbiddenKey,
            "rate_limited" => RateLimitedKey,
            "network" => NetworkKey,
            "offline" => OfflineKey,
            "timeout" => TimeoutKey,
            "server_error" => ServerErrorKey,
            "not_found" => NotFoundKey,
            "validation" or "invalid_input" => ValidationKey,
            "storage" or "persistence" => StorageKey,
            "credential_store" or "credential_store_unavailable" => CredentialStoreKey,
            "config" or "config_invalid" => ConfigKey,
            "config_read_only" => ConfigReadOnlyKey,
            "not_running" => NotRunningKey,
            "cancelled" => CancelledKey,
            "unsupported" or "unsupported_capability" => UnsupportedKey,
            _ => UnknownKey,
        };
    }

    public static string FormatLocalizedError(
        CabiErrorInfo error,
        Func<string, string> localizeKey,
        Func<string, object[], string>? formatKey = null)
    {
        ArgumentNullException.ThrowIfNull(error);
        ArgumentNullException.ThrowIfNull(localizeKey);

        string key = ResolveResourceKey(error.Kind, error.SsoRequired, error.HttpStatus);
        if (string.Equals(key, RateLimitedKey, StringComparison.Ordinal) &&
            error.RetryAfterSecs is > 0 &&
            formatKey is not null)
        {
            return formatKey(RateLimitedRetryKey, [error.RetryAfterSecs.Value]);
        }

        return localizeKey(key);
    }

    public static string FormatLocalizedException(
        Exception ex,
        Func<string, string> localizeKey,
        Func<string, object[], string>? formatKey = null)
    {
        ArgumentNullException.ThrowIfNull(ex);
        ArgumentNullException.ThrowIfNull(localizeKey);

        if (ex is ForgeCueException fex)
        {
            string key = ResolveResourceKey(fex.Kind, fex.SsoRequired, fex.HttpStatus);
            if (string.Equals(key, RateLimitedKey, StringComparison.Ordinal) &&
                fex.RetryAfterSecs is > 0 &&
                formatKey is not null)
            {
                return formatKey(RateLimitedRetryKey, [fex.RetryAfterSecs.Value]);
            }

            return localizeKey(key);
        }

        if (ex is OperationCanceledException)
        {
            return localizeKey(CancelledKey);
        }

        return localizeKey(UnknownKey);
    }
}
