using ForgeCue.App.Services;
using ForgeCue.App.ViewModels;
using ForgeCue.App.Views;
using ForgeCue.Core;
using Microsoft.UI.Dispatching;
using Microsoft.UI.Xaml;

namespace ForgeCue.App;

public partial class App : Application
{
    private DemoMockServer? _demoServer;
    private AppStateController? _controller;
    private MainWindow? _mainWindow;
    private TrayIconService? _trayIconService;
    private TrayFlyoutWindow? _trayFlyout;
    private ToastNotificationService? _toastService;
    private PowerAndNetworkService? _powerService;
    private bool _exiting;

    public App()
    {
        InitializeComponent();
    }

    protected override async void OnLaunched(LaunchActivatedEventArgs args)
    {
        string[] cliArgs = Environment.GetCommandLineArgs();
        string? screenshotDir = ParseScreenshotDemoArg(cliArgs);
        bool startMinimized = cliArgs.Any(a => string.Equals(a, "--minimized", StringComparison.OrdinalIgnoreCase));

        if (!string.IsNullOrWhiteSpace(screenshotDir))
        {
            await RunScreenshotDemoAsync(screenshotDir);
            return;
        }

        await RunNormalApplicationAsync(startMinimized);
    }

    private static string? ParseScreenshotDemoArg(string[] cliArgs)
    {
        for (int i = 0; i < cliArgs.Length; i++)
        {
            if (string.Equals(cliArgs[i], "--screenshot-demo", StringComparison.OrdinalIgnoreCase) &&
                i + 1 < cliArgs.Length)
            {
                return cliArgs[i + 1];
            }

            if (cliArgs[i].StartsWith("--screenshot-demo=", StringComparison.OrdinalIgnoreCase))
            {
                return cliArgs[i]["--screenshot-demo=".Length..];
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

        DispatcherQueue dispatcher = DispatcherQueue.GetForCurrentThread();
        _controller = new AppStateController(client, loc, dispatcher);
        await _controller.InitializeAsync();

        _mainWindow = new MainWindow(_controller, isDemoMode: false);
        nint hwnd = WinRT.Interop.WindowNative.GetWindowHandle(_mainWindow);

        _trayIconService = new TrayIconService(hwnd, loc, enableTrayIcon: true);
        _trayFlyout = new TrayFlyoutWindow(_controller, _trayIconService);
        _trayFlyout.ApplyTheme(_mainWindow.CurrentEffectiveTheme);

        _trayFlyout.OpenMainWindowRequested += () => _mainWindow.BringToForeground();
        _trayFlyout.OpenSettingsRequested += () =>
        {
            _mainWindow.BringToForeground();
            _mainWindow.ShowSettings();
        };

        _trayIconService.PrimaryClicked += () => dispatcher.TryEnqueue(() => _trayFlyout.ToggleVisibility());
        _trayIconService.OpenRequested += () => dispatcher.TryEnqueue(() => _mainWindow.BringToForeground());
        _trayIconService.RefreshRequested += () => dispatcher.TryEnqueue(async () => await _controller.RefreshAsync(force: true));
        _trayIconService.MarkAllReadRequested += () => dispatcher.TryEnqueue(async () => await _controller.MarkAllAsync(asDone: false));
        _trayIconService.SettingsRequested += () => dispatcher.TryEnqueue(() =>
        {
            _mainWindow.BringToForeground();
            _mainWindow.ShowSettings();
        });
        _trayIconService.ExitRequested += () => dispatcher.TryEnqueue(async () => await ShutdownAndExitAsync());

        _powerService = new PowerAndNetworkService(client, hwnd, _trayIconService);
        _powerService.UpdateGlobalHotKey(
            _controller.Config.Platform.KeyboardShortcut,
            _controller.Config.Platform.OpenShortcut);
        _powerService.GlobalHotKeyTriggered += () => dispatcher.TryEnqueue(() => _trayFlyout.ToggleVisibility());

        _toastService = new ToastNotificationService(loc);
        _toastService.Initialize();
        _toastService.ActionInvoked += (action, accountId, notificationId) =>
        {
            dispatcher.TryEnqueue(async () =>
            {
                if (action == "mark_read" && !string.IsNullOrEmpty(accountId) && !string.IsNullOrEmpty(notificationId))
                {
                    await client.MarkAsReadAsync(accountId, [notificationId]);
                    _controller.ReloadFromEngine();
                }
                else if (action == "open" && !string.IsNullOrEmpty(accountId) && !string.IsNullOrEmpty(notificationId))
                {
                    string url = await client.OpenNotificationAsync(accountId, notificationId);
                    AppStateController.OpenExternalUrl(url);
                    _controller.ReloadFromEngine();
                }
                else
                {
                    _mainWindow.BringToForeground();
                }
            });
        };

        _controller.StateChanged += () =>
        {
            _trayIconService.UpdateBadge(_controller.Snapshot.UnreadCount, _controller.Snapshot.Status);
        };
        _controller.NewNotificationsArrived += items =>
        {
            if (_controller.Config.Platform.ShowNotifications)
            {
                _toastService.ShowNewNotifications(items, _controller.Config.Platform.PlaySound);
            }
        };
        _controller.ConfigUpdated += cfg =>
        {
            _powerService.UpdateGlobalHotKey(cfg.Platform.KeyboardShortcut, cfg.Platform.OpenShortcut);
            _trayFlyout.ApplyTheme(_mainWindow.CurrentEffectiveTheme);
        };

        _mainWindow.Closed += async (_, _) =>
        {
            if (!_exiting)
            {
                await ShutdownAndExitAsync();
            }
        };

        if (!startMinimized)
        {
            _mainWindow.Activate();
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
            _mainWindow.SelectInboxNotificationByIdentifier("#1186");
            await Task.Delay(500);

            // 1. win-inbox-light.png (1280x820, 100% en-US, rich GitHub PR #1186 selected)
            await ScreenshotCaptureService.CaptureWindowToPngAsync(
                _mainWindow,
                _mainWindow.CaptureRoot,
                Path.Combine(outDir, "win-inbox-light.png"),
                isDarkTheme: false,
                isAcrylic: false,
                includeCaptionButtons: true,
                preferLiveDwm: false);

            // 2. win-inbox-dark.png (1280x820, 100% en-US, Dark Mica, rich GitHub PR #1186 selected)
            _mainWindow.ApplyTheme(ElementTheme.Dark);
            _mainWindow.RefreshShellState();
            _mainWindow.SelectInboxNotificationByIdentifier("#1186");
            await Task.Delay(450);
            await ScreenshotCaptureService.CaptureWindowToPngAsync(
                _mainWindow,
                _mainWindow.CaptureRoot,
                Path.Combine(outDir, "win-inbox-dark.png"),
                isDarkTheme: true,
                isAcrylic: false,
                includeCaptionButtons: true,
                preferLiveDwm: false);

            // 3. win-settings-light.png (1280x820, 100% en-US, including On/Off toggles)
            _mainWindow.ApplyTheme(ElementTheme.Light);
            _mainWindow.ShowSettings("general");
            _mainWindow.RefreshShellState();
            await Task.Delay(450);
            await ScreenshotCaptureService.CaptureWindowToPngAsync(
                _mainWindow,
                _mainWindow.CaptureRoot,
                Path.Combine(outDir, "win-settings-light.png"),
                isDarkTheme: false,
                isAcrylic: false,
                includeCaptionButtons: true,
                preferLiveDwm: false);

            // 4 & 5. Add Account 2-Step Wizard (Step 1 tile grid & Step 2 BreadcrumbBar + unclipped form)
            _mainWindow.ShowInbox();
            _mainWindow.SelectInboxNotificationByIdentifier("#1186");
            await Task.Delay(300);

            AddAccountDialog dialog = _mainWindow.CreateAddAccountDialog();
            dialog.ShowStep1();
            var showDialogTask = dialog.ShowAsync();
            await Task.Delay(450);
            await ScreenshotCaptureService.CaptureWindowToPngAsync(
                _mainWindow,
                _mainWindow.CaptureRoot,
                Path.Combine(outDir, "win-add-account-step1-light.png"),
                isDarkTheme: false,
                isAcrylic: false,
                includeCaptionButtons: true,
                preferLiveDwm: false);

            dialog.ShowStep2("github");
            await Task.Delay(350);
            await ScreenshotCaptureService.CaptureWindowToPngAsync(
                _mainWindow,
                _mainWindow.CaptureRoot,
                Path.Combine(outDir, "win-add-account-step2-light.png"),
                isDarkTheme: false,
                isAcrylic: false,
                includeCaptionButtons: true,
                preferLiveDwm: false);

            dialog.Hide();
            try { await showDialogTask; } catch { }

            // 6. win-tray-flyout-light.png (400x580, 100% en-US, Light DesktopAcrylic)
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

            // 7. win-tray-flyout-dark.png (400x580, 100% en-US, Dark DesktopAcrylic)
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

            _trayFlyout.Close();
            _trayFlyout = null;

            // 8. win-inbox-zh-cn.png (1280x820, 100% zh-CN, ZERO English UI chrome leaks!)
            loc.SetLockedLanguage("zh-Hans");
            _controller.ReloadFromEngine();
            _mainWindow.ApplyTheme(ElementTheme.Light);
            _mainWindow.RefreshShellState();
            _mainWindow.ShowInbox();
            _mainWindow.SelectInboxNotificationByIdentifier("#1186");
            await Task.Delay(450);
            await ScreenshotCaptureService.CaptureWindowToPngAsync(
                _mainWindow,
                _mainWindow.CaptureRoot,
                Path.Combine(outDir, "win-inbox-zh-cn.png"),
                isDarkTheme: false,
                isAcrylic: false,
                includeCaptionButtons: true,
                preferLiveDwm: false);

            // 9. win-settings-zh-cn.png (1280x820, 100% zh-CN, ZERO English Settings leaks!)
            _mainWindow.ShowSettings("general");
            _mainWindow.RefreshShellState();
            await Task.Delay(450);
            await ScreenshotCaptureService.CaptureWindowToPngAsync(
                _mainWindow,
                _mainWindow.CaptureRoot,
                Path.Combine(outDir, "win-settings-zh-cn.png"),
                isDarkTheme: false,
                isAcrylic: false,
                includeCaptionButtons: true,
                preferLiveDwm: false);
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
        try { _trayFlyout?.Close(); } catch { }
        _trayFlyout = null;

        try { _powerService?.Dispose(); } catch { }
        _powerService = null;

        try { _trayIconService?.Dispose(); } catch { }
        _trayIconService = null;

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
