using System.Globalization;

namespace ForgeCue.Core;

/// <summary>
/// Minimal UI-framework-independent text localization contract implemented by
/// <c>LocalizationService</c> in <c>ForgeCue.App</c> and lightweight test doubles in
/// <c>ForgeCue.Core.Tests</c>.
/// </summary>
public interface ITextLocalizer
{
    CultureInfo Culture { get; }
    bool IsCompactScript { get; }
    string Get(string key);
    string Format(string key, params object[] args);
    string GetPlural(string baseKey, ulong count, params object[] args);
}

/// <summary>
/// Pure, UI-framework-independent presentation formatting helpers shared between
/// <c>ForgeCue.App</c> and <c>ForgeCue.Core.Tests</c>.
/// </summary>
public static class InboxPresentationFormatter
{
    public const long DefaultCalendarCutoffDays = 30;

    public static string FormatAccountHandle(CabiAccount account)
    {
        ArgumentNullException.ThrowIfNull(account);
        if (!string.IsNullOrWhiteSpace(account.DisplayHandle))
        {
            return account.DisplayHandle;
        }

        return FormatAccountHandle(account.Forge, account.Login);
    }

    public static string FormatAccountHandle(string forge, string login)
    {
        return string.Equals(forge, "feed", StringComparison.OrdinalIgnoreCase)
            ? login
            : $"@{login}";
    }

    public static string FormatReviewerDisplayName(string? rawUser, string fallbackUser)
    {
        string clean = (rawUser ?? string.Empty).Trim().TrimStart('@');
        if (string.IsNullOrEmpty(clean))
        {
            return fallbackUser;
        }

        string[] parts = clean.Split(['.', '-', '_'], StringSplitOptions.RemoveEmptyEntries);
        if (parts.Length == 0)
        {
            return fallbackUser;
        }

        return string.Join(' ', parts.Select(Capitalize));
    }

    /// <summary>
    /// Formats a group header unread counter. Returns empty string when <paramref name="unreadCount"/>
    /// is zero so marking the last unread item read hides the counter instead of jumping to total count.
    /// </summary>
    public static string FormatGroupUnreadCountText(ulong unreadCount)
    {
        return unreadCount > 0 ? unreadCount.ToString(CultureInfo.InvariantCulture) : string.Empty;
    }

    public static string ClassifyCheckStatus(string? checksStatus, uint checksFailed = 0)
    {
        string st = (checksStatus ?? string.Empty).Trim().ToLowerInvariant();
        if (checksFailed > 0 || st is "failure" or "failed" or "timed_out" or "action_required" or "cancelled")
        {
            return "failure";
        }
        if (st is "success" or "passing")
        {
            return "success";
        }
        return "pending";
    }

    public static string FormatUrgency(string? urgency, Func<string, string> localizeKey)
    {
        return (urgency ?? string.Empty).Trim().ToLowerInvariant() switch
        {
            "urgent" => localizeKey("Urgency_Urgent"),
            "high" => localizeKey("Urgency_High"),
            "low" => localizeKey("Urgency_Low"),
            _ => localizeKey("Urgency_Normal"),
        };
    }

    public static string FormatSourceCategory(string? category, string fallback, Func<string, string> localizeKey)
    {
        string normalized = (category ?? string.Empty).Trim().ToLowerInvariant().Replace('-', '_');
        return normalized switch
        {
            "git_forge" => localizeKey("Category_GitForge"),
            "code_review" => localizeKey("Category_CodeReview"),
            "issue_tracker" => localizeKey("Category_IssueTracker"),
            "community" => localizeKey("Category_Community"),
            "observability" => localizeKey("Category_Observability"),
            "push_relay" => localizeKey("Category_PushRelay"),
            "feed" => localizeKey("Category_Feed"),
            _ => fallback,
        };
    }

    public static string FormatGroupDateTitle(
        string? rawDate,
        Func<string, string> localizeKey,
        CultureInfo culture,
        DateOnly? todayOverride = null,
        Func<string, string, CabiDateGroup?>? classifyDateGroup = null)
    {
        string trimmed = (rawDate ?? string.Empty).Trim();
        if (string.IsNullOrEmpty(trimmed))
        {
            return string.Empty;
        }

        DateOnly today = todayOverride ?? DateOnly.FromDateTime(DateTime.Today);
        string todayIso = today.ToString("yyyy-MM-dd", CultureInfo.InvariantCulture);

        CabiDateGroup? bucket = null;
        try
        {
            bucket = (classifyDateGroup ?? ForgeCueClient.ClassifyDateGroup)(trimmed, todayIso);
        }
        catch (DllNotFoundException)
        {
            // Fall through to pure managed fallback when native library is not loaded.
        }
        catch (EntryPointNotFoundException)
        {
            // Fall through to pure managed fallback.
        }

        if (bucket is not null)
        {
            switch (bucket.Bucket)
            {
                case "today":
                    return localizeKey("Date_Today");
                case "yesterday":
                    return localizeKey("Date_Yesterday");
                case "same_year" when bucket.Month is >= 1 and <= 12 && bucket.Day is >= 1 and <= 31:
                {
                    var dt = new DateTime(today.Year, (int)bucket.Month, (int)bucket.Day);
                    return FormatLocalizedDate(dt, localizeKey("Date_ShortFormat"), "m", culture);
                }
                case "other_year" when bucket.Year >= 1 && bucket.Month is >= 1 and <= 12 && bucket.Day is >= 1 and <= 31:
                {
                    var dt = new DateTime(bucket.Year, (int)bucket.Month, (int)bucket.Day);
                    return FormatLocalizedDate(dt, localizeKey("Date_GroupYearFormat"), "D", culture);
                }
            }
        }

        if (DateOnly.TryParseExact(trimmed, "yyyy-MM-dd", CultureInfo.InvariantCulture, DateTimeStyles.None, out DateOnly parsed))
        {
            if (parsed == today)
            {
                return localizeKey("Date_Today");
            }
            if (parsed == today.AddDays(-1))
            {
                return localizeKey("Date_Yesterday");
            }

            DateTime dt = parsed.ToDateTime(TimeOnly.MinValue);
            string patternKey = parsed.Year == today.Year ? "Date_ShortFormat" : "Date_GroupYearFormat";
            string fallbackFmt = parsed.Year == today.Year ? "m" : "D";
            return FormatLocalizedDate(dt, localizeKey(patternKey), fallbackFmt, culture);
        }

        return trimmed;
    }

    public static (string Compact, string WithAgo, bool IsCalendarDate) FormatRelativeTimes(
        long epochMs,
        long nowEpochMs,
        ITextLocalizer loc,
        long? useCalendarAfterDays = DefaultCalendarCutoffDays,
        Func<long, long, long?, CabiRelativeTime>? classifyRelativeTime = null)
    {
        if (epochMs <= 0)
        {
            return (string.Empty, string.Empty, false);
        }

        CabiRelativeTime classified = ClassifyRelativeTimeSafe(
            epochMs,
            nowEpochMs,
            useCalendarAfterDays,
            classifyRelativeTime);

        switch (classified.Bucket)
        {
            case "just_now":
            {
                string now = loc.Get("Time_Now");
                return (now, now, false);
            }
            case "minutes":
            {
                string compact = loc.Format("Time_MinutesAgo", classified.Count);
                return (compact, loc.Format("Time_RelativeAgo", compact), false);
            }
            case "hours":
            {
                string compact = loc.Format("Time_HoursAgo", classified.Count);
                return (compact, loc.Format("Time_RelativeAgo", compact), false);
            }
            case "days":
            {
                string compact = loc.Format("Time_DaysAgo", classified.Count);
                return (compact, loc.Format("Time_RelativeAgo", compact), false);
            }
            case "weeks":
            {
                string compact = loc.Format("Time_WeeksAgo", classified.Count);
                return (compact, loc.Format("Time_RelativeAgo", compact), false);
            }
            case "months":
            {
                string compact = loc.Format("Time_MonthsAgo", classified.Count);
                return (compact, loc.Format("Time_RelativeAgo", compact), false);
            }
            case "years":
            {
                string compact = loc.Format("Time_YearsAgo", classified.Count);
                return (compact, loc.Format("Time_RelativeAgo", compact), false);
            }
            default:
            {
                DateTime localDt = DateTimeOffset.FromUnixTimeMilliseconds(epochMs).LocalDateTime;
                string shortDate = FormatLocalizedDate(localDt, loc.Get("Date_ShortFormat"), "m", loc.Culture);
                return (shortDate, shortDate, true);
            }
        }
    }

    public static string FormatFullTimestamp(
        long epochMs,
        string relativeWithAgo,
        bool isCalendarDate,
        ITextLocalizer loc)
    {
        if (epochMs <= 0)
        {
            return relativeWithAgo;
        }

        DateTime localDt = DateTimeOffset.FromUnixTimeMilliseconds(epochMs).LocalDateTime;
        string formatted = FormatLocalizedDate(localDt, loc.Get("Date_FullFormat"), "g", loc.Culture);
        if (isCalendarDate || string.IsNullOrEmpty(relativeWithAgo))
        {
            return formatted;
        }

        return $"{formatted} · {relativeWithAgo}";
    }

    public static string FormatReason(string? reason, Func<string, string> localizeKey)
    {
        return (reason ?? string.Empty).ToLowerInvariant() switch
        {
            "agent_session_finished" => localizeKey("Reason_AgentSessionFinished"),
            "alert" => localizeKey("Reason_Alert"),
            "approval_requested" => localizeKey("Reason_ApprovalRequested"),
            "assign" => localizeKey("Reason_Assigned"),
            "attention_requested" => localizeKey("Reason_AttentionRequested"),
            "author" => localizeKey("Reason_Author"),
            "broadcast" => localizeKey("Reason_Broadcast"),
            "ci_activity" => localizeKey("Reason_CiActivity"),
            "comment" => localizeKey("Reason_Comment"),
            "invitation" => localizeKey("Reason_Invitation"),
            "manual" => localizeKey("Reason_Manual"),
            "member_feature_requested" => localizeKey("Reason_MemberFeatureRequested"),
            "mention" => localizeKey("Reason_Mention"),
            "reply" => localizeKey("Reason_Reply"),
            "review_requested" => localizeKey("Reason_ReviewRequested"),
            "security_advisory_credit" => localizeKey("Reason_SecurityAdvisoryCredit"),
            "security_alert" => localizeKey("Reason_SecurityAlert"),
            "state_change" => localizeKey("Reason_StateChange"),
            "subscribed" => localizeKey("Reason_Subscribed"),
            "team_mention" => localizeKey("Reason_TeamMention"),
            "other" => localizeKey("Reason_Other"),
            _ => string.IsNullOrWhiteSpace(reason) ? string.Empty : reason.Replace('_', ' '),
        };
    }

    public static string FormatState(string? state, Func<string, string> localizeKey)
    {
        if (string.IsNullOrWhiteSpace(state))
        {
            return string.Empty;
        }

        return state.ToLowerInvariant() switch
        {
            "open" => localizeKey("State_Open"),
            "reopened" => localizeKey("State_Reopened"),
            "merged" => localizeKey("State_Merged"),
            "closed" => localizeKey("State_Closed"),
            "completed" => localizeKey("State_Completed"),
            "duplicate" => localizeKey("State_Duplicate"),
            "not_planned" => localizeKey("State_NotPlanned"),
            "draft" => localizeKey("State_Draft"),
            "resolved" => localizeKey("State_Resolved"),
            "unresolved" => localizeKey("State_Unresolved"),
            "answered" => localizeKey("State_Answered"),
            "outdated" => localizeKey("State_Outdated"),
            "action_required" => localizeKey("State_ActionRequired"),
            "cancelled" => localizeKey("State_Cancelled"),
            "failure" or "failed" => localizeKey("State_Failed"),
            "success" or "passing" => localizeKey("State_Passing"),
            "in_progress" => localizeKey("State_InProgress"),
            "pending" => localizeKey("State_Pending"),
            "queued" => localizeKey("State_Queued"),
            "requested" => localizeKey("State_Requested"),
            "skipped" => localizeKey("State_Skipped"),
            "stale" => localizeKey("State_Stale"),
            "timed_out" => localizeKey("State_TimedOut"),
            "waiting" => localizeKey("State_Waiting"),
            "merge_queue" => localizeKey("State_MergeQueue"),
            "unknown" => localizeKey("State_Unknown"),
            _ => CultureInfo.InvariantCulture.TextInfo.ToTitleCase(state.Replace('_', ' ')),
        };
    }

    private static CabiRelativeTime ClassifyRelativeTimeSafe(
        long epochMs,
        long nowEpochMs,
        long? useCalendarAfterDays,
        Func<long, long, long?, CabiRelativeTime>? classifyRelativeTime)
    {
        try
        {
            return (classifyRelativeTime ?? ForgeCueClient.ClassifyRelativeTime)(
                epochMs,
                nowEpochMs,
                useCalendarAfterDays);
        }
        catch (DllNotFoundException)
        {
            return ClassifyRelativeTimeFallback(epochMs, nowEpochMs, useCalendarAfterDays);
        }
        catch (EntryPointNotFoundException)
        {
            return ClassifyRelativeTimeFallback(epochMs, nowEpochMs, useCalendarAfterDays);
        }
    }

    private static CabiRelativeTime ClassifyRelativeTimeFallback(
        long epochMs,
        long nowEpochMs,
        long? useCalendarAfterDays)
    {
        if (epochMs >= nowEpochMs)
        {
            return new CabiRelativeTime { Bucket = "just_now" };
        }

        ulong elapsedSecs = (ulong)(nowEpochMs - epochMs) / 1_000UL;
        if (elapsedSecs < 60) return new CabiRelativeTime { Bucket = "just_now" };
        ulong mins = elapsedSecs / 60;
        if (mins < 60) return new CabiRelativeTime { Bucket = "minutes", Count = mins };
        ulong hours = mins / 60;
        if (hours < 24) return new CabiRelativeTime { Bucket = "hours", Count = hours };
        ulong days = hours / 24;
        if (useCalendarAfterDays is >= 0 && days >= (ulong)useCalendarAfterDays.Value)
        {
            DateTime utc = DateTimeOffset.FromUnixTimeMilliseconds(epochMs).UtcDateTime;
            return new CabiRelativeTime
            {
                Bucket = "calendar_date",
                Year = utc.Year,
                Month = (uint)utc.Month,
                Day = (uint)utc.Day,
            };
        }
        if (days < 14) return new CabiRelativeTime { Bucket = "days", Count = days };
        ulong weeks = days / 7;
        if (weeks < 8) return new CabiRelativeTime { Bucket = "weeks", Count = weeks };
        ulong months = Math.Max(1UL, days / 30);
        if (months < 12) return new CabiRelativeTime { Bucket = "months", Count = months };
        return new CabiRelativeTime { Bucket = "years", Count = Math.Max(1UL, days / 365) };
    }

    public static string ResolveGroupTitle(
        CabiNotificationGroup group,
        IReadOnlyDictionary<string, CabiAccount> accountsById,
        IReadOnlyDictionary<string, CabiProviderDescriptor> providersById,
        Func<string, string> localizeKey,
        CultureInfo culture,
        Func<string?, string>? sanitizeContainer = null,
        DateOnly? todayOverride = null)
    {
        string mode = (group.GroupBy ?? string.Empty).Trim().ToUpperInvariant();
        switch (mode)
        {
            case "ACCOUNT":
            {
                string lookupId = !string.IsNullOrWhiteSpace(group.AccountId) ? group.AccountId : group.Title;
                if (!string.IsNullOrWhiteSpace(lookupId) &&
                    accountsById.TryGetValue(lookupId, out CabiAccount? acct))
                {
                    string providerName = providersById.TryGetValue(acct.Forge, out CabiProviderDescriptor? desc) &&
                        !string.IsNullOrWhiteSpace(desc.DisplayName)
                        ? desc.DisplayName
                        : (!string.IsNullOrWhiteSpace(group.Subtitle) ? group.Subtitle : acct.Forge);
                    return $"{providerName} · {FormatAccountHandle(acct)}";
                }
                return !string.IsNullOrWhiteSpace(group.Subtitle) ? group.Subtitle : group.Title;
            }
            case "URGENCY":
            {
                string slug = group.Key.StartsWith("urgency:", StringComparison.OrdinalIgnoreCase)
                    ? group.Key["urgency:".Length..]
                    : group.Title;
                return FormatUrgency(slug, localizeKey);
            }
            case "SOURCE_CATEGORY":
            {
                string cat = !string.IsNullOrWhiteSpace(group.SourceCategory)
                    ? group.SourceCategory
                    : (group.Key.StartsWith("category:", StringComparison.OrdinalIgnoreCase)
                        ? group.Key["category:".Length..]
                        : group.Title);
                return FormatSourceCategory(cat, group.Title, localizeKey);
            }
            case "DATE":
                return FormatGroupDateTitle(group.Title, localizeKey, culture, todayOverride);
            default:
            {
                string rawTitle = group.Title ?? string.Empty;
                string sanitized = sanitizeContainer is not null
                    ? sanitizeContainer(rawTitle)
                    : rawTitle.Trim();
                return string.IsNullOrWhiteSpace(sanitized) ? rawTitle : sanitized;
            }
        }
    }

    public static string FormatLocalizedDate(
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

    private static string Capitalize(string s)
    {
        if (string.IsNullOrEmpty(s)) return s;
        return char.ToUpperInvariant(s[0]) + s[1..];
    }
}
