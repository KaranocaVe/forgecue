namespace ForgeCue.App.Services;

internal static class Win32Constants
{
    public const uint WM_NULL = 0x0000;
    public const uint WM_SETTINGCHANGE = 0x001A;
    public const uint WM_CONTEXTMENU = 0x007B;
    public const uint WM_NCDESTROY = 0x0082;
    public const uint WM_LBUTTONUP = 0x0202;
    public const uint WM_LBUTTONDBLCLK = 0x0203;
    public const uint WM_RBUTTONUP = 0x0205;
    public const uint WM_POWERBROADCAST = 0x0218;
    public const uint WM_DPICHANGED = 0x02E0;
    public const uint WM_HOTKEY = 0x0312;
    public const uint WM_APP = 0x8000;

    public const uint TRAY_CALLBACK_MSG = WM_APP + 1;

    public const uint NIN_SELECT = 0x0400;
    public const uint NIN_KEYSELECT = 0x0401;
    public const uint NOTIFYICON_VERSION_4 = 4;

    public const uint PBT_APMSUSPEND = 0x0004;
    public const uint PBT_APMRESUMESUSPEND = 0x0007;
    public const uint PBT_APMRESUMEAUTOMATIC = 0x0012;

    public const uint TPM_LEFTALIGN = 0x0000;
    public const uint TPM_RIGHTBUTTON = 0x0002;
    public const uint TPM_BOTTOMALIGN = 0x0020;
    public const uint TPM_RETURNCMD = 0x0100;

    public const uint PW_RENDERFULLCONTENT = 0x00000002;
    public const uint BI_RGB = 0;

    public const int CMD_OPEN = 1001;
    public const int CMD_REFRESH = 1002;
    public const int CMD_MARK_ALL_READ = 1003;
    public const int CMD_SETTINGS = 1004;
    public const int CMD_EXIT = 1005;
}
