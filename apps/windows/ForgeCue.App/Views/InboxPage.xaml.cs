using System.Globalization;
using ForgeCue.App.Services;
using ForgeCue.App.ViewModels;
using ForgeCue.Core;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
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

    public void OpenFilterFlyout()
    {
        FilterGroupButton.Flyout?.ShowAt(FilterGroupButton);
    }

    public void CloseFilterFlyout()
    {
        FilterGroupButton.Flyout?.Hide();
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
        DetailEmptyText.Text = _controller.Snapshot.Accounts.Count == 0
            ? loc.Get("Empty_NoAccountsDetail")
            : loc.Get("Empty_SelectNotification");

        DetailCtxLabelColumn.Width = new GridLength(loc.IsCompactScript ? 116.0 : 168.0);
        DetailCtxRepoLabel.Text = loc.Get("Detail_Ctx_Repository");
        DetailCtxAccountLabel.Text = loc.Get("Detail_Ctx_Account");
        DetailCtxReasonLabel.Text = loc.Get("Detail_Ctx_Reason");
        DetailCtxReadStateLabel.Text = loc.Get("Detail_Ctx_ReadState");
        DetailCtxUpdatedLabel.Text = loc.Get("Detail_Ctx_Updated");
        DetailCtxUrlLabel.Text = loc.Get("Detail_Ctx_Url");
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
                ? $"{NotificationItemViewModel.FormatProviderName(acct.Forge, _controller.Loc)} · {NotificationItemViewModel.FormatAccountHandle(acct)}"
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
                ?? loc.Format("Banner_SyncFailedFallback", snap.FailedAccountCount);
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

    private void RenderDetail(NotificationItemViewModel? item)
    {
        _selectedItem = item;
        if (item is null || _controller is null)
        {
            DetailEmptyPanel.Visibility = Visibility.Visible;
            DetailScrollViewer.Visibility = Visibility.Collapsed;
            if (_narrowShowingDetail)
            {
                _narrowShowingDetail = false;
                UpdateNarrowPaneVisibility();
            }
            return;
        }

        LocalizationService loc = _controller.Loc;
        bool isDark = _controller.IsDarkTheme;

        DetailEmptyPanel.Visibility = Visibility.Collapsed;
        DetailScrollViewer.Visibility = Visibility.Visible;

        // 1. Naked 16x16 Semantic Subject Icon (Zero Squircle!)
        if (!string.IsNullOrEmpty(item.SubjectPathData))
        {
            DetailSubjectPathIcon.Data = FluentIconHelper.CreateGeometry(item.SubjectPathData);
            DetailSubjectPathIcon.Foreground = item.SubjectIconForeground;
            DetailSubjectPathIcon.Visibility = Visibility.Visible;
            DetailSubjectFontIcon.Visibility = Visibility.Collapsed;
        }
        else
        {
            DetailSubjectFontIcon.Glyph = item.SubjectGlyph;
            DetailSubjectFontIcon.Foreground = item.SubjectIconForeground;
            DetailSubjectFontIcon.Visibility = Visibility.Visible;
            DetailSubjectPathIcon.Visibility = Visibility.Collapsed;
        }

        // THE ONE semantic filled pill (Open / Merged / Failed / etc.)
        DetailStatePill.Visibility = item.HasStateBadge ? Visibility.Visible : Visibility.Collapsed;
        DetailStatePill.Background = item.StateBackgroundBrush;
        DetailStateText.Text = item.StateBadge;
        DetailStateText.Foreground = item.StateForegroundBrush;

        // Quiet typographic inline metadata: #1186 · GitHub · High · Stacked PR 2/4
        DetailIdentifierText.Visibility = item.HasIdentifier ? Visibility.Visible : Visibility.Collapsed;
        DetailIdentifierText.Text = item.Identifier;
        DetailProviderSep.Visibility = item.HasIdentifier ? Visibility.Visible : Visibility.Collapsed;
        DetailProviderText.Text = item.ProviderBadge;

        DetailUrgencyPanel.Visibility = item.IsUrgentOrHigh ? Visibility.Visible : Visibility.Collapsed;
        DetailUrgencyText.Text = item.UrgencyBadge;
        DetailUrgencyText.Foreground = item.UrgencyForegroundBrush;

        DetailStackPanel.Visibility = item.HasStackInfo ? Visibility.Visible : Visibility.Collapsed;
        DetailStackText.Text = item.StackSummary;

        // 2 & 3. Title & Outlook Author Identity Strip
        DetailTitleText.Text = item.Title;
        DetailAuthorPicture.DisplayName = item.PersonPictureDisplayName;
        DetailAuthorNameText.Text = item.ActorNameDisplay;
        DetailAuthorHandleText.Text = item.ActorHandleDisplay;
        DetailAuthorHandleText.Visibility = item.HasActorHandle ? Visibility.Visible : Visibility.Collapsed;
        DetailBotBadge.Visibility = item.ActorIsBot ? Visibility.Visible : Visibility.Collapsed;

        DetailRepoText.Text = item.CleanRepoFullName;
        DetailTimeText.Text = item.RelativeTimeWithAgo;
        if (!string.IsNullOrEmpty(item.CommentCountText))
        {
            DetailCommentsPanel.Visibility = Visibility.Visible;
            DetailCommentsText.Text = item.CommentCountText;
        }
        else
        {
            DetailCommentsPanel.Visibility = Visibility.Collapsed;
        }

        // 4. Capability-driven Action Strip
        DetailMarkReadButton.IsEnabled = item.Unread;
        ToolTipService.SetToolTip(
            DetailMarkReadButton,
            item.IsLocalWatermark ? loc.Get("LocalWatermark_Tooltip") : null);

        DetailDoneButton.Visibility = item.DoneVisibility;
        DetailDoneButtonText.Text = item.DoneActionLabel;
        if (!string.IsNullOrEmpty(item.DoneActionPathData))
        {
            DetailDonePathIcon.Data = FluentIconHelper.CreateGeometry(item.DoneActionPathData);
            DetailDonePathBox.Visibility = Visibility.Visible;
            DetailDoneFontIcon.Visibility = Visibility.Collapsed;
        }
        else
        {
            DetailDoneFontIcon.Glyph = item.DoneActionGlyph;
            DetailDoneFontIcon.Visibility = Visibility.Visible;
            DetailDonePathBox.Visibility = Visibility.Collapsed;
        }

        DetailDoneButton.Style = (Style)Application.Current.Resources[
            item.IsDestructiveDone ? "DestructiveSubtleActionButtonStyle" : "SubtleActionButtonStyle"];

        DetailResolveButton.Visibility = item.ResolveVisibility;
        DetailUnsubscribeButton.Visibility = item.UnsubscribeVisibility;

        // 5. Summary / Excerpt Prose Band
        DetailExcerptSection.Visibility = item.HasExcerpt ? Visibility.Visible : Visibility.Collapsed;
        DetailExcerptText.Text = item.Excerpt;

        // 6. Compact 50px CI Checks Telemetry Strip (Zero Nested Boxes, Zero Red Pill!)
        DetailChecksSection.Visibility = item.HasChecks ? Visibility.Visible : Visibility.Collapsed;
        if (item.HasChecks)
        {
            DetailChecksStatusIcon.Glyph = item.ChecksMicroGlyph;
            DetailChecksStatusIcon.Foreground = item.ChecksForegroundBrush;

            uint passed = item.ChecksPassed;
            uint failed = item.ChecksFailed;
            uint pending = item.ChecksPending;

            DetailChecksPassedInlinePanel.Visibility = item.ChecksTotal > 0 ? Visibility.Visible : Visibility.Collapsed;
            DetailChecksPassedInline.Text = item.ChecksPassedInlineText;

            DetailChecksFailedInlinePanel.Visibility = failed > 0 ? Visibility.Visible : Visibility.Collapsed;
            DetailChecksFailedInline.Text = item.ChecksFailedInlineText;

            DetailChecksPendingInlinePanel.Visibility = pending > 0 ? Visibility.Visible : Visibility.Collapsed;
            DetailChecksPendingInline.Text = item.ChecksPendingInlineText;

            DetailChecksTotalInline.Text = item.ChecksTotal > 0
                ? item.ChecksTotalInlineText
                : item.ChecksSummary;

            if (passed == 0 && failed == 0 && pending == 0)
            {
                string st = (item.Model.ChecksStatus ?? string.Empty).ToLowerInvariant();
                if (st == "success") passed = 1;
                else if (st == "failure") failed = 1;
                else pending = 1;
            }

            DetailChecksPassedCol.Width = passed > 0 ? new GridLength(passed, GridUnitType.Star) : new GridLength(0);
            DetailChecksFailedCol.Width = failed > 0 ? new GridLength(failed, GridUnitType.Star) : new GridLength(0);
            DetailChecksPendingCol.Width = pending > 0 ? new GridLength(pending, GridUnitType.Star) : new GridLength(0);

            DetailChecksPassedSegment.Visibility = passed > 0 ? Visibility.Visible : Visibility.Collapsed;
            DetailChecksFailedSegment.Visibility = failed > 0 ? Visibility.Visible : Visibility.Collapsed;
            DetailChecksPendingSegment.Visibility = pending > 0 ? Visibility.Visible : Visibility.Collapsed;

            int visibleSegments = (passed > 0 ? 1 : 0) + (failed > 0 ? 1 : 0) + (pending > 0 ? 1 : 0);
            DetailChecksSegmentedGrid.ColumnSpacing = visibleSegments > 1 ? 2 : 0;
        }

        // 7. Calm Reviewers Section (Icon + Semantic Text — ZERO Rainbow Pills!)
        DetailReviewersSection.Visibility = item.HasReviewers ? Visibility.Visible : Visibility.Collapsed;
        if (item.HasReviewers)
        {
            bool hasDecision = !string.IsNullOrEmpty(item.ReviewDecisionLabel);
            DetailReviewDecisionPanel.Visibility = hasDecision ? Visibility.Visible : Visibility.Collapsed;
            DetailReviewDecisionIcon.Glyph = item.ReviewDecisionGlyph;
            DetailReviewDecisionIcon.Foreground = item.ReviewDecisionForegroundBrush;
            DetailReviewDecisionText.Text = item.ReviewDecisionLabel;
            DetailReviewDecisionText.Foreground = item.ReviewDecisionForegroundBrush;
            DetailReviewersList.ItemsSource = item.Reviewers;
        }

        // 8. Always-On Details & Thread Context Specification Table
        bool isCompactScript = loc.IsCompactScript;
        DetailCtxLabelColumn.Width = new GridLength(isCompactScript ? 116.0 : 168.0);
        var fields = new List<IssueFieldViewModel>(item.IssueFields);
        if (!string.IsNullOrWhiteSpace(item.Model.IssueStatusName))
        {
            fields.Insert(0, new IssueFieldViewModel(new CabiIssueField
            {
                Name = loc.Get("Detail_Field_Status"),
                Value = item.Model.IssueStatusName,
            }, isDark, isCompactScript));
        }
        if (!string.IsNullOrWhiteSpace(item.Model.MilestoneTitle))
        {
            fields.Add(new IssueFieldViewModel(new CabiIssueField
            {
                Name = loc.Get("Detail_Field_Milestone"),
                Value = item.Model.MilestoneTitle,
            }, isDark, isCompactScript));
        }
        if (!string.IsNullOrWhiteSpace(item.Model.IssueTypeName))
        {
            fields.Add(new IssueFieldViewModel(new CabiIssueField
            {
                Name = loc.Get("Detail_Field_Type"),
                Value = item.Model.IssueTypeName,
            }, isDark, isCompactScript));
        }
        if (item.Model.LinkedIssuesCount > 0)
        {
            fields.Add(new IssueFieldViewModel(new CabiIssueField
            {
                Name = loc.Get("Detail_Field_LinkedIssues"),
                Value = loc.Format("Detail_LinkedIssuesFormat", item.Model.LinkedIssuesCount),
            }, isDark, isCompactScript));
        }

        bool showIssueFields = fields.Count > 0 || item.HasSubIssues;
        DetailIssueFieldsSection.Visibility = showIssueFields ? Visibility.Visible : Visibility.Collapsed;
        DetailIssueFieldsList.ItemsSource = fields;
        DetailSubIssuesPanel.Visibility = item.HasSubIssues ? Visibility.Visible : Visibility.Collapsed;
        DetailSubIssuesText.Text = item.SubIssueSummary;
        DetailSubIssuesProgress.Value = item.SubIssueProgressValue;

        DetailCtxRepoText.Text = item.CleanRepoFullName;
        DetailCtxAccountText.Text = item.SourceAccountDisplay;
        DetailCtxReasonText.Text = item.ReasonBadge;
        DetailCtxReadStateText.Text = item.ReadStateSyncDescription;
        DetailCtxUpdatedText.Text = item.FullUpdatedTimeDisplay;
        DetailCtxUrlText.Text = item.Model.HtmlUrl;
        ToolTipService.SetToolTip(DetailCtxUrlLink, item.Model.HtmlUrl);

        // 9. Labels & Reactions Section
        DetailLabelsReactionsSection.Visibility = item.HasLabelsOrReactions ? Visibility.Visible : Visibility.Collapsed;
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

    /* ---- Event Handlers ---- */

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

    private async void NotificationListView_DoubleTapped(object sender, DoubleTappedRoutedEventArgs e)
    {
        try
        {
            if (_controller is null) return;
            NotificationItemViewModel? tappedItem = FindTappedNotificationItem(e.OriginalSource as DependencyObject, NotificationListView);
            if (tappedItem is not null)
            {
                await _controller.OpenNotificationAsync(tappedItem);
            }
        }
        catch (Exception ex)
        {
            _controller?.ReportError(ex.Message);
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

    private async void RefreshButton_Click(object sender, RoutedEventArgs e)
    {
        try
        {
            if (_controller is not null)
            {
                await _controller.RefreshAsync(force: true);
            }
        }
        catch (Exception ex)
        {
            _controller?.ReportError(ex.Message);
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

    private void ShowReadMenuItem_Click(object sender, RoutedEventArgs e)
    {
        if (_controller is not null)
        {
            _controller.SetShowRead(ShowReadMenuItem.IsChecked);
        }
    }

    private async void MarkAllRead_Click(object sender, RoutedEventArgs e)
    {
        try
        {
            if (_controller is not null)
            {
                await _controller.MarkAllAsync(asDone: false);
            }
        }
        catch (Exception ex)
        {
            _controller?.ReportError(ex.Message);
        }
    }

    private async void MarkAllDone_Click(object sender, RoutedEventArgs e)
    {
        try
        {
            if (_controller is not null && _controller.HasAnyNonDestructiveDoneAccount)
            {
                await _controller.MarkAllAsync(asDone: true);
            }
        }
        catch (Exception ex)
        {
            _controller?.ReportError(ex.Message);
        }
    }

    private async void GroupMarkRead_Click(object sender, RoutedEventArgs e)
    {
        try
        {
            if (_controller is not null && sender is FrameworkElement { Tag: NotificationGroupViewModel group })
            {
                await _controller.MarkGroupAsync(group, asDone: false);
            }
        }
        catch (Exception ex)
        {
            _controller?.ReportError(ex.Message);
        }
    }

    private async void GroupMarkDone_Click(object sender, RoutedEventArgs e)
    {
        try
        {
            if (_controller is not null && sender is FrameworkElement { Tag: NotificationGroupViewModel group })
            {
                await _controller.MarkGroupAsync(group, asDone: true);
            }
        }
        catch (Exception ex)
        {
            _controller?.ReportError(ex.Message);
        }
    }

    private async void RowQuickMarkRead_Click(object sender, RoutedEventArgs e)
    {
        try
        {
            if (_controller is not null && sender is FrameworkElement { Tag: NotificationItemViewModel item })
            {
                await _controller.MarkAsReadAsync(item);
            }
        }
        catch (Exception ex)
        {
            _controller?.ReportError(ex.Message);
        }
    }

    private async void RowQuickMarkDone_Click(object sender, RoutedEventArgs e)
    {
        try
        {
            if (_controller is not null && sender is FrameworkElement { Tag: NotificationItemViewModel item })
            {
                await _controller.MarkAsDoneAsync(item, XamlRoot, ActualTheme);
            }
        }
        catch (Exception ex)
        {
            _controller?.ReportError(ex.Message);
        }
    }

    private async void RowQuickOpen_Click(object sender, RoutedEventArgs e)
    {
        try
        {
            if (_controller is not null && sender is FrameworkElement { Tag: NotificationItemViewModel item })
            {
                await _controller.OpenNotificationAsync(item);
            }
        }
        catch (Exception ex)
        {
            _controller?.ReportError(ex.Message);
        }
    }

    private async void SwipeMarkRead_Invoked(SwipeItem sender, SwipeItemInvokedEventArgs args)
    {
        try
        {
            if (_controller is not null && args.SwipeControl.DataContext is NotificationItemViewModel item && item.Unread)
            {
                await _controller.MarkAsReadAsync(item);
            }
        }
        catch (Exception ex)
        {
            _controller?.ReportError(ex.Message);
        }
    }

    private async void SwipeMarkDone_Invoked(SwipeItem sender, SwipeItemInvokedEventArgs args)
    {
        try
        {
            if (_controller is not null && args.SwipeControl.DataContext is NotificationItemViewModel item && item.SupportsDone)
            {
                await _controller.MarkAsDoneAsync(item, XamlRoot, ActualTheme);
            }
        }
        catch (Exception ex)
        {
            _controller?.ReportError(ex.Message);
        }
    }

    private async void ContextOpen_Click(object sender, RoutedEventArgs e)
    {
        try
        {
            if (_controller is not null && sender is FrameworkElement { DataContext: NotificationItemViewModel item })
            {
                await _controller.OpenNotificationAsync(item);
            }
        }
        catch (Exception ex)
        {
            _controller?.ReportError(ex.Message);
        }
    }

    private async void ContextCopyLink_Click(object sender, RoutedEventArgs e)
    {
        try
        {
            if (_controller is not null && sender is FrameworkElement { DataContext: NotificationItemViewModel item })
            {
                await _controller.CopyNotificationLinkAsync(item);
            }
        }
        catch (Exception ex)
        {
            _controller?.ReportError(ex.Message);
        }
    }

    private async void ContextMarkRead_Click(object sender, RoutedEventArgs e)
    {
        try
        {
            if (_controller is not null && sender is FrameworkElement { DataContext: NotificationItemViewModel item } && item.Unread)
            {
                await _controller.MarkAsReadAsync(item);
            }
        }
        catch (Exception ex)
        {
            _controller?.ReportError(ex.Message);
        }
    }

    private async void ContextMarkDone_Click(object sender, RoutedEventArgs e)
    {
        try
        {
            if (_controller is not null && sender is FrameworkElement { DataContext: NotificationItemViewModel item })
            {
                await _controller.MarkAsDoneAsync(item, XamlRoot, ActualTheme);
            }
        }
        catch (Exception ex)
        {
            _controller?.ReportError(ex.Message);
        }
    }

    private async void ContextResolve_Click(object sender, RoutedEventArgs e)
    {
        try
        {
            if (_controller is not null && sender is FrameworkElement { DataContext: NotificationItemViewModel item })
            {
                await _controller.ResolveNotificationAsync(item);
            }
        }
        catch (Exception ex)
        {
            _controller?.ReportError(ex.Message);
        }
    }

    private async void ContextUnsubscribe_Click(object sender, RoutedEventArgs e)
    {
        try
        {
            if (_controller is not null && sender is FrameworkElement { DataContext: NotificationItemViewModel item })
            {
                await _controller.UnsubscribeAsync(item);
            }
        }
        catch (Exception ex)
        {
            _controller?.ReportError(ex.Message);
        }
    }

    private async void DetailOpen_Click(object sender, RoutedEventArgs e)
    {
        try
        {
            if (_controller is not null && _selectedItem is not null)
            {
                await _controller.OpenNotificationAsync(_selectedItem);
            }
        }
        catch (Exception ex)
        {
            _controller?.ReportError(ex.Message);
        }
    }

    private async void DetailMarkRead_Click(object sender, RoutedEventArgs e)
    {
        try
        {
            if (_controller is not null && _selectedItem is not null)
            {
                await _controller.MarkAsReadAsync(_selectedItem);
            }
        }
        catch (Exception ex)
        {
            _controller?.ReportError(ex.Message);
        }
    }

    private async void DetailMarkDone_Click(object sender, RoutedEventArgs e)
    {
        try
        {
            if (_controller is not null && _selectedItem is not null)
            {
                await _controller.MarkAsDoneAsync(_selectedItem, XamlRoot, ActualTheme);
            }
        }
        catch (Exception ex)
        {
            _controller?.ReportError(ex.Message);
        }
    }

    private async void DetailResolve_Click(object sender, RoutedEventArgs e)
    {
        try
        {
            if (_controller is not null && _selectedItem is not null)
            {
                await _controller.ResolveNotificationAsync(_selectedItem);
            }
        }
        catch (Exception ex)
        {
            _controller?.ReportError(ex.Message);
        }
    }

    private async void DetailUnsubscribe_Click(object sender, RoutedEventArgs e)
    {
        try
        {
            if (_controller is not null && _selectedItem is not null)
            {
                await _controller.UnsubscribeAsync(_selectedItem);
            }
        }
        catch (Exception ex)
        {
            _controller?.ReportError(ex.Message);
        }
    }

    private async void DetailCopyLink_Click(object sender, RoutedEventArgs e)
    {
        try
        {
            if (_controller is not null && _selectedItem is not null)
            {
                bool copied = await _controller.CopyNotificationLinkAsync(_selectedItem);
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
            }
        }
        catch (Exception ex)
        {
            _controller?.ReportError(ex.Message);
        }
    }

    private async void InfoBarAction_Click(object sender, RoutedEventArgs e)
    {
        try
        {
            _dismissedBannerSignature = null;
            if (_pendingInfoBarAction == "settings")
            {
                OpenSettingsRequested?.Invoke();
            }
            else if (_controller is not null)
            {
                await _controller.RefreshAsync(force: true);
            }
        }
        catch (Exception ex)
        {
            _controller?.ReportError(ex.Message);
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
