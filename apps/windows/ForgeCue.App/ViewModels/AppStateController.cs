using System.Diagnostics;
using ForgeCue.App.Services;
using ForgeCue.Core;
using Microsoft.UI.Dispatching;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Windows.ApplicationModel.DataTransfer;

namespace ForgeCue.App.ViewModels;

/// <summary>
/// Central UI-thread coordinator wrapping <see cref="ForgeCueClient"/>.
/// Delegates 100% of query, filter, grouping, capability, and sync execution to Rust Core.
/// </summary>
public sealed class AppStateController : IAsyncDisposable
{
    private readonly DispatcherQueue _dispatcher;
    private ForgeCueSubscriptionHandle? _subscription;
    private bool _disposed;

    public ForgeCueClient Client { get; }
    public LocalizationService Loc { get; }

    public CabiStateSnapshot Snapshot { get; private set; } = new();
    public List<CabiProviderDescriptor> Providers { get; private set; } = [];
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

    public event Action? StateChanged;
    public event Action<CabiSyncProgress>? SyncProgressUpdated;
    public event Action<ForgeCueConfigDocument>? ConfigUpdated;
    public event Action<IReadOnlyList<CabiNotification>>? NewNotificationsArrived;
    public event Action<string>? StatusMessagePublished;

    public AppStateController(
        ForgeCueClient client,
        LocalizationService loc,
        DispatcherQueue dispatcher)
    {
        Client = client;
        Loc = loc;
        _dispatcher = dispatcher;
    }

    public async Task InitializeAsync()
    {
        await Client.StartAsync();

        Providers = Client.ListProviders();
        Config = Client.GetConfig();
        GroupBy = string.IsNullOrWhiteSpace(Config.Ui.GroupBy) ? "REPOSITORY" : Config.Ui.GroupBy;
        ShowRead = Config.Settings.FetchReadNotifications;
        Loc.SetLanguage(Config.Ui.Language);

        _subscription = Client.Subscribe(
            onEvent: OnCoreEvent,
            onProgress: OnCoreProgress,
            onResync: _ => DispatchRefreshSnapshot());

        Snapshot = _subscription.InitialSnapshot;
        RefreshDerivedReads();
        StateChanged?.Invoke();
    }

    public void SetEffectiveDarkTheme(bool isDark)
    {
        IsDarkTheme = isDark;
    }

    public void ReloadFromEngine()
    {
        if (_disposed) return;
        Snapshot = Client.GetSnapshot();
        Config = Client.GetConfig();
        RefreshDerivedReads();
        StateChanged?.Invoke();
    }

    private void RefreshDerivedReads()
    {
        try
        {
            FacetCounts = Client.GetFacetCounts();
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
                LastBannerError = ev.Failure.Error.Message;
            }

            if (string.Equals(ev.Type, "configChanged", StringComparison.Ordinal))
            {
                Config = Client.GetConfig();
                Loc.SetLanguage(Config.Ui.Language);
                ConfigUpdated?.Invoke(Config);
            }

            Snapshot = Client.GetSnapshot();
            RefreshDerivedReads();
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

    public void SetGroupBy(string groupBy)
    {
        GroupBy = groupBy;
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

    public List<NotificationGroupViewModel> QueryCurrentGroups(bool? isDarkOverride = null)
    {
        bool dark = isDarkOverride ?? IsDarkTheme;
        var query = new CabiQueryParams
        {
            SearchQuery = string.IsNullOrWhiteSpace(SearchQuery) ? null : SearchQuery.Trim(),
            AccountIds = string.IsNullOrWhiteSpace(ActiveAccountId) ? [] : [ActiveAccountId],
            Repository = ActiveRepository,
            Category = string.Equals(ActiveCategory, "all", StringComparison.OrdinalIgnoreCase) ? null : ActiveCategory,
            UnreadOnly = ShowRead ? null : (ActiveCategory == "unread" ? true : null),
            GroupBy = GroupBy,
            SortOrder = SortOrder,
            ApplyAccountFilter = true,
        };

        List<CabiNotificationGroup> rawGroups = Client.QueryGroups(query);
        IReadOnlyDictionary<string, CabiAccount> accounts = AccountsById();
        return rawGroups.Select(g => new NotificationGroupViewModel(g, accounts, Loc, dark)).ToList();
    }

    public List<NotificationItemViewModel> QueryFlatForFlyout(
        string categorySlug,
        uint limit = 30,
        bool? isDarkOverride = null)
    {
        bool dark = isDarkOverride ?? IsDarkTheme;
        bool isAllTab = string.Equals(categorySlug, "all", StringComparison.OrdinalIgnoreCase);
        var query = new CabiQueryParams
        {
            Category = isAllTab ? null : categorySlug,
            UnreadOnly = string.Equals(categorySlug, "unread", StringComparison.OrdinalIgnoreCase) ? true : null,
            SortOrder = "updated_desc",
            ApplyAccountFilter = true,
            Limit = limit,
        };

        List<CabiNotification> items = Client.QueryNotifications(query);
        IReadOnlyDictionary<string, CabiAccount> accounts = AccountsById();
        return items.Select(n => new NotificationItemViewModel(
            n,
            accounts.TryGetValue(n.AccountId, out CabiAccount? a) ? a : null,
            Loc,
            dark,
            activeGroupBy: null,
            showTrayUnreadDot: isAllTab)).ToList();
    }

    public ulong GetCategoryCount(string categorySlug)
    {
        if (string.Equals(categorySlug, "all", StringComparison.OrdinalIgnoreCase))
        {
            return Snapshot.TotalCount;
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
            RefreshDerivedReads();
            StateChanged?.Invoke();
        }
        catch (Exception ex)
        {
            LastBannerError = ex.Message;
            StateChanged?.Invoke();
        }
    }

    public async Task MarkAsReadAsync(NotificationItemViewModel item)
    {
        try
        {
            CabiBulkActionReport report = await Client.MarkAsReadAsync(item.AccountId, [item.Id]);
            if (report.FirstError is not null)
            {
                LastBannerError = report.FirstError.Message;
            }
            ReloadFromEngine();
        }
        catch (Exception ex)
        {
            LastBannerError = ex.Message;
            StateChanged?.Invoke();
        }
    }

    public async Task<bool> MarkAsDoneAsync(
        NotificationItemViewModel item,
        XamlRoot? xamlRoot,
        ElementTheme theme)
    {
        if (!item.SupportsDone)
        {
            return false;
        }

        if (item.IsDestructiveDone && xamlRoot is not null)
        {
            var dialog = new ContentDialog
            {
                XamlRoot = xamlRoot,
                RequestedTheme = theme,
                Title = Loc.Get("Confirm_DeleteGotifyTitle"),
                Content = Loc.Get("Confirm_DeleteGotifyBody"),
                PrimaryButtonText = Loc.Get("Action_DeleteMessage"),
                CloseButtonText = Loc.Get("Action_Cancel"),
                DefaultButton = ContentDialogButton.Close,
            };

            ContentDialogResult result = await dialog.ShowAsync();
            if (result != ContentDialogResult.Primary)
            {
                return false;
            }
        }

        try
        {
            CabiBulkActionReport report = await Client.MarkAsDoneAsync(item.AccountId, [item.Id]);
            if (report.FirstError is not null)
            {
                LastBannerError = report.FirstError.Message;
            }
            ReloadFromEngine();
            return report.FailedIds.Count == 0;
        }
        catch (Exception ex)
        {
            LastBannerError = ex.Message;
            StateChanged?.Invoke();
            return false;
        }
    }

    public async Task ResolveNotificationAsync(NotificationItemViewModel item)
    {
        if (!item.SupportsResolve) return;
        try
        {
            CabiBulkActionReport report = await Client.ResolveNotificationsAsync(item.AccountId, [item.Id]);
            if (report.FirstError is not null)
            {
                LastBannerError = report.FirstError.Message;
            }
            ReloadFromEngine();
        }
        catch (Exception ex)
        {
            LastBannerError = ex.Message;
            StateChanged?.Invoke();
        }
    }

    public async Task UnsubscribeAsync(NotificationItemViewModel item)
    {
        if (!item.SupportsUnsubscribe) return;
        try
        {
            await Client.UnsubscribeAsync(item.AccountId, item.Id);
            ReloadFromEngine();
        }
        catch (Exception ex)
        {
            LastBannerError = ex.Message;
            StateChanged?.Invoke();
        }
    }

    public async Task OpenNotificationAsync(NotificationItemViewModel item)
    {
        try
        {
            string url = await Client.OpenNotificationAsync(item.AccountId, item.Id);
            OpenExternalUrl(url);
            ReloadFromEngine();
        }
        catch (Exception ex)
        {
            LastBannerError = ex.Message;
            StateChanged?.Invoke();
        }
    }

    public async Task CopyNotificationLinkAsync(NotificationItemViewModel item)
    {
        try
        {
            string url = await Client.ResolveNotificationUrlAsync(item.AccountId, item.Id, shareable: true);
            var pkg = new DataPackage();
            pkg.SetText(url);
            Clipboard.SetContent(pkg);
            StatusMessagePublished?.Invoke(Loc.Get("Status_LinkCopied"));
        }
        catch (Exception ex)
        {
            LastBannerError = ex.Message;
            StateChanged?.Invoke();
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
                LastBannerError = report.FirstError.Message;
            }
            ReloadFromEngine();
        }
        catch (Exception ex)
        {
            LastBannerError = ex.Message;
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
                LastBannerError = report.FirstError.Message;
            }
            ReloadFromEngine();
        }
        catch (Exception ex)
        {
            LastBannerError = ex.Message;
            StateChanged?.Invoke();
        }
    }

    public ForgeCueConfigDocument SaveConfig(ForgeCueConfigDocument config)
    {
        Config = Client.UpdateConfig(config);
        GroupBy = string.IsNullOrWhiteSpace(Config.Ui.GroupBy) ? GroupBy : Config.Ui.GroupBy;
        ShowRead = Config.Settings.FetchReadNotifications;
        Loc.SetLanguage(Config.Ui.Language);
        ConfigUpdated?.Invoke(Config);
        StateChanged?.Invoke();
        return Config;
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
        _subscription?.Dispose();
        _subscription = null;
        await Client.DisposeAsync();
    }
}
