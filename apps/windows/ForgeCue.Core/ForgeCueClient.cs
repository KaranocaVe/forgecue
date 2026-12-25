using System.Runtime.InteropServices;
using System.Text.Json;

namespace ForgeCue.Core;

/// <summary>
/// Optional observer interface for ForgeCue engine state events, sync progress, and resync signals.
/// </summary>
public interface IForgeCueEventObserver
{
    void OnStateEvent(CabiStateEvent stateEvent);
    void OnSyncProgress(CabiSyncProgress progress);
    void OnResyncRequired(ulong latestRevision);
    void OnSubscriptionClosed() { }
}

/// <summary>
/// Owned native handle for an active GitHub OAuth Device Flow session.
/// The RFC 8628 <c>device_code</c> remains exclusively inside Rust memory.
/// </summary>
public sealed class ForgeCueDeviceFlowSession : IDisposable
{
    private nint _handle;

    public CabiDeviceFlowInfo Info { get; private set; }

    internal ForgeCueDeviceFlowSession(nint handle, CabiDeviceFlowInfo info)
    {
        _handle = handle;
        Info = info;
    }

    internal nint DangerousGetHandle()
    {
        nint h = Volatile.Read(ref _handle);
        ObjectDisposedException.ThrowIf(h == 0, this);
        return h;
    }

    /// <summary>
    /// Reads the latest session metadata (including any <c>slow_down</c> interval updates) from Rust.
    /// </summary>
    public CabiDeviceFlowInfo RefreshInfo()
    {
        nint h = DangerousGetHandle();
        ForgeCueJsonResult res = NativeMethods.forgecue_device_flow_session_info(h);
        Info = ForgeCueClient.ConsumeJsonResult<CabiDeviceFlowInfo>(res);
        return Info;
    }

    public void Dispose()
    {
        nint h = Interlocked.Exchange(ref _handle, 0);
        if (h != 0)
        {
            NativeMethods.forgecue_device_flow_session_free(h);
        }
    }
}

/// <summary>
/// Owned native handle for a live event subscription.
/// </summary>
public sealed class ForgeCueSubscriptionHandle : IDisposable
{
    private nint _handle;
    private readonly SubscriptionCallbackContext _context;

    public CabiStateSnapshot InitialSnapshot { get; }
    public bool IsDropped => _context.IsDropped;
    public Task DroppedTask => _context.DroppedTask;

    internal ForgeCueSubscriptionHandle(
        nint handle,
        CabiStateSnapshot initialSnapshot,
        SubscriptionCallbackContext context)
    {
        _handle = handle;
        InitialSnapshot = initialSnapshot;
        _context = context;
    }

    public void Unsubscribe()
    {
        nint h = Volatile.Read(ref _handle);
        if (h != 0)
        {
            NativeMethods.forgecue_subscription_unsubscribe(h);
        }
    }

    public void Dispose()
    {
        nint h = Interlocked.Exchange(ref _handle, 0);
        if (h != 0)
        {
            NativeMethods.forgecue_subscription_unsubscribe(h);
            NativeMethods.forgecue_subscription_free(h);
        }
    }
}

internal sealed class SubscriptionCallbackContext
{
    private readonly Action<CabiStateEvent>? _onEvent;
    private readonly Action<CabiSyncProgress>? _onProgress;
    private readonly Action<ulong>? _onResync;
    private readonly Action? _onDropped;
    private readonly TaskCompletionSource _droppedTcs = new(TaskCreationOptions.RunContinuationsAsynchronously);
    private int _dropped;

    public bool IsDropped => Volatile.Read(ref _dropped) != 0;
    public Task DroppedTask => _droppedTcs.Task;

    public SubscriptionCallbackContext(
        Action<CabiStateEvent>? onEvent,
        Action<CabiSyncProgress>? onProgress,
        Action<ulong>? onResync,
        Action? onDropped)
    {
        _onEvent = onEvent;
        _onProgress = onProgress;
        _onResync = onResync;
        _onDropped = onDropped;
    }

    public void DispatchEvent(string json)
    {
        if (_onEvent is null)
        {
            return;
        }

        CabiStateEvent? ev = JsonSerializer.Deserialize<CabiStateEvent>(json, ForgeCueJson.ReadOptions);
        if (ev is not null)
        {
            _onEvent(ev);
        }
    }

    public void DispatchProgress(string json)
    {
        if (_onProgress is null)
        {
            return;
        }

        CabiSyncProgress? progress = JsonSerializer.Deserialize<CabiSyncProgress>(json, ForgeCueJson.ReadOptions);
        if (progress is not null)
        {
            _onProgress(progress);
        }
    }

    public void DispatchResync(ulong latestRevision)
    {
        _onResync?.Invoke(latestRevision);
    }

    public void NotifyDropped()
    {
        if (Interlocked.Exchange(ref _dropped, 1) == 0)
        {
            try
            {
                _onDropped?.Invoke();
            }
            finally
            {
                _droppedTcs.TrySetResult();
            }
        }
    }
}

/// <summary>
/// Thread-safe managed wrapper around <c>ForgeCueEngine*</c> in <c>forgecue_cabi.dll</c>.
/// Zero business logic lives in C#; all notification, filter, grouping, capability, and sync
/// semantics are delegated to the shared Rust Core.
/// </summary>
public sealed class ForgeCueClient : IAsyncDisposable, IDisposable
{
    private nint _engine;
    private int _disposed;

    public event Action<CabiStateEvent>? StateEventReceived;
    public event Action<CabiSyncProgress>? SyncProgressChanged;
    public event Action<ulong>? ResyncRequired;

    /// <summary>
    /// Returns the static contract version exported by <c>forgecue_cabi</c> (e.g. <c>"0.6.0"</c>).
    /// </summary>
    public static string ContractVersion
    {
        get
        {
            nint ptr = NativeMethods.forgecue_cabi_contract_version();
            return Marshal.PtrToStringUTF8(ptr) ?? string.Empty;
        }
    }

    /// <summary>
    /// Number of currently live native <c>ForgeCueEngine</c> instances (useful for leak checks).
    /// </summary>
    public static ulong ActiveEngineCount => NativeMethods.forgecue_cabi_active_engine_count();

    public ForgeCueClient(CabiEngineConfig? config = null)
    {
        string? cfgJson = config is null
            ? null
            : JsonSerializer.Serialize(config, ForgeCueJson.WriteOptions);

        nint engine = NativeMethods.forgecue_engine_new(cfgJson, out nint errorPtr);
        if (engine == 0)
        {
            string? errJson = TakeOwnedString(errorPtr);
            throw ForgeCueException.FromErrorJson(errJson);
        }

        if (errorPtr != 0)
        {
            NativeMethods.forgecue_string_free(errorPtr);
        }

        _engine = engine;
    }

    private nint RequireEngine()
    {
        nint h = Volatile.Read(ref _engine);
        ObjectDisposedException.ThrowIf(h == 0, this);
        return h;
    }

    public bool IsRunning
    {
        get
        {
            nint h = Volatile.Read(ref _engine);
            return h != 0 && NativeMethods.forgecue_engine_is_running(h) != 0;
        }
    }

    /* ---- Lifecycle ---- */

    public Task StartAsync()
    {
        nint engine = RequireEngine();
        unsafe
        {
            return InvokeVoidAsync((cb, ud) => NativeMethods.forgecue_engine_start(engine, cb, ud));
        }
    }

    public Task ShutdownAsync()
    {
        nint engine = RequireEngine();
        return InvokeShutdownRaw(engine);
    }

    private static Task InvokeShutdownRaw(nint engine)
    {
        unsafe
        {
            return InvokeVoidAsync((cb, ud) => NativeMethods.forgecue_engine_shutdown(engine, cb, ud));
        }
    }

    /* ---- Subscriptions ---- */

    public ForgeCueSubscriptionHandle Subscribe(IForgeCueEventObserver? observer = null)
    {
        return Subscribe(
            ev =>
            {
                observer?.OnStateEvent(ev);
                StateEventReceived?.Invoke(ev);
            },
            progress =>
            {
                observer?.OnSyncProgress(progress);
                SyncProgressChanged?.Invoke(progress);
            },
            rev =>
            {
                observer?.OnResyncRequired(rev);
                ResyncRequired?.Invoke(rev);
            },
            () => observer?.OnSubscriptionClosed());
    }

    public ForgeCueSubscriptionHandle Subscribe(
        Action<CabiStateEvent>? onEvent,
        Action<CabiSyncProgress>? onProgress = null,
        Action<ulong>? onResync = null,
        Action? onDropped = null)
    {
        nint engine = RequireEngine();
        var ctx = new SubscriptionCallbackContext(onEvent, onProgress, onResync, onDropped);
        GCHandle gcHandle = GCHandle.Alloc(ctx);
        nint userData = GCHandle.ToIntPtr(gcHandle);

        nint sub;
        nint errorPtr;
        unsafe
        {
            sub = NativeMethods.forgecue_engine_subscribe(
                engine,
                &NativeMethods.SubscriptionEventTrampoline,
                &NativeMethods.SubscriptionProgressTrampoline,
                &NativeMethods.SubscriptionResyncTrampoline,
                &NativeMethods.SubscriptionDropTrampoline,
                userData,
                out errorPtr);
        }

        if (sub == 0)
        {
            // Per header contract, on failure Rust does NOT invoke `on_drop`.
            gcHandle.Free();
            string? errJson = TakeOwnedString(errorPtr);
            throw ForgeCueException.FromErrorJson(errJson);
        }

        if (errorPtr != 0)
        {
            NativeMethods.forgecue_string_free(errorPtr);
        }

        try
        {
            ForgeCueJsonResult snapRes = NativeMethods.forgecue_subscription_initial_snapshot(sub);
            CabiStateSnapshot snapshot = ConsumeJsonResult<CabiStateSnapshot>(snapRes);
            return new ForgeCueSubscriptionHandle(sub, snapshot, ctx);
        }
        catch
        {
            NativeMethods.forgecue_subscription_unsubscribe(sub);
            NativeMethods.forgecue_subscription_free(sub);
            throw;
        }
    }

    /* ---- Power & Network Hooks ---- */

    public void NotifySystemSleep()
    {
        nint engine = Volatile.Read(ref _engine);
        if (engine != 0)
        {
            NativeMethods.forgecue_engine_notify_system_sleep(engine);
        }
    }

    public void NotifySystemWake()
    {
        nint engine = Volatile.Read(ref _engine);
        if (engine != 0)
        {
            NativeMethods.forgecue_engine_notify_system_wake(engine);
        }
    }

    public void NotifyNetworkChange(bool online)
    {
        nint engine = Volatile.Read(ref _engine);
        if (engine != 0)
        {
            NativeMethods.forgecue_engine_notify_network_change(engine, online ? 1 : 0);
        }
    }

    public Task<bool> NotifyWindowFocusedAsync()
    {
        nint engine = RequireEngine();
        unsafe
        {
            return InvokeJsonAsync<bool>(
                (cb, ud) => NativeMethods.forgecue_engine_notify_window_focused(engine, cb, ud));
        }
    }

    /* ---- Synchronous Reads & Configuration ---- */

    public CabiStateSnapshot GetSnapshot()
    {
        nint engine = RequireEngine();
        return ConsumeJsonResult<CabiStateSnapshot>(NativeMethods.forgecue_engine_snapshot(engine));
    }

    public List<CabiProviderDescriptor> ListProviders()
    {
        nint engine = RequireEngine();
        return ConsumeJsonResult<List<CabiProviderDescriptor>>(
            NativeMethods.forgecue_engine_list_providers(engine));
    }

    public List<CabiAccount> ListAccounts()
    {
        nint engine = RequireEngine();
        return ConsumeJsonResult<List<CabiAccount>>(
            NativeMethods.forgecue_engine_list_accounts(engine));
    }

    public CabiAccountWebUrls GetAccountWebUrls(string accountId)
    {
        nint engine = RequireEngine();
        return ConsumeJsonResult<CabiAccountWebUrls>(
            NativeMethods.forgecue_engine_account_web_urls(engine, accountId));
    }

    public List<CabiNotification> QueryNotifications(CabiQueryParams? query = null)
    {
        nint engine = RequireEngine();
        string? json = query is null ? null : JsonSerializer.Serialize(query, ForgeCueJson.WriteOptions);
        return ConsumeJsonResult<List<CabiNotification>>(
            NativeMethods.forgecue_engine_query_notifications(engine, json));
    }

    public List<CabiRepositoryGroup> QueryGroupedNotifications(CabiQueryParams? query = null)
    {
        nint engine = RequireEngine();
        string? json = query is null ? null : JsonSerializer.Serialize(query, ForgeCueJson.WriteOptions);
        return ConsumeJsonResult<List<CabiRepositoryGroup>>(
            NativeMethods.forgecue_engine_query_grouped_notifications(engine, json));
    }

    public List<CabiNotificationGroup> QueryGroups(CabiQueryParams? query = null)
    {
        nint engine = RequireEngine();
        string? json = query is null ? null : JsonSerializer.Serialize(query, ForgeCueJson.WriteOptions);
        return ConsumeJsonResult<List<CabiNotificationGroup>>(
            NativeMethods.forgecue_engine_query_groups(engine, json));
    }

    public List<CabiContainerSummary> GetContainerSummaries()
    {
        nint engine = RequireEngine();
        return ConsumeJsonResult<List<CabiContainerSummary>>(
            NativeMethods.forgecue_engine_container_summaries(engine));
    }

    public CabiFacetCounts GetFacetCounts()
    {
        nint engine = RequireEngine();
        return ConsumeJsonResult<CabiFacetCounts>(
            NativeMethods.forgecue_engine_facet_counts(engine));
    }

    public string GetConfigJson()
    {
        nint engine = RequireEngine();
        return ConsumeRawJsonResult(NativeMethods.forgecue_engine_get_config(engine));
    }

    public ForgeCueConfigDocument GetConfig()
    {
        string raw = GetConfigJson();
        return JsonSerializer.Deserialize<ForgeCueConfigDocument>(raw, ForgeCueJson.ReadOptions)
            ?? new ForgeCueConfigDocument();
    }

    public string UpdateConfigJson(string configJson)
    {
        nint engine = RequireEngine();
        return ConsumeRawJsonResult(NativeMethods.forgecue_engine_update_config(engine, configJson));
    }

    public ForgeCueConfigDocument UpdateConfig(ForgeCueConfigDocument config)
    {
        string payload = JsonSerializer.Serialize(config, ForgeCueJson.WriteOptions);
        string updated = UpdateConfigJson(payload);
        return JsonSerializer.Deserialize<ForgeCueConfigDocument>(updated, ForgeCueJson.ReadOptions)
            ?? config;
    }

    public string ReloadConfigJson()
    {
        nint engine = RequireEngine();
        return ConsumeRawJsonResult(NativeMethods.forgecue_engine_reload_config(engine));
    }

    public ForgeCueConfigDocument ReloadConfig()
    {
        string raw = ReloadConfigJson();
        return JsonSerializer.Deserialize<ForgeCueConfigDocument>(raw, ForgeCueJson.ReadOptions)
            ?? new ForgeCueConfigDocument();
    }

    public string GetConfigPath()
    {
        nint engine = RequireEngine();
        return ConsumeJsonResult<string>(NativeMethods.forgecue_engine_config_path(engine));
    }

    public CabiConfigCheckReport CheckConfigStrict()
    {
        nint engine = RequireEngine();
        return ConsumeJsonResult<CabiConfigCheckReport>(NativeMethods.forgecue_engine_config_check(engine));
    }

    public List<string> GetLocalAccountFilters()
    {
        nint engine = RequireEngine();
        return ConsumeJsonResult<List<string>>(
            NativeMethods.forgecue_engine_local_account_filters(engine));
    }

    public string ValidateSearchToken(string rawToken)
    {
        nint engine = RequireEngine();
        return ConsumeJsonResult<string>(
            NativeMethods.forgecue_engine_validate_search_token(engine, rawToken));
    }

    public List<string> ImportGitifyConfig(string path)
    {
        nint engine = RequireEngine();
        return ConsumeJsonResult<List<string>>(
            NativeMethods.forgecue_engine_import_gitify_config(engine, path));
    }

    public void ResetSettings()
    {
        nint engine = RequireEngine();
        ConsumeRawJsonResult(NativeMethods.forgecue_engine_reset_settings(engine));
    }

    public void ResetConfigFile()
    {
        nint engine = RequireEngine();
        ConsumeRawJsonResult(NativeMethods.forgecue_engine_reset_config_file(engine));
    }

    /* ---- Asynchronous Accounts & Authentication ---- */

    public Task<CabiAccount> AddAccountPatAsync(
        AddAccountPatRequest request,
        CancellationToken cancellationToken = default)
    {
        nint engine = RequireEngine();
        string json = JsonSerializer.Serialize(request, ForgeCueJson.WriteOptions);
        unsafe
        {
            return InvokeJsonAsync<CabiAccount>(
                (cancel, cb, ud) => NativeMethods.forgecue_engine_add_account_pat(engine, json, cancel, cb, ud),
                cancellationToken);
        }
    }

    public Task<CabiAccount> AddAccountPublicAsync(
        AddAccountPublicRequest request,
        CancellationToken cancellationToken = default)
    {
        nint engine = RequireEngine();
        string json = JsonSerializer.Serialize(request, ForgeCueJson.WriteOptions);
        unsafe
        {
            return InvokeJsonAsync<CabiAccount>(
                (cancel, cb, ud) => NativeMethods.forgecue_engine_add_account_public(engine, json, cancel, cb, ud),
                cancellationToken);
        }
    }

    public Task<ForgeCueDeviceFlowSession> StartGitHubDeviceFlowAsync(
        StartDeviceFlowRequest request,
        CancellationToken cancellationToken = default)
    {
        nint engine = RequireEngine();
        string json = JsonSerializer.Serialize(request, ForgeCueJson.WriteOptions);
        var cancelBridge = new CancelTokenBridge(cancellationToken);
        Task<ForgeCueDeviceFlowSession> task = StartDeviceFlowCore(engine, json, cancelBridge.Handle);
        return AwaitWithDisposeAsync(task, cancelBridge);
    }

    private static unsafe Task<ForgeCueDeviceFlowSession> StartDeviceFlowCore(
        nint engine,
        string json,
        nint cancelHandle)
    {
        var completion = new DeviceFlowStartCompletion();
        GCHandle gcHandle = GCHandle.Alloc(completion);
        nint userData = GCHandle.ToIntPtr(gcHandle);

        NativeMethods.forgecue_engine_start_github_device_flow(
            engine,
            json,
            cancelHandle,
            &NativeMethods.DeviceFlowStartCallbackTrampoline,
            userData);

        return completion.Task;
    }

    public Task<CabiDeviceFlowPollResult> PollGitHubDeviceFlowAsync(
        ForgeCueDeviceFlowSession session,
        bool isCustomApp = false,
        CancellationToken cancellationToken = default)
    {
        nint engine = RequireEngine();
        nint sessionHandle = session.DangerousGetHandle();
        unsafe
        {
            return InvokeJsonAsync<CabiDeviceFlowPollResult>(
                (cancel, cb, ud) => NativeMethods.forgecue_engine_poll_github_device_flow(
                    engine, sessionHandle, isCustomApp ? 1 : 0, cancel, cb, ud),
                cancellationToken);
        }
    }

    public Task<List<CabiGhCliAccount>> DiscoverGitHubCliAccountsAsync(
        string hostname = "github.com",
        CancellationToken cancellationToken = default)
    {
        nint engine = RequireEngine();
        unsafe
        {
            return InvokeJsonAsync<List<CabiGhCliAccount>>(
                (cancel, cb, ud) => NativeMethods.forgecue_engine_discover_github_cli_accounts(
                    engine, hostname, cancel, cb, ud),
                cancellationToken);
        }
    }

    public Task<CabiAccount> AddAccountGitHubCliAsync(
        AddAccountGhCliRequest request,
        CancellationToken cancellationToken = default)
    {
        nint engine = RequireEngine();
        string json = JsonSerializer.Serialize(request, ForgeCueJson.WriteOptions);
        unsafe
        {
            return InvokeJsonAsync<CabiAccount>(
                (cancel, cb, ud) => NativeMethods.forgecue_engine_add_account_github_cli(
                    engine, json, cancel, cb, ud),
                cancellationToken);
        }
    }

    public Task<bool> RemoveAccountAsync(string accountId)
    {
        nint engine = RequireEngine();
        unsafe
        {
            return InvokeJsonAsync<bool>(
                (cb, ud) => NativeMethods.forgecue_engine_remove_account(engine, accountId, cb, ud));
        }
    }

    public Task SetPrimaryAccountAsync(string accountId)
    {
        nint engine = RequireEngine();
        unsafe
        {
            return InvokeVoidAsync(
                (cb, ud) => NativeMethods.forgecue_engine_set_primary_account(engine, accountId, cb, ud));
        }
    }

    public Task<CabiAccount> SetAccountDeliveryPolicyAsync(SetDeliveryPolicyRequest request)
    {
        nint engine = RequireEngine();
        string json = JsonSerializer.Serialize(request, ForgeCueJson.WriteOptions);
        unsafe
        {
            return InvokeJsonAsync<CabiAccount>(
                (cb, ud) => NativeMethods.forgecue_engine_set_account_delivery_policy(engine, json, cb, ud));
        }
    }

    public Task<CabiAccount> ResetAccountDeliveryPolicyAsync(string accountId)
    {
        nint engine = RequireEngine();
        unsafe
        {
            return InvokeJsonAsync<CabiAccount>(
                (cb, ud) => NativeMethods.forgecue_engine_reset_account_delivery_policy(engine, accountId, cb, ud));
        }
    }

    public Task<CabiAccount> RefreshAccountMetadataAsync(
        string accountId,
        CancellationToken cancellationToken = default)
    {
        nint engine = RequireEngine();
        unsafe
        {
            return InvokeJsonAsync<CabiAccount>(
                (cancel, cb, ud) => NativeMethods.forgecue_engine_refresh_account_metadata(
                    engine, accountId, cancel, cb, ud),
                cancellationToken);
        }
    }

    /* ---- Asynchronous Notifications & Configuration ---- */

    public Task<CabiStateSnapshot> RefreshAsync(
        bool force = false,
        CancellationToken cancellationToken = default)
    {
        nint engine = RequireEngine();
        unsafe
        {
            return InvokeJsonAsync<CabiStateSnapshot>(
                (cancel, cb, ud) => NativeMethods.forgecue_engine_refresh(engine, force ? 1 : 0, cancel, cb, ud),
                cancellationToken);
        }
    }

    public Task<CabiBulkActionReport> MarkAsReadAsync(
        string accountId,
        IReadOnlyList<string> notificationIds,
        CancellationToken cancellationToken = default)
    {
        nint engine = RequireEngine();
        string json = JsonSerializer.Serialize(
            new NotificationIdsRequest { AccountId = accountId, NotificationIds = notificationIds },
            ForgeCueJson.WriteOptions);
        unsafe
        {
            return InvokeJsonAsync<CabiBulkActionReport>(
                (cancel, cb, ud) => NativeMethods.forgecue_engine_mark_as_read(engine, json, cancel, cb, ud),
                cancellationToken);
        }
    }

    public Task<CabiBulkActionReport> MarkAsDoneAsync(
        string accountId,
        IReadOnlyList<string> notificationIds,
        CancellationToken cancellationToken = default)
    {
        nint engine = RequireEngine();
        string json = JsonSerializer.Serialize(
            new NotificationIdsRequest { AccountId = accountId, NotificationIds = notificationIds },
            ForgeCueJson.WriteOptions);
        unsafe
        {
            return InvokeJsonAsync<CabiBulkActionReport>(
                (cancel, cb, ud) => NativeMethods.forgecue_engine_mark_as_done(engine, json, cancel, cb, ud),
                cancellationToken);
        }
    }

    public Task<CabiBulkActionReport> ResolveNotificationsAsync(
        string accountId,
        IReadOnlyList<string> notificationIds,
        CancellationToken cancellationToken = default)
    {
        nint engine = RequireEngine();
        string json = JsonSerializer.Serialize(
            new NotificationIdsRequest { AccountId = accountId, NotificationIds = notificationIds },
            ForgeCueJson.WriteOptions);
        unsafe
        {
            return InvokeJsonAsync<CabiBulkActionReport>(
                (cancel, cb, ud) => NativeMethods.forgecue_engine_resolve_notifications(engine, json, cancel, cb, ud),
                cancellationToken);
        }
    }

    public Task<CabiBulkActionReport> MarkRepositoryAsync(
        string accountId,
        string repositoryFullName,
        bool asDone = false,
        CancellationToken cancellationToken = default)
    {
        nint engine = RequireEngine();
        string json = JsonSerializer.Serialize(
            new MarkRepositoryRequest
            {
                AccountId = accountId,
                RepositoryFullName = repositoryFullName,
                AsDone = asDone,
            },
            ForgeCueJson.WriteOptions);
        unsafe
        {
            return InvokeJsonAsync<CabiBulkActionReport>(
                (cancel, cb, ud) => NativeMethods.forgecue_engine_mark_repository(engine, json, cancel, cb, ud),
                cancellationToken);
        }
    }

    public Task<CabiBulkActionReport> MarkAllAsync(
        bool asDone = false,
        CancellationToken cancellationToken = default)
    {
        nint engine = RequireEngine();
        unsafe
        {
            return InvokeJsonAsync<CabiBulkActionReport>(
                (cancel, cb, ud) => NativeMethods.forgecue_engine_mark_all(engine, asDone ? 1 : 0, cancel, cb, ud),
                cancellationToken);
        }
    }

    public Task UnsubscribeAsync(
        string accountId,
        string notificationId,
        CancellationToken cancellationToken = default)
    {
        nint engine = RequireEngine();
        unsafe
        {
            return InvokeVoidAsync(
                (cancel, cb, ud) => NativeMethods.forgecue_engine_unsubscribe(
                    engine, accountId, notificationId, cancel, cb, ud),
                cancellationToken);
        }
    }

    public Task<string> ResolveNotificationUrlAsync(
        string accountId,
        string notificationId,
        bool shareable = false,
        CancellationToken cancellationToken = default)
    {
        nint engine = RequireEngine();
        unsafe
        {
            return InvokeJsonAsync<string>(
                (cancel, cb, ud) => NativeMethods.forgecue_engine_resolve_notification_url(
                    engine, accountId, notificationId, shareable ? 1 : 0, cancel, cb, ud),
                cancellationToken);
        }
    }

    public Task<string> OpenNotificationAsync(
        string accountId,
        string notificationId,
        CancellationToken cancellationToken = default)
    {
        nint engine = RequireEngine();
        unsafe
        {
            return InvokeJsonAsync<string>(
                (cancel, cb, ud) => NativeMethods.forgecue_engine_open_notification(
                    engine, accountId, notificationId, cancel, cb, ud),
                cancellationToken);
        }
    }

    public Task SetLocalAccountFiltersAsync(IReadOnlyList<string> accountIds)
    {
        nint engine = RequireEngine();
        string json = JsonSerializer.Serialize(accountIds, ForgeCueJson.WriteOptions);
        unsafe
        {
            return InvokeVoidAsync(
                (cb, ud) => NativeMethods.forgecue_engine_set_local_account_filters(engine, json, cb, ud));
        }
    }

    public Task FullResetAsync()
    {
        nint engine = RequireEngine();
        unsafe
        {
            return InvokeVoidAsync((cb, ud) => NativeMethods.forgecue_engine_full_reset(engine, cb, ud));
        }
    }

    /* ---- Disposal ---- */

    public async ValueTask DisposeAsync()
    {
        if (Interlocked.Exchange(ref _disposed, 1) != 0)
        {
            return;
        }

        nint engine = Volatile.Read(ref _engine);
        if (engine != 0 && NativeMethods.forgecue_engine_is_running(engine) != 0)
        {
            try
            {
                await InvokeShutdownRaw(engine).ConfigureAwait(false);
            }
            catch
            {
                // Best-effort shutdown before freeing native handle.
            }
        }

        FreeNativeEngine();
    }

    public void Dispose()
    {
        Interlocked.Exchange(ref _disposed, 1);
        FreeNativeEngine();
    }

    private void FreeNativeEngine()
    {
        nint engine = Interlocked.Exchange(ref _engine, 0);
        if (engine != 0)
        {
            NativeMethods.forgecue_engine_free(engine);
        }
    }

    /* ---- Internal Helpers ---- */

    private unsafe delegate void NativeAsyncCallNoCancel(
        delegate* unmanaged[Cdecl]<nint, int, byte*, byte*, void> cb,
        nint userData);

    private unsafe delegate void NativeAsyncCallWithCancel(
        nint cancelToken,
        delegate* unmanaged[Cdecl]<nint, int, byte*, byte*, void> cb,
        nint userData);

    private static unsafe Task InvokeVoidAsync(NativeAsyncCallNoCancel call)
    {
        var completion = new AsyncVoidCompletion();
        GCHandle gcHandle = GCHandle.Alloc(completion);
        call(&NativeMethods.AsyncJsonCallbackTrampoline, GCHandle.ToIntPtr(gcHandle));
        return completion.Task;
    }

    private static unsafe Task InvokeVoidAsync(
        NativeAsyncCallWithCancel call,
        CancellationToken cancellationToken)
    {
        var cancelBridge = new CancelTokenBridge(cancellationToken);
        var completion = new AsyncVoidCompletion();
        GCHandle gcHandle = GCHandle.Alloc(completion);
        call(cancelBridge.Handle, &NativeMethods.AsyncJsonCallbackTrampoline, GCHandle.ToIntPtr(gcHandle));
        return AwaitWithDisposeAsync(completion.Task, cancelBridge);
    }

    private static unsafe Task<T> InvokeJsonAsync<T>(NativeAsyncCallNoCancel call)
    {
        var completion = new AsyncJsonCompletion<T>();
        GCHandle gcHandle = GCHandle.Alloc(completion);
        call(&NativeMethods.AsyncJsonCallbackTrampoline, GCHandle.ToIntPtr(gcHandle));
        return completion.Task;
    }

    private static unsafe Task<T> InvokeJsonAsync<T>(
        NativeAsyncCallWithCancel call,
        CancellationToken cancellationToken)
    {
        var cancelBridge = new CancelTokenBridge(cancellationToken);
        var completion = new AsyncJsonCompletion<T>();
        GCHandle gcHandle = GCHandle.Alloc(completion);
        call(cancelBridge.Handle, &NativeMethods.AsyncJsonCallbackTrampoline, GCHandle.ToIntPtr(gcHandle));
        return AwaitWithDisposeAsync(completion.Task, cancelBridge);
    }

    private static async Task AwaitWithDisposeAsync(Task task, IDisposable resource)
    {
        using (resource)
        {
            await task.ConfigureAwait(false);
        }
    }

    private static async Task<T> AwaitWithDisposeAsync<T>(Task<T> task, IDisposable resource)
    {
        using (resource)
        {
            return await task.ConfigureAwait(false);
        }
    }

    internal static T ConsumeJsonResult<T>(ForgeCueJsonResult result)
    {
        string raw = ConsumeRawJsonResult(result);
        T? parsed = JsonSerializer.Deserialize<T>(raw, ForgeCueJson.ReadOptions);
        if (parsed is null)
        {
            throw new ForgeCueException(
                "deserialization",
                "unknown",
                $"Failed to deserialize {typeof(T).Name} from C ABI payload.");
        }
        return parsed;
    }

    internal static string ConsumeRawJsonResult(ForgeCueJsonResult result)
    {
        try
        {
            if (result.Ok != 0)
            {
                return result.Data == 0
                    ? "null"
                    : Marshal.PtrToStringUTF8(result.Data) ?? "null";
            }

            string? errJson = result.Error == 0 ? null : Marshal.PtrToStringUTF8(result.Error);
            throw ForgeCueException.FromErrorJson(errJson);
        }
        finally
        {
            NativeMethods.forgecue_json_result_free(result);
        }
    }

    private static string? TakeOwnedString(nint ptr)
    {
        if (ptr == 0)
        {
            return null;
        }

        try
        {
            return Marshal.PtrToStringUTF8(ptr);
        }
        finally
        {
            NativeMethods.forgecue_string_free(ptr);
        }
    }

    private sealed class AsyncVoidCompletion : IAsyncJsonCompletion
    {
        private readonly TaskCompletionSource _tcs = new(TaskCreationOptions.RunContinuationsAsynchronously);
        public Task Task => _tcs.Task;

        public void Complete(bool ok, string? dataJson, string? errorJson)
        {
            if (ok)
            {
                _tcs.TrySetResult();
            }
            else
            {
                _tcs.TrySetException(ForgeCueException.FromErrorJson(errorJson));
            }
        }
    }

    private sealed class AsyncJsonCompletion<T> : IAsyncJsonCompletion
    {
        private readonly TaskCompletionSource<T> _tcs = new(TaskCreationOptions.RunContinuationsAsynchronously);
        public Task<T> Task => _tcs.Task;

        public void Complete(bool ok, string? dataJson, string? errorJson)
        {
            if (!ok)
            {
                _tcs.TrySetException(ForgeCueException.FromErrorJson(errorJson));
                return;
            }

            try
            {
                string payload = string.IsNullOrEmpty(dataJson) ? "null" : dataJson;
                T? parsed = JsonSerializer.Deserialize<T>(payload, ForgeCueJson.ReadOptions);
                if (parsed is null)
                {
                    _tcs.TrySetException(new ForgeCueException(
                        "deserialization",
                        "unknown",
                        $"Failed to deserialize {typeof(T).Name} from async C ABI payload."));
                }
                else
                {
                    _tcs.TrySetResult(parsed);
                }
            }
            catch (Exception ex)
            {
                _tcs.TrySetException(ex);
            }
        }
    }

    private sealed class DeviceFlowStartCompletion : IDeviceFlowStartCompletion
    {
        private readonly TaskCompletionSource<ForgeCueDeviceFlowSession> _tcs =
            new(TaskCreationOptions.RunContinuationsAsynchronously);

        public Task<ForgeCueDeviceFlowSession> Task => _tcs.Task;

        public void Complete(bool ok, nint sessionPtr, string? infoJson, string? errorJson)
        {
            if (!ok || sessionPtr == 0)
            {
                if (sessionPtr != 0)
                {
                    NativeMethods.forgecue_device_flow_session_free(sessionPtr);
                }
                _tcs.TrySetException(ForgeCueException.FromErrorJson(errorJson));
                return;
            }

            try
            {
                CabiDeviceFlowInfo? info = string.IsNullOrWhiteSpace(infoJson)
                    ? new CabiDeviceFlowInfo()
                    : JsonSerializer.Deserialize<CabiDeviceFlowInfo>(infoJson, ForgeCueJson.ReadOptions);

                _tcs.TrySetResult(new ForgeCueDeviceFlowSession(sessionPtr, info ?? new CabiDeviceFlowInfo()));
            }
            catch (Exception ex)
            {
                NativeMethods.forgecue_device_flow_session_free(sessionPtr);
                _tcs.TrySetException(ex);
            }
        }
    }

    /// <summary>
    /// Safely bridges a managed <see cref="CancellationToken"/> to a native <c>ForgeCueCancelToken*</c>
    /// without allowing concurrent <c>cancel</c> and <c>free</c> calls to race.
    /// </summary>
    private sealed class CancelTokenBridge : IDisposable
    {
        private readonly object _gate = new();
        private nint _token;
        private CancellationTokenRegistration _registration;

        public nint Handle => _token;

        public CancelTokenBridge(CancellationToken cancellationToken)
        {
            if (!cancellationToken.CanBeCanceled)
            {
                return;
            }

            _token = NativeMethods.forgecue_cancel_token_new();
            if (_token == 0)
            {
                return;
            }

            if (cancellationToken.IsCancellationRequested)
            {
                NativeMethods.forgecue_cancel_token_cancel(_token);
            }
            else
            {
                _registration = cancellationToken.Register(static state =>
                {
                    var self = (CancelTokenBridge)state!;
                    lock (self._gate)
                    {
                        if (self._token != 0)
                        {
                            NativeMethods.forgecue_cancel_token_cancel(self._token);
                        }
                    }
                }, this);
            }
        }

        public void Dispose()
        {
            _registration.Dispose();
            nint toFree;
            lock (_gate)
            {
                toFree = _token;
                _token = 0;
            }

            if (toFree != 0)
            {
                NativeMethods.forgecue_cancel_token_free(toFree);
            }
        }
    }
}
