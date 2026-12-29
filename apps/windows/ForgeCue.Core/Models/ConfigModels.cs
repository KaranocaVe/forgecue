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

    /// <summary>
    /// Preserves explicit <see langword="null"/> values required by RFC 7396 JSON Merge Patch
    /// (e.g. clearing <c>ui.language</c> back to system default).
    /// </summary>
    public static readonly JsonSerializerOptions PatchWriteOptions = new(JsonSerializerDefaults.Web);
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

public sealed record CabiShortcut
{
    [JsonPropertyName("canonical")]
    public string Canonical { get; init; } = string.Empty;

    [JsonPropertyName("hasCommandOrControl")]
    public bool HasCommandOrControl { get; init; }

    [JsonPropertyName("hasControl")]
    public bool HasControl { get; init; }

    [JsonPropertyName("hasShift")]
    public bool HasShift { get; init; }

    [JsonPropertyName("hasAlt")]
    public bool HasAlt { get; init; }

    [JsonPropertyName("key")]
    public string Key { get; init; } = string.Empty;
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
