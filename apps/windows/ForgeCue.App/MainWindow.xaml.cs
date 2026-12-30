using System.Globalization;
using ForgeCue.App.Services;
using ForgeCue.App.ViewModels;
using ForgeCue.App.Views;
using ForgeCue.Core;
using Microsoft.UI;
using Microsoft.UI.Composition.SystemBackdrops;
using Microsoft.UI.Windowing;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Media.Animation;
using Windows.Graphics;
using Windows.UI;
using Windows.Win32;
using Windows.Win32.Foundation;

namespace ForgeCue.App;

public sealed partial class MainWindow : Window
{
    private readonly AppStateController _controller;
    private readonly UpdateService? _updateService;
    private readonly bool _isDemoMode;
    private InboxPage? _inboxPage;
    private SettingsPage? _settingsPage;
    private bool _updatingNav;
    private bool _sourcesExpansionInitialized;
    private bool _isDarkDimmed;
    private bool _suppressThemeRefresh;
    private bool _isClosed;
    private string? _lastLocalizedLanguage;
    private XamlRoot? _trackedXamlRoot;
    private DateTimeOffset _lastFocusNotifyUtc = DateTimeOffset.MinValue;

    public UIElement CaptureRoot => ShellRootGrid;
    public ElementTheme CurrentEffectiveTheme => ShellRootGrid.ActualTheme;
    public ElementTheme CurrentRequestedTheme => ShellRootGrid.RequestedTheme;
    public bool IsDarkDimmed => _isDarkDimmed;

    public event Action<ElementTheme, bool>? EffectiveThemeChanged;
    public event Func<bool, int, bool>? TestNotificationRequested;

    public MainWindow(AppStateController controller, bool isDemoMode = false, UpdateService? updateService = null)
    {
        _controller = controller;
        _updateService = updateService;
        _isDemoMode = isDemoMode;
        InitializeComponent();

        // Extend Fluent 2 Mica chrome cleanly into tall native TitleBar
        ExtendsContentIntoTitleBar = true;
        if (AppWindowTitleBar.IsCustomizationSupported())
        {
            AppWindow.TitleBar.PreferredHeightOption = TitleBarHeightOption.Tall;
        }
        SetTitleBar(AppTitleBar);

        string icoPath = Path.Combine(AppContext.BaseDirectory, "Assets", "ForgeCue.ico");
        if (File.Exists(icoPath))
        {
            AppWindow.SetIcon(icoPath);
        }

        InitializeWindowPlacement(1240, 760);

        _controller.StateChanged += RefreshShellState;
        _controller.SyncProgressUpdated += OnSyncProgressUpdated;
        _controller.ConfigUpdated += OnConfigUpdated;
        ShellRootGrid.ActualThemeChanged += ShellRootGrid_ActualThemeChanged;
        Closed += MainWindow_Closed;

        if (!isDemoMode)
        {
            Activated += MainWindow_Activated;
        }

        ApplyConfigTheme(_controller.Config.Ui.Theme);
        ShowInbox();
        RefreshShellState();
    }

    private void InitializeWindowPlacement(int preferredWidthDips, int preferredHeightDips)
    {
        nint hwnd = WinRT.Interop.WindowNative.GetWindowHandle(this);
        uint dpi = PInvoke.GetDpiForWindow(new HWND(hwnd));
        double scale = dpi > 0 ? dpi / 96.0 : 1.0;

        DisplayArea display = DisplayArea.GetFromWindowId(AppWindow.Id, DisplayAreaFallback.Primary);
        RectInt32 workArea = display.WorkArea;

        int marginPx = Math.Min(
            Math.Max(24, (int)Math.Round(24 * scale)),
            Math.Max(0, Math.Min(workArea.Width, workArea.Height) / 8));

        int maxWidthPx = Math.Max(480, workArea.Width - 2 * marginPx);
        int maxHeightPx = Math.Max(360, workArea.Height - 2 * marginPx);
        int widthPx = Math.Min((int)Math.Round(preferredWidthDips * scale), maxWidthPx);
        int heightPx = Math.Min((int)Math.Round(preferredHeightDips * scale), maxHeightPx);

        int x = workArea.X + Math.Max(0, (workArea.Width - widthPx) / 2);
        int y = workArea.Y + Math.Max(0, (workArea.Height - heightPx) / 2);

        AppWindow.MoveAndResize(new RectInt32(x, y, widthPx, heightPx));
        ApplyMinimumWindowSize();
    }

    private double ResolveCurrentScale()
    {
        double scale = ShellRootGrid.XamlRoot?.RasterizationScale ?? 0;
        if (scale > 0)
        {
            return scale;
        }

        nint hwnd = WinRT.Interop.WindowNative.GetWindowHandle(this);
        uint dpi = PInvoke.GetDpiForWindow(new HWND(hwnd));
        return dpi > 0 ? dpi / 96.0 : 1.0;
    }

    private void ApplyMinimumWindowSize()
    {
        if (_isClosed) return;
        try
        {
            double scale = ResolveCurrentScale();
            if (AppWindow.Presenter is OverlappedPresenter presenter)
            {
                presenter.PreferredMinimumWidth = (int)Math.Round(560.0 * scale);
                presenter.PreferredMinimumHeight = (int)Math.Round(480.0 * scale);
            }
        }
        catch
        {
            // Ignore presenter constraint errors on unsupported hosts.
        }
    }

    private void AttachXamlRootWatcher()
    {
        XamlRoot? current = ShellRootGrid.XamlRoot;
        if (ReferenceEquals(_trackedXamlRoot, current))
        {
            return;
        }

        if (_trackedXamlRoot is not null)
        {
            _trackedXamlRoot.Changed -= XamlRoot_Changed;
        }

        _trackedXamlRoot = current;
        if (_trackedXamlRoot is not null)
        {
            _trackedXamlRoot.Changed += XamlRoot_Changed;
        }
    }

    private void XamlRoot_Changed(XamlRoot sender, XamlRootChangedEventArgs args)
    {
        ApplyMinimumWindowSize();
        FixTitleBarRightInsetPadding();
    }

    public void ResizeToDips(int widthDips, int heightDips)
    {
        nint hwnd = WinRT.Interop.WindowNative.GetWindowHandle(this);
        uint dpi = PInvoke.GetDpiForWindow(new HWND(hwnd));
        double scale = dpi > 0 ? dpi / 96.0 : 1.0;
        AppWindow.Resize(new SizeInt32(
            (int)Math.Round(widthDips * scale),
            (int)Math.Round(heightDips * scale)));
    }

    private void AppTitleBar_Loaded(object sender, RoutedEventArgs e)
    {
        AttachXamlRootWatcher();
        ApplyMinimumWindowSize();
        FixTitleBarRightInsetPadding();
        DispatcherQueue?.TryEnqueue(FixTitleBarRightInsetPadding);
    }

    /// <summary>
    /// Guards against HiDPI double-scaling or stale DPI column widths on <c>TitleBar</c>'s
    /// <c>RightPaddingColumn</c> (including when dragging from 150%/200% back to 100% DPI),
    /// reclaiming wasted drag space on narrow windows.
    /// </summary>
    private void FixTitleBarRightInsetPadding()
    {
        if (_isClosed) return;
        try
        {
            double scale = ResolveCurrentScale();
            int rightInsetPx = AppWindow.TitleBar.RightInset;
            if (rightInsetPx <= 0) return;

            double expectedDips = rightInsetPx / scale;
            Grid? layoutRoot = FindNamedChild<Grid>(AppTitleBar, "PART_LayoutRoot");
            if (layoutRoot is null || layoutRoot.ColumnDefinitions.Count == 0) return;

            ColumnDefinition? rightPadCol = layoutRoot.FindName("RightPaddingColumn") as ColumnDefinition
                ?? layoutRoot.ColumnDefinitions[^1];

            if (rightPadCol is not null &&
                (!rightPadCol.Width.IsAbsolute || Math.Abs(rightPadCol.Width.Value - expectedDips) > 2.0))
            {
                rightPadCol.Width = new GridLength(expectedDips);
            }
        }
        catch
        {
            // Ignore if TitleBar template is not yet realized.
        }
    }

    private static T? FindNamedChild<T>(DependencyObject root, string name) where T : FrameworkElement
    {
        int count = VisualTreeHelper.GetChildrenCount(root);
        for (int i = 0; i < count; i++)
        {
            DependencyObject child = VisualTreeHelper.GetChild(root, i);
            if (child is T typed && string.Equals(typed.Name, name, StringComparison.Ordinal))
            {
                return typed;
            }
            T? nested = FindNamedChild<T>(child, name);
            if (nested is not null)
            {
                return nested;
            }
        }
        return null;
    }

    private void ShellRootGrid_SizeChanged(object sender, SizeChangedEventArgs e)
    {
        AttachXamlRootWatcher();
        ApplyMinimumWindowSize();
        FixTitleBarRightInsetPadding();
        DispatcherQueue?.TryEnqueue(FixTitleBarRightInsetPadding);

        double w = e.NewSize.Width;
        if (w <= 0) return;

        SyncStatusText.Visibility = w < 740 ? Visibility.Collapsed : Visibility.Visible;

        if (w < 800)
        {
            // TitleBar enters Compact mode (ContentPresenter HorizontalAlignment=Left, Margin=0,0,16,0)
            // below ~800px; keep TitleSearchBox within the remaining budget so narrow windows never clip.
            double reserved = w < 740 ? 335 : 425;
            double budget = Math.Max(96, w - reserved);
            TitleSearchBox.MinWidth = Math.Min(160, budget);
            TitleSearchBox.MaxWidth = 360;
            TitleSearchBox.Width = Math.Clamp(budget, TitleSearchBox.MinWidth, 260);
        }
        else
        {
            TitleSearchBox.Width = double.NaN;
            TitleSearchBox.MinWidth = 180;
            TitleSearchBox.MaxWidth = 440;
        }
    }

    public void ApplyTheme(ElementTheme theme, bool isDarkDimmed = false)
    {
        if (_isClosed) return;

        bool targetDimmed = isDarkDimmed && theme == ElementTheme.Dark;
        bool dimmedChanged = targetDimmed != _isDarkDimmed;
        _isDarkDimmed = targetDimmed;

        MicaKind desiredKind = _isDarkDimmed ? MicaKind.BaseAlt : MicaKind.Base;
        if (SystemBackdrop is not MicaBackdrop existingMica || existingMica.Kind != desiredKind)
        {
            SystemBackdrop = new MicaBackdrop { Kind = desiredKind };
        }

        ApplyDarkDimmedResourceOverrides(_isDarkDimmed);
        _settingsPage?.ApplyDarkDimmedSurface(_isDarkDimmed, forceThemeReeval: false);

        // Force WinUI {ThemeResource} re-evaluation when toggling between DARK / SYSTEM(Dark) and DARK_DIMMED.
        _suppressThemeRefresh = true;
        try
        {
            bool effectiveStaysDark =
                (theme == ElementTheme.Dark || (theme == ElementTheme.Default && ShellRootGrid.ActualTheme == ElementTheme.Dark)) &&
                ShellRootGrid.ActualTheme == ElementTheme.Dark;

            if (dimmedChanged && effectiveStaysDark)
            {
                ShellRootGrid.RequestedTheme = ElementTheme.Light;
                if (ContentFrame.Content is FrameworkElement currentPage)
                {
                    currentPage.RequestedTheme = ElementTheme.Light;
                }
            }

            ShellRootGrid.RequestedTheme = theme;
            AppTitleBar.RequestedTheme = theme;
            NavView.RequestedTheme = theme;
            ContentFrame.RequestedTheme = theme;
            if (ContentFrame.Content is FrameworkElement page)
            {
                page.RequestedTheme = theme;
            }
        }
        finally
        {
            _suppressThemeRefresh = false;
        }

        _inboxPage?.ApplyDarkDimmedSurface(_isDarkDimmed);

        bool isDark = theme == ElementTheme.Dark ||
            (theme == ElementTheme.Default && ShellRootGrid.ActualTheme == ElementTheme.Dark);
        _controller.SetEffectiveDarkTheme(isDark, _isDarkDimmed);
        DialogService.UpdateAppModalSmokeResources(isDark);

        ShellRootGrid.UpdateLayout();
        UpdateTitleBarCaptionColors(theme);
        UpdateSyncStatusIndicator(_controller.Snapshot, _controller.SyncProgress);
        ApplySettingsNavItemLocalization();
        RefreshActivePage();
        EffectiveThemeChanged?.Invoke(theme, _isDarkDimmed);
    }

    private void ApplyDarkDimmedResourceOverrides(bool enabled)
    {
        if (enabled && !FluentIconHelper.IsHighContrast())
        {
            ShellRootGrid.Background = new SolidColorBrush(Color.FromArgb(0x66, 0x22, 0x27, 0x2E));
            foreach ((string key, Color color) in FluentIconHelper.DarkDimmedSurfaceResources)
            {
                ShellRootGrid.Resources[key] = new SolidColorBrush(color);
            }
        }
        else
        {
            ShellRootGrid.Background = new SolidColorBrush(Colors.Transparent);
            foreach ((string key, _) in FluentIconHelper.DarkDimmedSurfaceResources)
            {
                ShellRootGrid.Resources.Remove(key);
            }
        }
    }

    public void ApplyConfigTheme(string? themeSlug)
    {
        string normalized = (themeSlug ?? "SYSTEM").Trim().ToUpperInvariant();
        ElementTheme target = normalized switch
        {
            "LIGHT" or "LIGHT_COLORBLIND" or "LIGHT_TRITANOPIA" => ElementTheme.Light,
            "DARK" or "DARK_COLORBLIND" or "DARK_TRITANOPIA" or "DARK_DIMMED" => ElementTheme.Dark,
            _ => ElementTheme.Default,
        };
        ApplyTheme(target, isDarkDimmed: normalized == "DARK_DIMMED");
    }

    private void ShellRootGrid_ActualThemeChanged(FrameworkElement sender, object args)
    {
        if (_isClosed || _suppressThemeRefresh) return;

        ApplyDarkDimmedResourceOverrides(_isDarkDimmed);
        _inboxPage?.ApplyDarkDimmedSurface(_isDarkDimmed);
        _settingsPage?.ApplyDarkDimmedSurface(_isDarkDimmed, forceThemeReeval: false);

        bool isDark = sender.ActualTheme == ElementTheme.Dark;
        _controller.SetEffectiveDarkTheme(isDark, _isDarkDimmed);
        DialogService.UpdateAppModalSmokeResources(isDark);
        UpdateTitleBarCaptionColors(sender.RequestedTheme);
        UpdateSyncStatusIndicator(_controller.Snapshot, _controller.SyncProgress);
        RefreshActivePage();
        EffectiveThemeChanged?.Invoke(sender.RequestedTheme, _isDarkDimmed);
    }

    private void RefreshActivePage()
    {
        if (ContentFrame.Content is InboxPage activeInbox)
        {
            activeInbox.RefreshView();
        }
        else if (ContentFrame.Content is SettingsPage activeSettings)
        {
            activeSettings.RefreshLocalizedView();
        }
    }

    private void UpdateTitleBarCaptionColors(ElementTheme requested)
    {
        if (!AppWindowTitleBar.IsCustomizationSupported())
        {
            return;
        }

        AppWindowTitleBar tb = AppWindow.TitleBar;

        // Preserve system High Contrast caption colors when High Contrast mode is active.
        if (FluentIconHelper.IsHighContrast())
        {
            tb.ButtonBackgroundColor = null;
            tb.ButtonInactiveBackgroundColor = null;
            tb.ButtonForegroundColor = null;
            tb.ButtonInactiveForegroundColor = null;
            tb.ButtonHoverBackgroundColor = null;
            tb.ButtonHoverForegroundColor = null;
            tb.ButtonPressedBackgroundColor = null;
            return;
        }

        bool isDark = requested == ElementTheme.Dark ||
            (requested == ElementTheme.Default && ShellRootGrid.ActualTheme == ElementTheme.Dark);

        tb.ButtonBackgroundColor = Colors.Transparent;
        tb.ButtonInactiveBackgroundColor = Colors.Transparent;
        tb.ButtonForegroundColor = isDark
            ? Color.FromArgb(255, 255, 255, 255)
            : Color.FromArgb(228, 0, 0, 0);
        tb.ButtonInactiveForegroundColor = isDark
            ? Color.FromArgb(140, 255, 255, 255)
            : Color.FromArgb(115, 0, 0, 0);
        tb.ButtonHoverBackgroundColor = isDark
            ? Color.FromArgb(22, 255, 255, 255)
            : Color.FromArgb(16, 0, 0, 0);
        tb.ButtonHoverForegroundColor = tb.ButtonForegroundColor;
        tb.ButtonPressedBackgroundColor = isDark
            ? Color.FromArgb(36, 255, 255, 255)
            : Color.FromArgb(28, 0, 0, 0);
    }

    public void BringToForeground()
    {
        AppWindow.Show();
        if (AppWindow.Presenter is OverlappedPresenter p && p.State == OverlappedPresenterState.Minimized)
        {
            p.Restore();
        }

        nint hwnd = WinRT.Interop.WindowNative.GetWindowHandle(this);
        if (hwnd != 0)
        {
            PInvoke.SetForegroundWindow(new HWND(hwnd));
        }

        Activate();
    }

    public void ShowInbox()
    {
        if (_isClosed) return;

        if (ContentFrame.Content is not InboxPage)
        {
            if (_isDemoMode)
            {
                ContentFrame.Navigate(typeof(InboxPage), _controller, new SuppressNavigationTransitionInfo());
            }
            else
            {
                ContentFrame.Navigate(typeof(InboxPage), _controller);
            }
            ContentFrame.BackStack.Clear();
            _inboxPage = ContentFrame.Content as InboxPage;
            if (_inboxPage is not null)
            {
                _inboxPage.RequestedTheme = ShellRootGrid.RequestedTheme;
                _inboxPage.ApplyDarkDimmedSurface(_isDarkDimmed);
                _inboxPage.AddAccountRequested -= OnPageAddAccountRequested;
                _inboxPage.AddAccountRequested += OnPageAddAccountRequested;
                _inboxPage.OpenSettingsRequested -= OnInboxOpenSettingsRequested;
                _inboxPage.OpenSettingsRequested += OnInboxOpenSettingsRequested;
            }
        }
        else if (_inboxPage is not null)
        {
            _inboxPage.RequestedTheme = ShellRootGrid.RequestedTheme;
            _inboxPage.ApplyDarkDimmedSurface(_isDarkDimmed);
            _inboxPage.RefreshView();
        }

        AppTitleBar.IsBackButtonVisible = false;
        _inboxPage?.SelectFirstItemIfNoneSelected();

        if (NavView.SelectedItem == NavView.SettingsItem)
        {
            RestoreNavSelection();
        }
    }

    public void SelectInboxNotificationByForge(string forge)
    {
        _inboxPage?.SelectNotificationByForge(forge);
    }

    public void SelectInboxNotificationByIdentifier(string identifier)
    {
        _inboxPage?.SelectNotificationByIdentifier(identifier);
    }

    public void SetNavPaneOpen(bool isOpen)
    {
        NavView.IsPaneOpen = isOpen;
    }

    public void SetInboxNarrowDetailVisible(bool showDetail)
    {
        _inboxPage?.SetNarrowDetailVisible(showDetail);
    }

    public void OpenInboxFilterFlyout()
    {
        _inboxPage?.OpenFilterFlyout();
    }

    public void CloseInboxFilterFlyout()
    {
        _inboxPage?.CloseFilterFlyout();
    }

    public void ConfigureSettingsDemoExpansion(string tab)
    {
        _settingsPage?.ConfigureDemoExpansion(tab);
    }

    public void ShowSettings(string tab = "general", bool scrollToUpdates = false)
    {
        if (_isClosed) return;

        if (ContentFrame.Content is not SettingsPage)
        {
            if (_isDemoMode)
            {
                ContentFrame.Navigate(typeof(SettingsPage), _controller, new SuppressNavigationTransitionInfo());
            }
            else
            {
                ContentFrame.Navigate(typeof(SettingsPage), _controller);
            }
            ContentFrame.BackStack.Clear();
            _settingsPage = ContentFrame.Content as SettingsPage;
            if (_settingsPage is not null)
            {
                _settingsPage.ApplyDarkDimmedSurface(_isDarkDimmed, forceThemeReeval: false);
                _settingsPage.RequestedTheme = ShellRootGrid.RequestedTheme;
                _settingsPage.BindOwnerWindow(WinRT.Interop.WindowNative.GetWindowHandle(this));
                _settingsPage.BindUpdateService(_updateService);
                _settingsPage.AddAccountRequested -= OnPageAddAccountRequested;
                _settingsPage.AddAccountRequested += OnPageAddAccountRequested;
                _settingsPage.TestNotificationRequested -= OnSettingsTestNotificationRequested;
                _settingsPage.TestNotificationRequested += OnSettingsTestNotificationRequested;
            }
        }
        else if (_settingsPage is not null)
        {
            _settingsPage.ApplyDarkDimmedSurface(_isDarkDimmed, forceThemeReeval: false);
            _settingsPage.RequestedTheme = ShellRootGrid.RequestedTheme;
            _settingsPage.BindOwnerWindow(WinRT.Interop.WindowNative.GetWindowHandle(this));
            _settingsPage.BindUpdateService(_updateService);
            _settingsPage.RefreshLocalizedView();
        }

        // Top-level Settings destination stays highlighted in NavigationView footer;
        // never show Back arrow next to the Pane toggle button (eliminates <- / hamburger collision).
        AppTitleBar.IsBackButtonVisible = false;
        _settingsPage?.SelectTab(tab);
        if (scrollToUpdates)
        {
            _settingsPage?.ScrollToUpdates();
        }

        _updatingNav = true;
        try
        {
            NavView.SelectedItem = NavView.SettingsItem;
        }
        finally
        {
            _updatingNav = false;
        }
    }

    private void OnPageAddAccountRequested()
    {
        AsyncHelper.SafeFireAndForget(
            OpenAddAccountDialogAsync,
            ex => _controller.ReportError(ex.Message));
    }

    private void OnInboxOpenSettingsRequested()
    {
        ShowSettings("accounts");
    }

    private bool OnSettingsTestNotificationRequested(bool playSound, int volume)
    {
        return TestNotificationRequested?.Invoke(playSound, volume) ?? false;
    }

    public AddAccountDialog CreateAddAccountDialog()
    {
        var dialog = new AddAccountDialog(_controller);
        DialogService.PrepareDialog(
            dialog,
            ShellRootGrid.XamlRoot,
            ShellRootGrid.RequestedTheme,
            _controller.IsDarkTheme,
            _controller.IsDarkDimmed);
        dialog.UpdateResponsiveLayout();
        return dialog;
    }

    public async Task OpenAddAccountDialogAsync()
    {
        if (_isClosed || ShellRootGrid.XamlRoot is null)
        {
            return;
        }

        try
        {
            AddAccountDialog dialog = CreateAddAccountDialog();
            ContentDialogResult? result = await DialogService.TryShowContentDialogAsync(dialog);
            if (result is not null && dialog.AddedAccount is not null)
            {
                await _controller.RefreshAsync(force: true);
            }
        }
        catch (Exception ex)
        {
            _controller.ReportError(ex.Message);
        }
    }

    public void RefreshShellState()
    {
        if (_isClosed) return;
        CabiStateSnapshot snap = _controller.Snapshot;
        LocalizationService loc = _controller.Loc;

        string activeLanguage = loc.ActiveLanguageCode;
        if (!string.Equals(_lastLocalizedLanguage, activeLanguage, StringComparison.Ordinal))
        {
            _lastLocalizedLanguage = activeLanguage;
            ApplyLocalizedShellChrome(loc);
        }

        if (TitleSearchBox.FocusState == FocusState.Unfocused &&
            !string.Equals(TitleSearchBox.Text, _controller.SearchQuery, StringComparison.Ordinal))
        {
            TitleSearchBox.Text = _controller.SearchQuery;
        }

        // Restrained count policy: quiet right-aligned numbers on secondary views,
        // InfoBadge strictly reserved for Unread (Attention) & Alerts (Critical)
        SetQuietCount(NavAllCount, _controller.GetCategoryCount("all"));
        SetInfoBadge(BadgeUnread, snap.UnreadCount);
        SetQuietCount(NavReviewsCount, _controller.GetCategoryCount("reviews"));
        SetQuietCount(NavMentionsCount, _controller.GetCategoryCount("mentions"));
        SetInfoBadge(BadgeAlerts, _controller.GetCategoryCount("alerts"));
        SetQuietCount(NavTasksCount, _controller.GetCategoryCount("tasks"));
        SetQuietCount(NavFeedsCount, _controller.GetCategoryCount("feeds"));

        UpdateSyncStatusIndicator(snap, _controller.SyncProgress);
        RebuildHierarchicalNavGroups(snap);
    }

    private void ApplyLocalizedShellChrome(LocalizationService loc)
    {
        string navAll = loc.Get("Nav_All");
        NavAllLabel.Text = navAll;
        ToolTipService.SetToolTip(NavAllItem, navAll);
        AutomationProperties.SetName(NavAllItem, navAll);

        string navUnread = loc.Get("Nav_Unread");
        NavUnreadItem.Content = navUnread;
        ToolTipService.SetToolTip(NavUnreadItem, navUnread);
        AutomationProperties.SetName(NavUnreadItem, navUnread);

        string navReviews = loc.Get("Nav_Reviews");
        NavReviewsLabel.Text = navReviews;
        ToolTipService.SetToolTip(NavReviewsItem, navReviews);
        AutomationProperties.SetName(NavReviewsItem, navReviews);

        string navMentions = loc.Get("Nav_Mentions");
        NavMentionsLabel.Text = navMentions;
        ToolTipService.SetToolTip(NavMentionsItem, navMentions);
        AutomationProperties.SetName(NavMentionsItem, navMentions);

        string navAlerts = loc.Get("Nav_Alerts");
        NavAlertsItem.Content = navAlerts;
        ToolTipService.SetToolTip(NavAlertsItem, navAlerts);
        AutomationProperties.SetName(NavAlertsItem, navAlerts);

        string navTasks = loc.Get("Nav_Tasks");
        NavTasksLabel.Text = navTasks;
        ToolTipService.SetToolTip(NavTasksItem, navTasks);
        AutomationProperties.SetName(NavTasksItem, navTasks);

        string navFeeds = loc.Get("Nav_Feeds");
        NavFeedsLabel.Text = navFeeds;
        ToolTipService.SetToolTip(NavFeedsItem, navFeeds);
        AutomationProperties.SetName(NavFeedsItem, navFeeds);

        string navAccounts = loc.Get("Nav_AccountsHeader");
        AccountsGroupItem.Content = navAccounts;
        ToolTipService.SetToolTip(AccountsGroupItem, navAccounts);
        AutomationProperties.SetName(AccountsGroupItem, navAccounts);

        string navSources = loc.Get("Nav_SourcesHeader");
        SourcesGroupItem.Content = navSources;
        ToolTipService.SetToolTip(SourcesGroupItem, navSources);
        AutomationProperties.SetName(SourcesGroupItem, navSources);

        string navAddAccount = loc.Get("Nav_AddAccount");
        AddAccountNavItem.Content = navAddAccount;
        ToolTipService.SetToolTip(AddAccountNavItem, navAddAccount);
        AutomationProperties.SetName(AddAccountNavItem, navAddAccount);

        ApplySettingsNavItemLocalization();

        string searchPlaceholder = loc.Get("SearchPlaceholder");
        TitleSearchBox.PlaceholderText = searchPlaceholder;
        AutomationProperties.SetName(TitleSearchBox, searchPlaceholder);

        string refreshTooltip = loc.Get("Action_RefreshTooltip");
        ToolTipService.SetToolTip(TitleRefreshButton, refreshTooltip);
        AutomationProperties.SetName(TitleRefreshButton, refreshTooltip);
    }

    private static void SetQuietCount(TextBlock target, ulong count)
    {
        if (count > 0)
        {
            target.Text = count > 999 ? "999+" : count.ToString(CultureInfo.InvariantCulture);
            target.Visibility = Visibility.Visible;
        }
        else
        {
            target.Text = string.Empty;
            target.Visibility = Visibility.Collapsed;
        }
    }

    private static void SetInfoBadge(InfoBadge badge, ulong count)
    {
        if (count > 0)
        {
            badge.Value = (int)Math.Min(count, 999UL);
            badge.Visibility = Visibility.Visible;
        }
        else
        {
            badge.Visibility = Visibility.Collapsed;
        }
    }

    private void UpdateSyncStatusIndicator(CabiStateSnapshot snap, CabiSyncProgress progress)
    {
        bool syncing = progress.InProgress || string.Equals(snap.Status, "loading", StringComparison.OrdinalIgnoreCase);
        bool isDark = _controller.IsDarkTheme;
        SyncProgressRing.IsActive = syncing;
        SyncProgressRing.Visibility = syncing ? Visibility.Visible : Visibility.Collapsed;
        SyncStatusDot.Visibility = syncing ? Visibility.Collapsed : Visibility.Visible;

        if (syncing)
        {
            string syncingText = progress.TotalAccounts > 0
                ? _controller.Loc.Format("Status_SyncingProgress", progress.CompletedAccounts, progress.TotalAccounts)
                : _controller.Loc.Get("Status_Syncing");
            SyncStatusText.Text = syncingText;
            ToolTipService.SetToolTip(SyncStatusPanel, syncingText);
            AutomationProperties.SetName(SyncStatusPanel, syncingText);
            return;
        }

        if (!snap.IsOnline || string.Equals(snap.Status, "offline", StringComparison.OrdinalIgnoreCase))
        {
            SyncStatusText.Text = _controller.Loc.Get("Status_Offline");
            SyncStatusDot.Fill = FluentIconHelper.SemanticNeutral(isDark).Foreground;
        }
        else if (snap.FailedAccountCount > 0 || snap.GlobalError is not null)
        {
            SyncStatusText.Text = _controller.Loc.Get("Status_Error");
            SyncStatusDot.Fill = FluentIconHelper.SemanticCritical(isDark).Foreground;
        }
        else if (snap.IsPaused)
        {
            SyncStatusText.Text = _controller.Loc.Get("Status_Paused");
            SyncStatusDot.Fill = FluentIconHelper.SemanticCaution(isDark).Foreground;
        }
        else
        {
            SyncStatusText.Text = snap.Accounts.Count == 0
                ? _controller.Loc.Get("Status_Ready")
                : _controller.Loc.Get("Status_Synced");
            SyncStatusDot.Fill = FluentIconHelper.SemanticSuccess(isDark).Foreground;
        }

        ToolTipService.SetToolTip(SyncStatusPanel, SyncStatusText.Text);
        AutomationProperties.SetName(SyncStatusPanel, SyncStatusText.Text);
    }

    private void RebuildHierarchicalNavGroups(CabiStateSnapshot snap)
    {
        _updatingNav = true;
        try
        {
            AccountsGroupItem.Visibility = snap.Accounts.Count > 0 ? Visibility.Visible : Visibility.Collapsed;

            Dictionary<string, int> forgeCounts = snap.Accounts
                .GroupBy(a => a.Forge, StringComparer.OrdinalIgnoreCase)
                .ToDictionary(g => g.Key, g => g.Count(), StringComparer.OrdinalIgnoreCase);

            List<string> desiredAccountTags = snap.Accounts.Select(static a => $"account:{a.Id}").ToList();
            List<NavigationViewItem> existingAccountItems = AccountsGroupItem.MenuItems
                .OfType<NavigationViewItem>()
                .ToList();
            bool accountsSameShape = existingAccountItems.Count == desiredAccountTags.Count &&
                existingAccountItems.Select(static i => i.Tag as string).SequenceEqual(desiredAccountTags, StringComparer.Ordinal);

            if (!accountsSameShape)
            {
                AccountsGroupItem.MenuItems.Clear();
            }

            for (int i = 0; i < snap.Accounts.Count; i++)
            {
                CabiAccount acct = snap.Accounts[i];
                string providerName = _controller.GetProviderDisplayName(acct.Forge);
                ulong unread = _controller.GetAccountUnreadCount(acct.Id);
                bool hasErr = _controller.AccountHasError(acct.Id);
                string cleanHost = FluentIconHelper.SanitizeHostnameForDisplay(acct.Hostname, acct.Forge);
                int sameForgeCount = forgeCounts.TryGetValue(acct.Forge, out int count) ? count : 1;
                string compactLabel = FormatSidebarAccountLabel(acct, providerName, sameForgeCount);
                string tooltipHandle = NotificationItemViewModel.FormatAccountHandle(acct);
                string tooltip = $"{providerName} · {tooltipHandle} ({cleanHost})";

                NavigationViewItem item;
                if (accountsSameShape)
                {
                    item = existingAccountItems[i];
                    if (item.Content is Grid existingGrid)
                    {
                        UpdateQuietCountContent(existingGrid, compactLabel, hasErr ? 0UL : unread);
                    }
                    else
                    {
                        item.Content = BuildQuietCountContent(compactLabel, hasErr ? 0UL : unread);
                    }
                }
                else
                {
                    item = new NavigationViewItem
                    {
                        Content = BuildQuietCountContent(compactLabel, hasErr ? 0UL : unread),
                        Tag = desiredAccountTags[i],
                        Icon = FluentIconHelper.CreateProviderIconElement(acct.Forge, string.Empty),
                    };
                    AccountsGroupItem.MenuItems.Add(item);
                }

                if (hasErr && item.InfoBadge is null)
                {
                    item.InfoBadge = new InfoBadge
                    {
                        Style = (Style)Application.Current.Resources["CriticalIconInfoBadgeStyle"],
                        IconSource = new FontIconSource { Glyph = FluentIconHelper.GlyphStatusExclamation },
                    };
                }
                else if (!hasErr && item.InfoBadge is not null)
                {
                    item.InfoBadge = null;
                }

                ToolTipService.SetToolTip(item, tooltip);
                AutomationProperties.SetName(item, compactLabel);
            }

            List<CabiContainerSummary> topContainers = _controller.Containers.Take(6).ToList();
            if (!string.IsNullOrWhiteSpace(_controller.ActiveAccountId) &&
                !string.IsNullOrWhiteSpace(_controller.ActiveRepository))
            {
                bool activeIncluded = topContainers.Any(c =>
                    string.Equals(c.AccountId, _controller.ActiveAccountId, StringComparison.Ordinal) &&
                    string.Equals(c.FullName, _controller.ActiveRepository, StringComparison.Ordinal));
                if (!activeIncluded)
                {
                    CabiContainerSummary? activeMatch = _controller.Containers.FirstOrDefault(c =>
                        string.Equals(c.AccountId, _controller.ActiveAccountId, StringComparison.Ordinal) &&
                        string.Equals(c.FullName, _controller.ActiveRepository, StringComparison.Ordinal));
                    if (activeMatch is not null)
                    {
                        topContainers.Add(activeMatch);
                    }
                }
            }

            SourcesGroupItem.Visibility = topContainers.Count > 0 ? Visibility.Visible : Visibility.Collapsed;

            if (!_sourcesExpansionInitialized && snap.Accounts.Count > 0)
            {
                // Collapse Sources by default when 4+ accounts exist so the sidebar stays serene & unclipped
                SourcesGroupItem.IsExpanded = snap.Accounts.Count < 4;
                _sourcesExpansionInitialized = true;
            }

            List<string> desiredContainerTags = topContainers
                .Select(static c => $"container:{c.AccountId}|{c.FullName}")
                .ToList();
            List<NavigationViewItem> existingContainerItems = SourcesGroupItem.MenuItems
                .OfType<NavigationViewItem>()
                .ToList();
            bool containersSameShape = existingContainerItems.Count == desiredContainerTags.Count &&
                existingContainerItems.Select(static i => i.Tag as string).SequenceEqual(desiredContainerTags, StringComparer.Ordinal);

            if (!containersSameShape)
            {
                SourcesGroupItem.MenuItems.Clear();
            }

            for (int i = 0; i < topContainers.Count; i++)
            {
                CabiContainerSummary container = topContainers[i];
                string cleanName = FluentIconHelper.SanitizeContainerDisplayName(container.DisplayName);
                if (string.IsNullOrWhiteSpace(cleanName))
                {
                    cleanName = container.DisplayName;
                }
                string tooltip = FluentIconHelper.SanitizeContainerDisplayName(container.FullName);

                NavigationViewItem item;
                if (containersSameShape)
                {
                    item = existingContainerItems[i];
                    if (item.Content is Grid existingGrid)
                    {
                        UpdateQuietCountContent(existingGrid, cleanName, container.UnreadCount);
                    }
                    else
                    {
                        item.Content = BuildQuietCountContent(cleanName, container.UnreadCount);
                    }
                }
                else
                {
                    item = new NavigationViewItem
                    {
                        Content = BuildQuietCountContent(cleanName, container.UnreadCount),
                        Tag = desiredContainerTags[i],
                        Icon = new FontIcon { Glyph = FluentIconHelper.GlyphFolder },
                    };
                    SourcesGroupItem.MenuItems.Add(item);
                }

                ToolTipService.SetToolTip(item, tooltip);
                AutomationProperties.SetName(item, cleanName);
            }

            RestoreNavSelectionCore();
        }
        finally
        {
            _updatingNav = false;
        }
    }

    private void RestoreNavSelection()
    {
        _updatingNav = true;
        try
        {
            RestoreNavSelectionCore();
        }
        finally
        {
            _updatingNav = false;
        }
    }

    private void RestoreNavSelectionCore()
    {
        object target;
        if (ContentFrame.Content is SettingsPage)
        {
            target = NavView.SettingsItem;
        }
        else if (!string.IsNullOrWhiteSpace(_controller.ActiveAccountId) &&
            !string.IsNullOrWhiteSpace(_controller.ActiveRepository) &&
            SourcesGroupItem.MenuItems
                .OfType<NavigationViewItem>()
                .FirstOrDefault(i => string.Equals(
                    i.Tag as string,
                    $"container:{_controller.ActiveAccountId}|{_controller.ActiveRepository}",
                    StringComparison.Ordinal)) is NavigationViewItem containerMatch)
        {
            target = containerMatch;
        }
        else if (!string.IsNullOrWhiteSpace(_controller.ActiveAccountId) &&
            AccountsGroupItem.MenuItems
                .OfType<NavigationViewItem>()
                .FirstOrDefault(i => string.Equals(
                    i.Tag as string,
                    $"account:{_controller.ActiveAccountId}",
                    StringComparison.Ordinal)) is NavigationViewItem accountMatch)
        {
            target = accountMatch;
        }
        else
        {
            target = _controller.ActiveCategory switch
            {
                "unread" => NavUnreadItem,
                "reviews" => NavReviewsItem,
                "mentions" => NavMentionsItem,
                "alerts" => NavAlertsItem,
                "tasks" => NavTasksItem,
                "feeds" => NavFeedsItem,
                _ => NavAllItem,
            };
        }

        if (!ReferenceEquals(NavView.SelectedItem, target))
        {
            NavView.SelectedItem = target;
        }
    }

    private static Grid BuildQuietCountContent(string label, ulong count)
    {
        var grid = new Grid { ColumnSpacing = 8 };
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });

        var labelBlock = new TextBlock
        {
            Text = label,
            TextWrapping = TextWrapping.NoWrap,
            MaxLines = 1,
            TextTrimming = TextTrimming.CharacterEllipsis,
            VerticalAlignment = VerticalAlignment.Center,
        };
        Grid.SetColumn(labelBlock, 0);
        grid.Children.Add(labelBlock);

        var countBlock = new TextBlock
        {
            MinWidth = 16,
            TextAlignment = TextAlignment.Center,
            Style = (Style)Application.Current.Resources["SecondaryCaptionTextBlockStyle"],
            VerticalAlignment = VerticalAlignment.Center,
        };
        Grid.SetColumn(countBlock, 1);
        grid.Children.Add(countBlock);

        UpdateQuietCountContent(grid, label, count);
        return grid;
    }

    private static void UpdateQuietCountContent(Grid grid, string label, ulong count)
    {
        if (grid.Children.Count > 0 && grid.Children[0] is TextBlock labelBlock)
        {
            labelBlock.Text = label;
        }
        if (grid.Children.Count > 1 && grid.Children[1] is TextBlock countBlock)
        {
            SetQuietCount(countBlock, count);
        }
    }

    private void OnSyncProgressUpdated(CabiSyncProgress progress)
    {
        if (_isClosed) return;
        UpdateSyncStatusIndicator(_controller.Snapshot, progress);
    }

    private void OnConfigUpdated(ForgeCueConfigDocument config)
    {
        if (_isClosed) return;
        ApplyConfigTheme(config.Ui.Theme);
        RefreshShellState();
    }

    private void MainWindow_Closed(object sender, WindowEventArgs args)
    {
        _isClosed = true;
        _controller.StateChanged -= RefreshShellState;
        _controller.SyncProgressUpdated -= OnSyncProgressUpdated;
        _controller.ConfigUpdated -= OnConfigUpdated;
        ShellRootGrid.ActualThemeChanged -= ShellRootGrid_ActualThemeChanged;
        Activated -= MainWindow_Activated;

        if (_trackedXamlRoot is not null)
        {
            _trackedXamlRoot.Changed -= XamlRoot_Changed;
            _trackedXamlRoot = null;
        }

        if (_inboxPage is not null)
        {
            _inboxPage.AddAccountRequested -= OnPageAddAccountRequested;
            _inboxPage.OpenSettingsRequested -= OnInboxOpenSettingsRequested;
            _inboxPage.UnbindController();
        }

        if (_settingsPage is not null)
        {
            _settingsPage.AddAccountRequested -= OnPageAddAccountRequested;
            _settingsPage.TestNotificationRequested -= OnSettingsTestNotificationRequested;
            _settingsPage.UnbindController();
        }
    }

    private void AppTitleBar_PaneToggleRequested(TitleBar sender, object args)
    {
        NavView.IsPaneOpen = !NavView.IsPaneOpen;
    }

    private void NavView_Loaded(object sender, RoutedEventArgs e)
    {
        NavView.ApplyTemplate();
        ApplySettingsNavItemLocalization();
        DispatcherQueue?.TryEnqueue(ApplySettingsNavItemLocalization);
    }

    private void ApplySettingsNavItemLocalization()
    {
        if (NavView.SettingsItem is NavigationViewItem settingsNavItem)
        {
            string label = _controller.Loc.Get("Nav_Settings");
            settingsNavItem.Content = label;
            ToolTipService.SetToolTip(settingsNavItem, label);
            AutomationProperties.SetName(settingsNavItem, label);
        }
    }

    private static string FormatSidebarAccountLabel(CabiAccount acct, string providerName, int sameForgeCount)
    {
        if (string.Equals(acct.Forge, "feed", StringComparison.OrdinalIgnoreCase))
        {
            return acct.Login;
        }

        return sameForgeCount > 1
            ? $"{providerName} · {acct.Login}"
            : providerName;
    }

    private void NavView_SelectionChanged(NavigationView sender, NavigationViewSelectionChangedEventArgs args)
    {
        if (_updatingNav) return;

        if (args.IsSettingsSelected)
        {
            ShowSettings();
            return;
        }

        if (args.SelectedItem is NavigationViewItem { Tag: string tag })
        {
            if (tag.StartsWith("category:", StringComparison.Ordinal))
            {
                _controller.SelectCategory(tag["category:".Length..]);
                ShowInbox();
            }
            else if (tag.StartsWith("account:", StringComparison.Ordinal))
            {
                _controller.SelectAccount(tag["account:".Length..]);
                ShowInbox();
            }
            else if (tag.StartsWith("container:", StringComparison.Ordinal))
            {
                string rest = tag["container:".Length..];
                int sep = rest.IndexOf('|');
                if (sep > 0)
                {
                    _controller.SelectContainer(rest[..sep], rest[(sep + 1)..]);
                    ShowInbox();
                }
            }
        }
    }

    private void NavView_ItemInvoked(NavigationView sender, NavigationViewItemInvokedEventArgs args)
    {
        if (args.InvokedItemContainer is NavigationViewItem { Tag: "action:add_account" })
        {
            AsyncHelper.SafeFireAndForget(
                OpenAddAccountDialogAsync,
                ex => _controller.ReportError(ex.Message));
        }
    }

    private void TitleSearchBox_TextChanged(AutoSuggestBox sender, AutoSuggestBoxTextChangedEventArgs args)
    {
        if (args.Reason == AutoSuggestionBoxTextChangeReason.UserInput)
        {
            _controller.SetSearchQuery(sender.Text);
            if (ContentFrame.Content is not InboxPage)
            {
                ShowInbox();
            }
        }
    }

    private void TitleSearchBox_QuerySubmitted(AutoSuggestBox sender, AutoSuggestBoxQuerySubmittedEventArgs args)
    {
        _controller.SetSearchQuery(args.QueryText);
        if (ContentFrame.Content is not InboxPage)
        {
            ShowInbox();
        }
    }

    private void TitleRefreshButton_Click(object sender, RoutedEventArgs e)
    {
        AsyncHelper.SafeFireAndForget(
            () => _controller.RefreshAsync(force: true),
            ex => _controller.ReportError(ex.Message));
    }

    private void SearchAccelerator_Invoked(KeyboardAccelerator sender, KeyboardAcceleratorInvokedEventArgs args)
    {
        TitleSearchBox.Focus(FocusState.Programmatic);
        args.Handled = true;
    }

    private void RefreshAccelerator_Invoked(KeyboardAccelerator sender, KeyboardAcceleratorInvokedEventArgs args)
    {
        args.Handled = true;
        AsyncHelper.SafeFireAndForget(
            () => _controller.RefreshAsync(force: true),
            ex => _controller.ReportError(ex.Message));
    }

    private void MainWindow_Activated(object sender, WindowActivatedEventArgs args)
    {
        bool deactivated = args.WindowActivationState == WindowActivationState.Deactivated;
        SyncStatusPanel.Opacity = deactivated ? 0.5 : 1.0;

        if (deactivated)
        {
            return;
        }

        DateTimeOffset now = DateTimeOffset.UtcNow;
        if (now - _lastFocusNotifyUtc < TimeSpan.FromSeconds(5))
        {
            return;
        }
        _lastFocusNotifyUtc = now;

        AsyncHelper.SafeFireAndForget(async () =>
        {
            if (_controller.Client.IsRunning)
            {
                await _controller.Client.NotifyWindowFocusedAsync();
            }
        });
    }
}
