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
        return !string.IsNullOrWhiteSpace(accelerator) &&
            TryParseAccelerator(accelerator, out _, out _);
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
