using ForgeCue.App.ViewModels;
using ForgeCue.App.Views;
using ForgeCue.Core;
using Microsoft.UI;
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
    private readonly bool _isDemoMode;
    private readonly List<object> _dynamicAccountItems = [];
    private readonly List<object> _dynamicSourceItems = [];
    private InboxPage? _inboxPage;
    private SettingsPage? _settingsPage;
    private bool _updatingNav;
    private DateTimeOffset _lastFocusNotifyUtc = DateTimeOffset.MinValue;

    public UIElement CaptureRoot => ShellRootGrid;
    public ElementTheme CurrentEffectiveTheme => ShellRootGrid.ActualTheme;

    public MainWindow(AppStateController controller, bool isDemoMode = false)
    {
        _controller = controller;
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

    public void ApplyTheme(ElementTheme theme)
    {
        ShellRootGrid.RequestedTheme = theme;
        ContentFrame.RequestedTheme = theme;
        if (ContentFrame.Content is FrameworkElement page)
        {
            page.RequestedTheme = theme;
        }
        ShellRootGrid.UpdateLayout();
        UpdateTitleBarCaptionColors(theme);
    }

    public void ApplyConfigTheme(string? themeSlug)
    {
        ElementTheme target = (themeSlug ?? "SYSTEM").ToUpperInvariant() switch
        {
            "LIGHT" or "LIGHT_COLORBLIND" or "LIGHT_TRITANOPIA" => ElementTheme.Light,
            "DARK" or "DARK_COLORBLIND" or "DARK_TRITANOPIA" or "DARK_DIMMED" => ElementTheme.Dark,
            _ => ElementTheme.Default,
        };
        ApplyTheme(target);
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
            : Color.FromArgb(255, 25, 25, 25);
        tb.ButtonInactiveForegroundColor = isDark
            ? Color.FromArgb(255, 160, 160, 160)
            : Color.FromArgb(255, 110, 110, 110);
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
            _inboxPage = ContentFrame.Content as InboxPage;
            if (_inboxPage is not null)
            {
                _inboxPage.RequestedTheme = ShellRootGrid.RequestedTheme;
                _inboxPage.AddAccountRequested += async () => await OpenAddAccountDialogAsync();
                _inboxPage.OpenSettingsRequested += () => ShowSettings("accounts");
            }
        }
        else
        {
            if (_inboxPage is not null)
            {
                _inboxPage.RequestedTheme = ShellRootGrid.RequestedTheme;
                _inboxPage.RefreshView();
            }
        }

        _inboxPage?.SelectFirstItemIfNoneSelected();

        if (NavView.SelectedItem == NavView.SettingsItem)
        {
            _updatingNav = true;
            try
            {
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
            finally
            {
                _updatingNav = false;
            }
        }
    }

    public void SelectInboxNotificationByForge(string forge)
    {
        _inboxPage?.SelectNotificationByForge(forge);
    }

    public void ShowSettings(string tab = "general")
    {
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
            _settingsPage = ContentFrame.Content as SettingsPage;
            if (_settingsPage is not null)
            {
                _settingsPage.RequestedTheme = ShellRootGrid.RequestedTheme;
                _settingsPage.AddAccountRequested += async () => await OpenAddAccountDialogAsync();
            }
        }
        else if (_settingsPage is not null)
        {
            _settingsPage.RequestedTheme = ShellRootGrid.RequestedTheme;
        }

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

    public AddAccountDialog CreateAddAccountDialog()
    {
        return new AddAccountDialog(_controller)
        {
            XamlRoot = ShellRootGrid.XamlRoot,
            RequestedTheme = ShellRootGrid.ActualTheme,
        };
    }

    public async Task OpenAddAccountDialogAsync()
    {
        if (ShellRootGrid.XamlRoot is null)
        {
            return;
        }

        AddAccountDialog dialog = CreateAddAccountDialog();
        await dialog.ShowAsync();
        if (dialog.AddedAccount is not null)
        {
            await _controller.RefreshAsync(force: true);
        }
    }

    public void RefreshShellState()
    {
        CabiStateSnapshot snap = _controller.Snapshot;

        // Localized labels
        NavAllItem.Content = _controller.Loc.Get("Nav_All");
        NavUnreadItem.Content = _controller.Loc.Get("Nav_Unread");
        NavReviewsItem.Content = _controller.Loc.Get("Nav_Reviews");
        NavMentionsItem.Content = _controller.Loc.Get("Nav_Mentions");
        NavAlertsItem.Content = _controller.Loc.Get("Nav_Alerts");
        NavTasksItem.Content = _controller.Loc.Get("Nav_Tasks");
        NavFeedsItem.Content = _controller.Loc.Get("Nav_Feeds");
        AccountsNavHeader.Content = _controller.Loc.Get("Nav_AccountsHeader");
        SourcesNavHeader.Content = _controller.Loc.Get("Nav_SourcesHeader");
        AddAccountNavItem.Content = _controller.Loc.Get("Nav_AddAccount");
        if (NavView.SettingsItem is NavigationViewItem settingsNavItem)
        {
            settingsNavItem.Content = _controller.Loc.Get("Nav_Settings");
        }
        TitleSearchBox.PlaceholderText = _controller.Loc.Get("SearchPlaceholder");

        // Smart View InfoBadges
        SetBadge(BadgeAll, snap.UnreadCount);
        SetBadge(BadgeUnread, snap.UnreadCount);
        SetBadge(BadgeReviews, _controller.GetCategoryCount("reviews"));
        SetBadge(BadgeMentions, _controller.GetCategoryCount("mentions"));
        SetBadge(BadgeAlerts, _controller.GetCategoryCount("alerts"));
        SetBadge(BadgeTasks, _controller.GetCategoryCount("tasks"));
        SetBadge(BadgeFeeds, _controller.GetCategoryCount("feeds"));

        // Sync status pill
        UpdateSyncStatusPill(snap, _controller.SyncProgress);

        // Rebuild dynamic Accounts and Sources nav sections
        RebuildDynamicNavSections(snap);
    }

    private static void SetBadge(InfoBadge badge, ulong count)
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

    private void UpdateSyncStatusPill(CabiStateSnapshot snap, CabiSyncProgress progress)
    {
        bool syncing = progress.InProgress || string.Equals(snap.Status, "loading", StringComparison.OrdinalIgnoreCase);
        SyncProgressRing.IsActive = syncing;
        SyncProgressRing.Visibility = syncing ? Visibility.Visible : Visibility.Collapsed;
        SyncStatusDot.Visibility = syncing ? Visibility.Collapsed : Visibility.Visible;

        if (syncing)
        {
            SyncStatusText.Text = progress.TotalAccounts > 0
                ? $"Syncing {progress.CompletedAccounts}/{progress.TotalAccounts}…"
                : _controller.Loc.Get("Status_Syncing");
            return;
        }

        if (!snap.IsOnline || string.Equals(snap.Status, "offline", StringComparison.OrdinalIgnoreCase))
        {
            SyncStatusText.Text = _controller.Loc.Get("Status_Offline");
            SyncStatusDot.Fill = new SolidColorBrush(Color.FromArgb(255, 157, 157, 157));
        }
        else if (snap.FailedAccountCount > 0 || snap.GlobalError is not null)
        {
            SyncStatusText.Text = _controller.Loc.Get("Status_Error");
            SyncStatusDot.Fill = new SolidColorBrush(Color.FromArgb(255, 196, 43, 28));
        }
        else if (snap.IsPaused)
        {
            SyncStatusText.Text = _controller.Loc.Get("Status_Paused");
            SyncStatusDot.Fill = new SolidColorBrush(Color.FromArgb(255, 202, 138, 4));
        }
        else
        {
            SyncStatusText.Text = snap.Accounts.Count == 0
                ? "Ready"
                : _controller.Loc.Get("Status_Synced");
            SyncStatusDot.Fill = new SolidColorBrush(Color.FromArgb(255, 16, 124, 16));
        }
    }

    private void RebuildDynamicNavSections(CabiStateSnapshot snap)
    {
        _updatingNav = true;
        try
        {
            foreach (object old in _dynamicAccountItems)
            {
                NavView.MenuItems.Remove(old);
            }
            _dynamicAccountItems.Clear();

            foreach (object old in _dynamicSourceItems)
            {
                NavView.MenuItems.Remove(old);
            }
            _dynamicSourceItems.Clear();

            int acctInsertIdx = NavView.MenuItems.IndexOf(AccountsNavHeader) + 1;
            foreach (CabiAccount acct in snap.Accounts)
            {
                var item = new NavigationViewItem
                {
                    Content = new TextBlock
                    {
                        Text = $"@{acct.Login} ({NotificationItemViewModel.FormatProviderName(acct.Forge)})",
                        TextTrimming = TextTrimming.CharacterEllipsis,
                    },
                    Tag = $"account:{acct.Id}",
                    Icon = new FontIcon { Glyph = "\uE77B" },
                };

                bool hasErr = _controller.AccountHasError(acct.Id);
                ulong unread = _controller.GetAccountUnreadCount(acct.Id);
                if (hasErr)
                {
                    item.InfoBadge = new InfoBadge
                    {
                        Style = (Style)Application.Current.Resources["CriticalIconInfoBadgeStyle"],
                        IconSource = new SymbolIconSource { Symbol = Symbol.Important },
                    };
                }
                else if (unread > 0)
                {
                    item.InfoBadge = new InfoBadge
                    {
                        Value = (int)Math.Min(unread, 999UL),
                        Style = (Style)Application.Current.Resources["AttentionValueInfoBadgeStyle"],
                    };
                }

                ToolTipService.SetToolTip(item, $"{NotificationItemViewModel.FormatProviderName(acct.Forge)} · {acct.Hostname}");
                NavView.MenuItems.Insert(acctInsertIdx++, item);
                _dynamicAccountItems.Add(item);
            }

            int srcInsertIdx = NavView.MenuItems.IndexOf(SourcesNavHeader) + 1;
            foreach (CabiContainerSummary container in _controller.Containers.Take(8))
            {
                var item = new NavigationViewItem
                {
                    Content = new TextBlock
                    {
                        Text = container.DisplayName,
                        TextTrimming = TextTrimming.CharacterEllipsis,
                    },
                    Tag = $"container:{container.AccountId}|{container.FullName}",
                    Icon = new FontIcon { Glyph = "\uE8F1" },
                };

                if (container.UnreadCount > 0)
                {
                    item.InfoBadge = new InfoBadge
                    {
                        Value = (int)Math.Min(container.UnreadCount, 999UL),
                        Style = (Style)Application.Current.Resources["InformationalValueInfoBadgeStyle"],
                    };
                }

                ToolTipService.SetToolTip(item, container.FullName);
                NavView.MenuItems.Insert(srcInsertIdx++, item);
                _dynamicSourceItems.Add(item);
            }
        }
        finally
        {
            _updatingNav = false;
        }
    }

    private void OnSyncProgressUpdated(CabiSyncProgress progress)
    {
        UpdateSyncStatusPill(_controller.Snapshot, progress);
    }

    private void OnConfigUpdated(ForgeCueConfigDocument config)
    {
        ApplyConfigTheme(config.Ui.Theme);
        RefreshShellState();
    }

    private void AppTitleBar_PaneToggleRequested(TitleBar sender, object args)
    {
        NavView.IsPaneOpen = !NavView.IsPaneOpen;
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
        if (args.InvokedItemContainer is NavigationViewItem { Tag: "action:add_account" })
        {
            await OpenAddAccountDialogAsync();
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
        await _controller.RefreshAsync(force: true);
    }

    private void SearchAccelerator_Invoked(KeyboardAccelerator sender, KeyboardAcceleratorInvokedEventArgs args)
    {
        TitleSearchBox.Focus(FocusState.Programmatic);
        args.Handled = true;
    }

    private async void RefreshAccelerator_Invoked(KeyboardAccelerator sender, KeyboardAcceleratorInvokedEventArgs args)
    {
        args.Handled = true;
        await _controller.RefreshAsync(force: true);
    }

    private async void MainWindow_Activated(object sender, WindowActivatedEventArgs args)
    {
        if (args.WindowActivationState == WindowActivationState.Deactivated)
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
