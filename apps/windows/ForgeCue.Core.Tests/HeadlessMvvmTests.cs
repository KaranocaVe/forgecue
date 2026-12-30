using System.Collections.ObjectModel;
using System.Globalization;
using System.Xml.Linq;
using ForgeCue.Core;
using Xunit;

namespace ForgeCue.Core.Tests;

public sealed class HeadlessMvvmTests
{
    private sealed class DictionaryLocalizer : ITextLocalizer
    {
        private readonly Dictionary<string, string> _table;

        public CultureInfo Culture { get; }
        public bool IsCompactScript => false;

        public DictionaryLocalizer(Dictionary<string, string>? overrides = null)
        {
            Culture = CultureInfo.GetCultureInfo("en-US");
            _table = new Dictionary<string, string>(StringComparer.Ordinal)
            {
                ["Time_Now"] = "now",
                ["Time_MinutesAgo"] = "{0}m",
                ["Time_HoursAgo"] = "{0}h",
                ["Time_DaysAgo"] = "{0}d",
                ["Time_WeeksAgo"] = "{0}w",
                ["Time_MonthsAgo"] = "{0}mo",
                ["Time_YearsAgo"] = "{0}y",
                ["Time_RelativeAgo"] = "{0} ago",
                ["Date_ShortFormat"] = "MMM d",
                ["Date_FullFormat"] = "MMM d, yyyy HH:mm",
                ["Reason_ReviewRequested"] = "Review requested",
                ["Reason_Mention"] = "Mention",
                ["State_Open"] = "Open",
                ["State_Merged"] = "Merged",
                ["Urgency_Urgent"] = "Urgent",
                ["Urgency_High"] = "High",
                ["Urgency_Normal"] = "Normal",
                ["Urgency_Low"] = "Low",
                ["Detail_ReadStateServer"] = "Server-synced",
                ["Detail_ReadStateLocal"] = "Local watermark",
                ["Action_MarkDone"] = "Mark as done",
                ["Action_Dismiss"] = "Dismiss",
                ["Action_DeleteMessage"] = "Delete message",
                ["Action_MarkRead"] = "Mark as read",
                ["Action_OpenInBrowser"] = "Open in browser",
                ["Action_CopyLink"] = "Copy link",
                ["Action_Resolve"] = "Resolve",
                ["Action_Unsubscribe"] = "Unsubscribe",
                ["Checks_SummaryFormat"] = "{0} passed · {1} failed · {2} total",
                ["Checks_PassedInline"] = "{0} passed",
                ["Checks_FailedInline"] = "{0} failed",
                ["Checks_PendingInline"] = "{0} pending",
                ["Checks_TotalInline"] = "{0} total",
                ["Tray_ChecksPassed_One"] = "{0}/{1} check passed",
                ["Tray_ChecksPassed_Other"] = "{0}/{1} checks passed",
                ["Tray_ChecksFailed_One"] = "{0} check failed ({1}/{2})",
                ["Tray_ChecksFailed_Other"] = "{0} checks failed ({1}/{2})",
                ["Review_Approved"] = "Approved",
                ["Review_ChangesRequested"] = "Changes requested",
                ["Review_ReviewRequired"] = "Review required",
                ["SubIssues_Format_One"] = "{0} of {1} sub-issue completed",
                ["SubIssues_Format_Other"] = "{0} of {1} sub-issues completed",
                ["StackedPr_Format"] = "Stacked PR {0}/{1}",
                ["Comments_Count_One"] = "{0} comment",
                ["Comments_Count_Other"] = "{0} comments",
                ["Error_BadCredentials"] = "Bad credentials localized",
                ["Error_MissingScopes"] = "Missing scopes localized",
                ["Error_SsoRequired"] = "SSO required localized",
                ["Error_RateLimited"] = "Rate limited localized",
                ["Error_RateLimitedRetry"] = "Rate limited retry in {0}s",
                ["Error_Network"] = "Network error localized",
                ["Error_Timeout"] = "Timeout localized",
                ["Error_ServerError"] = "Server error localized",
                ["Error_NotFound"] = "Not found localized",
                ["Error_Validation"] = "Validation localized",
                ["Error_Storage"] = "Storage localized",
                ["Error_CredentialStore"] = "Credential store localized",
                ["Error_Config"] = "Config localized",
                ["Error_Cancelled"] = "Cancelled localized",
                ["Error_Unsupported"] = "Unsupported localized",
                ["Error_Unknown"] = "Unknown localized",
            };

            if (overrides is not null)
            {
                foreach ((string k, string v) in overrides)
                {
                    _table[k] = v;
                }
            }
        }

        public string Get(string key) => _table.TryGetValue(key, out string? v) ? v : key;

        public string Format(string key, params object[] args) =>
            string.Format(Culture, Get(key), args);

        public string GetPlural(string baseKey, ulong count, params object[] args)
        {
            string suffix = count == 1 ? "_One" : "_Other";
            string template = _table.TryGetValue(baseKey + suffix, out string? v) ? v : Get(baseKey);
            return args.Length == 0 ? template : string.Format(Culture, template, args);
        }
    }

    [Fact]
    public void NotificationItemState_ComputesEligibilityHandleTonesRelativeTimeAndInFlight()
    {
        var loc = new DictionaryLocalizer();
        long baseNow = new DateTimeOffset(2026, 12, 30, 12, 0, 0, TimeSpan.Zero).ToUnixTimeMilliseconds();
        long updated5MinAgo = baseNow - 5 * 60_000L;

        var account = new CabiAccount
        {
            Id = "gh:1",
            Forge = "github",
            Hostname = "github.com",
            Login = "octocat",
            DisplayHandle = "@octocat",
            Capabilities = new CabiCapabilities
            {
                ReadStateOwnership = "server",
                MarkAsDone = true,
                DoneSemantics = "archive_inbox",
                IsSafeForAutoDone = true,
                UnsubscribeThread = true,
            },
        };

        var notification = new CabiNotification
        {
            Id = "n-1",
            CompositeKey = "gh:1:n-1",
            AccountId = "gh:1",
            Forge = "github",
            Title = "Fix WinUI virtualization",
            RepoName = "forgecue",
            RepoFullName = "forgecue/forgecue",
            DisplayContainerName = "forgecue/forgecue",
            Identifier = "#1337",
            DisplayActorLabel = "@elena",
            ActorName = "Elena Vance",
            Unread = true,
            UpdatedAtEpochMs = updated5MinAgo,
            Reason = "review_requested",
            SubjectType = "PullRequest",
            State = "open",
            Urgency = "high",
            ChecksStatus = "failure",
            ChecksPassed = 9,
            ChecksFailed = 1,
            ChecksTotal = 10,
            ReviewDecision = "changes_requested",
            Eligibility = new CabiActionEligibility
            {
                CanMarkRead = true,
                CanMarkDone = true,
                IsDestructiveDone = false,
                IsSafeForAutoDone = true,
                DoneSemantics = "archive_inbox",
                CanResolve = false,
                CanUnsubscribe = true,
            },
            StateTone = "positive",
            UrgencyTone = "warning",
        };

        NotificationItemState state = NotificationItemState.Create(
            notification,
            account,
            loc,
            nowEpochMs: baseNow,
            activeGroupBy: "REPOSITORY",
            providerDisplayName: "GitHub",
            actionError: new CabiErrorInfo
            {
                Kind = "RATE_LIMITED",
                Message = "raw english rate limit",
                RetryAfterSecs = 45,
            });

        Assert.Equal("Fix WinUI virtualization", state.Title);
        Assert.Equal("#1337 · @elena · Review requested", state.Subtitle);
        Assert.Equal("@octocat", state.DisplayHandle);
        Assert.Equal("GitHub · @octocat (github.com)", state.SourceAccountDisplay);
        Assert.Equal("positive", state.StateTone);
        Assert.Equal("warning", state.UrgencyTone);
        Assert.Equal("5m", state.RelativeTime);
        Assert.Equal("5m ago", state.RelativeTimeWithAgo);
        Assert.True(state.CanMarkRead);
        Assert.True(state.CanMarkDone);
        Assert.False(state.CanResolve);
        Assert.True(state.CanUnsubscribe);
        Assert.Equal("Mark as done", state.DoneActionLabel);
        Assert.Equal(ErrorKindLocalization.RateLimitedKey, state.ActionErrorKey);
        Assert.Equal("Rate limited retry in 45s", state.LocalizedActionError);

        // In-flight deduplication disables all mutation gates without changing underlying eligibility
        NotificationItemState inFlight = state.WithInFlight(true);
        Assert.True(inFlight.IsInFlight);
        Assert.False(inFlight.CanMarkRead);
        Assert.False(inFlight.CanMarkDone);
        Assert.False(inFlight.CanUnsubscribe);
        Assert.True(inFlight.Eligibility.CanMarkRead);
        Assert.Same(inFlight, inFlight.WithInFlight(true));

        // 60s clock tick advances RelativeTime cleanly (and returns Changed=false when unchanged)
        (NotificationItemState sameTick, bool changedSame) = state.RefreshRelativeTime(baseNow + 10_000L, loc);
        Assert.False(changedSame);
        Assert.Same(state, sameTick);

        (NotificationItemState nextMin, bool changedNext) = state.RefreshRelativeTime(baseNow + 60_000L, loc);
        Assert.True(changedNext);
        Assert.Equal("6m", nextMin.RelativeTime);
        Assert.Equal("6m ago", nextMin.RelativeTimeWithAgo);
    }

    [Fact]
    public void NotificationItemState_ReflectsDestructiveGotifyAndLocalDismissSentrySemantics()
    {
        var loc = new DictionaryLocalizer();
        long now = DateTimeOffset.UtcNow.ToUnixTimeMilliseconds();

        var gotify = new CabiNotification
        {
            Id = "g-1",
            CompositeKey = "gotify:1:g-1",
            AccountId = "gotify:1",
            Forge = "gotify",
            Title = "Build complete",
            UpdatedAtEpochMs = now,
            Eligibility = new CabiActionEligibility
            {
                CanMarkRead = true,
                CanMarkDone = true,
                IsDestructiveDone = true,
                IsSafeForAutoDone = false,
                DoneSemantics = "delete_remote",
            },
        };

        NotificationItemState gotifyState = NotificationItemState.Create(gotify, account: null, loc, nowEpochMs: now);
        Assert.True(gotifyState.IsDestructiveDone);
        Assert.Equal("Delete message", gotifyState.DoneActionLabel);

        var sentry = new CabiNotification
        {
            Id = "s-1",
            CompositeKey = "sentry:1:s-1",
            AccountId = "sentry:1",
            Forge = "sentry",
            Title = "NullReferenceException",
            UpdatedAtEpochMs = now,
            Eligibility = new CabiActionEligibility
            {
                CanMarkRead = true,
                CanMarkDone = true,
                IsDestructiveDone = false,
                IsSafeForAutoDone = true,
                DoneSemantics = "local_dismiss",
                CanResolve = true,
            },
        };

        NotificationItemState sentryState = NotificationItemState.Create(sentry, account: null, loc, nowEpochMs: now);
        Assert.False(sentryState.IsDestructiveDone);
        Assert.True(sentryState.CanResolve);
        Assert.Equal("Dismiss", sentryState.DoneActionLabel);
    }

    private sealed class MutableItem(string key, string value)
    {
        public string Key { get; } = key;
        public string Value { get; set; } = value;
        public int UpdateCount { get; set; }
    }

    private sealed class MutableGroup(string key, string title) : ObservableCollection<MutableItem>
    {
        public string Key { get; } = key;
        public string Title { get; set; } = title;
        public int HeaderUpdateCount { get; set; }
    }

    [Fact]
    public void InboxDiffEngine_ReconcileGroups_PreservesGroupAndItemInstancesMinimally()
    {
        var groups = new ObservableCollection<MutableGroup>();
        var g1 = new MutableGroup("repo:a", "org/a");
        var itemA1 = new MutableItem("a:1", "v1");
        var itemA2 = new MutableItem("a:2", "v1");
        g1.Add(itemA1);
        g1.Add(itemA2);

        var g2 = new MutableGroup("repo:b", "org/b");
        var itemB1 = new MutableItem("b:1", "v1");
        g2.Add(itemB1);

        groups.Add(g1);
        groups.Add(g2);

        int outerCollectionChanges = 0;
        int g1CollectionChanges = 0;
        groups.CollectionChanged += (_, _) => outerCollectionChanges++;
        g1.CollectionChanged += (_, _) => g1CollectionChanges++;

        // 1. Update itemA1 value in place, remove itemA2, insert itemA3, drop repo:b, add repo:c
        var desired = new (string Key, string Title, (string Key, string Val)[] Items)[]
        {
            ("repo:a", "org/a (1)", [("a:1", "v2"), ("a:3", "new")]),
            ("repo:c", "org/c", [("c:1", "fresh")]),
        };

        InboxDiffStats stats = InboxDiffEngine.ReconcileGroups(
            groups,
            desired,
            static g => g.Key,
            static d => d.Key,
            static g => g,
            static d => d.Items,
            d =>
            {
                var created = new MutableGroup(d.Key, d.Title);
                foreach ((string ik, string iv) in d.Items)
                {
                    created.Add(new MutableItem(ik, iv));
                }
                return created;
            },
            (existing, d) =>
            {
                if (existing.Title == d.Title) return false;
                existing.Title = d.Title;
                existing.HeaderUpdateCount++;
                return true;
            },
            static i => i.Key,
            static d => d.Key,
            static d => new MutableItem(d.Key, d.Val),
            (existing, d) =>
            {
                if (existing.Value == d.Val) return false;
                existing.Value = d.Val;
                existing.UpdateCount++;
                return true;
            });

        // repo:a and itemA1 MUST be the exact same object instances!
        Assert.Equal(2, groups.Count);
        Assert.Same(g1, groups[0]);
        Assert.Same(itemA1, groups[0][0]);
        Assert.Equal("v2", itemA1.Value);
        Assert.Equal(1, itemA1.UpdateCount);
        Assert.Equal("org/a (1)", g1.Title);
        Assert.Equal(1, g1.HeaderUpdateCount);
        Assert.Equal(["a:1", "a:3"], g1.Select(static i => i.Key));
        Assert.Equal("repo:c", groups[1].Key);
        Assert.Equal(["c:1"], groups[1].Select(static i => i.Key));

        Assert.Equal(1, stats.GroupsAdded);
        Assert.Equal(1, stats.GroupsRemoved);
        Assert.Equal(0, stats.GroupsMoved);
        Assert.Equal(1, stats.GroupsUpdated);
        Assert.Equal(2, stats.ItemsAdded); // a:3 + c:1
        Assert.Equal(2, stats.ItemsRemoved); // a:2 + b:1
        Assert.Equal(1, stats.ItemsUpdated); // a:1
        Assert.Equal(2, outerCollectionChanges); // remove repo:b, insert repo:c
        Assert.Equal(2, g1CollectionChanges); // remove a:2, insert a:3

        // 2. Identical second pass must produce ZERO changes and ZERO collection notifications
        outerCollectionChanges = 0;
        g1CollectionChanges = 0;
        InboxDiffStats noop = InboxDiffEngine.ReconcileGroups(
            groups,
            desired,
            static g => g.Key,
            static d => d.Key,
            static g => g,
            static d => d.Items,
            d => new MutableGroup(d.Key, d.Title),
            (existing, d) => existing.Title != d.Title,
            static i => i.Key,
            static d => d.Key,
            static d => new MutableItem(d.Key, d.Val),
            (existing, d) => existing.Value != d.Val);

        Assert.False(noop.HasStructuralChange);
        Assert.Equal(0, noop.GroupsUpdated);
        Assert.Equal(0, noop.ItemsUpdated);
        Assert.Equal(0, outerCollectionChanges);
        Assert.Equal(0, g1CollectionChanges);

        // 3. Reordering existing groups & items preserves every existing instance
        MutableGroup groupC = groups[1];
        MutableItem itemA3 = g1[1];
        var reordered = new (string Key, string Title, (string Key, string Val)[] Items)[]
        {
            ("repo:c", "org/c", [("c:1", "fresh")]),
            ("repo:a", "org/a (1)", [("a:3", "new"), ("a:1", "v2")]),
        };
        InboxDiffStats reorderStats = InboxDiffEngine.ReconcileGroups(
            groups,
            reordered,
            static g => g.Key,
            static d => d.Key,
            static g => g,
            static d => d.Items,
            d => new MutableGroup(d.Key, d.Title),
            (existing, d) => existing.Title != d.Title,
            static i => i.Key,
            static d => d.Key,
            static d => new MutableItem(d.Key, d.Val),
            (existing, d) => existing.Value != d.Val);

        Assert.Same(groupC, groups[0]);
        Assert.Same(g1, groups[1]);
        Assert.Same(itemA3, g1[0]);
        Assert.Same(itemA1, g1[1]);
        Assert.Equal(1, reorderStats.GroupsMoved);
        Assert.Equal(1, reorderStats.ItemsMoved);
    }

    [Theory]
    [InlineData("bad_credentials", false, null, "Error_BadCredentials")]
    [InlineData("BAD_CREDENTIALS", false, null, "Error_BadCredentials")]
    [InlineData("missing_scopes", false, null, "Error_MissingScopes")]
    [InlineData("sso_required", false, null, "Error_SsoRequired")]
    [InlineData("action_forbidden", true, null, "Error_SsoRequired")]
    [InlineData("ip_allowlist", false, null, "Error_IpAllowlist")]
    [InlineData("action_forbidden", false, null, "Error_ActionForbidden")]
    [InlineData("rate_limited", false, null, "Error_RateLimited")]
    [InlineData("network", false, null, "Error_Network")]
    [InlineData("network", false, (ushort)503, "Error_ServerError")]
    [InlineData("offline", false, null, "Error_Offline")]
    [InlineData("timeout", false, null, "Error_Timeout")]
    [InlineData("server_error", false, null, "Error_ServerError")]
    [InlineData("not_found", false, null, "Error_NotFound")]
    [InlineData("validation", false, null, "Error_Validation")]
    [InlineData("invalid_input", false, null, "Error_Validation")]
    [InlineData("storage", false, null, "Error_Storage")]
    [InlineData("persistence", false, null, "Error_Storage")]
    [InlineData("credential_store", false, null, "Error_CredentialStore")]
    [InlineData("credential_store_unavailable", false, null, "Error_CredentialStore")]
    [InlineData("config", false, null, "Error_Config")]
    [InlineData("config_invalid", false, null, "Error_Config")]
    [InlineData("config_read_only", false, null, "Error_ConfigReadOnly")]
    [InlineData("not_running", false, null, "Error_NotRunning")]
    [InlineData("cancelled", false, null, "Error_Cancelled")]
    [InlineData("unsupported", false, null, "Error_Unsupported")]
    [InlineData("unsupported_capability", false, null, "Error_Unsupported")]
    [InlineData("unknown", false, null, "Error_Unknown")]
    [InlineData("some_future_slug", false, null, "Error_Unknown")]
    public void ErrorKindLocalization_MapsAllSlugsToCanonicalResourceKeys(
        string slug,
        bool ssoRequired,
        ushort? httpStatus,
        string expectedKey)
    {
        Assert.Equal(expectedKey, ErrorKindLocalization.ResolveResourceKey(slug, ssoRequired, httpStatus));
    }

    [Fact]
    public void ErrorKindLocalization_FormatsStructuredExceptionsAndAll12LocalesContainEveryKey()
    {
        var loc = new DictionaryLocalizer();

        var rateLimitEx = new ForgeCueException("core", "RATE_LIMITED", "raw english", httpStatus: 429, retryAfterSecs: 30);
        Assert.Equal("Rate limited retry in 30s", ErrorKindLocalization.FormatLocalizedException(rateLimitEx, loc.Get, loc.Format));

        var ssoEx = new ForgeCueException("core", "ACTION_FORBIDDEN", "raw english", httpStatus: 403, ssoRequired: true);
        Assert.Equal("SSO required localized", ErrorKindLocalization.FormatLocalizedException(ssoEx, loc.Get, loc.Format));

        Assert.Equal("Cancelled localized", ErrorKindLocalization.FormatLocalizedException(new OperationCanceledException(), loc.Get, loc.Format));
        Assert.Equal("Unknown localized", ErrorKindLocalization.FormatLocalizedException(new InvalidOperationException("internal"), loc.Get, loc.Format));

        // Verify all 12 Windows .resw catalogs contain every ErrorKind, Confirm_MarkAllDone, and Time key
        DirectoryInfo? dir = new DirectoryInfo(AppContext.BaseDirectory);
        string? stringsRoot = null;
        while (dir is not null)
        {
            string candidate = Path.Combine(dir.FullName, "ForgeCue.App", "Strings");
            if (Directory.Exists(candidate))
            {
                stringsRoot = candidate;
                break;
            }
            dir = dir.Parent;
        }
        Assert.NotNull(stringsRoot);

        string[] requiredKeys =
        [
            .. ErrorKindLocalization.AllResourceKeys,
            "Confirm_MarkAllDoneTitle",
            "Confirm_MarkAllDoneBody",
            "Time_WeeksAgo",
            "Time_MonthsAgo",
            "Time_YearsAgo",
        ];

        string[] locales =
        [
            "en-US", "zh-Hans", "zh-Hant", "ja-JP", "ko-KR", "de-DE",
            "fr-FR", "es-ES", "pt-BR", "ru-RU", "it-IT", "pl-PL",
        ];

        foreach (string locale in locales)
        {
            string reswPath = Path.Combine(stringsRoot!, locale, "Resources.resw");
            XDocument doc = XDocument.Load(reswPath);
            Dictionary<string, string> map = doc.Root!
                .Elements("data")
                .ToDictionary(
                    static d => d.Attribute("name")!.Value,
                    static d => d.Element("value")!.Value,
                    StringComparer.Ordinal);

            foreach (string key in requiredKeys)
            {
                Assert.True(map.TryGetValue(key, out string? val) && !string.IsNullOrWhiteSpace(val),
                    $"Locale {locale} missing or empty required key '{key}'");
            }
        }
    }
}
