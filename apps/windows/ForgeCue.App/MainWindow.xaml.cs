using System.Globalization;
using ForgeCue.App.Services;
using ForgeCue.App.ViewModels;
using ForgeCue.App.Views;
using ForgeCue.Core;
using Microsoft.UI;
using Microsoft.UI.Composition.SystemBackdrops;
using Microsoft.UI.Windowing;
using Microsoft.UI.Xaml;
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
    private DateTimeOffset _lastFocusNotifyUtc = DateTimeOffset.MinValue;

    private static readonly (string Key, Color Color)[] DarkDimmedSurfaceOverrides =
    [
        ("CardBackgroundFillColorDefaultBrush", Color.FromArgb(255, 0x2D, 0x33, 0x3B)),
        ("CardBackgroundFillColorSecondaryBrush", Color.FromArgb(255, 0x26, 0x2C, 0x34)),
        ("CardStrokeColorDefaultBrush", Color.FromArgb(255, 0x44, 0x4C, 0x56)),
        ("LayerFillColorDefaultBrush", Color.FromArgb(0xD8, 0x22, 0x27, 0x2E)),
        ("DividerStrokeColorDefaultBrush", Color.FromArgb(255, 0x37, 0x3E, 0x47)),
        ("SolidBackgroundFillColorSecondaryBrush", Color.FromArgb(255, 0x2D, 0x33, 0x3B)),
    ];

    public UIElement CaptureRoot => ShellRootGrid;
    public ElementTheme CurrentEffectiveTheme => ShellRootGrid.ActualTheme;
    public ElementTheme CurrentRequestedTheme => ShellRootGrid.RequestedTheme;
    public bool IsDarkDimmed => _isDarkDimmed;

    public event Action<ElementTheme>? EffectiveThemeChanged;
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

        ResizeToDips(1280, 820);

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

    public void ResizeToDips(int widthDips, int heightDips)
    {
        nint hwnd = WinRT.Interop.WindowNative.GetWindowHandle(this);
        uint dpi = PInvoke.GetDpiForWindow(new HWND(hwnd));
        double scale = dpi > 0 ? dpi / 96.0 : 1.0;
        AppWindow.Resize(new SizeInt32(
            (int)Math.Round(widthDips * scale),
            (int)Math.Round(heightDips * scale)));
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

        // Force WinUI {ThemeResource} re-evaluation when toggling between DARK and DARK_DIMMED.
        _suppressThemeRefresh = true;
        try
        {
            if (dimmedChanged && theme == ElementTheme.Dark && ShellRootGrid.RequestedTheme == ElementTheme.Dark)
            {
                ShellRootGrid.RequestedTheme = ElementTheme.Light;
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
        _controller.SetEffectiveDarkTheme(isDark);

        ShellRootGrid.UpdateLayout();
        UpdateTitleBarCaptionColors(theme);
        UpdateSyncStatusIndicator(_controller.Snapshot, _controller.SyncProgress);
        ApplySettingsNavItemLocalization();
        RefreshActivePage();
    }

    private void ApplyDarkDimmedResourceOverrides(bool enabled)
    {
        if (enabled)
        {
            ShellRootGrid.Background = new SolidColorBrush(Color.FromArgb(0x66, 0x22, 0x27, 0x2E));
            foreach ((string key, Color color) in DarkDimmedSurfaceOverrides)
            {
                ShellRootGrid.Resources[key] = new SolidColorBrush(color);
            }
        }
        else
        {
            ShellRootGrid.Background = new SolidColorBrush(Colors.Transparent);
            foreach ((string key, _) in DarkDimmedSurfaceOverrides)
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

        bool isDark = sender.ActualTheme == ElementTheme.Dark;
        _controller.SetEffectiveDarkTheme(isDark);
        UpdateTitleBarCaptionColors(sender.RequestedTheme);
        UpdateSyncStatusIndicator(_controller.Snapshot, _controller.SyncProgress);
        RefreshActivePage();
        EffectiveThemeChanged?.Invoke(sender.RequestedTheme);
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

        bool isDark = requested == ElementTheme.Dark ||
            (requested == ElementTheme.Default && ShellRootGrid.ActualTheme == ElementTheme.Dark);

        AppWindowTitleBar tb = AppWindow.TitleBar;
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

    public void ShowSettings(string tab = "general")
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
                _settingsPage.RequestedTheme = ShellRootGrid.RequestedTheme;
                _settingsPage.BindUpdateService(_updateService);
                _settingsPage.AddAccountRequested -= OnPageAddAccountRequested;
                _settingsPage.AddAccountRequested += OnPageAddAccountRequested;
                _settingsPage.TestNotificationRequested -= OnSettingsTestNotificationRequested;
                _settingsPage.TestNotificationRequested += OnSettingsTestNotificationRequested;
            }
        }
        else if (_settingsPage is not null)
        {
            _settingsPage.RequestedTheme = ShellRootGrid.RequestedTheme;
            _settingsPage.BindUpdateService(_updateService);
            _settingsPage.RefreshLocalizedView();
        }

        // Top-level Settings destination stays highlighted in NavigationView footer;
        // never show Back arrow next to the Pane toggle button (eliminates <- / hamburger collision).
        AppTitleBar.IsBackButtonVisible = false;
        _settingsPage?.SelectTab(tab);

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

    private async void OnPageAddAccountRequested()
    {
        try
        {
            await OpenAddAccountDialogAsync();
        }
        catch (Exception ex)
        {
            _controller.ReportError(ex.Message);
        }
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
        return new AddAccountDialog(_controller)
        {
            XamlRoot = ShellRootGrid.XamlRoot,
            RequestedTheme = ShellRootGrid.RequestedTheme,
        };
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
            ContentDialogResult? result = await _controller.TryShowContentDialogAsync(dialog);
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

        // Localized labels & tooltips
        NavAllLabel.Text = loc.Get("Nav_All");
        ToolTipService.SetToolTip(NavAllItem, loc.Get("Nav_All"));

        NavUnreadItem.Content = loc.Get("Nav_Unread");
        ToolTipService.SetToolTip(NavUnreadItem, loc.Get("Nav_Unread"));

        NavReviewsLabel.Text = loc.Get("Nav_Reviews");
        ToolTipService.SetToolTip(NavReviewsItem, loc.Get("Nav_Reviews"));

        NavMentionsLabel.Text = loc.Get("Nav_Mentions");
        ToolTipService.SetToolTip(NavMentionsItem, loc.Get("Nav_Mentions"));

        NavAlertsItem.Content = loc.Get("Nav_Alerts");
        ToolTipService.SetToolTip(NavAlertsItem, loc.Get("Nav_Alerts"));

        NavTasksLabel.Text = loc.Get("Nav_Tasks");
        ToolTipService.SetToolTip(NavTasksItem, loc.Get("Nav_Tasks"));

        NavFeedsLabel.Text = loc.Get("Nav_Feeds");
        ToolTipService.SetToolTip(NavFeedsItem, loc.Get("Nav_Feeds"));

        AccountsGroupItem.Content = loc.Get("Nav_AccountsHeader");
        ToolTipService.SetToolTip(AccountsGroupItem, loc.Get("Nav_AccountsHeader"));

        SourcesGroupItem.Content = loc.Get("Nav_SourcesHeader");
        ToolTipService.SetToolTip(SourcesGroupItem, loc.Get("Nav_SourcesHeader"));

        AddAccountNavItem.Content = loc.Get("Nav_AddAccount");
        ToolTipService.SetToolTip(AddAccountNavItem, loc.Get("Nav_AddAccount"));

        ApplySettingsNavItemLocalization();

        TitleSearchBox.PlaceholderText = loc.Get("SearchPlaceholder");
        ToolTipService.SetToolTip(TitleRefreshButton, loc.Get("Action_RefreshTooltip"));

        // Restrained count policy: quiet right-aligned numbers on secondary views,
        // InfoBadge strictly reserved for Unread (Attention) & Alerts (Critical)
        SetQuietCount(NavAllCount, snap.TotalCount);
        SetInfoBadge(BadgeUnread, snap.UnreadCount);
        SetQuietCount(NavReviewsCount, _controller.GetCategoryCount("reviews"));
        SetQuietCount(NavMentionsCount, _controller.GetCategoryCount("mentions"));
        SetInfoBadge(BadgeAlerts, _controller.GetCategoryCount("alerts"));
        SetQuietCount(NavTasksCount, _controller.GetCategoryCount("tasks"));
        SetQuietCount(NavFeedsCount, _controller.GetCategoryCount("feeds"));

        UpdateSyncStatusIndicator(snap, _controller.SyncProgress);
        RebuildHierarchicalNavGroups(snap);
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
            SyncStatusText.Text = progress.TotalAccounts > 0
                ? _controller.Loc.Format("Status_SyncingProgress", progress.CompletedAccounts, progress.TotalAccounts)
                : _controller.Loc.Get("Status_Syncing");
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
    }

    private void RebuildHierarchicalNavGroups(CabiStateSnapshot snap)
    {
        _updatingNav = true;
        try
        {
            AccountsGroupItem.MenuItems.Clear();
            SourcesGroupItem.MenuItems.Clear();

            AccountsGroupItem.Visibility = snap.Accounts.Count > 0 ? Visibility.Visible : Visibility.Collapsed;

            Dictionary<string, int> forgeCounts = snap.Accounts
                .GroupBy(a => a.Forge, StringComparer.OrdinalIgnoreCase)
                .ToDictionary(g => g.Key, g => g.Count(), StringComparer.OrdinalIgnoreCase);

            foreach (CabiAccount acct in snap.Accounts)
            {
                string providerName = NotificationItemViewModel.FormatProviderName(acct.Forge);
                ulong unread = _controller.GetAccountUnreadCount(acct.Id);
                bool hasErr = _controller.AccountHasError(acct.Id);
                string cleanHost = FluentIconHelper.SanitizeHostnameForDisplay(acct.Hostname, acct.Forge);
                int sameForgeCount = forgeCounts.TryGetValue(acct.Forge, out int count) ? count : 1;
                string compactLabel = FormatSidebarAccountLabel(acct, providerName, sameForgeCount);

                var item = new NavigationViewItem
                {
                    Content = BuildQuietCountContent(compactLabel, hasErr ? 0UL : unread),
                    Tag = $"account:{acct.Id}",
                    Icon = FluentIconHelper.CreateProviderIconElement(acct.Forge, string.Empty),
                };

                if (hasErr)
                {
                    item.InfoBadge = new InfoBadge
                    {
                        Style = (Style)Application.Current.Resources["CriticalIconInfoBadgeStyle"],
                        IconSource = new FontIconSource { Glyph = FluentIconHelper.GlyphStatusExclamation },
                    };
                }

                string tooltipHandle = NotificationItemViewModel.FormatAccountHandle(acct);
                ToolTipService.SetToolTip(item, $"{providerName} · {tooltipHandle} ({cleanHost})");
                AccountsGroupItem.MenuItems.Add(item);
            }

            List<CabiContainerSummary> topContainers = _controller.Containers.Take(6).ToList();
            SourcesGroupItem.Visibility = topContainers.Count > 0 ? Visibility.Visible : Visibility.Collapsed;

            if (!_sourcesExpansionInitialized && snap.Accounts.Count > 0)
            {
                // Collapse Sources by default when 4+ accounts exist so the sidebar stays serene & unclipped
                SourcesGroupItem.IsExpanded = snap.Accounts.Count < 4;
                _sourcesExpansionInitialized = true;
            }

            foreach (CabiContainerSummary container in topContainers)
            {
                string cleanName = FluentIconHelper.SanitizeContainerDisplayName(container.DisplayName);
                if (string.IsNullOrWhiteSpace(cleanName))
                {
                    cleanName = container.DisplayName;
                }

                var item = new NavigationViewItem
                {
                    Content = BuildQuietCountContent(cleanName, container.UnreadCount),
                    Tag = $"container:{container.AccountId}|{container.FullName}",
                    Icon = new FontIcon { Glyph = FluentIconHelper.GlyphFolder },
                };

                ToolTipService.SetToolTip(item, FluentIconHelper.SanitizeContainerDisplayName(container.FullName));
                SourcesGroupItem.MenuItems.Add(item);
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
        if (ContentFrame.Content is SettingsPage)
        {
            NavView.SelectedItem = NavView.SettingsItem;
            return;
        }

        if (!string.IsNullOrWhiteSpace(_controller.ActiveAccountId) &&
            !string.IsNullOrWhiteSpace(_controller.ActiveRepository))
        {
            string expectedContainerTag = $"container:{_controller.ActiveAccountId}|{_controller.ActiveRepository}";
            NavigationViewItem? containerMatch = SourcesGroupItem.MenuItems
                .OfType<NavigationViewItem>()
                .FirstOrDefault(i => string.Equals(i.Tag as string, expectedContainerTag, StringComparison.Ordinal));
            if (containerMatch is not null)
            {
                NavView.SelectedItem = containerMatch;
                return;
            }
        }

        if (!string.IsNullOrWhiteSpace(_controller.ActiveAccountId))
        {
            string expectedAccountTag = $"account:{_controller.ActiveAccountId}";
            NavigationViewItem? accountMatch = AccountsGroupItem.MenuItems
                .OfType<NavigationViewItem>()
                .FirstOrDefault(i => string.Equals(i.Tag as string, expectedAccountTag, StringComparison.Ordinal));
            if (accountMatch is not null)
            {
                NavView.SelectedItem = accountMatch;
                return;
            }
        }

        NavView.SelectedItem = _controller.ActiveCategory switch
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

        if (count > 0)
        {
            var countBlock = new TextBlock
            {
                Text = count > 999 ? "999+" : count.ToString(CultureInfo.InvariantCulture),
                MinWidth = 16,
                TextAlignment = TextAlignment.Center,
                Style = (Style)Application.Current.Resources["SecondaryCaptionTextBlockStyle"],
                VerticalAlignment = VerticalAlignment.Center,
            };
            Grid.SetColumn(countBlock, 1);
            grid.Children.Add(countBlock);
        }

        return grid;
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

    private void AppTitleBar_BackRequested(TitleBar sender, object args)
    {
        ShowInbox();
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
        }
    }

    private static string FormatSidebarAccountLabel(CabiAccount acct, string providerName, int sameForgeCount)
    {
        if (string.Equals(acct.Forge, "feed", StringComparison.OrdinalIgnoreCase))
        {
            return acct.Login;
        }

        string shortProvider = acct.Forge.ToLowerInvariant() switch
        {
            "bitbucket_dc" or "bitbucket_data_center" => "Bitbucket DC",
            "gitea" => "Gitea",
            "huggingface" => "Hugging Face",
            _ => providerName,
        };

        return sameForgeCount > 1
            ? $"{shortProvider} · {acct.Login}"
            : shortProvider;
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

    private async void NavView_ItemInvoked(NavigationView sender, NavigationViewItemInvokedEventArgs args)
    {
        try
        {
            if (args.InvokedItemContainer is NavigationViewItem { Tag: "action:add_account" })
            {
                await OpenAddAccountDialogAsync();
            }
        }
        catch (Exception ex)
        {
            _controller.ReportError(ex.Message);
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

    private async void TitleRefreshButton_Click(object sender, RoutedEventArgs e)
    {
        try
        {
            await _controller.RefreshAsync(force: true);
        }
        catch (Exception ex)
        {
            _controller.ReportError(ex.Message);
        }
    }

    private void SearchAccelerator_Invoked(KeyboardAccelerator sender, KeyboardAcceleratorInvokedEventArgs args)
    {
        TitleSearchBox.Focus(FocusState.Programmatic);
        args.Handled = true;
    }

    private async void RefreshAccelerator_Invoked(KeyboardAccelerator sender, KeyboardAcceleratorInvokedEventArgs args)
    {
        args.Handled = true;
        try
        {
            await _controller.RefreshAsync(force: true);
        }
        catch (Exception ex)
        {
            _controller.ReportError(ex.Message);
        }
    }

    private async void MainWindow_Activated(object sender, WindowActivatedEventArgs args)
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

        try
        {
            if (_controller.Client.IsRunning)
            {
                await _controller.Client.NotifyWindowFocusedAsync();
            }
        }
        catch
        {
            // Ignore transient shutdown race.
        }
    }
}
