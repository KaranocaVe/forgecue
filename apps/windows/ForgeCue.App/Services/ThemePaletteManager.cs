using Microsoft.UI;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Media;
using Windows.UI;

namespace ForgeCue.App.Services;

/// <summary>
/// Centralizes GitHub <c>DARK_DIMMED</c> theme-dictionary management and UI-thread
/// <see cref="SolidColorBrush"/> caching across <see cref="MainWindow"/>, <see cref="Views.InboxPage"/>,
/// <see cref="Views.SettingsPage"/>, <see cref="Views.TrayFlyoutWindow"/>, and <see cref="DialogService"/>.
/// Updating persistent <see cref="SolidColorBrush.Color"/> values inside a dedicated Dark
/// <see cref="ResourceDictionary"/> switches between standard Dark and Dark Dimmed in one frame
/// with zero Light→Dark theme-flip hacks and zero per-item brush allocation churn.
/// </summary>
public static class ThemePaletteManager
{
    private sealed record ManagedBrushEntry(
        string Key,
        SolidColorBrush Brush,
        Color StandardDarkColor,
        Color DimmedColor);

    private static readonly (string Key, Color Dimmed, Color StandardDarkFallback)[] SurfaceSpecs =
    [
        ("CardBackgroundFillColorDefaultBrush", Color.FromArgb(255, 0x2D, 0x33, 0x3B), Color.FromArgb(0x0D, 0xFF, 0xFF, 0xFF)),
        ("CardBackgroundFillColorSecondaryBrush", Color.FromArgb(255, 0x26, 0x2C, 0x34), Color.FromArgb(0x08, 0xFF, 0xFF, 0xFF)),
        ("CardStrokeColorDefaultBrush", Color.FromArgb(255, 0x44, 0x4C, 0x56), Color.FromArgb(0x19, 0x00, 0x00, 0x00)),
        ("LayerFillColorDefaultBrush", Color.FromArgb(0xD8, 0x22, 0x27, 0x2E), Color.FromArgb(0x4C, 0x3A, 0x3A, 0x3A)),
        ("LayerOnAcrylicFillColorDefaultBrush", Color.FromArgb(0xCC, 0x22, 0x27, 0x2E), Color.FromArgb(0x09, 0xFF, 0xFF, 0xFF)),
        ("DividerStrokeColorDefaultBrush", Color.FromArgb(255, 0x37, 0x3E, 0x47), Color.FromArgb(0x15, 0xFF, 0xFF, 0xFF)),
        ("SolidBackgroundFillColorSecondaryBrush", Color.FromArgb(255, 0x2D, 0x33, 0x3B), Color.FromArgb(255, 0x28, 0x28, 0x28)),
        ("SettingsCardBackground", Color.FromArgb(255, 0x2D, 0x33, 0x3B), Color.FromArgb(0x0D, 0xFF, 0xFF, 0xFF)),
        ("SettingsCardBackgroundPointerOver", Color.FromArgb(255, 0x32, 0x39, 0x42), Color.FromArgb(0x15, 0xFF, 0xFF, 0xFF)),
        ("SettingsCardBackgroundPressed", Color.FromArgb(255, 0x28, 0x2E, 0x36), Color.FromArgb(0x08, 0xFF, 0xFF, 0xFF)),
        ("SettingsCardBackgroundDisabled", Color.FromArgb(255, 0x26, 0x2C, 0x34), Color.FromArgb(0x08, 0xFF, 0xFF, 0xFF)),
        ("SettingsCardBorderBrush", Color.FromArgb(255, 0x44, 0x4C, 0x56), Color.FromArgb(0x19, 0x00, 0x00, 0x00)),
        ("SettingsCardBorderBrushPointerOver", Color.FromArgb(255, 0x54, 0x5D, 0x68), Color.FromArgb(0x18, 0xFF, 0xFF, 0xFF)),
        ("SettingsCardBorderBrushPressed", Color.FromArgb(255, 0x44, 0x4C, 0x56), Color.FromArgb(0x12, 0xFF, 0xFF, 0xFF)),
        ("SettingsCardBorderBrushDisabled", Color.FromArgb(255, 0x37, 0x3E, 0x47), Color.FromArgb(0x12, 0xFF, 0xFF, 0xFF)),
        ("SettingsExpanderHeaderBackground", Color.FromArgb(255, 0x2D, 0x33, 0x3B), Color.FromArgb(0x0D, 0xFF, 0xFF, 0xFF)),
        ("SettingsExpanderContentBackground", Color.FromArgb(255, 0x26, 0x2C, 0x34), Color.FromArgb(0x08, 0xFF, 0xFF, 0xFF)),
        ("ExpanderBackground", Color.FromArgb(255, 0x2D, 0x33, 0x3B), Color.FromArgb(0x0D, 0xFF, 0xFF, 0xFF)),
        ("ExpanderHeaderBackground", Color.FromArgb(255, 0x2D, 0x33, 0x3B), Color.FromArgb(0x0D, 0xFF, 0xFF, 0xFF)),
        ("ExpanderHeaderBackgroundPointerOver", Color.FromArgb(255, 0x32, 0x39, 0x42), Color.FromArgb(0x15, 0xFF, 0xFF, 0xFF)),
        ("ExpanderHeaderBackgroundPressed", Color.FromArgb(255, 0x28, 0x2E, 0x36), Color.FromArgb(0x08, 0xFF, 0xFF, 0xFF)),
        ("ExpanderHeaderBorderBrush", Color.FromArgb(255, 0x44, 0x4C, 0x56), Color.FromArgb(0x19, 0x00, 0x00, 0x00)),
        ("ExpanderContentBackground", Color.FromArgb(255, 0x26, 0x2C, 0x34), Color.FromArgb(0x08, 0xFF, 0xFF, 0xFF)),
        ("ExpanderContentBorderBrush", Color.FromArgb(255, 0x44, 0x4C, 0x56), Color.FromArgb(0x19, 0x00, 0x00, 0x00)),
        ("ListViewItemBackgroundPointerOver", Color.FromArgb(255, 0x32, 0x39, 0x42), Color.FromArgb(0x0F, 0xFF, 0xFF, 0xFF)),
        ("ListViewItemBackgroundSelected", Color.FromArgb(255, 0x37, 0x3E, 0x47), Color.FromArgb(0x0F, 0xFF, 0xFF, 0xFF)),
        ("ListViewItemBackgroundSelectedPointerOver", Color.FromArgb(255, 0x3D, 0x45, 0x50), Color.FromArgb(0x15, 0xFF, 0xFF, 0xFF)),
        ("ListViewItemBackgroundSelectedPressed", Color.FromArgb(255, 0x32, 0x39, 0x42), Color.FromArgb(0x0A, 0xFF, 0xFF, 0xFF)),
        ("ContentDialogBackground", Color.FromArgb(255, 0x22, 0x27, 0x2E), Color.FromArgb(255, 0x2C, 0x2C, 0x2C)),
        ("ContentDialogTopOverlay", Color.FromArgb(255, 0x2D, 0x33, 0x3B), Color.FromArgb(255, 0x20, 0x20, 0x20)),
        ("ContentDialogBorderBrush", Color.FromArgb(255, 0x44, 0x4C, 0x56), Color.FromArgb(255, 0x45, 0x45, 0x45)),
        ("ContentDialogSeparatorBorderBrush", Color.FromArgb(255, 0x37, 0x3E, 0x47), Color.FromArgb(0x15, 0xFF, 0xFF, 0xFF)),
    ];

    private static readonly (string Key, Color Dimmed, Color StandardDarkFallback)[] SettingsToggleSpecs =
    [
        ("ToggleButtonBackground", Color.FromArgb(255, 0x2D, 0x33, 0x3B), Color.FromArgb(0x0D, 0xFF, 0xFF, 0xFF)),
        ("ToggleButtonBackgroundPointerOver", Color.FromArgb(255, 0x32, 0x39, 0x42), Color.FromArgb(0x15, 0xFF, 0xFF, 0xFF)),
        ("ToggleButtonBackgroundPressed", Color.FromArgb(255, 0x28, 0x2E, 0x36), Color.FromArgb(0x08, 0xFF, 0xFF, 0xFF)),
        ("ToggleButtonBackgroundChecked", Color.FromArgb(255, 0x2D, 0x33, 0x3B), Color.FromArgb(0x0D, 0xFF, 0xFF, 0xFF)),
        ("ToggleButtonBackgroundCheckedPointerOver", Color.FromArgb(255, 0x32, 0x39, 0x42), Color.FromArgb(0x15, 0xFF, 0xFF, 0xFF)),
        ("ToggleButtonBackgroundCheckedPressed", Color.FromArgb(255, 0x28, 0x2E, 0x36), Color.FromArgb(0x08, 0xFF, 0xFF, 0xFF)),
    ];

    private static readonly Dictionary<uint, SolidColorBrush> BrushCache = new(64);
    private static readonly List<ManagedBrushEntry> GlobalManagedBrushes = [];
    private static readonly List<ManagedBrushEntry> SettingsManagedBrushes = [];

    private static ResourceDictionary? _globalDarkDimmedHost;
    private static ResourceDictionary? _settingsDarkDimmedHost;
    private static bool _isDarkDimmed;

    public static bool IsDarkDimmed => _isDarkDimmed;

    /// <summary>
    /// Returns a shared UI-thread <see cref="SolidColorBrush"/> cached by 32-bit ARGB color value.
    /// </summary>
    public static SolidColorBrush GetCachedBrush(Color color)
    {
        uint key = ((uint)color.A << 24) | ((uint)color.R << 16) | ((uint)color.G << 8) | color.B;
        if (BrushCache.TryGetValue(key, out SolidColorBrush? cached))
        {
            return cached;
        }

        var brush = new SolidColorBrush(color);
        if (BrushCache.Count < 256)
        {
            BrushCache[key] = brush;
        }
        return brush;
    }

    public static SolidColorBrush TransparentBrush => GetCachedBrush(Colors.Transparent);

    /// <summary>
    /// Registers the dedicated Dark <see cref="ResourceDictionary"/> into
    /// <see cref="Application.Resources"/> once at startup so all Dark-theme surfaces bind directly
    /// to persistent <see cref="SolidColorBrush"/> instances without affecting Light or High Contrast.
    /// </summary>
    public static void EnsureRegistered()
    {
        if (_globalDarkDimmedHost is not null || Application.Current?.Resources is not ResourceDictionary appRes)
        {
            return;
        }

        var darkDict = new ResourceDictionary();
        foreach ((string key, Color dimmed, Color fallback) in SurfaceSpecs)
        {
            Color standardDark = TryReadThemeColor(appRes, key) ?? fallback;
            var brush = new SolidColorBrush(_isDarkDimmed && !FluentIconHelper.IsHighContrast() ? dimmed : standardDark);
            darkDict[key] = brush;
            GlobalManagedBrushes.Add(new ManagedBrushEntry(key, brush, standardDark, dimmed));
        }

        var host = new ResourceDictionary();
        host.ThemeDictionaries["Dark"] = darkDict;
        appRes.MergedDictionaries.Add(host);
        _globalDarkDimmedHost = host;
    }

    /// <summary>
    /// Attaches the Settings-scoped <c>ToggleButton*</c> Dark theme dictionary once per
    /// <see cref="Views.SettingsPage"/> so expanded <c>SettingsExpander</c> headers match Dark Dimmed
    /// without altering regular checked <c>ToggleButton</c>s elsewhere in the app.
    /// </summary>
    public static void AttachSettingsSurface(FrameworkElement settingsRoot)
    {
        ArgumentNullException.ThrowIfNull(settingsRoot);
        EnsureRegistered();

        if (_settingsDarkDimmedHost is null)
        {
            bool effective = _isDarkDimmed && !FluentIconHelper.IsHighContrast();
            var darkDict = new ResourceDictionary();
            foreach ((string key, Color dimmed, Color fallback) in SettingsToggleSpecs)
            {
                var brush = new SolidColorBrush(effective ? dimmed : fallback);
                darkDict[key] = brush;
                SettingsManagedBrushes.Add(new ManagedBrushEntry(key, brush, fallback, dimmed));
            }

            _settingsDarkDimmedHost = new ResourceDictionary();
            _settingsDarkDimmedHost.ThemeDictionaries["Dark"] = darkDict;
        }

        if (!settingsRoot.Resources.MergedDictionaries.Contains(_settingsDarkDimmedHost))
        {
            settingsRoot.Resources.MergedDictionaries.Add(_settingsDarkDimmedHost);
        }
    }

    /// <summary>
    /// Activates or deactivates GitHub <c>DARK_DIMMED</c> across the entire app cleanly in one frame.
    /// </summary>
    public static void SetDarkDimmed(bool enabled)
    {
        EnsureRegistered();
        bool effective = enabled && !FluentIconHelper.IsHighContrast();
        _isDarkDimmed = effective;

        ApplyEntries(GlobalManagedBrushes, effective);
        ApplyEntries(SettingsManagedBrushes, effective);
    }

    public static SolidColorBrush GetWindowBackdropBrush(bool isDarkDimmed)
    {
        return isDarkDimmed && !FluentIconHelper.IsHighContrast()
            ? GetCachedBrush(Color.FromArgb(0x66, 0x22, 0x27, 0x2E))
            : TransparentBrush;
    }

    public static SolidColorBrush GetTrayFlyoutBackdropBrush(bool isDarkDimmed)
    {
        return isDarkDimmed && !FluentIconHelper.IsHighContrast()
            ? GetCachedBrush(Color.FromArgb(0xA6, 0x22, 0x27, 0x2E))
            : TransparentBrush;
    }

    public static SolidColorBrush GetTrayCardHoverBrush(bool isDark, bool isDarkDimmed)
    {
        if (isDark && isDarkDimmed)
        {
            return GetCachedBrush(Color.FromArgb(255, 0x32, 0x39, 0x42));
        }

        return GetCachedBrush(isDark
            ? Color.FromArgb(0x16, 0xFF, 0xFF, 0xFF)
            : Color.FromArgb(0xE6, 0xFF, 0xFF, 0xFF));
    }

    private static void ApplyEntries(List<ManagedBrushEntry> entries, bool dimmed)
    {
        for (int i = 0; i < entries.Count; i++)
        {
            ManagedBrushEntry entry = entries[i];
            Color target = dimmed ? entry.DimmedColor : entry.StandardDarkColor;
            if (entry.Brush.Color != target)
            {
                entry.Brush.Color = target;
            }
        }
    }

    private static Color? TryReadThemeColor(ResourceDictionary dict, string key)
    {
        try
        {
            if (dict.ThemeDictionaries.TryGetValue("Dark", out object? darkObj) &&
                darkObj is ResourceDictionary darkDict &&
                TryExtractColor(darkDict, key, out Color c1))
            {
                return c1;
            }

            if (dict.ThemeDictionaries.TryGetValue("Default", out object? defObj) &&
                defObj is ResourceDictionary defDict &&
                TryExtractColor(defDict, key, out Color c2))
            {
                return c2;
            }

            for (int i = dict.MergedDictionaries.Count - 1; i >= 0; i--)
            {
                Color? nested = TryReadThemeColor(dict.MergedDictionaries[i], key);
                if (nested.HasValue)
                {
                    return nested;
                }
            }
        }
        catch
        {
            // Fall through to verified Fluent 2 Dark fallback constants.
        }

        return null;
    }

    private static bool TryExtractColor(ResourceDictionary dict, string key, out Color color)
    {
        if (dict.TryGetValue(key, out object? obj))
        {
            if (obj is SolidColorBrush scb)
            {
                color = scb.Color;
                return true;
            }
            if (obj is Color c)
            {
                color = c;
                return true;
            }
        }

        color = default;
        return false;
    }
}
