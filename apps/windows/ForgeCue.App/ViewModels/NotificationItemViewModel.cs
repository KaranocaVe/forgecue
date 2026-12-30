using System.Collections.ObjectModel;
using System.ComponentModel;
using ForgeCue.App.Services;
using ForgeCue.Core;
using Microsoft.UI.Text;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using Windows.UI;
using Windows.UI.Text;

namespace ForgeCue.App.ViewModels;

public sealed class LabelBadgeViewModel
{
    public string Name { get; }
    public SolidColorBrush ForegroundBrush { get; }
    public SolidColorBrush BackgroundBrush { get; }
    public SolidColorBrush BorderBrush { get; }

    public LabelBadgeViewModel(CabiLabel label, bool isDark)
    {
        Name = label.Name;
        (ForegroundBrush, BackgroundBrush, BorderBrush) =
            FluentIconHelper.ComputeAccessibleLabelColors(label.ColorHex, isDark);
    }
}

public sealed class ReviewerViewModel
{
    public string User { get; }
    public string DisplayName { get; }
    public string StateLabel { get; }
    public string Glyph { get; }
    public SolidColorBrush VerdictForegroundBrush { get; }
    public SolidColorBrush VerdictBackgroundBrush { get; }
    public string ThreadSummary { get; }
    public Visibility HasThreadsVisibility =>
        string.IsNullOrEmpty(ThreadSummary) ? Visibility.Collapsed : Visibility.Visible;

    public ReviewerViewModel(CabiReviewer r, LocalizationService loc, bool isDark)
    {
        User = $"@{r.User}";
        DisplayName = InboxPresentationFormatter.FormatReviewerDisplayName(r.User, loc.Get("Fallback_User"));
        StateLabel = (r.State ?? "pending").ToLowerInvariant() switch
        {
            "approved" => loc.Get("Review_Approved"),
            "changes_requested" => loc.Get("Review_ChangesRequested"),
            "commented" => loc.Get("Review_Commented"),
            "dismissed" => loc.Get("Review_Dismissed"),
            _ => loc.Get("Review_Pending"),
        };

        (Glyph, VerdictForegroundBrush, VerdictBackgroundBrush) =
            FluentIconHelper.ResolveReviewerVerdictVisual(r.State, isDark);

        ThreadSummary = r.TotalThreads > 0
            ? loc.GetPlural("Review_ThreadsResolved", (ulong)r.TotalThreads, r.ResolvedThreads, r.TotalThreads)
            : string.Empty;
    }
}

public sealed class ReactionViewModel
{
    public string Display { get; }

    public ReactionViewModel(CabiReaction r)
    {
        string emoji = string.IsNullOrWhiteSpace(r.Emoji) ? r.Content : r.Emoji;
        Display = $"{emoji} {r.Count}";
    }
}

public sealed class IssueFieldViewModel
{
    public string Name { get; }
    public string Value { get; }
    public SolidColorBrush DotBrush { get; }
    public Visibility HasDotVisibility { get; }
    public GridLength LabelColumnWidth { get; }

    public IssueFieldViewModel(
        CabiIssueField f,
        bool isDark = false,
        bool isCompactScript = false,
        LocalizationService? loc = null,
        double? labelColumnWidthOverride = null)
    {
        Name = LocalizeFieldName(f.Name, loc);
        Value = f.Value;
        LabelColumnWidth = new GridLength(labelColumnWidthOverride ?? (isCompactScript ? 116.0 : 168.0));
        if (!string.IsNullOrWhiteSpace(f.FillColor))
        {
            DotBrush = ResolveDotBrush(f.FillColor, isDark);
            HasDotVisibility = Visibility.Visible;
        }
        else
        {
            DotBrush = ThemePaletteManager.TransparentBrush;
            HasDotVisibility = Visibility.Collapsed;
        }
    }

    internal static string LocalizeFieldName(string rawName, LocalizationService? loc)
    {
        if (loc is null || string.IsNullOrWhiteSpace(rawName))
        {
            return rawName;
        }

        return rawName.Trim().ToLowerInvariant() switch
        {
            "summary" => loc.Get("Detail_Summary"),
            "status" => loc.Get("Detail_Field_Status"),
            "milestone" => loc.Get("Detail_Field_Milestone"),
            "type" => loc.Get("Detail_Field_Type"),
            "priority" => loc.Get("Detail_Field_Priority"),
            "level" => loc.Get("Detail_Field_Level"),
            "events" => loc.Get("Detail_Field_Events"),
            "users" => loc.Get("Detail_Field_Users"),
            "channel" => loc.Get("Detail_Field_Channel"),
            "category" => loc.Get("Detail_Field_Category"),
            "message" => loc.Get("Detail_Field_Message"),
            "culprit" => loc.Get("Detail_Field_Culprit"),
            _ => rawName,
        };
    }

    private static SolidColorBrush ResolveDotBrush(string raw, bool isDark)
    {
        if (FluentIconHelper.IsHighContrast())
        {
            return FluentIconHelper.SemanticAttention(isDark).Foreground;
        }

        string token = raw.Trim().ToUpperInvariant();
        Color color = token switch
        {
            "GREEN" => isDark ? Color.FromArgb(255, 0x6C, 0xCB, 0x5F) : Color.FromArgb(255, 0x0F, 0x7B, 0x0F),
            "BLUE" => isDark ? Color.FromArgb(255, 0x60, 0xCD, 0xFF) : Color.FromArgb(255, 0x00, 0x5F, 0xB8),
            "PURPLE" => isDark ? Color.FromArgb(255, 0xC2, 0x97, 0xFF) : Color.FromArgb(255, 0x82, 0x50, 0xDF),
            "RED" => isDark ? Color.FromArgb(255, 0xFF, 0x99, 0xA4) : Color.FromArgb(255, 0xC4, 0x2B, 0x1C),
            "ORANGE" => isDark ? Color.FromArgb(255, 0xFF, 0xA0, 0x7A) : Color.FromArgb(255, 0xCA, 0x50, 0x10),
            "YELLOW" => isDark ? Color.FromArgb(255, 0xFC, 0xE1, 0x00) : Color.FromArgb(255, 0x9D, 0x5D, 0x00),
            "PINK" => isDark ? Color.FromArgb(255, 0xFF, 0x8A, 0xD8) : Color.FromArgb(255, 0xBF, 0x39, 0x89),
            _ => isDark
                ? FluentIconHelper.ComputeAccessibleLabelColors(raw, isDark: true).Foreground.Color
                : FluentIconHelper.ParseHexColor(raw),
        };
        return ThemePaletteManager.GetCachedBrush(color);
    }
}

/// <summary>
/// Slim WinUI 3 presentation wrapper over XAML-free <see cref="NotificationItemState"/>.
/// Reuses cached brushes via <see cref="ThemePaletteManager"/> and <see cref="FluentIconHelper"/>,
/// delegates all eligibility/handle/tone/time logic to Bridge 0.8.0, and supports keyed in-place
/// <see cref="INotifyPropertyChanged"/> updates without destroying <c>ListView</c> virtualization.
/// </summary>
public sealed class NotificationItemViewModel : INotifyPropertyChanged
{
    private NotificationItemState _state;
    private bool _isDark;
    private string? _subjectPathData;
    private string? _donePathData;
    private string _providerPathData = string.Empty;

    public event PropertyChangedEventHandler? PropertyChanged;

    public NotificationItemState State => _state;
    public CabiNotification Model => _state.Model;
    public CabiAccount? Account => _state.Account;
    public CabiActionEligibility Eligibility => _state.Eligibility;

    public string Id => _state.Id;
    public string CompositeKey => _state.CompositeKey;
    public string AccountId => _state.AccountId;
    public string Title => _state.Title;
    public string RepoFullName => _state.RepoFullName;
    public string CleanRepoFullName => _state.CleanRepoFullName;
    public string Identifier => _state.Identifier;
    public bool HasIdentifier => _state.HasIdentifier;
    public string Excerpt => _state.Excerpt;
    public bool HasExcerpt => _state.HasExcerpt;
    public bool Unread => _state.Unread;

    public Visibility UnreadVisibility => _state.Unread ? Visibility.Visible : Visibility.Collapsed;
    public Visibility TrayUnreadDotVisibility =>
        _state.ShowTrayUnreadDot && _state.Unread ? Visibility.Visible : Visibility.Collapsed;
    public FontWeight TitleFontWeight => _state.Unread ? FontWeights.SemiBold : FontWeights.Normal;
    public TextWrapping TitleTextWrapping => TextWrapping.Wrap;
    public int TitleMaxLines => _state.WrapNotificationTitle ? 0 : 2;
    public double RowOpacity => _state.Unread ? 1.0 : 0.78;

    // Semantic subject icon (PathIcon OR verified Segoe Fluent Icons FontIcon)
    public string? SubjectPathData => _subjectPathData;
    public Geometry? SubjectPathGeometry =>
        string.IsNullOrEmpty(_subjectPathData) ? null : FluentIconHelper.CreateGeometry(_subjectPathData);
    public string SubjectGlyph { get; private set; } = string.Empty;
    public Visibility UsePathIconVisibility =>
        string.IsNullOrEmpty(_subjectPathData) ? Visibility.Collapsed : Visibility.Visible;
    public Visibility UseFontIconVisibility =>
        string.IsNullOrEmpty(_subjectPathData) ? Visibility.Visible : Visibility.Collapsed;
    public SolidColorBrush SubjectIconForeground { get; private set; } = ThemePaletteManager.TransparentBrush;
    public SolidColorBrush SubjectSquircleBackground { get; private set; } = ThemePaletteManager.TransparentBrush;

    public string ProviderIconPathData => _providerPathData;
    public Geometry ProviderIconGeometry => FluentIconHelper.CreateGeometry(_providerPathData);

    // Provider, timestamps, and subtitles
    public string ProviderBadge => _state.ProviderBadge;
    public string RelativeTime => _state.RelativeTime;
    public string RelativeTimeWithAgo => _state.RelativeTimeWithAgo;
    public string FullUpdatedTimeDisplay => _state.FullUpdatedTimeDisplay;
    public string RepoAndActorLine => _state.RepoAndActorLine;
    public string CompactListMetaLine => _state.CompactListMetaLine;
    public string TrayContextLine => _state.TrayContextLine;
    public Visibility HasTrayContextVisibility =>
        string.IsNullOrWhiteSpace(_state.TrayContextLine) ? Visibility.Collapsed : Visibility.Visible;
    public string CleanContainerAndProvider => _state.CleanContainerAndProvider;
    public string ReasonBadge => _state.ReasonBadge;
    public string StateBadge => _state.StateBadge;
    public bool HasStateBadge => _state.HasStateBadge;
    public SolidColorBrush StateForegroundBrush { get; private set; } = ThemePaletteManager.TransparentBrush;
    public SolidColorBrush StateBackgroundBrush { get; private set; } = ThemePaletteManager.TransparentBrush;
    public string UrgencyBadge => _state.UrgencyBadge;
    public bool IsUrgentOrHigh => _state.IsUrgentOrHigh;
    public Visibility UrgentBadgeVisibility => _state.IsUrgentOrHigh ? Visibility.Visible : Visibility.Collapsed;
    public Visibility UrgencyAndChecksSeparatorVisibility =>
        _state.IsUrgentOrHigh && _state.ChecksTotal > 0 ? Visibility.Visible : Visibility.Collapsed;
    public SolidColorBrush UrgencyForegroundBrush { get; private set; } = ThemePaletteManager.TransparentBrush;
    public SolidColorBrush UrgencyBackgroundBrush { get; private set; } = ThemePaletteManager.TransparentBrush;

    // Actor identity
    public string ActorNameDisplay => _state.ActorNameDisplay;
    public string ActorHandleDisplay => _state.ActorHandleDisplay;
    public bool HasActorHandle => _state.HasActorHandle;
    public string PersonPictureDisplayName => _state.PersonPictureDisplayName;
    public bool ActorIsBot => _state.ActorIsBot;

    // Thread Context properties
    public string SourceAccountDisplay => _state.SourceAccountDisplay;
    public string ReadStateSyncDescription => _state.ReadStateSyncDescription;
    public bool IsLocalWatermark => _state.IsLocalWatermark;

    // Bridge 0.8.0 Eligibility + In-Flight Deduplication
    public bool IsInFlight => _state.IsInFlight;
    public string DoneSemantics => _state.DoneSemantics;
    public bool SupportsDone => _state.SupportsDone;
    public bool IsDestructiveDone => _state.IsDestructiveDone;
    public bool SupportsResolve => _state.SupportsResolve;
    public bool SupportsUnsubscribe => _state.SupportsUnsubscribe;

    public bool CanMarkRead => _state.CanMarkRead;
    public bool CanMarkDone => _state.CanMarkDone;
    public bool CanResolve => _state.CanResolve;
    public bool CanUnsubscribe => _state.CanUnsubscribe;

    public string DoneActionLabel => _state.DoneActionLabel;
    public string? DoneActionPathData => _donePathData;
    public Geometry? DonePathGeometry =>
        string.IsNullOrEmpty(_donePathData) ? null : FluentIconHelper.CreateGeometry(_donePathData);
    public string DoneActionGlyph { get; private set; } = string.Empty;
    public Visibility UseDonePathIconVisibility =>
        string.IsNullOrEmpty(_donePathData) ? Visibility.Collapsed : Visibility.Visible;
    public Visibility UseDoneFontIconVisibility =>
        string.IsNullOrEmpty(_donePathData) ? Visibility.Visible : Visibility.Collapsed;
    public IconSource DoneIconSource =>
        FluentIconHelper.CreateIconSource(_donePathData, DoneActionGlyph);
    public IconElement DoneMenuIcon =>
        FluentIconHelper.CreateIconElement(_donePathData, DoneActionGlyph, 14);

    public string MarkReadLabel => _state.MarkReadLabel;
    public string OpenInBrowserLabel => _state.OpenInBrowserLabel;
    public string CopyLinkLabel => _state.CopyLinkLabel;
    public string ResolveLabel => _state.ResolveLabel;
    public string UnsubscribeLabel => _state.UnsubscribeLabel;

    public Visibility DoneVisibility => _state.SupportsDone ? Visibility.Visible : Visibility.Collapsed;
    public Visibility ResolveVisibility => _state.SupportsResolve ? Visibility.Visible : Visibility.Collapsed;
    public Visibility UnsubscribeVisibility => _state.SupportsUnsubscribe ? Visibility.Visible : Visibility.Collapsed;

    // Rich detail metrics
    public bool HasChecks => _state.HasChecks;
    public Visibility ChecksMicroVisibility => _state.ChecksTotal > 0 ? Visibility.Visible : Visibility.Collapsed;
    public string ChecksMicroGlyph { get; private set; } = string.Empty;
    public string ChecksMicroText => _state.ChecksMicroText;
    public SolidColorBrush ChecksForegroundBrush { get; private set; } = ThemePaletteManager.TransparentBrush;
    public SolidColorBrush ChecksBackgroundBrush { get; private set; } = ThemePaletteManager.TransparentBrush;
    public double ChecksProgressValue => _state.ChecksProgressValue;
    public string ChecksSummary => _state.ChecksSummary;
    public string ChecksPassedInlineText => _state.ChecksPassedInlineText;
    public string ChecksFailedInlineText => _state.ChecksFailedInlineText;
    public string ChecksPendingInlineText => _state.ChecksPendingInlineText;
    public string ChecksTotalInlineText => _state.ChecksTotalInlineText;
    public uint ChecksPassed => _state.ChecksPassed;
    public uint ChecksFailed => _state.ChecksFailed;
    public uint ChecksPending => _state.ChecksPending;
    public uint ChecksTotal => _state.ChecksTotal;

    public bool HasReviewers => _state.HasReviewers;
    public string ReviewDecisionLabel => _state.ReviewDecisionLabel;
    public string ReviewDecisionGlyph { get; private set; } = string.Empty;
    public SolidColorBrush ReviewDecisionForegroundBrush { get; private set; } = ThemePaletteManager.TransparentBrush;
    public SolidColorBrush ReviewDecisionBackgroundBrush { get; private set; } = ThemePaletteManager.TransparentBrush;

    public bool HasLabels => _state.HasLabels;
    public bool HasReactions => _state.HasReactions;
    public bool HasLabelsOrReactions => _state.HasLabelsOrReactions;

    public bool HasSubIssues => _state.HasSubIssues;
    public double SubIssueProgressValue => _state.SubIssueProgressValue;
    public string SubIssueSummary => _state.SubIssueSummary;

    public bool HasStackInfo => _state.HasStackInfo;
    public string StackSummary => _state.StackSummary;
    public string CommentCountText => _state.CommentCountText;

    public List<LabelBadgeViewModel> Labels { get; private set; } = [];
    public List<ReviewerViewModel> Reviewers { get; private set; } = [];
    public List<ReactionViewModel> Reactions { get; private set; } = [];
    public List<IssueFieldViewModel> IssueFields { get; private set; } = [];

    public NotificationItemViewModel(
        NotificationItemState state,
        LocalizationService loc,
        bool isDark = false)
    {
        _state = state;
        _isDark = isDark;
        ApplyVisuals(state, loc, isDark);
    }

    public NotificationItemViewModel(
        CabiNotification model,
        CabiAccount? account,
        LocalizationService loc,
        bool isDark = false,
        string? activeGroupBy = null,
        bool showTrayUnreadDot = false,
        bool wrapNotificationTitle = false,
        string? providerDisplayName = null,
        bool isInFlight = false,
        long? nowEpochMs = null)
        : this(
            NotificationItemState.Create(
                model,
                account,
                loc,
                nowEpochMs: nowEpochMs,
                activeGroupBy: activeGroupBy,
                showTrayUnreadDot: showTrayUnreadDot,
                wrapNotificationTitle: wrapNotificationTitle,
                providerDisplayName: providerDisplayName,
                isInFlight: isInFlight,
                sanitizeContainer: FluentIconHelper.SanitizeContainerDisplayName,
                sanitizeHost: FluentIconHelper.SanitizeHostnameForDisplay),
            loc,
            isDark)
    {
    }

    public static string FormatAccountHandle(CabiAccount account)
    {
        return InboxPresentationFormatter.FormatAccountHandle(account);
    }

    /// <summary>
    /// Reconciles this ViewModel in place against <paramref name="nextState"/> and theme, raising
    /// minimal <see cref="PropertyChanged"/> notifications so <c>ListViewItem</c> containers stay intact.
    /// </summary>
    public bool Update(NotificationItemState nextState, LocalizationService loc, bool isDark)
    {
        NotificationItemState prev = _state;
        bool themeChanged = _isDark != isDark;
        bool modelOrVisualChanged = themeChanged || HasSignificantDifference(prev, nextState);

        if (!modelOrVisualChanged)
        {
            return false;
        }

        string? prevSubjectPath = _subjectPathData;
        string prevSubjectGlyph = SubjectGlyph;
        string? prevDonePath = _donePathData;
        string prevDoneGlyph = DoneActionGlyph;
        string prevProviderPath = _providerPathData;

        _state = nextState;
        _isDark = isDark;
        ApplyVisuals(nextState, loc, isDark);

        if (prev.Title != nextState.Title) Notify(nameof(Title));
        if (prev.Unread != nextState.Unread)
        {
            Notify(nameof(Unread));
            Notify(nameof(UnreadVisibility));
            Notify(nameof(TrayUnreadDotVisibility));
            Notify(nameof(TitleFontWeight));
            Notify(nameof(RowOpacity));
        }
        if (prev.WrapNotificationTitle != nextState.WrapNotificationTitle) Notify(nameof(TitleMaxLines));
        if (prev.RelativeTime != nextState.RelativeTime) Notify(nameof(RelativeTime));
        if (prev.RelativeTimeWithAgo != nextState.RelativeTimeWithAgo) Notify(nameof(RelativeTimeWithAgo));
        if (prev.FullUpdatedTimeDisplay != nextState.FullUpdatedTimeDisplay) Notify(nameof(FullUpdatedTimeDisplay));
        if (prev.CompactListMetaLine != nextState.CompactListMetaLine) Notify(nameof(CompactListMetaLine));
        if (prev.CleanRepoFullName != nextState.CleanRepoFullName) Notify(nameof(CleanRepoFullName));
        if (prev.TrayContextLine != nextState.TrayContextLine)
        {
            Notify(nameof(TrayContextLine));
            Notify(nameof(HasTrayContextVisibility));
        }

        if (prev.UrgencyBadge != nextState.UrgencyBadge || prev.IsUrgentOrHigh != nextState.IsUrgentOrHigh || themeChanged || prev.UrgencyTone != nextState.UrgencyTone)
        {
            Notify(nameof(UrgencyBadge));
            Notify(nameof(IsUrgentOrHigh));
            Notify(nameof(UrgentBadgeVisibility));
            Notify(nameof(UrgencyAndChecksSeparatorVisibility));
            Notify(nameof(UrgencyForegroundBrush));
            Notify(nameof(UrgencyBackgroundBrush));
        }

        if (prev.ChecksMicroText != nextState.ChecksMicroText || prev.ChecksTotal != nextState.ChecksTotal || prev.ChecksFailed != nextState.ChecksFailed || prev.ChecksTone != nextState.ChecksTone || themeChanged)
        {
            Notify(nameof(ChecksMicroVisibility));
            Notify(nameof(UrgencyAndChecksSeparatorVisibility));
            Notify(nameof(ChecksMicroGlyph));
            Notify(nameof(ChecksMicroText));
            Notify(nameof(ChecksForegroundBrush));
            Notify(nameof(ChecksBackgroundBrush));
        }

        if (prevSubjectPath != _subjectPathData)
        {
            Notify(nameof(SubjectPathData));
            Notify(nameof(SubjectPathGeometry));
            Notify(nameof(UsePathIconVisibility));
            Notify(nameof(UseFontIconVisibility));
        }
        if (prevSubjectGlyph != SubjectGlyph) Notify(nameof(SubjectGlyph));
        if (themeChanged || prev.StateTone != nextState.StateTone || prev.Model.SubjectType != nextState.Model.SubjectType || prev.Model.State != nextState.Model.State)
        {
            Notify(nameof(SubjectIconForeground));
            Notify(nameof(SubjectSquircleBackground));
            Notify(nameof(StateForegroundBrush));
            Notify(nameof(StateBackgroundBrush));
        }
        if (prevProviderPath != _providerPathData)
        {
            Notify(nameof(ProviderIconPathData));
            Notify(nameof(ProviderIconGeometry));
        }

        if (prevDonePath != _donePathData || prevDoneGlyph != DoneActionGlyph)
        {
            Notify(nameof(DoneActionPathData));
            Notify(nameof(DonePathGeometry));
            Notify(nameof(DoneActionGlyph));
            Notify(nameof(UseDonePathIconVisibility));
            Notify(nameof(UseDoneFontIconVisibility));
            Notify(nameof(DoneIconSource));
            Notify(nameof(DoneMenuIcon));
        }

        if (prev.IsInFlight != nextState.IsInFlight || prev.Eligibility != nextState.Eligibility)
        {
            Notify(nameof(IsInFlight));
            Notify(nameof(SupportsDone));
            Notify(nameof(SupportsResolve));
            Notify(nameof(SupportsUnsubscribe));
            Notify(nameof(CanMarkRead));
            Notify(nameof(CanMarkDone));
            Notify(nameof(CanResolve));
            Notify(nameof(CanUnsubscribe));
            Notify(nameof(DoneVisibility));
            Notify(nameof(ResolveVisibility));
            Notify(nameof(UnsubscribeVisibility));
        }

        if (prev.DoneActionLabel != nextState.DoneActionLabel) Notify(nameof(DoneActionLabel));
        if (prev.MarkReadLabel != nextState.MarkReadLabel) Notify(nameof(MarkReadLabel));
        if (prev.OpenInBrowserLabel != nextState.OpenInBrowserLabel) Notify(nameof(OpenInBrowserLabel));
        if (prev.CopyLinkLabel != nextState.CopyLinkLabel) Notify(nameof(CopyLinkLabel));
        if (prev.ResolveLabel != nextState.ResolveLabel) Notify(nameof(ResolveLabel));
        if (prev.UnsubscribeLabel != nextState.UnsubscribeLabel) Notify(nameof(UnsubscribeLabel));

        return true;
    }

    /// <summary>
    /// Refreshes relative timestamp strings in place on the 60s live clock without C-ABI queries
    /// or <c>ListView</c> rebuilds.
    /// </summary>
    public bool RefreshRelativeTime(long nowEpochMs, ITextLocalizer loc)
    {
        (NotificationItemState updated, bool changed) = _state.RefreshRelativeTime(nowEpochMs, loc);
        if (!changed)
        {
            return false;
        }

        _state = updated;
        Notify(nameof(RelativeTime));
        Notify(nameof(RelativeTimeWithAgo));
        Notify(nameof(FullUpdatedTimeDisplay));
        return true;
    }

    /// <summary>
    /// Updates in-flight mutation state in place so action buttons disable immediately on click.
    /// </summary>
    public void SetInFlight(bool isInFlight)
    {
        if (_state.IsInFlight == isInFlight)
        {
            return;
        }

        _state = _state.WithInFlight(isInFlight);
        Notify(nameof(IsInFlight));
        Notify(nameof(CanMarkRead));
        Notify(nameof(CanMarkDone));
        Notify(nameof(CanResolve));
        Notify(nameof(CanUnsubscribe));
    }

    private void ApplyVisuals(NotificationItemState state, LocalizationService loc, bool isDark)
    {
        CabiNotification model = state.Model;

        (_subjectPathData, SubjectGlyph, SubjectIconForeground, SubjectSquircleBackground) =
            FluentIconHelper.ResolveSubjectVisual(model.SubjectType, model.State, model.SourceCategory, isDark);

        _providerPathData = FluentIconHelper.ResolveProviderPathData(model.Forge, model.SourceCategory);

        (StateForegroundBrush, StateBackgroundBrush) =
            FluentIconHelper.ResolveSemanticTone(state.StateTone, isDark);

        (UrgencyForegroundBrush, UrgencyBackgroundBrush) =
            FluentIconHelper.ResolveSemanticTone(state.UrgencyTone, isDark);

        (_donePathData, DoneActionGlyph) = state.IsDestructiveDone
            ? (null, FluentIconHelper.GlyphDelete)
            : string.Equals(state.DoneSemantics, "local_dismiss", StringComparison.OrdinalIgnoreCase)
                ? (null, FluentIconHelper.GlyphHide)
                : (FluentIconHelper.Archive16, string.Empty);

        (ChecksMicroGlyph, ChecksForegroundBrush, ChecksBackgroundBrush) =
            FluentIconHelper.ResolveChecksVisual(model.ChecksStatus, model.ChecksFailed, isDark);

        (ReviewDecisionGlyph, ReviewDecisionForegroundBrush, ReviewDecisionBackgroundBrush) =
            FluentIconHelper.ResolveReviewerVerdictVisual(model.ReviewDecision, isDark);

        Labels = model.Labels.Select(l => new LabelBadgeViewModel(l, isDark)).ToList();
        Reviewers = model.Reviewers.Select(r => new ReviewerViewModel(r, loc, isDark)).ToList();
        Reactions = model.Reactions.Select(static r => new ReactionViewModel(r)).ToList();
        IssueFields = model.IssueFields
            .Select(f => new IssueFieldViewModel(f, isDark, loc.IsCompactScript, loc))
            .ToList();
    }

    private static bool HasSignificantDifference(NotificationItemState a, NotificationItemState b)
    {
        return a.Title != b.Title
            || a.Unread != b.Unread
            || a.Model.UpdatedAtEpochMs != b.Model.UpdatedAtEpochMs
            || a.RelativeTime != b.RelativeTime
            || a.CompactListMetaLine != b.CompactListMetaLine
            || a.CleanRepoFullName != b.CleanRepoFullName
            || a.Excerpt != b.Excerpt
            || a.StateBadge != b.StateBadge
            || a.StateTone != b.StateTone
            || a.UrgencyBadge != b.UrgencyBadge
            || a.UrgencyTone != b.UrgencyTone
            || a.ChecksMicroText != b.ChecksMicroText
            || a.ChecksTone != b.ChecksTone
            || a.ChecksPassed != b.ChecksPassed
            || a.ChecksFailed != b.ChecksFailed
            || a.ChecksTotal != b.ChecksTotal
            || a.Model.SubjectType != b.Model.SubjectType
            || a.Model.State != b.Model.State
            || a.Model.SourceCategory != b.Model.SourceCategory
            || a.Eligibility != b.Eligibility
            || a.IsInFlight != b.IsInFlight
            || a.WrapNotificationTitle != b.WrapNotificationTitle
            || a.ShowTrayUnreadDot != b.ShowTrayUnreadDot
            || a.DoneActionLabel != b.DoneActionLabel
            || a.MarkReadLabel != b.MarkReadLabel
            || a.OpenInBrowserLabel != b.OpenInBrowserLabel
            || a.CopyLinkLabel != b.CopyLinkLabel
            || a.ResolveLabel != b.ResolveLabel
            || a.UnsubscribeLabel != b.UnsubscribeLabel
            || a.CommentCountText != b.CommentCountText
            || a.ReviewDecisionLabel != b.ReviewDecisionLabel
            || a.SubIssueSummary != b.SubIssueSummary
            || a.StackSummary != b.StackSummary
            || a.SourceAccountDisplay != b.SourceAccountDisplay
            || a.Model.Labels.Count != b.Model.Labels.Count
            || a.Model.Reviewers.Count != b.Model.Reviewers.Count
            || a.Model.Reactions.Count != b.Model.Reactions.Count
            || a.Model.IssueFields.Count != b.Model.IssueFields.Count;
    }

    private void Notify(string propertyName)
    {
        PropertyChanged?.Invoke(this, new PropertyChangedEventArgs(propertyName));
    }
}

/// <summary>
/// Grouped notification collection compatible with WinUI 3 <c>CollectionViewSource</c>
/// (<c>IsSourceGrouped="True"</c>) supporting keyed incremental reconciliation via
/// <see cref="InboxDiffEngine"/> without tearing down group headers or containers.
/// </summary>
public sealed class NotificationGroupViewModel : ObservableCollection<NotificationItemViewModel>
{
    public string Key { get; }
    public string GroupBy { get; private set; } = string.Empty;
    public string Title { get; private set; } = string.Empty;
    public string RawGroupTitle { get; private set; } = string.Empty;
    public string Subtitle { get; private set; } = string.Empty;
    public string? AccountId { get; private set; }
    public string? Forge { get; private set; }
    public ulong UnreadCount { get; private set; }
    public string UnreadCountText => InboxPresentationFormatter.FormatGroupUnreadCountText(UnreadCount);
    public Visibility UnreadCountVisibility => UnreadCount > 0 ? Visibility.Visible : Visibility.Collapsed;
    public SolidColorBrush HeaderBackgroundBrush { get; private set; } = ThemePaletteManager.TransparentBrush;
    public bool CanBulkAct =>
        string.Equals(GroupBy, "REPOSITORY", StringComparison.OrdinalIgnoreCase)
        && !string.IsNullOrWhiteSpace(AccountId);
    public Visibility BulkActionsVisibility => CanBulkAct ? Visibility.Visible : Visibility.Collapsed;
    public Visibility BulkDoneVisibility { get; private set; }
    public string MarkGroupReadTooltip { get; private set; } = string.Empty;
    public string MarkGroupDoneTooltip { get; private set; } = string.Empty;

    public NotificationGroupViewModel(
        CabiNotificationGroup group,
        IReadOnlyDictionary<string, CabiAccount> accountsById,
        IReadOnlyDictionary<string, CabiProviderDescriptor> providersById,
        LocalizationService loc,
        bool isDark = false,
        bool wrapNotificationTitle = false,
        bool isDarkDimmed = false,
        bool stickyHeadersEnabled = true,
        Func<string, bool>? isInFlight = null,
        long? nowEpochMs = null)
        : base(group.Notifications.Select(n =>
            new NotificationItemViewModel(
                n,
                accountsById.TryGetValue(n.AccountId, out CabiAccount? a) ? a : null,
                loc,
                isDark,
                activeGroupBy: group.GroupBy,
                wrapNotificationTitle: wrapNotificationTitle,
                providerDisplayName: providersById.TryGetValue(n.Forge, out CabiProviderDescriptor? desc)
                    ? desc.DisplayName
                    : n.Forge,
                isInFlight: isInFlight?.Invoke(n.CompositeKey) ?? false,
                nowEpochMs: nowEpochMs)))
    {
        Key = group.Key;
        UpdateHeader(group, accountsById, providersById, loc, isDark, isDarkDimmed, stickyHeadersEnabled, notify: false);
    }

    public bool UpdateHeader(
        CabiNotificationGroup group,
        IReadOnlyDictionary<string, CabiAccount> accountsById,
        IReadOnlyDictionary<string, CabiProviderDescriptor> providersById,
        LocalizationService loc,
        bool isDark,
        bool isDarkDimmed,
        bool stickyHeadersEnabled,
        bool notify = true)
    {
        string nextTitle = InboxPresentationFormatter.ResolveGroupTitle(
            group,
            accountsById,
            providersById,
            loc.Get,
            loc.Culture,
            FluentIconHelper.SanitizeContainerDisplayName);
        string nextSubtitle = group.Subtitle ?? string.Empty;
        SolidColorBrush nextHeaderBrush = FluentIconHelper.ResolveStickyGroupHeaderBrush(
            stickyHeadersEnabled,
            isDark,
            isDarkDimmed);
        string nextReadTooltip = loc.Get("Action_MarkGroupRead");
        string nextDoneTooltip = loc.Get("Action_MarkGroupDone");

        bool nextCanBulkAct = string.Equals(group.GroupBy, "REPOSITORY", StringComparison.OrdinalIgnoreCase)
            && !string.IsNullOrWhiteSpace(group.AccountId);
        bool supportsNonDestructiveDone = !string.IsNullOrWhiteSpace(group.AccountId)
            && accountsById.TryGetValue(group.AccountId, out CabiAccount? owner)
            && owner.Capabilities.IsSafeForAutoDone;
        Visibility nextBulkDoneVis = nextCanBulkAct && supportsNonDestructiveDone
            ? Visibility.Visible
            : Visibility.Collapsed;

        bool changed = false;

        if (!string.Equals(GroupBy, group.GroupBy, StringComparison.Ordinal) ||
            !string.Equals(AccountId, group.AccountId, StringComparison.Ordinal))
        {
            GroupBy = group.GroupBy;
            AccountId = group.AccountId;
            changed = true;
            if (notify)
            {
                Raise(nameof(GroupBy));
                Raise(nameof(AccountId));
                Raise(nameof(CanBulkAct));
                Raise(nameof(BulkActionsVisibility));
            }
        }

        if (!string.Equals(RawGroupTitle, group.Title, StringComparison.Ordinal))
        {
            RawGroupTitle = group.Title;
            changed = true;
            if (notify) Raise(nameof(RawGroupTitle));
        }

        if (!string.Equals(Title, nextTitle, StringComparison.Ordinal))
        {
            Title = nextTitle;
            changed = true;
            if (notify) Raise(nameof(Title));
        }

        if (!string.Equals(Subtitle, nextSubtitle, StringComparison.Ordinal))
        {
            Subtitle = nextSubtitle;
            changed = true;
            if (notify) Raise(nameof(Subtitle));
        }

        if (!string.Equals(Forge, group.Forge, StringComparison.Ordinal))
        {
            Forge = group.Forge;
            changed = true;
            if (notify) Raise(nameof(Forge));
        }

        if (UnreadCount != group.UnreadCount)
        {
            UnreadCount = group.UnreadCount;
            changed = true;
            if (notify)
            {
                Raise(nameof(UnreadCount));
                Raise(nameof(UnreadCountText));
                Raise(nameof(UnreadCountVisibility));
            }
        }

        if (!ReferenceEquals(HeaderBackgroundBrush, nextHeaderBrush))
        {
            HeaderBackgroundBrush = nextHeaderBrush;
            changed = true;
            if (notify) Raise(nameof(HeaderBackgroundBrush));
        }

        if (BulkDoneVisibility != nextBulkDoneVis)
        {
            BulkDoneVisibility = nextBulkDoneVis;
            changed = true;
            if (notify) Raise(nameof(BulkDoneVisibility));
        }

        if (!string.Equals(MarkGroupReadTooltip, nextReadTooltip, StringComparison.Ordinal))
        {
            MarkGroupReadTooltip = nextReadTooltip;
            changed = true;
            if (notify) Raise(nameof(MarkGroupReadTooltip));
        }

        if (!string.Equals(MarkGroupDoneTooltip, nextDoneTooltip, StringComparison.Ordinal))
        {
            MarkGroupDoneTooltip = nextDoneTooltip;
            changed = true;
            if (notify) Raise(nameof(MarkGroupDoneTooltip));
        }

        return changed;
    }

    private void Raise(string propertyName)
    {
        OnPropertyChanged(new PropertyChangedEventArgs(propertyName));
    }
}

/// <summary>
/// Provider-grouped notification cluster rendered on Windows 11 <c>Win+N</c> frosted Acrylic tray canvas.
/// </summary>
public sealed class TrayProviderGroupViewModel
{
    private readonly string _iconPathData;

    public string Forge { get; }
    public string ProviderName { get; }
    public Geometry ProviderIconGeometry => FluentIconHelper.CreateGeometry(_iconPathData);
    public List<NotificationItemViewModel> Items { get; }

    public TrayProviderGroupViewModel(
        string forge,
        string providerName,
        string iconPathData,
        List<NotificationItemViewModel> items)
    {
        Forge = forge;
        ProviderName = providerName;
        _iconPathData = iconPathData;
        Items = items;
    }
}
