using System.Collections.ObjectModel;
using System.Globalization;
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
        DisplayName = FormatReviewerDisplayName(r.User);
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
            ? loc.Format("Review_ThreadsResolved", r.ResolvedThreads, r.TotalThreads)
            : string.Empty;
    }

    private static string FormatReviewerDisplayName(string rawUser)
    {
        string clean = rawUser.Trim().TrimStart('@');
        if (string.IsNullOrEmpty(clean)) return "User";
        string[] parts = clean.Split(['.', '-', '_'], StringSplitOptions.RemoveEmptyEntries);
        if (parts.Length >= 2)
        {
            return $"{Capitalize(parts[0])} {Capitalize(parts[1])}";
        }
        return Capitalize(clean);
    }

    private static string Capitalize(string s)
    {
        if (string.IsNullOrEmpty(s)) return s;
        return char.ToUpperInvariant(s[0]) + s[1..];
    }
}

public sealed class ReactionViewModel
{
    public string Display { get; }

    public ReactionViewModel(CabiReaction r)
    {
        string emoji = r.Content switch
        {
            "thumbs_up" => "\uD83D\uDC4D",
            "thumbs_down" => "\uD83D\uDC4E",
            "laugh" => "\uD83D\uDE04",
            "hooray" => "\uD83C\uDF89",
            "confused" => "\uD83D\uDE15",
            "heart" => "\u2764\uFE0F",
            "rocket" => "\uD83D\uDE80",
            "eyes" => "\uD83D\uDC40",
            _ => r.Content,
        };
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
        LocalizationService? loc = null)
    {
        Name = LocalizeFieldName(f.Name, loc);
        Value = f.Value;
        LabelColumnWidth = new GridLength(isCompactScript ? 116.0 : 168.0);
        if (!string.IsNullOrWhiteSpace(f.FillColor))
        {
            DotBrush = ResolveDotBrush(f.FillColor, isDark);
            HasDotVisibility = Visibility.Visible;
        }
        else
        {
            DotBrush = new SolidColorBrush(Color.FromArgb(0, 0, 0, 0));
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
        return new SolidColorBrush(color);
    }
}

/// <summary>
/// Pure presentation wrapper around <see cref="CabiNotification"/> and its owning
/// <see cref="CabiCapabilities"/>. Contains zero business/filter/capability inference logic.
/// </summary>
public sealed class NotificationItemViewModel
{
    private readonly string? _subjectPathData;
    private readonly string? _donePathData;
    private readonly string _providerPathData;

    public CabiNotification Model { get; }
    public CabiAccount? Account { get; }
    public CabiCapabilities Capabilities { get; }

    public string Id => Model.Id;
    public string CompositeKey => Model.CompositeKey;
    public string AccountId => Model.AccountId;
    public string Title => Model.Title;
    public string RepoFullName => Model.RepoFullName;
    public string CleanRepoFullName { get; }
    public string Identifier => Model.Identifier ?? string.Empty;
    public bool HasIdentifier => !string.IsNullOrWhiteSpace(Model.Identifier);
    public string Excerpt => Model.Excerpt ?? string.Empty;
    public bool HasExcerpt => !string.IsNullOrWhiteSpace(Model.Excerpt);
    public bool Unread => Model.Unread;

    public Visibility UnreadVisibility => Model.Unread ? Visibility.Visible : Visibility.Collapsed;
    public Visibility TrayUnreadDotVisibility { get; }
    public FontWeight TitleFontWeight => Model.Unread ? FontWeights.SemiBold : FontWeights.Normal;
    public TextWrapping TitleTextWrapping { get; }
    public int TitleMaxLines { get; }
    public double RowOpacity => Model.Unread ? 1.0 : 0.78;

    // Semantic subject icon (PathIcon OR verified Segoe Fluent Icons FontIcon)
    // Always creates a fresh unshared Geometry instance for list virtualization safety.
    public string? SubjectPathData => _subjectPathData;
    public Geometry? SubjectPathGeometry =>
        string.IsNullOrEmpty(_subjectPathData) ? null : FluentIconHelper.CreateGeometry(_subjectPathData);
    public string SubjectGlyph { get; }
    public Visibility UsePathIconVisibility =>
        string.IsNullOrEmpty(_subjectPathData) ? Visibility.Collapsed : Visibility.Visible;
    public Visibility UseFontIconVisibility =>
        string.IsNullOrEmpty(_subjectPathData) ? Visibility.Visible : Visibility.Collapsed;
    public SolidColorBrush SubjectIconForeground { get; }
    public SolidColorBrush SubjectSquircleBackground { get; }

    // Distinct 16x16 provider geometry (for grouped Tray Flyout headers)
    public string ProviderIconPathData => _providerPathData;
    public Geometry ProviderIconGeometry => FluentIconHelper.CreateGeometry(_providerPathData);

    // Provider, timestamps, and subtitles
    public string ProviderBadge { get; }
    public string RelativeTime { get; }
    public string RelativeTimeWithAgo { get; }
    public string FullUpdatedTimeDisplay { get; }
    public string RepoAndActorLine { get; }
    public string CompactListMetaLine { get; }
    public string TrayContextLine { get; }
    public Visibility HasTrayContextVisibility =>
        string.IsNullOrWhiteSpace(TrayContextLine) ? Visibility.Collapsed : Visibility.Visible;
    public string CleanContainerAndProvider => $"{CleanRepoFullName} · {ProviderBadge}";
    public string ReasonBadge { get; }
    public string StateBadge { get; }
    public bool HasStateBadge => !string.IsNullOrEmpty(StateBadge);
    public SolidColorBrush StateForegroundBrush { get; }
    public SolidColorBrush StateBackgroundBrush { get; }
    public string UrgencyBadge { get; }
    public bool IsUrgentOrHigh => Model.Urgency is "urgent" or "high";
    public Visibility UrgentBadgeVisibility => IsUrgentOrHigh ? Visibility.Visible : Visibility.Collapsed;
    public Visibility UrgencyAndChecksSeparatorVisibility =>
        IsUrgentOrHigh && Model.ChecksTotal > 0 ? Visibility.Visible : Visibility.Collapsed;
    public SolidColorBrush UrgencyForegroundBrush { get; }
    public SolidColorBrush UrgencyBackgroundBrush { get; }

    // Actor identity for Outlook Reading Pane PersonPicture header
    public string ActorNameDisplay { get; }
    public string ActorHandleDisplay { get; }
    public bool HasActorHandle => !string.IsNullOrWhiteSpace(ActorHandleDisplay);
    public string PersonPictureDisplayName { get; }
    public bool ActorIsBot => Model.ActorIsBot;

    // Always-on Thread Context properties
    public string SourceAccountDisplay { get; }
    public string ReadStateSyncDescription { get; }

    // Capability-driven action metadata (strictly sourced from Rust Core Capabilities)
    public bool IsLocalWatermark =>
        string.Equals(Capabilities.ReadStateOwnership, "local_watermark", StringComparison.OrdinalIgnoreCase);

    public string DoneSemantics => Capabilities.DoneSemantics;
    public bool SupportsDone =>
        Capabilities.MarkAsDone &&
        !string.Equals(Capabilities.DoneSemantics, "none", StringComparison.OrdinalIgnoreCase) &&
        !string.Equals(Capabilities.DoneSemantics, "unsupported", StringComparison.OrdinalIgnoreCase);

    public bool IsDestructiveDone =>
        string.Equals(Capabilities.DoneSemantics, "delete_remote", StringComparison.OrdinalIgnoreCase);

    public string DoneActionLabel { get; }
    public string? DoneActionPathData => _donePathData;
    public Geometry? DonePathGeometry =>
        string.IsNullOrEmpty(_donePathData) ? null : FluentIconHelper.CreateGeometry(_donePathData);
    public string DoneActionGlyph { get; }
    public Visibility UseDonePathIconVisibility =>
        string.IsNullOrEmpty(_donePathData) ? Visibility.Collapsed : Visibility.Visible;
    public Visibility UseDoneFontIconVisibility =>
        string.IsNullOrEmpty(_donePathData) ? Visibility.Visible : Visibility.Collapsed;
    public IconSource DoneIconSource =>
        FluentIconHelper.CreateIconSource(_donePathData, DoneActionGlyph);
    public IconElement DoneMenuIcon =>
        FluentIconHelper.CreateIconElement(_donePathData, DoneActionGlyph, 14);

    // Localized context menu & hover button labels for x:Bind inside DataTemplates
    public string MarkReadLabel { get; }
    public string OpenInBrowserLabel { get; }
    public string CopyLinkLabel { get; }
    public string ResolveLabel { get; }
    public string UnsubscribeLabel { get; }

    public bool SupportsResolve => Capabilities.RemoteResolve;
    public bool SupportsUnsubscribe => Capabilities.UnsubscribeThread;

    public Visibility DoneVisibility => SupportsDone ? Visibility.Visible : Visibility.Collapsed;
    public Visibility ResolveVisibility => SupportsResolve ? Visibility.Visible : Visibility.Collapsed;
    public Visibility UnsubscribeVisibility => SupportsUnsubscribe ? Visibility.Visible : Visibility.Collapsed;

    // Rich detail metrics
    public bool HasChecks => Model.ChecksTotal > 0 || !string.IsNullOrEmpty(Model.ChecksStatus);
    public Visibility ChecksMicroVisibility => Model.ChecksTotal > 0 ? Visibility.Visible : Visibility.Collapsed;
    public string ChecksMicroGlyph { get; }
    public string ChecksMicroText => Model.ChecksTotal > 0 ? $"{Model.ChecksPassed}/{Model.ChecksTotal}" : string.Empty;
    public SolidColorBrush ChecksForegroundBrush { get; }
    public SolidColorBrush ChecksBackgroundBrush { get; }
    public double ChecksProgressValue =>
        Model.ChecksTotal > 0 ? (double)Model.ChecksPassed / Model.ChecksTotal * 100.0 : 0.0;
    public string ChecksSummary { get; }
    public string ChecksPassedInlineText { get; }
    public string ChecksFailedInlineText { get; }
    public string ChecksPendingInlineText { get; }
    public string ChecksTotalInlineText { get; }
    public uint ChecksPassed => Model.ChecksPassed;
    public uint ChecksFailed => Model.ChecksFailed;
    public uint ChecksPending => Model.ChecksTotal >= Model.ChecksPassed + Model.ChecksFailed
        ? Model.ChecksTotal - Model.ChecksPassed - Model.ChecksFailed
        : 0U;
    public uint ChecksTotal => Model.ChecksTotal;

    public bool HasReviewers => Model.Reviewers.Count > 0 || !string.IsNullOrEmpty(Model.ReviewDecision);
    public string ReviewDecisionLabel { get; }
    public string ReviewDecisionGlyph { get; }
    public SolidColorBrush ReviewDecisionForegroundBrush { get; }
    public SolidColorBrush ReviewDecisionBackgroundBrush { get; }

    public bool HasLabels => Model.Labels.Count > 0;
    public bool HasReactions => Model.Reactions.Count > 0;
    public bool HasLabelsOrReactions => HasLabels || HasReactions;

    public bool HasSubIssues => Model.SubIssuesTotal is > 0;
    public double SubIssueProgressValue =>
        Model.SubIssuesTotal is > 0 ? (double)(Model.SubIssuesCompleted ?? 0) / Model.SubIssuesTotal.Value * 100.0 : 0.0;
    public string SubIssueSummary { get; }

    public bool HasStackInfo => Model.IsStacked && Model.StackPosition is > 0 && Model.StackDepth is > 0;
    public string StackSummary { get; }
    public string CommentCountText { get; }

    public List<LabelBadgeViewModel> Labels { get; }
    public List<ReviewerViewModel> Reviewers { get; }
    public List<ReactionViewModel> Reactions { get; }
    public List<IssueFieldViewModel> IssueFields { get; }

    public NotificationItemViewModel(
        CabiNotification model,
        CabiAccount? account,
        LocalizationService loc,
        bool isDark = false,
        string? activeGroupBy = null,
        bool showTrayUnreadDot = false,
        bool wrapNotificationTitle = false)
    {
        Model = model;
        Account = account;
        Capabilities = account?.Capabilities ?? new CabiCapabilities();
        TrayUnreadDotVisibility = showTrayUnreadDot && model.Unread ? Visibility.Visible : Visibility.Collapsed;
        TitleTextWrapping = TextWrapping.Wrap;
        TitleMaxLines = wrapNotificationTitle ? 0 : 2;

        CleanRepoFullName = FluentIconHelper.SanitizeContainerDisplayName(model.RepoFullName);
        if (string.IsNullOrWhiteSpace(CleanRepoFullName))
        {
            CleanRepoFullName = model.RepoName;
        }

        (_subjectPathData, SubjectGlyph, SubjectIconForeground, SubjectSquircleBackground) =
            FluentIconHelper.ResolveSubjectVisual(model.SubjectType, model.State, model.SourceCategory, isDark);

        _providerPathData = FluentIconHelper.ResolveProviderPathData(model.Forge, model.SourceCategory);

        ProviderBadge = FormatProviderName(model.Forge, loc);
        (RelativeTime, RelativeTimeWithAgo) = FormatRelativeTimes(model.UpdatedAtEpochMs, loc);
        FullUpdatedTimeDisplay = FormatFullTimestamp(model.UpdatedAtEpochMs, RelativeTimeWithAgo, loc);

        RepoAndActorLine = !string.IsNullOrWhiteSpace(model.ActorLogin)
            ? $"{CleanRepoFullName} · @{model.ActorLogin}"
            : CleanRepoFullName;

        ReasonBadge = FormatReason(model.Reason, loc);
        StateBadge = FormatState(model.State, loc);
        (StateForegroundBrush, StateBackgroundBrush) = FluentIconHelper.ResolveStateVisual(model.State, isDark);

        UrgencyBadge = FormatUrgency(model.Urgency, loc);
        (UrgencyForegroundBrush, UrgencyBackgroundBrush) = FluentIconHelper.ResolveUrgencyVisual(model.Urgency, isDark);

        // Build calm pill-free typographic row metadata line (omits redundant repo when grouped by REPOSITORY)
        bool groupedByRepo = string.Equals(activeGroupBy, "REPOSITORY", StringComparison.OrdinalIgnoreCase);
        var metaParts = new List<string>(4);
        if (groupedByRepo)
        {
            if (!string.IsNullOrWhiteSpace(model.Identifier))
            {
                metaParts.Add(model.Identifier.Trim());
            }
            if (!string.IsNullOrWhiteSpace(model.ActorLogin))
            {
                metaParts.Add($"@{model.ActorLogin.Trim()}");
            }
            if (metaParts.Count == 0 && !string.IsNullOrWhiteSpace(ProviderBadge))
            {
                metaParts.Add(ProviderBadge);
            }
            if (!string.IsNullOrWhiteSpace(ReasonBadge))
            {
                metaParts.Add(ReasonBadge);
            }
        }
        else
        {
            if (!string.IsNullOrWhiteSpace(CleanRepoFullName))
            {
                metaParts.Add(CleanRepoFullName);
            }
            if (!string.IsNullOrWhiteSpace(model.ActorLogin))
            {
                metaParts.Add($"@{model.ActorLogin.Trim()}");
            }
            if (!string.IsNullOrWhiteSpace(ReasonBadge))
            {
                metaParts.Add(ReasonBadge);
            }
        }
        CompactListMetaLine = string.Join(" · ", metaParts);

        if (!string.IsNullOrWhiteSpace(model.ActorName))
        {
            ActorNameDisplay = model.ActorName;
            ActorHandleDisplay = !string.IsNullOrWhiteSpace(model.ActorLogin) ? $"@{model.ActorLogin}" : string.Empty;
            PersonPictureDisplayName = model.ActorName;
        }
        else if (!string.IsNullOrWhiteSpace(model.ActorLogin))
        {
            ActorNameDisplay = $"@{model.ActorLogin}";
            ActorHandleDisplay = string.Empty;
            PersonPictureDisplayName = model.ActorLogin;
        }
        else
        {
            ActorNameDisplay = ProviderBadge;
            ActorHandleDisplay = string.Empty;
            PersonPictureDisplayName = ProviderBadge;
        }

        if (account is not null)
        {
            string cleanHost = FluentIconHelper.SanitizeHostnameForDisplay(account.Hostname, account.Forge);
            SourceAccountDisplay = $"{ProviderBadge} · {FormatAccountHandle(account)} ({cleanHost})";
        }
        else
        {
            SourceAccountDisplay = ProviderBadge;
        }

        ReadStateSyncDescription = IsLocalWatermark
            ? loc.Get("Detail_ReadStateLocal")
            : loc.Get("Detail_ReadStateServer");

        (DoneActionLabel, _donePathData, DoneActionGlyph) = Capabilities.DoneSemantics.ToLowerInvariant() switch
        {
            "delete_remote" => (loc.Get("Action_DeleteMessage"), null, FluentIconHelper.GlyphDelete),
            "local_dismiss" => (loc.Get("Action_Dismiss"), null, FluentIconHelper.GlyphHide),
            _ => (loc.Get("Action_MarkDone"), FluentIconHelper.Archive16, string.Empty),
        };

        MarkReadLabel = loc.Get("Action_MarkRead");
        OpenInBrowserLabel = loc.Get("Action_OpenInBrowser");
        CopyLinkLabel = loc.Get("Action_CopyLink");
        ResolveLabel = loc.Get("Action_Resolve");
        UnsubscribeLabel = loc.Get("Action_Unsubscribe");

        (ChecksMicroGlyph, ChecksForegroundBrush, ChecksBackgroundBrush) =
            FluentIconHelper.ResolveChecksVisual(model.ChecksStatus, model.ChecksFailed, isDark);

        ChecksSummary = Model.ChecksTotal > 0
            ? loc.Format("Checks_SummaryFormat", Model.ChecksPassed, Model.ChecksFailed, Model.ChecksTotal)
            : FormatState(Model.ChecksStatus, loc);

        ChecksPassedInlineText = loc.Format("Checks_PassedInline", ChecksPassed);
        ChecksFailedInlineText = loc.Format("Checks_FailedInline", ChecksFailed);
        ChecksPendingInlineText = loc.Format("Checks_PendingInline", ChecksPending);
        ChecksTotalInlineText = loc.Format("Checks_TotalInline", ChecksTotal);

        // Concise 1-line Tray Flyout context
        if (Model.ChecksTotal > 0)
        {
            string checkSnippet = Model.ChecksFailed > 0
                ? loc.Format("Tray_ChecksFailed", Model.ChecksFailed, Model.ChecksPassed, Model.ChecksTotal)
                : loc.Format("Tray_ChecksPassed", Model.ChecksPassed, Model.ChecksTotal);
            TrayContextLine = string.IsNullOrWhiteSpace(ReasonBadge)
                ? checkSnippet
                : $"{ReasonBadge} · {checkSnippet}";
        }
        else if (!string.IsNullOrWhiteSpace(model.Excerpt))
        {
            TrayContextLine = model.Excerpt.Replace('\r', ' ').Replace('\n', ' ').Trim();
        }
        else if (!string.IsNullOrWhiteSpace(model.ActorLogin))
        {
            TrayContextLine = $"{ReasonBadge} · @{model.ActorLogin}";
        }
        else
        {
            TrayContextLine = ReasonBadge;
        }

        ReviewDecisionLabel = (Model.ReviewDecision ?? string.Empty).ToLowerInvariant() switch
        {
            "approved" => loc.Get("Review_Approved"),
            "changes_requested" => loc.Get("Review_ChangesRequested"),
            "review_required" => loc.Get("Review_ReviewRequired"),
            _ => string.Empty,
        };
        (ReviewDecisionGlyph, ReviewDecisionForegroundBrush, ReviewDecisionBackgroundBrush) =
            FluentIconHelper.ResolveReviewerVerdictVisual(Model.ReviewDecision, isDark);

        SubIssueSummary = Model.SubIssuesTotal is > 0
            ? loc.Format("SubIssues_Format", Model.SubIssuesCompleted ?? 0, Model.SubIssuesTotal.Value)
            : string.Empty;

        StackSummary = HasStackInfo
            ? loc.Format("StackedPr_Format", Model.StackPosition!.Value, Model.StackDepth!.Value)
            : string.Empty;

        CommentCountText = Model.CommentCount switch
        {
            1 => loc.Get("Comments_Single"),
            > 1 => loc.Format("Comments_Format", Model.CommentCount.Value),
            _ => string.Empty,
        };

        Labels = model.Labels.Select(l => new LabelBadgeViewModel(l, isDark)).ToList();
        Reviewers = model.Reviewers.Select(r => new ReviewerViewModel(r, loc, isDark)).ToList();
        Reactions = model.Reactions.Select(r => new ReactionViewModel(r)).ToList();

        string trimmedExcerpt = (model.Excerpt ?? string.Empty).Trim();
        IssueFields = model.IssueFields
            .Where(f => !IsDuplicateExcerptField(f, trimmedExcerpt))
            .Select(f => new IssueFieldViewModel(f, isDark, loc.IsCompactScript, loc))
            .ToList();
    }

    private static bool IsDuplicateExcerptField(CabiIssueField field, string trimmedExcerpt)
    {
        if (string.IsNullOrEmpty(trimmedExcerpt))
        {
            return false;
        }

        string normalizedName = (field.Name ?? string.Empty).Trim().ToLowerInvariant();
        if (normalizedName is not ("summary" or "message" or "culprit"))
        {
            return false;
        }

        return string.Equals((field.Value ?? string.Empty).Trim(), trimmedExcerpt, StringComparison.OrdinalIgnoreCase);
    }

    public static string FormatAccountHandle(CabiAccount account)
    {
        return string.Equals(account.Forge, "feed", StringComparison.OrdinalIgnoreCase)
            ? account.Login
            : $"@{account.Login}";
    }

    public static string FormatProviderName(string forge, LocalizationService? loc = null)
    {
        return forge.ToLowerInvariant() switch
        {
            "github" => "GitHub",
            "gitlab" => "GitLab",
            "gitea" => "Gitea / Forgejo",
            "bitbucket" => "Bitbucket",
            "bitbucket_dc" or "bitbucket_data_center" => "Bitbucket DC",
            "gitee" => "Gitee",
            "gitcode" => "GitCode",
            "huggingface" => "Hugging Face",
            "gerrit" => "Gerrit",
            "linear" => "Linear",
            "discourse" => "Discourse",
            "sentry" => "Sentry",
            "gotify" => "Gotify",
            "ntfy" => "ntfy",
            "feed" => loc is not null ? loc.Get("Provider_Feed") : "Feed",
            _ => forge,
        };
    }

    private static string FormatReason(string reason, LocalizationService loc)
    {
        return (reason ?? string.Empty).ToLowerInvariant() switch
        {
            "agent_session_finished" => loc.Get("Reason_AgentSessionFinished"),
            "alert" => loc.Get("Reason_Alert"),
            "approval_requested" => loc.Get("Reason_ApprovalRequested"),
            "assign" => loc.Get("Reason_Assigned"),
            "attention_requested" => loc.Get("Reason_AttentionRequested"),
            "author" => loc.Get("Reason_Author"),
            "broadcast" => loc.Get("Reason_Broadcast"),
            "ci_activity" => loc.Get("Reason_CiActivity"),
            "comment" => loc.Get("Reason_Comment"),
            "invitation" => loc.Get("Reason_Invitation"),
            "manual" => loc.Get("Reason_Manual"),
            "member_feature_requested" => loc.Get("Reason_MemberFeatureRequested"),
            "mention" => loc.Get("Reason_Mention"),
            "reply" => loc.Get("Reason_Reply"),
            "review_requested" => loc.Get("Reason_ReviewRequested"),
            "security_advisory_credit" => loc.Get("Reason_SecurityAdvisoryCredit"),
            "security_alert" => loc.Get("Reason_SecurityAlert"),
            "state_change" => loc.Get("Reason_StateChange"),
            "subscribed" => loc.Get("Reason_Subscribed"),
            "team_mention" => loc.Get("Reason_TeamMention"),
            "other" => loc.Get("Reason_Other"),
            _ => string.IsNullOrWhiteSpace(reason) ? string.Empty : reason.Replace('_', ' '),
        };
    }

    private static string FormatState(string? state, LocalizationService loc)
    {
        if (string.IsNullOrWhiteSpace(state))
        {
            return string.Empty;
        }

        return state.ToLowerInvariant() switch
        {
            "open" => loc.Get("State_Open"),
            "reopened" => loc.Get("State_Reopened"),
            "merged" => loc.Get("State_Merged"),
            "closed" => loc.Get("State_Closed"),
            "completed" => loc.Get("State_Completed"),
            "duplicate" => loc.Get("State_Duplicate"),
            "not_planned" => loc.Get("State_NotPlanned"),
            "draft" => loc.Get("State_Draft"),
            "resolved" => loc.Get("State_Resolved"),
            "unresolved" => loc.Get("State_Unresolved"),
            "answered" => loc.Get("State_Answered"),
            "outdated" => loc.Get("State_Outdated"),
            "action_required" => loc.Get("State_ActionRequired"),
            "cancelled" => loc.Get("State_Cancelled"),
            "failure" or "failed" => loc.Get("State_Failed"),
            "success" or "passing" => loc.Get("State_Passing"),
            "in_progress" => loc.Get("State_InProgress"),
            "pending" => loc.Get("State_Pending"),
            "queued" => loc.Get("State_Queued"),
            "requested" => loc.Get("State_Requested"),
            "skipped" => loc.Get("State_Skipped"),
            "stale" => loc.Get("State_Stale"),
            "timed_out" => loc.Get("State_TimedOut"),
            "waiting" => loc.Get("State_Waiting"),
            "merge_queue" => loc.Get("State_MergeQueue"),
            "unknown" => loc.Get("State_Unknown"),
            _ => CultureInfo.InvariantCulture.TextInfo.ToTitleCase(state.Replace('_', ' ')),
        };
    }

    private static string FormatUrgency(string urgency, LocalizationService loc)
    {
        return urgency.ToLowerInvariant() switch
        {
            "urgent" => loc.Get("Urgency_Urgent"),
            "high" => loc.Get("Urgency_High"),
            "low" => loc.Get("Urgency_Low"),
            _ => loc.Get("Urgency_Normal"),
        };
    }

    private static (string Compact, string WithAgo) FormatRelativeTimes(long epochMs, LocalizationService loc)
    {
        if (epochMs <= 0)
        {
            return (string.Empty, string.Empty);
        }

        DateTimeOffset dt = DateTimeOffset.FromUnixTimeMilliseconds(epochMs);
        TimeSpan delta = DateTimeOffset.UtcNow - dt;
        if (delta.TotalMinutes < 1)
        {
            string now = loc.Get("Time_Now");
            return (now, now);
        }
        if (delta.TotalMinutes < 60)
        {
            string compact = loc.Format("Time_MinutesAgo", (int)delta.TotalMinutes);
            return (compact, loc.Format("Time_RelativeAgo", compact));
        }
        if (delta.TotalHours < 24)
        {
            string compact = loc.Format("Time_HoursAgo", (int)delta.TotalHours);
            return (compact, loc.Format("Time_RelativeAgo", compact));
        }
        if (delta.TotalDays < 30)
        {
            string compact = loc.Format("Time_DaysAgo", (int)delta.TotalDays);
            return (compact, loc.Format("Time_RelativeAgo", compact));
        }

        string shortDate = FormatLocalizedDate(dt.LocalDateTime, loc.Get("Date_ShortFormat"), "m", loc.Culture);
        return (shortDate, shortDate);
    }

    private static string FormatFullTimestamp(long epochMs, string relativeWithAgo, LocalizationService loc)
    {
        if (epochMs <= 0) return relativeWithAgo;
        DateTimeOffset dt = DateTimeOffset.FromUnixTimeMilliseconds(epochMs);
        string formatted = FormatLocalizedDate(dt.LocalDateTime, loc.Get("Date_FullFormat"), "g", loc.Culture);
        TimeSpan delta = DateTimeOffset.UtcNow - dt;
        if (delta.TotalDays >= 30 || string.IsNullOrEmpty(relativeWithAgo))
        {
            return formatted;
        }
        return $"{formatted} · {relativeWithAgo}";
    }

    private static string FormatLocalizedDate(
        DateTime localTime,
        string pattern,
        string fallbackStandardFormat,
        CultureInfo culture)
    {
        if (!string.IsNullOrWhiteSpace(pattern) && !pattern.StartsWith("Date_", StringComparison.Ordinal))
        {
            try
            {
                return localTime.ToString(pattern, culture);
            }
            catch (FormatException)
            {
                // Fall through to standard localized format.
            }
        }

        return localTime.ToString(fallbackStandardFormat, culture);
    }
}

/// <summary>
/// Grouped notification collection compatible with WinUI 3 <c>CollectionViewSource</c>
/// (<c>IsSourceGrouped="True"</c>).
/// </summary>
public sealed class NotificationGroupViewModel : ObservableCollection<NotificationItemViewModel>
{
    public string Key { get; }
    public string GroupBy { get; }
    public string Title { get; }
    public string RawGroupTitle { get; }
    public string Subtitle { get; }
    public string? AccountId { get; }
    public string? Forge { get; }
    public ulong UnreadCount { get; }
    public string UnreadCountText => UnreadCount > 0 ? UnreadCount.ToString(CultureInfo.InvariantCulture) : Count.ToString(CultureInfo.InvariantCulture);
    public bool CanBulkAct =>
        string.Equals(GroupBy, "REPOSITORY", StringComparison.OrdinalIgnoreCase)
        && !string.IsNullOrWhiteSpace(AccountId);
    public Visibility BulkActionsVisibility => CanBulkAct ? Visibility.Visible : Visibility.Collapsed;
    public Visibility BulkDoneVisibility { get; }
    public string MarkGroupReadTooltip { get; }
    public string MarkGroupDoneTooltip { get; }

    public NotificationGroupViewModel(
        CabiNotificationGroup group,
        IReadOnlyDictionary<string, CabiAccount> accountsById,
        LocalizationService loc,
        bool isDark = false,
        bool wrapNotificationTitle = false)
        : base(group.Notifications.Select(n =>
            new NotificationItemViewModel(
                n,
                accountsById.TryGetValue(n.AccountId, out CabiAccount? a) ? a : null,
                loc,
                isDark,
                activeGroupBy: group.GroupBy,
                wrapNotificationTitle: wrapNotificationTitle)))
    {
        Key = group.Key;
        GroupBy = group.GroupBy;
        RawGroupTitle = group.Title;
        Title = FluentIconHelper.SanitizeContainerDisplayName(group.Title);
        if (string.IsNullOrWhiteSpace(Title))
        {
            Title = group.Title;
        }
        Subtitle = group.Subtitle ?? string.Empty;
        AccountId = group.AccountId;
        Forge = group.Forge;
        UnreadCount = group.UnreadCount;

        MarkGroupReadTooltip = loc.Get("Action_MarkGroupRead");
        MarkGroupDoneTooltip = loc.Get("Action_MarkGroupDone");

        bool supportsNonDestructiveDone = !string.IsNullOrWhiteSpace(group.AccountId)
            && accountsById.TryGetValue(group.AccountId, out CabiAccount? owner)
            && owner.Capabilities.MarkAsDone
            && !string.Equals(owner.Capabilities.DoneSemantics, "delete_remote", StringComparison.OrdinalIgnoreCase)
            && !string.Equals(owner.Capabilities.DoneSemantics, "none", StringComparison.OrdinalIgnoreCase)
            && !string.Equals(owner.Capabilities.DoneSemantics, "unsupported", StringComparison.OrdinalIgnoreCase);
        BulkDoneVisibility = CanBulkAct && supportsNonDestructiveDone ? Visibility.Visible : Visibility.Collapsed;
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
