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
using Windows.System;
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
    private string? _lastLocalizedLanguage;
    private bool _isDarkTheme;
    private bool _requestedDarkDimmed;
    private bool _isDarkDimmed;
    private bool _suppressThemeRefresh;
    private bool _isClosed;
    private bool _needsRefresh = true;
    private int _activeModalDialogCount;
    private DateTimeOffset _lastDeactivatedUtc = DateTimeOffset.MinValue;
    public bool SuppressAutoHide { get; set; }

    public event Action? OpenMainWindowRequested;
    public event Action? OpenSettingsRequested;

    public TrayFlyoutWindow(AppStateController controller, TrayIconService? trayService)
    {
        _controller = controller;
        _trayService = trayService;

        InitializeComponent();
        ConfigureWindowChrome();

        _controller.StateChanged += OnControllerStateChanged;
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

        _requestedDarkDimmed = isDarkDimmed && theme == ElementTheme.Dark;
        bool targetDimmed = _requestedDarkDimmed && !FluentIconHelper.IsHighContrast();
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

        _isDarkTheme = ResolveEffectiveDarkTheme(theme);

        if (AppWindow.IsVisible)
        {
            RefreshItems(force: true);
            FlyoutRootGrid.UpdateLayout();
        }
        else
        {
            _needsRefresh = true;
        }
    }

    private bool ResolveEffectiveDarkTheme(ElementTheme requested)
    {
        if (requested == ElementTheme.Dark) return true;
        if (requested == ElementTheme.Light) return false;
        return AppWindow.IsVisible
            ? FlyoutRootGrid.ActualTheme == ElementTheme.Dark
            : _controller.IsDarkTheme;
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

        bool targetDimmed = _requestedDarkDimmed && !FluentIconHelper.IsHighContrast();
        if (targetDimmed != _isDarkDimmed)
        {
            _isDarkDimmed = targetDimmed;
            ApplyDarkDimmedOverrides(_isDarkDimmed);
        }

        _isDarkTheme = sender.ActualTheme == ElementTheme.Dark;
        if (AppWindow.IsVisible)
        {
            RefreshItems(force: true);
        }
        else
        {
            _needsRefresh = true;
        }
    }

    public void ShowAnchored()
    {
        if (_isClosed) return;

        bool targetDimmed = _requestedDarkDimmed && !FluentIconHelper.IsHighContrast();
        if (targetDimmed != _isDarkDimmed)
        {
            _isDarkDimmed = targetDimmed;
            ApplyDarkDimmedOverrides(_isDarkDimmed);
        }

        _isDarkTheme = ResolveEffectiveDarkTheme(FlyoutRootGrid.RequestedTheme);
        RefreshItems(force: true);
        PositionAboveTray();
        AppWindow.Show();

        nint hwnd = WinRT.Interop.WindowNative.GetWindowHandle(this);
        if (hwnd != 0)
        {
            PInvoke.SetForegroundWindow(new HWND(hwnd));
        }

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
            // Ignore tray-icon click that immediately follows the blur-hide triggered by clicking that icon.
            if (DateTimeOffset.UtcNow - _lastDeactivatedUtc < TimeSpan.FromMilliseconds(250))
            {
                return;
            }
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

        nint hwnd = WinRT.Interop.WindowNative.GetWindowHandle(this);
        if (dpi == 0 && hwnd != 0)
        {
            dpi = PInvoke.GetDpiForWindow(new HWND(hwnd));
        }

        RectInt32 targetRect = ComputeFlyoutRect(dpi, display, hasIconRect, iconRect);
        AppWindow.MoveAndResize(targetRect);

        // On multi-monitor mixed-DPI setups, moving across monitors can trigger a DWM rescale;
        // re-read effective window DPI and re-apply the exact rect if size or DPI drifted.
        if (hwnd != 0)
        {
            uint postDpi = PInvoke.GetDpiForWindow(new HWND(hwnd));
            if (postDpi > 0 && postDpi != dpi)
            {
                RectInt32 corrected = ComputeFlyoutRect(postDpi, display, hasIconRect, iconRect);
                AppWindow.MoveAndResize(corrected);
            }
            else if (AppWindow.Size.Width != targetRect.Width || AppWindow.Size.Height != targetRect.Height)
            {
                AppWindow.MoveAndResize(targetRect);
            }
        }
    }

    private static RectInt32 ComputeFlyoutRect(uint dpi, DisplayArea display, bool hasIconRect, RECT iconRect)
    {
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

        return new RectInt32(x, y, widthPx, heightPx);
    }

    public void RefreshItems(bool force = false)
    {
        if (_isClosed) return;

        // Avoid hidden-window query & layout churn while minimized/closed in the system tray.
        if (!force && !AppWindow.IsVisible)
        {
            _needsRefresh = true;
            return;
        }

        _needsRefresh = false;

        LocalizationService loc = _controller.Loc;
        CabiStateSnapshot snap = _controller.Snapshot;

        ApplyLocalizedChromeIfNeeded(loc);

        ulong unread = snap.UnreadCount;
        if (unread > 0)
        {
            FlyoutUnreadCountText.Text = loc.GetPlural("Flyout_UnreadCountFormat", unread, unread);
            FlyoutUnreadCountText.Visibility = Visibility.Visible;
            FlyoutMarkAllReadButton.IsEnabled = true;
        }
        else
        {
            FlyoutUnreadCountText.Text = string.Empty;
            FlyoutUnreadCountText.Visibility = Visibility.Collapsed;
            FlyoutMarkAllReadButton.IsEnabled = false;
        }

        string sourcesLabel = loc.GetPlural("Flyout_SourcesFormat", (long)snap.Accounts.Count, snap.Accounts.Count);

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

        // Delegate grouping and ordering directly to Rust Core `query_groups` (no manual C# LINQ re-grouping).
        (List<TrayProviderGroupViewModel> providerGroups, int remaining) =
            _controller.QueryGroupsForFlyout(_activeTab, VisibleCardCap, isDarkOverride: _isDarkTheme);
        bool hasVisible = providerGroups.Count > 0;

        FlyoutGroupsControl.ItemsSource = providerGroups;
        FlyoutEmptyPanel.Visibility = hasVisible ? Visibility.Collapsed : Visibility.Visible;
        FlyoutListContainer.Visibility = hasVisible ? Visibility.Visible : Visibility.Collapsed;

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

    private void ApplyLocalizedChromeIfNeeded(LocalizationService loc)
    {
        string activeLang = loc.ActiveLanguageCode;
        if (string.Equals(_lastLocalizedLanguage, activeLang, StringComparison.Ordinal))
        {
            return;
        }

        _lastLocalizedLanguage = activeLang;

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
    }

    private void OnControllerStateChanged()
    {
        if (_isClosed) return;
        RefreshItems(force: false);
    }

    private void EscapeAccelerator_Invoked(KeyboardAccelerator sender, KeyboardAcceleratorInvokedEventArgs args)
    {
        if (_isClosed || _activeModalDialogCount > 0) return;
        args.Handled = true;
        AppWindow.Hide();
    }

    private void FlyoutRootGrid_KeyDown(object sender, KeyRoutedEventArgs e)
    {
        if (_isClosed || _activeModalDialogCount > 0) return;
        if (e.Key == VirtualKey.Escape)
        {
            e.Handled = true;
            AppWindow.Hide();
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

    private void TrayRow_DataContextChanged(FrameworkElement sender, DataContextChangedEventArgs args)
    {
        SetHoverOverlayVisibility(sender, visible: false);
    }

    private void TrayRow_Unloaded(object sender, RoutedEventArgs e)
    {
        SetHoverOverlayVisibility(sender as DependencyObject, visible: false);
    }

    private void SetHoverOverlayVisibility(DependencyObject? root, bool visible)
    {
        FrameworkElement? overlay = FindChildByTag(root, "TrayRowHoverActions");
        if (overlay is not null)
        {
            overlay.Visibility = visible ? Visibility.Visible : Visibility.Collapsed;
        }

        if (FindChildByTag(root, "TrayCardBorder") is Border cardBorder)
        {
            if (visible)
            {
                if (FluentIconHelper.IsHighContrast())
                {
                    cardBorder.BorderBrush = FluentIconHelper.SemanticAttention(_isDarkTheme).Foreground;
                }
                else
                {
                    cardBorder.Background = ResolveTrayCardHoverBrush();
                }
            }
            else
            {
                cardBorder.ClearValue(Border.BackgroundProperty);
                cardBorder.ClearValue(Border.BorderBrushProperty);
            }
        }
    }

    private SolidColorBrush ResolveTrayCardHoverBrush()
    {
        if (_isDarkDimmed)
        {
            return new SolidColorBrush(Windows.UI.Color.FromArgb(255, 0x32, 0x39, 0x42));
        }

        return new SolidColorBrush(_isDarkTheme
            ? Windows.UI.Color.FromArgb(0x16, 0xFF, 0xFF, 0xFF)
            : Windows.UI.Color.FromArgb(0xE6, 0xFF, 0xFF, 0xFF));
    }

    private void TrayCard_KeyDown(object sender, KeyRoutedEventArgs e)
    {
        if (e.Key is not (VirtualKey.Enter or VirtualKey.Space))
        {
            return;
        }

        if (IsOriginatedInsideButton(e.OriginalSource as DependencyObject, sender as DependencyObject))
        {
            return;
        }

        if (sender is FrameworkElement { Tag: NotificationItemViewModel item })
        {
            e.Handled = true;
            AsyncHelper.SafeFireAndForget(
                () => _controller.OpenNotificationAsync(item),
                ex => _controller.ReportError(ex.Message));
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
        RefreshItems(force: false);
    }

    private void TrayFlyoutWindow_Activated(object sender, WindowActivatedEventArgs args)
    {
        if (_isClosed) return;

        if (args.WindowActivationState == WindowActivationState.Deactivated)
        {
            if (!SuppressAutoHide &&
                _activeModalDialogCount == 0 &&
                !_controller.Config.Platform.KeepWindowOnBlur)
            {
                _lastDeactivatedUtc = DateTimeOffset.UtcNow;
                AppWindow.Hide();
            }
        }
        else if (_needsRefresh)
        {
            RefreshItems(force: true);
        }
    }

    private void TrayFlyoutWindow_Closed(object sender, WindowEventArgs args)
    {
        _isClosed = true;
        _controller.StateChanged -= OnControllerStateChanged;
        _controller.SyncProgressUpdated -= OnSyncProgressUpdated;
        FlyoutRootGrid.ActualThemeChanged -= FlyoutRootGrid_ActualThemeChanged;
        Activated -= TrayFlyoutWindow_Activated;
    }

    private void FlyoutSelectorBar_SelectionChanged(SelectorBar sender, SelectorBarSelectionChangedEventArgs args)
    {
        if (sender.SelectedItem is SelectorBarItem { Tag: string tab })
        {
            _activeTab = tab;
            RefreshItems(force: false);
        }
    }

    private void TrayCard_Tapped(object sender, TappedRoutedEventArgs e)
    {
        if (IsOriginatedInsideButton(e.OriginalSource as DependencyObject, sender as DependencyObject))
        {
            return;
        }

        if (sender is FrameworkElement { Tag: NotificationItemViewModel item })
        {
            AsyncHelper.SafeFireAndForget(
                () => _controller.OpenNotificationAsync(item),
                ex => _controller.ReportError(ex.Message));
        }
    }

    private void RowMarkRead_Click(object sender, RoutedEventArgs e)
    {
        if (sender is FrameworkElement { Tag: NotificationItemViewModel item })
        {
            AsyncHelper.SafeFireAndForget(
                () => _controller.MarkAsReadAsync(item),
                ex => _controller.ReportError(ex.Message));
        }
    }

    private void RowMarkDone_Click(object sender, RoutedEventArgs e)
    {
        if (sender is not FrameworkElement { Tag: NotificationItemViewModel item })
        {
            return;
        }

        _activeModalDialogCount++;
        AsyncHelper.SafeFireAndForget(
            () => _controller.MarkAsDoneAsync(
                item,
                () => DialogService.ConfirmDestructiveDoneAsync(
                    _controller.Loc,
                    FlyoutRootGrid.XamlRoot,
                    FlyoutRootGrid.RequestedTheme,
                    _controller.IsDarkTheme,
                    _controller.IsDarkDimmed)),
            ex => _controller.ReportError(ex.Message),
            onFinally: () => _activeModalDialogCount = Math.Max(0, _activeModalDialogCount - 1));
    }

    private void RowOpen_Click(object sender, RoutedEventArgs e)
    {
        if (sender is FrameworkElement { Tag: NotificationItemViewModel item })
        {
            AsyncHelper.SafeFireAndForget(
                () => _controller.OpenNotificationAsync(item),
                ex => _controller.ReportError(ex.Message));
        }
    }

    private void MarkAllRead_Click(object sender, RoutedEventArgs e)
    {
        AsyncHelper.SafeFireAndForget(
            () => _controller.MarkAllAsync(asDone: false),
            ex => _controller.ReportError(ex.Message));
    }

    private void Refresh_Click(object sender, RoutedEventArgs e)
    {
        AsyncHelper.SafeFireAndForget(
            () => _controller.RefreshAsync(force: true),
            ex => _controller.ReportError(ex.Message));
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
