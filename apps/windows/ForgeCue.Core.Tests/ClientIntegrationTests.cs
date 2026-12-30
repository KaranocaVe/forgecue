using System.Globalization;
using System.Net;
using System.Net.Sockets;
using System.Text;
using System.Text.Json;
using System.Xml.Linq;
using ForgeCue.Core;
using Xunit;

namespace ForgeCue.Core.Tests;

[CollectionDefinition("CabiSerial", DisableParallelization = true)]
public sealed class CabiSerialCollectionDefinition { }

[Collection("CabiSerial")]
public sealed class ClientIntegrationTests
{
    private static ForgeCueClient CreateInMemoryClient()
    {
        return new ForgeCueClient(new CabiEngineConfig
        {
            InMemoryStorage = true,
            InMemoryCredentials = true,
            EnableBackgroundScheduler = false,
        });
    }

    [Fact]
    public void ContractVersion_And_ActiveEngineCount_Lifecycle()
    {
        Assert.Equal("0.8.0", ForgeCueClient.ContractVersion);

        ulong baseline = ForgeCueClient.ActiveEngineCount;
        using (var client = CreateInMemoryClient())
        {
            Assert.Equal(baseline + 1, ForgeCueClient.ActiveEngineCount);
            Assert.False(client.IsRunning);
        }

        Assert.Equal(baseline, ForgeCueClient.ActiveEngineCount);
    }

    [Fact]
    public async Task SyncDispose_OnRunningEngine_TriggersGracefulShutdownAndStopsEngine()
    {
        ulong baseline = ForgeCueClient.ActiveEngineCount;
        var sawStopped = new TaskCompletionSource<bool>(TaskCreationOptions.RunContinuationsAsynchronously);

        var client = CreateInMemoryClient();
        await client.StartAsync();
        Assert.True(client.IsRunning);

        using ForgeCueSubscriptionHandle sub = client.Subscribe(onEvent: ev =>
        {
            if (string.Equals(ev.Type, "engineStopped", StringComparison.Ordinal))
            {
                sawStopped.TrySetResult(true);
            }
        });

        // Synchronous Dispose() must trigger forgecue_engine_shutdown before freeing the handle.
        client.Dispose();
        client.Dispose(); // idempotent

        Task completedStop = await Task.WhenAny(sawStopped.Task, Task.Delay(TimeSpan.FromSeconds(5)));
        Assert.Same(sawStopped.Task, completedStop);
        Assert.False(client.IsRunning);
        Assert.Throws<ObjectDisposedException>(() => client.GetSnapshot());
        Assert.Equal(baseline, ForgeCueClient.ActiveEngineCount);
    }

    [Fact]
    public void StatelessHelpers_PluralCategory_ValidateShortcut_And_PlanNotificationDelivery()
    {
        // CLDR cardinal plural categories across Western, French, CJK, and Slavic rules
        Assert.Equal("one", ForgeCueClient.PluralCategory("en", 1));
        Assert.Equal("other", ForgeCueClient.PluralCategory("en", 0));
        Assert.Equal("other", ForgeCueClient.PluralCategory("en", 2));
        Assert.Equal("one", ForgeCueClient.PluralCategory("fr", 0));
        Assert.Equal("one", ForgeCueClient.PluralCategory("fr", 1));
        Assert.Equal("other", ForgeCueClient.PluralCategory("fr", 2));
        Assert.Equal("other", ForgeCueClient.PluralCategory("zh-Hans", 1));
        Assert.Equal("other", ForgeCueClient.PluralCategory("ja-JP", 1));
        Assert.Equal("other", ForgeCueClient.PluralCategory("ko-KR", 5));
        Assert.Equal("one", ForgeCueClient.PluralCategory("ru", 1));
        Assert.Equal("one", ForgeCueClient.PluralCategory("ru-RU", 21));
        Assert.Equal("few", ForgeCueClient.PluralCategory("ru", 2));
        Assert.Equal("few", ForgeCueClient.PluralCategory("ru", 24));
        Assert.Equal("many", ForgeCueClient.PluralCategory("ru", 5));
        Assert.Equal("many", ForgeCueClient.PluralCategory("ru", 11));
        Assert.Equal("many", ForgeCueClient.PluralCategory("ru", 14));
        Assert.Equal("one", ForgeCueClient.PluralCategory("pl", 1));
        Assert.Equal("few", ForgeCueClient.PluralCategory("pl-PL", 3));
        Assert.Equal("many", ForgeCueClient.PluralCategory("pl", 0));
        Assert.Equal("many", ForgeCueClient.PluralCategory("pl", 12));
        Assert.Equal("many", ForgeCueClient.PluralCategory("pl", 21));

        // Canonical shortcut validation & cross-platform macOS CommandOrControl+Control support
        CabiShortcut normalized = ForgeCueClient.ValidateShortcut("alt+shift+commandorcontrol+g");
        Assert.Equal("CommandOrControl+Shift+Alt+G", normalized.Canonical);
        Assert.True(normalized.HasCommandOrControl);
        Assert.False(normalized.HasControl);
        Assert.True(normalized.HasShift);
        Assert.True(normalized.HasAlt);
        Assert.Equal("G", normalized.Key);

        CabiShortcut macShortcut = ForgeCueClient.ValidateShortcut("CommandOrControl+Control+Shift+K");
        Assert.Equal("CommandOrControl+Control+Shift+K", macShortcut.Canonical);
        Assert.True(macShortcut.HasCommandOrControl);
        Assert.True(macShortcut.HasControl);
        Assert.True(macShortcut.HasShift);
        Assert.False(macShortcut.HasAlt);
        Assert.Equal("K", macShortcut.Key);

        ForgeCueException badShortcut = Assert.Throws<ForgeCueException>(() =>
            ForgeCueClient.ValidateShortcut("Ctrl+Shift+G"));
        Assert.Equal("invalid_input", badShortcut.Code);

        // BurstNotificationPlanner delivery planning & withdrawal
        CabiDeliveryPlan smallPlan = ForgeCueClient.PlanNotificationDelivery(new PlanNotificationDeliveryRequest
        {
            NewItems =
            [
                new CabiNotificationKey { AccountId = "acc1", NotificationId = "1" },
                new CabiNotificationKey { AccountId = "acc1", NotificationId = "2" },
            ],
        });
        Assert.Equal(["acc1:1", "acc1:2"], smallPlan.IndividualKeys);
        Assert.Null(smallPlan.Summary);
        Assert.Empty(smallPlan.NextActiveBatchKeys);

        CabiDeliveryPlan burstPlan = ForgeCueClient.PlanNotificationDelivery(new PlanNotificationDeliveryRequest
        {
            NewItems =
            [
                new CabiNotificationKey { AccountId = "acc1", NotificationId = "1" },
                new CabiNotificationKey { AccountId = "acc1", NotificationId = "2" },
                new CabiNotificationKey { AccountId = "acc1", NotificationId = "3" },
                new CabiNotificationKey { AccountId = "acc1", NotificationId = "4" },
            ],
        });
        Assert.Empty(burstPlan.IndividualKeys);
        Assert.NotNull(burstPlan.Summary);
        Assert.Equal(4UL, burstPlan.Summary!.Count);
        Assert.Equal("forgecue-batch", burstPlan.Summary.NotificationId);
        Assert.Equal(["acc1:1", "acc1:2", "acc1:3", "acc1:4"], burstPlan.NextActiveBatchKeys);

        CabiDeliveryPlan partialWithdraw = ForgeCueClient.PlanNotificationDelivery(new PlanNotificationDeliveryRequest
        {
            ActiveBatchKeys = burstPlan.NextActiveBatchKeys,
            RemovedKeys = ["acc1:1", "acc1:2"],
        });
        Assert.DoesNotContain("forgecue-batch", partialWithdraw.WithdrawIds);
        Assert.Equal(["acc1:3", "acc1:4"], partialWithdraw.NextActiveBatchKeys);

        CabiDeliveryPlan finalWithdraw = ForgeCueClient.PlanNotificationDelivery(new PlanNotificationDeliveryRequest
        {
            ActiveBatchKeys = partialWithdraw.NextActiveBatchKeys,
            RemovedKeys = ["acc1:3", "acc1:4"],
            HasRemainingUnread = true,
        });
        Assert.Contains("forgecue-batch", finalWithdraw.WithdrawIds);
        Assert.Empty(finalWithdraw.NextActiveBatchKeys);

        // HasRemainingUnread = false withdraws active batch immediately even when only a subset of keys cleared
        CabiDeliveryPlan inboxZeroWithdraw = ForgeCueClient.PlanNotificationDelivery(new PlanNotificationDeliveryRequest
        {
            ActiveBatchKeys = ["acc1:1", "acc1:2", "acc1:3", "acc1:4"],
            RemovedKeys = ["acc1:1"],
            HasRemainingUnread = false,
        });
        Assert.Contains("acc1:1", inboxZeroWithdraw.WithdrawIds);
        Assert.Contains("forgecue-batch", inboxZeroWithdraw.WithdrawIds);
        Assert.Empty(inboxZeroWithdraw.NextActiveBatchKeys);
    }

    [Fact]
    public void Contract080_StatelessPresentationHelpers_RoundtripAcrossCabi()
    {
        // 1. ParseFilterTokenList (whitespace, commas, quotes, dedupe, error handling)
        List<string> tokens = ForgeCueClient.ParseFilterTokenList(
            "ORG:Acme, repo:\"my repo\"  org:acme  author:alice");
        Assert.Equal(["org:Acme", "repo:\"my repo\"", "author:alice"], tokens);
        Assert.Empty(ForgeCueClient.ParseFilterTokenList("   ,  "));
        ForgeCueException badTokens = Assert.Throws<ForgeCueException>(() =>
            ForgeCueClient.ParseFilterTokenList("repo:\"unterminated"));
        Assert.Equal("invalid_input", badTokens.Code);

        // 2. ClassifyRelativeTime (buckets + calendar cutoff + future skew)
        long now = new DateTimeOffset(2026, 6, 20, 12, 0, 0, TimeSpan.Zero).ToUnixTimeMilliseconds();
        const long sec = 1_000L;
        const long min = 60L * sec;
        const long hour = 60L * min;
        const long day = 24L * hour;

        Assert.Equal("just_now", ForgeCueClient.ClassifyRelativeTime(now + 5 * sec, now).Bucket);
        Assert.Equal("just_now", ForgeCueClient.ClassifyRelativeTime(now - 30 * sec, now).Bucket);

        CabiRelativeTime mins = ForgeCueClient.ClassifyRelativeTime(now - 7 * min, now);
        Assert.Equal("minutes", mins.Bucket);
        Assert.Equal(7UL, mins.Count);

        CabiRelativeTime hrs = ForgeCueClient.ClassifyRelativeTime(now - 5 * hour, now);
        Assert.Equal("hours", hrs.Bucket);
        Assert.Equal(5UL, hrs.Count);

        CabiRelativeTime days = ForgeCueClient.ClassifyRelativeTime(now - 6 * day, now);
        Assert.Equal("days", days.Bucket);
        Assert.Equal(6UL, days.Count);

        CabiRelativeTime weeks = ForgeCueClient.ClassifyRelativeTime(now - 21 * day, now, useCalendarAfterDays: 30);
        Assert.Equal("weeks", weeks.Bucket);
        Assert.Equal(3UL, weeks.Count);

        CabiRelativeTime months = ForgeCueClient.ClassifyRelativeTime(now - 95 * day, now, useCalendarAfterDays: null);
        Assert.Equal("months", months.Bucket);
        Assert.Equal(3UL, months.Count);

        CabiRelativeTime years = ForgeCueClient.ClassifyRelativeTime(now - 740 * day, now, useCalendarAfterDays: null);
        Assert.Equal("years", years.Bucket);
        Assert.Equal(2UL, years.Count);

        CabiRelativeTime cal = ForgeCueClient.ClassifyRelativeTime(now - 45 * day, now, useCalendarAfterDays: 30);
        Assert.Equal("calendar_date", cal.Bucket);
        Assert.Equal(2026, cal.Year);
        Assert.Equal(5U, cal.Month);
        Assert.Equal(6U, cal.Day);

        // 3. ClassifyDateGroup
        CabiDateGroup? dgToday = ForgeCueClient.ClassifyDateGroup("2026-12-30", "2026-12-30");
        Assert.NotNull(dgToday);
        Assert.Equal("today", dgToday!.Bucket);

        CabiDateGroup? dgYest = ForgeCueClient.ClassifyDateGroup("2026-12-29", "2026-12-30");
        Assert.NotNull(dgYest);
        Assert.Equal("yesterday", dgYest!.Bucket);

        CabiDateGroup? dgSameYear = ForgeCueClient.ClassifyDateGroup("2026-11-15", "2026-12-30");
        Assert.NotNull(dgSameYear);
        Assert.Equal("same_year", dgSameYear!.Bucket);
        Assert.Equal(11U, dgSameYear.Month);
        Assert.Equal(15U, dgSameYear.Day);

        CabiDateGroup? dgOtherYear = ForgeCueClient.ClassifyDateGroup("2025-07-04", "2026-12-30");
        Assert.NotNull(dgOtherYear);
        Assert.Equal("other_year", dgOtherYear!.Bucket);
        Assert.Equal(2025, dgOtherYear.Year);
        Assert.Equal(7U, dgOtherYear.Month);
        Assert.Equal(4U, dgOtherYear.Day);

        Assert.Null(ForgeCueClient.ClassifyDateGroup("not-a-date", "2026-12-30"));

        // 4. ClassifyBatchDone
        CabiBatchDoneSummary emptyBatch = ForgeCueClient.ClassifyBatchDone([]);
        Assert.Equal(0UL, emptyBatch.EligibleCount);
        Assert.Equal("none", emptyBatch.DominantSemantics);
        Assert.False(emptyBatch.RequiresConfirmation);

        CabiBatchDoneSummary mixedBatch = ForgeCueClient.ClassifyBatchDone(
        [
            new CabiBatchDoneItem
            {
                AccountId = "gh:1",
                Eligibility = new CabiActionEligibility
                {
                    CanMarkDone = true,
                    IsSafeForAutoDone = true,
                    DoneSemantics = "archive_inbox",
                },
            },
            new CabiBatchDoneItem
            {
                AccountId = "gotify:1",
                Eligibility = new CabiActionEligibility
                {
                    CanMarkDone = true,
                    IsDestructiveDone = true,
                    DoneSemantics = "delete_remote",
                },
            },
            new CabiBatchDoneItem
            {
                AccountId = "gotify:2",
                Eligibility = new CabiActionEligibility
                {
                    CanMarkDone = true,
                    IsDestructiveDone = true,
                    DoneSemantics = "delete_remote",
                },
            },
            new CabiBatchDoneItem
            {
                AccountId = "gitlab:1",
                Eligibility = new CabiActionEligibility
                {
                    CanMarkDone = false,
                    DoneSemantics = "none",
                },
            },
        ]);
        Assert.Equal(3UL, mixedBatch.EligibleCount);
        Assert.Equal(2UL, mixedBatch.DestructiveCount);
        Assert.Equal(1UL, mixedBatch.SafeCount);
        Assert.Equal(2UL, mixedBatch.DistinctDestructiveAccounts);
        Assert.True(mixedBatch.IsMixedDestructive);
        Assert.True(mixedBatch.RequiresConfirmation);

        // 5. IsNetworkHostLabel
        Assert.True(ForgeCueClient.IsNetworkHostLabel("localhost"));
        Assert.True(ForgeCueClient.IsNetworkHostLabel("localhost:8080"));
        Assert.True(ForgeCueClient.IsNetworkHostLabel("127.0.0.1"));
        Assert.True(ForgeCueClient.IsNetworkHostLabel("127.0.0.1:54321"));
        Assert.True(ForgeCueClient.IsNetworkHostLabel("[::1]:8080"));
        Assert.True(ForgeCueClient.IsNetworkHostLabel("::1"));
        Assert.False(ForgeCueClient.IsNetworkHostLabel("github.com"));
        Assert.False(ForgeCueClient.IsNetworkHostLabel("octocat"));
        Assert.False(ForgeCueClient.IsNetworkHostLabel(null));

        // 6. AvatarPaletteIndex
        uint idx1 = ForgeCueClient.AvatarPaletteIndex("octocat", 12);
        uint idx2 = ForgeCueClient.AvatarPaletteIndex("octocat", 12);
        Assert.Equal(idx1, idx2);
        Assert.InRange(idx1, 0U, 11U);
        Assert.Equal(0U, ForgeCueClient.AvatarPaletteIndex("octocat", 0));
        Assert.Equal(0U, ForgeCueClient.AvatarPaletteIndex(null, 12));

        // 7. WcagAdjustedLabelRgb
        CabiRgb? darkAdjusted = ForgeCueClient.WcagAdjustedLabelRgb("111111", isDark: true);
        Assert.NotNull(darkAdjusted);
        Assert.True(darkAdjusted!.R > 0x40, "Expected dark-mode contrast lightening for #111111");

        CabiRgb? lightAdjusted = ForgeCueClient.WcagAdjustedLabelRgb("#eeeeee", isDark: false);
        Assert.NotNull(lightAdjusted);
        Assert.True(lightAdjusted!.R < 0xA0, "Expected light-mode contrast darkening for #eeeeee");

        Assert.Null(ForgeCueClient.WcagAdjustedLabelRgb("nothex", isDark: true));

        // 8. SemanticTone
        Assert.Equal("merged", ForgeCueClient.SemanticTone("subject_state", "merged", "PullRequest"));
        Assert.Equal("positive", ForgeCueClient.SemanticTone("subject_state", "open", "PullRequest"));
        Assert.Equal("critical", ForgeCueClient.SemanticTone("urgency", "urgent"));
        Assert.Equal("warning", ForgeCueClient.SemanticTone("urgency", "high"));
        Assert.Equal("positive", ForgeCueClient.SemanticTone("check_status", "success"));
        Assert.Equal("critical", ForgeCueClient.SemanticTone("check_status", "failure"));
        Assert.Equal("positive", ForgeCueClient.SemanticTone("review_decision", "approved"));
        Assert.Equal("critical", ForgeCueClient.SemanticTone("review_decision", "changes_requested"));

        ForgeCueException badKind = Assert.Throws<ForgeCueException>(() =>
            ForgeCueClient.SemanticTone("invalid_kind", "open"));
        Assert.Equal("invalid_input", badKind.Code);
    }

    [Fact]
    public async Task Contract080_AsyncConfigReloadImportReset_And_FacetCountsFiltered()
    {
        string tempDir = Path.Combine(Path.GetTempPath(), $"forgecue-cabi080-{Guid.NewGuid():N}");
        Directory.CreateDirectory(tempDir);
        string cfgPath = Path.Combine(tempDir, "config.json");
        string gitifyPath = Path.Combine(tempDir, "gitify.json");

        try
        {
            using var server = new LoopbackMockForgeServer();
            await using var client = new ForgeCueClient(new CabiEngineConfig
            {
                StorageDir = tempDir,
                ConfigPath = cfgPath,
                InMemoryStorage = false,
                InMemoryCredentials = true,
                EnableBackgroundScheduler = false,
            });
            await client.StartAsync();

            // Patch settings and test ReloadConfigAsync
            await client.PatchConfigAsync(new { settings = new { fetchIntervalMs = 240_000UL }, filters = new { hideBots = true } });
            ForgeCueConfigDocument reloaded = await client.ReloadConfigAsync();
            Assert.Equal(240_000UL, reloaded.Settings.FetchIntervalMs);
            Assert.True(reloaded.Filters.HideBots);

            // Test ImportGitifyConfigAsync
            await File.WriteAllTextAsync(gitifyPath, """
                {
                  "settings": {
                    "participating": true,
                    "playSound": false
                  }
                }
                """);
            List<string> warnings = await client.ImportGitifyConfigAsync(gitifyPath);
            Assert.NotNull(warnings);
            ForgeCueConfigDocument afterImport = client.GetConfig();
            Assert.True(afterImport.Settings.Participating);
            Assert.False(afterImport.Platform.PlaySound);

            // Patch settings & filters after Gitify import so ResetSettingsAsync proves
            // preferences reset while filters are preserved.
            await client.PatchConfigAsync(new { settings = new { fetchIntervalMs = 240_000UL }, filters = new { hideBots = true } });

            // Test ResetSettingsAsync (preserves filters while resetting settings)
            ForgeCueConfigDocument afterResetSettings = await client.ResetSettingsAsync();
            Assert.Equal(60_000UL, afterResetSettings.Settings.FetchIntervalMs);
            Assert.True(afterResetSettings.Filters.HideBots);

            // Test ResetConfigFileAsync (resets entire config including filters)
            ForgeCueConfigDocument afterResetFile = await client.ResetConfigFileAsync();
            Assert.False(afterResetFile.Filters.HideBots);

            // Test FacetCountsFiltered across unread and read notifications + 0.8.0 DTO fields
            CabiAccount gitlab = await client.AddAccountPatAsync(new AddAccountPatRequest
            {
                Forge = "gitlab",
                Hostname = server.BaseUrl,
                Token = "glpat-facet-filter-token",
            });
            Assert.Equal("@karano", gitlab.DisplayHandle);

            CabiAccount feed = await client.AddAccountPublicAsync(new AddAccountPublicRequest
            {
                Forge = "feed",
                Hostname = $"{server.BaseUrl}/feed.atom",
            });
            Assert.False(string.IsNullOrWhiteSpace(feed.DisplayHandle));

            await client.RefreshAsync(force: true);

            List<CabiNotification> allBefore = client.QueryNotifications();
            Assert.True(allBefore.Count >= 2);
            CabiNotification feedNotif = Assert.Single(allBefore, n => n.AccountId == feed.Id);
            Assert.True(feedNotif.Eligibility.CanMarkRead);
            Assert.True(feedNotif.Eligibility.CanMarkDone);
            Assert.Equal("local_dismiss", feedNotif.Eligibility.DoneSemantics);
            Assert.False(string.IsNullOrWhiteSpace(feedNotif.StateTone));
            Assert.False(string.IsNullOrWhiteSpace(feedNotif.UrgencyTone));

            // Enable delayNotificationState so marking read retains the item in memory with unread=false
            await client.PatchConfigAsync(new { settings = new { delayNotificationState = true } });

            // Mark the feed notification read so we have both read and unread notifications
            await client.MarkAsReadAsync(feed.Id, [feedNotif.Id]);

            CabiFacetCounts allFacets = client.GetFacetCountsFiltered(null);
            CabiFacetCounts unreadFacets = client.GetFacetCountsFiltered(true);
            CabiFacetCounts readFacets = client.GetFacetCountsFiltered(false);

            ulong allForgeTotal = allFacets.Forges.Aggregate(0UL, static (acc, e) => acc + e.Count);
            ulong unreadForgeTotal = unreadFacets.Forges.Aggregate(0UL, static (acc, e) => acc + e.Count);
            ulong readForgeTotal = readFacets.Forges.Aggregate(0UL, static (acc, e) => acc + e.Count);

            Assert.Equal(allForgeTotal, unreadForgeTotal + readForgeTotal);
            Assert.Contains(unreadFacets.Forges, f => f.Key == "gitlab" && f.Count > 0);
            Assert.DoesNotContain(unreadFacets.Forges, f => f.Key == "feed" && f.Count > 0);
            Assert.Contains(readFacets.Forges, f => f.Key == "feed" && f.Count > 0);
        }
        finally
        {
            try
            {
                if (Directory.Exists(tempDir))
                {
                    Directory.Delete(tempDir, recursive: true);
                }
            }
            catch
            {
                // Ignore temp cleanup errors.
            }
        }
    }

    [Fact]
    public void Localization_SupportedLanguages_And_ResolveLanguage()
    {
        IReadOnlyList<CabiLanguageDescriptor> languages = ForgeCueClient.SupportedLanguages;
        Assert.Equal(12, languages.Count);

        string[] expectedCodes =
        [
            "en", "zh-Hans", "zh-Hant", "ja", "ko", "de",
            "fr", "es", "pt-BR", "ru", "it", "pl",
        ];
        string[] expectedWindowsTags =
        [
            "en-US", "zh-Hans", "zh-Hant", "ja-JP", "ko-KR", "de-DE",
            "fr-FR", "es-ES", "pt-BR", "ru-RU", "it-IT", "pl-PL",
        ];

        Assert.Equal(expectedCodes, languages.Select(l => l.Code).ToArray());
        Assert.Equal(expectedWindowsTags, languages.Select(l => l.WindowsTag).ToArray());

        foreach (CabiLanguageDescriptor lang in languages)
        {
            Assert.False(string.IsNullOrWhiteSpace(lang.NativeName));
            Assert.False(string.IsNullOrWhiteSpace(lang.EnglishName));
            Assert.False(string.IsNullOrWhiteSpace(lang.PosixLocale));
            Assert.False(lang.IsRtl);
        }

        CabiLanguageDescriptor ptBr = Assert.Single(languages, l => l.Code == "pt-BR");
        Assert.Equal("Português (Brasil)", ptBr.NativeName);
        Assert.Equal("pt_BR", ptBr.PosixLocale);

        // Explicit preferences (including regional & POSIX tags)
        Assert.Equal("zh-Hant", ForgeCueClient.ResolveLanguage("zh-TW"));
        Assert.Equal("zh-Hant", ForgeCueClient.ResolveLanguage("zh_HK.UTF-8"));
        Assert.Equal("zh-Hans", ForgeCueClient.ResolveLanguage("zh-CN"));
        Assert.Equal("pt-BR", ForgeCueClient.ResolveLanguage("pt-PT"));
        Assert.Equal("ru", ForgeCueClient.ResolveLanguage("ru_RU.UTF-8"));
        Assert.Equal("ja", ForgeCueClient.ResolveLanguage("ja-JP", ["de-DE"]));
        Assert.Equal("pl", ForgeCueClient.ResolveLanguage("pl-PL"));

        // System-default resolution with ordered OS fallback locales
        Assert.Equal("zh-Hant", ForgeCueClient.ResolveLanguage(null, ["zh-TW", "en-US"]));
        Assert.Equal("pt-BR", ForgeCueClient.ResolveLanguage("system", ["pt-PT"]));
        Assert.Equal("ru", ForgeCueClient.ResolveLanguage("", ["ru_RU.UTF-8"]));
        Assert.Equal("de", ForgeCueClient.ResolveLanguage(null, ["sv-SE", "de-AT"]));
        Assert.Equal("en", ForgeCueClient.ResolveLanguage(null, ["sv-SE"]));
        Assert.Equal("en", ForgeCueClient.ResolveLanguage(null));

        // Every WindowsTag returned by Core must resolve to a valid .NET CultureInfo and matching .resw catalog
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
        var sampleTime = new DateTime(2026, 12, 26, 15, 46, 0);

        Dictionary<string, string> enEntries = LoadReswEntries(Path.Combine(stringsRoot!, "en-US", "Resources.resw"));
        Assert.DoesNotContain("Settings_About_Version", enEntries.Keys);
        Assert.Contains("Settings_About_VersionFormat", enEntries.Keys);
        Assert.Contains("Date_ShortFormat", enEntries.Keys);
        Assert.Contains("Date_FullFormat", enEntries.Keys);

        foreach (CabiLanguageDescriptor lang in languages)
        {
            CultureInfo culture = CultureInfo.GetCultureInfo(lang.WindowsTag);
            Assert.NotNull(culture);

            string reswPath = Path.Combine(stringsRoot!, lang.WindowsTag, "Resources.resw");
            Assert.True(File.Exists(reswPath), $"Missing MRT Core resource file: {reswPath}");

            Dictionary<string, string> entries = LoadReswEntries(reswPath);
            Assert.Equal(enEntries.Count, entries.Count);

            foreach (string key in enEntries.Keys)
            {
                Assert.True(entries.TryGetValue(key, out string? value) && !string.IsNullOrWhiteSpace(value),
                    $"Missing or empty key '{key}' in {lang.WindowsTag}/Resources.resw");

                if (value.Contains("{0}", StringComparison.Ordinal))
                {
                    string formatted = string.Format(culture, value, "alpha", "beta", "gamma");
                    Assert.False(string.IsNullOrWhiteSpace(formatted));
                }
            }

            string shortDate = sampleTime.ToString(entries["Date_ShortFormat"], culture);
            string groupYearDate = sampleTime.ToString(entries["Date_GroupYearFormat"], culture);
            string fullDate = sampleTime.ToString(entries["Date_FullFormat"], culture);
            Assert.False(string.IsNullOrWhiteSpace(shortDate));
            Assert.False(string.IsNullOrWhiteSpace(groupYearDate));
            Assert.False(string.IsNullOrWhiteSpace(fullDate));
        }
    }

    private static Dictionary<string, string> LoadReswEntries(string path)
    {
        XDocument doc = XDocument.Load(path);
        Assert.NotNull(doc.Root);
        var map = new Dictionary<string, string>(StringComparer.Ordinal);
        foreach (XElement data in doc.Root!.Elements("data"))
        {
            string? name = data.Attribute("name")?.Value;
            string? val = data.Element("value")?.Value;
            Assert.False(string.IsNullOrEmpty(name));
            Assert.NotNull(val);
            Assert.True(map.TryAdd(name!, val!), $"Duplicate key '{name}' in {path}");
        }
        return map;
    }

    [Fact]
    public async Task Lifecycle_Start_Running_Shutdown_And_SubscriptionDrop()
    {
        var sawStopped = new TaskCompletionSource<bool>(TaskCreationOptions.RunContinuationsAsynchronously);
        var dropped = new TaskCompletionSource<bool>(TaskCreationOptions.RunContinuationsAsynchronously);

        await using var client = CreateInMemoryClient();
        await client.StartAsync();
        Assert.True(client.IsRunning);

        using ForgeCueSubscriptionHandle sub = client.Subscribe(
            onEvent: ev =>
            {
                if (string.Equals(ev.Type, "engineStopped", StringComparison.Ordinal))
                {
                    sawStopped.TrySetResult(true);
                }
            },
            onDropped: () => dropped.TrySetResult(true));

        Assert.NotNull(sub.InitialSnapshot);
        Assert.True(sub.InitialSnapshot.ConfigStatus.Valid || !string.IsNullOrEmpty(sub.InitialSnapshot.Status));

        await client.ShutdownAsync();
        Assert.False(client.IsRunning);

        Task completedStop = await Task.WhenAny(sawStopped.Task, Task.Delay(TimeSpan.FromSeconds(5)));
        Assert.Same(sawStopped.Task, completedStop);

        sub.Dispose();
        Task completedDrop = await Task.WhenAny(dropped.Task, sub.DroppedTask, Task.Delay(TimeSpan.FromSeconds(5)));
        Assert.True(sub.IsDropped || completedDrop == dropped.Task || completedDrop == sub.DroppedTask);
    }

    [Fact]
    public async Task Providers_EnumeratesAll15WithAccurateCapabilities()
    {
        await using var client = CreateInMemoryClient();
        await client.StartAsync();

        List<CabiProviderDescriptor> providers = client.ListProviders();
        Assert.Equal(15, providers.Count);

        CabiProviderDescriptor github = Assert.Single(providers, p => p.Id == "github");
        Assert.True(github.SupportsDeviceFlow);
        Assert.Equal("archive_inbox", github.DoneSemantics);
        Assert.False(github.IsDestructiveDone);
        Assert.True(github.IsSafeForAutoDone);

        CabiProviderDescriptor gotify = Assert.Single(providers, p => p.Id == "gotify");
        Assert.Equal("delete_remote", gotify.DoneSemantics);
        Assert.True(gotify.SupportsMarkAsDone);
        Assert.True(gotify.IsDestructiveDone);
        Assert.False(gotify.IsSafeForAutoDone);

        CabiProviderDescriptor sentry = Assert.Single(providers, p => p.Id == "sentry");
        Assert.Equal("local_dismiss", sentry.DoneSemantics);
        Assert.True(sentry.SupportsRemoteResolve);
        Assert.Equal("local_watermark", sentry.ReadStateOwnership);
        Assert.False(sentry.IsDestructiveDone);
        Assert.True(sentry.IsSafeForAutoDone);

        CabiProviderDescriptor feed = Assert.Single(providers, p => p.Id == "feed");
        Assert.Equal("optional", feed.CredentialRequirement);
        Assert.Equal("local_dismiss", feed.DoneSemantics);
        Assert.False(feed.IsDestructiveDone);
        Assert.True(feed.IsSafeForAutoDone);
    }

    [Fact]
    public async Task QueryValidation_And_SearchTokenValidation_And_ConfigRoundtrip()
    {
        await using var client = CreateInMemoryClient();
        await client.StartAsync();

        // Strict query validation must fail with structured invalid_input error
        ForgeCueException ex = Assert.Throws<ForgeCueException>(() =>
            client.QueryNotifications(new CabiQueryParams
            {
                Forges = ["nonexistent_forge_xyz"],
            }));
        Assert.Equal("invalid_input", ex.Code);

        // Search token validation normalizes qualifier case
        string canonical = client.ValidateSearchToken("ORG:ForgeCue");
        Assert.Equal("org:ForgeCue", canonical);

        Assert.Throws<ForgeCueException>(() => client.ValidateSearchToken("bogus:value"));

        // Config JSON roundtrip
        string initialJson = client.GetConfigJson();
        Assert.Contains("schemaVersion", initialJson);

        ForgeCueConfigDocument cfg = client.GetConfig();
        cfg.Settings.FetchIntervalMs = 120_000;
        cfg.Ui.WrapNotificationTitle = true;
        cfg.Filters.HideBots = true;

        string updatedJson = client.UpdateConfigJson(JsonSerializer.Serialize(cfg, ForgeCueJson.WriteOptions));
        Assert.Contains("120000", updatedJson);

        ForgeCueConfigDocument reread = client.GetConfig();
        Assert.Equal(120_000UL, reread.Settings.FetchIntervalMs);
        Assert.True(reread.Ui.WrapNotificationTitle);
        Assert.True(reread.Filters.HideBots);

        CabiConfigCheckReport check = client.CheckConfigStrict();
        Assert.True(check.Valid);
        Assert.False(check.NewerSchema);
    }

    [Fact]
    public async Task Subscribe_BeforeStart_ReceivesEngineStartedEvent()
    {
        var sawStarted = new TaskCompletionSource<bool>(TaskCreationOptions.RunContinuationsAsynchronously);

        await using var client = CreateInMemoryClient();
        Assert.False(client.IsRunning);

        // Pre-start synchronous reads & subscription must succeed before StartAsync() (P1-15).
        Assert.Equal(15, client.ListProviders().Count);
        ForgeCueConfigDocument cfg = client.GetConfig();
        Assert.NotNull(cfg);

        using ForgeCueSubscriptionHandle sub = client.Subscribe(onEvent: ev =>
        {
            if (string.Equals(ev.Type, "engineStarted", StringComparison.Ordinal))
            {
                sawStarted.TrySetResult(true);
            }
        });
        Assert.NotNull(sub.InitialSnapshot);

        await client.StartAsync();
        Assert.True(client.IsRunning);

        Task completed = await Task.WhenAny(sawStarted.Task, Task.Delay(TimeSpan.FromSeconds(5)));
        Assert.Same(sawStarted.Task, completed);
    }

    [Fact]
    public async Task OpenShortcut_ConfigValidation_RequiresCanonicalCommandOrControl()
    {
        await using var client = CreateInMemoryClient();
        await client.StartAsync();

        ForgeCueConfigDocument cfg = client.GetConfig();
        cfg.Platform.OpenShortcut = "CommandOrControl+Shift+Alt+K";
        ForgeCueConfigDocument saved = client.UpdateConfig(cfg);
        Assert.Equal("CommandOrControl+Shift+Alt+K", saved.Platform.OpenShortcut);

        ForgeCueConfigDocument invalidCfg = client.GetConfig();
        invalidCfg.Platform.OpenShortcut = "Ctrl+Shift+G";
        Assert.Throws<ForgeCueException>(() => client.UpdateConfig(invalidCfg));
    }

    [Fact]
    public void StateEvent_NotificationsCleared_DeserializesCompositeKeys()
    {
        const string json = """
            {"type":"notificationsCleared","revision":42,"compositeKeys":["acc1:101","acc1:102"]}
            """;
        CabiStateEvent? ev = JsonSerializer.Deserialize<CabiStateEvent>(json, ForgeCueJson.ReadOptions);
        Assert.NotNull(ev);
        Assert.Equal("notificationsCleared", ev.Type);
        Assert.Equal(42UL, ev.Revision);
        Assert.NotNull(ev.CompositeKeys);
        Assert.Equal(["acc1:101", "acc1:102"], ev.CompositeKeys);

        const string statusJson = """
            {"type":"statusChanged","revision":43,"status":"error","isOnline":true,"isPaused":false,"globalError":{"kind":"network","message":"offline"}}
            """;
        CabiStateEvent? statusEv = JsonSerializer.Deserialize<CabiStateEvent>(statusJson, ForgeCueJson.ReadOptions);
        Assert.NotNull(statusEv);
        Assert.Equal("error", statusEv.StatusSlug);
        Assert.NotNull(statusEv.GlobalError);
        Assert.Equal("network", statusEv.GlobalError!.Kind);
        Assert.Equal("offline", statusEv.GlobalError.Message);
    }

    [Fact]
    public async Task ConfigPatchAsync_Schema_ImportGitify_LocalFilters_And_FullReset()
    {
        await using var client = CreateInMemoryClient();
        await client.StartAsync();

        // Schema JSON check
        string schemaJson = client.GetConfigSchemaJson();
        Assert.Contains("schemaVersion", schemaJson);
        Assert.Contains("properties", schemaJson);

        // RFC 7396 merge patch async preserves unrelated fields and supports explicit null reset
        string patchedJson = await client.PatchConfigJsonAsync("""{"ui":{"language":"ja","wrapNotificationTitle":true},"settings":{"fetchIntervalMs":180000}}""");
        Assert.Contains("180000", patchedJson);

        ForgeCueConfigDocument afterPatch = client.GetConfig();
        Assert.Equal("ja", afterPatch.Ui.Language);
        Assert.True(afterPatch.Ui.WrapNotificationTitle);
        Assert.Equal(180_000UL, afterPatch.Settings.FetchIntervalMs);

        // Patching another nested field must NOT clobber previously patched fields
        ForgeCueConfigDocument secondPatch = await client.PatchConfigAsync(new
        {
            filters = new { hideBots = true },
            ui = new { language = (string?)null },
        });
        Assert.True(secondPatch.Filters.HideBots);
        Assert.Null(secondPatch.Ui.Language);
        Assert.True(secondPatch.Ui.WrapNotificationTitle);
        Assert.Equal(180_000UL, secondPatch.Settings.FetchIntervalMs);

        // Async full-document update
        secondPatch.Platform.KeepWindowOnBlur = true;
        ForgeCueConfigDocument asyncUpdated = await client.UpdateConfigAsync(secondPatch);
        Assert.True(asyncUpdated.Platform.KeepWindowOnBlur);

        // ImportGitifyConfig using an ephemeral temp file
        string tempPath = Path.Combine(Path.GetTempPath(), $"forgecue-gitify-test-{Guid.NewGuid():N}.json");
        try
        {
            await File.WriteAllTextAsync(tempPath, """
                {
                  "settings": {
                    "participating": true,
                    "fetchInterval": 300000,
                    "playSound": false
                  }
                }
                """);
            List<string> warnings = client.ImportGitifyConfig(tempPath);
            Assert.NotNull(warnings);
            ForgeCueConfigDocument imported = client.GetConfig();
            Assert.True(imported.Settings.Participating);
            Assert.False(imported.Platform.PlaySound);
        }
        finally
        {
            if (File.Exists(tempPath))
            {
                File.Delete(tempPath);
            }
        }

        // DiscoverGitHubCliAccountsAsync cancellation path exercises full C-ABI wrapper cleanly
        using (var preCancelled = new CancellationTokenSource())
        {
            preCancelled.Cancel();
            await Assert.ThrowsAnyAsync<OperationCanceledException>(() =>
                client.DiscoverGitHubCliAccountsAsync("github.com", preCancelled.Token));
        }

        // FullResetAsync clears accounts, filters, and restores default settings
        await client.FullResetAsync();
        ForgeCueConfigDocument resetCfg = client.GetConfig();
        Assert.False(resetCfg.Filters.HideBots);
        Assert.False(resetCfg.Platform.KeepWindowOnBlur);
        Assert.Empty(client.ListAccounts());
    }

    [Fact]
    public async Task NotificationActions_GetRefreshAccountMarkRepoMarkAllUnsubscribeDeliveryPolicyAndRemove()
    {
        using var server = new LoopbackMockForgeServer();
        await using var client = new ForgeCueClient(new CabiEngineConfig
        {
            InMemoryStorage = true,
            InMemoryCredentials = true,
            EnableBackgroundScheduler = false,
            GithubApiBaseOverride = $"{server.BaseUrl}/",
        });
        await client.StartAsync();

        CabiAccount gh = await client.AddAccountPatAsync(new AddAccountPatRequest
        {
            Forge = "github",
            Hostname = "github.com",
            Token = "ghp_forgecueIntegrationTestToken0123456789",
        });
        CabiAccount feed = await client.AddAccountPublicAsync(new AddAccountPublicRequest
        {
            Forge = "feed",
            Hostname = $"{server.BaseUrl}/feed.atom",
        });

        // Per-account delivery policy roundtrip
        CabiAccount updatedPolicy = await client.SetAccountDeliveryPolicyAsync(new SetDeliveryPolicyRequest
        {
            AccountId = gh.Id,
            IncludeInBadge = false,
            NotifyOs = false,
            MinNotifyUrgency = "high",
        });
        Assert.False(updatedPolicy.IncludeInBadge);
        Assert.False(updatedPolicy.NotifyOs);
        Assert.Equal("high", updatedPolicy.MinNotifyUrgency);

        CabiAccount resetPolicy = await client.ResetAccountDeliveryPolicyAsync(gh.Id);
        Assert.True(resetPolicy.IncludeInBadge);
        Assert.True(resetPolicy.NotifyOs);
        Assert.Null(resetPolicy.MinNotifyUrgency);

        // Single-account refresh
        await client.RefreshAccountAsync(gh.Id, force: true);
        await client.RefreshAccountAsync(feed.Id, force: true);

        // GetNotification (hit + miss) and new 0.7.0 DTO properties
        CabiNotification? ghNotif = client.GetNotification(gh.Id, "gh-1186");
        Assert.NotNull(ghNotif);
        Assert.Equal("forgecue/forgecue-windows", ghNotif!.DisplayContainerName);
        Assert.Equal("@elena", ghNotif.DisplayActorLabel);
        Assert.Contains(ghNotif.Reactions, r => r.Content == "rocket" && !string.IsNullOrEmpty(r.Emoji));
        Assert.Null(client.GetNotification(gh.Id, "nonexistent-id-xyz"));

        // Local account filters roundtrip against enrolled accounts
        await client.SetLocalAccountFiltersAsync([gh.Id]);
        Assert.Equal([gh.Id], client.GetLocalAccountFilters());
        List<CabiNotification> filteredOnlyGh = client.QueryNotifications(new CabiQueryParams
        {
            ApplyAccountFilter = true,
        });
        Assert.NotEmpty(filteredOnlyGh);
        Assert.All(filteredOnlyGh, n => Assert.Equal(gh.Id, n.AccountId));
        await client.SetLocalAccountFiltersAsync([]);
        Assert.Empty(client.GetLocalAccountFilters());

        // Offset pagination on QueryNotifications
        List<CabiNotification> allItems = client.QueryNotifications(new CabiQueryParams
        {
            SortOrder = "updated_desc",
        });
        Assert.True(allItems.Count >= 2);
        List<CabiNotification> paged = client.QueryNotifications(new CabiQueryParams
        {
            SortOrder = "updated_desc",
            Offset = 1,
            Limit = 1,
        });
        Assert.Single(paged);
        Assert.Equal(allItems[1].CompositeKey, paged[0].CompositeKey);

        // OpenNotificationAsync: verify pre-cancelled / missing item maps cleanly without launching host browser
        using (var preCancelled = new CancellationTokenSource())
        {
            preCancelled.Cancel();
            await Assert.ThrowsAnyAsync<OperationCanceledException>(() =>
                client.OpenNotificationAsync(gh.Id, "gh-1186", preCancelled.Token));
        }
        await Assert.ThrowsAsync<ForgeCueException>(() =>
            client.OpenNotificationAsync(gh.Id, "nonexistent-id-xyz"));

        // UnsubscribeAsync against real loopback mock GitHub endpoint
        await client.UnsubscribeAsync(gh.Id, "gh-1186");
        Assert.Contains("gh-1186", server.UnsubscribedGitHubIds);

        // MarkRepositoryAsync & MarkAllAsync
        CabiBulkActionReport repoReport = await client.MarkRepositoryAsync(
            feed.Id,
            client.QueryNotifications(new CabiQueryParams { AccountIds = [feed.Id] })[0].RepoFullName,
            asDone: false);
        Assert.Null(repoReport.FirstError);

        await client.RefreshAsync(force: true);
        CabiBulkActionReport allReport = await client.MarkAllAsync(asDone: false);
        Assert.Null(allReport.FirstError);

        // RemoveAccountAsync
        bool removed = await client.RemoveAccountAsync(feed.Id);
        Assert.True(removed);
        Assert.DoesNotContain(client.ListAccounts(), a => a.Id == feed.Id);
    }

    [Fact]
    public async Task LoopbackHttpServer_EnrollRefreshQueryMarkReadAndDone()
    {
        using var server = new LoopbackMockForgeServer();
        await using var client = CreateInMemoryClient();
        await client.StartAsync();

        // 1. Enroll GitLab, Sentry, Gotify, and public Atom Feed against the real loopback HTTP server
        CabiAccount gitlab = await client.AddAccountPatAsync(new AddAccountPatRequest
        {
            Forge = "gitlab",
            Hostname = server.BaseUrl,
            Token = "glpat-integration-test-token",
        });
        Assert.Equal("gitlab", gitlab.Forge);
        Assert.Equal("karano", gitlab.Login);

        CabiAccount sentry = await client.AddAccountPatAsync(new AddAccountPatRequest
        {
            Forge = "sentry",
            Hostname = server.BaseUrl,
            Token = "sntrys_integration_test_token",
        });
        Assert.Equal("sentry", sentry.Forge);
        Assert.True(sentry.Capabilities.RemoteResolve);

        CabiAccount gotify = await client.AddAccountPatAsync(new AddAccountPatRequest
        {
            Forge = "gotify",
            Hostname = $"{server.BaseUrl}/gotify",
            Token = "C_gotify_integration_token",
        });
        Assert.Equal("gotify", gotify.Forge);
        Assert.Equal("delete_remote", gotify.Capabilities.DoneSemantics);

        CabiAccount feed = await client.AddAccountPublicAsync(new AddAccountPublicRequest
        {
            Forge = "feed",
            Hostname = $"{server.BaseUrl}/feed.atom",
        });
        Assert.Equal("feed", feed.Forge);

        // 2. Refresh all enrolled sources through the real Rust sync engine
        CabiStateSnapshot snapshot = await client.RefreshAsync(force: true);
        Assert.Equal(4, snapshot.Accounts.Count);
        Assert.True(snapshot.UnreadCount >= 4, $"Expected >= 4 unread notifications, got {snapshot.UnreadCount}");

        // 3. Query grouped notifications, containers, and facets
        List<CabiNotificationGroup> groups = client.QueryGroups(new CabiQueryParams
        {
            GroupBy = "REPOSITORY",
            SortOrder = "updated_desc",
        });
        Assert.NotEmpty(groups);

        List<CabiContainerSummary> containers = client.GetContainerSummaries();
        Assert.NotEmpty(containers);

        CabiFacetCounts facets = client.GetFacetCounts();
        Assert.NotEmpty(facets.Forges);

        // 4. Mark GitLab notification as read and verify unread count drops
        ulong unreadBefore = snapshot.UnreadCount;
        List<CabiNotification> gitlabItems = client.QueryNotifications(new CabiQueryParams
        {
            AccountIds = [gitlab.Id],
            UnreadOnly = true,
        });
        Assert.NotEmpty(gitlabItems);

        CabiBulkActionReport readReport = await client.MarkAsReadAsync(gitlab.Id, [gitlabItems[0].Id]);
        Assert.True(readReport.FirstError is null, $"MarkAsRead failed: {readReport.FirstError?.Kind} {readReport.FirstError?.Message} (HTTP {readReport.FirstError?.HttpStatus})");
        Assert.Contains(gitlabItems[0].Id, readReport.SucceededIds);

        CabiStateSnapshot afterRead = client.GetSnapshot();
        Assert.True(afterRead.UnreadCount < unreadBefore,
            $"Expected unread count to drop below {unreadBefore}, got {afterRead.UnreadCount}");

        // 5. Resolve a Sentry alert remotely and delete a Gotify message via MarkAsDone
        List<CabiNotification> sentryItems = client.QueryNotifications(new CabiQueryParams
        {
            AccountIds = [sentry.Id],
            UnreadOnly = true,
        });
        Assert.NotEmpty(sentryItems);
        CabiBulkActionReport resolveReport = await client.ResolveNotificationsAsync(sentry.Id, [sentryItems[0].Id]);
        Assert.True(resolveReport.FirstError is null, $"Resolve failed: {resolveReport.FirstError?.Kind} {resolveReport.FirstError?.Message}");
        Assert.Contains(sentryItems[0].Id, resolveReport.SucceededIds);
        Assert.Contains(sentryItems[0].Id, server.ResolvedSentryIds);

        List<CabiNotification> gotifyItems = client.QueryNotifications(new CabiQueryParams
        {
            AccountIds = [gotify.Id],
            UnreadOnly = true,
        });
        Assert.NotEmpty(gotifyItems);
        CabiBulkActionReport deleteReport = await client.MarkAsDoneAsync(gotify.Id, [gotifyItems[0].Id]);
        Assert.True(deleteReport.FirstError is null, $"Gotify delete failed: {deleteReport.FirstError?.Kind} {deleteReport.FirstError?.Message}");
        Assert.Contains(gotifyItems[0].Id, deleteReport.SucceededIds);
        Assert.Contains(gotifyItems[0].Id, server.DeletedGotifyIds);
    }

    [Fact]
    public async Task GithubApiBaseOverride_EnforcesLoopbackAndHydratesGraphQl()
    {
        // 1. Reject non-ephemeral storage/credentials and non-loopback hosts fail-closed
        ForgeCueException exNonEphemeral = Assert.Throws<ForgeCueException>(() =>
            new ForgeCueClient(new CabiEngineConfig
            {
                InMemoryStorage = false,
                InMemoryCredentials = true,
                EnableBackgroundScheduler = false,
                GithubApiBaseOverride = "http://127.0.0.1:18080/",
            }));
        Assert.Equal("invalid_input", exNonEphemeral.Code);

        ForgeCueException exRemote = Assert.Throws<ForgeCueException>(() =>
            new ForgeCueClient(new CabiEngineConfig
            {
                InMemoryStorage = true,
                InMemoryCredentials = true,
                EnableBackgroundScheduler = false,
                GithubApiBaseOverride = "https://api.example.com/",
            }));
        Assert.Equal("invalid_input", exRemote.Code);

        // 2. Valid ephemeral loopback override drives REAL Rust GitHubAdapter REST + GraphQL enrichment
        using var server = new LoopbackMockForgeServer();
        await using var client = new ForgeCueClient(new CabiEngineConfig
        {
            InMemoryStorage = true,
            InMemoryCredentials = true,
            EnableBackgroundScheduler = false,
            GithubApiBaseOverride = $"{server.BaseUrl}/",
        });
        await client.StartAsync();

        CabiAccount gh = await client.AddAccountPatAsync(new AddAccountPatRequest
        {
            Forge = "github",
            Hostname = "github.com",
            Token = "ghp_forgecueIntegrationTestToken0123456789",
        });
        Assert.Equal("github", gh.Forge);
        Assert.Equal("karano", gh.Login);
        Assert.Contains("notifications", gh.Scopes);
        Assert.Equal("archive_inbox", gh.Capabilities.DoneSemantics);

        await client.RefreshAsync(force: true);
        List<CabiNotification> items = client.QueryNotifications(new CabiQueryParams
        {
            AccountIds = [gh.Id],
        });
        CabiNotification pr = Assert.Single(items, n => n.Identifier == "#1186");
        Assert.True(pr.Enriched);
        Assert.Equal("open", pr.State);
        Assert.Equal("failure", pr.ChecksStatus);
        Assert.Equal(11U, pr.ChecksPassed);
        Assert.Equal(1U, pr.ChecksFailed);
        Assert.Equal(12U, pr.ChecksTotal);
        Assert.Equal(3, pr.Reviewers.Count);
        Assert.Contains(pr.Reviewers, r => r.User == "marcus" && r.State == "approved" && r.ResolvedThreads == 3 && r.TotalThreads == 3);
        Assert.Contains(pr.Reviewers, r => r.User == "linnea" && r.State == "changes_requested" && r.ResolvedThreads == 2 && r.TotalThreads == 3);
        Assert.Contains(pr.Reviewers, r => r.User == "alex" && r.State == "pending");
        Assert.Equal(4, pr.Labels.Count);
        Assert.Equal("v0.6.0 Windows 11 Craft", pr.MilestoneTitle);
        Assert.Equal(7U, pr.CommentCount);
        Assert.NotEmpty(pr.Reactions);
    }

    [Fact]
    public async Task NonAsciiUtf8_ChineseAndEmoji_RoundtripAcrossCabi()
    {
        using var server = new LoopbackMockForgeServer();
        await using var client = CreateInMemoryClient();
        await client.StartAsync();

        const string searchToken = "title:修复中文通知🚀✨";
        string validated = client.ValidateSearchToken(searchToken);
        Assert.Equal(searchToken, validated);

        ForgeCueConfigDocument cfg = client.GetConfig();
        cfg.Filters.IncludeSearchTokens = [validated];
        cfg.Filters.ExcludeSearchTokens = ["author:机器人🤖"];
        ForgeCueConfigDocument updated = client.UpdateConfig(cfg);
        Assert.Contains(validated, updated.Filters.IncludeSearchTokens);
        Assert.Contains("author:机器人🤖", updated.Filters.ExcludeSearchTokens);

        ForgeCueConfigDocument reread = client.GetConfig();
        Assert.Equal([validated], reread.Filters.IncludeSearchTokens);
        Assert.Equal(["author:机器人🤖"], reread.Filters.ExcludeSearchTokens);

        // Clear filters before fetching UTF-8 feed notifications through Rust Core
        reread.Filters.IncludeSearchTokens = [];
        reread.Filters.ExcludeSearchTokens = [];
        client.UpdateConfig(reread);

        CabiAccount feed = await client.AddAccountPublicAsync(new AddAccountPublicRequest
        {
            Forge = "feed",
            Hostname = $"{server.BaseUrl}/feed-utf8.atom",
        });
        await client.RefreshAsync(force: true);

        List<CabiNotification> items = client.QueryNotifications(new CabiQueryParams
        {
            AccountIds = [feed.Id],
        });
        CabiNotification item = Assert.Single(items);
        Assert.Equal("修复 Windows 11 通知渲染 🚀✨", item.Title);
        Assert.Contains("简体中文与多字节表情符号 🎯🔥", item.Excerpt ?? string.Empty);
    }

    [Fact]
    public async Task DeviceFlowSession_SafeDisposalDuringAndAfterCancellation()
    {
        using var server = new LoopbackMockForgeServer();
        await using var client = CreateInMemoryClient();
        await client.StartAsync();

        // 1. Pre-cancelled device-flow start and mid-flight async cancellation must map to OperationCanceledException
        using (var preCancelled = new CancellationTokenSource())
        {
            preCancelled.Cancel();
            await Assert.ThrowsAnyAsync<OperationCanceledException>(() =>
                client.StartGitHubDeviceFlowAsync(new StartDeviceFlowRequest
                {
                    Hostname = "github.com",
                    ClientId = "Ov23liTestClientId1234",
                    FullScopes = true,
                }, preCancelled.Token));
        }

        using (var midFlightCts = new CancellationTokenSource())
        {
            Task<CabiAccount> slowAdd = client.AddAccountPublicAsync(new AddAccountPublicRequest
            {
                Forge = "feed",
                Hostname = $"{server.BaseUrl}/feed-slow.atom",
            }, midFlightCts.Token);

            Task arrived = await Task.WhenAny(server.SlowRequestArrived.Task, Task.Delay(TimeSpan.FromSeconds(5)));
            Assert.Same(server.SlowRequestArrived.Task, arrived);

            midFlightCts.Cancel();
            await Assert.ThrowsAnyAsync<OperationCanceledException>(() => slowAdd);
        }

        // 2. Verify deferred native free while active leases are held on ForgeCueDeviceFlowSession
        int freeCount = 0;
        nint freedHandle = 0;
        const nint sentinelHandle = 0x1234;
        var session = new ForgeCueDeviceFlowSession(
            sentinelHandle,
            new CabiDeviceFlowInfo { Hostname = "github.com", ClientId = "Ov23liTestClientId1234", UserCode = "ABCD-1234" },
            h =>
            {
                freedHandle = h;
                Interlocked.Increment(ref freeCount);
            });

        ForgeCueDeviceFlowSession.Lease lease1 = session.AcquireLease();
        ForgeCueDeviceFlowSession.Lease lease2 = session.AcquireLease();
        Assert.Equal(sentinelHandle, lease1.Handle);
        Assert.Equal(sentinelHandle, lease2.Handle);

        // Dispose during active polls must defer native free and block new leases
        session.Dispose();
        Assert.Equal(0, Volatile.Read(ref freeCount));
        Assert.Throws<ObjectDisposedException>(() => session.AcquireLease());
        Assert.Throws<ObjectDisposedException>(() => session.RefreshInfo());
        await Assert.ThrowsAsync<ObjectDisposedException>(() =>
            client.PollGitHubDeviceFlowAsync(session, isCustomApp: true));

        // Releasing first lease keeps native session alive while second lease is active
        lease1.Dispose();
        lease1.Dispose(); // idempotent
        Assert.Equal(0, Volatile.Read(ref freeCount));

        // Releasing final lease triggers native free exactly once
        lease2.Dispose();
        lease2.Dispose(); // idempotent
        session.Dispose(); // idempotent
        Assert.Equal(1, Volatile.Read(ref freeCount));
        Assert.Equal(sentinelHandle, freedHandle);

        // 3. Concurrent lease acquisition vs disposal stress test: never frees while active, frees exactly once
        for (int round = 0; round < 20; round++)
        {
            int activeLeases = 0;
            int freed = 0;
            int freedWhileActive = 0;
            var concurrentSession = new ForgeCueDeviceFlowSession(
                0x5678,
                new CabiDeviceFlowInfo(),
                _ =>
                {
                    if (Volatile.Read(ref activeLeases) > 0)
                    {
                        Interlocked.Increment(ref freedWhileActive);
                    }
                    Interlocked.Increment(ref freed);
                });

            using var gate = new ManualResetEventSlim(false);
            var tasks = Enumerable.Range(0, 6).Select(_ => Task.Run(() =>
            {
                gate.Wait();
                for (int i = 0; i < 50; i++)
                {
                    try
                    {
                        using ForgeCueDeviceFlowSession.Lease l = concurrentSession.AcquireLease();
                        Interlocked.Increment(ref activeLeases);
                        Thread.SpinWait(50);
                        Interlocked.Decrement(ref activeLeases);
                    }
                    catch (ObjectDisposedException)
                    {
                        break;
                    }
                }
            })).ToList();

            tasks.Add(Task.Run(() =>
            {
                gate.Wait();
                Thread.SpinWait(200);
                concurrentSession.Dispose();
                concurrentSession.Dispose();
            }));

            gate.Set();
            await Task.WhenAll(tasks);

            Assert.Equal(0, freedWhileActive);
            Assert.Equal(1, freed);
        }
    }

    [Fact]
    public async Task ConcurrentDispose_SafetyAcrossSyncAndAsyncCalls()
    {
        ulong baseline = ForgeCueClient.ActiveEngineCount;

        for (int round = 0; round < 5; round++)
        {
            var client = CreateInMemoryClient();
            await client.StartAsync();

            using var startGate = new ManualResetEventSlim(false);
            var workers = new List<Task>();
            for (int w = 0; w < 6; w++)
            {
                int workerId = w;
                workers.Add(Task.Run(async () =>
                {
                    startGate.Wait();
                    for (int i = 0; i < 40; i++)
                    {
                        try
                        {
                            switch ((workerId + i) % 6)
                            {
                                case 0:
                                    _ = client.GetSnapshot();
                                    break;
                                case 1:
                                    _ = client.ListProviders();
                                    break;
                                case 2:
                                    _ = client.IsRunning;
                                    client.NotifySystemSleep();
                                    client.NotifySystemWake();
                                    client.NotifyNetworkChange(true);
                                    break;
                                case 3:
                                    _ = client.GetConfig();
                                    break;
                                case 4:
                                    _ = client.QueryNotifications();
                                    break;
                                case 5:
                                    await client.RefreshAsync(force: false);
                                    break;
                            }
                        }
                        catch (ObjectDisposedException)
                        {
                            break;
                        }
                        catch (OperationCanceledException)
                        {
                            // Expected if engine shuts down mid-call.
                        }
                        catch (ForgeCueException)
                        {
                            // Expected if engine returns not_running during teardown.
                        }
                    }
                }));
            }

            Task disposer = Task.Run(async () =>
            {
                startGate.Wait();
                await Task.Delay(5);
                if (round % 2 == 0)
                {
                    client.Dispose();
                    client.Dispose(); // idempotent
                }
                else
                {
                    await client.DisposeAsync();
                    client.Dispose(); // idempotent after DisposeAsync
                }
            });

            startGate.Set();
            await Task.WhenAll(workers.Append(disposer));

            Assert.False(client.IsRunning);
            Assert.Throws<ObjectDisposedException>(() => client.GetSnapshot());
            await Assert.ThrowsAsync<ObjectDisposedException>(() => client.RefreshAsync());
        }

        Assert.Equal(baseline, ForgeCueClient.ActiveEngineCount);
    }

    private sealed class LoopbackMockForgeServer : IDisposable
    {
        private readonly TcpListener _listener;
        private readonly CancellationTokenSource _cts = new();
        private readonly Task _loopTask;
        private readonly HashSet<string> _doneGitLabIds = new(StringComparer.Ordinal);
        public HashSet<string> ResolvedSentryIds { get; } = new(StringComparer.Ordinal);
        public HashSet<string> DeletedGotifyIds { get; } = new(StringComparer.Ordinal);
        public HashSet<string> UnsubscribedGitHubIds { get; } = new(StringComparer.Ordinal);
        public HashSet<string> ReadGitHubIds { get; } = new(StringComparer.Ordinal);
        public TaskCompletionSource<bool> SlowRequestArrived { get; } = new(TaskCreationOptions.RunContinuationsAsynchronously);
        public string BaseUrl { get; }

        public LoopbackMockForgeServer()
        {
            _listener = new TcpListener(IPAddress.Loopback, 0);
            _listener.Start();
            int port = ((IPEndPoint)_listener.LocalEndpoint).Port;
            BaseUrl = $"http://127.0.0.1:{port}";
            _loopTask = Task.Run(() => ServeLoopAsync(_cts.Token));
        }

        private async Task ServeLoopAsync(CancellationToken ct)
        {
            while (!ct.IsCancellationRequested)
            {
                TcpClient client;
                try
                {
                    client = await _listener.AcceptTcpClientAsync(ct).ConfigureAwait(false);
                }
                catch
                {
                    break;
                }

                _ = Task.Run(() => HandleClientAsync(client, ct), CancellationToken.None);
            }
        }

        private async Task HandleClientAsync(TcpClient client, CancellationToken ct)
        {
            using (client)
            {
                try
                {
                    using NetworkStream stream = client.GetStream();
                    using var reader = new StreamReader(stream, Encoding.ASCII, detectEncodingFromByteOrderMarks: false, bufferSize: 4096, leaveOpen: true);

                    string? requestLine = await reader.ReadLineAsync(ct).ConfigureAwait(false);
                    if (string.IsNullOrWhiteSpace(requestLine))
                    {
                        return;
                    }

                    string[] parts = requestLine.Split(' ');
                    if (parts.Length < 2)
                    {
                        return;
                    }

                    string method = parts[0].ToUpperInvariant();
                    string rawTarget = parts[1];
                    int qIdx = rawTarget.IndexOf('?');
                    string path = qIdx >= 0 ? rawTarget[..qIdx] : rawTarget;

                    int contentLength = 0;
                    string? line;
                    while (!string.IsNullOrEmpty(line = await reader.ReadLineAsync(ct).ConfigureAwait(false)))
                    {
                        if (line.StartsWith("Content-Length:", StringComparison.OrdinalIgnoreCase) &&
                            int.TryParse(line["Content-Length:".Length..].Trim(), out int len))
                        {
                            contentLength = len;
                        }
                    }

                    string requestBody = string.Empty;
                    if (contentLength > 0)
                    {
                        char[] buf = new char[contentLength];
                        int read = 0;
                        while (read < contentLength)
                        {
                            int n = await reader.ReadAsync(buf.AsMemory(read, contentLength - read), ct).ConfigureAwait(false);
                            if (n <= 0) break;
                            read += n;
                        }
                        requestBody = new string(buf, 0, read);
                    }

                    if (method == "GET" && path == "/feed-slow.atom")
                    {
                        SlowRequestArrived.TrySetResult(true);
                        await Task.Delay(TimeSpan.FromSeconds(3), ct).ConfigureAwait(false);
                    }

                    (int statusCode, string contentType, string body, string extraHeaders) = Route(method, path, requestBody);
                    byte[] bodyBytes = Encoding.UTF8.GetBytes(body);
                    string reason = statusCode switch
                    {
                        200 => "OK",
                        204 => "No Content",
                        404 => "Not Found",
                        _ => "OK",
                    };
                    string header =
                        $"HTTP/1.1 {statusCode} {reason}\r\n" +
                        $"Content-Type: {contentType}\r\n" +
                        $"Content-Length: {bodyBytes.Length}\r\n" +
                        extraHeaders +
                        "Connection: close\r\n\r\n";
                    byte[] headerBytes = Encoding.ASCII.GetBytes(header);
                    await stream.WriteAsync(headerBytes, ct).ConfigureAwait(false);
                    if (bodyBytes.Length > 0)
                    {
                        await stream.WriteAsync(bodyBytes, ct).ConfigureAwait(false);
                    }
                    await stream.FlushAsync(ct).ConfigureAwait(false);
                }
                catch
                {
                    // Ignore client disconnect during teardown.
                }
            }
        }

        private (int Status, string ContentType, string Body, string ExtraHeaders) Route(string method, string path, string requestBody)
        {
            if (method == "GET" && (path == "/feed-utf8.atom" || path == "/feed-slow.atom"))
            {
                string xml = """
                    <?xml version="1.0" encoding="utf-8"?>
                    <feed xmlns="http://www.w3.org/2005/Atom">
                      <title>ForgeCue 中文发布频道</title>
                      <id>urn:forgecue:releases:zh</id>
                      <updated>2026-12-25T10:50:00Z</updated>
                      <entry>
                        <title>修复 Windows 11 通知渲染 🚀✨</title>
                        <id>urn:forgecue:release:zh-1</id>
                        <link href="https://github.com/forgecue/forgecue/releases/tag/v0.5.0" />
                        <updated>2026-12-25T10:50:00Z</updated>
                        <summary>验证简体中文与多字节表情符号 🎯🔥 在 C-ABI 边界无损往返。</summary>
                      </entry>
                    </feed>
                    """;
                return (200, "application/atom+xml; charset=utf-8", xml, string.Empty);
            }
            if (method == "GET" && path == "/user")
            {
                return (200, "application/json; charset=utf-8",
                    """{"id":777,"login":"karano","name":"Karano Chen"}""",
                    "X-OAuth-Scopes: notifications, read:user, repo\r\n");
            }
            if (method == "GET" && path == "/notifications")
            {
                var ghItems = new object[]
                {
                    new
                    {
                        id = "gh-1186",
                        unread = true,
                        updated_at = "2026-12-25T10:55:00Z",
                        reason = "review_requested",
                        subject = new
                        {
                            title = "feat(win11): Fluent 2 shell polish, hierarchical nav & rich PR detail pane",
                            type = "PullRequest",
                            url = $"{BaseUrl}/repos/forgecue/forgecue-windows/pulls/1186",
                            latest_comment_url = $"{BaseUrl}/repos/forgecue/forgecue-windows/issues/comments/9910",
                        },
                        repository = new
                        {
                            name = "forgecue-windows",
                            full_name = "forgecue/forgecue-windows",
                            html_url = "https://github.com/forgecue/forgecue-windows",
                            owner = new { login = "forgecue", type = "Organization" },
                        },
                    },
                };
                return (200, "application/json; charset=utf-8", JsonSerializer.Serialize(ghItems), string.Empty);
            }
            if (method == "PUT" && path.StartsWith("/notifications/threads/", StringComparison.Ordinal) && path.EndsWith("/subscription", StringComparison.Ordinal))
            {
                string id = path["/notifications/threads/".Length..^"/subscription".Length];
                lock (UnsubscribedGitHubIds) { UnsubscribedGitHubIds.Add(id); }
                return (200, "application/json; charset=utf-8", """{"subscribed":false,"ignored":true}""", string.Empty);
            }
            if (method == "PATCH" && path.StartsWith("/notifications/threads/", StringComparison.Ordinal))
            {
                string id = path["/notifications/threads/".Length..].TrimEnd('/');
                lock (ReadGitHubIds) { ReadGitHubIds.Add(id); }
                return (205, "application/json; charset=utf-8", string.Empty, string.Empty);
            }
            if (method == "POST" && path == "/graphql")
            {
                var reactionGroups = new object[]
                {
                    new { content = "ROCKET", reactors = new { totalCount = 3 } },
                    new { content = "THUMBS_UP", reactors = new { totalCount = 2 } },
                    new { content = "EYES", reactors = new { totalCount = 1 } },
                };
                var prNode = new
                {
                    __typename = "PullRequest",
                    number = 1186,
                    title = "feat(win11): Fluent 2 shell polish, hierarchical nav & rich PR detail pane",
                    url = "https://github.com/forgecue/forgecue-windows/pull/1186",
                    state = "OPEN",
                    merged = false,
                    isDraft = false,
                    isInMergeQueue = false,
                    reviewDecision = "CHANGES_REQUESTED",
                    milestone = new { state = "OPEN", title = "v0.6.0 Windows 11 Craft" },
                    author = new { login = "elena", name = "Elena Vance", htmlUrl = "https://github.com/elena", type = "User" },
                    comments = new
                    {
                        totalCount = 7,
                        nodes = new object[]
                        {
                            new
                            {
                                updatedAt = "2026-12-25T10:55:00Z",
                                url = "https://github.com/forgecue/forgecue-windows/pull/1186#issuecomment-9910",
                                author = new { login = "elena", name = "Elena Vance", htmlUrl = "https://github.com/elena", type = "User" },
                                reactions = new { totalCount = 6 },
                                reactionGroups,
                            },
                        },
                    },
                    reviewRequests = new
                    {
                        nodes = new object[]
                        {
                            new { requestedReviewer = new { __typename = "User", login = "karano" } },
                        },
                    },
                    reviews = new
                    {
                        totalCount = 3,
                        nodes = new object[]
                        {
                            new
                            {
                                state = "APPROVED",
                                submittedAt = "2026-12-25T10:30:00Z",
                                url = "https://github.com/forgecue/forgecue-windows/pull/1186#pullrequestreview-1",
                                author = new { login = "marcus", name = "Marcus Chen", htmlUrl = "https://github.com/marcus", type = "User" },
                            },
                            new
                            {
                                state = "CHANGES_REQUESTED",
                                submittedAt = "2026-12-25T10:42:00Z",
                                url = "https://github.com/forgecue/forgecue-windows/pull/1186#pullrequestreview-2",
                                author = new { login = "linnea", name = "Linnea Holm", htmlUrl = "https://github.com/linnea", type = "User" },
                            },
                            new
                            {
                                state = "PENDING",
                                submittedAt = "2026-12-25T10:45:00Z",
                                url = "https://github.com/forgecue/forgecue-windows/pull/1186#pullrequestreview-3",
                                author = new { login = "alex", name = "Alex Park", htmlUrl = "https://github.com/alex", type = "User" },
                            },
                        },
                    },
                    reviewThreads = new
                    {
                        nodes = new object[]
                        {
                            new { isResolved = true, comments = new { nodes = new[] { new { author = new { login = "marcus", name = "Marcus Chen", htmlUrl = "https://github.com/marcus", type = "User" } } } } },
                            new { isResolved = true, comments = new { nodes = new[] { new { author = new { login = "marcus", name = "Marcus Chen", htmlUrl = "https://github.com/marcus", type = "User" } } } } },
                            new { isResolved = true, comments = new { nodes = new[] { new { author = new { login = "marcus", name = "Marcus Chen", htmlUrl = "https://github.com/marcus", type = "User" } } } } },
                            new { isResolved = true, comments = new { nodes = new[] { new { author = new { login = "linnea", name = "Linnea Holm", htmlUrl = "https://github.com/linnea", type = "User" } } } } },
                            new { isResolved = true, comments = new { nodes = new[] { new { author = new { login = "linnea", name = "Linnea Holm", htmlUrl = "https://github.com/linnea", type = "User" } } } } },
                            new { isResolved = false, comments = new { nodes = new[] { new { author = new { login = "linnea", name = "Linnea Holm", htmlUrl = "https://github.com/linnea", type = "User" } } } } },
                        },
                    },
                    labels = new
                    {
                        totalCount = 4,
                        nodes = new object[]
                        {
                            new { name = "fluent-2", color = "0078D4" },
                            new { name = "winui-3", color = "6B4FBB" },
                            new { name = "accessibility", color = "107C10" },
                            new { name = "needs-ci-fix", color = "D13438" },
                        },
                    },
                    closingIssuesReferences = new
                    {
                        nodes = new object[]
                        {
                            new { number = 1140, url = "https://github.com/forgecue/forgecue-windows/issues/1140" },
                        },
                    },
                    reactions = new { totalCount = 6 },
                    reactionGroups,
                    statusCheckRollup = new
                    {
                        state = "FAILURE",
                        contexts = new
                        {
                            checkRunCountsByState = new object[]
                            {
                                new { state = "SUCCESS", count = 11 },
                                new { state = "FAILURE", count = 1 },
                            },
                            statusContextCountsByState = Array.Empty<object>(),
                        },
                    },
                };

                var gqlResp = new
                {
                    data = new Dictionary<string, object>
                    {
                        ["node0"] = new { pullRequest = prNode },
                    },
                };
                return (200, "application/json; charset=utf-8", JsonSerializer.Serialize(gqlResp), string.Empty);
            }
            if (method == "GET" && path == "/api/v4/user")
            {
                return (200, "application/json; charset=utf-8", """{"id":101,"username":"karano","name":"Karano Chen"}""", string.Empty);
            }
            if (method == "GET" && path == "/api/v4/version")
            {
                return (200, "application/json; charset=utf-8", """{"version":"17.6.0"}""", string.Empty);
            }
            if (method == "GET" && path == "/api/v4/personal_access_tokens/self")
            {
                return (200, "application/json; charset=utf-8", """{"scopes":["api","read_user"]}""", string.Empty);
            }
            if (method == "GET" && path == "/api/v4/todos")
            {
                var items = new List<object>();
                lock (_doneGitLabIds)
                {
                    if (!_doneGitLabIds.Contains("901"))
                    {
                        items.Add(new
                        {
                            id = 901,
                            state = "pending",
                            action_name = "review_requested",
                            target_type = "MergeRequest",
                            target_url = "https://gitlab.example.com/forgecue/core/-/merge_requests/42",
                            body = "Please review the Windows C-ABI lifecycle cleanup.",
                            updated_at = "2026-12-25T10:30:00Z",
                            author = new { username = "alice", name = "Alice Lin" },
                            project = new { path = "core", path_with_namespace = "forgecue/core" },
                            target = new { iid = 42, title = "Stabilize C-ABI subscription shutdown", state = "opened", user_notes_count = 3 },
                        });
                    }
                }
                return (200, "application/json; charset=utf-8", JsonSerializer.Serialize(items), string.Empty);
            }
            if (method == "POST" && path.StartsWith("/api/v4/todos/", StringComparison.Ordinal) && path.EndsWith("/mark_as_done", StringComparison.Ordinal))
            {
                string id = path["/api/v4/todos/".Length..^"/mark_as_done".Length];
                lock (_doneGitLabIds) { _doneGitLabIds.Add(id); }
                return (200, "application/json; charset=utf-8", """{"state":"done"}""", string.Empty);
            }
            if (method == "GET" && (path == "/api/0/users/me/" || path == "/api/0/users/me"))
            {
                return (200, "application/json; charset=utf-8", """{"id":"303","username":"karano","name":"Karano Chen","email":"karano@forgecue.dev"}""", string.Empty);
            }
            if (method == "GET" && (path == "/api/0/organizations/" || path == "/api/0/organizations"))
            {
                return (200, "application/json; charset=utf-8", JsonSerializer.Serialize(new[]
                {
                    new { slug = "forgecue-cloud", links = new { regionUrl = BaseUrl } }
                }), string.Empty);
            }
            if (method == "GET" && path.StartsWith("/api/0/organizations/forgecue-cloud/issues", StringComparison.Ordinal))
            {
                var issues = new List<object>();
                lock (ResolvedSentryIds)
                {
                    if (!ResolvedSentryIds.Contains("5501"))
                    {
                        issues.Add(new
                        {
                            id = "5501",
                            shortId = "FORGECUE-42",
                            title = "TimeoutException: upstream webhook dispatch exceeded 10s",
                            culprit = "workers/webhook_dispatch.rs",
                            permalink = "https://sentry.io/organizations/forgecue-cloud/issues/5501/",
                            level = "error",
                            status = "unresolved",
                            count = "184",
                            userCount = 19,
                            lastSeen = "2026-12-25T10:40:00Z",
                            firstSeen = "2026-12-25T09:00:00Z",
                            project = new { slug = "sync-worker" },
                        });
                    }
                }
                return (200, "application/json; charset=utf-8", JsonSerializer.Serialize(issues), string.Empty);
            }
            if (method == "PUT" && path.StartsWith("/api/0/organizations/forgecue-cloud/issues/", StringComparison.Ordinal))
            {
                string id = path["/api/0/organizations/forgecue-cloud/issues/".Length..].TrimEnd('/');
                lock (ResolvedSentryIds) { ResolvedSentryIds.Add(id); }
                return (200, "application/json; charset=utf-8", """{"status":"resolved"}""", string.Empty);
            }
            if (method == "GET" && path == "/gotify/current/user")
            {
                return (200, "application/json; charset=utf-8", """{"id":404,"name":"ops-relay"}""", string.Empty);
            }
            if (method == "GET" && path == "/gotify/version")
            {
                return (200, "application/json; charset=utf-8", """{"version":"2.6.0"}""", string.Empty);
            }
            if (method == "GET" && path == "/gotify/application")
            {
                return (200, "application/json; charset=utf-8", """[{"id":1,"name":"Release Pipeline"}]""", string.Empty);
            }
            if (method == "GET" && path == "/gotify/message")
            {
                var msgs = new List<object>();
                lock (DeletedGotifyIds)
                {
                    if (!DeletedGotifyIds.Contains("701"))
                    {
                        msgs.Add(new
                        {
                            id = 701,
                            appid = 1,
                            title = "Windows ARM64 build ready for signing",
                            message = "Artifact ForgeCue-win-arm64.zip passed 100% of integration checks.",
                            priority = 8,
                            date = "2026-12-25T10:45:00Z",
                        });
                    }
                }
                return (200, "application/json; charset=utf-8", JsonSerializer.Serialize(new { messages = msgs }), string.Empty);
            }
            if (method == "DELETE" && path.StartsWith("/gotify/message/", StringComparison.Ordinal))
            {
                string id = path["/gotify/message/".Length..].TrimEnd('/');
                lock (DeletedGotifyIds) { DeletedGotifyIds.Add(id); }
                return (200, "application/json; charset=utf-8", "{}", string.Empty);
            }
            if (method == "GET" && path == "/feed.atom")
            {
                string xml = """
                    <?xml version="1.0" encoding="utf-8"?>
                    <feed xmlns="http://www.w3.org/2005/Atom">
                      <title>ForgeCue Releases</title>
                      <id>urn:forgecue:releases</id>
                      <updated>2026-12-25T10:50:00Z</updated>
                      <entry>
                        <title>ForgeCue v0.6.0 — Native Windows 11 &amp; Linux Frontends</title>
                        <id>urn:forgecue:release:0.6.0</id>
                        <link href="https://github.com/forgecue/forgecue/releases/tag/v0.6.0" />
                        <updated>2026-12-25T10:50:00Z</updated>
                        <summary>Introduces Fluent 2 WinUI 3, GNOME Libadwaita, and KDE Plasma 6 frontends backed by shared Rust Core.</summary>
                        <category term="release" />
                      </entry>
                    </feed>
                    """;
                return (200, "application/atom+xml; charset=utf-8", xml, string.Empty);
            }

            return (404, "application/json; charset=utf-8", """{"message":"not found"}""", string.Empty);
        }

        public void Dispose()
        {
            _cts.Cancel();
            try { _listener.Stop(); } catch { }
            try { _loopTask.Wait(TimeSpan.FromSeconds(2)); } catch { }
            _cts.Dispose();
        }
    }
}
