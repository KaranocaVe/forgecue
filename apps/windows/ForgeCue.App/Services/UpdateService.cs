using System.Diagnostics;
using System.Reflection;
using Microsoft.UI.Dispatching;
using Velopack;
using Velopack.Sources;

namespace ForgeCue.App.Services;

/// <summary>
/// Distribution channel detected for the running ForgeCue Windows binary.
/// Built-in Velopack self-updates are strictly gated to <see cref="VelopackInstalled"/>.
/// </summary>
public enum AppInstallChannel
{
    VelopackInstalled,
    Portable,
    Scoop,
    Chocolatey,
    Development,
}

/// <summary>
/// Production Velopack auto-update coordinator for ForgeCue Windows 11.
/// Uses <see cref="GithubSource"/> with <c>ExplicitChannel = null</c> so Velopack resolves the
/// architecture channel (<c>win-x64</c> / <c>win-arm64</c>) directly from <c>sq.version</c>, and
/// strictly blocks self-updates for Portable ZIP, Scoop, Chocolatey, and Development builds.
/// </summary>
public sealed class UpdateService : IDisposable
{
    private const string GithubRepoUrl = "https://github.com/KaranocaVe/forgecue";

    private enum UpdateStatusKind
    {
        Idle,
        UnsupportedChannel,
        Checking,
        UpToDate,
        UpdateAvailable,
        Downloading,
        ReadyToRestart,
        Error,
    }

    private readonly LocalizationService _loc;
    private readonly DispatcherQueue _dispatcher;
    private readonly UpdateManager? _updateManager;
    private int _operationActive;

    private UpdateInfo? _pendingUpdate;
    private VelopackAsset? _pendingAsset;
    private UpdateStatusKind _statusKind;
    private string? _lastErrorMessage;
    private bool _disposed;

    public AppInstallChannel InstallChannel { get; }
    public bool IsSelfUpdateSupported => InstallChannel == AppInstallChannel.VelopackInstalled;
    public string CurrentVersion { get; }

    public bool IsChecking { get; private set; }
    public bool IsDownloading { get; private set; }
    public int DownloadProgress { get; private set; }
    public string? AvailableVersion { get; private set; }
    public bool UpdateReadyToRestart { get; private set; }
    public bool HasError => _statusKind == UpdateStatusKind.Error;
    public string StatusMessage => FormatStatusMessage();

    public event Action? StateChanged;
    public event Action<string>? UpdateAvailableForNotification;

    public UpdateService(LocalizationService loc, DispatcherQueue dispatcher)
    {
        _loc = loc;
        _dispatcher = dispatcher;

        string baseDir = AppContext.BaseDirectory;
        bool isInstalled = false;
        bool isPortable = false;

        try
        {
            var source = new GithubSource(GithubRepoUrl, null, false);
            var options = new UpdateOptions { ExplicitChannel = null };
            _updateManager = new UpdateManager(source, options);
            isInstalled = _updateManager.IsInstalled;
            isPortable = _updateManager.IsPortable;
        }
        catch (Exception ex)
        {
            Debug.WriteLine($"ForgeCue UpdateManager initialization failed: {ex}");
            _updateManager = null;
        }

        InstallChannel = DetectInstallChannel(
            isInstalled: isInstalled,
            isPortable: isPortable,
            baseDirectory: baseDir,
            scoopDir: Environment.GetEnvironmentVariable("SCOOP"),
            scoopGlobalDir: Environment.GetEnvironmentVariable("SCOOP_GLOBAL"),
            chocolateyDir: Environment.GetEnvironmentVariable("ChocolateyInstall"));

        CurrentVersion = ResolveCurrentVersion(_updateManager);

        if (IsSelfUpdateSupported && _updateManager?.UpdatePendingRestart is VelopackAsset pending)
        {
            _pendingAsset = pending;
            AvailableVersion = pending.Version.ToString();
            UpdateReadyToRestart = true;
            DownloadProgress = 100;
            _statusKind = UpdateStatusKind.ReadyToRestart;
        }
        else if (!IsSelfUpdateSupported)
        {
            _statusKind = UpdateStatusKind.UnsupportedChannel;
        }
        else
        {
            _statusKind = UpdateStatusKind.Idle;
        }
    }

    internal static AppInstallChannel DetectInstallChannel(
        bool isInstalled,
        bool isPortable,
        string baseDirectory,
        string? scoopDir,
        string? scoopGlobalDir,
        string? chocolateyDir)
    {
        string normalizedBase = NormalizeDirectoryForMatch(baseDirectory);

        if (IsUnderScoop(normalizedBase, scoopDir, scoopGlobalDir))
        {
            return AppInstallChannel.Scoop;
        }

        if (IsUnderChocolatey(normalizedBase, chocolateyDir))
        {
            return AppInstallChannel.Chocolatey;
        }

        // Velopack -Portable.zip ships .portable + Update.exe + sq.version, so IsInstalled is true
        // for portable archives; self-update MUST require IsInstalled && !IsPortable.
        if (isInstalled && !isPortable)
        {
            return AppInstallChannel.VelopackInstalled;
        }

        if (isPortable || HasPortableMarker(baseDirectory))
        {
            return AppInstallChannel.Portable;
        }

        return AppInstallChannel.Development;
    }

    private static bool IsUnderScoop(string normalizedBase, string? scoopDir, string? scoopGlobalDir)
    {
        if (normalizedBase.Contains("\\scoop\\apps\\", StringComparison.OrdinalIgnoreCase))
        {
            return true;
        }

        if (!string.IsNullOrWhiteSpace(scoopDir))
        {
            string normScoop = NormalizeDirectoryForMatch(scoopDir);
            if (normalizedBase.StartsWith($"{normScoop}apps\\", StringComparison.OrdinalIgnoreCase) ||
                normalizedBase.StartsWith(normScoop, StringComparison.OrdinalIgnoreCase))
            {
                return true;
            }
        }

        if (!string.IsNullOrWhiteSpace(scoopGlobalDir))
        {
            string normGlobal = NormalizeDirectoryForMatch(scoopGlobalDir);
            if (normalizedBase.StartsWith($"{normGlobal}apps\\", StringComparison.OrdinalIgnoreCase) ||
                normalizedBase.StartsWith(normGlobal, StringComparison.OrdinalIgnoreCase))
            {
                return true;
            }
        }

        return false;
    }

    private static bool IsUnderChocolatey(string normalizedBase, string? chocolateyDir)
    {
        if (normalizedBase.Contains("\\chocolatey\\lib\\", StringComparison.OrdinalIgnoreCase))
        {
            return true;
        }

        if (!string.IsNullOrWhiteSpace(chocolateyDir))
        {
            string normChoco = NormalizeDirectoryForMatch(chocolateyDir);
            if (normalizedBase.StartsWith($"{normChoco}lib\\", StringComparison.OrdinalIgnoreCase) ||
                normalizedBase.StartsWith(normChoco, StringComparison.OrdinalIgnoreCase))
            {
                return true;
            }
        }

        return false;
    }

    private static bool HasPortableMarker(string baseDirectory)
    {
        if (string.IsNullOrWhiteSpace(baseDirectory))
        {
            return false;
        }

        try
        {
            if (File.Exists(Path.Combine(baseDirectory, ".portable")))
            {
                return true;
            }

            DirectoryInfo? parent = Directory.GetParent(baseDirectory.TrimEnd(Path.DirectorySeparatorChar, Path.AltDirectorySeparatorChar));
            if (parent is not null && File.Exists(Path.Combine(parent.FullName, ".portable")))
            {
                return true;
            }
        }
        catch
        {
            // Ignore path inspection failures.
        }

        return false;
    }

    private static string NormalizeDirectoryForMatch(string path)
    {
        if (string.IsNullOrWhiteSpace(path))
        {
            return string.Empty;
        }

        string normalized = path.Trim().Replace('/', '\\');
        if (!normalized.EndsWith('\\'))
        {
            normalized += '\\';
        }
        return normalized;
    }

    private static string ResolveCurrentVersion(UpdateManager? manager)
    {
        string? velopackVersion = manager?.CurrentVersion?.ToString();
        if (!string.IsNullOrWhiteSpace(velopackVersion))
        {
            return velopackVersion;
        }

        Assembly asm = Assembly.GetExecutingAssembly();
        string? infoVer = asm.GetCustomAttribute<AssemblyInformationalVersionAttribute>()?.InformationalVersion;
        if (!string.IsNullOrWhiteSpace(infoVer))
        {
            int plusIdx = infoVer.IndexOf('+');
            return plusIdx > 0 ? infoVer[..plusIdx] : infoVer;
        }

        Version? asmVer = asm.GetName().Version;
        if (asmVer is not null)
        {
            int build = Math.Max(0, asmVer.Build);
            return $"{asmVer.Major}.{asmVer.Minor}.{build}";
        }

        return "0.5.2";
    }

    public string GetInstallChannelDisplayName()
    {
        return InstallChannel switch
        {
            AppInstallChannel.VelopackInstalled => _loc.Get("UpdateChannel_Velopack"),
            AppInstallChannel.Scoop => _loc.Get("UpdateChannel_Scoop"),
            AppInstallChannel.Chocolatey => _loc.Get("UpdateChannel_Chocolatey"),
            AppInstallChannel.Portable => _loc.Get("UpdateChannel_Portable"),
            _ => _loc.Get("UpdateChannel_Development"),
        };
    }

    public async Task CheckForUpdatesAsync(bool userInitiated)
    {
        if (_disposed)
        {
            return;
        }

        if (!IsSelfUpdateSupported || _updateManager is null)
        {
            _statusKind = UpdateStatusKind.UnsupportedChannel;
            NotifyStateChanged();
            return;
        }

        if (Interlocked.CompareExchange(ref _operationActive, 1, 0) != 0)
        {
            return;
        }

        try
        {
            await CheckForUpdatesCoreAsync(userInitiated).ConfigureAwait(false);
        }
        finally
        {
            Interlocked.Exchange(ref _operationActive, 0);
        }
    }

    public async Task DownloadUpdatesAsync(CancellationToken ct = default)
    {
        if (_disposed || !IsSelfUpdateSupported || _updateManager is null)
        {
            return;
        }

        if (UpdateReadyToRestart || _pendingUpdate is null)
        {
            return;
        }

        if (Interlocked.CompareExchange(ref _operationActive, 1, 0) != 0)
        {
            return;
        }

        try
        {
            await DownloadUpdatesCoreAsync(userInitiated: true, ct).ConfigureAwait(false);
        }
        finally
        {
            Interlocked.Exchange(ref _operationActive, 0);
        }
    }

    public void ApplyUpdatesAndRestart()
    {
        if (_disposed || !IsSelfUpdateSupported || _updateManager is null)
        {
            return;
        }

        VelopackAsset? target = _updateManager.UpdatePendingRestart ?? _pendingAsset ?? _pendingUpdate?.TargetFullRelease;
        if (target is null)
        {
            return;
        }

        try
        {
            _updateManager.ApplyUpdatesAndRestart(target);
        }
        catch (Exception ex)
        {
            Debug.WriteLine($"ForgeCue ApplyUpdatesAndRestart failed: {ex}");
            _lastErrorMessage = ex.Message;
            _statusKind = UpdateStatusKind.Error;
            NotifyStateChanged();
        }
    }

    /// <summary>
    /// Executes the configured startup update policy without ever throwing unhandled exceptions:
    /// <list type="bullet">
    ///   <item><description><c>disabled</c>: skips network check completely.</description></item>
    ///   <item><description><c>default</c>: checks in background and notifies when an update is available.</description></item>
    ///   <item><description><c>enabled</c>: checks, downloads silently in background, and notifies when ready to restart.</description></item>
    /// </list>
    /// </summary>
    public async Task RunStartupPolicyCheckAsync(string policy, bool notify)
    {
        if (_disposed || !IsSelfUpdateSupported || _updateManager is null)
        {
            return;
        }

        string normalizedPolicy = (policy ?? "default").Trim().ToLowerInvariant();
        if (normalizedPolicy == "disabled")
        {
            return;
        }

        if (Interlocked.CompareExchange(ref _operationActive, 1, 0) != 0)
        {
            return;
        }

        try
        {
            await CheckForUpdatesCoreAsync(userInitiated: false).ConfigureAwait(false);

            if (_disposed)
            {
                return;
            }

            if (UpdateReadyToRestart && !string.IsNullOrWhiteSpace(AvailableVersion))
            {
                if (notify)
                {
                    NotifyUpdateAvailable(AvailableVersion);
                }
                return;
            }

            if (_pendingUpdate is null || string.IsNullOrWhiteSpace(AvailableVersion))
            {
                return;
            }

            if (normalizedPolicy == "enabled")
            {
                await DownloadUpdatesCoreAsync(userInitiated: false, CancellationToken.None).ConfigureAwait(false);
                if (!_disposed && UpdateReadyToRestart && notify && !string.IsNullOrWhiteSpace(AvailableVersion))
                {
                    NotifyUpdateAvailable(AvailableVersion);
                }
            }
            else if (notify)
            {
                NotifyUpdateAvailable(AvailableVersion);
            }
        }
        catch (Exception ex)
        {
            Debug.WriteLine($"ForgeCue startup update policy failed: {ex}");
        }
        finally
        {
            Interlocked.Exchange(ref _operationActive, 0);
        }
    }

    private async Task CheckForUpdatesCoreAsync(bool userInitiated)
    {
        if (_updateManager is null || _disposed)
        {
            return;
        }

        IsChecking = true;
        _lastErrorMessage = null;
        _statusKind = UpdateStatusKind.Checking;
        NotifyStateChanged();

        try
        {
            UpdateInfo? updateInfo = await _updateManager.CheckForUpdatesAsync().ConfigureAwait(false);
            if (_disposed)
            {
                return;
            }

            if (updateInfo is null)
            {
                if (_updateManager.UpdatePendingRestart is VelopackAsset existingPending)
                {
                    _pendingAsset = existingPending;
                    AvailableVersion = existingPending.Version.ToString();
                    UpdateReadyToRestart = true;
                    DownloadProgress = 100;
                    _statusKind = UpdateStatusKind.ReadyToRestart;
                }
                else
                {
                    _pendingUpdate = null;
                    _pendingAsset = null;
                    AvailableVersion = null;
                    UpdateReadyToRestart = false;
                    DownloadProgress = 0;
                    _statusKind = UpdateStatusKind.UpToDate;
                }
            }
            else
            {
                _pendingUpdate = updateInfo;
                _pendingAsset = updateInfo.TargetFullRelease;
                string targetVersion = updateInfo.TargetFullRelease.Version.ToString();
                AvailableVersion = targetVersion;

                VelopackAsset? alreadyDownloaded = _updateManager.UpdatePendingRestart;
                if (alreadyDownloaded is not null &&
                    string.Equals(alreadyDownloaded.Version.ToString(), targetVersion, StringComparison.OrdinalIgnoreCase))
                {
                    _pendingAsset = alreadyDownloaded;
                    UpdateReadyToRestart = true;
                    DownloadProgress = 100;
                    _statusKind = UpdateStatusKind.ReadyToRestart;
                }
                else
                {
                    UpdateReadyToRestart = false;
                    DownloadProgress = 0;
                    _statusKind = UpdateStatusKind.UpdateAvailable;
                }
            }
        }
        catch (Exception ex)
        {
            Debug.WriteLine($"ForgeCue CheckForUpdatesAsync failed: {ex}");
            if (userInitiated)
            {
                _lastErrorMessage = ex.Message;
                _statusKind = UpdateStatusKind.Error;
            }
            else
            {
                _lastErrorMessage = null;
                _statusKind = UpdateReadyToRestart
                    ? UpdateStatusKind.ReadyToRestart
                    : UpdateStatusKind.Idle;
            }
        }
        finally
        {
            IsChecking = false;
            NotifyStateChanged();
        }
    }

    private async Task DownloadUpdatesCoreAsync(bool userInitiated, CancellationToken ct)
    {
        if (_updateManager is null || _pendingUpdate is null || _disposed)
        {
            return;
        }

        IsDownloading = true;
        DownloadProgress = 0;
        _lastErrorMessage = null;
        _statusKind = UpdateStatusKind.Downloading;
        NotifyStateChanged();

        int lastReportedProgress = -1;

        try
        {
            await _updateManager.DownloadUpdatesAsync(
                _pendingUpdate,
                progress =>
                {
                    int clamped = Math.Clamp(progress, 0, 100);
                    if (clamped != lastReportedProgress)
                    {
                        lastReportedProgress = clamped;
                        DownloadProgress = clamped;
                        NotifyStateChanged();
                    }
                },
                ct).ConfigureAwait(false);

            if (_disposed)
            {
                return;
            }

            _pendingAsset = _updateManager.UpdatePendingRestart ?? _pendingUpdate.TargetFullRelease;
            AvailableVersion = _pendingAsset.Version.ToString();
            DownloadProgress = 100;
            UpdateReadyToRestart = true;
            _statusKind = UpdateStatusKind.ReadyToRestart;
        }
        catch (OperationCanceledException)
        {
            DownloadProgress = 0;
            _statusKind = _pendingUpdate is not null
                ? UpdateStatusKind.UpdateAvailable
                : UpdateStatusKind.Idle;
        }
        catch (Exception ex)
        {
            Debug.WriteLine($"ForgeCue DownloadUpdatesAsync failed: {ex}");
            DownloadProgress = 0;
            if (userInitiated)
            {
                _lastErrorMessage = ex.Message;
                _statusKind = UpdateStatusKind.Error;
            }
            else
            {
                _lastErrorMessage = null;
                _statusKind = _pendingUpdate is not null
                    ? UpdateStatusKind.UpdateAvailable
                    : UpdateStatusKind.Idle;
            }
        }
        finally
        {
            IsDownloading = false;
            NotifyStateChanged();
        }
    }

    private string FormatStatusMessage()
    {
        return _statusKind switch
        {
            UpdateStatusKind.UnsupportedChannel => InstallChannel switch
            {
                AppInstallChannel.Scoop => _loc.Get("UpdateStatus_UnsupportedScoop"),
                AppInstallChannel.Chocolatey => _loc.Get("UpdateStatus_UnsupportedChocolatey"),
                AppInstallChannel.Portable => _loc.Get("UpdateStatus_UnsupportedPortable"),
                _ => _loc.Get("UpdateStatus_UnsupportedDev"),
            },
            UpdateStatusKind.Checking => _loc.Get("UpdateStatus_Checking"),
            UpdateStatusKind.UpToDate => _loc.Format("UpdateStatus_UpToDate", CurrentVersion),
            UpdateStatusKind.UpdateAvailable => _loc.Format("UpdateStatus_Available", AvailableVersion ?? string.Empty),
            UpdateStatusKind.Downloading => _loc.Format("UpdateStatus_Downloading", AvailableVersion ?? string.Empty, DownloadProgress),
            UpdateStatusKind.ReadyToRestart => _loc.Format("UpdateStatus_ReadyToRestart", AvailableVersion ?? string.Empty),
            UpdateStatusKind.Error => _loc.Format("UpdateStatus_Error", _lastErrorMessage ?? string.Empty),
            _ => _loc.Format("UpdateStatus_Idle", CurrentVersion),
        };
    }

    private void NotifyStateChanged()
    {
        if (_disposed)
        {
            return;
        }

        if (_dispatcher.HasThreadAccess)
        {
            StateChanged?.Invoke();
        }
        else
        {
            _dispatcher.TryEnqueue(() =>
            {
                if (!_disposed)
                {
                    StateChanged?.Invoke();
                }
            });
        }
    }

    private void NotifyUpdateAvailable(string version)
    {
        if (_disposed)
        {
            return;
        }

        if (_dispatcher.HasThreadAccess)
        {
            UpdateAvailableForNotification?.Invoke(version);
        }
        else
        {
            _dispatcher.TryEnqueue(() =>
            {
                if (!_disposed)
                {
                    UpdateAvailableForNotification?.Invoke(version);
                }
            });
        }
    }

    public void Dispose()
    {
        _disposed = true;
    }
}
