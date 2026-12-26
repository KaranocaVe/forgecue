using ForgeCue.App.Services;
using ForgeCue.App.ViewModels;
using Microsoft.UI.Windowing;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Media;
using Windows.Graphics;
using Windows.Win32;
using Windows.Win32.Foundation;

namespace ForgeCue.App.Views;

/// <summary>
/// Transient Windows 11 DesktopAcrylic Notification Center (<c>Win+N</c>) tray flyout anchored
/// above the notification area via <c>Shell_NotifyIconGetRect</c>. Preserves Win11 8px rounded
/// corners and shadow through <see cref="OverlappedPresenter.SetBorderAndTitleBar(bool, bool)"/>.
/// </summary>
public sealed partial class TrayFlyoutWindow : Window
{
    private const int FlyoutWidthDips = 384;
    private const int FlyoutHeightDips = 560;
    private const int VisibleCardCap = 4;

    private readonly AppStateController _controller;
    private readonly TrayIconService? _trayService;
    private string _activeTab = "unread";
    private bool _isDarkTheme;
    public bool SuppressAutoHide { get; set; }

    public event Action? OpenMainWindowRequested;
    public event Action? OpenSettingsRequested;

    public TrayFlyoutWindow(AppStateController controller, TrayIconService? trayService)
    {
        _controller = controller;
        _trayService = trayService;

        InitializeComponent();
        ConfigureWindowChrome();

        _controller.StateChanged += RefreshItems;
        Activated += TrayFlyoutWindow_Activated;
    }

    private void ConfigureWindowChrome()
    {
        AppWindow.IsShownInSwitchers = false;

        if (AppWindow.Presenter is OverlappedPresenter presenter)
        {
            presenter.IsResizable = false;
            presenter.IsMaximizable = false;
            presenter.IsMinimizable = false;
            presenter.IsAlwaysOnTop = true;
            presenter.SetBorderAndTitleBar(hasBorder: true, hasTitleBar: false);
        }
    }

    public void ApplyTheme(ElementTheme theme)
    {
        FlyoutRootGrid.RequestedTheme = theme;
        FlyoutSelectorBar.RequestedTheme = theme;
        FlyoutGroupsControl.RequestedTheme = theme;
        _isDarkTheme = theme == ElementTheme.Dark ||
            (theme == ElementTheme.Default && FlyoutRootGrid.ActualTheme == ElementTheme.Dark);
        RefreshItems();
        FlyoutRootGrid.UpdateLayout();
    }

    public void ShowAnchored()
    {
        RefreshItems();
        PositionAboveTray();
        AppWindow.Show();
        Activate();
    }

    public void ToggleVisibility()
    {
        if (AppWindow.IsVisible)
        {
            AppWindow.Hide();
        }
        else
        {
            ShowAnchored();
        }
    }

    public void PositionAboveTray()
    {
        nint hwnd = WinRT.Interop.WindowNative.GetWindowHandle(this);
        uint dpi = PInvoke.GetDpiForWindow(new HWND(hwnd));
        double scale = dpi > 0 ? dpi / 96.0 : 1.0;

        int widthPx = (int)Math.Round(FlyoutWidthDips * scale);
        int heightPx = (int)Math.Round(FlyoutHeightDips * scale);
        int marginPx = (int)Math.Round(12 * scale);

        DisplayArea display = DisplayArea.GetFromWindowId(AppWindow.Id, DisplayAreaFallback.Primary);
        RectInt32 workArea = display.WorkArea;

        int x = workArea.X + workArea.Width - widthPx - marginPx;
        int y = workArea.Y + workArea.Height - heightPx - marginPx;

        if (_trayService is not null && _trayService.TryGetTrayIconRect(out RECT iconRect))
        {
            int iconCenterX = (iconRect.left + iconRect.right) / 2;
            x = Math.Clamp(iconCenterX - widthPx / 2, workArea.X + marginPx, workArea.X + workArea.Width - widthPx - marginPx);
            y = Math.Clamp(iconRect.top - heightPx - marginPx, workArea.Y + marginPx, workArea.Y + workArea.Height - heightPx - marginPx);
        }

        AppWindow.MoveAndResize(new RectInt32(x, y, widthPx, heightPx));
    }

    public void RefreshItems()
    {
        LocalizationService loc = _controller.Loc;

        FlyoutUnreadTab.Text = loc.Get("Nav_Unread");
        FlyoutReviewsTab.Text = loc.Get("Nav_Reviews");
        FlyoutAllTab.Text = loc.Get("Flyout_AllTab");
        FlyoutMarkAllReadButton.Content = loc.Get("Action_MarkAllRead");
        FlyoutOpenLink.Content = loc.Get("Action_OpenForgeCue");
        FlyoutEmptyTitle.Text = loc.Get("Empty_AllCaughtUpTitle");
        FlyoutEmptySubtitle.Text = loc.Get("Empty_FlyoutSubtitle");
        ToolTipService.SetToolTip(FlyoutRefreshButton, loc.Get("Action_Refresh"));
        ToolTipService.SetToolTip(FlyoutSettingsButton, loc.Get("Nav_Settings"));

        ulong unread = _controller.Snapshot.UnreadCount;
        if (unread > 0)
        {
            FlyoutUnreadCountText.Text = loc.Format("Flyout_UnreadCountFormat", unread);
            FlyoutUnreadCountText.Visibility = Visibility.Visible;
            FlyoutMarkAllReadButton.IsEnabled = true;
        }
        else
        {
            FlyoutUnreadCountText.Text = string.Empty;
            FlyoutUnreadCountText.Visibility = Visibility.Collapsed;
            FlyoutMarkAllReadButton.IsEnabled = false;
        }

        string sourcesLabel = loc.Format("Flyout_SourcesFormat", _controller.Snapshot.Accounts.Count);

        switch (_controller.Snapshot.Status)
        {
            case "loading":
                FlyoutStatusText.Text = loc.Get("Status_Syncing");
                FlyoutStatusDot.Fill = FluentIconHelper.SemanticAttention(_isDarkTheme).Foreground;
                break;
            case "offline":
                FlyoutStatusText.Text = loc.Get("Status_Offline");
                FlyoutStatusDot.Fill = FluentIconHelper.SemanticNeutral(_isDarkTheme).Foreground;
                break;
            case "paused":
                FlyoutStatusText.Text = loc.Get("Status_Paused");
                FlyoutStatusDot.Fill = FluentIconHelper.SemanticCaution(_isDarkTheme).Foreground;
                break;
            case "error":
                FlyoutStatusText.Text = loc.Get("Status_Error");
                FlyoutStatusDot.Fill = FluentIconHelper.SemanticCritical(_isDarkTheme).Foreground;
                break;
            default:
                FlyoutStatusText.Text = $"{sourcesLabel} · {loc.Get("Status_Synced")}";
                FlyoutStatusDot.Fill = FluentIconHelper.SemanticSuccess(_isDarkTheme).Foreground;
                break;
        }

        List<NotificationItemViewModel> allTabItems = _controller.QueryFlatForFlyout(_activeTab, limit: 30, isDarkOverride: _isDarkTheme);
        List<NotificationItemViewModel> visibleItems = allTabItems.Take(VisibleCardCap).ToList();
        int remaining = Math.Max(0, allTabItems.Count - visibleItems.Count);

        // Group visible cards by provider while preserving recency order of each provider's newest item
        var groupsByForge = new Dictionary<string, List<NotificationItemViewModel>>(StringComparer.OrdinalIgnoreCase);
        var forgeOrder = new List<string>();
        foreach (NotificationItemViewModel item in visibleItems)
        {
            string key = string.IsNullOrWhiteSpace(item.Model.Forge) ? item.ProviderBadge : item.Model.Forge;
            if (!groupsByForge.TryGetValue(key, out List<NotificationItemViewModel>? bucket))
            {
                bucket = [];
                groupsByForge[key] = bucket;
                forgeOrder.Add(key);
            }
            bucket.Add(item);
        }

        var providerGroups = new List<TrayProviderGroupViewModel>(forgeOrder.Count);
        foreach (string forgeKey in forgeOrder)
        {
            List<NotificationItemViewModel> bucket = groupsByForge[forgeKey];
            NotificationItemViewModel first = bucket[0];
            providerGroups.Add(new TrayProviderGroupViewModel(
                first.Model.Forge,
                first.ProviderBadge,
                first.ProviderIconPathData,
                bucket));
        }

        FlyoutGroupsControl.ItemsSource = providerGroups;
        FlyoutEmptyPanel.Visibility = visibleItems.Count == 0 ? Visibility.Visible : Visibility.Collapsed;
        FlyoutListContainer.Visibility = visibleItems.Count > 0 ? Visibility.Visible : Visibility.Collapsed;

        if (remaining > 0)
        {
            FlyoutShowMoreText.Text = loc.Format("Flyout_ShowMoreFormat", remaining);
            FlyoutShowMoreButton.Visibility = Visibility.Visible;
        }
        else
        {
            FlyoutShowMoreButton.Visibility = Visibility.Collapsed;
        }
    }

    private void TrayRow_PointerEntered(object sender, PointerRoutedEventArgs e)
    {
        SetHoverOverlayVisibility(sender as DependencyObject, visible: true);
    }

    private void TrayRow_PointerExited(object sender, PointerRoutedEventArgs e)
    {
        SetHoverOverlayVisibility(sender as DependencyObject, visible: false);
    }

    private static void SetHoverOverlayVisibility(DependencyObject? root, bool visible)
    {
        FrameworkElement? overlay = FindChildByTag(root, "TrayRowHoverActions");
        if (overlay is not null)
        {
            overlay.Opacity = visible ? 1.0 : 0.0;
            overlay.IsHitTestVisible = visible;
        }
    }

    private static FrameworkElement? FindChildByTag(DependencyObject? parent, string tag)
    {
        if (parent is null) return null;
        int count = VisualTreeHelper.GetChildrenCount(parent);
        for (int i = 0; i < count; i++)
        {
            DependencyObject child = VisualTreeHelper.GetChild(parent, i);
            if (child is FrameworkElement fe && string.Equals(fe.Tag as string, tag, StringComparison.Ordinal))
            {
                return fe;
            }
            FrameworkElement? nested = FindChildByTag(child, tag);
            if (nested is not null) return nested;
        }
        return null;
    }

    private static bool IsOriginatedInsideButton(DependencyObject? source, DependencyObject? stopAt)
    {
        DependencyObject? cur = source;
        while (cur is not null && !ReferenceEquals(cur, stopAt))
        {
            if (cur is Button)
            {
                return true;
            }
            cur = VisualTreeHelper.GetParent(cur);
        }
        return false;
    }

    private void TrayFlyoutWindow_Activated(object sender, WindowActivatedEventArgs args)
    {
        if (args.WindowActivationState == WindowActivationState.Deactivated &&
            !SuppressAutoHide &&
            !_controller.Config.Platform.KeepWindowOnBlur)
        {
            AppWindow.Hide();
        }
    }

    private void FlyoutSelectorBar_SelectionChanged(SelectorBar sender, SelectorBarSelectionChangedEventArgs args)
    {
        if (sender.SelectedItem is SelectorBarItem { Tag: string tab })
        {
            _activeTab = tab;
            RefreshItems();
        }
    }

    private async void TrayCard_Tapped(object sender, TappedRoutedEventArgs e)
    {
        if (IsOriginatedInsideButton(e.OriginalSource as DependencyObject, sender as DependencyObject))
        {
            return;
        }
        if (sender is FrameworkElement { Tag: NotificationItemViewModel item })
        {
            await _controller.OpenNotificationAsync(item);
        }
    }

    private async void RowMarkRead_Click(object sender, RoutedEventArgs e)
    {
        if (sender is FrameworkElement { Tag: NotificationItemViewModel item })
        {
            await _controller.MarkAsReadAsync(item);
        }
    }

    private async void RowMarkDone_Click(object sender, RoutedEventArgs e)
    {
        if (sender is FrameworkElement { Tag: NotificationItemViewModel item })
        {
            await _controller.MarkAsDoneAsync(item, FlyoutRootGrid.XamlRoot, FlyoutRootGrid.ActualTheme);
        }
    }

    private async void RowOpen_Click(object sender, RoutedEventArgs e)
    {
        if (sender is FrameworkElement { Tag: NotificationItemViewModel item })
        {
            await _controller.OpenNotificationAsync(item);
        }
    }

    private async void MarkAllRead_Click(object sender, RoutedEventArgs e)
    {
        await _controller.MarkAllAsync(asDone: false);
    }

    private async void Refresh_Click(object sender, RoutedEventArgs e)
    {
        await _controller.RefreshAsync(force: true);
    }

    private void OpenMainWindow_Click(object sender, RoutedEventArgs e)
    {
        AppWindow.Hide();
        OpenMainWindowRequested?.Invoke();
    }

    private void OpenSettings_Click(object sender, RoutedEventArgs e)
    {
        AppWindow.Hide();
        OpenSettingsRequested?.Invoke();
    }
}
