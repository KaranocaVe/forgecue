using System.Collections.ObjectModel;
using System.Globalization;
using ForgeCue.App.Services;
using ForgeCue.Core;
using Microsoft.UI;
using Microsoft.UI.Text;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Media;
using Windows.UI;
using Windows.UI.Text;

namespace ForgeCue.App.ViewModels;

public sealed class LabelBadgeViewModel
{
    public string Name { get; }
    public SolidColorBrush BackgroundBrush { get; }
    public SolidColorBrush ForegroundBrush { get; }

    public LabelBadgeViewModel(CabiLabel label)
    {
        Name = label.Name;
        Color baseColor = ParseHexColor(label.ColorHex);
        BackgroundBrush = new SolidColorBrush(Color.FromArgb(46, baseColor.R, baseColor.G, baseColor.B));
        ForegroundBrush = new SolidColorBrush(baseColor);
    }

    private static Color ParseHexColor(string? hex)
    {
        string clean = (hex ?? string.Empty).Trim().TrimStart('#');
        if (clean.Length == 6 &&
            byte.TryParse(clean[..2], NumberStyles.HexNumber, CultureInfo.InvariantCulture, out byte r) &&
            byte.TryParse(clean[2..4], NumberStyles.HexNumber, CultureInfo.InvariantCulture, out byte g) &&
            byte.TryParse(clean[4..6], NumberStyles.HexNumber, CultureInfo.InvariantCulture, out byte b))
        {
            return Color.FromArgb(255, r, g, b);
        }

        return Color.FromArgb(255, 0x09, 0x69, 0xDA);
    }
}

public sealed class ReviewerViewModel
{
    public string User { get; }
    public string StateLabel { get; }
    public string Glyph { get; }
    public string ThreadSummary { get; }

    public ReviewerViewModel(CabiReviewer r)
    {
        User = $"@{r.User}";
        (StateLabel, Glyph) = (r.State ?? "pending").ToLowerInvariant() switch
        {
            "approved" => ("Approved", "\uE73E"),
            "changes_requested" => ("Changes requested", "\uE7BA"),
            "commented" => ("Commented", "\uE8BD"),
            "dismissed" => ("Dismissed", "\uE711"),
            _ => ("Pending review", "\uE823"),
        };
        ThreadSummary = r.TotalThreads > 0
            ? $"{r.ResolvedThreads}/{r.TotalThreads} threads resolved"
            : string.Empty;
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

    public IssueFieldViewModel(CabiIssueField f)
    {
        Name = f.Name;
        Value = f.Value;
    }
}

/// <summary>
/// Pure presentation wrapper around <see cref="CabiNotification"/> and its owning
/// <see cref="CabiCapabilities"/>. Contains zero business/filter/capability inference logic.
/// </summary>
public sealed class NotificationItemViewModel
{
    public CabiNotification Model { get; }
    public CabiAccount? Account { get; }
    public CabiCapabilities Capabilities { get; }

    public string Id => Model.Id;
    public string CompositeKey => Model.CompositeKey;
    public string AccountId => Model.AccountId;
    public string Title => Model.Title;
    public string RepoFullName => Model.RepoFullName;
    public string Identifier => Model.Identifier ?? string.Empty;
    public bool HasIdentifier => !string.IsNullOrWhiteSpace(Model.Identifier);
    public string Excerpt => Model.Excerpt ?? string.Empty;
    public bool HasExcerpt => !string.IsNullOrWhiteSpace(Model.Excerpt);
    public bool Unread => Model.Unread;

    public Visibility UnreadVisibility => Model.Unread ? Visibility.Visible : Visibility.Collapsed;
    public FontWeight TitleFontWeight => Model.Unread ? FontWeights.SemiBold : FontWeights.Normal;
    public double RowOpacity => Model.Unread ? 1.0 : 0.78;

    public string SubjectGlyph { get; }
    public string ProviderBadge { get; }
    public string RelativeTime { get; }
    public string RepoAndTime => $"{Model.RepoFullName} · {RelativeTime}";
    public string ReasonBadge { get; }
    public string StateBadge { get; }
    public bool HasStateBadge => !string.IsNullOrEmpty(StateBadge);
    public string UrgencyBadge { get; }
    public bool IsUrgentOrHigh => Model.Urgency is "urgent" or "high";
    public Visibility UrgentBadgeVisibility => IsUrgentOrHigh ? Visibility.Visible : Visibility.Collapsed;

    public string ActorDisplay { get; }
    public bool HasActor => !string.IsNullOrWhiteSpace(ActorDisplay);
    public bool ActorIsBot => Model.ActorIsBot;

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
    public string DoneActionGlyph { get; }
    public bool SupportsResolve => Capabilities.RemoteResolve;
    public bool SupportsUnsubscribe => Capabilities.UnsubscribeThread;

    public Visibility DoneVisibility => SupportsDone ? Visibility.Visible : Visibility.Collapsed;
    public Visibility ResolveVisibility => SupportsResolve ? Visibility.Visible : Visibility.Collapsed;
    public Visibility UnsubscribeVisibility => SupportsUnsubscribe ? Visibility.Visible : Visibility.Collapsed;

    // Rich detail metrics
    public bool HasChecks => Model.ChecksTotal > 0 || !string.IsNullOrEmpty(Model.ChecksStatus);
    public double ChecksProgressValue =>
        Model.ChecksTotal > 0 ? (double)Model.ChecksPassed / Model.ChecksTotal * 100.0 : 0.0;
    public string ChecksSummary { get; }

    public bool HasReviewers => Model.Reviewers.Count > 0 || !string.IsNullOrEmpty(Model.ReviewDecision);
    public string ReviewDecisionLabel { get; }

    public bool HasLabels => Model.Labels.Count > 0;
    public bool HasReactions => Model.Reactions.Count > 0;
    public bool HasIssueFields => Model.IssueFields.Count > 0 || !string.IsNullOrEmpty(Model.IssueStatusName) || !string.IsNullOrEmpty(Model.MilestoneTitle);
    public bool HasSubIssues => Model.SubIssuesTotal is > 0;
    public double SubIssueProgressValue =>
        Model.SubIssuesTotal is > 0 ? (double)(Model.SubIssuesCompleted ?? 0) / Model.SubIssuesTotal.Value * 100.0 : 0.0;
    public string SubIssueSummary =>
        Model.SubIssuesTotal is > 0 ? $"{Model.SubIssuesCompleted ?? 0} of {Model.SubIssuesTotal.Value} sub-issues completed" : string.Empty;

    public bool HasStackInfo => Model.IsStacked && Model.StackPosition is > 0 && Model.StackDepth is > 0;
    public string StackSummary => HasStackInfo ? $"Stacked PR {Model.StackPosition}/{Model.StackDepth}" : string.Empty;
    public string CommentCountText => Model.CommentCount is > 0 ? $"{Model.CommentCount.Value} comments" : string.Empty;

    public List<LabelBadgeViewModel> Labels { get; }
    public List<ReviewerViewModel> Reviewers { get; }
    public List<ReactionViewModel> Reactions { get; }
    public List<IssueFieldViewModel> IssueFields { get; }

    public NotificationItemViewModel(
        CabiNotification model,
        CabiAccount? account,
        LocalizationService loc)
    {
        Model = model;
        Account = account;
        Capabilities = account?.Capabilities ?? new CabiCapabilities();

        SubjectGlyph = ResolveSubjectGlyph(model.SubjectType, model.SourceCategory);
        ProviderBadge = FormatProviderName(model.Forge);
        RelativeTime = FormatRelativeTime(model.UpdatedAtEpochMs);
        ReasonBadge = FormatReason(model.Reason);
        StateBadge = FormatState(model.State);
        UrgencyBadge = FormatUrgency(model.Urgency);

        ActorDisplay = !string.IsNullOrWhiteSpace(model.ActorName)
            ? $"{model.ActorName} (@{model.ActorLogin})"
            : !string.IsNullOrWhiteSpace(model.ActorLogin)
                ? $"@{model.ActorLogin}"
                : string.Empty;

        (DoneActionLabel, DoneActionGlyph) = Capabilities.DoneSemantics.ToLowerInvariant() switch
        {
            "delete_remote" => (loc.Get("Action_DeleteMessage"), "\uE74D"),
            "local_dismiss" => (loc.Get("Action_Dismiss"), "\uE711"),
            _ => (loc.Get("Action_MarkDone"), "\uE930"),
        };

        ChecksSummary = Model.ChecksTotal > 0
            ? $"{Model.ChecksPassed} passed · {Model.ChecksFailed} failed · {Model.ChecksTotal} total"
            : (Model.ChecksStatus ?? string.Empty);

        ReviewDecisionLabel = (Model.ReviewDecision ?? string.Empty).ToLowerInvariant() switch
        {
            "approved" => "Approved",
            "changes_requested" => "Changes requested",
            "review_required" => "Review required",
            _ => string.Empty,
        };

        Labels = model.Labels.Select(l => new LabelBadgeViewModel(l)).ToList();
        Reviewers = model.Reviewers.Select(r => new ReviewerViewModel(r)).ToList();
        Reactions = model.Reactions.Select(r => new ReactionViewModel(r)).ToList();
        IssueFields = model.IssueFields.Select(f => new IssueFieldViewModel(f)).ToList();
    }

    public static string ResolveSubjectGlyph(string subjectType, string sourceCategory)
    {
        return subjectType.ToLowerInvariant() switch
        {
            "pullrequest" or "pull_request" or "mergerequest" or "merge_request" => "\uE8AB",
            "issue" => "\uE946",
            "discussion" => "\uE8BD",
            "release" => "\uE8A5",
            "checksuite" or "check_suite" or "workflowrun" or "workflow_run" or "pipeline" => "\uE9D5",
            "securityalert" or "security_alert" or "alert" or "incident" => "\uE7BA",
            "pushmessage" or "push_message" or "message" => "\uEA8F",
            "feedentry" or "feed_entry" or "article" => "\uE7F4",
            "commit" => "\uE943",
            _ => sourceCategory.ToLowerInvariant() switch
            {
                "observability" => "\uE7BA",
                "push_relay" => "\uEA8F",
                "feed" => "\uE7F4",
                "issue_tracker" => "\uE73A",
                _ => "\uE715",
            },
        };
    }

    public static string FormatProviderName(string forge)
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
            "feed" => "Feed",
            _ => forge,
        };
    }

    private static string FormatReason(string reason)
    {
        return reason.ToLowerInvariant() switch
        {
            "review_requested" => "Review requested",
            "mention" => "Mention",
            "team_mention" => "Team mention",
            "assign" => "Assigned",
            "author" => "Author",
            "comment" => "Comment",
            "ci_activity" => "CI activity",
            "state_change" => "State change",
            "security_alert" => "Security alert",
            "alert" => "Alert",
            "subscribed" => "Subscribed",
            "approval_requested" => "Approval",
            _ => reason.Replace('_', ' '),
        };
    }

    private static string FormatState(string? state)
    {
        if (string.IsNullOrWhiteSpace(state))
        {
            return string.Empty;
        }

        return state.ToLowerInvariant() switch
        {
            "open" or "reopened" => "Open",
            "merged" => "Merged",
            "closed" or "completed" => "Closed",
            "draft" => "Draft",
            "resolved" => "Resolved",
            "failure" => "Failed",
            "success" => "Passing",
            "in_progress" => "In Progress",
            _ => CultureInfo.InvariantCulture.TextInfo.ToTitleCase(state.Replace('_', ' ')),
        };
    }

    private static string FormatUrgency(string urgency)
    {
        return urgency.ToLowerInvariant() switch
        {
            "urgent" => "Urgent",
            "high" => "High",
            "low" => "Low",
            _ => "Normal",
        };
    }

    private static string FormatRelativeTime(long epochMs)
    {
        if (epochMs <= 0)
        {
            return string.Empty;
        }

        DateTimeOffset dt = DateTimeOffset.FromUnixTimeMilliseconds(epochMs);
        TimeSpan delta = DateTimeOffset.UtcNow - dt;
        if (delta.TotalMinutes < 1) return "now";
        if (delta.TotalMinutes < 60) return $"{(int)delta.TotalMinutes}m";
        if (delta.TotalHours < 24) return $"{(int)delta.TotalHours}h";
        if (delta.TotalDays < 30) return $"{(int)delta.TotalDays}d";
        return dt.LocalDateTime.ToString("MMM d", CultureInfo.CurrentCulture);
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

    public NotificationGroupViewModel(
        CabiNotificationGroup group,
        IReadOnlyDictionary<string, CabiAccount> accountsById,
        LocalizationService loc)
        : base(group.Notifications.Select(n =>
            new NotificationItemViewModel(
                n,
                accountsById.TryGetValue(n.AccountId, out CabiAccount? a) ? a : null,
                loc)))
    {
        Key = group.Key;
        GroupBy = group.GroupBy;
        Title = group.Title;
        Subtitle = group.Subtitle ?? string.Empty;
        AccountId = group.AccountId;
        Forge = group.Forge;
        UnreadCount = group.UnreadCount;

        bool supportsNonDestructiveDone = !string.IsNullOrWhiteSpace(group.AccountId)
            && accountsById.TryGetValue(group.AccountId, out CabiAccount? owner)
            && owner.Capabilities.MarkAsDone
            && !string.Equals(owner.Capabilities.DoneSemantics, "delete_remote", StringComparison.OrdinalIgnoreCase)
            && !string.Equals(owner.Capabilities.DoneSemantics, "none", StringComparison.OrdinalIgnoreCase)
            && !string.Equals(owner.Capabilities.DoneSemantics, "unsupported", StringComparison.OrdinalIgnoreCase);
        BulkDoneVisibility = CanBulkAct && supportsNonDestructiveDone ? Visibility.Visible : Visibility.Collapsed;
    }
}
