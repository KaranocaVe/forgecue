using System.Globalization;
using ForgeCue.App.Services;
using ForgeCue.App.ViewModels;
using Microsoft.UI.Windowing;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Windows.Graphics;
using Windows.Win32;
using Windows.Win32.Foundation;

namespace ForgeCue.App.Views;

/// <summary>
/// Transient Windows 11 DesktopAcrylic system tray flyout anchored above the notification area
/// via <c>Shell_NotifyIconGetRect</c>. Preserves Win11 rounded corners and shadow through
/// <see cref="OverlappedPresenter.SetBorderAndTitleBar(bool, bool)"/>.
/// </summary>
public sealed partial class TrayFlyoutWindow : Window
{
    private const int FlyoutWidthDips = 420;
    private const int FlyoutHeightDips = 600;

    private readonly AppStateController _controller;
    private readonly TrayIconService? _trayService;
    private string _activeTab = "unread";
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
        FlyoutUnreadTab.Text = _controller.Loc.Get("Nav_Unread");
        FlyoutReviewsTab.Text = _controller.Loc.Get("Nav_Reviews");
        FlyoutAllTab.Text = _controller.Loc.Get("Nav_All");
        FlyoutOpenLink.Content = _controller.Loc.Get("Action_OpenForgeCue");

        ulong unread = _controller.Snapshot.UnreadCount;
        FlyoutUnreadCountText.Text = unread.ToString(CultureInfo.InvariantCulture);
        FlyoutUnreadPill.Visibility = unread > 0 ? Visibility.Visible : Visibility.Collapsed;

        string sourcesLabel = string.Format(
            CultureInfo.InvariantCulture,
            _controller.Loc.Get("Flyout_SourcesFormat"),
            _controller.Snapshot.Accounts.Count);

        FlyoutStatusText.Text = _controller.Snapshot.Status switch
        {
            "loading" => _controller.Loc.Get("Status_Syncing"),
            "offline" => _controller.Loc.Get("Status_Offline"),
            "paused" => _controller.Loc.Get("Status_Paused"),
            "error" => _controller.Loc.Get("Status_Error"),
            _ => $"{sourcesLabel} · {_controller.Loc.Get("Status_Synced")}",
        };

        List<NotificationItemViewModel> items = _controller.QueryFlatForFlyout(_activeTab, limit: 25);
        FlyoutListView.ItemsSource = items;
        FlyoutEmptyPanel.Visibility = items.Count == 0 ? Visibility.Visible : Visibility.Collapsed;
        FlyoutListView.Visibility = items.Count > 0 ? Visibility.Visible : Visibility.Collapsed;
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

    private async void FlyoutListView_ItemClick(object sender, ItemClickEventArgs e)
    {
        if (e.ClickedItem is NotificationItemViewModel item)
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
