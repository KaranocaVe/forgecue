using ForgeCue.App.Services;
using ForgeCue.App.ViewModels;
using ForgeCue.Core;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace ForgeCue.App.Views;

public sealed partial class InboxPage
{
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

        // 1. Naked 16x16 Semantic Subject Icon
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

        // Semantic filled state pill
        DetailStatePill.Visibility = item.HasStateBadge ? Visibility.Visible : Visibility.Collapsed;
        DetailStatePill.Background = item.StateBackgroundBrush;
        DetailStateText.Text = item.StateBadge;
        DetailStateText.Foreground = item.StateForegroundBrush;

        // Quiet typographic inline metadata
        DetailIdentifierText.Visibility = item.HasIdentifier ? Visibility.Visible : Visibility.Collapsed;
        DetailIdentifierText.Text = item.Identifier;
        DetailProviderSep.Visibility = item.HasIdentifier ? Visibility.Visible : Visibility.Collapsed;
        DetailProviderText.Text = item.ProviderBadge;

        DetailUrgencyPanel.Visibility = item.IsUrgentOrHigh ? Visibility.Visible : Visibility.Collapsed;
        DetailUrgencyText.Text = item.UrgencyBadge;
        DetailUrgencyText.Foreground = item.UrgencyForegroundBrush;

        DetailStackPanel.Visibility = item.HasStackInfo ? Visibility.Visible : Visibility.Collapsed;
        DetailStackText.Text = item.StackSummary;

        // 2 & 3. Title & Author Identity Strip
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

        // 6. Compact CI Checks Telemetry Strip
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
            // Leave pending checks as unfilled neutral track space (still sized by DetailChecksPendingCol)
            // so 0/N pending checks never render a misleading 100%-filled progress bar.
            DetailChecksPendingSegment.Visibility = Visibility.Collapsed;

            int visibleSegments = (passed > 0 ? 1 : 0) + (failed > 0 ? 1 : 0);
            DetailChecksSegmentedGrid.ColumnSpacing = visibleSegments > 1 ? 2 : 0;
        }

        // 7. Reviewers Section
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

        // 8. Details & Thread Context Specification Table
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
}
