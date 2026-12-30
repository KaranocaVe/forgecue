using ForgeCue.App.Services;
using ForgeCue.App.ViewModels;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;

namespace ForgeCue.App.Views;

public sealed partial class InboxPage
{
    private int _copyLinkGeneration;

    /* ---- Hover Quick-Action Helpers ---- */

    private void GroupHeader_PointerEntered(object sender, PointerRoutedEventArgs e)
    {
        SetTaggedChildVisible(sender as DependencyObject, "GroupHoverActions", visible: true);
    }

    private void GroupHeader_PointerExited(object sender, PointerRoutedEventArgs e)
    {
        SetTaggedChildVisible(sender as DependencyObject, "GroupHoverActions", visible: false);
    }

    private void GroupHeader_DataContextChanged(FrameworkElement sender, DataContextChangedEventArgs args)
    {
        SetTaggedChildVisible(sender, "GroupHoverActions", visible: false);
    }

    private void GroupHeader_Unloaded(object sender, RoutedEventArgs e)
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

    private void ListRow_DataContextChanged(FrameworkElement sender, DataContextChangedEventArgs args)
    {
        SetTaggedChildVisible(sender, "RowHoverActions", visible: false);
    }

    private void ListRow_Unloaded(object sender, RoutedEventArgs e)
    {
        SetTaggedChildVisible(sender as DependencyObject, "RowHoverActions", visible: false);
    }

    private static void SetTaggedChildVisible(DependencyObject? parent, string tag, bool visible)
    {
        FrameworkElement? child = parent.FindDescendantByTag(tag);
        if (child is not null)
        {
            child.Visibility = visible ? Visibility.Visible : Visibility.Collapsed;
        }
    }

    /* ---- SwipeControl Capability Guard ---- */

    private void RowSwipeControl_Loaded(object sender, RoutedEventArgs e)
    {
        if (sender is SwipeControl swipe)
        {
            UpdateSwipeItems(swipe);
        }
    }

    private void RowSwipeControl_DataContextChanged(FrameworkElement sender, DataContextChangedEventArgs args)
    {
        if (sender is SwipeControl swipe)
        {
            SetTaggedChildVisible(swipe, "RowHoverActions", visible: false);
            UpdateSwipeItems(swipe);
        }
    }

    private void RowSwipeControl_Unloaded(object sender, RoutedEventArgs e)
    {
        if (sender is SwipeControl swipe)
        {
            SetTaggedChildVisible(swipe, "RowHoverActions", visible: false);
            DetachSwipeHandlers(swipe);
            swipe.LeftItems = null;
            swipe.RightItems = null;
        }
    }

    private void DetachSwipeHandlers(SwipeControl swipeControl)
    {
        if (swipeControl.LeftItems is not null)
        {
            foreach (SwipeItem existing in swipeControl.LeftItems)
            {
                existing.Invoked -= SwipeMarkRead_Invoked;
            }
        }

        if (swipeControl.RightItems is not null)
        {
            foreach (SwipeItem existing in swipeControl.RightItems)
            {
                existing.Invoked -= SwipeMarkDone_Invoked;
            }
        }
    }

    private void UpdateSwipeItems(SwipeControl swipeControl)
    {
        DetachSwipeHandlers(swipeControl);

        if (swipeControl.DataContext is NotificationItemViewModel item)
        {
            if (item.Unread)
            {
                var leftItems = new SwipeItems { Mode = SwipeMode.Execute };
                var readItem = new SwipeItem
                {
                    Text = item.MarkReadLabel,
                    IconSource = new FontIconSource { Glyph = FluentIconHelper.GlyphRead },
                };
                readItem.Invoked += SwipeMarkRead_Invoked;
                leftItems.Add(readItem);
                swipeControl.LeftItems = leftItems;
            }
            else
            {
                swipeControl.LeftItems = null;
            }

            if (item.SupportsDone)
            {
                var rightItems = new SwipeItems { Mode = SwipeMode.Execute };
                var doneItem = new SwipeItem
                {
                    Text = item.DoneActionLabel,
                    IconSource = item.DoneIconSource,
                };
                doneItem.Invoked += SwipeMarkDone_Invoked;
                rightItems.Add(doneItem);
                swipeControl.RightItems = rightItems;
            }
            else
            {
                swipeControl.RightItems = null;
            }
        }
        else
        {
            swipeControl.LeftItems = null;
            swipeControl.RightItems = null;
        }
    }

    /* ---- Selection & Navigation Handlers ---- */

    private void NotificationListView_SelectionChanged(object sender, SelectionChangedEventArgs e)
    {
        if (_suppressSelectionChanged) return;

        if (NotificationListView.SelectedItem is NotificationItemViewModel item)
        {
            // In narrow mode, SelectionChanged only tracks selection; detail opens on explicit ItemClick.
            RenderDetail(item);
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
        if (_controller is not AppStateController controller) return;
        NotificationItemViewModel? tappedItem = FindTappedNotificationItem(e.OriginalSource as DependencyObject, NotificationListView);
        if (tappedItem is not null)
        {
            RunControllerAction(() => controller.OpenNotificationAsync(tappedItem));
        }
    }

    private static NotificationItemViewModel? FindTappedNotificationItem(DependencyObject? source, DependencyObject stopAt)
    {
        if (source.HasAncestor<Button>(stopAt) || source.HasAncestor<ListViewHeaderItem>(stopAt))
        {
            return null;
        }

        ListViewItem? lvi = source.FindAncestor<ListViewItem>(stopAt);
        return lvi is null
            ? null
            : lvi.Content as NotificationItemViewModel ?? lvi.DataContext as NotificationItemViewModel;
    }

    private void NarrowBackButton_Click(object sender, RoutedEventArgs e)
    {
        _narrowShowingDetail = false;
        UpdateNarrowPaneVisibility();
        DispatcherQueue?.TryEnqueue(() =>
        {
            if (NotificationListView.SelectedItem is not null &&
                NotificationListView.ContainerFromItem(NotificationListView.SelectedItem) is Control container)
            {
                container.Focus(FocusState.Programmatic);
            }
            else
            {
                NotificationListView.Focus(FocusState.Programmatic);
            }
        });
    }

    /* ---- Guarded Async Action Handlers (Zero Unguarded async void) ---- */

    private void RunControllerAction(Func<Task> action)
    {
        AsyncHelper.SafeFireAndForget(
            action,
            ex => _controller?.ReportException(ex));
    }

    private Task<bool> MarkItemDoneWithConfirmAsync(NotificationItemViewModel item)
    {
        if (_controller is not AppStateController controller)
        {
            return Task.FromResult(false);
        }

        return controller.MarkAsDoneAsync(
            item,
            () => DialogService.ConfirmDestructiveDoneAsync(
                controller.Loc,
                XamlRoot,
                ActualTheme,
                controller.IsDarkTheme,
                controller.IsDarkDimmed));
    }

    private void RefreshButton_Click(object sender, RoutedEventArgs e)
    {
        if (_controller is AppStateController controller)
        {
            RunControllerAction(() => controller.RefreshAsync(force: true));
        }
    }

    private void MarkAllRead_Click(object sender, RoutedEventArgs e)
    {
        if (_controller is AppStateController controller)
        {
            RunControllerAction(() => controller.MarkAllAsync(asDone: false));
        }
    }

    private void MarkAllDone_Click(object sender, RoutedEventArgs e)
    {
        if (_controller is not AppStateController controller || !controller.HasAnyNonDestructiveDoneAccount)
        {
            return;
        }

        RunControllerAction(async () =>
        {
            bool confirmed = await DialogService.ConfirmMarkAllDoneAsync(
                controller.Loc,
                XamlRoot,
                ActualTheme,
                controller.IsDarkTheme,
                controller.IsDarkDimmed);
            if (confirmed && _controller is AppStateController activeController)
            {
                await activeController.MarkAllAsync(asDone: true);
            }
        });
    }

    private void GroupMarkRead_Click(object sender, RoutedEventArgs e)
    {
        if (_controller is AppStateController controller && sender is FrameworkElement { Tag: NotificationGroupViewModel group })
        {
            RunControllerAction(() => controller.MarkGroupAsync(group, asDone: false));
        }
    }

    private void GroupMarkDone_Click(object sender, RoutedEventArgs e)
    {
        if (_controller is AppStateController controller && sender is FrameworkElement { Tag: NotificationGroupViewModel group })
        {
            RunControllerAction(() => controller.MarkGroupAsync(group, asDone: true));
        }
    }

    private void RowQuickMarkRead_Click(object sender, RoutedEventArgs e)
    {
        if (_controller is AppStateController controller && sender is FrameworkElement { Tag: NotificationItemViewModel item })
        {
            RunControllerAction(() => controller.MarkAsReadAsync(item));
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
        if (_controller is AppStateController controller && sender is FrameworkElement { Tag: NotificationItemViewModel item })
        {
            RunControllerAction(() => controller.OpenNotificationAsync(item));
        }
    }

    private void SwipeMarkRead_Invoked(SwipeItem sender, SwipeItemInvokedEventArgs args)
    {
        if (_controller is AppStateController controller && args.SwipeControl.DataContext is NotificationItemViewModel item && item.Unread)
        {
            RunControllerAction(() => controller.MarkAsReadAsync(item));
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
        if (_controller is AppStateController controller && sender is FrameworkElement { DataContext: NotificationItemViewModel item })
        {
            RunControllerAction(() => controller.OpenNotificationAsync(item));
        }
    }

    private void ContextCopyLink_Click(object sender, RoutedEventArgs e)
    {
        if (_controller is AppStateController controller && sender is FrameworkElement { DataContext: NotificationItemViewModel item })
        {
            RunControllerAction(() => controller.CopyNotificationLinkAsync(item));
        }
    }

    private void ContextMarkRead_Click(object sender, RoutedEventArgs e)
    {
        if (_controller is AppStateController controller && sender is FrameworkElement { DataContext: NotificationItemViewModel item } && item.Unread)
        {
            RunControllerAction(() => controller.MarkAsReadAsync(item));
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
        if (_controller is AppStateController controller && sender is FrameworkElement { DataContext: NotificationItemViewModel item })
        {
            RunControllerAction(() => controller.ResolveNotificationAsync(item));
        }
    }

    private void ContextUnsubscribe_Click(object sender, RoutedEventArgs e)
    {
        if (_controller is AppStateController controller && sender is FrameworkElement { DataContext: NotificationItemViewModel item })
        {
            RunControllerAction(() => controller.UnsubscribeAsync(item));
        }
    }

    private void DetailOpen_Click(object sender, RoutedEventArgs e)
    {
        if (_controller is AppStateController controller && _selectedItem is NotificationItemViewModel item)
        {
            RunControllerAction(() => controller.OpenNotificationAsync(item));
        }
    }

    private void DetailMarkRead_Click(object sender, RoutedEventArgs e)
    {
        if (_controller is AppStateController controller && _selectedItem is NotificationItemViewModel item)
        {
            RunControllerAction(() => controller.MarkAsReadAsync(item));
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
        if (_controller is AppStateController controller && _selectedItem is NotificationItemViewModel item)
        {
            RunControllerAction(() => controller.ResolveNotificationAsync(item));
        }
    }

    private void DetailUnsubscribe_Click(object sender, RoutedEventArgs e)
    {
        if (_controller is AppStateController controller && _selectedItem is NotificationItemViewModel item)
        {
            RunControllerAction(() => controller.UnsubscribeAsync(item));
        }
    }

    private void ResetCopyLinkFeedback()
    {
        _copyLinkGeneration++;
        DetailCopyLinkIcon.Glyph = FluentIconHelper.GlyphCopy;
        if (_controller is not null)
        {
            ToolTipService.SetToolTip(DetailCopyLinkButton, _controller.Loc.Get("Action_CopyLink"));
        }
    }

    private void DetailCopyLink_Click(object sender, RoutedEventArgs e)
    {
        if (_controller is null || _selectedItem is not NotificationItemViewModel item)
        {
            return;
        }

        int generation = ++_copyLinkGeneration;
        RunControllerAction(async () =>
        {
            if (_controller is null) return;
            bool copied = await _controller.CopyNotificationLinkAsync(item);
            if (!copied || generation != _copyLinkGeneration)
            {
                return;
            }

            DetailCopyLinkIcon.Glyph = FluentIconHelper.GlyphCheckMark;
            ToolTipService.SetToolTip(DetailCopyLinkButton, _controller.Loc.Get("Action_Copied"));
            await Task.Delay(1500);
            if (_controller is not null && generation == _copyLinkGeneration)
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
        else if (_controller is AppStateController controller)
        {
            RunControllerAction(() => controller.RefreshAsync(force: true));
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

    private void EmptyStateCtaButton_Click(object sender, RoutedEventArgs e)
    {
        switch (_emptyStateAction)
        {
            case "add_account":
                AddAccountRequested?.Invoke();
                break;
            case "clear_filters":
                _controller?.ClearSearchAndFilters();
                break;
            case "retry":
                if (_controller is AppStateController controller)
                {
                    RunControllerAction(() => controller.RefreshAsync(force: true));
                }
                break;
        }
    }
}
