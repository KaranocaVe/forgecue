using System.Globalization;
using ForgeCue.Core;
using Windows.Networking.Connectivity;
using Windows.Win32;
using Windows.Win32.Foundation;
using Windows.Win32.System.Power;
using Windows.Win32.UI.Input.KeyboardAndMouse;
using Windows.Win32.UI.WindowsAndMessaging;

namespace ForgeCue.App.Services;

/// <summary>
/// Connects Windows power suspend/resume (<c>RegisterSuspendResumeNotification</c>),
/// network connectivity changes (<see cref="NetworkInformation.NetworkStatusChanged"/>),
/// and global shortcut registration (<c>RegisterHotKey</c> with <c>MOD_NOREPEAT</c>)
/// directly to <see cref="ForgeCueClient"/>.
/// Shortcut validation &amp; normalization are delegated to Rust Core's
/// <see cref="ForgeCueClient.ValidateShortcut"/>.
/// </summary>
public sealed class PowerAndNetworkService : IDisposable
{
    private const int ToggleWindowHotKeyId = 0xFC01;

    private readonly ForgeCueClient _client;
    private readonly HWND _hwnd;
    private readonly TrayIconService _trayService;
    private HPOWERNOTIFY _powerNotify;
    private bool _hotKeyRegistered;
    private bool _disposed;

    public event Action? GlobalHotKeyTriggered;

    public PowerAndNetworkService(
        ForgeCueClient client,
        nint windowHandle,
        TrayIconService trayService)
    {
        _client = client;
        _hwnd = new HWND(windowHandle);
        _trayService = trayService;

        _trayService.PowerBroadcastReceived += OnPowerBroadcast;
        _trayService.HotKeyPressed += OnHotKeyPressed;

        unsafe
        {
            _powerNotify = PInvoke.RegisterSuspendResumeNotification(
                new HANDLE(_hwnd.Value),
                REGISTER_NOTIFICATION_FLAGS.DEVICE_NOTIFY_WINDOW_HANDLE);
        }

        try
        {
            NetworkInformation.NetworkStatusChanged += OnNetworkStatusChanged;
            PushCurrentNetworkState();
        }
        catch
        {
            // Ignore in restricted test sandboxes.
        }
    }

    public bool UpdateGlobalHotKey(bool enabled, string? accelerator)
    {
        UnregisterCurrentHotKey();
        if (!enabled)
        {
            return true;
        }

        if (!TryValidateAndMapHotKey(accelerator, out _, out HOT_KEY_MODIFIERS mods, out uint vk))
        {
            return false;
        }

        _hotKeyRegistered = PInvoke.RegisterHotKey(
            _hwnd,
            ToggleWindowHotKeyId,
            mods | HOT_KEY_MODIFIERS.MOD_NOREPEAT,
            vk);
        return _hotKeyRegistered;
    }

    public static bool IsValidAccelerator(string? accelerator)
    {
        return TryNormalizeAcceleratorForConfig(accelerator, out _);
    }

    /// <summary>
    /// Validates and normalizes a shortcut string into Rust Core's canonical config syntax
    /// (<c>CommandOrControl[+Control][+Shift][+Alt]+&lt;Key&gt;</c>) via
    /// <see cref="ForgeCueClient.ValidateShortcut"/>, returning <see langword="null"/> if invalid.
    /// </summary>
    public static string? NormalizeAcceleratorForConfig(string? raw)
    {
        return TryNormalizeAcceleratorForConfig(raw, out string canonical) ? canonical : null;
    }

    /// <summary>
    /// Validates and normalizes a user-entered Windows accelerator (e.g. <c>Ctrl+Shift+G</c>)
    /// or cross-platform canonical shortcut (including macOS <c>CommandOrControl+Control+Shift+G</c>)
    /// via Rust Core <see cref="ForgeCueClient.ValidateShortcut"/> and checks Win32 key mapping.
    /// </summary>
    public static bool TryNormalizeAcceleratorForConfig(string? raw, out string normalized)
    {
        normalized = string.Empty;
        if (!TryValidateAndMapHotKey(raw, out CabiShortcut? parsed, out _, out _) || parsed is null)
        {
            return false;
        }

        normalized = parsed.Canonical;
        return true;
    }

    /// <summary>
    /// Formats a persisted Rust Core accelerator (e.g. <c>CommandOrControl+Shift+G</c> or
    /// <c>CommandOrControl+Control+G</c>) using clean Windows display notation without duplicating
    /// <c>Ctrl+Ctrl+</c>.
    /// </summary>
    public static string FormatAcceleratorForDisplay(string? accelerator)
    {
        if (string.IsNullOrWhiteSpace(accelerator))
        {
            return string.Empty;
        }

        if (TryValidateWithCore(accelerator.Trim(), out CabiShortcut? shortcut) && shortcut is not null)
        {
            var parts = new List<string>(5);
            if (shortcut.HasCommandOrControl)
            {
                parts.Add("Ctrl");
            }
            if (shortcut.HasControl)
            {
                parts.Add("Control");
            }
            if (shortcut.HasShift)
            {
                parts.Add("Shift");
            }
            if (shortcut.HasAlt)
            {
                parts.Add("Alt");
            }
            parts.Add(shortcut.Key);
            return string.Join("+", parts);
        }

        return accelerator.Trim();
    }

    private static bool TryValidateAndMapHotKey(
        string? raw,
        out CabiShortcut? shortcut,
        out HOT_KEY_MODIFIERS mods,
        out uint vk)
    {
        shortcut = null;
        mods = 0;
        vk = 0;

        if (string.IsNullOrWhiteSpace(raw))
        {
            return false;
        }

        string trimmed = raw.Trim();
        if (!TryValidateWithCore(trimmed, out shortcut))
        {
            string? rewritten = RewriteWindowsInputForCore(trimmed);
            if (rewritten is null || !TryValidateWithCore(rewritten, out shortcut))
            {
                return false;
            }
        }

        if (shortcut is null)
        {
            return false;
        }

        return TryMapShortcutToWin32(shortcut, out mods, out vk);
    }

    private static bool TryValidateWithCore(string candidate, out CabiShortcut? shortcut)
    {
        try
        {
            shortcut = ForgeCueClient.ValidateShortcut(candidate);
            return true;
        }
        catch (ForgeCueException)
        {
            shortcut = null;
            return false;
        }
    }

    /// <summary>
    /// Translates Windows-friendly user input shorthand (e.g. <c>Ctrl+Shift+G</c>,
    /// <c>Ctrl+Control+G</c>, <c>Option</c>, or named punctuation keys) into Rust Core's
    /// canonical tokens before delegating all validation strictly to Rust Core.
    /// </summary>
    private static string? RewriteWindowsInputForCore(string raw)
    {
        string[] rawParts = raw.Split('+');
        if (rawParts.Length < 2)
        {
            return null;
        }

        bool hasExplicitCmdOrCtrl = rawParts
            .Take(rawParts.Length - 1)
            .Any(p => string.Equals(p.Trim(), "CommandOrControl", StringComparison.OrdinalIgnoreCase));

        bool mappedPrimary = hasExplicitCmdOrCtrl;
        var rewritten = new string[rawParts.Length];

        for (int i = 0; i < rawParts.Length - 1; i++)
        {
            string token = rawParts[i].Trim();
            string upper = token.ToUpperInvariant();
            if (!mappedPrimary && upper is "CTRL" or "CMDORCTRL" or "CONTROL")
            {
                rewritten[i] = "CommandOrControl";
                mappedPrimary = true;
            }
            else if (upper == "OPTION")
            {
                rewritten[i] = "Alt";
            }
            else
            {
                rewritten[i] = token;
            }
        }

        rewritten[^1] = NormalizeKeyAliasForCore(rawParts[^1].Trim());
        return string.Join("+", rewritten);
    }

    private static string NormalizeKeyAliasForCore(string rawKey)
    {
        return rawKey.ToUpperInvariant() switch
        {
            "SPACEBAR" => "Space",
            "SEMICOLON" => ";",
            "EQUAL" or "EQUALS" => "=",
            "COMMA" => ",",
            "MINUS" or "HYPHEN" => "-",
            "PERIOD" or "DOT" => ".",
            "SLASH" => "/",
            "BACKQUOTE" or "GRAVE" => "`",
            "BRACKETLEFT" or "OPENBRACKET" => "[",
            "BACKSLASH" => "\\",
            "BRACKETRIGHT" or "CLOSEBRACKET" => "]",
            "QUOTE" or "APOSTROPHE" => "'",
            _ => rawKey,
        };
    }

    internal static bool TryMapShortcutToWin32(CabiShortcut shortcut, out HOT_KEY_MODIFIERS mods, out uint vk)
    {
        mods = 0;
        vk = 0;

        // On Windows, both CommandOrControl and Control map cleanly to MOD_CONTROL so
        // cross-platform shortcuts synced from macOS (e.g. CommandOrControl+Control+G) work natively.
        if (shortcut.HasCommandOrControl || shortcut.HasControl)
        {
            mods |= HOT_KEY_MODIFIERS.MOD_CONTROL;
        }
        if (shortcut.HasShift)
        {
            mods |= HOT_KEY_MODIFIERS.MOD_SHIFT;
        }
        if (shortcut.HasAlt)
        {
            mods |= HOT_KEY_MODIFIERS.MOD_ALT;
        }

        return mods != 0 && TryMapCanonicalKeyToVirtualKey(shortcut.Key, out vk);
    }

    private static bool TryMapCanonicalKeyToVirtualKey(string canonicalKey, out uint vk)
    {
        vk = 0;
        if (string.IsNullOrWhiteSpace(canonicalKey))
        {
            return false;
        }

        string upper = canonicalKey.Trim().ToUpperInvariant();
        if (upper.Length == 1)
        {
            char c = upper[0];
            if (c is (>= 'A' and <= 'Z') or (>= '0' and <= '9'))
            {
                vk = c;
                return true;
            }

            vk = c switch
            {
                ';' => 0xBA, // VK_OEM_1
                '=' => 0xBB, // VK_OEM_PLUS
                ',' => 0xBC, // VK_OEM_COMMA
                '-' => 0xBD, // VK_OEM_MINUS
                '.' => 0xBE, // VK_OEM_PERIOD
                '/' => 0xBF, // VK_OEM_2
                '`' => 0xC0, // VK_OEM_3
                '[' => 0xDB, // VK_OEM_4
                '\\' => 0xDC, // VK_OEM_5
                ']' => 0xDD, // VK_OEM_6
                '\'' => 0xDE, // VK_OEM_7
                _ => 0,
            };
            return vk != 0;
        }

        if (upper.StartsWith('F') &&
            int.TryParse(upper[1..], NumberStyles.None, CultureInfo.InvariantCulture, out int fn) &&
            fn is >= 1 and <= 24)
        {
            vk = (uint)(0x70 + fn - 1);
            return true;
        }

        vk = upper switch
        {
            "SPACE" => 0x20,
            "TAB" => 0x09,
            _ => 0,
        };
        return vk != 0;
    }

    private void UnregisterCurrentHotKey()
    {
        if (_hotKeyRegistered)
        {
            PInvoke.UnregisterHotKey(_hwnd, ToggleWindowHotKeyId);
            _hotKeyRegistered = false;
        }
    }

    private void OnPowerBroadcast(uint wParam)
    {
        if (wParam == Win32Constants.PBT_APMSUSPEND)
        {
            _client.NotifySystemSleep();
        }
        else if (wParam is Win32Constants.PBT_APMRESUMEAUTOMATIC or Win32Constants.PBT_APMRESUMESUSPEND)
        {
            _client.NotifySystemWake();
        }
    }

    private void OnHotKeyPressed(int id)
    {
        if (id == ToggleWindowHotKeyId)
        {
            GlobalHotKeyTriggered?.Invoke();
        }
    }

    private void OnNetworkStatusChanged(object? sender)
    {
        PushCurrentNetworkState();
    }

    private void PushCurrentNetworkState()
    {
        try
        {
            ConnectionProfile? profile = NetworkInformation.GetInternetConnectionProfile();
            bool online = profile is not null &&
                profile.GetNetworkConnectivityLevel() >= NetworkConnectivityLevel.LocalAccess;
            _client.NotifyNetworkChange(online);
        }
        catch
        {
            // Leave current state unchanged if query fails.
        }
    }

    public void Dispose()
    {
        if (_disposed)
        {
            return;
        }
        _disposed = true;

        _trayService.PowerBroadcastReceived -= OnPowerBroadcast;
        _trayService.HotKeyPressed -= OnHotKeyPressed;

        UnregisterCurrentHotKey();

        try
        {
            NetworkInformation.NetworkStatusChanged -= OnNetworkStatusChanged;
        }
        catch
        {
            // Ignore.
        }

        if (!_powerNotify.IsNull)
        {
            PInvoke.UnregisterSuspendResumeNotification(_powerNotify);
            _powerNotify = default;
        }
    }
}
