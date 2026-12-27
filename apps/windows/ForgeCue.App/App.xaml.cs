using ForgeCue.App.Services;
using ForgeCue.App.ViewModels;
using ForgeCue.App.Views;
using ForgeCue.Core;
using Microsoft.UI.Dispatching;
using Microsoft.UI.Xaml;
using Microsoft.Windows.AppLifecycle;

namespace ForgeCue.App;

public partial class App : Application
{
    private const string SingleInstanceKey = "ForgeCue-Main";

    private DispatcherQueue? _uiDispatcher;
    private AppInstance? _mainInstance;
    private DemoMockServer? _demoServer;
    private AppStateController? _controller;
    private MainWindow? _mainWindow;
    private TrayIconService? _trayIconService;
    private TrayFlyoutWindow? _trayFlyout;
    private ToastNotificationService? _toastService;
    private PowerAndNetworkService? _powerService;
    private UpdateService? _updateService;
    private bool _exiting;

    public App()
    {
        InitializeComponent();
    }

    protected override async void OnLaunched(LaunchActivatedEventArgs args)
    {
        try
        {
            _uiDispatcher = DispatcherQueue.GetForCurrentThread();
            string[] cliArgs = Environment.GetCommandLineArgs();
            string? screenshotDir = ParseCliValueArg(cliArgs, "--screenshot-demo");
            string? showcaseDir = ParseCliValueArg(cliArgs, "--screenshot-showcase");
            bool startMinimized = cliArgs.Any(a => string.Equals(a, "--minimized", StringComparison.OrdinalIgnoreCase));

            if (!string.IsNullOrWhiteSpace(showcaseDir))
            {
                FluentIconHelper.IsDemoMode = true;
                await RunScreenshotShowcaseAsync(showcaseDir);
                return;
            }

            if (!string.IsNullOrWhiteSpace(screenshotDir))
            {
                FluentIconHelper.IsDemoMode = true;
                await RunScreenshotDemoAsync(screenshotDir);
                return;
            }

            FluentIconHelper.IsDemoMode = false;

            AppInstance mainInstance = AppInstance.FindOrRegisterForKey(SingleInstanceKey);
            if (!mainInstance.IsCurrent)
            {
                AppActivationArguments activationArgs = AppInstance.GetCurrent().GetActivatedEventArgs();
                await mainInstance.RedirectActivationToAsync(activationArgs);
                Exit();
                return;
            }

            _mainInstance = mainInstance;
            _mainInstance.Activated += OnMainInstanceActivated;

            await RunNormalApplicationAsync(startMinimized);
        }
        catch (Exception ex)
        {
            System.Diagnostics.Debug.WriteLine($"ForgeCue launch failed: {ex}");
            if (_controller is not null)
            {
                _controller.ReportError(ex.Message);
            }
            else
            {
                await ShutdownAndExitAsync();
            }
        }
    }

    private void OnMainInstanceActivated(object? sender, AppActivationArguments e)
    {
        _uiDispatcher?.TryEnqueue(() =>
        {
            if (_exiting)
            {
                return;
            }

            try
            {
                if (_trayFlyout is not null && _trayFlyout.AppWindow.IsVisible)
                {
                    _trayFlyout.AppWindow.Hide();
                }
                _mainWindow?.BringToForeground();
            }
            catch
            {
                // Ignore activation races during startup/shutdown.
            }
        });
    }

    private static string? ParseCliValueArg(string[] cliArgs, string flagName)
    {
        string prefix = flagName + "=";
        for (int i = 0; i < cliArgs.Length; i++)
        {
            if (string.Equals(cliArgs[i], flagName, StringComparison.OrdinalIgnoreCase) &&
                i + 1 < cliArgs.Length)
            {
                return cliArgs[i + 1];
            }

            if (cliArgs[i].StartsWith(prefix, StringComparison.OrdinalIgnoreCase))
            {
                return cliArgs[i][prefix.Length..];
            }
        }
        return null;
    }

    private async Task RunNormalApplicationAsync(bool startMinimized)
    {
        var loc = new LocalizationService();
        var client = new ForgeCueClient(new CabiEngineConfig
        {
            InMemoryStorage = false,
            InMemoryCredentials = false,
            EnableBackgroundScheduler = true,
        });

        DispatcherQueue dispatcher = _uiDispatcher ?? DispatcherQueue.GetForCurrentThread();
        _controller = new AppStateController(client, loc, dispatcher);
        _controller.InitializeCoreStateAndSubscribe();

        _updateService = new UpdateService(loc, dispatcher);
        _updateService.UpdateAvailableForNotification += OnUpdateAvailableForNotification;

        _mainWindow = new MainWindow(_controller, isDemoMode: false, updateService: _updateService);
        nint hwnd = WinRT.Interop.WindowNative.GetWindowHandle(_mainWindow);

        _trayIconService = new TrayIconService(hwnd, loc, enableTrayIcon: true);
        _trayIconService.ApplyTheme(_mainWindow.CurrentRequestedTheme);
        _trayFlyout = new TrayFlyoutWindow(_controller, _trayIconService);
        _trayFlyout.ApplyTheme(_mainWindow.CurrentRequestedTheme, _mainWindow.IsDarkDimmed);

        _mainWindow.EffectiveThemeChanged += OnMainWindowEffectiveThemeChanged;

        _trayFlyout.OpenMainWindowRequested += () => _mainWindow?.BringToForeground();
        _trayFlyout.OpenSettingsRequested += () =>
        {
            if (_mainWindow is null) return;
            _mainWindow.BringToForeground();
            _mainWindow.ShowSettings();
        };

        _trayIconService.PrimaryClicked += () => dispatcher.TryEnqueue(() =>
        {
            if (!_exiting)
            {
                _trayFlyout?.ToggleVisibility();
            }
        });
        _trayIconService.DoubleClicked += () => dispatcher.TryEnqueue(() =>
        {
            if (_exiting) return;
            if (_trayFlyout is not null && _trayFlyout.AppWindow.IsVisible)
            {
                _trayFlyout.AppWindow.Hide();
            }
            _mainWindow?.BringToForeground();
        });
        _trayIconService.OpenRequested += () => dispatcher.TryEnqueue(() =>
        {
            if (!_exiting)
            {
                _mainWindow?.BringToForeground();
            }
        });
        _trayIconService.RefreshRequested += () => dispatcher.TryEnqueue(async () =>
        {
            try
            {
                if (!_exiting && _controller is not null)
                {
                    await _controller.RefreshAsync(force: true);
                }
            }
            catch (Exception ex)
            {
                _controller?.ReportError(ex.Message);
            }
        });
        _trayIconService.MarkAllReadRequested += () => dispatcher.TryEnqueue(async () =>
        {
            try
            {
                if (!_exiting && _controller is not null)
                {
                    await _controller.MarkAllAsync(asDone: false);
                }
            }
            catch (Exception ex)
            {
                _controller?.ReportError(ex.Message);
            }
        });
        _trayIconService.SettingsRequested += () => dispatcher.TryEnqueue(() =>
        {
            if (_exiting || _mainWindow is null) return;
            _mainWindow.BringToForeground();
            _mainWindow.ShowSettings();
        });
        _trayIconService.ExitRequested += () => dispatcher.TryEnqueue(async () =>
        {
            try
            {
                await ShutdownAndExitAsync();
            }
            catch (Exception ex)
            {
                System.Diagnostics.Debug.WriteLine($"ForgeCue exit failed: {ex}");
            }
        });

        _powerService = new PowerAndNetworkService(client, hwnd, _trayIconService);
        bool initialHotKeyOk = _powerService.UpdateGlobalHotKey(
            _controller.Config.Platform.KeyboardShortcut,
            _controller.Config.Platform.OpenShortcut);
        _controller.SetHotKeyRegistrationState(initialHotKeyOk);
        _powerService.GlobalHotKeyTriggered += () => dispatcher.TryEnqueue(() =>
        {
            if (!_exiting)
            {
                _trayFlyout?.ToggleVisibility();
            }
        });

        _toastService = new ToastNotificationService(loc);
        // Subscribe BEFORE Initialize() so cold-start toast activations are never dropped.
        _toastService.ActionInvoked += (action, accountId, notificationId) =>
        {
            dispatcher.TryEnqueue(async () =>
            {
                try
                {
                    if (_exiting || _controller is null) return;

                    if (!client.IsRunning)
                    {
                        await _controller.StartEngineAsync();
                    }

                    if (action == "mark_read" && !string.IsNullOrEmpty(accountId) && !string.IsNullOrEmpty(notificationId))
                    {
                        CabiBulkActionReport report = await client.MarkAsReadAsync(accountId, [notificationId]);
                        if (report.FirstError is not null)
                        {
                            _controller.ReportError(report.FirstError.Message);
                        }
                        _controller.ReloadFromEngine();
                    }
                    else if (action == "open" && !string.IsNullOrEmpty(accountId) && !string.IsNullOrEmpty(notificationId))
                    {
                        // Rust Core `open` already launches the resolved URL in the system browser.
                        _ = await client.OpenNotificationAsync(accountId, notificationId);
                        _controller.ReloadFromEngine();
                    }
                    else if (action == "open_updates")
                    {
                        _mainWindow?.BringToForeground();
                        _mainWindow?.ShowSettings("general");
                    }
                    else
                    {
                        _mainWindow?.BringToForeground();
                    }
                }
                catch (Exception ex)
                {
                    _controller?.ReportError(ex.Message);
                }
            });
        };
        _toastService.Initialize();

        _controller.StateChanged += OnControllerStateChanged;
        _controller.NewNotificationsArrived += OnNewNotificationsArrived;
        _controller.NotificationsCleared += OnNotificationsCleared;
        _controller.ConfigUpdated += OnControllerConfigUpdated;
        _mainWindow.TestNotificationRequested += OnTestNotificationRequested;

        // Hide to tray on user close; real teardown only happens via ExitRequested or OS shutdown.
        _mainWindow.AppWindow.Closing += (_, closingArgs) =>
        {
            if (!_exiting)
            {
                closingArgs.Cancel = true;
                _mainWindow.AppWindow.Hide();
            }
        };

        _mainWindow.Closed += async (_, _) =>
        {
            try
            {
                if (!_exiting)
                {
                    await ShutdownAndExitAsync();
                }
            }
            catch (Exception ex)
            {
                System.Diagnostics.Debug.WriteLine($"ForgeCue window close cleanup failed: {ex}");
            }
        };

        UpdateTrayBadge();

        // Start background engine schedulers only AFTER Core subscriptions & App hooks are wired.
        await _controller.StartEngineAsync();

        if (!startMinimized)
        {
            _mainWindow.Activate();
        }

        // Run background Velopack update policy check in normal (non-demo) mode after engine startup.
        _ = RunStartupUpdateCheckAsync();
    }

    private async Task RunStartupUpdateCheckAsync()
    {
        try
        {
            if (_exiting || _updateService is null || _controller is null)
            {
                return;
            }

            await _updateService.RunStartupPolicyCheckAsync(
                _controller.Config.Platform.AutomaticUpdates,
                _controller.Config.Platform.ShowUpdateNotifications);
        }
        catch (Exception ex)
        {
            System.Diagnostics.Debug.WriteLine($"ForgeCue startup update check failed: {ex}");
        }
    }

    private void OnUpdateAvailableForNotification(string version)
    {
        if (_exiting || _controller is null || _toastService is null || _updateService is null)
        {
            return;
        }

        if (_controller.Config.Platform.ShowUpdateNotifications)
        {
            _toastService.ShowUpdateAvailableNotification(version, _updateService.UpdateReadyToRestart);
        }
    }

    private void OnMainWindowEffectiveThemeChanged(ElementTheme requestedTheme, bool isDarkDimmed)
    {
        if (!_exiting)
        {
            _trayFlyout?.ApplyTheme(requestedTheme, isDarkDimmed);
            _trayIconService?.ApplyTheme(requestedTheme);
        }
    }

    private void OnControllerStateChanged()
    {
        UpdateTrayBadge();
    }

    private void OnNewNotificationsArrived(IReadOnlyList<CabiNotification> items)
    {
        if (_exiting || _controller is null || _toastService is null)
        {
            return;
        }

        if (_controller.Config.Platform.ShowNotifications)
        {
            _toastService.ShowNewNotifications(
                items,
                _controller.Config.Platform.PlaySound,
                _controller.Config.Platform.NotificationVolume);
        }
    }

    private async void OnNotificationsCleared(IReadOnlyList<string> compositeKeys, bool hasRemainingUnread)
    {
        if (_exiting || _toastService is null)
        {
            return;
        }

        try
        {
            await _toastService.WithdrawNotificationsAsync(compositeKeys, hasRemainingUnread);
        }
        catch (Exception ex)
        {
            System.Diagnostics.Debug.WriteLine($"ForgeCue toast withdrawal failed: {ex}");
        }
    }

    private bool OnTestNotificationRequested(bool playSound, int volume)
    {
        if (_exiting || _toastService is null)
        {
            return false;
        }

        return _toastService.ShowTestNotification(playSound, volume);
    }

    private void OnControllerConfigUpdated(ForgeCueConfigDocument cfg)
    {
        if (_exiting || _controller is null)
        {
            return;
        }

        if (_powerService is not null)
        {
            bool ok = _powerService.UpdateGlobalHotKey(cfg.Platform.KeyboardShortcut, cfg.Platform.OpenShortcut);
            _controller.SetHotKeyRegistrationState(ok);
        }

        if (_mainWindow is not null)
        {
            _trayFlyout?.ApplyTheme(_mainWindow.CurrentRequestedTheme, _mainWindow.IsDarkDimmed);
            _trayIconService?.ApplyTheme(_mainWindow.CurrentRequestedTheme);
        }

        UpdateTrayBadge();
    }

    private void UpdateTrayBadge()
    {
        if (_exiting || _trayIconService is null || _controller is null)
        {
            return;
        }

        CabiStateSnapshot snap = _controller.Snapshot;
        ulong count = _controller.Config.Platform.ShowNotificationsCountInTray ? snap.BadgeCount : 0UL;
        string effectiveStatus = _controller.SyncProgress.InProgress || string.Equals(snap.Status, "loading", StringComparison.OrdinalIgnoreCase)
            ? "loading"
            : (!snap.IsOnline || string.Equals(snap.Status, "offline", StringComparison.OrdinalIgnoreCase))
                ? "offline"
                : (snap.FailedAccountCount > 0 || snap.GlobalError is not null)
                    ? "error"
                    : snap.IsPaused
                        ? "paused"
                        : snap.Status;

        _trayIconService.UpdateBadge(count, effectiveStatus);
    }

    private async Task RunScreenshotShowcaseAsync(string outDir)
    {
        int exitCode = 0;

        try
        {
            Directory.CreateDirectory(outDir);

            _demoServer = new DemoMockServer();
            var loc = new LocalizationService();
            loc.SetLockedLanguage("en");

            var client = new ForgeCueClient(new CabiEngineConfig
            {
                InMemoryStorage = true,
                InMemoryCredentials = true,
                EnableBackgroundScheduler = false,
                GithubApiBaseOverride = $"{_demoServer.BaseUrl}/",
            });

            DispatcherQueue dispatcher = DispatcherQueue.GetForCurrentThread();
            _controller = new AppStateController(client, loc, dispatcher);
            await _controller.InitializeAsync();
            loc.SetLockedLanguage("en");
            await _demoServer.SeedEngineAsync(client);
            _controller.ReloadFromEngine();

            _mainWindow = new MainWindow(_controller, isDemoMode: true);
            _mainWindow.ResizeToDips(1280, 820);
            _mainWindow.ApplyTheme(ElementTheme.Light);
            _mainWindow.Activate();
            _mainWindow.ShowInbox();
            _mainWindow.RefreshShellState();
            _mainWindow.SelectInboxNotificationByIdentifier("#1337");
            // Allow async XAML BitmapImage decoding (titlebar ForgeCue-48.png) to finish before capture 1.
            await Task.Delay(1200);
            if (_mainWindow.CaptureRoot is FrameworkElement warmupRoot)
            {
                await ScreenshotCaptureService.WaitForFramesAsync(warmupRoot, frameCount: 8);
            }

            void SetDemoConfigTheme(string themeSlug, ElementTheme visualTheme)
            {
                ForgeCueConfigDocument cfg = _controller!.Client.GetConfig();
                cfg.Ui.Theme = themeSlug;
                _controller.SaveConfig(cfg);
                _mainWindow!.ApplyTheme(visualTheme);
            }

            // 1. windows-light.png (raw full-bleed HiDPI Light Mica window, hero PR #1337 selected)
            SetDemoConfigTheme("LIGHT", ElementTheme.Light);
            _mainWindow.ShowInbox();
            _mainWindow.RefreshShellState();
            _mainWindow.SelectInboxNotificationByIdentifier("#1337");
            await Task.Delay(450);
            await ScreenshotCaptureService.CaptureWindowToPngAsync(
                _mainWindow,
                _mainWindow.CaptureRoot,
                Path.Combine(outDir, "windows-light.png"),
                isDarkTheme: false,
                isAcrylic: false,
                includeCaptionButtons: true,
                preferLiveDwm: false,
                includeChromeMat: false);

            // 2. windows-dark.png (raw full-bleed HiDPI Dark Mica window, hero PR #1337 selected)
            SetDemoConfigTheme("DARK", ElementTheme.Dark);
            _mainWindow.RefreshShellState();
            _mainWindow.SelectInboxNotificationByIdentifier("#1337");
            await Task.Delay(450);
            await ScreenshotCaptureService.CaptureWindowToPngAsync(
                _mainWindow,
                _mainWindow.CaptureRoot,
                Path.Combine(outDir, "windows-dark.png"),
                isDarkTheme: true,
                isAcrylic: false,
                includeCaptionButtons: true,
                preferLiveDwm: false,
                includeChromeMat: false);

            // 3 & 4. DesktopAcrylic Tray Flyout Light & Dark (raw full-bleed HiDPI)
            _trayFlyout = new TrayFlyoutWindow(_controller, trayService: null)
            {
                SuppressAutoHide = true,
            };
            SetDemoConfigTheme("LIGHT", ElementTheme.Light);
            _trayFlyout.ApplyTheme(ElementTheme.Light);
            _trayFlyout.ShowAnchored();
            await Task.Delay(500);
            await ScreenshotCaptureService.CaptureWindowToPngAsync(
                _trayFlyout,
                _trayFlyout.Content,
                Path.Combine(outDir, "windows-flyout-light.png"),
                isDarkTheme: false,
                isAcrylic: true,
                includeCaptionButtons: false,
                preferLiveDwm: false,
                includeChromeMat: false);

            SetDemoConfigTheme("DARK", ElementTheme.Dark);
            _trayFlyout.ApplyTheme(ElementTheme.Dark);
            await Task.Delay(500);
            await ScreenshotCaptureService.CaptureWindowToPngAsync(
                _trayFlyout,
                _trayFlyout.Content,
                Path.Combine(outDir, "windows-flyout-dark.png"),
                isDarkTheme: true,
                isAcrylic: true,
                includeCaptionButtons: false,
                preferLiveDwm: false,
                includeChromeMat: false);

            _trayFlyout.Close();
            _trayFlyout = null;
        }
        catch (Exception ex)
        {
            exitCode = 1;
            try
            {
                File.WriteAllText(Path.Combine(outDir, "screenshot-showcase-error.txt"), ex.ToString());
            }
            catch
            {
                // Ignore logging errors.
            }
        }
        finally
        {
            await CleanupResourcesAsync();
            Environment.Exit(exitCode);
        }
    }

    private async Task RunScreenshotDemoAsync(string outDir)
    {
        int exitCode = 0;

        try
        {
            Directory.CreateDirectory(outDir);

            _demoServer = new DemoMockServer();
            var loc = new LocalizationService();
            // Lock deterministic English before & across InitializeAsync() so VM OS locale never bleeds
            loc.SetLockedLanguage("en");

            var client = new ForgeCueClient(new CabiEngineConfig
            {
                InMemoryStorage = true,
                InMemoryCredentials = true,
                EnableBackgroundScheduler = false,
                GithubApiBaseOverride = $"{_demoServer.BaseUrl}/",
            });

            DispatcherQueue dispatcher = DispatcherQueue.GetForCurrentThread();
            _controller = new AppStateController(client, loc, dispatcher);
            await _controller.InitializeAsync();
            loc.SetLockedLanguage("en");
            await _demoServer.SeedEngineAsync(client);
            _controller.ReloadFromEngine();

            _mainWindow = new MainWindow(_controller, isDemoMode: true);
            _mainWindow.ResizeToDips(1280, 820);
            _mainWindow.ApplyTheme(ElementTheme.Light);
            _mainWindow.Activate();
            _mainWindow.ShowInbox();
            _mainWindow.RefreshShellState();
            _mainWindow.SelectInboxNotificationByIdentifier("#1337");
            // Allow async XAML BitmapImage decoding (titlebar ForgeCue-48.png) to finish before capture 1.
            await Task.Delay(1200);
            if (_mainWindow.CaptureRoot is FrameworkElement warmupRoot)
            {
                await ScreenshotCaptureService.WaitForFramesAsync(warmupRoot, frameCount: 8);
            }

            async Task CaptureMainAsync(string fileName, bool isDark)
            {
                await ScreenshotCaptureService.CaptureWindowToPngAsync(
                    _mainWindow!,
                    _mainWindow!.CaptureRoot,
                    Path.Combine(outDir, fileName),
                    isDarkTheme: isDark,
                    isAcrylic: false,
                    includeCaptionButtons: true,
                    preferLiveDwm: false);
            }

            void SetDemoConfigTheme(string themeSlug, ElementTheme visualTheme)
            {
                ForgeCueConfigDocument cfg = _controller!.Client.GetConfig();
                cfg.Ui.Theme = themeSlug;
                _controller.SaveConfig(cfg);
                _mainWindow!.ApplyTheme(visualTheme);
            }

            // 1. win-inbox-light.png (1280x820, en-US, rich GitHub PR #1337 selected)
            SetDemoConfigTheme("LIGHT", ElementTheme.Light);
            _mainWindow.ShowInbox();
            _mainWindow.RefreshShellState();
            _mainWindow.SelectInboxNotificationByIdentifier("#1337");
            await Task.Delay(400);
            await CaptureMainAsync("win-inbox-light.png", isDark: false);

            // 2. win-inbox-issue-fields-light.png (1280x820, en-US, GitHub Issue #1 with IssueFields + Sub-issues)
            _mainWindow.SelectInboxNotificationByIdentifier("#1");
            await Task.Delay(350);
            await CaptureMainAsync("win-inbox-issue-fields-light.png", isDark: false);

            // 3. win-inbox-banner-error-light.png (1280x820, en-US, non-blocking StatusInfoBar error banner)
            _mainWindow.SelectInboxNotificationByIdentifier("#1337");
            _controller.ReportError("Rate limit exceeded on github.com — next sync retry scheduled in 60s.");
            await Task.Delay(350);
            await CaptureMainAsync("win-inbox-banner-error-light.png", isDark: false);
            _controller.ClearBannerError();
            await Task.Delay(250);

            // 4. win-inbox-filter-flyout-light.png (1280x820, en-US, FilterActiveDot + open MenuFlyout)
            _controller.SetShowRead(true);
            _mainWindow.SelectInboxNotificationByIdentifier("#1337");
            await Task.Delay(250);
            _mainWindow.OpenInboxFilterFlyout();
            await Task.Delay(350);
            await CaptureMainAsync("win-inbox-filter-flyout-light.png", isDark: false);
            _mainWindow.CloseInboxFilterFlyout();
            _controller.SetShowRead(false);
            await Task.Delay(250);

            // 5. win-inbox-dark.png (1280x820, en-US, Dark Mica, rich GitHub PR #1337 selected)
            SetDemoConfigTheme("DARK", ElementTheme.Dark);
            _mainWindow.RefreshShellState();
            _mainWindow.SelectInboxNotificationByIdentifier("#1337");
            await Task.Delay(450);
            await CaptureMainAsync("win-inbox-dark.png", isDark: true);

            // 6. win-inbox-gotify-confirm-dark.png (1280x820, en-US, Dark Mica, Gotify delete confirmation dialog)
            _mainWindow.SelectInboxNotificationByForge("gotify");
            await Task.Delay(300);
            Microsoft.UI.Xaml.Controls.ContentDialog gotifyConfirm = _controller.CreateGotifyDeleteConfirmDialog(
                _mainWindow.CaptureRoot.XamlRoot,
                ElementTheme.Dark);
            var gotifyDialogTask = gotifyConfirm.ShowAsync();
            await Task.Delay(450);
            await CaptureMainAsync("win-inbox-gotify-confirm-dark.png", isDark: true);
            gotifyConfirm.Hide();
            try { await gotifyDialogTask; } catch { }
            await Task.Delay(200);

            // 7 & 8. Narrow responsive inbox states (680x820, Dark Mica — list view & reading pane)
            _mainWindow.ResizeToDips(680, 820);
            _mainWindow.SetNavPaneOpen(false);
            _mainWindow.SelectInboxNotificationByIdentifier("#1337");
            _mainWindow.SetInboxNarrowDetailVisible(false);
            await Task.Delay(450);
            await CaptureMainAsync("win-inbox-narrow-list-dark.png", isDark: true);

            _mainWindow.SetInboxNarrowDetailVisible(true);
            await Task.Delay(400);
            await CaptureMainAsync("win-inbox-narrow-detail-dark.png", isDark: true);

            // Restore wide 1280x820 layout (allow AppWindow resize layout pass before re-expanding NavigationView)
            _mainWindow.SetInboxNarrowDetailVisible(false);
            _mainWindow.ResizeToDips(1280, 820);
            await Task.Delay(300);
            _mainWindow.SetNavPaneOpen(true);
            await Task.Delay(300);

            // 9. win-settings-light.png (1280x820, en-US, General tab)
            SetDemoConfigTheme("LIGHT", ElementTheme.Light);
            _mainWindow.ShowSettings("general");
            _mainWindow.ConfigureSettingsDemoExpansion("general");
            _mainWindow.RefreshShellState();
            await Task.Delay(450);
            await CaptureMainAsync("win-settings-light.png", isDark: false);

            // 10. win-settings-filters-light.png (1280x820, en-US, Filters tab with active include/exclude tokens)
            {
                ForgeCueConfigDocument filterCfg = _controller.Client.GetConfig();
                filterCfg.Filters.IncludeSearchTokens = ["org:compiler-club"];
                filterCfg.Filters.ExcludeSearchTokens = ["author:dependabot[bot]"];
                _controller.SaveConfig(filterCfg);
                _mainWindow.ApplyTheme(ElementTheme.Light);
            }
            _mainWindow.ShowSettings("filters");
            await Task.Delay(400);
            await CaptureMainAsync("win-settings-filters-light.png", isDark: false);
            {
                ForgeCueConfigDocument cleanCfg = _controller.Client.GetConfig();
                cleanCfg.Filters.IncludeSearchTokens = [];
                cleanCfg.Filters.ExcludeSearchTokens = [];
                _controller.SaveConfig(cleanCfg);
            }

            // 11. win-settings-dark.png (1280x820, en-US, Dark Mica, General tab)
            SetDemoConfigTheme("DARK", ElementTheme.Dark);
            _mainWindow.ShowSettings("general");
            _mainWindow.ConfigureSettingsDemoExpansion("general");
            _mainWindow.RefreshShellState();
            await Task.Delay(450);
            await CaptureMainAsync("win-settings-dark.png", isDark: true);

            // 12. win-settings-notifications-dark.png (1280x820, en-US, Dark Mica, Notifications tab expanded)
            _mainWindow.ShowSettings("notifications");
            _mainWindow.ConfigureSettingsDemoExpansion("notifications");
            await Task.Delay(400);
            await CaptureMainAsync("win-settings-notifications-dark.png", isDark: true);

            // 13. win-settings-accounts-dark.png (1280x820, en-US, Dark Mica, Accounts tab with first card expanded)
            _mainWindow.ShowSettings("accounts");
            _mainWindow.ConfigureSettingsDemoExpansion("accounts");
            await Task.Delay(400);
            await CaptureMainAsync("win-settings-accounts-dark.png", isDark: true);

            // 14. win-settings-advanced-dark.png (1280x820, en-US, Dark Mica, Advanced tab with reset expander open)
            _mainWindow.ShowSettings("advanced");
            _mainWindow.ConfigureSettingsDemoExpansion("advanced");
            await Task.Delay(400);
            await CaptureMainAsync("win-settings-advanced-dark.png", isDark: true);

            // 15 & 16. Add Account 2-Step Wizard (Light, en-US)
            SetDemoConfigTheme("LIGHT", ElementTheme.Light);
            _mainWindow.ShowInbox();
            _mainWindow.SelectInboxNotificationByIdentifier("#1337");
            await Task.Delay(300);

            AddAccountDialog dialogLight = _mainWindow.CreateAddAccountDialog();
            dialogLight.ShowStep1();
            var showLightTask = dialogLight.ShowAsync();
            await Task.Delay(450);
            await CaptureMainAsync("win-add-account-step1-light.png", isDark: false);

            dialogLight.ShowStep2("github");
            await Task.Delay(350);
            await CaptureMainAsync("win-add-account-step2-light.png", isDark: false);

            dialogLight.Hide();
            try { await showLightTask; } catch { }
            await Task.Delay(200);

            // 17 & 18. Add Account 2-Step Wizard (Dark, en-US)
            SetDemoConfigTheme("DARK", ElementTheme.Dark);
            _mainWindow.ShowInbox();
            _mainWindow.SelectInboxNotificationByIdentifier("#1337");
            await Task.Delay(300);

            AddAccountDialog dialogDark = _mainWindow.CreateAddAccountDialog();
            dialogDark.ShowStep1();
            var showDarkTask = dialogDark.ShowAsync();
            await Task.Delay(450);
            await CaptureMainAsync("win-add-account-step1-dark.png", isDark: true);

            dialogDark.ShowStep2("github");
            await Task.Delay(350);
            await CaptureMainAsync("win-add-account-step2-dark.png", isDark: true);

            dialogDark.Hide();
            try { await showDarkTask; } catch { }
            await Task.Delay(200);

            // 19 & 20. Tray Flyout (en-US, Light & Dark DesktopAcrylic)
            _trayFlyout = new TrayFlyoutWindow(_controller, trayService: null)
            {
                SuppressAutoHide = true,
            };
            _trayFlyout.ApplyTheme(ElementTheme.Light);
            _trayFlyout.ShowAnchored();
            await Task.Delay(450);
            await ScreenshotCaptureService.CaptureWindowToPngAsync(
                _trayFlyout,
                _trayFlyout.Content,
                Path.Combine(outDir, "win-tray-flyout-light.png"),
                isDarkTheme: false,
                isAcrylic: true,
                includeCaptionButtons: false,
                preferLiveDwm: false);

            _trayFlyout.ApplyTheme(ElementTheme.Dark);
            await Task.Delay(450);
            await ScreenshotCaptureService.CaptureWindowToPngAsync(
                _trayFlyout,
                _trayFlyout.Content,
                Path.Combine(outDir, "win-tray-flyout-dark.png"),
                isDarkTheme: true,
                isAcrylic: true,
                includeCaptionButtons: false,
                preferLiveDwm: false);

            // 21 & 22. Tray Flyout (zh-CN, Light & Dark DesktopAcrylic)
            loc.SetLockedLanguage("zh-Hans");
            _controller.ReloadFromEngine();
            _trayFlyout.ApplyTheme(ElementTheme.Light);
            await Task.Delay(450);
            await ScreenshotCaptureService.CaptureWindowToPngAsync(
                _trayFlyout,
                _trayFlyout.Content,
                Path.Combine(outDir, "win-tray-flyout-zh-cn-light.png"),
                isDarkTheme: false,
                isAcrylic: true,
                includeCaptionButtons: false,
                preferLiveDwm: false);

            _trayFlyout.ApplyTheme(ElementTheme.Dark);
            await Task.Delay(450);
            await ScreenshotCaptureService.CaptureWindowToPngAsync(
                _trayFlyout,
                _trayFlyout.Content,
                Path.Combine(outDir, "win-tray-flyout-zh-cn-dark.png"),
                isDarkTheme: true,
                isAcrylic: true,
                includeCaptionButtons: false,
                preferLiveDwm: false);

            _trayFlyout.Close();
            _trayFlyout = null;

            // 23. win-inbox-zh-cn.png (1280x820, zh-CN, Light Mica, expanded nav)
            SetDemoConfigTheme("LIGHT", ElementTheme.Light);
            _mainWindow.SetNavPaneOpen(true);
            _mainWindow.RefreshShellState();
            _mainWindow.ShowInbox();
            _mainWindow.SelectInboxNotificationByIdentifier("#1337");
            await Task.Delay(450);
            await CaptureMainAsync("win-inbox-zh-cn.png", isDark: false);

            // 23b. win-inbox-compact-nav-zh-cn.png (1280x820, zh-CN, Light Mica, compact 48px nav rail regression check)
            _mainWindow.SetNavPaneOpen(false);
            await Task.Delay(400);
            await CaptureMainAsync("win-inbox-compact-nav-zh-cn.png", isDark: false);
            _mainWindow.SetNavPaneOpen(true);
            await Task.Delay(350);

            // 24. win-settings-zh-cn.png (1280x820, zh-CN, Light Mica, General tab)
            _mainWindow.ShowSettings("general");
            _mainWindow.ConfigureSettingsDemoExpansion("general");
            _mainWindow.RefreshShellState();
            await Task.Delay(450);
            await CaptureMainAsync("win-settings-zh-cn.png", isDark: false);

            // 25. win-settings-accounts-zh-cn.png (1280x820, zh-CN, Light Mica, Accounts tab expanded)
            _mainWindow.ShowSettings("accounts");
            _mainWindow.ConfigureSettingsDemoExpansion("accounts");
            await Task.Delay(400);
            await CaptureMainAsync("win-settings-accounts-zh-cn.png", isDark: false);

            // 26 & 27. Add Account 2-Step Wizard (zh-CN, Step 1 tiles & Step 2 Gotify warning)
            _mainWindow.ShowInbox();
            _mainWindow.SelectInboxNotificationByIdentifier("#1337");
            await Task.Delay(300);

            AddAccountDialog dialogZh = _mainWindow.CreateAddAccountDialog();
            dialogZh.ShowStep1();
            var showZhTask = dialogZh.ShowAsync();
            await Task.Delay(450);
            await CaptureMainAsync("win-add-account-step1-zh-cn.png", isDark: false);

            dialogZh.ShowStep2("gotify");
            await Task.Delay(350);
            await CaptureMainAsync("win-add-account-step2-gotify-zh-cn.png", isDark: false);

            dialogZh.Hide();
            try { await showZhTask; } catch { }
            await Task.Delay(200);

            // 28. win-inbox-empty-light.png (1280x820, en-US, Light Mica, zero-account onboarding empty state)
            loc.SetLockedLanguage("en");
            foreach (CabiAccount acct in _controller.Snapshot.Accounts.ToList())
            {
                await _controller.Client.RemoveAccountAsync(acct.Id);
            }
            _controller.ReloadFromEngine();
            SetDemoConfigTheme("LIGHT", ElementTheme.Light);
            _mainWindow.ShowInbox();
            _mainWindow.RefreshShellState();
            await Task.Delay(450);
            await CaptureMainAsync("win-inbox-empty-light.png", isDark: false);
        }
        catch (Exception ex)
        {
            exitCode = 1;
            try
            {
                File.WriteAllText(Path.Combine(outDir, "screenshot-demo-error.txt"), ex.ToString());
            }
            catch
            {
                // Ignore logging errors.
            }
        }
        finally
        {
            await CleanupResourcesAsync();
            Environment.Exit(exitCode);
        }
    }

    private async Task ShutdownAndExitAsync()
    {
        if (_exiting) return;
        _exiting = true;
        await CleanupResourcesAsync();
        Exit();
    }

    private async Task CleanupResourcesAsync()
    {
        if (_mainInstance is not null)
        {
            try { _mainInstance.Activated -= OnMainInstanceActivated; } catch { }
            _mainInstance = null;
        }

        if (_controller is not null)
        {
            _controller.StateChanged -= OnControllerStateChanged;
            _controller.NewNotificationsArrived -= OnNewNotificationsArrived;
            _controller.NotificationsCleared -= OnNotificationsCleared;
            _controller.ConfigUpdated -= OnControllerConfigUpdated;
        }

        if (_mainWindow is not null)
        {
            _mainWindow.EffectiveThemeChanged -= OnMainWindowEffectiveThemeChanged;
            _mainWindow.TestNotificationRequested -= OnTestNotificationRequested;
        }

        if (_updateService is not null)
        {
            _updateService.UpdateAvailableForNotification -= OnUpdateAvailableForNotification;
            try { _updateService.Dispose(); } catch { }
            _updateService = null;
        }

        // Dispose HWND-bound Win32 services BEFORE closing _mainWindow (while HWND is still alive).
        try { _powerService?.Dispose(); } catch { }
        _powerService = null;

        try { _trayIconService?.Dispose(); } catch { }
        _trayIconService = null;

        try { _trayFlyout?.Close(); } catch { }
        _trayFlyout = null;

        try { _mainWindow?.Close(); } catch { }
        _mainWindow = null;

        try { _toastService?.Dispose(); } catch { }
        _toastService = null;

        if (_controller is not null)
        {
            try { await _controller.DisposeAsync(); } catch { }
            _controller = null;
        }

        try { _demoServer?.Dispose(); } catch { }
        _demoServer = null;
    }
}
