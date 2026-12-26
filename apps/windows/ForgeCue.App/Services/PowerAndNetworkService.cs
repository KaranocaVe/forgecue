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

        if (string.IsNullOrWhiteSpace(accelerator))
        {
            return false;
        }

        if (!TryParseAccelerator(accelerator, out HOT_KEY_MODIFIERS mods, out uint vk))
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
    /// Normalizes a user-entered Windows accelerator (e.g. <c>Ctrl+Shift+G</c> or
    /// <c>ctrl+alt+shift+f12</c>) into Rust Core's canonical config syntax
    /// (<c>CommandOrControl+[Shift+][Alt+]&lt;Key&gt;</c>), or returns <see langword="null"/>
    /// if the input is invalid for Rust Core or Windows <c>RegisterHotKey</c>.
    /// </summary>
    public static string? NormalizeAcceleratorForConfig(string? raw)
    {
        return TryNormalizeAcceleratorForConfig(raw, out string canonical) ? canonical : null;
    }

    /// <summary>
    /// Attempts to normalize a user-entered accelerator into Rust Core's canonical config syntax
    /// (<c>CommandOrControl+[Shift+][Alt+]&lt;Key&gt;</c>) and validates Win32 hotkey parsing.
    /// </summary>
    public static bool TryNormalizeAcceleratorForConfig(string? raw, out string normalized)
    {
        normalized = string.Empty;
        if (string.IsNullOrWhiteSpace(raw))
        {
            return false;
        }

        string[] rawParts = raw.Split('+');
        if (rawParts.Length < 2)
        {
            return false;
        }

        bool hasCommandOrControl = false;
        bool hasShift = false;
        bool hasAlt = false;
        string? primaryKey = null;

        foreach (string rawPart in rawParts)
        {
            string trimmed = rawPart.Trim();
            if (trimmed.Length == 0)
            {
                return false;
            }

            string upper = trimmed.ToUpperInvariant();
            switch (upper)
            {
                case "CTRL":
                case "CONTROL":
                case "COMMANDORCONTROL":
                case "CMDORCTRL":
                    if (hasCommandOrControl)
                    {
                        return false;
                    }
                    hasCommandOrControl = true;
                    break;
                case "SHIFT":
                    if (hasShift)
                    {
                        return false;
                    }
                    hasShift = true;
                    break;
                case "ALT":
                case "OPTION":
                    if (hasAlt)
                    {
                        return false;
                    }
                    hasAlt = true;
                    break;
                case "WIN":
                case "SUPER":
                case "META":
                case "COMMAND":
                case "CMD":
                    // Rust Core config schema requires CommandOrControl+[Shift+][Alt+]<Key>
                    // and rejects Win/Super/Meta modifiers.
                    return false;
                default:
                    if (primaryKey is not null || !TryNormalizeConfigPrimaryKey(trimmed, out string canonicalKey))
                    {
                        return false;
                    }
                    primaryKey = canonicalKey;
                    break;
            }
        }

        if (!hasCommandOrControl || primaryKey is null)
        {
            return false;
        }

        string candidate = "CommandOrControl+"
            + (hasShift ? "Shift+" : string.Empty)
            + (hasAlt ? "Alt+" : string.Empty)
            + primaryKey;

        if (!TryParseAccelerator(candidate, out _, out _))
        {
            return false;
        }

        normalized = candidate;
        return true;
    }

    /// <summary>
    /// Formats a persisted Rust Core accelerator (e.g. <c>CommandOrControl+Shift+G</c>)
    /// using friendly Windows display notation (<c>Ctrl+Shift+G</c>).
    /// </summary>
    public static string FormatAcceleratorForDisplay(string? accelerator)
    {
        if (string.IsNullOrWhiteSpace(accelerator))
        {
            return string.Empty;
        }

        return accelerator
            .Trim()
            .Replace("CommandOrControl+", "Ctrl+", StringComparison.OrdinalIgnoreCase)
            .Replace("CmdOrCtrl+", "Ctrl+", StringComparison.OrdinalIgnoreCase)
            .Replace("Control+", "Ctrl+", StringComparison.OrdinalIgnoreCase);
    }

    private static bool TryNormalizeConfigPrimaryKey(string token, out string canonicalKey)
    {
        canonicalKey = string.Empty;
        string upper = token.ToUpperInvariant();

        switch (upper)
        {
            case "SPACE":
            case "SPACEBAR":
                canonicalKey = "Space";
                return true;
            case "TAB":
                canonicalKey = "Tab";
                return true;
            case "SEMICOLON":
                canonicalKey = ";";
                return true;
            case "EQUAL":
            case "EQUALS":
                canonicalKey = "=";
                return true;
            case "COMMA":
                canonicalKey = ",";
                return true;
            case "MINUS":
            case "HYPHEN":
                canonicalKey = "-";
                return true;
            case "PERIOD":
            case "DOT":
                canonicalKey = ".";
                return true;
            case "SLASH":
                canonicalKey = "/";
                return true;
            case "BACKQUOTE":
            case "GRAVE":
                canonicalKey = "`";
                return true;
            case "BRACKETLEFT":
            case "OPENBRACKET":
                canonicalKey = "[";
                return true;
            case "BACKSLASH":
                canonicalKey = "\\";
                return true;
            case "BRACKETRIGHT":
            case "CLOSEBRACKET":
                canonicalKey = "]";
                return true;
            case "QUOTE":
            case "APOSTROPHE":
                canonicalKey = "'";
                return true;
        }

        if (upper.Length >= 2 && upper[0] == 'F')
        {
            string digits = upper[1..];
            if (digits.All(static c => c is >= '0' and <= '9') &&
                int.TryParse(digits, CultureInfo.InvariantCulture, out int fn) &&
                fn is >= 1 and <= 24)
            {
                canonicalKey = $"F{fn}";
                return true;
            }
            return false;
        }

        if (upper.Length == 1)
        {
            char c = upper[0];
            if (c is (>= 'A' and <= 'Z') or (>= '0' and <= '9') or
                '=' or '[' or ']' or '\\' or ';' or '\'' or ',' or '.' or '/' or '`' or '-')
            {
                canonicalKey = c.ToString();
                return true;
            }
        }

        return false;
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

    internal static bool TryParseAccelerator(string accelerator, out HOT_KEY_MODIFIERS mods, out uint vk)
    {
        mods = 0;
        vk = 0;

        string[] parts = accelerator.Split('+', StringSplitOptions.RemoveEmptyEntries | StringSplitOptions.TrimEntries);
        if (parts.Length < 2)
        {
            return false;
        }

        foreach (string rawPart in parts)
        {
            string upper = rawPart.ToUpperInvariant();
            switch (upper)
            {
                case "CTRL":
                case "CONTROL":
                case "COMMANDORCONTROL":
                case "CMDORCTRL":
                    mods |= HOT_KEY_MODIFIERS.MOD_CONTROL;
                    break;
                case "SHIFT":
                    mods |= HOT_KEY_MODIFIERS.MOD_SHIFT;
                    break;
                case "ALT":
                case "OPTION":
                    mods |= HOT_KEY_MODIFIERS.MOD_ALT;
                    break;
                case "WIN":
                case "SUPER":
                case "META":
                case "COMMAND":
                case "CMD":
                    mods |= HOT_KEY_MODIFIERS.MOD_WIN;
                    break;
                default:
                    if (vk != 0 || !TryParsePrimaryKey(upper, out uint parsedVk))
                    {
                        return false;
                    }
                    vk = parsedVk;
                    break;
            }
        }

        return mods != 0 && vk != 0;
    }

    private static bool TryParsePrimaryKey(string upper, out uint vk)
    {
        vk = 0;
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
                '`' or '~' => 0xC0, // VK_OEM_3
                '[' => 0xDB, // VK_OEM_4
                '\\' => 0xDC, // VK_OEM_5
                ']' => 0xDD, // VK_OEM_6
                '\'' => 0xDE, // VK_OEM_7
                _ => 0,
            };
            return vk != 0;
        }

        if (upper.StartsWith('F') && int.TryParse(upper[1..], out int fn) && fn is >= 1 and <= 24)
        {
            vk = (uint)(0x70 + fn - 1);
            return true;
        }

        vk = upper switch
        {
            "SPACE" or "SPACEBAR" => 0x20,
            "TAB" => 0x09,
            "ENTER" or "RETURN" => 0x0D,
            "ESC" or "ESCAPE" => 0x1B,
            "BACKSPACE" => 0x08,
            "DELETE" or "DEL" => 0x2E,
            "INSERT" or "INS" => 0x2D,
            "HOME" => 0x24,
            "END" => 0x23,
            "PAGEUP" or "PGUP" => 0x21,
            "PAGEDOWN" or "PGDN" => 0x22,
            "UP" => 0x26,
            "DOWN" => 0x28,
            "LEFT" => 0x25,
            "RIGHT" => 0x27,
            "SEMICOLON" => 0xBA,
            "EQUAL" or "EQUALS" or "PLUS" => 0xBB,
            "COMMA" => 0xBC,
            "MINUS" or "HYPHEN" => 0xBD,
            "PERIOD" or "DOT" => 0xBE,
            "SLASH" => 0xBF,
            "BACKQUOTE" or "GRAVE" or "TILDE" => 0xC0,
            "BRACKETLEFT" or "OPENBRACKET" => 0xDB,
            "BACKSLASH" => 0xDC,
            "BRACKETRIGHT" or "CLOSEBRACKET" => 0xDD,
            "QUOTE" or "APOSTROPHE" => 0xDE,
            _ => 0,
        };
        return vk != 0;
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
