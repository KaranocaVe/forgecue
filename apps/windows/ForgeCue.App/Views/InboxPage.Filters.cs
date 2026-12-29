using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace ForgeCue.App.Views;

public sealed partial class InboxPage
{
    public void OpenFilterFlyout()
    {
        FilterGroupButton.Flyout?.ShowAt(FilterGroupButton);
    }

    public void CloseFilterFlyout()
    {
        FilterGroupButton.Flyout?.Hide();
    }

    private void SyncMenuFlyoutCheckmarks()
    {
        if (_controller is null) return;

        ShowReadMenuItem.IsChecked = _controller.ShowRead;

        string gb = _controller.GroupBy;
        GroupRepoMenuItem.IsChecked = string.Equals(gb, "REPOSITORY", StringComparison.OrdinalIgnoreCase);
        GroupDateMenuItem.IsChecked = string.Equals(gb, "DATE", StringComparison.OrdinalIgnoreCase);
        GroupAccountMenuItem.IsChecked = string.Equals(gb, "ACCOUNT", StringComparison.OrdinalIgnoreCase);
        GroupCategoryMenuItem.IsChecked = string.Equals(gb, "SOURCE_CATEGORY", StringComparison.OrdinalIgnoreCase);
        GroupUrgencyMenuItem.IsChecked = string.Equals(gb, "URGENCY", StringComparison.OrdinalIgnoreCase);

        bool filterModified = _controller.ShowRead || !string.Equals(gb, "REPOSITORY", StringComparison.OrdinalIgnoreCase);
        FilterActiveDot.Visibility = filterModified ? Visibility.Visible : Visibility.Collapsed;

        string sort = _controller.SortOrder;
        SortStabilizedMenuItem.IsChecked = string.Equals(sort, "stabilized", StringComparison.OrdinalIgnoreCase);
        SortNewestMenuItem.IsChecked = string.Equals(sort, "updated_desc", StringComparison.OrdinalIgnoreCase);
        SortOldestMenuItem.IsChecked = string.Equals(sort, "updated_asc", StringComparison.OrdinalIgnoreCase);
        SortUrgencyMenuItem.IsChecked = string.Equals(sort, "urgency_desc", StringComparison.OrdinalIgnoreCase);
    }

    private void GroupByMenuItem_Click(object sender, RoutedEventArgs e)
    {
        if (_controller is not null && sender is MenuFlyoutItem { Tag: string mode })
        {
            _controller.SetGroupBy(mode);
        }
    }

    private void SortByMenuItem_Click(object sender, RoutedEventArgs e)
    {
        if (_controller is not null && sender is MenuFlyoutItem { Tag: string order })
        {
            _controller.SetSortOrder(order);
        }
    }

    private void ShowReadMenuItem_Click(object sender, RoutedEventArgs e)
    {
        if (_controller is not null)
        {
            _controller.SetShowRead(ShowReadMenuItem.IsChecked);
        }
    }
}
