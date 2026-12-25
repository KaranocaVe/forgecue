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
        if (!enabled || string.IsNullOrWhiteSpace(accelerator))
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

    private static bool TryParseAccelerator(string accelerator, out HOT_KEY_MODIFIERS mods, out uint vk)
    {
        mods = 0;
        vk = 0;

        string[] parts = accelerator.Split('+', StringSplitOptions.RemoveEmptyEntries | StringSplitOptions.TrimEntries);
        foreach (string part in parts)
        {
            switch (part.ToUpperInvariant())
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
                    mods |= HOT_KEY_MODIFIERS.MOD_WIN;
                    break;
                default:
                    if (part.Length == 1 && char.IsLetterOrDigit(part[0]))
                    {
                        vk = char.ToUpperInvariant(part[0]);
                    }
                    else if (part.StartsWith('F') && int.TryParse(part[1..], out int fn) && fn is >= 1 and <= 12)
                    {
                        vk = (uint)(0x70 + fn - 1);
                    }
                    break;
            }
        }

        return mods != 0 && vk != 0;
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
