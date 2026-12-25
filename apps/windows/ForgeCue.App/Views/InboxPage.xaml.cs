using System.Globalization;
using ForgeCue.App.ViewModels;
using ForgeCue.Core;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Navigation;

using Windows.UI;

namespace ForgeCue.App.Views;

public sealed partial class InboxPage : Page
{
    private AppStateController? _controller;
    private NotificationItemViewModel? _selectedItem;
    private bool _narrowShowingDetail;
    private string? _pendingInfoBarAction;

    public event Action? AddAccountRequested;
    public event Action? OpenSettingsRequested;

    public InboxPage()
    {
        InitializeComponent();
        SizeChanged += InboxPage_SizeChanged;
    }

    public void BindController(AppStateController controller)
    {
        if (_controller is not null)
        {
            _controller.StateChanged -= OnStateChanged;
        }

        _controller = controller;
        _controller.StateChanged += OnStateChanged;
        RefreshView();
    }

    protected override void OnNavigatedTo(NavigationEventArgs e)
    {
        base.OnNavigatedTo(e);
        if (e.Parameter is AppStateController controller)
        {
            BindController(controller);
        }
    }

    protected override void OnNavigatedFrom(NavigationEventArgs e)
    {
        base.OnNavigatedFrom(e);
        if (_controller is not null)
        {
            _controller.StateChanged -= OnStateChanged;
        }
    }

    private void OnStateChanged()
    {
        RefreshView();
    }

    public void SelectFirstItemIfNoneSelected()
    {
        if (_selectedItem is not null) return;
        if (GroupedNotificationsSource.Source is List<NotificationGroupViewModel> groups)
        {
            NotificationItemViewModel? first = groups.SelectMany(g => g).FirstOrDefault();
            if (first is not null)
            {
                NotificationListView.SelectedItem = first;
                RenderDetail(first);
            }
        }
    }

    public void SelectNotificationByForge(string forge)
    {
        if (GroupedNotificationsSource.Source is List<NotificationGroupViewModel> groups)
        {
            NotificationItemViewModel? match = groups
                .SelectMany(g => g)
                .FirstOrDefault(i => string.Equals(i.Model.Forge, forge, StringComparison.OrdinalIgnoreCase));
            if (match is not null)
            {
                NotificationListView.SelectedItem = match;
                RenderDetail(match);
            }
        }
    }

    public void RefreshView()
    {
        if (_controller is null) return;

        ApplyLocalizedChrome();
        UpdateHeaderTitle();
        ShowReadToggleButton.IsChecked = _controller.ShowRead;
        UpdateStatusInfoBar();

        List<NotificationGroupViewModel> groups = _controller.QueryCurrentGroups();
        string? priorKey = _selectedItem?.CompositeKey;

        GroupedNotificationsSource.Source = groups;
        int totalVisible = groups.Sum(g => g.Count);
        ViewHeaderCountText.Text = totalVisible.ToString(CultureInfo.InvariantCulture);

        if (totalVisible == 0)
        {
            NotificationListView.Visibility = Visibility.Collapsed;
            EmptyStatePanel.Visibility = Visibility.Visible;
            if (_controller.Snapshot.Accounts.Count == 0)
            {
                EmptyStateIcon.Glyph = "\uE710";
                EmptyStateTitle.Text = _controller.Loc.Get("Empty_NoAccountsTitle");
                EmptyStateSubtitle.Text = _controller.Loc.Get("Empty_NoAccountsSubtitle");
                EmptyStateCtaButton.Content = _controller.Loc.Get("Nav_AddAccount");
                EmptyStateCtaButton.Visibility = Visibility.Visible;
            }
            else
            {
                EmptyStateIcon.Glyph = "\uE73E";
                EmptyStateTitle.Text = _controller.Loc.Get("Empty_AllCaughtUpTitle");
                EmptyStateSubtitle.Text = _controller.Loc.Get("Empty_AllCaughtUpSubtitle");
                EmptyStateCtaButton.Visibility = Visibility.Collapsed;
            }

            _selectedItem = null;
            RenderDetail(null);
            return;
        }

        NotificationListView.Visibility = Visibility.Visible;
        EmptyStatePanel.Visibility = Visibility.Collapsed;

        NotificationItemViewModel? nextSelection = null;
        if (!string.IsNullOrEmpty(priorKey))
        {
            nextSelection = groups.SelectMany(g => g).FirstOrDefault(i => i.CompositeKey == priorKey);
        }
        nextSelection ??= groups.SelectMany(g => g).FirstOrDefault();

        if (nextSelection is not null)
        {
            NotificationListView.SelectedItem = nextSelection;
            RenderDetail(nextSelection);
        }
    }

    private void ApplyLocalizedChrome()
    {
        if (_controller is null) return;
        RefreshBarButton.Label = _controller.Loc.Get("Action_Refresh");
        GroupByBarButton.Label = _controller.Loc.Get("Action_GroupBy");
        SortByBarButton.Label = _controller.Loc.Get("Action_SortBy");
        ShowReadToggleButton.Label = _controller.Loc.Get("Action_ShowRead");
        MarkAllReadBarButton.Label = _controller.Loc.Get("Action_MarkAllRead");
        MarkAllDoneBarButton.Label = _controller.Loc.Get("Action_MarkAllDone");
        DetailOpenButtonText.Text = _controller.Loc.Get("Action_OpenInBrowser");
        DetailMarkReadButtonText.Text = _controller.Loc.Get("Action_MarkRead");
        DetailResolveButtonText.Text = _controller.Loc.Get("Action_Resolve");
        DetailUnsubscribeButtonText.Text = _controller.Loc.Get("Action_Unsubscribe");
        DetailCopyLinkButtonText.Text = _controller.Loc.Get("Action_CopyLink");
        DetailExcerptHeading.Text = _controller.Loc.Get("Detail_Summary");
        DetailChecksHeading.Text = _controller.Loc.Get("Detail_Checks");
        DetailReviewersHeading.Text = _controller.Loc.Get("Detail_Reviewers");
        DetailMetadataHeading.Text = _controller.Loc.Get("Detail_Metadata");
        DetailLabelsHeading.Text = _controller.Loc.Get("Detail_Labels");
        DetailReactionsHeading.Text = _controller.Loc.Get("Detail_Reactions");
        NarrowBackButtonText.Text = _controller.Loc.Get("Detail_BackToList");
        DetailEmptyText.Text = _controller.Loc.Get("Empty_SelectNotification");
    }

    private void UpdateHeaderTitle()
    {
        if (_controller is null) return;

        if (!string.IsNullOrWhiteSpace(_controller.ActiveRepository))
        {
            ViewHeaderTitle.Text = _controller.ActiveRepository;
            return;
        }

        if (!string.IsNullOrWhiteSpace(_controller.ActiveAccountId))
        {
            CabiAccount? acct = _controller.Snapshot.Accounts.FirstOrDefault(a => a.Id == _controller.ActiveAccountId);
            ViewHeaderTitle.Text = acct is not null
                ? $"{NotificationItemViewModel.FormatProviderName(acct.Forge)} · @{acct.Login}"
                : "Account";
            return;
        }

        ViewHeaderTitle.Text = _controller.ActiveCategory switch
        {
            "unread" => _controller.Loc.Get("Nav_Unread"),
            "reviews" => _controller.Loc.Get("Nav_Reviews"),
            "mentions" => _controller.Loc.Get("Nav_Mentions"),
            "alerts" => _controller.Loc.Get("Nav_Alerts"),
            "tasks" => _controller.Loc.Get("Nav_Tasks"),
            "feeds" => _controller.Loc.Get("Nav_Feeds"),
            _ => _controller.Loc.Get("Nav_All"),
        };
    }

    private void UpdateStatusInfoBar()
    {
        if (_controller is null) return;
        CabiStateSnapshot snap = _controller.Snapshot;

        if (!string.IsNullOrWhiteSpace(_controller.LastBannerError))
        {
            StatusInfoBar.Severity = InfoBarSeverity.Error;
            StatusInfoBar.Title = "Action Error";
            StatusInfoBar.Message = _controller.LastBannerError;
            InfoBarActionButton.Content = _controller.Loc.Get("Action_Retry");
            _pendingInfoBarAction = "retry";
            StatusInfoBar.IsOpen = true;
            return;
        }

        if (!snap.IsOnline || string.Equals(snap.Status, "offline", StringComparison.OrdinalIgnoreCase))
        {
            StatusInfoBar.Severity = InfoBarSeverity.Informational;
            StatusInfoBar.Title = _controller.Loc.Get("Status_Offline");
            StatusInfoBar.Message = "Showing cached notifications. ForgeCue will sync automatically when connectivity returns.";
            InfoBarActionButton.Content = _controller.Loc.Get("Action_Retry");
            _pendingInfoBarAction = "retry";
            StatusInfoBar.IsOpen = true;
            return;
        }

        CabiAccountNotifications? ssoBucket = snap.AccountNotifications.FirstOrDefault(b => b.SsoRequired);
        if (ssoBucket is not null)
        {
            StatusInfoBar.Severity = InfoBarSeverity.Warning;
            StatusInfoBar.Title = "SSO Authorization Required";
            StatusInfoBar.Message = $"Authorize SAML SSO for @{ssoBucket.AccountLogin} ({ssoBucket.Hostname}) to resume syncing.";
            InfoBarActionButton.Content = _controller.Loc.Get("Action_OpenSettings");
            _pendingInfoBarAction = "settings";
            StatusInfoBar.IsOpen = true;
            return;
        }

        if (snap.FailedAccountCount > 0 || snap.GlobalError is not null)
        {
            string msg = snap.GlobalError?.Message
                ?? snap.AccountNotifications.FirstOrDefault(b => b.Error is not null)?.Error?.Message
                ?? $"{snap.FailedAccountCount} account(s) failed during the last sync.";
            StatusInfoBar.Severity = InfoBarSeverity.Warning;
            StatusInfoBar.Title = _controller.Loc.Get("Status_Error");
            StatusInfoBar.Message = msg;
            InfoBarActionButton.Content = _controller.Loc.Get("Action_Retry");
            _pendingInfoBarAction = "retry";
            StatusInfoBar.IsOpen = true;
            return;
        }

        if (!snap.ConfigStatus.Valid || snap.ConfigStatus.NewerSchema)
        {
            StatusInfoBar.Severity = InfoBarSeverity.Warning;
            StatusInfoBar.Title = "Configuration Warning";
            StatusInfoBar.Message = snap.ConfigStatus.Error ?? "Configuration file has a newer schema version and is currently read-only.";
            InfoBarActionButton.Content = _controller.Loc.Get("Action_OpenSettings");
            _pendingInfoBarAction = "settings";
            StatusInfoBar.IsOpen = true;
            return;
        }

        StatusInfoBar.IsOpen = false;
    }

    private void RenderDetail(NotificationItemViewModel? item)
    {
        _selectedItem = item;
        if (item is null)
        {
            DetailEmptyPanel.Visibility = Visibility.Visible;
            DetailScrollViewer.Visibility = Visibility.Collapsed;
            return;
        }

        DetailEmptyPanel.Visibility = Visibility.Collapsed;
        DetailScrollViewer.Visibility = Visibility.Visible;

        DetailSubjectIcon.Glyph = item.SubjectGlyph;
        DetailProviderText.Text = item.ProviderBadge;

        DetailIdentifierPill.Visibility = item.HasIdentifier ? Visibility.Visible : Visibility.Collapsed;
        DetailIdentifierText.Text = item.Identifier;

        DetailStatePill.Visibility = item.HasStateBadge ? Visibility.Visible : Visibility.Collapsed;
        DetailStateText.Text = item.StateBadge;

        DetailUrgencyPill.Visibility = item.IsUrgentOrHigh ? Visibility.Visible : Visibility.Collapsed;
        DetailUrgencyText.Text = item.UrgencyBadge;

        DetailStackPill.Visibility = item.HasStackInfo ? Visibility.Visible : Visibility.Collapsed;
        DetailStackText.Text = item.StackSummary;

        DetailTitleText.Text = item.Title;
        DetailRepoText.Text = item.RepoFullName;
        DetailActorText.Text = item.HasActor ? item.ActorDisplay : item.ReasonBadge;
        DetailBotBadge.Visibility = item.ActorIsBot ? Visibility.Visible : Visibility.Collapsed;
        DetailTimeText.Text = $"· {item.RelativeTime}";
        DetailCommentsText.Text = string.IsNullOrEmpty(item.CommentCountText) ? string.Empty : $"· {item.CommentCountText}";

        // Capability-driven action buttons (strictly honoring Core capabilities!)
        DetailMarkReadButton.IsEnabled = item.Unread;
        ToolTipService.SetToolTip(
            DetailMarkReadButton,
            item.IsLocalWatermark && _controller is not null
                ? _controller.Loc.Get("LocalWatermark_Tooltip")
                : null);

        DetailDoneButton.Visibility = item.DoneVisibility;
        DetailDoneButtonText.Text = item.DoneActionLabel;
        DetailDoneIcon.Glyph = item.DoneActionGlyph;
        if (item.IsDestructiveDone)
        {
            DetailDoneButton.Foreground = new SolidColorBrush(
                ActualTheme == ElementTheme.Dark
                    ? Color.FromArgb(255, 255, 153, 164)
                    : Color.FromArgb(255, 196, 43, 28));
        }
        else
        {
            DetailDoneButton.ClearValue(Control.ForegroundProperty);
        }

        DetailResolveButton.Visibility = item.ResolveVisibility;
        DetailUnsubscribeButton.Visibility = item.UnsubscribeVisibility;

        // Excerpt card
        DetailExcerptCard.Visibility = item.HasExcerpt ? Visibility.Visible : Visibility.Collapsed;
        DetailExcerptText.Text = item.Excerpt;

        // CI checks card
        DetailChecksCard.Visibility = item.HasChecks ? Visibility.Visible : Visibility.Collapsed;
        DetailChecksSummaryText.Text = item.ChecksSummary;
        DetailChecksProgress.Value = item.ChecksProgressValue;

        // Reviewers card
        DetailReviewersCard.Visibility = item.HasReviewers ? Visibility.Visible : Visibility.Collapsed;
        DetailReviewDecisionText.Text = item.ReviewDecisionLabel;
        DetailReviewersList.ItemsSource = item.Reviewers;

        // Issue fields & sub-issues card
        var fields = new List<IssueFieldViewModel>(item.IssueFields);
        if (!string.IsNullOrWhiteSpace(item.Model.IssueStatusName))
        {
            fields.Insert(0, new IssueFieldViewModel(new CabiIssueField { Name = "Status", Value = item.Model.IssueStatusName }));
        }
        if (!string.IsNullOrWhiteSpace(item.Model.MilestoneTitle))
        {
            fields.Add(new IssueFieldViewModel(new CabiIssueField { Name = "Milestone", Value = item.Model.MilestoneTitle }));
        }
        if (!string.IsNullOrWhiteSpace(item.Model.IssueTypeName))
        {
            fields.Add(new IssueFieldViewModel(new CabiIssueField { Name = "Type", Value = item.Model.IssueTypeName }));
        }

        bool showIssueCard = fields.Count > 0 || item.HasSubIssues;
        DetailIssueFieldsCard.Visibility = showIssueCard ? Visibility.Visible : Visibility.Collapsed;
        DetailIssueFieldsList.ItemsSource = fields;
        DetailSubIssuesPanel.Visibility = item.HasSubIssues ? Visibility.Visible : Visibility.Collapsed;
        DetailSubIssuesText.Text = item.SubIssueSummary;
        DetailSubIssuesProgress.Value = item.SubIssueProgressValue;

        // Labels & reactions card
        bool showLabelsCard = item.HasLabels || item.HasReactions;
        DetailLabelsReactionsCard.Visibility = showLabelsCard ? Visibility.Visible : Visibility.Collapsed;
        DetailLabelsSection.Visibility = item.HasLabels ? Visibility.Visible : Visibility.Collapsed;
        DetailLabelsList.ItemsSource = item.Labels;
        DetailReactionsSection.Visibility = item.HasReactions ? Visibility.Visible : Visibility.Collapsed;
        DetailReactionsList.ItemsSource = item.Reactions;
    }

    private void InboxPage_SizeChanged(object sender, SizeChangedEventArgs e)
    {
        UpdateNarrowPaneVisibility();
    }

    private void UpdateNarrowPaneVisibility()
    {
        bool isNarrow = ActualWidth > 0 && ActualWidth < 840;
        if (!isNarrow)
        {
            _narrowShowingDetail = false;
            MasterColumn.Width = new GridLength(390);
            DetailColumn.Width = new GridLength(1, GridUnitType.Star);
            NarrowBackButton.Visibility = Visibility.Collapsed;
            return;
        }

        if (_narrowShowingDetail && _selectedItem is not null)
        {
            MasterColumn.Width = new GridLength(0);
            DetailColumn.Width = new GridLength(1, GridUnitType.Star);
            NarrowBackButton.Visibility = Visibility.Visible;
        }
        else
        {
            MasterColumn.Width = new GridLength(1, GridUnitType.Star);
            DetailColumn.Width = new GridLength(0);
            NarrowBackButton.Visibility = Visibility.Collapsed;
        }
    }

    /* ---- Event Handlers ---- */

    private void NotificationListView_SelectionChanged(object sender, SelectionChangedEventArgs e)
    {
        if (NotificationListView.SelectedItem is NotificationItemViewModel item)
        {
            RenderDetail(item);
            if (ActualWidth > 0 && ActualWidth < 840)
            {
                _narrowShowingDetail = true;
                UpdateNarrowPaneVisibility();
            }
        }
    }

    private async void NotificationListView_DoubleTapped(object sender, DoubleTappedRoutedEventArgs e)
    {
        if (_controller is not null && _selectedItem is not null)
        {
            await _controller.OpenNotificationAsync(_selectedItem);
        }
    }

    private void NarrowBackButton_Click(object sender, RoutedEventArgs e)
    {
        _narrowShowingDetail = false;
        UpdateNarrowPaneVisibility();
    }

    private async void RefreshButton_Click(object sender, RoutedEventArgs e)
    {
        if (_controller is not null)
        {
            await _controller.RefreshAsync(force: true);
        }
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

    private void ShowReadToggle_Click(object sender, RoutedEventArgs e)
    {
        if (_controller is not null)
        {
            _controller.SetShowRead(ShowReadToggleButton.IsChecked == true);
        }
    }

    private async void MarkAllRead_Click(object sender, RoutedEventArgs e)
    {
        if (_controller is not null)
        {
            await _controller.MarkAllAsync(asDone: false);
        }
    }

    private async void MarkAllDone_Click(object sender, RoutedEventArgs e)
    {
        if (_controller is not null)
        {
            await _controller.MarkAllAsync(asDone: true);
        }
    }

    private async void GroupMarkRead_Click(object sender, RoutedEventArgs e)
    {
        if (_controller is not null && sender is FrameworkElement { Tag: NotificationGroupViewModel group })
        {
            await _controller.MarkGroupAsync(group, asDone: false);
        }
    }

    private async void GroupMarkDone_Click(object sender, RoutedEventArgs e)
    {
        if (_controller is not null && sender is FrameworkElement { Tag: NotificationGroupViewModel group })
        {
            await _controller.MarkGroupAsync(group, asDone: true);
        }
    }

    private async void SwipeMarkRead_Invoked(SwipeItem sender, SwipeItemInvokedEventArgs args)
    {
        if (_controller is not null && args.SwipeControl.DataContext is NotificationItemViewModel item)
        {
            await _controller.MarkAsReadAsync(item);
        }
    }

    private async void SwipeMarkDone_Invoked(SwipeItem sender, SwipeItemInvokedEventArgs args)
    {
        if (_controller is not null && args.SwipeControl.DataContext is NotificationItemViewModel item)
        {
            await _controller.MarkAsDoneAsync(item, XamlRoot, ActualTheme);
        }
    }

    private async void ContextOpen_Click(object sender, RoutedEventArgs e)
    {
        if (_controller is not null && sender is FrameworkElement { DataContext: NotificationItemViewModel item })
        {
            await _controller.OpenNotificationAsync(item);
        }
    }

    private async void ContextCopyLink_Click(object sender, RoutedEventArgs e)
    {
        if (_controller is not null && sender is FrameworkElement { DataContext: NotificationItemViewModel item })
        {
            await _controller.CopyNotificationLinkAsync(item);
        }
    }

    private async void ContextMarkRead_Click(object sender, RoutedEventArgs e)
    {
        if (_controller is not null && sender is FrameworkElement { DataContext: NotificationItemViewModel item })
        {
            await _controller.MarkAsReadAsync(item);
        }
    }

    private async void ContextMarkDone_Click(object sender, RoutedEventArgs e)
    {
        if (_controller is not null && sender is FrameworkElement { DataContext: NotificationItemViewModel item })
        {
            await _controller.MarkAsDoneAsync(item, XamlRoot, ActualTheme);
        }
    }

    private async void ContextResolve_Click(object sender, RoutedEventArgs e)
    {
        if (_controller is not null && sender is FrameworkElement { DataContext: NotificationItemViewModel item })
        {
            await _controller.ResolveNotificationAsync(item);
        }
    }

    private async void ContextUnsubscribe_Click(object sender, RoutedEventArgs e)
    {
        if (_controller is not null && sender is FrameworkElement { DataContext: NotificationItemViewModel item })
        {
            await _controller.UnsubscribeAsync(item);
        }
    }

    private async void DetailOpen_Click(object sender, RoutedEventArgs e)
    {
        if (_controller is not null && _selectedItem is not null)
        {
            await _controller.OpenNotificationAsync(_selectedItem);
        }
    }

    private async void DetailMarkRead_Click(object sender, RoutedEventArgs e)
    {
        if (_controller is not null && _selectedItem is not null)
        {
            await _controller.MarkAsReadAsync(_selectedItem);
        }
    }

    private async void DetailMarkDone_Click(object sender, RoutedEventArgs e)
    {
        if (_controller is not null && _selectedItem is not null)
        {
            await _controller.MarkAsDoneAsync(_selectedItem, XamlRoot, ActualTheme);
        }
    }

    private async void DetailResolve_Click(object sender, RoutedEventArgs e)
    {
        if (_controller is not null && _selectedItem is not null)
        {
            await _controller.ResolveNotificationAsync(_selectedItem);
        }
    }

    private async void DetailUnsubscribe_Click(object sender, RoutedEventArgs e)
    {
        if (_controller is not null && _selectedItem is not null)
        {
            await _controller.UnsubscribeAsync(_selectedItem);
        }
    }

    private async void DetailCopyLink_Click(object sender, RoutedEventArgs e)
    {
        if (_controller is not null && _selectedItem is not null)
        {
            await _controller.CopyNotificationLinkAsync(_selectedItem);
        }
    }

    private async void InfoBarAction_Click(object sender, RoutedEventArgs e)
    {
        if (_pendingInfoBarAction == "settings")
        {
            OpenSettingsRequested?.Invoke();
        }
        else if (_controller is not null)
        {
            await _controller.RefreshAsync(force: true);
        }
    }

    private void StatusInfoBar_Closed(InfoBar sender, InfoBarClosedEventArgs args)
    {
        _controller?.ClearBannerError();
    }

    private void EmptyStateAddAccount_Click(object sender, RoutedEventArgs e)
    {
        AddAccountRequested?.Invoke();
    }
}
