using System.Globalization;
using ForgeCue.App.Services;
using ForgeCue.App.ViewModels;
using ForgeCue.Core;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Navigation;
using Windows.UI;

namespace ForgeCue.App.Views;

public sealed partial class InboxPage : Page
{
    private const double NarrowThresholdWidth = 720.0;

    private AppStateController? _controller;
    private NotificationItemViewModel? _selectedItem;
    private bool _narrowShowingDetail;
    private bool _suppressSelectionChanged;
    private bool _updatingInfoBar;
    private bool _darkDimmedApplied;
    private string? _lastLocalizedLanguage;
    private bool? _lastDetailEmptyNoAccounts;
    private string? _activeBannerSignature;
    private string? _dismissedBannerSignature;
    private string? _pendingInfoBarAction;

    public event Action? AddAccountRequested;
    public event Action? OpenSettingsRequested;

    public InboxPage()
    {
        InitializeComponent();
        Loaded += (_, _) => UpdateNarrowPaneVisibility();
        SizeChanged += InboxPage_SizeChanged;
    }

    public void ApplyDarkDimmedSurface(bool isDarkDimmed)
    {
        bool effectiveDimmed = isDarkDimmed && !FluentIconHelper.IsHighContrast();
        if (effectiveDimmed == _darkDimmedApplied)
        {
            return;
        }

        _darkDimmedApplied = effectiveDimmed;
        if (effectiveDimmed)
        {
            var cardFill = new SolidColorBrush(Color.FromArgb(255, 0x2D, 0x33, 0x3B));
            var cardBorder = new SolidColorBrush(Color.FromArgb(255, 0x44, 0x4C, 0x56));
            MasterPane.Background = cardFill;
            MasterPane.BorderBrush = cardBorder;
            DetailPane.Background = cardFill;
            DetailPane.BorderBrush = cardBorder;
        }
        else
        {
            // MasterPane & DetailPane derive ThemeResource fills/strokes from InboxSheetBorderStyle,
            // so clearing the code-behind local override restores dynamic Light/Dark/HighContrast cards.
            MasterPane.ClearValue(Border.BackgroundProperty);
            MasterPane.ClearValue(Border.BorderBrushProperty);
            DetailPane.ClearValue(Border.BackgroundProperty);
            DetailPane.ClearValue(Border.BorderBrushProperty);
        }
    }

    public void SetNarrowDetailVisible(bool showDetail)
    {
        _narrowShowingDetail = showDetail && _selectedItem is not null;
        UpdateNarrowPaneVisibility();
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

    public void UnbindController()
    {
        if (_controller is not null)
        {
            _controller.StateChanged -= OnStateChanged;
            _controller = null;
        }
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

    private void SetSelectedItemProgrammatically(NotificationItemViewModel? item)
    {
        _suppressSelectionChanged = true;
        try
        {
            NotificationListView.SelectedItem = item;
        }
        finally
        {
            _suppressSelectionChanged = false;
        }
    }

    public void SelectFirstItemIfNoneSelected()
    {
        if (_selectedItem is not null) return;
        if (GroupedNotificationsSource.Source is List<NotificationGroupViewModel> groups)
        {
            NotificationItemViewModel? first = groups.SelectMany(g => g).FirstOrDefault();
            if (first is not null)
            {
                SetSelectedItemProgrammatically(first);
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
                SetSelectedItemProgrammatically(match);
                RenderDetail(match);
            }
        }
    }

    public void SelectNotificationByIdentifier(string identifier)
    {
        if (GroupedNotificationsSource.Source is List<NotificationGroupViewModel> groups)
        {
            NotificationItemViewModel? match = groups
                .SelectMany(g => g)
                .FirstOrDefault(i => string.Equals(i.Identifier, identifier, StringComparison.OrdinalIgnoreCase));
            if (match is not null)
            {
                SetSelectedItemProgrammatically(match);
                RenderDetail(match);
            }
        }
    }

    public void RefreshView()
    {
        if (_controller is null) return;

        ApplyLocalizedChrome();
        SyncMenuFlyoutCheckmarks();
        UpdateHeaderTitle();
        UpdateStatusInfoBar();

        bool canMarkAllDone = _controller.HasAnyNonDestructiveDoneAccount;
        MarkAllDoneMenuItem.IsEnabled = canMarkAllDone;
        MarkAllDoneMenuItem.Visibility = canMarkAllDone ? Visibility.Visible : Visibility.Collapsed;

        bool isDark = _controller.IsDarkTheme;
        List<NotificationGroupViewModel> groups = _controller.QueryCurrentGroups(isDarkOverride: isDark);
        string? priorKey = _selectedItem?.CompositeKey;

        _suppressSelectionChanged = true;
        try
        {
            GroupedNotificationsSource.Source = groups;
        }
        finally
        {
            _suppressSelectionChanged = false;
        }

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
                EmptyStateIcon.Glyph = FluentIconHelper.GlyphStatusCheck;
                EmptyStateTitle.Text = _controller.Loc.Get("Empty_AllCaughtUpTitle");
                EmptyStateSubtitle.Text = _controller.Loc.Get("Empty_AllCaughtUpSubtitle");
                EmptyStateCtaButton.Visibility = Visibility.Collapsed;
            }

            SetSelectedItemProgrammatically(null);
            _selectedItem = null;
            RenderDetail(null);
            _narrowShowingDetail = false;
            UpdateNarrowPaneVisibility();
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
            SetSelectedItemProgrammatically(nextSelection);
            RenderDetail(nextSelection);
            UpdateNarrowPaneVisibility();
        }
        else
        {
            SetSelectedItemProgrammatically(null);
            RenderDetail(null);
            _narrowShowingDetail = false;
            UpdateNarrowPaneVisibility();
        }
    }

    private void ApplyLocalizedChrome()
    {
        if (_controller is null) return;
        LocalizationService loc = _controller.Loc;

        string activeLanguage = loc.ActiveLanguageCode;
        bool noAccounts = _controller.Snapshot.Accounts.Count == 0;
        bool langChanged = !string.Equals(_lastLocalizedLanguage, activeLanguage, StringComparison.Ordinal);

        if (langChanged || _lastDetailEmptyNoAccounts != noAccounts)
        {
            _lastDetailEmptyNoAccounts = noAccounts;
            DetailEmptyText.Text = noAccounts
                ? loc.Get("Empty_NoAccountsDetail")
                : loc.Get("Empty_SelectNotification");
        }

        if (!langChanged)
        {
            return;
        }

        _lastLocalizedLanguage = activeLanguage;

        string filterTooltip = loc.Get("Tooltip_FilterAndGroup");
        ToolTipService.SetToolTip(FilterGroupButton, filterTooltip);
        AutomationProperties.SetName(FilterGroupButton, filterTooltip);

        string sortTooltip = loc.Get("Action_SortBy");
        ToolTipService.SetToolTip(SortByButton, sortTooltip);
        AutomationProperties.SetName(SortByButton, sortTooltip);

        string markAllReadLabel = loc.Get("Action_MarkAllRead");
        ToolTipService.SetToolTip(MarkAllReadHeaderButton, markAllReadLabel);
        AutomationProperties.SetName(MarkAllReadHeaderButton, markAllReadLabel);

        string moreTooltip = loc.Get("Tooltip_MoreActions");
        ToolTipService.SetToolTip(ListOverflowButton, moreTooltip);
        AutomationProperties.SetName(ListOverflowButton, moreTooltip);

        ShowReadMenuItem.Text = loc.Get("Action_ShowRead");
        GroupBySubMenu.Text = loc.Get("Action_GroupBy");
        MarkAllDoneMenuItem.Text = loc.Get("Action_MarkAllDone");
        RefreshMenuItem.Text = loc.Get("Action_Refresh");

        GroupRepoMenuItem.Text = loc.Get("Group_Repository");
        GroupDateMenuItem.Text = loc.Get("Group_Date");
        GroupAccountMenuItem.Text = loc.Get("Group_Account");
        GroupCategoryMenuItem.Text = loc.Get("Group_Category");
        GroupUrgencyMenuItem.Text = loc.Get("Group_Urgency");

        SortStabilizedMenuItem.Text = loc.Get("Sort_Stabilized");
        SortNewestMenuItem.Text = loc.Get("Sort_Newest");
        SortOldestMenuItem.Text = loc.Get("Sort_Oldest");
        SortUrgencyMenuItem.Text = loc.Get("Sort_Urgency");

        DetailOpenButtonText.Text = loc.Get("Action_OpenInBrowser");
        DetailMarkReadButtonText.Text = loc.Get("Action_MarkRead");
        DetailResolveButtonText.Text = loc.Get("Action_Resolve");

        string unsubLabel = loc.Get("Action_Unsubscribe");
        ToolTipService.SetToolTip(DetailUnsubscribeButton, unsubLabel);
        AutomationProperties.SetName(DetailUnsubscribeButton, unsubLabel);

        string copyLabel = loc.Get("Action_CopyLink");
        ToolTipService.SetToolTip(DetailCopyLinkButton, copyLabel);
        AutomationProperties.SetName(DetailCopyLinkButton, copyLabel);
        DetailCopyLinkIcon.Glyph = FluentIconHelper.GlyphCopy;

        DetailExcerptHeading.Text = loc.Get("Detail_Summary");
        DetailChecksHeading.Text = loc.Get("Detail_Checks");
        DetailReviewersHeading.Text = loc.Get("Detail_Reviewers");
        DetailMetadataHeading.Text = loc.Get("Detail_Metadata");
        DetailLabelsHeading.Text = loc.Get("Detail_Labels");
        DetailReactionsHeading.Text = loc.Get("Detail_Reactions");
        DetailBotBadgeText.Text = loc.Get("Badge_Bot");
        NarrowBackButtonText.Text = loc.Get("Detail_BackToList");

        DetailCtxLabelColumn.Width = new GridLength(loc.IsCompactScript ? 116.0 : 168.0);
        DetailCtxRepoLabel.Text = loc.Get("Detail_Ctx_Repository");
        DetailCtxAccountLabel.Text = loc.Get("Detail_Ctx_Account");
        DetailCtxReasonLabel.Text = loc.Get("Detail_Ctx_Reason");
        DetailCtxReadStateLabel.Text = loc.Get("Detail_Ctx_ReadState");
        DetailCtxUpdatedLabel.Text = loc.Get("Detail_Ctx_Updated");
        DetailCtxUrlLabel.Text = loc.Get("Detail_Ctx_Url");
    }

    private void UpdateHeaderTitle()
    {
        if (_controller is null) return;

        if (!string.IsNullOrWhiteSpace(_controller.ActiveRepository))
        {
            ViewHeaderTitle.Text = FluentIconHelper.SanitizeContainerDisplayName(_controller.ActiveRepository);
            return;
        }

        if (!string.IsNullOrWhiteSpace(_controller.ActiveAccountId))
        {
            CabiAccount? acct = _controller.Snapshot.Accounts.FirstOrDefault(a => a.Id == _controller.ActiveAccountId);
            ViewHeaderTitle.Text = acct is not null
                ? $"{_controller.GetProviderDisplayName(acct.Forge)} · {NotificationItemViewModel.FormatAccountHandle(acct)}"
                : _controller.Loc.Get("Nav_AccountsHeader");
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
        LocalizationService loc = _controller.Loc;

        string? signature = null;
        InfoBarSeverity severity = InfoBarSeverity.Informational;
        string title = string.Empty;
        string message = string.Empty;
        string actionContent = string.Empty;
        string pendingAction = string.Empty;

        if (!string.IsNullOrWhiteSpace(_controller.LastBannerError))
        {
            signature = $"action:{_controller.LastBannerError}";
            severity = InfoBarSeverity.Error;
            title = loc.Get("Banner_ActionError");
            message = _controller.LastBannerError;
            actionContent = loc.Get("Action_Retry");
            pendingAction = "retry";
        }
        else if (!snap.IsOnline || string.Equals(snap.Status, "offline", StringComparison.OrdinalIgnoreCase))
        {
            signature = "offline";
            severity = InfoBarSeverity.Informational;
            title = loc.Get("Status_Offline");
            message = loc.Get("Banner_OfflineMessage");
            actionContent = loc.Get("Action_Retry");
            pendingAction = "retry";
        }
        else if (snap.AccountNotifications.FirstOrDefault(b => b.SsoRequired) is CabiAccountNotifications ssoBucket)
        {
            signature = $"sso:{ssoBucket.AccountId}:{ssoBucket.Hostname}";
            severity = InfoBarSeverity.Warning;
            title = loc.Get("Banner_SsoTitle");
            message = loc.Format("Banner_SsoMessage", ssoBucket.AccountLogin, ssoBucket.Hostname);
            actionContent = loc.Get("Action_OpenSettings");
            pendingAction = "settings";
        }
        else if (snap.FailedAccountCount > 0 || snap.GlobalError is not null)
        {
            string msg = snap.GlobalError?.Message
                ?? snap.AccountNotifications.FirstOrDefault(b => b.Error is not null)?.Error?.Message
                ?? loc.GetPlural("Banner_SyncFailedFallback", snap.FailedAccountCount, snap.FailedAccountCount);
            signature = $"sync:{snap.FailedAccountCount}:{msg}";
            severity = InfoBarSeverity.Warning;
            title = loc.Get("Status_Error");
            message = msg;
            actionContent = loc.Get("Action_Retry");
            pendingAction = "retry";
        }
        else if (!snap.ConfigStatus.Valid || snap.ConfigStatus.NewerSchema)
        {
            string cfgMsg = snap.ConfigStatus.Error ?? loc.Get("Banner_ConfigNewerSchema");
            signature = $"config:{snap.ConfigStatus.Valid}:{snap.ConfigStatus.NewerSchema}:{cfgMsg}";
            severity = InfoBarSeverity.Warning;
            title = loc.Get("Banner_ConfigWarningTitle");
            message = cfgMsg;
            actionContent = loc.Get("Action_OpenSettings");
            pendingAction = "settings";
        }

        _updatingInfoBar = true;
        try
        {
            if (signature is null)
            {
                _activeBannerSignature = null;
                _dismissedBannerSignature = null;
                StatusInfoBar.IsOpen = false;
                StatusInfoBar.Visibility = Visibility.Collapsed;
                return;
            }

            if (string.Equals(signature, _dismissedBannerSignature, StringComparison.Ordinal))
            {
                StatusInfoBar.IsOpen = false;
                StatusInfoBar.Visibility = Visibility.Collapsed;
                return;
            }

            _dismissedBannerSignature = null;
            _activeBannerSignature = signature;
            StatusInfoBar.Severity = severity;
            StatusInfoBar.Title = title;
            StatusInfoBar.Message = message;
            InfoBarActionButton.Content = actionContent;
            _pendingInfoBarAction = pendingAction;
            StatusInfoBar.Visibility = Visibility.Visible;
            StatusInfoBar.IsOpen = true;
        }
        finally
        {
            _updatingInfoBar = false;
        }
    }

    private void InboxPage_SizeChanged(object sender, SizeChangedEventArgs e)
    {
        UpdateNarrowPaneVisibility();
    }

    private void UpdateNarrowPaneVisibility()
    {
        bool isNarrow = ActualWidth > 0 && ActualWidth < NarrowThresholdWidth;
        if (!isNarrow)
        {
            _narrowShowingDetail = false;
            MasterColumn.Width = new GridLength(364);
            GutterColumn.Width = new GridLength(8);
            DetailColumn.Width = new GridLength(1, GridUnitType.Star);
            MasterPane.Visibility = Visibility.Visible;
            DetailPane.Visibility = Visibility.Visible;
            NarrowBackButton.Visibility = Visibility.Collapsed;
            DetailDocumentPanel.Padding = new Thickness(24, 14, 24, 16);
            return;
        }

        DetailDocumentPanel.Padding = new Thickness(16, 14, 16, 20);

        if (_narrowShowingDetail && _selectedItem is not null)
        {
            MasterColumn.Width = new GridLength(0);
            GutterColumn.Width = new GridLength(0);
            DetailColumn.Width = new GridLength(1, GridUnitType.Star);
            MasterPane.Visibility = Visibility.Collapsed;
            DetailPane.Visibility = Visibility.Visible;
            NarrowBackButton.Visibility = Visibility.Visible;
        }
        else
        {
            MasterColumn.Width = new GridLength(1, GridUnitType.Star);
            GutterColumn.Width = new GridLength(0);
            DetailColumn.Width = new GridLength(0);
            MasterPane.Visibility = Visibility.Visible;
            DetailPane.Visibility = Visibility.Collapsed;
            NarrowBackButton.Visibility = Visibility.Collapsed;
        }
    }
}
