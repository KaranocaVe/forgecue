namespace ForgeCue.Core;

/// <summary>
/// Pure, XAML-free headless MVVM state projection for a single notification row &amp; detail view.
/// Delegates eligibility, display handles, semantic tones, and relative-time bucketing to
/// Rust Core Bridge 0.8.0 and is 100% unit-testable in <c>ForgeCue.Core.Tests</c>.
/// </summary>
public sealed record NotificationItemState
{
    public required CabiNotification Model { get; init; }
    public CabiAccount? Account { get; init; }
    public required CabiActionEligibility Eligibility { get; init; }

    public string Id => Model.Id;
    public string CompositeKey => !string.IsNullOrWhiteSpace(Model.CompositeKey)
        ? Model.CompositeKey
        : $"{Model.AccountId}:{Model.Id}";
    public string AccountId => Model.AccountId;
    public string Title => Model.Title;
    public string Subtitle => CompactListMetaLine;
    public string RepoFullName => Model.RepoFullName;
    public string CleanRepoFullName { get; init; } = string.Empty;
    public string Identifier => Model.Identifier ?? string.Empty;
    public bool HasIdentifier => !string.IsNullOrWhiteSpace(Model.Identifier);
    public string Excerpt => Model.Excerpt ?? string.Empty;
    public bool HasExcerpt => !string.IsNullOrWhiteSpace(Model.Excerpt);
    public bool Unread => Model.Unread;

    public string DisplayHandle { get; init; } = string.Empty;
    public string StateTone { get; init; } = "neutral";
    public string UrgencyTone { get; init; } = "neutral";
    public string ChecksTone { get; init; } = "neutral";
    public string ReviewDecisionTone { get; init; } = "neutral";

    public string ProviderBadge { get; init; } = string.Empty;
    public string RelativeTime { get; init; } = string.Empty;
    public string RelativeTimeWithAgo { get; init; } = string.Empty;
    public string FullUpdatedTimeDisplay { get; init; } = string.Empty;
    public string RepoAndActorLine { get; init; } = string.Empty;
    public string CompactListMetaLine { get; init; } = string.Empty;
    public string TrayContextLine { get; init; } = string.Empty;
    public string CleanContainerAndProvider => $"{CleanRepoFullName} · {ProviderBadge}";
    public string ReasonBadge { get; init; } = string.Empty;
    public string StateBadge { get; init; } = string.Empty;
    public bool HasStateBadge => !string.IsNullOrEmpty(StateBadge);
    public string UrgencyBadge { get; init; } = string.Empty;
    public bool IsUrgentOrHigh => Model.Urgency is "urgent" or "high";

    public string ActorNameDisplay { get; init; } = string.Empty;
    public string ActorHandleDisplay { get; init; } = string.Empty;
    public bool HasActorHandle => !string.IsNullOrWhiteSpace(ActorHandleDisplay);
    public string PersonPictureDisplayName { get; init; } = string.Empty;
    public bool ActorIsBot => Model.ActorIsBot;

    public string SourceAccountDisplay { get; init; } = string.Empty;
    public bool IsLocalWatermark { get; init; }
    public string ReadStateSyncDescription { get; init; } = string.Empty;

    // Canonical Bridge 0.8.0 eligibility + in-flight mutation deduplication
    public bool IsInFlight { get; init; }
    public string DoneSemantics => Eligibility.DoneSemantics;
    public bool SupportsDone => Eligibility.CanMarkDone;
    public bool IsDestructiveDone => Eligibility.IsDestructiveDone;
    public bool IsSafeForAutoDone => Eligibility.IsSafeForAutoDone;
    public bool SupportsResolve => Eligibility.CanResolve;
    public bool SupportsUnsubscribe => Eligibility.CanUnsubscribe;

    public bool CanMarkRead => Eligibility.CanMarkRead && !IsInFlight;
    public bool CanMarkDone => Eligibility.CanMarkDone && !IsInFlight;
    public bool CanResolve => Eligibility.CanResolve && !IsInFlight;
    public bool CanUnsubscribe => Eligibility.CanUnsubscribe && !IsInFlight;

    public string DoneActionLabel { get; init; } = string.Empty;
    public string MarkReadLabel { get; init; } = string.Empty;
    public string OpenInBrowserLabel { get; init; } = string.Empty;
    public string CopyLinkLabel { get; init; } = string.Empty;
    public string ResolveLabel { get; init; } = string.Empty;
    public string UnsubscribeLabel { get; init; } = string.Empty;

    public bool HasChecks => Model.ChecksTotal > 0 || !string.IsNullOrEmpty(Model.ChecksStatus);
    public string ChecksStatusBucket { get; init; } = "pending";
    public string ChecksMicroText => Model.ChecksTotal > 0 ? $"{Model.ChecksPassed}/{Model.ChecksTotal}" : string.Empty;
    public double ChecksProgressValue =>
        Model.ChecksTotal > 0 ? (double)Model.ChecksPassed / Model.ChecksTotal * 100.0 : 0.0;
    public string ChecksSummary { get; init; } = string.Empty;
    public string ChecksPassedInlineText { get; init; } = string.Empty;
    public string ChecksFailedInlineText { get; init; } = string.Empty;
    public string ChecksPendingInlineText { get; init; } = string.Empty;
    public string ChecksTotalInlineText { get; init; } = string.Empty;
    public uint ChecksPassed => Model.ChecksPassed;
    public uint ChecksFailed => Model.ChecksFailed;
    public uint ChecksPending => Model.ChecksTotal >= Model.ChecksPassed + Model.ChecksFailed
        ? Model.ChecksTotal - Model.ChecksPassed - Model.ChecksFailed
        : 0U;
    public uint ChecksTotal => Model.ChecksTotal;

    public bool HasReviewers => Model.Reviewers.Count > 0 || !string.IsNullOrEmpty(Model.ReviewDecision);
    public string ReviewDecisionLabel { get; init; } = string.Empty;

    public bool HasLabels => Model.Labels.Count > 0;
    public bool HasReactions => Model.Reactions.Count > 0;
    public bool HasLabelsOrReactions => HasLabels || HasReactions;

    public bool HasSubIssues => Model.SubIssuesTotal is > 0;
    public double SubIssueProgressValue =>
        Model.SubIssuesTotal is > 0 ? (double)(Model.SubIssuesCompleted ?? 0) / Model.SubIssuesTotal.Value * 100.0 : 0.0;
    public string SubIssueSummary { get; init; } = string.Empty;

    public bool HasStackInfo => Model.IsStacked && Model.StackPosition is > 0 && Model.StackDepth is > 0;
    public string StackSummary { get; init; } = string.Empty;
    public string CommentCountText { get; init; } = string.Empty;

    public bool WrapNotificationTitle { get; init; }
    public bool ShowTrayUnreadDot { get; init; }

    public string? ActionErrorKey { get; init; }
    public string? LocalizedActionError { get; init; }

    public static NotificationItemState Create(
        CabiNotification model,
        CabiAccount? account,
        ITextLocalizer loc,
        long? nowEpochMs = null,
        string? activeGroupBy = null,
        bool showTrayUnreadDot = false,
        bool wrapNotificationTitle = false,
        string? providerDisplayName = null,
        bool isInFlight = false,
        CabiErrorInfo? actionError = null,
        Func<string?, string>? sanitizeContainer = null,
        Func<string?, string, string>? sanitizeHost = null,
        Func<long, long, long?, CabiRelativeTime>? classifyRelativeTime = null)
    {
        ArgumentNullException.ThrowIfNull(model);
        ArgumentNullException.ThrowIfNull(loc);

        long nowMs = nowEpochMs ?? DateTimeOffset.UtcNow.ToUnixTimeMilliseconds();
        CabiActionEligibility eligibility = ResolveEligibility(model, account);
        string displayHandle = account is not null
            ? InboxPresentationFormatter.FormatAccountHandle(account)
            : string.Empty;

        string rawContainer = !string.IsNullOrWhiteSpace(model.DisplayContainerName)
            ? model.DisplayContainerName
            : (!string.IsNullOrWhiteSpace(model.RepoFullName) ? model.RepoFullName : model.RepoName);
        string cleanContainer = sanitizeContainer is not null
            ? sanitizeContainer(rawContainer)
            : rawContainer.Trim();
        if (string.IsNullOrWhiteSpace(cleanContainer))
        {
            cleanContainer = model.RepoName;
        }

        string providerBadge = !string.IsNullOrWhiteSpace(providerDisplayName)
            ? providerDisplayName
            : model.Forge;

        (string relativeCompact, string relativeWithAgo, bool isCalendarDate) =
            InboxPresentationFormatter.FormatRelativeTimes(
                model.UpdatedAtEpochMs,
                nowMs,
                loc,
                InboxPresentationFormatter.DefaultCalendarCutoffDays,
                classifyRelativeTime);
        string fullUpdatedTime = InboxPresentationFormatter.FormatFullTimestamp(
            model.UpdatedAtEpochMs,
            relativeWithAgo,
            isCalendarDate,
            loc);

        string? actorLabel = model.DisplayActorLabel;
        string repoAndActor = !string.IsNullOrWhiteSpace(actorLabel)
            ? $"{cleanContainer} · {actorLabel}"
            : cleanContainer;

        string reasonBadge = InboxPresentationFormatter.FormatReason(model.Reason, loc.Get);
        string stateBadge = InboxPresentationFormatter.FormatState(model.State, loc.Get);
        string urgencyBadge = InboxPresentationFormatter.FormatUrgency(model.Urgency, loc.Get);

        string stateTone = !string.IsNullOrWhiteSpace(model.StateTone)
            ? model.StateTone
            : ResolveSemanticToneSafe("subject_state", model.State, model.SubjectType);
        string urgencyTone = !string.IsNullOrWhiteSpace(model.UrgencyTone)
            ? model.UrgencyTone
            : ResolveSemanticToneSafe("urgency", model.Urgency, null);

        string checksStatusBucket = InboxPresentationFormatter.ClassifyCheckStatus(model.ChecksStatus, model.ChecksFailed);
        string checksTone = ResolveSemanticToneSafe("check_status", checksStatusBucket, null);
        string reviewDecisionTone = !string.IsNullOrWhiteSpace(model.ReviewDecision)
            ? ResolveSemanticToneSafe("review_decision", model.ReviewDecision, null)
            : "neutral";

        bool groupedByRepo = string.Equals(activeGroupBy, "REPOSITORY", StringComparison.OrdinalIgnoreCase);
        var metaParts = new List<string>(4);
        if (groupedByRepo)
        {
            if (!string.IsNullOrWhiteSpace(model.Identifier))
            {
                metaParts.Add(model.Identifier.Trim());
            }
            if (!string.IsNullOrWhiteSpace(actorLabel))
            {
                metaParts.Add(actorLabel);
            }
            if (metaParts.Count == 0 && !string.IsNullOrWhiteSpace(providerBadge))
            {
                metaParts.Add(providerBadge);
            }
            if (!string.IsNullOrWhiteSpace(reasonBadge))
            {
                metaParts.Add(reasonBadge);
            }
        }
        else
        {
            if (!string.IsNullOrWhiteSpace(cleanContainer))
            {
                metaParts.Add(cleanContainer);
            }
            if (!string.IsNullOrWhiteSpace(actorLabel))
            {
                metaParts.Add(actorLabel);
            }
            if (!string.IsNullOrWhiteSpace(reasonBadge))
            {
                metaParts.Add(reasonBadge);
            }
        }
        string compactMeta = string.Join(" · ", metaParts);

        string actorNameDisplay;
        string actorHandleDisplay;
        string personPictureDisplayName;
        if (!string.IsNullOrWhiteSpace(model.ActorName))
        {
            actorNameDisplay = model.ActorName;
            actorHandleDisplay = actorLabel ?? string.Empty;
            personPictureDisplayName = model.ActorName;
        }
        else if (!string.IsNullOrWhiteSpace(actorLabel))
        {
            actorNameDisplay = actorLabel;
            actorHandleDisplay = string.Empty;
            personPictureDisplayName = !string.IsNullOrWhiteSpace(model.ActorLogin) ? model.ActorLogin : actorLabel;
        }
        else
        {
            actorNameDisplay = providerBadge;
            actorHandleDisplay = string.Empty;
            personPictureDisplayName = providerBadge;
        }

        string sourceAccountDisplay;
        if (account is not null)
        {
            string cleanHost = sanitizeHost is not null
                ? sanitizeHost(account.Hostname, account.Forge)
                : account.Hostname.Trim();
            sourceAccountDisplay = $"{providerBadge} · {displayHandle} ({cleanHost})";
        }
        else
        {
            sourceAccountDisplay = providerBadge;
        }

        bool isLocalWatermark = string.Equals(
            account?.Capabilities.ReadStateOwnership,
            "local_watermark",
            StringComparison.OrdinalIgnoreCase);

        string readStateDesc = isLocalWatermark
            ? loc.Get("Detail_ReadStateLocal")
            : loc.Get("Detail_ReadStateServer");

        string doneLabel = eligibility.IsDestructiveDone
            ? loc.Get("Action_DeleteMessage")
            : string.Equals(eligibility.DoneSemantics, "local_dismiss", StringComparison.OrdinalIgnoreCase)
                ? loc.Get("Action_Dismiss")
                : loc.Get("Action_MarkDone");

        uint checksPending = model.ChecksTotal >= model.ChecksPassed + model.ChecksFailed
            ? model.ChecksTotal - model.ChecksPassed - model.ChecksFailed
            : 0U;

        string checksSummary = model.ChecksTotal > 0
            ? loc.Format("Checks_SummaryFormat", model.ChecksPassed, model.ChecksFailed, model.ChecksTotal)
            : InboxPresentationFormatter.FormatState(model.ChecksStatus, loc.Get);

        string trayContextLine;
        if (model.ChecksTotal > 0)
        {
            string checkSnippet = model.ChecksFailed > 0
                ? loc.GetPlural("Tray_ChecksFailed", model.ChecksFailed, model.ChecksFailed, model.ChecksPassed, model.ChecksTotal)
                : loc.GetPlural("Tray_ChecksPassed", model.ChecksTotal, model.ChecksPassed, model.ChecksTotal);
            trayContextLine = string.IsNullOrWhiteSpace(reasonBadge)
                ? checkSnippet
                : $"{reasonBadge} · {checkSnippet}";
        }
        else if (!string.IsNullOrWhiteSpace(model.Excerpt))
        {
            trayContextLine = model.Excerpt.Replace('\r', ' ').Replace('\n', ' ').Trim();
        }
        else if (!string.IsNullOrWhiteSpace(actorLabel))
        {
            trayContextLine = $"{reasonBadge} · {actorLabel}";
        }
        else
        {
            trayContextLine = reasonBadge;
        }

        string reviewDecisionLabel = (model.ReviewDecision ?? string.Empty).ToLowerInvariant() switch
        {
            "approved" => loc.Get("Review_Approved"),
            "changes_requested" => loc.Get("Review_ChangesRequested"),
            "review_required" => loc.Get("Review_ReviewRequired"),
            _ => string.Empty,
        };

        string subIssueSummary = model.SubIssuesTotal is > 0
            ? loc.GetPlural("SubIssues_Format", model.SubIssuesTotal.Value, model.SubIssuesCompleted ?? 0, model.SubIssuesTotal.Value)
            : string.Empty;

        bool hasStackInfo = model.IsStacked && model.StackPosition is > 0 && model.StackDepth is > 0;
        string stackSummary = hasStackInfo
            ? loc.Format("StackedPr_Format", model.StackPosition!.Value, model.StackDepth!.Value)
            : string.Empty;

        string commentCountText = model.CommentCount is > 0
            ? loc.GetPlural("Comments_Count", model.CommentCount.Value, model.CommentCount.Value)
            : string.Empty;

        string? errorKey = actionError is not null
            ? ErrorKindLocalization.ResolveResourceKey(actionError.Kind, actionError.SsoRequired, actionError.HttpStatus)
            : null;
        string? localizedError = actionError is not null
            ? ErrorKindLocalization.FormatLocalizedError(actionError, loc.Get, loc.Format)
            : null;

        return new NotificationItemState
        {
            Model = model,
            Account = account,
            Eligibility = eligibility,
            CleanRepoFullName = cleanContainer,
            DisplayHandle = displayHandle,
            StateTone = stateTone,
            UrgencyTone = urgencyTone,
            ChecksTone = checksTone,
            ReviewDecisionTone = reviewDecisionTone,
            ProviderBadge = providerBadge,
            RelativeTime = relativeCompact,
            RelativeTimeWithAgo = relativeWithAgo,
            FullUpdatedTimeDisplay = fullUpdatedTime,
            RepoAndActorLine = repoAndActor,
            CompactListMetaLine = compactMeta,
            TrayContextLine = trayContextLine,
            ReasonBadge = reasonBadge,
            StateBadge = stateBadge,
            UrgencyBadge = urgencyBadge,
            ActorNameDisplay = actorNameDisplay,
            ActorHandleDisplay = actorHandleDisplay,
            PersonPictureDisplayName = personPictureDisplayName,
            SourceAccountDisplay = sourceAccountDisplay,
            IsLocalWatermark = isLocalWatermark,
            ReadStateSyncDescription = readStateDesc,
            IsInFlight = isInFlight,
            DoneActionLabel = doneLabel,
            MarkReadLabel = loc.Get("Action_MarkRead"),
            OpenInBrowserLabel = loc.Get("Action_OpenInBrowser"),
            CopyLinkLabel = loc.Get("Action_CopyLink"),
            ResolveLabel = loc.Get("Action_Resolve"),
            UnsubscribeLabel = loc.Get("Action_Unsubscribe"),
            ChecksStatusBucket = checksStatusBucket,
            ChecksSummary = checksSummary,
            ChecksPassedInlineText = loc.Format("Checks_PassedInline", model.ChecksPassed),
            ChecksFailedInlineText = loc.Format("Checks_FailedInline", model.ChecksFailed),
            ChecksPendingInlineText = loc.Format("Checks_PendingInline", checksPending),
            ChecksTotalInlineText = loc.Format("Checks_TotalInline", model.ChecksTotal),
            ReviewDecisionLabel = reviewDecisionLabel,
            SubIssueSummary = subIssueSummary,
            StackSummary = stackSummary,
            CommentCountText = commentCountText,
            WrapNotificationTitle = wrapNotificationTitle,
            ShowTrayUnreadDot = showTrayUnreadDot,
            ActionErrorKey = errorKey,
            LocalizedActionError = localizedError,
        };
    }

    /// <summary>
    /// Recomputes only relative timestamp strings against <paramref name="nowEpochMs"/> and
    /// returns the updated state along with whether any timestamp text changed.
    /// </summary>
    public (NotificationItemState State, bool Changed) RefreshRelativeTime(
        long nowEpochMs,
        ITextLocalizer loc,
        Func<long, long, long?, CabiRelativeTime>? classifyRelativeTime = null)
    {
        (string compact, string withAgo, bool isCalendarDate) =
            InboxPresentationFormatter.FormatRelativeTimes(
                Model.UpdatedAtEpochMs,
                nowEpochMs,
                loc,
                InboxPresentationFormatter.DefaultCalendarCutoffDays,
                classifyRelativeTime);
        string full = InboxPresentationFormatter.FormatFullTimestamp(
            Model.UpdatedAtEpochMs,
            withAgo,
            isCalendarDate,
            loc);

        if (string.Equals(RelativeTime, compact, StringComparison.Ordinal) &&
            string.Equals(RelativeTimeWithAgo, withAgo, StringComparison.Ordinal) &&
            string.Equals(FullUpdatedTimeDisplay, full, StringComparison.Ordinal))
        {
            return (this, false);
        }

        return (this with
        {
            RelativeTime = compact,
            RelativeTimeWithAgo = withAgo,
            FullUpdatedTimeDisplay = full,
        }, true);
    }

    public NotificationItemState WithInFlight(bool isInFlight)
    {
        return IsInFlight == isInFlight ? this : this with { IsInFlight = isInFlight };
    }

    private static CabiActionEligibility ResolveEligibility(CabiNotification model, CabiAccount? account)
    {
        // Bridge 0.8.0 always populates `model.Eligibility`. Preserve it directly; only fall back
        // to `account.Capabilities` when a manually constructed unit-test DTO left Eligibility unset.
        CabiActionEligibility elig = model.Eligibility;
        bool appearsPopulated = elig.CanMarkRead || elig.CanMarkDone || elig.CanResolve ||
            elig.CanUnsubscribe || !string.Equals(elig.DoneSemantics, "none", StringComparison.OrdinalIgnoreCase);

        if (appearsPopulated || account is null)
        {
            return elig;
        }

        CabiCapabilities caps = account.Capabilities;
        return new CabiActionEligibility
        {
            CanMarkRead = model.Unread,
            CanMarkDone = caps.MarkAsDone && (caps.IsSafeForAutoDone || caps.IsDestructiveDone),
            IsDestructiveDone = caps.IsDestructiveDone,
            IsSafeForAutoDone = caps.IsSafeForAutoDone,
            DoneSemantics = caps.DoneSemantics,
            CanResolve = caps.RemoteResolve,
            CanUnsubscribe = caps.UnsubscribeThread,
        };
    }

    private static string ResolveSemanticToneSafe(string kind, string? value, string? subjectType)
    {
        if (string.IsNullOrWhiteSpace(value))
        {
            return "neutral";
        }

        try
        {
            return ForgeCueClient.SemanticTone(kind, value, subjectType);
        }
        catch (DllNotFoundException)
        {
            return "neutral";
        }
        catch (EntryPointNotFoundException)
        {
            return "neutral";
        }
        catch (ForgeCueException)
        {
            return "neutral";
        }
    }
}
