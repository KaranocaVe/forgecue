using Microsoft.Win32;

namespace ForgeCue.App.Services;

/// <summary>
/// Manages unpackaged Launch-at-Login registration under
/// <c>HKCU\Software\Microsoft\Windows\CurrentVersion\Run</c> while respecting Windows Task Manager
/// <c>StartupApproved\Run</c> user overrides.
/// </summary>
public static class StartupService
{
    private const string RunKeyPath = @"Software\Microsoft\Windows\CurrentVersion\Run";
    private const string ApprovedKeyPath = @"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
    private const string ValueName = "ForgeCue";

    public static bool IsLaunchAtLoginEnabled()
    {
        try
        {
            using RegistryKey? runKey = Registry.CurrentUser.OpenSubKey(RunKeyPath, writable: false);
            string? cmd = runKey?.GetValue(ValueName) as string;
            if (string.IsNullOrWhiteSpace(cmd))
            {
                return false;
            }

            using RegistryKey? approvedKey = Registry.CurrentUser.OpenSubKey(ApprovedKeyPath, writable: false);
            if (approvedKey?.GetValue(ValueName) is byte[] bytes && bytes.Length > 0)
            {
                // Bit 0 clear (0x02 / 0x06) means enabled; odd first byte (0x03 / 0x07) means user-disabled.
                if ((bytes[0] & 0x01) != 0)
                {
                    return false;
                }
            }

            return true;
        }
        catch
        {
            return false;
        }
    }

    public static bool SetLaunchAtLogin(bool enabled)
    {
        try
        {
            using RegistryKey? runKey = Registry.CurrentUser.CreateSubKey(RunKeyPath, writable: true);
            if (runKey is null)
            {
                return false;
            }

            if (enabled)
            {
                string? exePath = Environment.ProcessPath;
                if (string.IsNullOrWhiteSpace(exePath))
                {
                    return false;
                }

                runKey.SetValue(ValueName, $"\"{exePath}\" --minimized", RegistryValueKind.String);

                // Clear any previous Task Manager disable override
                using RegistryKey? approvedKey = Registry.CurrentUser.CreateSubKey(ApprovedKeyPath, writable: true);
                approvedKey?.SetValue(ValueName, new byte[12] { 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0 }, RegistryValueKind.Binary);
            }
            else
            {
                runKey.DeleteValue(ValueName, throwOnMissingValue: false);
            }

            return true;
        }
        catch
        {
            return false;
        }
    }
}
