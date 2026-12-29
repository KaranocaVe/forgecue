using ForgeCue.App.Services;
using ForgeCue.App.ViewModels;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Media;

namespace ForgeCue.App.Views;

public sealed partial class InboxPage
{
    /* ---- Hover Quick-Action Helpers ---- */

    private void GroupHeader_PointerEntered(object sender, PointerRoutedEventArgs e)
    {
        SetTaggedChildVisible(sender as DependencyObject, "GroupHoverActions", visible: true);
    }

    private void GroupHeader_PointerExited(object sender, PointerRoutedEventArgs e)
    {
        SetTaggedChildVisible(sender as DependencyObject, "GroupHoverActions", visible: false);
    }

    private void ListRow_PointerEntered(object sender, PointerRoutedEventArgs e)
    {
        SetTaggedChildVisible(sender as DependencyObject, "RowHoverActions", visible: true);
    }

    private void ListRow_PointerExited(object sender, PointerRoutedEventArgs e)
    {
        SetTaggedChildVisible(sender as DependencyObject, "RowHoverActions", visible: false);
    }

    private static void SetTaggedChildVisible(DependencyObject? parent, string tag, bool visible)
    {
        FrameworkElement? child = FindChildByTag(parent, tag);
        if (child is not null)
        {
            child.Opacity = visible ? 1.0 : 0.0;
            child.IsHitTestVisible = visible;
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

    /* ---- SwipeControl Capability Guard ---- */

    private void RowSwipeControl_Loaded(object sender, RoutedEventArgs e)
    {
        if (sender is SwipeControl swipe)
        {
            UpdateSwipeRightItems(swipe);
        }
    }

    private void RowSwipeControl_DataContextChanged(FrameworkElement sender, DataContextChangedEventArgs args)
    {
        if (sender is SwipeControl swipe)
        {
            UpdateSwipeRightItems(swipe);
        }
    }

    private void UpdateSwipeRightItems(SwipeControl swipeControl)
    {
        if (swipeControl.DataContext is NotificationItemViewModel item && item.SupportsDone)
        {
            var items = new SwipeItems { Mode = SwipeMode.Execute };
            var doneItem = new SwipeItem
            {
                Text = item.DoneActionLabel,
                IconSource = item.DoneIconSource,
            };
            doneItem.Invoked += SwipeMarkDone_Invoked;
            items.Add(doneItem);
            swipeControl.RightItems = items;
        }
        else
        {
            swipeControl.RightItems = null;
        }
    }

    /* ---- Selection & Navigation Handlers ---- */

    private void NotificationListView_SelectionChanged(object sender, SelectionChangedEventArgs e)
    {
        if (_suppressSelectionChanged) return;

        if (NotificationListView.SelectedItem is NotificationItemViewModel item)
        {
            RenderDetail(item);
            if (ActualWidth > 0 && ActualWidth < NarrowThresholdWidth)
            {
                _narrowShowingDetail = true;
                UpdateNarrowPaneVisibility();
            }
        }
    }

    private void NotificationListView_ItemClick(object sender, ItemClickEventArgs e)
    {
        if (e.ClickedItem is NotificationItemViewModel item)
        {
            if (!ReferenceEquals(_selectedItem, item))
            {
                SetSelectedItemProgrammatically(item);
                RenderDetail(item);
            }

            if (ActualWidth > 0 && ActualWidth < NarrowThresholdWidth)
            {
                _narrowShowingDetail = true;
                UpdateNarrowPaneVisibility();
            }
        }
    }

    private void NotificationListView_DoubleTapped(object sender, DoubleTappedRoutedEventArgs e)
    {
        if (_controller is null) return;
        NotificationItemViewModel? tappedItem = FindTappedNotificationItem(e.OriginalSource as DependencyObject, NotificationListView);
        if (tappedItem is not null)
        {
            RunControllerAction(() => _controller.OpenNotificationAsync(tappedItem));
        }
    }

    private static NotificationItemViewModel? FindTappedNotificationItem(DependencyObject? source, DependencyObject stopAt)
    {
        DependencyObject? cur = source;
        while (cur is not null && !ReferenceEquals(cur, stopAt))
        {
            if (cur is Button or ListViewHeaderItem)
            {
                return null;
            }
            if (cur is ListViewItem lvi)
            {
                return lvi.Content as NotificationItemViewModel
                    ?? lvi.DataContext as NotificationItemViewModel;
            }
            cur = VisualTreeHelper.GetParent(cur);
        }
        return null;
    }

    private void NarrowBackButton_Click(object sender, RoutedEventArgs e)
    {
        _narrowShowingDetail = false;
        UpdateNarrowPaneVisibility();
    }

    /* ---- Guarded Async Action Handlers (Zero Unguarded async void) ---- */

    private void RunControllerAction(Func<Task> action)
    {
        AsyncHelper.SafeFireAndForget(
            action,
            ex => _controller?.ReportError(ex.Message));
    }

    private Task<bool> MarkItemDoneWithConfirmAsync(NotificationItemViewModel item)
    {
        if (_controller is null)
        {
            return Task.FromResult(false);
        }

        return _controller.MarkAsDoneAsync(
            item,
            () => DialogService.ConfirmDestructiveDoneAsync(
                _controller.Loc,
                XamlRoot,
                ActualTheme,
                _controller.IsDarkTheme,
                _controller.IsDarkDimmed));
    }

    private void RefreshButton_Click(object sender, RoutedEventArgs e)
    {
        if (_controller is not null)
        {
            RunControllerAction(() => _controller.RefreshAsync(force: true));
        }
    }

    private void MarkAllRead_Click(object sender, RoutedEventArgs e)
    {
        if (_controller is not null)
        {
            RunControllerAction(() => _controller.MarkAllAsync(asDone: false));
        }
    }

    private void MarkAllDone_Click(object sender, RoutedEventArgs e)
    {
        if (_controller is not null && _controller.HasAnyNonDestructiveDoneAccount)
        {
            RunControllerAction(() => _controller.MarkAllAsync(asDone: true));
        }
    }

    private void GroupMarkRead_Click(object sender, RoutedEventArgs e)
    {
        if (_controller is not null && sender is FrameworkElement { Tag: NotificationGroupViewModel group })
        {
            RunControllerAction(() => _controller.MarkGroupAsync(group, asDone: false));
        }
    }

    private void GroupMarkDone_Click(object sender, RoutedEventArgs e)
    {
        if (_controller is not null && sender is FrameworkElement { Tag: NotificationGroupViewModel group })
        {
            RunControllerAction(() => _controller.MarkGroupAsync(group, asDone: true));
        }
    }

    private void RowQuickMarkRead_Click(object sender, RoutedEventArgs e)
    {
        if (_controller is not null && sender is FrameworkElement { Tag: NotificationItemViewModel item })
        {
            RunControllerAction(() => _controller.MarkAsReadAsync(item));
        }
    }

    private void RowQuickMarkDone_Click(object sender, RoutedEventArgs e)
    {
        if (_controller is not null && sender is FrameworkElement { Tag: NotificationItemViewModel item })
        {
            RunControllerAction(() => MarkItemDoneWithConfirmAsync(item));
        }
    }

    private void RowQuickOpen_Click(object sender, RoutedEventArgs e)
    {
        if (_controller is not null && sender is FrameworkElement { Tag: NotificationItemViewModel item })
        {
            RunControllerAction(() => _controller.OpenNotificationAsync(item));
        }
    }

    private void SwipeMarkRead_Invoked(SwipeItem sender, SwipeItemInvokedEventArgs args)
    {
        if (_controller is not null && args.SwipeControl.DataContext is NotificationItemViewModel item && item.Unread)
        {
            RunControllerAction(() => _controller.MarkAsReadAsync(item));
        }
    }

    private void SwipeMarkDone_Invoked(SwipeItem sender, SwipeItemInvokedEventArgs args)
    {
        if (_controller is not null && args.SwipeControl.DataContext is NotificationItemViewModel item && item.SupportsDone)
        {
            RunControllerAction(() => MarkItemDoneWithConfirmAsync(item));
        }
    }

    private void ContextOpen_Click(object sender, RoutedEventArgs e)
    {
        if (_controller is not null && sender is FrameworkElement { DataContext: NotificationItemViewModel item })
        {
            RunControllerAction(() => _controller.OpenNotificationAsync(item));
        }
    }

    private void ContextCopyLink_Click(object sender, RoutedEventArgs e)
    {
        if (_controller is not null && sender is FrameworkElement { DataContext: NotificationItemViewModel item })
        {
            RunControllerAction(() => _controller.CopyNotificationLinkAsync(item));
        }
    }

    private void ContextMarkRead_Click(object sender, RoutedEventArgs e)
    {
        if (_controller is not null && sender is FrameworkElement { DataContext: NotificationItemViewModel item } && item.Unread)
        {
            RunControllerAction(() => _controller.MarkAsReadAsync(item));
        }
    }

    private void ContextMarkDone_Click(object sender, RoutedEventArgs e)
    {
        if (_controller is not null && sender is FrameworkElement { DataContext: NotificationItemViewModel item })
        {
            RunControllerAction(() => MarkItemDoneWithConfirmAsync(item));
        }
    }

    private void ContextResolve_Click(object sender, RoutedEventArgs e)
    {
        if (_controller is not null && sender is FrameworkElement { DataContext: NotificationItemViewModel item })
        {
            RunControllerAction(() => _controller.ResolveNotificationAsync(item));
        }
    }

    private void ContextUnsubscribe_Click(object sender, RoutedEventArgs e)
    {
        if (_controller is not null && sender is FrameworkElement { DataContext: NotificationItemViewModel item })
        {
            RunControllerAction(() => _controller.UnsubscribeAsync(item));
        }
    }

    private void DetailOpen_Click(object sender, RoutedEventArgs e)
    {
        if (_controller is not null && _selectedItem is NotificationItemViewModel item)
        {
            RunControllerAction(() => _controller.OpenNotificationAsync(item));
        }
    }

    private void DetailMarkRead_Click(object sender, RoutedEventArgs e)
    {
        if (_controller is not null && _selectedItem is NotificationItemViewModel item)
        {
            RunControllerAction(() => _controller.MarkAsReadAsync(item));
        }
    }

    private void DetailMarkDone_Click(object sender, RoutedEventArgs e)
    {
        if (_controller is not null && _selectedItem is NotificationItemViewModel item)
        {
            RunControllerAction(() => MarkItemDoneWithConfirmAsync(item));
        }
    }

    private void DetailResolve_Click(object sender, RoutedEventArgs e)
    {
        if (_controller is not null && _selectedItem is NotificationItemViewModel item)
        {
            RunControllerAction(() => _controller.ResolveNotificationAsync(item));
        }
    }

    private void DetailUnsubscribe_Click(object sender, RoutedEventArgs e)
    {
        if (_controller is not null && _selectedItem is NotificationItemViewModel item)
        {
            RunControllerAction(() => _controller.UnsubscribeAsync(item));
        }
    }

    private void DetailCopyLink_Click(object sender, RoutedEventArgs e)
    {
        if (_controller is null || _selectedItem is not NotificationItemViewModel item)
        {
            return;
        }

        RunControllerAction(async () =>
        {
            if (_controller is null) return;
            bool copied = await _controller.CopyNotificationLinkAsync(item);
            if (!copied)
            {
                return;
            }

            DetailCopyLinkIcon.Glyph = FluentIconHelper.GlyphCheckMark;
            ToolTipService.SetToolTip(DetailCopyLinkButton, _controller.Loc.Get("Action_Copied"));
            await Task.Delay(1500);
            if (_controller is not null)
            {
                DetailCopyLinkIcon.Glyph = FluentIconHelper.GlyphCopy;
                ToolTipService.SetToolTip(DetailCopyLinkButton, _controller.Loc.Get("Action_CopyLink"));
            }
        });
    }

    private void InfoBarAction_Click(object sender, RoutedEventArgs e)
    {
        _dismissedBannerSignature = null;
        if (_pendingInfoBarAction == "settings")
        {
            OpenSettingsRequested?.Invoke();
        }
        else if (_controller is not null)
        {
            RunControllerAction(() => _controller.RefreshAsync(force: true));
        }
    }

    private void StatusInfoBar_Closed(InfoBar sender, InfoBarClosedEventArgs args)
    {
        if (_updatingInfoBar)
        {
            return;
        }

        _dismissedBannerSignature = _activeBannerSignature;
        StatusInfoBar.Visibility = Visibility.Collapsed;
        if (_activeBannerSignature?.StartsWith("action:", StringComparison.Ordinal) == true)
        {
            _controller?.ClearBannerError();
        }
    }

    private void EmptyStateAddAccount_Click(object sender, RoutedEventArgs e)
    {
        AddAccountRequested?.Invoke();
    }
}
