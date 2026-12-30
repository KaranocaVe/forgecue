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
    private const uint DiNormal = 0x0003;
    private const uint BiRgb = 0;
    private const uint DibRgbColors = 0;

    private enum TrayIconBadgeKind
    {
        None,
        Unread,
        Paused,
        Offline,
        Error,
    }

    private enum PreferredAppMode
    {
        Default = 0,
        AllowDark = 1,
        ForceDark = 2,
        ForceLight = 3,
        Max = 4,
    }

    [StructLayout(LayoutKind.Sequential)]
    private struct BitmapInfoHeader
    {
        public uint biSize;
        public int biWidth;
        public int biHeight;
        public ushort biPlanes;
        public ushort biBitCount;
        public uint biCompression;
        public uint biSizeImage;
        public int biXPelsPerMeter;
        public int biYPelsPerMeter;
        public uint biClrUsed;
        public uint biClrImportant;
    }

    [StructLayout(LayoutKind.Sequential)]
    private struct BitmapInfo
    {
        public BitmapInfoHeader bmiHeader;
        public uint bmiColors;
    }

    [StructLayout(LayoutKind.Sequential)]
    private struct IconInfo
    {
        public int fIcon;
        public int xHotspot;
        public int yHotspot;
        public nint hbmMask;
        public nint hbmColor;
    }

    [DllImport("uxtheme.dll", EntryPoint = "#135", SetLastError = true)]
    private static extern PreferredAppMode SetPreferredAppMode(PreferredAppMode appMode);

    [DllImport("uxtheme.dll", EntryPoint = "#136", SetLastError = true)]
    private static extern void FlushMenuThemes();

    [DllImport("user32.dll", SetLastError = true)]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static extern bool DrawIconEx(
        nint hdc,
        int xLeft,
        int yTop,
        nint hIcon,
        int cxWidth,
        int cyWidth,
        uint istepIfAniCur,
        nint hbrFlickerFreeDraw,
        uint diFlags);

    [DllImport("user32.dll", SetLastError = true)]
    private static extern nint CreateIconIndirect(ref IconInfo piconinfo);

    [DllImport("user32.dll")]
    private static extern nint GetDC(nint hWnd);

    [DllImport("user32.dll")]
    private static extern int ReleaseDC(nint hWnd, nint hDC);

    [DllImport("gdi32.dll")]
    private static extern nint CreateCompatibleDC(nint hdc);

    [DllImport("gdi32.dll")]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static extern bool DeleteDC(nint hdc);

    [DllImport("gdi32.dll")]
    private static extern nint CreateDIBSection(
        nint hdc,
        ref BitmapInfo pbmi,
        uint usage,
        out nint ppvBits,
        nint hSection,
        uint offset);

    [DllImport("gdi32.dll")]
    private static extern nint CreateBitmap(int nWidth, int nHeight, uint nPlanes, uint nBitCount, byte[] lpBits);

    [DllImport("gdi32.dll")]
    private static extern nint SelectObject(nint hdc, nint h);

    [DllImport("gdi32.dll")]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static extern bool DeleteObject(nint ho);

    private readonly HWND _hwnd;
    private readonly LocalizationService _loc;
    private readonly SUBCLASSPROC _subclassProc; // Kept alive as field to prevent GC collection
    private readonly uint _taskbarCreatedMessage;
    private HICON _currentIcon;
    private TrayIconBadgeKind _currentBadgeKind = TrayIconBadgeKind.None;
    private bool _lastTaskbarLightTheme = true;
    private uint _lastIconDpi;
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

    public unsafe void UpdateBadge(ulong badgeCount, string statusSlug, bool useUnreadActiveIcon = true)
    {
        if (!_trayAdded || _disposed)
        {
            return;
        }

        string normalizedStatus = (statusSlug ?? string.Empty).ToLowerInvariant();
        string localizedStatus = normalizedStatus switch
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

        TrayIconBadgeKind nextKind = ResolveBadgeKind(badgeCount, normalizedStatus, useUnreadActiveIcon);
        bool taskbarLight = IsSystemTaskbarLightTheme;
        uint dpi = ResolveWindowDpi();
        bool iconChanged = nextKind != _currentBadgeKind ||
            taskbarLight != _lastTaskbarLightTheme ||
            dpi != _lastIconDpi ||
            _currentIcon.IsNull;

        _currentBadgeKind = nextKind;
        _lastTaskbarLightTheme = taskbarLight;
        _lastIconDpi = dpi;

        if (iconChanged)
        {
            LoadTrayIconHandle(dpi, nextKind, taskbarLight);
        }

        var nid = CreateBaseNotifyIconData();
        nid.uFlags = NOTIFY_ICON_DATA_FLAGS.NIF_TIP | NOTIFY_ICON_DATA_FLAGS.NIF_SHOWTIP;
        if (iconChanged && !_currentIcon.IsNull)
        {
            nid.uFlags |= NOTIFY_ICON_DATA_FLAGS.NIF_ICON;
            nid.hIcon = _currentIcon;
        }
        WriteTooltip(&nid, _tooltip);
        PInvoke.Shell_NotifyIcon(NOTIFY_ICON_MESSAGE.NIM_MODIFY, in nid);
    }

    private static TrayIconBadgeKind ResolveBadgeKind(ulong badgeCount, string normalizedStatus, bool useUnreadActiveIcon)
    {
        return normalizedStatus switch
        {
            "error" => TrayIconBadgeKind.Error,
            "offline" => TrayIconBadgeKind.Offline,
            "paused" => TrayIconBadgeKind.Paused,
            _ => badgeCount > 0 && useUnreadActiveIcon ? TrayIconBadgeKind.Unread : TrayIconBadgeKind.None,
        };
    }

    private uint ResolveWindowDpi()
    {
        try
        {
            uint dpi = PInvoke.GetDpiForWindow(_hwnd);
            return dpi > 0 ? dpi : 96u;
        }
        catch
        {
            return 96u;
        }
    }

    private unsafe void RefreshTrayIconForEnvironmentChange(uint? explicitDpi = null)
    {
        if (!_trayAdded || _disposed)
        {
            return;
        }

        uint dpi = explicitDpi is > 0 ? explicitDpi.Value : ResolveWindowDpi();
        bool taskbarLight = IsSystemTaskbarLightTheme;
        _lastIconDpi = dpi;
        _lastTaskbarLightTheme = taskbarLight;

        LoadTrayIconHandle(dpi, _currentBadgeKind, taskbarLight);
        if (_currentIcon.IsNull)
        {
            return;
        }

        var nid = CreateBaseNotifyIconData();
        nid.uFlags = NOTIFY_ICON_DATA_FLAGS.NIF_ICON;
        nid.hIcon = _currentIcon;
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

        _lastIconDpi = ResolveWindowDpi();
        _lastTaskbarLightTheme = IsSystemTaskbarLightTheme;
        LoadTrayIconHandle(_lastIconDpi, _currentBadgeKind, _lastTaskbarLightTheme);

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

    private void LoadTrayIconHandle(uint dpi, TrayIconBadgeKind badgeKind, bool taskbarLight)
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
            uint effectiveDpi = dpi > 0 ? dpi : 96u;
            int smCx = PInvoke.GetSystemMetricsForDpi(SYSTEM_METRICS_INDEX.SM_CXSMICON, effectiveDpi);
            int smCy = PInvoke.GetSystemMetricsForDpi(SYSTEM_METRICS_INDEX.SM_CYSMICON, effectiveDpi);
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

        if (handle.IsNull)
        {
            return;
        }

        HICON baseIcon;
        unsafe
        {
            baseIcon = new HICON(handle.Value);
        }

        if (badgeKind != TrayIconBadgeKind.None &&
            TryCreateBadgedIcon(baseIcon, iconWidth, iconHeight, badgeKind, taskbarLight, out HICON badgedIcon))
        {
            PInvoke.DestroyIcon(baseIcon);
            _currentIcon = badgedIcon;
            return;
        }

        _currentIcon = baseIcon;
    }

    private static unsafe bool TryCreateBadgedIcon(
        HICON baseIcon,
        int width,
        int height,
        TrayIconBadgeKind badgeKind,
        bool taskbarLight,
        out HICON result)
    {
        result = HICON.Null;
        if (width <= 0 || height <= 0 || baseIcon.IsNull)
        {
            return false;
        }

        nint hdcScreen = GetDC(0);
        if (hdcScreen == 0)
        {
            return false;
        }

        nint hdcMem = 0;
        nint hColorBmp = 0;
        nint hMaskBmp = 0;
        nint hOld = 0;

        try
        {
            hdcMem = CreateCompatibleDC(hdcScreen);
            if (hdcMem == 0)
            {
                return false;
            }

            var bi = new BitmapInfo
            {
                bmiHeader = new BitmapInfoHeader
                {
                    biSize = (uint)Marshal.SizeOf<BitmapInfoHeader>(),
                    biWidth = width,
                    biHeight = -height, // top-down 32bpp BGRA
                    biPlanes = 1,
                    biBitCount = 32,
                    biCompression = BiRgb,
                },
            };

            hColorBmp = CreateDIBSection(hdcMem, ref bi, DibRgbColors, out nint ppvBits, 0, 0);
            if (hColorBmp == 0 || ppvBits == 0)
            {
                return false;
            }

            new Span<byte>((void*)ppvBits, width * height * 4).Clear();

            hOld = SelectObject(hdcMem, hColorBmp);
            if (!DrawIconEx(hdcMem, 0, 0, (nint)baseIcon.Value, width, height, 0, 0, DiNormal))
            {
                return false;
            }

            // Detach bitmap from DC before direct pixel edits and CreateIconIndirect.
            SelectObject(hdcMem, hOld);
            hOld = 0;

            (byte fillR, byte fillG, byte fillB) = badgeKind switch
            {
                TrayIconBadgeKind.Error => taskbarLight
                    ? ((byte)0xC4, (byte)0x2B, (byte)0x1C)
                    : ((byte)0xFF, (byte)0x7A, (byte)0x85),
                TrayIconBadgeKind.Offline => taskbarLight
                    ? ((byte)0x6E, (byte)0x6E, (byte)0x6E)
                    : ((byte)0xA8, (byte)0xA8, (byte)0xA8),
                TrayIconBadgeKind.Paused => taskbarLight
                    ? ((byte)0xD8, (byte)0x84, (byte)0x00)
                    : ((byte)0xFC, (byte)0xE1, (byte)0x00),
                _ => taskbarLight
                    ? ((byte)0x00, (byte)0x67, (byte)0xC0)
                    : ((byte)0x60, (byte)0xCD, (byte)0xFF),
            };

            (byte ringR, byte ringG, byte ringB) = taskbarLight
                ? ((byte)0xF3, (byte)0xF3, (byte)0xF3)
                : ((byte)0x1C, (byte)0x1C, (byte)0x1C);

            double radius = Math.Max(3.0, width * 0.21);
            double ringRadius = radius + Math.Max(1.0, width * 0.06);
            double cx = width - ringRadius - 0.5;
            double cy = height - ringRadius - 0.5;

            byte* bits = (byte*)ppvBits;
            int minX = Math.Max(0, (int)Math.Floor(cx - ringRadius - 1.0));
            int maxX = Math.Min(width - 1, (int)Math.Ceiling(cx + ringRadius + 1.0));
            int minY = Math.Max(0, (int)Math.Floor(cy - ringRadius - 1.0));
            int maxY = Math.Min(height - 1, (int)Math.Ceiling(cy + ringRadius + 1.0));

            for (int y = minY; y <= maxY; y++)
            {
                for (int x = minX; x <= maxX; x++)
                {
                    double dx = (x + 0.5) - cx;
                    double dy = (y + 0.5) - cy;
                    double dist = Math.Sqrt(dx * dx + dy * dy);
                    double outerCov = Math.Clamp(ringRadius + 0.5 - dist, 0.0, 1.0);
                    if (outerCov <= 0.001)
                    {
                        continue;
                    }

                    int idx = (y * width + x) * 4;
                    CompositeOverPremul(bits + idx, ringR, ringG, ringB, outerCov);

                    double innerCov = Math.Clamp(radius + 0.5 - dist, 0.0, 1.0);
                    if (innerCov > 0.001)
                    {
                        CompositeOverPremul(bits + idx, fillR, fillG, fillB, innerCov);
                    }
                }
            }

            int maskStride = ((width + 15) / 16) * 2;
            byte[] maskBits = new byte[maskStride * height];
            hMaskBmp = CreateBitmap(width, height, 1, 1, maskBits);
            if (hMaskBmp == 0)
            {
                return false;
            }

            var iconInfo = new IconInfo
            {
                fIcon = 1,
                xHotspot = 0,
                yHotspot = 0,
                hbmMask = hMaskBmp,
                hbmColor = hColorBmp,
            };

            nint created = CreateIconIndirect(ref iconInfo);
            if (created == 0)
            {
                return false;
            }

            result = new HICON(created);
            return true;
        }
        catch
        {
            return false;
        }
        finally
        {
            if (hOld != 0 && hdcMem != 0) SelectObject(hdcMem, hOld);
            if (hMaskBmp != 0) DeleteObject(hMaskBmp);
            if (hColorBmp != 0) DeleteObject(hColorBmp);
            if (hdcMem != 0) DeleteDC(hdcMem);
            ReleaseDC(0, hdcScreen);
        }
    }

    private static unsafe void CompositeOverPremul(byte* pixel, byte srcR, byte srcG, byte srcB, double srcA)
    {
        double dstB = pixel[0] / 255.0;
        double dstG = pixel[1] / 255.0;
        double dstR = pixel[2] / 255.0;
        double dstA = pixel[3] / 255.0;
        double invSrcA = 1.0 - srcA;

        double outB = (srcB / 255.0) * srcA + dstB * invSrcA;
        double outG = (srcG / 255.0) * srcA + dstG * invSrcA;
        double outR = (srcR / 255.0) * srcA + dstR * invSrcA;
        double outA = srcA + dstA * invSrcA;

        pixel[0] = (byte)Math.Clamp((int)Math.Round(outB * 255.0), 0, 255);
        pixel[1] = (byte)Math.Clamp((int)Math.Round(outG * 255.0), 0, 255);
        pixel[2] = (byte)Math.Clamp((int)Math.Round(outR * 255.0), 0, 255);
        pixel[3] = (byte)Math.Clamp((int)Math.Round(outA * 255.0), 0, 255);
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
            else if (uMsg == Win32Constants.WM_DPICHANGED)
            {
                uint newDpi = (uint)((ulong)wParam.Value & 0xFFFF);
                RefreshTrayIconForEnvironmentChange(newDpi > 0 ? newDpi : null);
            }
            else if (uMsg == Win32Constants.WM_SETTINGCHANGE)
            {
                ApplyTheme(_requestedTheme);
                bool taskbarLight = IsSystemTaskbarLightTheme;
                if (taskbarLight != _lastTaskbarLightTheme)
                {
                    RefreshTrayIconForEnvironmentChange();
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
