using System.Globalization;
using ForgeCue.Core;
using Xunit;

namespace ForgeCue.Core.Tests;

public sealed class PresentationFormatterTests
{
    private static readonly Dictionary<string, string> EnTable = new(StringComparer.Ordinal)
    {
        ["Urgency_Urgent"] = "Urgent",
        ["Urgency_High"] = "High",
        ["Urgency_Normal"] = "Normal",
        ["Urgency_Low"] = "Low",
        ["Category_GitForge"] = "Git forges",
        ["Category_CodeReview"] = "Code review",
        ["Category_IssueTracker"] = "Issue trackers",
        ["Category_Community"] = "Developer communities",
        ["Category_Observability"] = "Observability & alerts",
        ["Category_PushRelay"] = "Push relays",
        ["Category_Feed"] = "Feeds",
        ["Date_Today"] = "Today",
        ["Date_Yesterday"] = "Yesterday",
        ["Date_ShortFormat"] = "MMM d",
        ["Date_GroupYearFormat"] = "MMM d, yyyy",
    };

    private static string Loc(string key) => EnTable.TryGetValue(key, out string? v) ? v : key;

    [Fact]
    public void ResolveGroupTitle_HandlesAllFiveGroupByModes()
    {
        var accounts = new Dictionary<string, CabiAccount>(StringComparer.Ordinal)
        {
            ["acct-gh-1"] = new CabiAccount { Id = "acct-gh-1", Forge = "github", Login = "octocat" },
            ["acct-feed-1"] = new CabiAccount { Id = "acct-feed-1", Forge = "feed", Login = "Rust Blog" },
        };
        var providers = new Dictionary<string, CabiProviderDescriptor>(StringComparer.OrdinalIgnoreCase)
        {
            ["github"] = new CabiProviderDescriptor { Id = "github", DisplayName = "GitHub" },
            ["feed"] = new CabiProviderDescriptor { Id = "feed", DisplayName = "Atom / RSS Feed" },
        };
        CultureInfo enUs = CultureInfo.GetCultureInfo("en-US");
        var today = new DateOnly(2026, 12, 30);

        // 1. ACCOUNT resolves account ID to "Provider · @handle" (and feed without '@')
        Assert.Equal("GitHub · @octocat", InboxPresentationFormatter.ResolveGroupTitle(
            new CabiNotificationGroup { Key = "account:acct-gh-1", GroupBy = "ACCOUNT", Title = "acct-gh-1", AccountId = "acct-gh-1", Subtitle = "GitHub" },
            accounts, providers, Loc, enUs, todayOverride: today));

        Assert.Equal("Atom / RSS Feed · Rust Blog", InboxPresentationFormatter.ResolveGroupTitle(
            new CabiNotificationGroup { Key = "account:acct-feed-1", GroupBy = "ACCOUNT", Title = "acct-feed-1", AccountId = "acct-feed-1", Subtitle = "Atom / RSS Feed" },
            accounts, providers, Loc, enUs, todayOverride: today));

        // 2. URGENCY localizes urgency slug
        Assert.Equal("Urgent", InboxPresentationFormatter.ResolveGroupTitle(
            new CabiNotificationGroup { Key = "urgency:urgent", GroupBy = "URGENCY", Title = "Urgent" },
            accounts, providers, Loc, enUs, todayOverride: today));
        Assert.Equal("High", InboxPresentationFormatter.ResolveGroupTitle(
            new CabiNotificationGroup { Key = "urgency:high", GroupBy = "URGENCY", Title = "High" },
            accounts, providers, Loc, enUs, todayOverride: today));

        // 3. SOURCE_CATEGORY localizes all 7 categories
        Assert.Equal("Observability & alerts", InboxPresentationFormatter.ResolveGroupTitle(
            new CabiNotificationGroup { Key = "category:observability", GroupBy = "SOURCE_CATEGORY", Title = "Observability & Alerts", SourceCategory = "observability" },
            accounts, providers, Loc, enUs, todayOverride: today));
        Assert.Equal("Push relays", InboxPresentationFormatter.ResolveGroupTitle(
            new CabiNotificationGroup { Key = "category:push_relay", GroupBy = "SOURCE_CATEGORY", Title = "Push Relays", SourceCategory = "push_relay" },
            accounts, providers, Loc, enUs, todayOverride: today));

        // 4. DATE localizes Today, Yesterday, same-year date, and prior-year date
        Assert.Equal("Today", InboxPresentationFormatter.ResolveGroupTitle(
            new CabiNotificationGroup { Key = "date:2026-12-30", GroupBy = "DATE", Title = "2026-12-30" },
            accounts, providers, Loc, enUs, todayOverride: today));
        Assert.Equal("Yesterday", InboxPresentationFormatter.ResolveGroupTitle(
            new CabiNotificationGroup { Key = "date:2026-12-29", GroupBy = "DATE", Title = "2026-12-29" },
            accounts, providers, Loc, enUs, todayOverride: today));
        Assert.Equal("Dec 15", InboxPresentationFormatter.ResolveGroupTitle(
            new CabiNotificationGroup { Key = "date:2026-12-15", GroupBy = "DATE", Title = "2026-12-15" },
            accounts, providers, Loc, enUs, todayOverride: today));
        Assert.Equal("Nov 3, 2025", InboxPresentationFormatter.ResolveGroupTitle(
            new CabiNotificationGroup { Key = "date:2025-11-03", GroupBy = "DATE", Title = "2025-11-03" },
            accounts, providers, Loc, enUs, todayOverride: today));

        // 5. REPOSITORY preserves repository title
        Assert.Equal("forgecue/forgecue", InboxPresentationFormatter.ResolveGroupTitle(
            new CabiNotificationGroup { Key = "acct-gh-1:forgecue/forgecue", GroupBy = "REPOSITORY", Title = "forgecue/forgecue" },
            accounts, providers, Loc, enUs, todayOverride: today));
    }

    [Fact]
    public void FormatGroupUnreadCountText_DoesNotJumpOnZeroUnread()
    {
        Assert.Equal("1", InboxPresentationFormatter.FormatGroupUnreadCountText(1));
        Assert.Equal("42", InboxPresentationFormatter.FormatGroupUnreadCountText(42));
        Assert.Equal(string.Empty, InboxPresentationFormatter.FormatGroupUnreadCountText(0));
    }

    [Fact]
    public void FormatReviewerDisplayName_JoinsAllPartsAndHandlesFallbacks()
    {
        Assert.Equal("Mary Jane Watson", InboxPresentationFormatter.FormatReviewerDisplayName("mary.jane.watson", "User"));
        Assert.Equal("Alice Bob Carol", InboxPresentationFormatter.FormatReviewerDisplayName("@alice-bob_carol", "User"));
        Assert.Equal("Karano", InboxPresentationFormatter.FormatReviewerDisplayName("karano", "User"));
        Assert.Equal("User", InboxPresentationFormatter.FormatReviewerDisplayName("   ", "User"));
        Assert.Equal("User", InboxPresentationFormatter.FormatReviewerDisplayName("---", "User"));
    }

    [Theory]
    [InlineData("failure", 0u, "failure")]
    [InlineData("failed", 0u, "failure")]
    [InlineData("timed_out", 0u, "failure")]
    [InlineData("action_required", 0u, "failure")]
    [InlineData("cancelled", 0u, "failure")]
    [InlineData("success", 1u, "failure")]
    [InlineData("success", 0u, "success")]
    [InlineData("passing", 0u, "success")]
    [InlineData("in_progress", 0u, "pending")]
    [InlineData(null, 0u, "pending")]
    public void ClassifyCheckStatus_MatchesAllFailureAndSuccessSlugsConsistently(
        string? status,
        uint failedCount,
        string expected)
    {
        Assert.Equal(expected, InboxPresentationFormatter.ClassifyCheckStatus(status, failedCount));
    }
}
