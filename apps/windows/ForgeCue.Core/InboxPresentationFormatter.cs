using System.Globalization;

namespace ForgeCue.Core;

/// <summary>
/// Pure, UI-framework-independent presentation formatting helpers shared between
/// <c>ForgeCue.App</c> and <c>ForgeCue.Core.Tests</c>.
/// </summary>
public static class InboxPresentationFormatter
{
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
        DateOnly? todayOverride = null)
    {
        string trimmed = (rawDate ?? string.Empty).Trim();
        if (DateOnly.TryParseExact(trimmed, "yyyy-MM-dd", CultureInfo.InvariantCulture, DateTimeStyles.None, out DateOnly parsed))
        {
            DateOnly today = todayOverride ?? DateOnly.FromDateTime(DateTime.Today);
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
                    return $"{providerName} · {FormatAccountHandle(acct.Forge, acct.Login)}";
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
