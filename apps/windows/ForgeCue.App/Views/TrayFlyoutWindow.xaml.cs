using System.Drawing;
using ForgeCue.App.Services;
using ForgeCue.App.ViewModels;
using ForgeCue.Core;
using Microsoft.UI;
using Microsoft.UI.Windowing;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Media;
using Windows.Graphics;
using Windows.Win32;
using Windows.Win32.Foundation;
using Windows.Win32.Graphics.Gdi;
using Windows.Win32.UI.HiDpi;

namespace ForgeCue.App.Views;

/// <summary>
/// Transient Windows 11 DesktopAcrylic Notification Center (<c>Win+N</c>) tray flyout anchored
/// above the notification area via <c>Shell_NotifyIconGetRect</c>. Preserves Win11 8px rounded
/// corners and shadow through <see cref="OverlappedPresenter.SetBorderAndTitleBar(bool, bool)"/>.
/// </summary>
public sealed partial class TrayFlyoutWindow : Window
{
    private const int FlyoutWidthDips = 384;
    private const int FlyoutHeightDips = 568;
    private const int VisibleCardCap = 3;

    private readonly AppStateController _controller;
    private readonly TrayIconService? _trayService;
    private string _activeTab = "unread";
    private bool _isDarkTheme;
    private bool _isDarkDimmed;
    private bool _suppressThemeRefresh;
    private bool _isClosed;
    private int _activeModalDialogCount;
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
        _controller.SyncProgressUpdated += OnSyncProgressUpdated;
        FlyoutRootGrid.ActualThemeChanged += FlyoutRootGrid_ActualThemeChanged;
        Activated += TrayFlyoutWindow_Activated;
        Closed += TrayFlyoutWindow_Closed;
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

    public void ApplyTheme(ElementTheme theme, bool isDarkDimmed = false)
    {
        if (_isClosed) return;

        bool targetDimmed = isDarkDimmed && theme == ElementTheme.Dark && !FluentIconHelper.IsHighContrast();
        bool dimmedChanged = targetDimmed != _isDarkDimmed;
        _isDarkDimmed = targetDimmed;

        ApplyDarkDimmedOverrides(_isDarkDimmed);

        _suppressThemeRefresh = true;
        try
        {
            if (dimmedChanged && theme == ElementTheme.Dark && FlyoutRootGrid.RequestedTheme == ElementTheme.Dark)
            {
                FlyoutRootGrid.RequestedTheme = ElementTheme.Light;
            }

            FlyoutRootGrid.RequestedTheme = theme;
            FlyoutSelectorBar.RequestedTheme = theme;
            FlyoutGroupsControl.RequestedTheme = theme;
        }
        finally
        {
            _suppressThemeRefresh = false;
        }

        _isDarkTheme = theme == ElementTheme.Dark ||
            (theme == ElementTheme.Default && FlyoutRootGrid.ActualTheme == ElementTheme.Dark);
        RefreshItems();
        FlyoutRootGrid.UpdateLayout();
    }

    private void ApplyDarkDimmedOverrides(bool enabled)
    {
        if (enabled)
        {
            FlyoutRootGrid.Background = new SolidColorBrush(Windows.UI.Color.FromArgb(0xA6, 0x22, 0x27, 0x2E));
            FlyoutRootGrid.Resources["LayerOnAcrylicFillColorDefaultBrush"] =
                new SolidColorBrush(Windows.UI.Color.FromArgb(0xCC, 0x22, 0x27, 0x2E));
            foreach ((string key, Windows.UI.Color color) in FluentIconHelper.DarkDimmedSurfaceResources)
            {
                FlyoutRootGrid.Resources[key] = new SolidColorBrush(color);
            }
        }
        else
        {
            FlyoutRootGrid.Background = new SolidColorBrush(Colors.Transparent);
            FlyoutRootGrid.Resources.Remove("LayerOnAcrylicFillColorDefaultBrush");
            foreach ((string key, _) in FluentIconHelper.DarkDimmedSurfaceResources)
            {
                FlyoutRootGrid.Resources.Remove(key);
            }
        }
    }

    private void FlyoutRootGrid_ActualThemeChanged(FrameworkElement sender, object args)
    {
        if (_isClosed || _suppressThemeRefresh) return;

        _isDarkTheme = sender.ActualTheme == ElementTheme.Dark;
        RefreshItems();
    }

    public void ShowAnchored()
    {
        if (_isClosed) return;

        RefreshItems();
        PositionAboveTray();
        AppWindow.Show();
        Activate();
    }

    public void ToggleVisibility()
    {
        if (_isClosed) return;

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
        if (_isClosed) return;

        RECT iconRect = default;
        bool hasIconRect = _trayService is not null && _trayService.TryGetTrayIconRect(out iconRect);
        DisplayArea display;
        uint dpi = 0;

        if (hasIconRect)
        {
            var iconCenter = new PointInt32(
                (iconRect.left + iconRect.right) / 2,
                (iconRect.top + iconRect.bottom) / 2);
            display = DisplayArea.GetFromPoint(iconCenter, DisplayAreaFallback.Primary);

            try
            {
                HMONITOR monitor = PInvoke.MonitorFromPoint(
                    new Point(iconCenter.X, iconCenter.Y),
                    MONITOR_FROM_FLAGS.MONITOR_DEFAULTTONEAREST);
                if (!monitor.IsNull &&
                    PInvoke.GetDpiForMonitor(monitor, MONITOR_DPI_TYPE.MDT_EFFECTIVE_DPI, out uint dpiX, out _).Succeeded &&
                    dpiX > 0)
                {
                    dpi = dpiX;
                }
            }
            catch
            {
                dpi = 0;
            }
        }
        else
        {
            display = DisplayArea.GetFromWindowId(AppWindow.Id, DisplayAreaFallback.Primary);
        }

        if (dpi == 0)
        {
            nint hwnd = WinRT.Interop.WindowNative.GetWindowHandle(this);
            dpi = PInvoke.GetDpiForWindow(new HWND(hwnd));
        }

        double scale = dpi > 0 ? dpi / 96.0 : 1.0;
        RectInt32 workArea = display.WorkArea;

        int marginPx = (int)Math.Round(12 * scale);
        marginPx = Math.Min(marginPx, Math.Max(0, Math.Min(workArea.Width, workArea.Height) / 4));

        int maxWidthPx = Math.Max(1, workArea.Width - 2 * marginPx);
        int maxHeightPx = Math.Max(1, workArea.Height - 2 * marginPx);
        int widthPx = Math.Min((int)Math.Round(FlyoutWidthDips * scale), maxWidthPx);
        int heightPx = Math.Min((int)Math.Round(FlyoutHeightDips * scale), maxHeightPx);

        int minX = workArea.X + marginPx;
        int maxX = Math.Max(minX, workArea.X + workArea.Width - widthPx - marginPx);
        int minY = workArea.Y + marginPx;
        int maxY = Math.Max(minY, workArea.Y + workArea.Height - heightPx - marginPx);

        int x = maxX;
        int y = maxY;

        if (hasIconRect)
        {
            int iconCenterX = (iconRect.left + iconRect.right) / 2;
            x = Math.Clamp(iconCenterX - widthPx / 2, minX, maxX);

            int aboveY = iconRect.top - heightPx - marginPx;
            int belowY = iconRect.bottom + marginPx;
            y = aboveY >= minY
                ? Math.Clamp(aboveY, minY, maxY)
                : Math.Clamp(belowY, minY, maxY);
        }

        AppWindow.MoveAndResize(new RectInt32(x, y, widthPx, heightPx));
    }

    public void RefreshItems()
    {
        if (_isClosed) return;

        LocalizationService loc = _controller.Loc;
        CabiStateSnapshot snap = _controller.Snapshot;

        FlyoutUnreadTab.Text = loc.Get("Nav_Unread");
        FlyoutReviewsTab.Text = loc.Get("Nav_Reviews");
        FlyoutAllTab.Text = loc.Get("Flyout_AllTab");
        FlyoutOpenLink.Content = loc.Get("Action_OpenForgeCue");
        FlyoutEmptyTitle.Text = loc.Get("Empty_AllCaughtUpTitle");
        FlyoutEmptySubtitle.Text = loc.Get("Empty_FlyoutSubtitle");

        string refreshLabel = loc.Get("Action_Refresh");
        ToolTipService.SetToolTip(FlyoutRefreshButton, refreshLabel);
        AutomationProperties.SetName(FlyoutRefreshButton, refreshLabel);

        string markAllReadLabel = loc.Get("Action_MarkAllRead");
        ToolTipService.SetToolTip(FlyoutMarkAllReadButton, markAllReadLabel);
        AutomationProperties.SetName(FlyoutMarkAllReadButton, markAllReadLabel);

        string settingsLabel = loc.Get("Nav_Settings");
        ToolTipService.SetToolTip(FlyoutSettingsButton, settingsLabel);
        AutomationProperties.SetName(FlyoutSettingsButton, settingsLabel);

        ulong unread = snap.UnreadCount;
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

        string sourcesLabel = loc.Format("Flyout_SourcesFormat", snap.Accounts.Count);

        bool syncing = _controller.SyncProgress.InProgress ||
            string.Equals(snap.Status, "loading", StringComparison.OrdinalIgnoreCase);

        if (syncing)
        {
            FlyoutStatusText.Text = loc.Get("Status_Syncing");
            FlyoutStatusDot.Fill = FluentIconHelper.SemanticAttention(_isDarkTheme).Foreground;
        }
        else if (!snap.IsOnline || string.Equals(snap.Status, "offline", StringComparison.OrdinalIgnoreCase))
        {
            FlyoutStatusText.Text = loc.Get("Status_Offline");
            FlyoutStatusDot.Fill = FluentIconHelper.SemanticNeutral(_isDarkTheme).Foreground;
        }
        else if (snap.FailedAccountCount > 0 || snap.GlobalError is not null ||
            string.Equals(snap.Status, "error", StringComparison.OrdinalIgnoreCase))
        {
            FlyoutStatusText.Text = loc.Get("Status_Error");
            FlyoutStatusDot.Fill = FluentIconHelper.SemanticCritical(_isDarkTheme).Foreground;
        }
        else if (snap.IsPaused || string.Equals(snap.Status, "paused", StringComparison.OrdinalIgnoreCase))
        {
            FlyoutStatusText.Text = loc.Get("Status_Paused");
            FlyoutStatusDot.Fill = FluentIconHelper.SemanticCaution(_isDarkTheme).Foreground;
        }
        else
        {
            string readyOrSynced = snap.Accounts.Count == 0 ? loc.Get("Status_Ready") : loc.Get("Status_Synced");
            FlyoutStatusText.Text = $"{sourcesLabel} · {readyOrSynced}";
            FlyoutStatusDot.Fill = FluentIconHelper.SemanticSuccess(_isDarkTheme).Foreground;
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

    private void OnSyncProgressUpdated(CabiSyncProgress progress)
    {
        if (_isClosed) return;
        RefreshItems();
    }

    private void TrayFlyoutWindow_Activated(object sender, WindowActivatedEventArgs args)
    {
        if (_isClosed) return;

        if (args.WindowActivationState == WindowActivationState.Deactivated &&
            !SuppressAutoHide &&
            _activeModalDialogCount == 0 &&
            !_controller.Config.Platform.KeepWindowOnBlur)
        {
            AppWindow.Hide();
        }
    }

    private void TrayFlyoutWindow_Closed(object sender, WindowEventArgs args)
    {
        _isClosed = true;
        _controller.StateChanged -= RefreshItems;
        _controller.SyncProgressUpdated -= OnSyncProgressUpdated;
        FlyoutRootGrid.ActualThemeChanged -= FlyoutRootGrid_ActualThemeChanged;
        Activated -= TrayFlyoutWindow_Activated;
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
        try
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
        catch (Exception ex)
        {
            _controller.ReportError(ex.Message);
        }
    }

    private async void RowMarkRead_Click(object sender, RoutedEventArgs e)
    {
        try
        {
            if (sender is FrameworkElement { Tag: NotificationItemViewModel item })
            {
                await _controller.MarkAsReadAsync(item);
            }
        }
        catch (Exception ex)
        {
            _controller.ReportError(ex.Message);
        }
    }

    private async void RowMarkDone_Click(object sender, RoutedEventArgs e)
    {
        if (sender is not FrameworkElement { Tag: NotificationItemViewModel item })
        {
            return;
        }

        _activeModalDialogCount++;
        try
        {
            await _controller.MarkAsDoneAsync(item, FlyoutRootGrid.XamlRoot, FlyoutRootGrid.RequestedTheme);
        }
        catch (Exception ex)
        {
            _controller.ReportError(ex.Message);
        }
        finally
        {
            _activeModalDialogCount = Math.Max(0, _activeModalDialogCount - 1);
        }
    }

    private async void RowOpen_Click(object sender, RoutedEventArgs e)
    {
        try
        {
            if (sender is FrameworkElement { Tag: NotificationItemViewModel item })
            {
                await _controller.OpenNotificationAsync(item);
            }
        }
        catch (Exception ex)
        {
            _controller.ReportError(ex.Message);
        }
    }

    private async void MarkAllRead_Click(object sender, RoutedEventArgs e)
    {
        try
        {
            await _controller.MarkAllAsync(asDone: false);
        }
        catch (Exception ex)
        {
            _controller.ReportError(ex.Message);
        }
    }

    private async void Refresh_Click(object sender, RoutedEventArgs e)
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

    private void OpenMainWindow_Click(object sender, RoutedEventArgs e)
    {
        // Invoke before hiding flyout so foreground activation lock transfers cleanly.
        OpenMainWindowRequested?.Invoke();
        if (!_isClosed)
        {
            AppWindow.Hide();
        }
    }

    private void OpenSettings_Click(object sender, RoutedEventArgs e)
    {
        OpenSettingsRequested?.Invoke();
        if (!_isClosed)
        {
            AppWindow.Hide();
        }
    }
}
