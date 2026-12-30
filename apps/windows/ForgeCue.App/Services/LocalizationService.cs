using System.Globalization;
using System.Xml.Linq;
using ForgeCue.Core;
using Microsoft.Windows.ApplicationModel.Resources;
using Windows.System.UserProfile;

namespace ForgeCue.App.Services;

/// <summary>
/// Native Windows 11 MRT Core localization service backed by
/// <see cref="ResourceManager"/> (<c>resources.pri</c> compiled from
/// <c>Strings/&lt;bcp47&gt;/Resources.resw</c>) with per-language <see cref="ResourceContext"/>
/// switching, Rust Core canonical language resolution, and deterministic override support.
/// </summary>
public sealed class LocalizationService : ITextLocalizer
{
    private const string DefaultLanguageCode = "en";
    private const string DefaultWindowsTag = "en-US";

    private static readonly IReadOnlyList<CabiLanguageDescriptor> FallbackLanguages =
    [
        new CabiLanguageDescriptor
        {
            Code = DefaultLanguageCode,
            NativeName = "English",
            EnglishName = "English",
            PosixLocale = "en",
            WindowsTag = DefaultWindowsTag,
            IsRtl = false,
        },
    ];

    private readonly object _gate = new();
    private readonly ResourceManager? _resourceManager;
    private readonly string _resourcePrefix;
    private readonly ResourceContext? _fallbackContext;
    private readonly Dictionary<string, ResourceContext> _contexts = new(StringComparer.OrdinalIgnoreCase);
    private readonly Dictionary<string, IReadOnlyDictionary<string, string>> _reswFallbackCache = new(StringComparer.OrdinalIgnoreCase);

    private string _activeLanguage = DefaultLanguageCode;
    private string _activeWindowsTag = DefaultWindowsTag;
    private CultureInfo _activeCulture = CultureInfo.GetCultureInfo(DefaultWindowsTag);
    private ResourceContext? _activeContext;
    private string? _lockedLanguage;

    /// <summary>
    /// Canonical metadata descriptors for all UI languages supported by ForgeCue Core.
    /// </summary>
    public static IReadOnlyList<CabiLanguageDescriptor> SupportedLanguages
    {
        get
        {
            try
            {
                IReadOnlyList<CabiLanguageDescriptor> languages = ForgeCueClient.SupportedLanguages;
                if (languages.Count > 0)
                {
                    return languages;
                }
            }
            catch
            {
                // Fall back to minimal en-US descriptor if native library is unavailable.
            }

            return FallbackLanguages;
        }
    }

    public string ActiveLanguage
    {
        get
        {
            lock (_gate)
            {
                return _activeLanguage;
            }
        }
    }

    public string ActiveLanguageCode => ActiveLanguage;

    public string ActiveWindowsTag
    {
        get
        {
            lock (_gate)
            {
                return _activeWindowsTag;
            }
        }
    }

    public CultureInfo Culture
    {
        get
        {
            lock (_gate)
            {
                return _activeCulture;
            }
        }
    }

    /// <summary>
    /// True when the active language uses a compact East Asian script (<c>zh-Hans</c>,
    /// <c>zh-Hant</c>, <c>ja</c>, <c>ko</c>) where narrower specification label columns fit naturally.
    /// </summary>
    public bool IsCompactScript
    {
        get
        {
            lock (_gate)
            {
                return _activeLanguage is "zh-Hans" or "zh-Hant" or "ja" or "ko";
            }
        }
    }

    public LocalizationService()
    {
        (_resourceManager, _resourcePrefix) = TryInitializeResourceManager();
        if (_resourceManager is not null)
        {
            _fallbackContext = CreateLanguageContext(_resourceManager, DefaultWindowsTag);
            _contexts[DefaultWindowsTag] = _fallbackContext;
        }

        string initialLanguage = ResolveCanonicalLanguage(preference: null);
        ApplyActiveLanguageLocked(initialLanguage);
    }

    /// <summary>
    /// Locks an explicit override language (used by <c>--screenshot-demo</c>) so subsequent
    /// config syncs with <c>Config.Ui.Language == null</c> never revert to the host OS locale.
    /// </summary>
    public void SetLockedLanguage(string? languageCode)
    {
        lock (_gate)
        {
            _lockedLanguage = string.IsNullOrWhiteSpace(languageCode)
                ? null
                : ResolveCanonicalLanguage(languageCode);

            if (_lockedLanguage is not null)
            {
                ApplyActiveLanguageLocked(_lockedLanguage);
            }
        }
    }

    public void SetLanguage(string? languageCode)
    {
        lock (_gate)
        {
            if (_lockedLanguage is not null)
            {
                ApplyActiveLanguageLocked(_lockedLanguage);
                return;
            }

            string resolved = ResolveCanonicalLanguage(languageCode);
            ApplyActiveLanguageLocked(resolved);
        }
    }

    public string Get(string key)
    {
        if (string.IsNullOrEmpty(key))
        {
            return string.Empty;
        }

        return TryGet(key) ?? key;
    }

    public string Format(string key, params object[] args)
    {
        return string.Format(Culture, Get(key), args);
    }

    /// <summary>
    /// Formats a CLDR-pluralized resource string using Rust Core's canonical cardinal plural
    /// rules (<c>_One</c>, <c>_Few</c>, <c>_Many</c>, <c>_Other</c> with fallback to <c>_Other</c>).
    /// </summary>
    public string GetPlural(string baseKey, long count, params object[] args)
    {
        ulong absCount = count == long.MinValue
            ? (ulong)long.MaxValue + 1UL
            : (ulong)Math.Abs(count);
        return GetPlural(baseKey, absCount, args);
    }

    /// <summary>
    /// Formats a CLDR-pluralized resource string for an unsigned count using Rust Core's
    /// canonical cardinal plural rules.
    /// </summary>
    public string GetPlural(string baseKey, ulong count, params object[] args)
    {
        if (string.IsNullOrEmpty(baseKey))
        {
            return string.Empty;
        }

        string category = ResolvePluralCategory(ActiveLanguageCode, count);
        string suffix = category switch
        {
            "one" => "_One",
            "few" => "_Few",
            "many" => "_Many",
            _ => "_Other",
        };

        string template = TryGet(baseKey + suffix)
            ?? TryGet(baseKey + "_Other")
            ?? Get(baseKey);

        return args.Length == 0
            ? template
            : string.Format(Culture, template, args);
    }

    private string? TryGet(string key)
    {
        if (string.IsNullOrEmpty(key))
        {
            return null;
        }

        string windowsTag;
        ResourceContext? activeContext;
        lock (_gate)
        {
            windowsTag = _activeWindowsTag;
            activeContext = _activeContext;
        }

        if (_resourceManager is not null && activeContext is not null)
        {
            if (TryGetMrtString(_resourceManager, _resourcePrefix + key, activeContext, out string? value) &&
                value is not null)
            {
                return value;
            }

            if (!string.Equals(windowsTag, DefaultWindowsTag, StringComparison.OrdinalIgnoreCase) &&
                _fallbackContext is not null &&
                TryGetMrtString(_resourceManager, _resourcePrefix + key, _fallbackContext, out string? fallbackValue) &&
                fallbackValue is not null)
            {
                return fallbackValue;
            }
        }

        // Defense-in-depth XML .resw fallback only if MRT ResourceManager could not be initialized.
        if (_resourceManager is null)
        {
            IReadOnlyDictionary<string, string> activeTable = GetReswFallbackTable(windowsTag);
            if (activeTable.TryGetValue(key, out string? xmlValue) && !string.IsNullOrEmpty(xmlValue))
            {
                return xmlValue;
            }

            if (!string.Equals(windowsTag, DefaultWindowsTag, StringComparison.OrdinalIgnoreCase))
            {
                IReadOnlyDictionary<string, string> enTable = GetReswFallbackTable(DefaultWindowsTag);
                if (enTable.TryGetValue(key, out string? enXmlValue) && !string.IsNullOrEmpty(enXmlValue))
                {
                    return enXmlValue;
                }
            }
        }

        return null;
    }

    private static string ResolvePluralCategory(string languageCode, ulong count)
    {
        try
        {
            string category = ForgeCueClient.PluralCategory(languageCode, count);
            if (!string.IsNullOrWhiteSpace(category))
            {
                return category;
            }
        }
        catch
        {
            // Fall back safely to English cardinal rule if native library is unavailable.
        }

        return count == 1 ? "one" : "other";
    }

    private void ApplyActiveLanguageLocked(string canonicalCode)
    {
        string windowsTag = ResolveWindowsTag(canonicalCode);
        _activeLanguage = canonicalCode;
        _activeWindowsTag = windowsTag;
        _activeCulture = ResolveCultureInfo(windowsTag);

        if (_resourceManager is not null)
        {
            if (!_contexts.TryGetValue(windowsTag, out ResourceContext? ctx))
            {
                ctx = CreateLanguageContext(_resourceManager, windowsTag);
                _contexts[windowsTag] = ctx;
            }
            _activeContext = ctx;
        }
    }

    private static string ResolveCanonicalLanguage(string? preference)
    {
        try
        {
            IReadOnlyList<string> systemLocales = GetSystemLocales();
            string resolved = ForgeCueClient.ResolveLanguage(preference, systemLocales);
            if (!string.IsNullOrWhiteSpace(resolved))
            {
                return resolved;
            }
        }
        catch
        {
            // Fall back safely to English if native Core call fails.
        }

        return DefaultLanguageCode;
    }

    private static string ResolveWindowsTag(string canonicalCode)
    {
        foreach (CabiLanguageDescriptor lang in SupportedLanguages)
        {
            if (string.Equals(lang.Code, canonicalCode, StringComparison.OrdinalIgnoreCase) &&
                !string.IsNullOrWhiteSpace(lang.WindowsTag))
            {
                return lang.WindowsTag;
            }
        }

        return DefaultWindowsTag;
    }

    private static CultureInfo ResolveCultureInfo(string windowsTag)
    {
        try
        {
            return CultureInfo.GetCultureInfo(windowsTag);
        }
        catch (CultureNotFoundException)
        {
            return CultureInfo.GetCultureInfo(DefaultWindowsTag);
        }
    }

    private static IReadOnlyList<string> GetSystemLocales()
    {
        var locales = new List<string>();
        try
        {
            IReadOnlyList<string>? winLanguages = GlobalizationPreferences.Languages;
            if (winLanguages is not null)
            {
                foreach (string tag in winLanguages)
                {
                    if (!string.IsNullOrWhiteSpace(tag))
                    {
                        locales.Add(tag);
                    }
                }
            }
        }
        catch
        {
            // Fall back to .NET CultureInfo when WinRT GlobalizationPreferences is unavailable.
        }

        string uiName = CultureInfo.CurrentUICulture.Name;
        if (!string.IsNullOrWhiteSpace(uiName) &&
            !locales.Contains(uiName, StringComparer.OrdinalIgnoreCase))
        {
            locales.Add(uiName);
        }

        return locales;
    }

    private static (ResourceManager? Manager, string Prefix) TryInitializeResourceManager()
    {
        try
        {
            var defaultManager = new ResourceManager();
            if (TryDetectResourcePrefix(defaultManager, out string detectedPrefix))
            {
                return (defaultManager, detectedPrefix);
            }
        }
        catch
        {
            // Probe explicit PRI files under AppContext.BaseDirectory.
        }

        string baseDir = AppContext.BaseDirectory;
        string[] candidateFiles = ["resources.pri", "ForgeCue.pri"];
        foreach (string fileName in candidateFiles)
        {
            string priPath = Path.Combine(baseDir, fileName);
            if (!File.Exists(priPath))
            {
                continue;
            }

            try
            {
                var manager = new ResourceManager(priPath);
                if (TryDetectResourcePrefix(manager, out string detectedPrefix))
                {
                    return (manager, detectedPrefix);
                }
            }
            catch
            {
                // Try next PRI candidate.
            }
        }

        return (null, "Resources/");
    }

    private static bool TryDetectResourcePrefix(ResourceManager manager, out string prefix)
    {
        ResourceMap? mainMap = manager.MainResourceMap;
        if (mainMap is null)
        {
            prefix = "Resources/";
            return false;
        }

        ResourceContext probeCtx = CreateLanguageContext(manager, DefaultWindowsTag);
        string[] prefixes = ["Resources/", "ForgeCue/Resources/"];
        foreach (string candidatePrefix in prefixes)
        {
            if (TryGetMrtString(manager, candidatePrefix + "AppTitle", probeCtx, out _))
            {
                prefix = candidatePrefix;
                return true;
            }
        }

        prefix = "Resources/";
        return false;
    }

    private static ResourceContext CreateLanguageContext(ResourceManager manager, string windowsTag)
    {
        ResourceContext ctx = manager.CreateResourceContext();
        ctx.QualifierValues["Language"] = windowsTag;
        return ctx;
    }

    private static bool TryGetMrtString(
        ResourceManager manager,
        string resourceId,
        ResourceContext context,
        out string? value)
    {
        try
        {
            ResourceCandidate? candidate = manager.MainResourceMap?.TryGetValue(resourceId, context);
            string? resolved = candidate?.ValueAsString;
            if (!string.IsNullOrEmpty(resolved))
            {
                value = resolved;
                return true;
            }
        }
        catch
        {
            // Fall through cleanly on MRT lookup errors.
        }

        value = null;
        return false;
    }

    private IReadOnlyDictionary<string, string> GetReswFallbackTable(string windowsTag)
    {
        lock (_gate)
        {
            if (_reswFallbackCache.TryGetValue(windowsTag, out IReadOnlyDictionary<string, string>? cached))
            {
                return cached;
            }
        }

        var loaded = LoadReswFallbackFromDisk(windowsTag);
        lock (_gate)
        {
            _reswFallbackCache[windowsTag] = loaded;
        }
        return loaded;
    }

    private static IReadOnlyDictionary<string, string> LoadReswFallbackFromDisk(string windowsTag)
    {
        var table = new Dictionary<string, string>(StringComparer.Ordinal);
        string path = Path.Combine(AppContext.BaseDirectory, "Strings", windowsTag, "Resources.resw");
        if (!File.Exists(path))
        {
            return table;
        }

        try
        {
            XDocument doc = XDocument.Load(path);
            if (doc.Root is null)
            {
                return table;
            }

            foreach (XElement data in doc.Root.Elements("data"))
            {
                string? name = data.Attribute("name")?.Value;
                string? val = data.Element("value")?.Value;
                if (!string.IsNullOrEmpty(name) && val is not null)
                {
                    table[name] = val;
                }
            }
        }
        catch
        {
            // Ignore malformed fallback file.
        }

        return table;
    }
}
