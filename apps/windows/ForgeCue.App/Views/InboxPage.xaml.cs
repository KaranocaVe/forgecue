using System.Collections.ObjectModel;
using System.Globalization;
using ForgeCue.App.Services;
using ForgeCue.App.ViewModels;
using ForgeCue.Core;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Navigation;

namespace ForgeCue.App.Views;

public sealed partial class InboxPage : Page
{
    private const double NarrowThresholdWidth = 720.0;

    private readonly ObservableCollection<NotificationGroupViewModel> _groups = [];
    private AppStateController? _controller;
    private NotificationItemViewModel? _selectedItem;
    private ItemsStackPanel? _inboxItemsPanel;
    private bool _narrowShowingDetail;
    private bool _suppressSelectionChanged;
    private bool _updatingInfoBar;
    private double _lastAppliedLabelColumnWidth = 168.0;
    private string? _lastLocalizedLanguage;
    private string? _lastViewScopeKey;
    private string? _emptyStateAction;
    private bool? _lastDetailEmptyNoAccounts;
    private string? _activeBannerSignature;
    private string? _dismissedBannerSignature;
    private string? _pendingInfoBarAction;

    public event Action? AddAccountRequested;
    public event Action? OpenSettingsRequested;

    public InboxPage()
    {
        InitializeComponent();
        GroupedNotificationsSource.Source = _groups;
        Loaded += (_, _) =>
        {
            UpdateNarrowPaneVisibility();
            UpdateStickyGroupHeaders();
        };
        SizeChanged += InboxPage_SizeChanged;
        ActualThemeChanged += InboxPage_ActualThemeChanged;
    }

    private void InboxPage_ActualThemeChanged(FrameworkElement sender, object args)
    {
        if (_controller is not null)
        {
            RefreshView();
        }
    }

    private void InboxItemsPanel_Loaded(object sender, RoutedEventArgs e)
    {
        _inboxItemsPanel = sender as ItemsStackPanel;
        UpdateStickyGroupHeaders();
    }

    private void UpdateStickyGroupHeaders()
    {
        ItemsStackPanel? panel = _inboxItemsPanel ?? NotificationListView.ItemsPanelRoot as ItemsStackPanel;
        if (panel is not null)
        {
            panel.AreStickyGroupHeadersEnabled = _controller?.Config.Ui.StickyRepositoryHeaders ?? true;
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
            _controller.RelativeTimeTicked -= OnRelativeTimeTicked;
            _controller.InFlightStateChanged -= OnInFlightStateChanged;
        }

        _controller = controller;
        _controller.StateChanged += OnStateChanged;
        _controller.RelativeTimeTicked += OnRelativeTimeTicked;
        _controller.InFlightStateChanged += OnInFlightStateChanged;
        RefreshView();
    }

    public void UnbindController()
    {
        if (_controller is not null)
        {
            _controller.StateChanged -= OnStateChanged;
            _controller.RelativeTimeTicked -= OnRelativeTimeTicked;
            _controller.InFlightStateChanged -= OnInFlightStateChanged;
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
            _controller.RelativeTimeTicked -= OnRelativeTimeTicked;
            _controller.InFlightStateChanged -= OnInFlightStateChanged;
        }
    }

    private void OnStateChanged()
    {
        RefreshView();
    }

    private void OnRelativeTimeTicked(long nowEpochMs)
    {
        if (_controller is null) return;
        LocalizationService loc = _controller.Loc;

        foreach (NotificationGroupViewModel group in _groups)
        {
            foreach (NotificationItemViewModel item in group)
            {
                item.RefreshRelativeTime(nowEpochMs, loc);
            }
        }

        if (_selectedItem is not null)
        {
            DetailTimeText.Text = _selectedItem.RelativeTimeWithAgo;
            DetailCtxUpdatedText.Text = _selectedItem.FullUpdatedTimeDisplay;
        }
    }

    private void OnInFlightStateChanged(string compositeKey, bool isInFlight)
    {
        foreach (NotificationGroupViewModel group in _groups)
        {
            foreach (NotificationItemViewModel item in group)
            {
                if (string.Equals(item.CompositeKey, compositeKey, StringComparison.Ordinal))
                {
                    item.SetInFlight(isInFlight);
                }
            }
        }

        if (_selectedItem is not null &&
            string.Equals(_selectedItem.CompositeKey, compositeKey, StringComparison.Ordinal))
        {
            DetailMarkReadButton.IsEnabled = _selectedItem.CanMarkRead;
            DetailDoneButton.IsEnabled = _selectedItem.CanMarkDone;
            DetailResolveButton.IsEnabled = _selectedItem.CanResolve;
            DetailUnsubscribeButton.IsEnabled = _selectedItem.CanUnsubscribe;
        }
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
        NotificationItemViewModel? first = _groups.SelectMany(static g => g).FirstOrDefault();
        if (first is not null)
        {
            SetSelectedItemProgrammatically(first);
            RenderDetail(first);
        }
    }

    public void SelectNotificationByForge(string forge)
    {
        NotificationItemViewModel? match = _groups
            .SelectMany(static g => g)
            .FirstOrDefault(i => string.Equals(i.Model.Forge, forge, StringComparison.OrdinalIgnoreCase));
        if (match is not null)
        {
            SetSelectedItemProgrammatically(match);
            RenderDetail(match);
        }
    }

    public void SelectNotificationByIdentifier(string identifier)
    {
        NotificationItemViewModel? match = _groups
            .SelectMany(static g => g)
            .FirstOrDefault(i => string.Equals(i.Identifier, identifier, StringComparison.OrdinalIgnoreCase));
        if (match is not null)
        {
            SetSelectedItemProgrammatically(match);
            RenderDetail(match);
        }
    }

    public void RefreshView()
    {
        if (_controller is not AppStateController controller) return;

        ApplyLocalizedChrome();
        SyncMenuFlyoutCheckmarks();
        UpdateHeaderTitle();
        UpdateStatusInfoBar();
        UpdateStickyGroupHeaders();

        bool canMarkAllDone = controller.HasAnyNonDestructiveDoneAccount;
        MarkAllDoneMenuItem.IsEnabled = canMarkAllDone;
        MarkAllDoneMenuItem.Visibility = canMarkAllDone ? Visibility.Visible : Visibility.Collapsed;

        string scopeKey = $"{controller.ActiveCategory}|{controller.ActiveAccountId}|{controller.ActiveRepository}|{controller.SearchQuery}|{controller.GroupBy}|{controller.SortOrder}|{controller.ShowRead}";
        bool sameScope = string.Equals(scopeKey, _lastViewScopeKey, StringComparison.Ordinal);
        _lastViewScopeKey = scopeKey;

        bool isDark = controller.IsDarkTheme;
        bool isDarkDimmed = controller.IsDarkDimmed;
        bool wrapTitle = controller.Config.Ui.WrapNotificationTitle;
        bool stickyHeaders = controller.Config.Ui.StickyRepositoryHeaders;
        string activeGroupBy = controller.GroupBy;
        LocalizationService loc = controller.Loc;
        IReadOnlyDictionary<string, CabiAccount> accounts = controller.AccountsById();
        IReadOnlyDictionary<string, CabiProviderDescriptor> providers = controller.ProvidersById;
        long nowMs = DateTimeOffset.UtcNow.ToUnixTimeMilliseconds();

        List<CabiNotificationGroup> rawGroups = controller.QueryCurrentRawGroups();
        string? priorKey = _selectedItem?.CompositeKey;

        // Reconcile persistent ObservableCollection<NotificationGroupViewModel> incrementally
        // via InboxDiffEngine so WinUI 3 ListView preserves virtualization and scroll offsets natively.
        _suppressSelectionChanged = true;
        try
        {
            InboxDiffEngine.ReconcileGroups(
                _groups,
                rawGroups,
                static existing => existing.Key,
                static desired => desired.Key,
                static existing => existing,
                static desired => desired.Notifications,
                desiredGroup => new NotificationGroupViewModel(
                    desiredGroup,
                    accounts,
                    providers,
                    loc,
                    isDark,
                    wrapTitle,
                    isDarkDimmed,
                    stickyHeaders,
                    controller.IsNotificationInFlight,
                    nowMs),
                (existingGroup, desiredGroup) => existingGroup.UpdateHeader(
                    desiredGroup,
                    accounts,
                    providers,
                    loc,
                    isDark,
                    isDarkDimmed,
                    stickyHeaders),
                static existingItem => existingItem.CompositeKey,
                static desiredItem => desiredItem.CompositeKey,
                desiredItem => new NotificationItemViewModel(
                    desiredItem,
                    accounts.TryGetValue(desiredItem.AccountId, out CabiAccount? acct) ? acct : null,
                    loc,
                    isDark,
                    activeGroupBy: activeGroupBy,
                    wrapNotificationTitle: wrapTitle,
                    providerDisplayName: providers.TryGetValue(desiredItem.Forge, out CabiProviderDescriptor? desc)
                        ? desc.DisplayName
                        : desiredItem.Forge,
                    isInFlight: controller.IsNotificationInFlight(desiredItem.CompositeKey),
                    nowEpochMs: nowMs),
                (existingItem, desiredItem) =>
                {
                    NotificationItemState nextState = NotificationItemState.Create(
                        desiredItem,
                        accounts.TryGetValue(desiredItem.AccountId, out CabiAccount? acct) ? acct : null,
                        loc,
                        nowEpochMs: nowMs,
                        activeGroupBy: activeGroupBy,
                        wrapNotificationTitle: wrapTitle,
                        providerDisplayName: providers.TryGetValue(desiredItem.Forge, out CabiProviderDescriptor? desc)
                            ? desc.DisplayName
                            : desiredItem.Forge,
                        isInFlight: controller.IsNotificationInFlight(desiredItem.CompositeKey),
                        sanitizeContainer: FluentIconHelper.SanitizeContainerDisplayName,
                        sanitizeHost: FluentIconHelper.SanitizeHostnameForDisplay);
                    return existingItem.Update(nextState, loc, isDark);
                });
        }
        finally
        {
            _suppressSelectionChanged = false;
        }

        int totalVisible = _groups.Sum(static g => g.Count);
        ViewHeaderCountText.Text = totalVisible.ToString(CultureInfo.InvariantCulture);

        if (totalVisible == 0)
        {
            NotificationListView.Visibility = Visibility.Collapsed;
            EmptyStatePanel.Visibility = Visibility.Visible;
            ApplyEmptyStatePresentation(controller);

            SetSelectedItemProgrammatically(null);
            _selectedItem = null;
            RenderDetail(null);
            _narrowShowingDetail = false;
            UpdateNarrowPaneVisibility();
            return;
        }

        NotificationListView.Visibility = Visibility.Visible;
        EmptyStatePanel.Visibility = Visibility.Collapsed;

        NotificationItemViewModel? matchedPrior = !string.IsNullOrEmpty(priorKey)
            ? _groups.SelectMany(static g => g).FirstOrDefault(i => i.CompositeKey == priorKey)
            : null;

        if (!string.IsNullOrEmpty(priorKey) && matchedPrior is null && _narrowShowingDetail)
        {
            // Selected item vanished during sync/triage in narrow mode: return cleanly to list.
            _narrowShowingDetail = false;
        }

        NotificationItemViewModel? nextSelection = matchedPrior ?? _groups.SelectMany(static g => g).FirstOrDefault();

        if (nextSelection is not null)
        {
            if (!ReferenceEquals(NotificationListView.SelectedItem, nextSelection))
            {
                SetSelectedItemProgrammatically(nextSelection);
            }
            RenderDetail(nextSelection);
            UpdateNarrowPaneVisibility();

            if (!sameScope)
            {
                NotificationListView.ScrollIntoView(nextSelection);
            }
        }
        else
        {
            SetSelectedItemProgrammatically(null);
            RenderDetail(null);
            _narrowShowingDetail = false;
            UpdateNarrowPaneVisibility();
        }
    }

    private void ApplyEmptyStatePresentation(AppStateController controller)
    {
        LocalizationService loc = controller.Loc;
        CabiStateSnapshot snap = controller.Snapshot;
        bool isOffline = !snap.IsOnline || string.Equals(snap.Status, "offline", StringComparison.OrdinalIgnoreCase);

        if (snap.Accounts.Count == 0)
        {
            EmptyStateIcon.Glyph = "\uE710";
            EmptyStateTitle.Text = loc.Get("Empty_NoAccountsTitle");
            EmptyStateSubtitle.Text = loc.Get("Empty_NoAccountsSubtitle");
            EmptyStateCtaButton.Content = loc.Get("Nav_AddAccount");
            ApplyEmptyStateButtonStyle(isAccent: true);
            EmptyStateCtaButton.Visibility = Visibility.Visible;
            _emptyStateAction = "add_account";
        }
        else if (isOffline && !controller.HasActiveSearchOrViewFilter)
        {
            EmptyStateIcon.Glyph = FluentIconHelper.GlyphWarning;
            EmptyStateTitle.Text = loc.Get("Empty_OfflineTitle");
            EmptyStateSubtitle.Text = loc.Get("Empty_OfflineSubtitle");
            EmptyStateCtaButton.Content = loc.Get("Action_Retry");
            ApplyEmptyStateButtonStyle(isAccent: false);
            EmptyStateCtaButton.Visibility = Visibility.Visible;
            _emptyStateAction = "retry";
        }
        else if (controller.HasActiveSearchOrViewFilter)
        {
            EmptyStateIcon.Glyph = "\uE721";
            EmptyStateTitle.Text = loc.Get("Empty_NoMatchesTitle");
            EmptyStateSubtitle.Text = loc.Get("Empty_NoMatchesSubtitle");
            EmptyStateCtaButton.Content = loc.Get("Action_ClearFilters");
            ApplyEmptyStateButtonStyle(isAccent: false);
            EmptyStateCtaButton.Visibility = Visibility.Visible;
            _emptyStateAction = "clear_filters";
        }
        else
        {
            EmptyStateIcon.Glyph = FluentIconHelper.GlyphStatusCheck;
            EmptyStateTitle.Text = loc.Get("Empty_AllCaughtUpTitle");
            EmptyStateSubtitle.Text = loc.Get("Empty_InboxZeroSubtitle");
            EmptyStateCtaButton.Visibility = Visibility.Collapsed;
            _emptyStateAction = null;
        }
    }

    private void ApplyEmptyStateButtonStyle(bool isAccent)
    {
        string key = isAccent ? "AccentButtonStyle" : "DefaultButtonStyle";
        if (Application.Current?.Resources.TryGetValue(key, out object? res) == true && res is Style style)
        {
            EmptyStateCtaButton.Style = style;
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

        DetailCtxLabelColumn.Width = new GridLength(ComputeDetailLabelColumnWidth());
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
            CabiErrorInfo? structuredErr = snap.GlobalError
                ?? snap.AccountNotifications.FirstOrDefault(b => b.Error is not null)?.Error;
            string msg = structuredErr is not null
                ? _controller.LocalizeError(structuredErr)
                : loc.GetPlural("Banner_SyncFailedFallback", snap.FailedAccountCount, snap.FailedAccountCount);
            signature = $"sync:{snap.FailedAccountCount}:{structuredErr?.Kind}:{msg}";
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

    private double ComputeDetailLabelColumnWidth()
    {
        bool isCompactScript = _controller?.Loc.IsCompactScript ?? false;
        if (isCompactScript)
        {
            return 116.0;
        }

        double availableDetailWidth = ActualWidth > 0 && ActualWidth < NarrowThresholdWidth
            ? ActualWidth
            : (ActualWidth > 0 ? Math.Max(0, ActualWidth - Math.Clamp(ActualWidth * 0.38, 280.0, 364.0) - 28.0) : 640.0);

        return availableDetailWidth < 460.0 ? 120.0 : 168.0;
    }

    private void UpdateNarrowPaneVisibility()
    {
        bool isNarrow = ActualWidth > 0 && ActualWidth < NarrowThresholdWidth;
        double labelColWidth = ComputeDetailLabelColumnWidth();
        bool labelWidthChanged = Math.Abs(labelColWidth - _lastAppliedLabelColumnWidth) > 0.5;
        _lastAppliedLabelColumnWidth = labelColWidth;
        DetailCtxLabelColumn.Width = new GridLength(labelColWidth);

        if (!isNarrow)
        {
            _narrowShowingDetail = false;
            double masterWidth = ActualWidth > 0 ? Math.Clamp(ActualWidth * 0.38, 280.0, 364.0) : 364.0;
            MasterColumn.Width = new GridLength(masterWidth);
            GutterColumn.Width = new GridLength(8);
            DetailColumn.Width = new GridLength(1, GridUnitType.Star);
            MasterPane.Visibility = Visibility.Visible;
            DetailPane.Visibility = Visibility.Visible;
            NarrowBackButton.Visibility = Visibility.Collapsed;
            DetailDocumentPanel.Padding = new Thickness(24, 14, 24, 16);
        }
        else
        {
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

        if (labelWidthChanged && _selectedItem is not null)
        {
            RenderDetail(_selectedItem);
        }
    }
}
