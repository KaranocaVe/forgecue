using System.Diagnostics;
using ForgeCue.App.Services;
using ForgeCue.Core;
using Microsoft.UI;
using Microsoft.UI.Dispatching;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Controls.Primitives;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Shapes;
using Windows.ApplicationModel.DataTransfer;
using Windows.Foundation;
using Windows.UI;

namespace ForgeCue.App.ViewModels;

/// <summary>
/// Central UI-thread coordinator wrapping <see cref="ForgeCueClient"/>.
/// Delegates 100% of query, filter, grouping, capability, and sync execution to Rust Core.
/// </summary>
public sealed class AppStateController : IAsyncDisposable
{
    private readonly DispatcherQueue _dispatcher;
    private ForgeCueSubscriptionHandle? _subscription;
    private int _isDialogOpen;
    private bool _lastConfigFetchRead;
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
    public bool IsDarkDimmed { get; private set; }
    public bool LastHotKeyRegistrationSucceeded { get; private set; } = true;

    public bool HasAnyNonDestructiveDoneAccount => Snapshot.Accounts.Any(a =>
        a.Capabilities.MarkAsDone &&
        !string.Equals(a.Capabilities.DoneSemantics, "delete_remote", StringComparison.OrdinalIgnoreCase) &&
        !string.Equals(a.Capabilities.DoneSemantics, "none", StringComparison.OrdinalIgnoreCase) &&
        !string.Equals(a.Capabilities.DoneSemantics, "unsupported", StringComparison.OrdinalIgnoreCase));

    public event Action? StateChanged;
    public event Action<CabiSyncProgress>? SyncProgressUpdated;
    public event Action<ForgeCueConfigDocument>? ConfigUpdated;
    public event Action<IReadOnlyList<CabiNotification>>? NewNotificationsArrived;
    public event Action<IReadOnlyList<string>, bool>? NotificationsCleared;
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
        Config = Client.GetConfig();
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
        UpdateAppModalSmokeResources(isDark);
    }

    public static void UpdateAppModalSmokeResources(bool isDarkEffective)
    {
        try
        {
            if (Application.Current?.Resources is not ResourceDictionary appRes)
            {
                return;
            }

            if (FluentIconHelper.IsHighContrast())
            {
                appRes.Remove("ContentDialogSmokeFill");
                appRes.Remove("SmokeFillColorDefaultBrush");
                appRes.Remove("ContentDialogLightDismissOverlayBackground");
                appRes.Remove("PopupLightDismissOverlayBackground");
                return;
            }

            Color smokeColor = isDarkEffective
                ? Color.FromArgb(0x73, 0x00, 0x00, 0x00)
                : Color.FromArgb(0x4D, 0x00, 0x00, 0x00);
            var smokeBrush = new SolidColorBrush(smokeColor);
            var transparentBrush = new SolidColorBrush(Colors.Transparent);

            appRes["ContentDialogSmokeFill"] = smokeBrush;
            appRes["SmokeFillColorDefaultBrush"] = smokeBrush;
            appRes["ContentDialogLightDismissOverlayBackground"] = transparentBrush;
            appRes["PopupLightDismissOverlayBackground"] = smokeBrush;
        }
        catch
        {
            // Ignore resource update failures during shutdown.
        }
    }

    /// <summary>
    /// Prepares every <see cref="ContentDialog"/> with explicit XamlRoot, theme, dark-safe modal smoke
    /// scrim (preventing bright milky Light-OS scrims over Dark windows), Dark Dimmed surface cohesion,
    /// and destructive primary button styling while preserving <see cref="ContentDialogButton.Close"/>
    /// as the safe default for destructive confirmations.
    /// </summary>
    public void PrepareDialog(
        ContentDialog dialog,
        XamlRoot xamlRoot,
        ElementTheme requestedTheme,
        bool isDestructive = false)
    {
        dialog.XamlRoot = xamlRoot;
        dialog.RequestedTheme = requestedTheme;
        dialog.CornerRadius = new CornerRadius(8);

        bool isDarkEffective = requestedTheme == ElementTheme.Dark ||
            (requestedTheme == ElementTheme.Default && IsDarkTheme);

        UpdateAppModalSmokeResources(isDarkEffective);

        if (!FluentIconHelper.IsHighContrast())
        {
            Color smokeColor = isDarkEffective
                ? Color.FromArgb(0x73, 0x00, 0x00, 0x00)
                : Color.FromArgb(0x4D, 0x00, 0x00, 0x00);
            var smokeBrush = new SolidColorBrush(smokeColor);
            var transparentBrush = new SolidColorBrush(Colors.Transparent);

            dialog.Resources["ContentDialogSmokeFill"] = smokeBrush;
            dialog.Resources["SmokeFillColorDefaultBrush"] = smokeBrush;
            dialog.Resources["ContentDialogLightDismissOverlayBackground"] = transparentBrush;
            dialog.Resources["PopupLightDismissOverlayBackground"] = smokeBrush;

            if (IsDarkDimmed && isDarkEffective)
            {
                dialog.Resources["ContentDialogBackground"] = new SolidColorBrush(Color.FromArgb(255, 0x22, 0x27, 0x2E));
                dialog.Resources["ContentDialogTopOverlay"] = new SolidColorBrush(Color.FromArgb(255, 0x2D, 0x33, 0x3B));
                dialog.Resources["ContentDialogBorderBrush"] = new SolidColorBrush(Color.FromArgb(255, 0x44, 0x4C, 0x56));
                dialog.Resources["ContentDialogSeparatorBorderBrush"] = new SolidColorBrush(Color.FromArgb(255, 0x37, 0x3E, 0x47));
                foreach ((string key, Color color) in FluentIconHelper.DarkDimmedSurfaceResources)
                {
                    dialog.Resources[key] = new SolidColorBrush(color);
                }
            }

            // Ensure PopupRoot never paints a milky Light-OS LightDismissOverlay when ForgeCue is Dark,
            // and enforce the exact SmokeLayerBackground fill directly on the realized dialog template.
            TypedEventHandler<ContentDialog, ContentDialogOpenedEventArgs>? onOpened = null;
            onOpened = (sender, _) =>
            {
                sender.Opened -= onOpened;
                try
                {
                    if (sender.XamlRoot is not null)
                    {
                        foreach (Popup popup in VisualTreeHelper.GetOpenPopupsForXamlRoot(sender.XamlRoot))
                        {
                            if (ReferenceEquals(popup.Child, sender) || !popup.IsLightDismissEnabled)
                            {
                                popup.RequestedTheme = requestedTheme;
                                popup.LightDismissOverlayMode = LightDismissOverlayMode.Off;
                            }
                        }
                    }

                    if (!FluentIconHelper.IsHighContrast())
                    {
                        Rectangle? smokeRect = FindNamedVisualChild<Rectangle>(sender, "SmokeLayerBackground");
                        if (smokeRect is not null)
                        {
                            smokeRect.Fill = new SolidColorBrush(smokeColor);
                        }
                    }
                }
                catch
                {
                    // Ignore transient visual tree teardown races.
                }
            };
            dialog.Opened += onOpened;
        }

        if (isDestructive)
        {
            if (Application.Current?.Resources.TryGetValue("DestructiveButtonStyle", out object? res) == true &&
                res is Style destructiveStyle)
            {
                dialog.PrimaryButtonStyle = destructiveStyle;
            }
            dialog.DefaultButton = ContentDialogButton.Close;
        }
    }

    private static T? FindNamedVisualChild<T>(DependencyObject root, string name) where T : FrameworkElement
    {
        int count = VisualTreeHelper.GetChildrenCount(root);
        for (int i = 0; i < count; i++)
        {
            DependencyObject child = VisualTreeHelper.GetChild(root, i);
            if (child is T typed && string.Equals(typed.Name, name, StringComparison.Ordinal))
            {
                return typed;
            }
            T? nested = FindNamedVisualChild<T>(child, name);
            if (nested is not null)
            {
                return nested;
            }
        }
        return null;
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

    public async Task<ContentDialogResult?> TryShowContentDialogAsync(ContentDialog dialog)
    {
        if (_disposed || Interlocked.CompareExchange(ref _isDialogOpen, 1, 0) != 0)
        {
            return null;
        }

        try
        {
            return await dialog.ShowAsync();
        }
        finally
        {
            Interlocked.Exchange(ref _isDialogOpen, 0);
        }
    }

    public void ReloadFromEngine()
    {
        if (_disposed) return;
        Snapshot = Client.GetSnapshot();
        Config = Client.GetConfig();
        GroupBy = string.IsNullOrWhiteSpace(Config.Ui.GroupBy) ? "REPOSITORY" : Config.Ui.GroupBy;
        SyncShowReadFromConfig(Config);
        Loc.SetLanguage(Config.Ui.Language);
        ClearStaleSelectionIfAccountMissing();
        RefreshDerivedReads();
        ConfigUpdated?.Invoke(Config);
        StateChanged?.Invoke();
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
                GroupBy = string.IsNullOrWhiteSpace(Config.Ui.GroupBy) ? "REPOSITORY" : Config.Ui.GroupBy;
                SyncShowReadFromConfig(Config);
                Loc.SetLanguage(Config.Ui.Language);
                ConfigUpdated?.Invoke(Config);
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

    public void SetGroupBy(string groupBy)
    {
        if (string.IsNullOrWhiteSpace(groupBy)) return;
        GroupBy = groupBy;

        if (!string.Equals(Config.Ui.GroupBy, groupBy, StringComparison.OrdinalIgnoreCase))
        {
            try
            {
                ForgeCueConfigDocument cfg = Client.GetConfig();
                cfg.Ui.GroupBy = groupBy;
                SaveConfig(cfg);
                return;
            }
            catch (Exception ex)
            {
                LastBannerError = ex.Message;
            }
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
        bool wrapTitle = Config.Ui.WrapNotificationTitle;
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

        List<CabiNotificationGroup> rawGroups = Client.QueryGroups(query);
        IReadOnlyDictionary<string, CabiAccount> accounts = AccountsById();
        return rawGroups.Select(g => new NotificationGroupViewModel(g, accounts, Loc, dark, wrapTitle)).ToList();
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
            RefreshSnapshotOnly();
        }
        catch (Exception ex)
        {
            LastBannerError = ex.Message;
            StateChanged?.Invoke();
        }
    }

    public ContentDialog CreateGotifyDeleteConfirmDialog(XamlRoot xamlRoot, ElementTheme theme)
    {
        var dialog = new ContentDialog
        {
            Title = Loc.Get("Confirm_DeleteGotifyTitle"),
            Content = Loc.Get("Confirm_DeleteGotifyBody"),
            PrimaryButtonText = Loc.Get("Action_DeleteMessage"),
            CloseButtonText = Loc.Get("Action_Cancel"),
            DefaultButton = ContentDialogButton.Close,
        };
        PrepareDialog(dialog, xamlRoot, theme, isDestructive: true);
        return dialog;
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

        if (item.IsDestructiveDone)
        {
            if (xamlRoot is null)
            {
                return false;
            }

            ContentDialog dialog = CreateGotifyDeleteConfirmDialog(xamlRoot, theme);
            ContentDialogResult? result = await TryShowContentDialogAsync(dialog);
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
            RefreshSnapshotOnly();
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
            RefreshSnapshotOnly();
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
            RefreshSnapshotOnly();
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
            // Rust Core `open` already launches the resolved URL via SystemUrlOpener.
            _ = await Client.OpenNotificationAsync(item.AccountId, item.Id);
            RefreshSnapshotOnly();
        }
        catch (Exception ex)
        {
            LastBannerError = ex.Message;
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
            LastBannerError = ex.Message;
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
                LastBannerError = report.FirstError.Message;
            }
            RefreshSnapshotOnly();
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
            RefreshSnapshotOnly();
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
        SyncShowReadFromConfig(Config);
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
