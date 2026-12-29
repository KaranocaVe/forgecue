using System.Drawing;
using System.Runtime.InteropServices;
using Microsoft.UI.Xaml;
using Microsoft.Win32;
using Windows.Win32;
using Windows.Win32.Foundation;
using Windows.Win32.UI.Shell;
using Windows.Win32.UI.WindowsAndMessaging;

namespace ForgeCue.App.Services;

/// <summary>
/// Native Windows 11 notification area (system tray) icon manager built on CsWin32:
/// <c>Shell_NotifyIconW</c> (<c>NOTIFYICON_VERSION_4</c>), <c>TaskbarCreated</c> Explorer crash
/// recovery, <c>SystemUsesLightTheme</c> taskbar theme detection, <c>Shell_NotifyIconGetRect</c>
/// flyout anchoring, and native Win32 right-click context menu.
/// Also provides a single unified window subclass forwarding <c>WM_POWERBROADCAST</c> and <c>WM_HOTKEY</c>.
/// </summary>
public sealed class TrayIconService : IDisposable
{
    private const uint TrayIconId = 1;
    private const nuint SubclassId = 4201;

    private enum PreferredAppMode
    {
        Default = 0,
        AllowDark = 1,
        ForceDark = 2,
        ForceLight = 3,
        Max = 4,
    }

    [DllImport("uxtheme.dll", EntryPoint = "#135", SetLastError = true)]
    private static extern PreferredAppMode SetPreferredAppMode(PreferredAppMode appMode);

    [DllImport("uxtheme.dll", EntryPoint = "#136", SetLastError = true)]
    private static extern void FlushMenuThemes();

    private readonly HWND _hwnd;
    private readonly LocalizationService _loc;
    private readonly SUBCLASSPROC _subclassProc; // Kept alive as field to prevent GC collection
    private readonly uint _taskbarCreatedMessage;
    private HICON _currentIcon;
    private bool _trayAdded;
    private bool _subclassed;
    private bool _disposed;
    private string _tooltip = "ForgeCue";
    private ElementTheme _requestedTheme = ElementTheme.Default;

    public event Action? PrimaryClicked;
    public event Action? DoubleClicked;
    public event Action? OpenRequested;
    public event Action? RefreshRequested;
    public event Action? MarkAllReadRequested;
    public event Action? SettingsRequested;
    public event Action? ExitRequested;
    public event Action<uint>? PowerBroadcastReceived;
    public event Action<int>? HotKeyPressed;

    public bool IsSystemTaskbarLightTheme => ReadSystemUsesLightTheme();

    public TrayIconService(nint windowHandle, LocalizationService loc, bool enableTrayIcon = true)
    {
        _hwnd = new HWND(windowHandle);
        _loc = loc;
        _subclassProc = WindowSubclassProc;
        _taskbarCreatedMessage = PInvoke.RegisterWindowMessage("TaskbarCreated");

        if (PInvoke.SetWindowSubclass(_hwnd, _subclassProc, SubclassId, 0))
        {
            _subclassed = true;
        }

        if (enableTrayIcon)
        {
            ApplyTheme(ElementTheme.Default);
            AddOrRefreshIcon();
        }
    }

    /// <summary>
    /// Syncs Win32 <c>TrackPopupMenuEx</c> tray context menus with ForgeCue's effective theme via
    /// Windows 10 1903+ / Windows 11 <c>uxtheme.dll</c> ordinals 135 (<c>SetPreferredAppMode</c>)
    /// and 136 (<c>FlushMenuThemes</c>).
    /// </summary>
    public void ApplyTheme(ElementTheme requestedTheme)
    {
        if (_disposed)
        {
            return;
        }

        _requestedTheme = requestedTheme;
        PreferredAppMode mode = requestedTheme switch
        {
            ElementTheme.Dark => PreferredAppMode.ForceDark,
            ElementTheme.Light => PreferredAppMode.ForceLight,
            _ => PreferredAppMode.AllowDark,
        };

        try
        {
            _ = SetPreferredAppMode(mode);
            FlushMenuThemes();
        }
        catch
        {
            // Ignore on OS builds that do not expose uxtheme dark menu ordinals.
        }
    }

    public unsafe void UpdateBadge(ulong badgeCount, string statusSlug)
    {
        if (!_trayAdded || _disposed)
        {
            return;
        }

        string localizedStatus = (statusSlug ?? string.Empty).ToLowerInvariant() switch
        {
            "loading" => _loc.Get("Status_Syncing"),
            "offline" => _loc.Get("Status_Offline"),
            "paused" => _loc.Get("Status_Paused"),
            "error" => _loc.Get("Status_Error"),
            "idle" => _loc.Get("Status_Ready"),
            _ => _loc.Get("Status_Synced"),
        };

        _tooltip = badgeCount > 0
            ? _loc.GetPlural("Tray_TooltipWithCount", badgeCount, badgeCount, localizedStatus)
            : _loc.Format("Tray_TooltipNoCount", localizedStatus);

        var nid = CreateBaseNotifyIconData();
        nid.uFlags = NOTIFY_ICON_DATA_FLAGS.NIF_TIP | NOTIFY_ICON_DATA_FLAGS.NIF_SHOWTIP;
        WriteTooltip(&nid, _tooltip);
        PInvoke.Shell_NotifyIcon(NOTIFY_ICON_MESSAGE.NIM_MODIFY, in nid);
    }

    internal unsafe bool TryGetTrayIconRect(out RECT rect)
    {
        rect = default;
        if (!_trayAdded || _disposed)
        {
            return false;
        }

        var id = new NOTIFYICONIDENTIFIER
        {
            cbSize = (uint)sizeof(NOTIFYICONIDENTIFIER),
            hWnd = _hwnd,
            uID = TrayIconId,
        };

        HRESULT hr = PInvoke.Shell_NotifyIconGetRect(in id, out rect);
        return hr.Succeeded;
    }

    private unsafe void AddOrRefreshIcon()
    {
        if (_disposed)
        {
            return;
        }

        LoadTrayIconHandle();

        var nid = CreateBaseNotifyIconData();
        nid.uFlags =
            NOTIFY_ICON_DATA_FLAGS.NIF_MESSAGE |
            NOTIFY_ICON_DATA_FLAGS.NIF_ICON |
            NOTIFY_ICON_DATA_FLAGS.NIF_TIP |
            NOTIFY_ICON_DATA_FLAGS.NIF_SHOWTIP;
        nid.uCallbackMessage = Win32Constants.TRAY_CALLBACK_MSG;
        nid.hIcon = _currentIcon;
        WriteTooltip(&nid, _tooltip);

        if (PInvoke.Shell_NotifyIcon(NOTIFY_ICON_MESSAGE.NIM_ADD, in nid))
        {
            _trayAdded = true;
            var verNid = CreateBaseNotifyIconData();
            verNid.Anonymous.uVersion = Win32Constants.NOTIFYICON_VERSION_4;
            PInvoke.Shell_NotifyIcon(NOTIFY_ICON_MESSAGE.NIM_SETVERSION, in verNid);
        }
    }

    private void LoadTrayIconHandle()
    {
        if (!_currentIcon.IsNull)
        {
            PInvoke.DestroyIcon(_currentIcon);
            _currentIcon = HICON.Null;
        }

        string iconPath = Path.Combine(AppContext.BaseDirectory, "Assets", "ForgeCue.ico");
        if (!File.Exists(iconPath))
        {
            return;
        }

        int iconWidth = 32;
        int iconHeight = 32;
        try
        {
            uint dpi = PInvoke.GetDpiForWindow(_hwnd);
            if (dpi == 0) dpi = 96;
            int smCx = PInvoke.GetSystemMetricsForDpi(SYSTEM_METRICS_INDEX.SM_CXSMICON, dpi);
            int smCy = PInvoke.GetSystemMetricsForDpi(SYSTEM_METRICS_INDEX.SM_CYSMICON, dpi);
            if (smCx > 0 && smCy > 0)
            {
                iconWidth = smCx;
                iconHeight = smCy;
            }
        }
        catch
        {
            iconWidth = 32;
            iconHeight = 32;
        }

        HANDLE handle = PInvoke.LoadImage(
            HINSTANCE.Null,
            iconPath,
            GDI_IMAGE_TYPE.IMAGE_ICON,
            iconWidth,
            iconHeight,
            IMAGE_FLAGS.LR_LOADFROMFILE);

        if (!handle.IsNull)
        {
            unsafe
            {
                _currentIcon = new HICON(handle.Value);
            }
        }
    }

    private unsafe NOTIFYICONDATAW CreateBaseNotifyIconData()
    {
        return new NOTIFYICONDATAW
        {
            cbSize = (uint)sizeof(NOTIFYICONDATAW),
            hWnd = _hwnd,
            uID = TrayIconId,
        };
    }

    private static unsafe void WriteTooltip(NOTIFYICONDATAW* nid, string text)
    {
        char* dest = (char*)&nid->szTip;
        int len = Math.Min(text.Length, 127);
        for (int i = 0; i < len; i++)
        {
            dest[i] = text[i];
        }
        dest[len] = '\0';
    }

    private LRESULT WindowSubclassProc(
        HWND hWnd,
        uint uMsg,
        WPARAM wParam,
        LPARAM lParam,
        nuint uIdSubclass,
        nuint dwRefData)
    {
        try
        {
            if (uMsg == Win32Constants.WM_NCDESTROY)
            {
                if (_subclassed)
                {
                    PInvoke.RemoveWindowSubclass(hWnd, _subclassProc, SubclassId);
                    _subclassed = false;
                }
            }
            else if (_taskbarCreatedMessage != 0 && uMsg == _taskbarCreatedMessage)
            {
                if (_trayAdded)
                {
                    AddOrRefreshIcon();
                }
            }
            else if (uMsg == Win32Constants.TRAY_CALLBACK_MSG)
            {
                uint evt = (uint)(lParam.Value.ToInt64() & 0xFFFF);
                if (evt is Win32Constants.NIN_SELECT or Win32Constants.NIN_KEYSELECT)
                {
                    PrimaryClicked?.Invoke();
                }
                else if (evt == Win32Constants.WM_LBUTTONDBLCLK)
                {
                    DoubleClicked?.Invoke();
                }
                else if (evt == Win32Constants.WM_CONTEXTMENU)
                {
                    ShowContextMenu();
                }
            }
            else if (uMsg == Win32Constants.WM_POWERBROADCAST)
            {
                PowerBroadcastReceived?.Invoke((uint)wParam.Value);
            }
            else if (uMsg == Win32Constants.WM_HOTKEY)
            {
                HotKeyPressed?.Invoke((int)wParam.Value);
            }
        }
        catch
        {
            // Never allow managed exceptions to unwind across comctl32.dll.
        }

        return PInvoke.DefSubclassProc(hWnd, uMsg, wParam, lParam);
    }

    private void ShowContextMenu()
    {
        ApplyTheme(_requestedTheme);

        HMENU menu = PInvoke.CreatePopupMenu();
        if (menu.IsNull)
        {
            return;
        }

        try
        {
            PInvoke.AppendMenu(menu, MENU_ITEM_FLAGS.MF_STRING, (nuint)Win32Constants.CMD_OPEN, _loc.Get("Action_OpenForgeCue"));
            PInvoke.AppendMenu(menu, MENU_ITEM_FLAGS.MF_STRING, (nuint)Win32Constants.CMD_REFRESH, _loc.Get("Action_Refresh"));
            PInvoke.AppendMenu(menu, MENU_ITEM_FLAGS.MF_STRING, (nuint)Win32Constants.CMD_MARK_ALL_READ, _loc.Get("Action_MarkAllRead"));
            PInvoke.AppendMenu(menu, MENU_ITEM_FLAGS.MF_SEPARATOR, 0, (string?)null);
            PInvoke.AppendMenu(menu, MENU_ITEM_FLAGS.MF_STRING, (nuint)Win32Constants.CMD_SETTINGS, _loc.Get("Nav_Settings"));
            PInvoke.AppendMenu(menu, MENU_ITEM_FLAGS.MF_SEPARATOR, 0, (string?)null);
            PInvoke.AppendMenu(menu, MENU_ITEM_FLAGS.MF_STRING, (nuint)Win32Constants.CMD_EXIT, _loc.Get("Action_Exit"));

            PInvoke.GetCursorPos(out Point cursor);
            PInvoke.SetForegroundWindow(_hwnd);

            int cmd = PInvoke.TrackPopupMenuEx(
                menu,
                Win32Constants.TPM_RETURNCMD | Win32Constants.TPM_RIGHTBUTTON | Win32Constants.TPM_BOTTOMALIGN | Win32Constants.TPM_LEFTALIGN,
                cursor.X,
                cursor.Y,
                _hwnd,
                (TPMPARAMS?)null).Value;

            PInvoke.PostMessage(_hwnd, Win32Constants.WM_NULL, default, default);

            switch (cmd)
            {
                case Win32Constants.CMD_OPEN:
                    OpenRequested?.Invoke();
                    break;
                case Win32Constants.CMD_REFRESH:
                    RefreshRequested?.Invoke();
                    break;
                case Win32Constants.CMD_MARK_ALL_READ:
                    MarkAllReadRequested?.Invoke();
                    break;
                case Win32Constants.CMD_SETTINGS:
                    SettingsRequested?.Invoke();
                    break;
                case Win32Constants.CMD_EXIT:
                    ExitRequested?.Invoke();
                    break;
            }
        }
        finally
        {
            PInvoke.DestroyMenu(menu);
        }
    }

    private static bool ReadSystemUsesLightTheme()
    {
        try
        {
            using RegistryKey? key = Registry.CurrentUser.OpenSubKey(
                @"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");
            object? val = key?.GetValue("SystemUsesLightTheme");
            return val is int intVal && intVal != 0;
        }
        catch
        {
            return true;
        }
    }

    public unsafe void Dispose()
    {
        if (_disposed)
        {
            return;
        }
        _disposed = true;

        if (_trayAdded)
        {
            var nid = CreateBaseNotifyIconData();
            PInvoke.Shell_NotifyIcon(NOTIFY_ICON_MESSAGE.NIM_DELETE, in nid);
            _trayAdded = false;
        }

        if (!_currentIcon.IsNull)
        {
            PInvoke.DestroyIcon(_currentIcon);
            _currentIcon = HICON.Null;
        }

        if (_subclassed)
        {
            PInvoke.RemoveWindowSubclass(_hwnd, _subclassProc, SubclassId);
            _subclassed = false;
        }
    }
}
