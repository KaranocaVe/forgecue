using System.Diagnostics;
using System.Text.Json;
using ForgeCue.App.Services;
using ForgeCue.Core;
using Microsoft.UI.Dispatching;
using Windows.ApplicationModel.DataTransfer;

namespace ForgeCue.App.ViewModels;

/// <summary>
/// Central UI-thread coordinator wrapping <see cref="ForgeCueClient"/>.
/// Delegates 100% of query, filter, grouping, capability, and sync execution to Rust Core
/// and maintains zero WinUI visual-tree / dialog styling coupling.
/// </summary>
public sealed class AppStateController : IAsyncDisposable
{
    private readonly DispatcherQueue _dispatcher;
    private readonly DispatcherQueueTimer _relativeTimeTimer;
    private readonly HashSet<string> _inFlightNotificationKeys = new(StringComparer.Ordinal);
    private ForgeCueSubscriptionHandle? _subscription;
    private Dictionary<string, CabiProviderDescriptor> _providersById = new(StringComparer.OrdinalIgnoreCase);
    private string? _lastConfigSignature;
    private bool _lastConfigFetchRead;
    private bool _disposed;

    public ForgeCueClient Client { get; }
    public LocalizationService Loc { get; }

    public CabiStateSnapshot Snapshot { get; private set; } = new();
    public List<CabiProviderDescriptor> Providers { get; private set; } = [];
    public IReadOnlyDictionary<string, CabiProviderDescriptor> ProvidersById => _providersById;
    public ForgeCueConfigDocument Config { get; private set; } = new();
    public CabiFacetCounts FacetCounts { get; private set; } = new();
    public List<CabiContainerSummary> Containers { get; private set; } = [];
    public CabiSyncProgress SyncProgress { get; private set; } = new();

    // Active inbox view query state (forwarded verbatim to Rust Core `query_groups`)
    public string ActiveCategory { get; private set; } = "all";
    public string? ActiveAccountId { get; private set; }
    public string? ActiveRepository { get; private set; }
    public string SearchQuery { get; private set; } = string.Empty;
    public string GroupBy { get; private set; } = "REPOSITORY";
    public string SortOrder { get; private set; } = "stabilized";
    public bool ShowRead { get; private set; }
    public string? LastBannerError { get; private set; }
    public bool IsDarkTheme { get; private set; }
    public bool IsDarkDimmed { get; private set; }
    public bool LastHotKeyRegistrationSucceeded { get; private set; } = true;

    public bool HasAnyNonDestructiveDoneAccount => Snapshot.Accounts.Any(static a =>
        a.Capabilities.IsSafeForAutoDone);

    public bool HasActiveSearchOrViewFilter =>
        !string.IsNullOrWhiteSpace(SearchQuery) ||
        !string.Equals(ActiveCategory, "all", StringComparison.OrdinalIgnoreCase) ||
        !string.IsNullOrWhiteSpace(ActiveAccountId) ||
        !string.IsNullOrWhiteSpace(ActiveRepository);

    public event Action? StateChanged;
    public event Action<CabiSyncProgress>? SyncProgressUpdated;
    public event Action<ForgeCueConfigDocument>? ConfigUpdated;
    public event Action<IReadOnlyList<CabiNotification>>? NewNotificationsArrived;
    public event Action<IReadOnlyList<string>, bool>? NotificationsCleared;
    public event Action<string>? StatusMessagePublished;
    public event Action<long>? RelativeTimeTicked;
    public event Action<string, bool>? InFlightStateChanged;

    public AppStateController(
        ForgeCueClient client,
        LocalizationService loc,
        DispatcherQueue dispatcher)
    {
        Client = client;
        Loc = loc;
        _dispatcher = dispatcher;
        _relativeTimeTimer = _dispatcher.CreateTimer();
        _relativeTimeTimer.Interval = TimeSpan.FromSeconds(60);
        _relativeTimeTimer.IsRepeating = true;
        _relativeTimeTimer.Tick += OnRelativeTimeTimerTick;
    }

    public bool IsNotificationInFlight(string compositeKey)
    {
        return !string.IsNullOrEmpty(compositeKey) && _inFlightNotificationKeys.Contains(compositeKey);
    }

    private bool TryBeginInFlight(string compositeKey)
    {
        if (string.IsNullOrEmpty(compositeKey) || !_inFlightNotificationKeys.Add(compositeKey))
        {
            return false;
        }

        InFlightStateChanged?.Invoke(compositeKey, true);
        return true;
    }

    private void EndInFlight(string compositeKey)
    {
        if (!string.IsNullOrEmpty(compositeKey) && _inFlightNotificationKeys.Remove(compositeKey))
        {
            InFlightStateChanged?.Invoke(compositeKey, false);
        }
    }

    private void OnRelativeTimeTimerTick(DispatcherQueueTimer sender, object args)
    {
        if (_disposed)
        {
            return;
        }

        RelativeTimeTicked?.Invoke(DateTimeOffset.UtcNow.ToUnixTimeMilliseconds());
    }

    public string LocalizeError(CabiErrorInfo error)
    {
        return ErrorKindLocalization.FormatLocalizedError(error, Loc.Get, Loc.Format);
    }

    public string LocalizeException(Exception ex)
    {
        return ErrorKindLocalization.FormatLocalizedException(ex, Loc.Get, Loc.Format);
    }

    public string GetProviderDisplayName(string? forge)
    {
        if (string.IsNullOrWhiteSpace(forge))
        {
            return string.Empty;
        }

        if (_providersById.TryGetValue(forge, out CabiProviderDescriptor? desc) &&
            !string.IsNullOrWhiteSpace(desc.DisplayName))
        {
            return desc.DisplayName;
        }

        return forge;
    }

    /// <summary>
    /// Loads initial providers, configuration, and snapshot and subscribes to Rust Core
    /// events BEFORE starting background sync so host event hooks (tray, toast, UI) can be
    /// attached prior to <see cref="StartEngineAsync"/>.
    /// </summary>
    public void InitializeCoreStateAndSubscribe()
    {
        if (_disposed || _subscription is not null)
        {
            return;
        }

        Providers = Client.ListProviders();
        _providersById = Providers.ToDictionary(
            static p => p.Id,
            static p => p,
            StringComparer.OrdinalIgnoreCase);

        Config = Client.GetConfig();
        _lastConfigSignature = TrySerializeConfigSignature(Config);
        GroupBy = string.IsNullOrWhiteSpace(Config.Ui.GroupBy) ? "REPOSITORY" : Config.Ui.GroupBy;
        _lastConfigFetchRead = Config.Settings.FetchReadNotifications;
        ShowRead = _lastConfigFetchRead;
        Loc.SetLanguage(Config.Ui.Language);

        _subscription = Client.Subscribe(
            onEvent: OnCoreEvent,
            onProgress: OnCoreProgress,
            onResync: _ => DispatchRefreshSnapshot());

        Snapshot = _subscription.InitialSnapshot;
        RefreshDerivedReads();
        _relativeTimeTimer.Start();
        StateChanged?.Invoke();
    }

    /// <summary>
    /// Starts the Rust Core engine and background schedulers after subscriptions and UI/platform
    /// listeners have been wired.
    /// </summary>
    public async Task StartEngineAsync()
    {
        if (_disposed)
        {
            return;
        }

        await Client.StartAsync();
        if (_disposed)
        {
            return;
        }

        RefreshSnapshotOnly();
    }

    public async Task InitializeAsync()
    {
        InitializeCoreStateAndSubscribe();
        await StartEngineAsync();
    }

    public void SetEffectiveDarkTheme(bool isDark, bool isDarkDimmed = false)
    {
        IsDarkTheme = isDark;
        IsDarkDimmed = isDark && isDarkDimmed;
    }

    public void SetHotKeyRegistrationState(bool succeeded)
    {
        LastHotKeyRegistrationSucceeded = succeeded;
    }

    public void ReportError(string message)
    {
        if (_disposed || string.IsNullOrWhiteSpace(message)) return;
        LastBannerError = message;
        StateChanged?.Invoke();
    }

    public void ReportError(CabiErrorInfo error)
    {
        if (_disposed || error is null) return;
        LastBannerError = LocalizeError(error);
        StateChanged?.Invoke();
    }

    public void ReportException(Exception ex)
    {
        if (_disposed || ex is null) return;
        LastBannerError = LocalizeException(ex);
        StateChanged?.Invoke();
    }

    public void ReloadFromEngine()
    {
        if (_disposed) return;
        Snapshot = Client.GetSnapshot();
        Config = Client.GetConfig();
        _lastConfigSignature = TrySerializeConfigSignature(Config);
        GroupBy = string.IsNullOrWhiteSpace(Config.Ui.GroupBy) ? "REPOSITORY" : Config.Ui.GroupBy;
        SyncShowReadFromConfig(Config);
        Loc.SetLanguage(Config.Ui.Language);
        ClearStaleSelectionIfAccountMissing();
        RefreshDerivedReads();
        NotifyConfigUpdatedIfChanged(Config);
        StateChanged?.Invoke();
    }

    private static string? TrySerializeConfigSignature(ForgeCueConfigDocument config)
    {
        try
        {
            return JsonSerializer.Serialize(config, ForgeCueJson.PatchWriteOptions);
        }
        catch
        {
            return null;
        }
    }

    private void NotifyConfigUpdatedIfChanged(ForgeCueConfigDocument config)
    {
        string? signature = TrySerializeConfigSignature(config);
        if (signature is not null && string.Equals(signature, _lastConfigSignature, StringComparison.Ordinal))
        {
            return;
        }

        _lastConfigSignature = signature;
        ConfigUpdated?.Invoke(config);
    }

    private void SyncShowReadFromConfig(ForgeCueConfigDocument config)
    {
        bool cfgFetchRead = config.Settings.FetchReadNotifications;
        if (cfgFetchRead != _lastConfigFetchRead)
        {
            _lastConfigFetchRead = cfgFetchRead;
            ShowRead = cfgFetchRead;
        }
    }

    private void RefreshSnapshotOnly()
    {
        if (_disposed) return;
        Snapshot = Client.GetSnapshot();
        ClearStaleSelectionIfAccountMissing();
        RefreshDerivedReads();
        StateChanged?.Invoke();
    }

    private void ClearStaleSelectionIfAccountMissing()
    {
        if (!string.IsNullOrWhiteSpace(ActiveAccountId) &&
            !Snapshot.Accounts.Any(a => string.Equals(a.Id, ActiveAccountId, StringComparison.Ordinal)))
        {
            ActiveAccountId = null;
            ActiveRepository = null;
        }
    }

    private void RefreshDerivedReads()
    {
        try
        {
            bool? unreadOnly = (!ShowRead && !Config.Settings.DelayNotificationState) ? true : null;
            FacetCounts = Client.GetFacetCountsFiltered(unreadOnly);
            Containers = Client.GetContainerSummaries();
        }
        catch
        {
            // Keep prior cached counts on transient shutdown race.
        }
    }

    private void OnCoreEvent(CabiStateEvent ev)
    {
        _dispatcher.TryEnqueue(() =>
        {
            if (_disposed) return;

            if (string.Equals(ev.Type, "newNotificationsArrived", StringComparison.Ordinal) &&
                ev.Notifications is { Count: > 0 })
            {
                NewNotificationsArrived?.Invoke(ev.Notifications);
            }

            if (string.Equals(ev.Type, "actionFailed", StringComparison.Ordinal) && ev.Failure is not null)
            {
                LastBannerError = LocalizeError(ev.Failure.Error);
            }

            if (string.Equals(ev.Type, "configChanged", StringComparison.Ordinal))
            {
                Config = Client.GetConfig();
                GroupBy = string.IsNullOrWhiteSpace(Config.Ui.GroupBy) ? "REPOSITORY" : Config.Ui.GroupBy;
                SyncShowReadFromConfig(Config);
                Loc.SetLanguage(Config.Ui.Language);
                NotifyConfigUpdatedIfChanged(Config);
            }

            Snapshot = Client.GetSnapshot();
            ClearStaleSelectionIfAccountMissing();
            RefreshDerivedReads();

            if (string.Equals(ev.Type, "notificationsCleared", StringComparison.Ordinal) &&
                ev.CompositeKeys is { Count: > 0 })
            {
                NotificationsCleared?.Invoke(ev.CompositeKeys, Snapshot.UnreadCount > 0);
            }

            StateChanged?.Invoke();
        });
    }

    private void OnCoreProgress(CabiSyncProgress progress)
    {
        _dispatcher.TryEnqueue(() =>
        {
            if (_disposed) return;
            SyncProgress = progress;
            SyncProgressUpdated?.Invoke(progress);
        });
    }

    private void DispatchRefreshSnapshot()
    {
        _dispatcher.TryEnqueue(() =>
        {
            if (_disposed) return;
            ReloadFromEngine();
        });
    }

    /* ---- Query Selection State ---- */

    public void SelectCategory(string category)
    {
        ActiveCategory = category;
        ActiveAccountId = null;
        ActiveRepository = null;
        StateChanged?.Invoke();
    }

    public void SelectAccount(string accountId)
    {
        ActiveCategory = "all";
        ActiveAccountId = accountId;
        ActiveRepository = null;
        StateChanged?.Invoke();
    }

    public void SelectContainer(string accountId, string repoFullName)
    {
        ActiveCategory = "all";
        ActiveAccountId = accountId;
        ActiveRepository = repoFullName;
        StateChanged?.Invoke();
    }

    public void SetSearchQuery(string query)
    {
        SearchQuery = query ?? string.Empty;
        StateChanged?.Invoke();
    }

    public void ClearSearchAndFilters()
    {
        SearchQuery = string.Empty;
        ActiveCategory = "all";
        ActiveAccountId = null;
        ActiveRepository = null;
        StateChanged?.Invoke();
    }

    public void SetGroupBy(string groupBy)
    {
        if (string.IsNullOrWhiteSpace(groupBy)) return;
        GroupBy = groupBy;

        if (!Snapshot.ConfigStatus.ReadOnly &&
            !string.Equals(Config.Ui.GroupBy, groupBy, StringComparison.OrdinalIgnoreCase))
        {
            AsyncHelper.SafeFireAndForget(
                () => PatchConfigAsync(new { ui = new { groupBy } }),
                ReportException);
            return;
        }

        StateChanged?.Invoke();
    }

    public void SetSortOrder(string sortOrder)
    {
        SortOrder = sortOrder;
        StateChanged?.Invoke();
    }

    public void SetShowRead(bool showRead)
    {
        ShowRead = showRead;
        RefreshDerivedReads();
        StateChanged?.Invoke();
    }

    public void ClearBannerError()
    {
        LastBannerError = null;
        StateChanged?.Invoke();
    }

    public IReadOnlyDictionary<string, CabiAccount> AccountsById()
    {
        var map = new Dictionary<string, CabiAccount>(StringComparer.Ordinal);
        foreach (CabiAccount acct in Snapshot.Accounts)
        {
            map[acct.Id] = acct;
        }
        return map;
    }

    public List<CabiNotificationGroup> QueryCurrentRawGroups()
    {
        var query = new CabiQueryParams
        {
            SearchQuery = string.IsNullOrWhiteSpace(SearchQuery) ? null : SearchQuery.Trim(),
            AccountIds = string.IsNullOrWhiteSpace(ActiveAccountId) ? [] : [ActiveAccountId],
            Repository = ActiveRepository,
            Category = string.Equals(ActiveCategory, "all", StringComparison.OrdinalIgnoreCase) ? null : ActiveCategory,
            UnreadOnly = string.Equals(ActiveCategory, "unread", StringComparison.OrdinalIgnoreCase)
                ? true
                : ((ShowRead || Config.Settings.DelayNotificationState) ? null : true),
            GroupBy = GroupBy,
            SortOrder = SortOrder,
            ApplyAccountFilter = true,
        };

        return Client.QueryGroups(query);
    }

    public List<NotificationGroupViewModel> QueryCurrentGroups(bool? isDarkOverride = null)
    {
        bool dark = isDarkOverride ?? IsDarkTheme;
        bool wrapTitle = Config.Ui.WrapNotificationTitle;
        List<CabiNotificationGroup> rawGroups = QueryCurrentRawGroups();
        IReadOnlyDictionary<string, CabiAccount> accounts = AccountsById();
        bool stickyHeaders = Config.Ui.StickyRepositoryHeaders;
        long nowMs = DateTimeOffset.UtcNow.ToUnixTimeMilliseconds();
        return rawGroups.Select(g => new NotificationGroupViewModel(
            g,
            accounts,
            _providersById,
            Loc,
            dark,
            wrapTitle,
            IsDarkDimmed,
            stickyHeaders,
            IsNotificationInFlight,
            nowMs)).ToList();
    }

    public (List<TrayProviderGroupViewModel> Groups, int RemainingCount) QueryGroupsForFlyout(
        string categorySlug,
        int maxVisibleCards = 3,
        bool? isDarkOverride = null)
    {
        bool dark = isDarkOverride ?? IsDarkTheme;
        bool isAllTab = string.Equals(categorySlug, "all", StringComparison.OrdinalIgnoreCase);
        var query = new CabiQueryParams
        {
            Category = isAllTab ? null : categorySlug,
            UnreadOnly = string.Equals(categorySlug, "unread", StringComparison.OrdinalIgnoreCase) ? true : null,
            GroupBy = "ACCOUNT",
            SortOrder = "updated_desc",
            ApplyAccountFilter = true,
        };

        List<CabiNotificationGroup> rawGroups = Client.QueryGroups(query);
        IReadOnlyDictionary<string, CabiAccount> accounts = AccountsById();
        Dictionary<string, int> forgeCounts = Snapshot.Accounts
            .GroupBy(static a => a.Forge, StringComparer.OrdinalIgnoreCase)
            .ToDictionary(static g => g.Key, static g => g.Count(), StringComparer.OrdinalIgnoreCase);

        int totalCount = rawGroups.Sum(static g => g.Notifications.Count);
        int remainingBudget = Math.Max(0, maxVisibleCards);
        var result = new List<TrayProviderGroupViewModel>();

        foreach (CabiNotificationGroup group in rawGroups)
        {
            if (remainingBudget <= 0)
            {
                break;
            }

            List<CabiNotification> slice = group.Notifications.Take(remainingBudget).ToList();
            if (slice.Count == 0)
            {
                continue;
            }

            remainingBudget -= slice.Count;
            string forge = group.Forge ?? slice[0].Forge;
            string sourceCategory = group.SourceCategory ?? slice[0].SourceCategory;
            string providerName = !string.IsNullOrWhiteSpace(group.Subtitle)
                ? group.Subtitle
                : GetProviderDisplayName(forge);

            int sameForgeCount = forgeCounts.TryGetValue(forge, out int count) ? count : 1;
            if (sameForgeCount > 1 &&
                !string.IsNullOrWhiteSpace(group.AccountId) &&
                accounts.TryGetValue(group.AccountId, out CabiAccount? ownerAcct))
            {
                providerName = $"{providerName} · {NotificationItemViewModel.FormatAccountHandle(ownerAcct)}";
            }

            string iconPathData = FluentIconHelper.ResolveProviderPathData(forge, sourceCategory);

            List<NotificationItemViewModel> vms = slice.Select(n => new NotificationItemViewModel(
                n,
                accounts.TryGetValue(n.AccountId, out CabiAccount? a) ? a : null,
                Loc,
                dark,
                activeGroupBy: null,
                showTrayUnreadDot: isAllTab,
                providerDisplayName: GetProviderDisplayName(n.Forge),
                isInFlight: IsNotificationInFlight(n.CompositeKey))).ToList();

            result.Add(new TrayProviderGroupViewModel(forge, providerName, iconPathData, vms));
        }

        int shownCount = result.Sum(static g => g.Items.Count);
        return (result, Math.Max(0, totalCount - shownCount));
    }

    public ulong GetCategoryCount(string categorySlug)
    {
        if (string.Equals(categorySlug, "all", StringComparison.OrdinalIgnoreCase))
        {
            return (ShowRead || Config.Settings.DelayNotificationState)
                ? Snapshot.TotalCount
                : Snapshot.UnreadCount;
        }
        if (string.Equals(categorySlug, "unread", StringComparison.OrdinalIgnoreCase))
        {
            return Snapshot.UnreadCount;
        }

        CabiFacetEntry? match = FacetCounts.Categories.FirstOrDefault(
            c => string.Equals(c.Key, categorySlug, StringComparison.OrdinalIgnoreCase));
        return match?.Count ?? 0;
    }

    public ulong GetAccountUnreadCount(string accountId)
    {
        CabiFacetEntry? match = Snapshot.PerAccountUnread.FirstOrDefault(
            e => string.Equals(e.Key, accountId, StringComparison.Ordinal));
        return match?.Count ?? 0;
    }

    public bool AccountHasError(string accountId)
    {
        CabiAccountNotifications? bucket = Snapshot.AccountNotifications.FirstOrDefault(
            b => string.Equals(b.AccountId, accountId, StringComparison.Ordinal));
        return bucket is not null && (bucket.Error is not null || bucket.SsoRequired);
    }

    /* ---- Core Actions ---- */

    public async Task RefreshAsync(bool force = false)
    {
        try
        {
            LastBannerError = null;
            Snapshot = await Client.RefreshAsync(force);
            ClearStaleSelectionIfAccountMissing();
            RefreshDerivedReads();
            StateChanged?.Invoke();
        }
        catch (Exception ex)
        {
            LastBannerError = LocalizeException(ex);
            StateChanged?.Invoke();
        }
    }

    public async Task MarkAsReadAsync(NotificationItemViewModel item)
    {
        if (!item.CanMarkRead || !TryBeginInFlight(item.CompositeKey))
        {
            return;
        }

        try
        {
            CabiBulkActionReport report = await Client.MarkAsReadAsync(item.AccountId, [item.Id]);
            if (report.FirstError is not null)
            {
                LastBannerError = LocalizeError(report.FirstError);
            }
            RefreshSnapshotOnly();
        }
        catch (Exception ex)
        {
            LastBannerError = LocalizeException(ex);
            StateChanged?.Invoke();
        }
        finally
        {
            EndInFlight(item.CompositeKey);
        }
    }

    public async Task<bool> MarkAsDoneAsync(
        NotificationItemViewModel item,
        Func<Task<bool>>? confirmDestructiveAsync = null)
    {
        if (!item.CanMarkDone || !TryBeginInFlight(item.CompositeKey))
        {
            return false;
        }

        try
        {
            if (item.IsDestructiveDone)
            {
                if (confirmDestructiveAsync is null || !await confirmDestructiveAsync())
                {
                    return false;
                }
            }

            CabiBulkActionReport report = await Client.MarkAsDoneAsync(item.AccountId, [item.Id]);
            if (report.FirstError is not null)
            {
                LastBannerError = LocalizeError(report.FirstError);
            }
            RefreshSnapshotOnly();
            return report.FailedIds.Count == 0;
        }
        catch (Exception ex)
        {
            LastBannerError = LocalizeException(ex);
            StateChanged?.Invoke();
            return false;
        }
        finally
        {
            EndInFlight(item.CompositeKey);
        }
    }

    public async Task ResolveNotificationAsync(NotificationItemViewModel item)
    {
        if (!item.CanResolve || !TryBeginInFlight(item.CompositeKey))
        {
            return;
        }

        try
        {
            CabiBulkActionReport report = await Client.ResolveNotificationsAsync(item.AccountId, [item.Id]);
            if (report.FirstError is not null)
            {
                LastBannerError = LocalizeError(report.FirstError);
            }
            RefreshSnapshotOnly();
        }
        catch (Exception ex)
        {
            LastBannerError = LocalizeException(ex);
            StateChanged?.Invoke();
        }
        finally
        {
            EndInFlight(item.CompositeKey);
        }
    }

    public async Task UnsubscribeAsync(NotificationItemViewModel item)
    {
        if (!item.CanUnsubscribe || !TryBeginInFlight(item.CompositeKey))
        {
            return;
        }

        try
        {
            await Client.UnsubscribeAsync(item.AccountId, item.Id);
            RefreshSnapshotOnly();
        }
        catch (Exception ex)
        {
            LastBannerError = LocalizeException(ex);
            StateChanged?.Invoke();
        }
        finally
        {
            EndInFlight(item.CompositeKey);
        }
    }

    public async Task OpenNotificationAsync(NotificationItemViewModel item)
    {
        try
        {
            // Rust Core `open` already launches the resolved URL via SystemUrlOpener.
            _ = await Client.OpenNotificationAsync(item.AccountId, item.Id);
            RefreshSnapshotOnly();
        }
        catch (Exception ex)
        {
            LastBannerError = LocalizeException(ex);
            StateChanged?.Invoke();
        }
    }

    public async Task<bool> CopyNotificationLinkAsync(NotificationItemViewModel item)
    {
        try
        {
            string url = await Client.ResolveNotificationUrlAsync(item.AccountId, item.Id, shareable: true);
            var pkg = new DataPackage();
            pkg.SetText(url);
            Clipboard.SetContent(pkg);
            StatusMessagePublished?.Invoke(Loc.Get("Status_LinkCopied"));
            return true;
        }
        catch (Exception ex)
        {
            LastBannerError = LocalizeException(ex);
            StateChanged?.Invoke();
            return false;
        }
    }

    public async Task MarkGroupAsync(NotificationGroupViewModel group, bool asDone)
    {
        if (!group.CanBulkAct || string.IsNullOrWhiteSpace(group.AccountId))
        {
            return;
        }

        try
        {
            CabiBulkActionReport report = await Client.MarkRepositoryAsync(group.AccountId, group.RawGroupTitle, asDone);
            if (report.FirstError is not null)
            {
                LastBannerError = LocalizeError(report.FirstError);
            }
            RefreshSnapshotOnly();
        }
        catch (Exception ex)
        {
            LastBannerError = LocalizeException(ex);
            StateChanged?.Invoke();
        }
    }

    public async Task MarkAllAsync(bool asDone)
    {
        try
        {
            CabiBulkActionReport report = await Client.MarkAllAsync(asDone);
            if (report.FirstError is not null)
            {
                LastBannerError = LocalizeError(report.FirstError);
            }
            RefreshSnapshotOnly();
        }
        catch (Exception ex)
        {
            LastBannerError = LocalizeException(ex);
            StateChanged?.Invoke();
        }
    }

    public async Task<ForgeCueConfigDocument> PatchConfigAsync(object patch)
    {
        ForgeCueConfigDocument updated = await Client.PatchConfigAsync(patch);
        ApplyUpdatedConfig(updated);
        return updated;
    }

    public ForgeCueConfigDocument PatchConfig(object patch)
    {
        ForgeCueConfigDocument updated = Client.PatchConfig(patch);
        ApplyUpdatedConfig(updated);
        return updated;
    }

    private void ApplyUpdatedConfig(ForgeCueConfigDocument updated)
    {
        if (_disposed) return;
        Config = updated;
        GroupBy = string.IsNullOrWhiteSpace(Config.Ui.GroupBy) ? GroupBy : Config.Ui.GroupBy;
        SyncShowReadFromConfig(Config);
        Loc.SetLanguage(Config.Ui.Language);
        NotifyConfigUpdatedIfChanged(Config);
        StateChanged?.Invoke();
    }

    public static void OpenExternalUrl(string? url)
    {
        if (string.IsNullOrWhiteSpace(url)) return;
        if (!Uri.TryCreate(url, UriKind.Absolute, out Uri? uri) ||
            (uri.Scheme != Uri.UriSchemeHttp && uri.Scheme != Uri.UriSchemeHttps))
        {
            return;
        }

        try
        {
            Process.Start(new ProcessStartInfo(uri.ToString()) { UseShellExecute = true });
        }
        catch
        {
            // Ignore shell launch errors.
        }
    }

    public async ValueTask DisposeAsync()
    {
        if (_disposed) return;
        _disposed = true;

        try
        {
            _relativeTimeTimer.Stop();
            _relativeTimeTimer.Tick -= OnRelativeTimeTimerTick;
        }
        catch
        {
            // Ignore timer teardown errors if dispatcher already shut down.
        }

        ForgeCueSubscriptionHandle? sub = _subscription;
        _subscription = null;
        if (sub is not null)
        {
            sub.Dispose();
            try
            {
                await Task.WhenAny(sub.DroppedTask, Task.Delay(TimeSpan.FromSeconds(2))).ConfigureAwait(false);
            }
            catch
            {
                // Bounded best-effort wait for native observer drop before engine teardown.
            }
        }

        await Client.DisposeAsync().ConfigureAwait(false);
    }
}
