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
/// Thread-safe active-use refcounting defers <c>forgecue_device_flow_session_free</c>
/// until all in-flight native calls and async polls complete.
/// </summary>
public sealed class ForgeCueDeviceFlowSession : IDisposable
{
    private readonly object _gate = new();
    private readonly Action<nint> _freeNative;
    private nint _handle;
    private int _activeUses;
    private bool _disposeRequested;

    public CabiDeviceFlowInfo Info { get; private set; }

    internal ForgeCueDeviceFlowSession(nint handle, CabiDeviceFlowInfo info)
        : this(handle, info, static h => NativeMethods.forgecue_device_flow_session_free(h))
    {
    }

    internal ForgeCueDeviceFlowSession(nint handle, CabiDeviceFlowInfo info, Action<nint> freeNative)
    {
        _handle = handle;
        Info = info;
        _freeNative = freeNative;
    }

    internal sealed class Lease : IDisposable
    {
        private ForgeCueDeviceFlowSession? _owner;
        public nint Handle { get; }

        internal Lease(ForgeCueDeviceFlowSession owner, nint handle)
        {
            _owner = owner;
            Handle = handle;
        }

        public void Dispose()
        {
            Interlocked.Exchange(ref _owner, null)?.ReleaseLease();
        }
    }

    internal Lease AcquireLease()
    {
        lock (_gate)
        {
            ObjectDisposedException.ThrowIf(_disposeRequested || _handle == 0, this);
            _activeUses++;
            return new Lease(this, _handle);
        }
    }

    private void ReleaseLease()
    {
        nint toFree = 0;
        lock (_gate)
        {
            if (_activeUses > 0)
            {
                _activeUses--;
            }

            if (_disposeRequested && _activeUses == 0 && _handle != 0)
            {
                toFree = _handle;
                _handle = 0;
            }
        }

        if (toFree != 0)
        {
            _freeNative(toFree);
        }
    }

    /// <summary>
    /// Reads the latest session metadata (including any <c>slow_down</c> interval updates) from Rust.
    /// </summary>
    public CabiDeviceFlowInfo RefreshInfo()
    {
        using Lease lease = AcquireLease();
        ForgeCueJsonResult res = NativeMethods.forgecue_device_flow_session_info(lease.Handle);
        Info = ForgeCueClient.ConsumeJsonResult<CabiDeviceFlowInfo>(res);
        return Info;
    }

    public void Dispose()
    {
        nint toFree = 0;
        lock (_gate)
        {
            _disposeRequested = true;
            if (_activeUses == 0 && _handle != 0)
            {
                toFree = _handle;
                _handle = 0;
            }
        }

        if (toFree != 0)
        {
            _freeNative(toFree);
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
    private readonly ReaderWriterLockSlim _engineLock = new(LockRecursionPolicy.NoRecursion);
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

    private static readonly Lazy<IReadOnlyList<CabiLanguageDescriptor>> CachedSupportedLanguages =
        new(
            static () => ConsumeJsonResult<List<CabiLanguageDescriptor>>(
                NativeMethods.forgecue_supported_languages()).AsReadOnly(),
            LazyThreadSafetyMode.PublicationOnly);

    /// <summary>
    /// Number of currently live native <c>ForgeCueEngine</c> instances (useful for leak checks).
    /// </summary>
    public static ulong ActiveEngineCount => NativeMethods.forgecue_cabi_active_engine_count();

    /// <summary>
    /// Canonical metadata descriptors for every UI language supported by ForgeCue Core.
    /// </summary>
    public static IReadOnlyList<CabiLanguageDescriptor> SupportedLanguages => CachedSupportedLanguages.Value;

    /// <summary>
    /// Resolves an optional UI language preference (<c>null</c>, empty, <c>"system"</c>, or BCP-47/POSIX tag)
    /// against an ordered sequence of OS system locale tags, returning a canonical BCP-47 code
    /// (e.g. <c>"en"</c>, <c>"zh-Hans"</c>, <c>"zh-Hant"</c>, <c>"pt-BR"</c>).
    /// </summary>
    public static string ResolveLanguage(string? preference, IEnumerable<string>? systemLocales = null)
    {
        string? localesJson = systemLocales is null
            ? null
            : JsonSerializer.Serialize(systemLocales, ForgeCueJson.WriteOptions);
        return ConsumeJsonResult<string>(
            NativeMethods.forgecue_resolve_language(preference, localesJson));
    }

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

    private T WithEngineReadLock<T>(Func<nint, T> action)
    {
        _engineLock.EnterReadLock();
        try
        {
            nint engine = _engine;
            ObjectDisposedException.ThrowIf(engine == 0, this);
            return action(engine);
        }
        finally
        {
            _engineLock.ExitReadLock();
        }
    }

    private void TryWithEngineReadLock(Action<nint> action)
    {
        _engineLock.EnterReadLock();
        try
        {
            nint engine = _engine;
            if (engine != 0)
            {
                action(engine);
            }
        }
        finally
        {
            _engineLock.ExitReadLock();
        }
    }

    public bool IsRunning
    {
        get
        {
            _engineLock.EnterReadLock();
            try
            {
                nint engine = _engine;
                return engine != 0 && NativeMethods.forgecue_engine_is_running(engine) != 0;
            }
            finally
            {
                _engineLock.ExitReadLock();
            }
        }
    }

    /* ---- Lifecycle ---- */

    public Task StartAsync()
    {
        unsafe
        {
            return InvokeVoidAsync((engine, cb, ud) => NativeMethods.forgecue_engine_start(engine, cb, ud));
        }
    }

    public Task ShutdownAsync()
    {
        unsafe
        {
            return InvokeVoidAsync((engine, cb, ud) => NativeMethods.forgecue_engine_shutdown(engine, cb, ud));
        }
    }

    private static unsafe Task InvokeShutdownLocked(nint engine)
    {
        var completion = new AsyncVoidCompletion();
        GCHandle gcHandle = GCHandle.Alloc(completion);
        try
        {
            NativeMethods.forgecue_engine_shutdown(
                engine,
                &NativeMethods.AsyncJsonCallbackTrampoline,
                GCHandle.ToIntPtr(gcHandle));
            gcHandle = default;
            return completion.Task;
        }
        catch
        {
            if (gcHandle.IsAllocated)
            {
                gcHandle.Free();
            }
            throw;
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
        var ctx = new SubscriptionCallbackContext(onEvent, onProgress, onResync, onDropped);
        GCHandle gcHandle = GCHandle.Alloc(ctx);
        nint userData = GCHandle.ToIntPtr(gcHandle);

        nint sub = 0;
        nint errorPtr = 0;
        try
        {
            _engineLock.EnterReadLock();
            try
            {
                nint engine = _engine;
                ObjectDisposedException.ThrowIf(engine == 0, this);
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
            }
            finally
            {
                _engineLock.ExitReadLock();
            }
        }
        catch
        {
            if (gcHandle.IsAllocated)
            {
                gcHandle.Free();
            }
            if (errorPtr != 0)
            {
                NativeMethods.forgecue_string_free(errorPtr);
            }
            throw;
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
        TryWithEngineReadLock(static engine => NativeMethods.forgecue_engine_notify_system_sleep(engine));
    }

    public void NotifySystemWake()
    {
        TryWithEngineReadLock(static engine => NativeMethods.forgecue_engine_notify_system_wake(engine));
    }

    public void NotifyNetworkChange(bool online)
    {
        int flag = online ? 1 : 0;
        TryWithEngineReadLock(engine => NativeMethods.forgecue_engine_notify_network_change(engine, flag));
    }

    public Task<bool> NotifyWindowFocusedAsync()
    {
        unsafe
        {
            return InvokeJsonAsync<bool>(
                (engine, cb, ud) => NativeMethods.forgecue_engine_notify_window_focused(engine, cb, ud));
        }
    }

    /* ---- Synchronous Reads & Configuration ---- */

    public CabiStateSnapshot GetSnapshot()
    {
        return WithEngineReadLock(static engine =>
            ConsumeJsonResult<CabiStateSnapshot>(NativeMethods.forgecue_engine_snapshot(engine)));
    }

    public List<CabiProviderDescriptor> ListProviders()
    {
        return WithEngineReadLock(static engine =>
            ConsumeJsonResult<List<CabiProviderDescriptor>>(
                NativeMethods.forgecue_engine_list_providers(engine)));
    }

    public List<CabiAccount> ListAccounts()
    {
        return WithEngineReadLock(static engine =>
            ConsumeJsonResult<List<CabiAccount>>(
                NativeMethods.forgecue_engine_list_accounts(engine)));
    }

    public CabiAccountWebUrls GetAccountWebUrls(string accountId)
    {
        return WithEngineReadLock(engine =>
            ConsumeJsonResult<CabiAccountWebUrls>(
                NativeMethods.forgecue_engine_account_web_urls(engine, accountId)));
    }

    public List<CabiNotification> QueryNotifications(CabiQueryParams? query = null)
    {
        string? json = query is null ? null : JsonSerializer.Serialize(query, ForgeCueJson.WriteOptions);
        return WithEngineReadLock(engine =>
            ConsumeJsonResult<List<CabiNotification>>(
                NativeMethods.forgecue_engine_query_notifications(engine, json)));
    }

    public List<CabiRepositoryGroup> QueryGroupedNotifications(CabiQueryParams? query = null)
    {
        string? json = query is null ? null : JsonSerializer.Serialize(query, ForgeCueJson.WriteOptions);
        return WithEngineReadLock(engine =>
            ConsumeJsonResult<List<CabiRepositoryGroup>>(
                NativeMethods.forgecue_engine_query_grouped_notifications(engine, json)));
    }

    public List<CabiNotificationGroup> QueryGroups(CabiQueryParams? query = null)
    {
        string? json = query is null ? null : JsonSerializer.Serialize(query, ForgeCueJson.WriteOptions);
        return WithEngineReadLock(engine =>
            ConsumeJsonResult<List<CabiNotificationGroup>>(
                NativeMethods.forgecue_engine_query_groups(engine, json)));
    }

    public List<CabiContainerSummary> GetContainerSummaries()
    {
        return WithEngineReadLock(static engine =>
            ConsumeJsonResult<List<CabiContainerSummary>>(
                NativeMethods.forgecue_engine_container_summaries(engine)));
    }

    public CabiFacetCounts GetFacetCounts()
    {
        return WithEngineReadLock(static engine =>
            ConsumeJsonResult<CabiFacetCounts>(
                NativeMethods.forgecue_engine_facet_counts(engine)));
    }

    public string GetConfigJson()
    {
        return WithEngineReadLock(static engine =>
            ConsumeRawJsonResult(NativeMethods.forgecue_engine_get_config(engine)));
    }

    public ForgeCueConfigDocument GetConfig()
    {
        string raw = GetConfigJson();
        return JsonSerializer.Deserialize<ForgeCueConfigDocument>(raw, ForgeCueJson.ReadOptions)
            ?? new ForgeCueConfigDocument();
    }

    public string UpdateConfigJson(string configJson)
    {
        return WithEngineReadLock(engine =>
            ConsumeRawJsonResult(NativeMethods.forgecue_engine_update_config(engine, configJson)));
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
        return WithEngineReadLock(static engine =>
            ConsumeRawJsonResult(NativeMethods.forgecue_engine_reload_config(engine)));
    }

    public ForgeCueConfigDocument ReloadConfig()
    {
        string raw = ReloadConfigJson();
        return JsonSerializer.Deserialize<ForgeCueConfigDocument>(raw, ForgeCueJson.ReadOptions)
            ?? new ForgeCueConfigDocument();
    }

    public string GetConfigPath()
    {
        return WithEngineReadLock(static engine =>
            ConsumeJsonResult<string>(NativeMethods.forgecue_engine_config_path(engine)));
    }

    public CabiConfigCheckReport CheckConfigStrict()
    {
        return WithEngineReadLock(static engine =>
            ConsumeJsonResult<CabiConfigCheckReport>(NativeMethods.forgecue_engine_config_check(engine)));
    }

    public List<string> GetLocalAccountFilters()
    {
        return WithEngineReadLock(static engine =>
            ConsumeJsonResult<List<string>>(
                NativeMethods.forgecue_engine_local_account_filters(engine)));
    }

    public string ValidateSearchToken(string rawToken)
    {
        return WithEngineReadLock(engine =>
            ConsumeJsonResult<string>(
                NativeMethods.forgecue_engine_validate_search_token(engine, rawToken)));
    }

    public List<string> ImportGitifyConfig(string path)
    {
        return WithEngineReadLock(engine =>
            ConsumeJsonResult<List<string>>(
                NativeMethods.forgecue_engine_import_gitify_config(engine, path)));
    }

    public void ResetSettings()
    {
        WithEngineReadLock(static engine =>
            ConsumeRawJsonResult(NativeMethods.forgecue_engine_reset_settings(engine)));
    }

    public void ResetConfigFile()
    {
        WithEngineReadLock(static engine =>
            ConsumeRawJsonResult(NativeMethods.forgecue_engine_reset_config_file(engine)));
    }

    /* ---- Asynchronous Accounts & Authentication ---- */

    public Task<CabiAccount> AddAccountPatAsync(
        AddAccountPatRequest request,
        CancellationToken cancellationToken = default)
    {
        string json = JsonSerializer.Serialize(request, ForgeCueJson.WriteOptions);
        unsafe
        {
            return InvokeJsonAsync<CabiAccount>(
                (engine, cancel, cb, ud) => NativeMethods.forgecue_engine_add_account_pat(engine, json, cancel, cb, ud),
                cancellationToken);
        }
    }

    public Task<CabiAccount> AddAccountPublicAsync(
        AddAccountPublicRequest request,
        CancellationToken cancellationToken = default)
    {
        string json = JsonSerializer.Serialize(request, ForgeCueJson.WriteOptions);
        unsafe
        {
            return InvokeJsonAsync<CabiAccount>(
                (engine, cancel, cb, ud) => NativeMethods.forgecue_engine_add_account_public(engine, json, cancel, cb, ud),
                cancellationToken);
        }
    }

    public Task<ForgeCueDeviceFlowSession> StartGitHubDeviceFlowAsync(
        StartDeviceFlowRequest request,
        CancellationToken cancellationToken = default)
    {
        string json = JsonSerializer.Serialize(request, ForgeCueJson.WriteOptions);
        CancelTokenBridge? cancelBridge = null;
        GCHandle gcHandle = default;
        try
        {
            cancelBridge = new CancelTokenBridge(cancellationToken);
            var completion = new DeviceFlowStartCompletion(cancellationToken);
            gcHandle = GCHandle.Alloc(completion);
            nint userData = GCHandle.ToIntPtr(gcHandle);

            _engineLock.EnterReadLock();
            try
            {
                nint engine = _engine;
                ObjectDisposedException.ThrowIf(engine == 0, this);
                unsafe
                {
                    NativeMethods.forgecue_engine_start_github_device_flow(
                        engine,
                        json,
                        cancelBridge.Handle,
                        &NativeMethods.DeviceFlowStartCallbackTrampoline,
                        userData);
                }
            }
            finally
            {
                _engineLock.ExitReadLock();
            }

            CancelTokenBridge ownedBridge = cancelBridge;
            cancelBridge = null;
            gcHandle = default;
            return AwaitWithDisposeAsync(completion.Task, ownedBridge);
        }
        catch
        {
            if (gcHandle.IsAllocated)
            {
                gcHandle.Free();
            }
            cancelBridge?.Dispose();
            throw;
        }
    }

    public Task<CabiDeviceFlowPollResult> PollGitHubDeviceFlowAsync(
        ForgeCueDeviceFlowSession session,
        bool isCustomApp = false,
        CancellationToken cancellationToken = default)
    {
        ArgumentNullException.ThrowIfNull(session);

        ForgeCueDeviceFlowSession.Lease? sessionLease = null;
        CancelTokenBridge? cancelBridge = null;
        GCHandle gcHandle = default;
        try
        {
            sessionLease = session.AcquireLease();
            cancelBridge = new CancelTokenBridge(cancellationToken);
            var completion = new AsyncJsonCompletion<CabiDeviceFlowPollResult>(cancellationToken);
            gcHandle = GCHandle.Alloc(completion);
            nint userData = GCHandle.ToIntPtr(gcHandle);

            _engineLock.EnterReadLock();
            try
            {
                nint engine = _engine;
                ObjectDisposedException.ThrowIf(engine == 0, this);
                unsafe
                {
                    NativeMethods.forgecue_engine_poll_github_device_flow(
                        engine,
                        sessionLease.Handle,
                        isCustomApp ? 1 : 0,
                        cancelBridge.Handle,
                        &NativeMethods.AsyncJsonCallbackTrampoline,
                        userData);
                }
            }
            finally
            {
                _engineLock.ExitReadLock();
            }

            CancelTokenBridge ownedBridge = cancelBridge;
            ForgeCueDeviceFlowSession.Lease ownedLease = sessionLease;
            cancelBridge = null;
            sessionLease = null;
            gcHandle = default;
            return AwaitWithDisposeAsync(completion.Task, ownedBridge, ownedLease);
        }
        catch
        {
            if (gcHandle.IsAllocated)
            {
                gcHandle.Free();
            }
            cancelBridge?.Dispose();
            sessionLease?.Dispose();
            throw;
        }
    }

    public Task<List<CabiGhCliAccount>> DiscoverGitHubCliAccountsAsync(
        string hostname = "github.com",
        CancellationToken cancellationToken = default)
    {
        unsafe
        {
            return InvokeJsonAsync<List<CabiGhCliAccount>>(
                (engine, cancel, cb, ud) => NativeMethods.forgecue_engine_discover_github_cli_accounts(
                    engine, hostname, cancel, cb, ud),
                cancellationToken);
        }
    }

    public Task<CabiAccount> AddAccountGitHubCliAsync(
        AddAccountGhCliRequest request,
        CancellationToken cancellationToken = default)
    {
        string json = JsonSerializer.Serialize(request, ForgeCueJson.WriteOptions);
        unsafe
        {
            return InvokeJsonAsync<CabiAccount>(
                (engine, cancel, cb, ud) => NativeMethods.forgecue_engine_add_account_github_cli(
                    engine, json, cancel, cb, ud),
                cancellationToken);
        }
    }

    public Task<bool> RemoveAccountAsync(string accountId)
    {
        unsafe
        {
            return InvokeJsonAsync<bool>(
                (engine, cb, ud) => NativeMethods.forgecue_engine_remove_account(engine, accountId, cb, ud));
        }
    }

    public Task SetPrimaryAccountAsync(string accountId)
    {
        unsafe
        {
            return InvokeVoidAsync(
                (engine, cb, ud) => NativeMethods.forgecue_engine_set_primary_account(engine, accountId, cb, ud));
        }
    }

    public Task<CabiAccount> SetAccountDeliveryPolicyAsync(SetDeliveryPolicyRequest request)
    {
        string json = JsonSerializer.Serialize(request, ForgeCueJson.WriteOptions);
        unsafe
        {
            return InvokeJsonAsync<CabiAccount>(
                (engine, cb, ud) => NativeMethods.forgecue_engine_set_account_delivery_policy(engine, json, cb, ud));
        }
    }

    public Task<CabiAccount> ResetAccountDeliveryPolicyAsync(string accountId)
    {
        unsafe
        {
            return InvokeJsonAsync<CabiAccount>(
                (engine, cb, ud) => NativeMethods.forgecue_engine_reset_account_delivery_policy(engine, accountId, cb, ud));
        }
    }

    public Task<CabiAccount> RefreshAccountMetadataAsync(
        string accountId,
        CancellationToken cancellationToken = default)
    {
        unsafe
        {
            return InvokeJsonAsync<CabiAccount>(
                (engine, cancel, cb, ud) => NativeMethods.forgecue_engine_refresh_account_metadata(
                    engine, accountId, cancel, cb, ud),
                cancellationToken);
        }
    }

    /* ---- Asynchronous Notifications & Configuration ---- */

    public Task<CabiStateSnapshot> RefreshAsync(
        bool force = false,
        CancellationToken cancellationToken = default)
    {
        int forceFlag = force ? 1 : 0;
        unsafe
        {
            return InvokeJsonAsync<CabiStateSnapshot>(
                (engine, cancel, cb, ud) => NativeMethods.forgecue_engine_refresh(engine, forceFlag, cancel, cb, ud),
                cancellationToken);
        }
    }

    public Task<CabiBulkActionReport> MarkAsReadAsync(
        string accountId,
        IReadOnlyList<string> notificationIds,
        CancellationToken cancellationToken = default)
    {
        string json = JsonSerializer.Serialize(
            new NotificationIdsRequest { AccountId = accountId, NotificationIds = notificationIds },
            ForgeCueJson.WriteOptions);
        unsafe
        {
            return InvokeJsonAsync<CabiBulkActionReport>(
                (engine, cancel, cb, ud) => NativeMethods.forgecue_engine_mark_as_read(engine, json, cancel, cb, ud),
                cancellationToken);
        }
    }

    public Task<CabiBulkActionReport> MarkAsDoneAsync(
        string accountId,
        IReadOnlyList<string> notificationIds,
        CancellationToken cancellationToken = default)
    {
        string json = JsonSerializer.Serialize(
            new NotificationIdsRequest { AccountId = accountId, NotificationIds = notificationIds },
            ForgeCueJson.WriteOptions);
        unsafe
        {
            return InvokeJsonAsync<CabiBulkActionReport>(
                (engine, cancel, cb, ud) => NativeMethods.forgecue_engine_mark_as_done(engine, json, cancel, cb, ud),
                cancellationToken);
        }
    }

    public Task<CabiBulkActionReport> ResolveNotificationsAsync(
        string accountId,
        IReadOnlyList<string> notificationIds,
        CancellationToken cancellationToken = default)
    {
        string json = JsonSerializer.Serialize(
            new NotificationIdsRequest { AccountId = accountId, NotificationIds = notificationIds },
            ForgeCueJson.WriteOptions);
        unsafe
        {
            return InvokeJsonAsync<CabiBulkActionReport>(
                (engine, cancel, cb, ud) => NativeMethods.forgecue_engine_resolve_notifications(engine, json, cancel, cb, ud),
                cancellationToken);
        }
    }

    public Task<CabiBulkActionReport> MarkRepositoryAsync(
        string accountId,
        string repositoryFullName,
        bool asDone = false,
        CancellationToken cancellationToken = default)
    {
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
                (engine, cancel, cb, ud) => NativeMethods.forgecue_engine_mark_repository(engine, json, cancel, cb, ud),
                cancellationToken);
        }
    }

    public Task<CabiBulkActionReport> MarkAllAsync(
        bool asDone = false,
        CancellationToken cancellationToken = default)
    {
        int asDoneFlag = asDone ? 1 : 0;
        unsafe
        {
            return InvokeJsonAsync<CabiBulkActionReport>(
                (engine, cancel, cb, ud) => NativeMethods.forgecue_engine_mark_all(engine, asDoneFlag, cancel, cb, ud),
                cancellationToken);
        }
    }

    public Task UnsubscribeAsync(
        string accountId,
        string notificationId,
        CancellationToken cancellationToken = default)
    {
        unsafe
        {
            return InvokeVoidAsync(
                (engine, cancel, cb, ud) => NativeMethods.forgecue_engine_unsubscribe(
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
        int shareableFlag = shareable ? 1 : 0;
        unsafe
        {
            return InvokeJsonAsync<string>(
                (engine, cancel, cb, ud) => NativeMethods.forgecue_engine_resolve_notification_url(
                    engine, accountId, notificationId, shareableFlag, cancel, cb, ud),
                cancellationToken);
        }
    }

    public Task<string> OpenNotificationAsync(
        string accountId,
        string notificationId,
        CancellationToken cancellationToken = default)
    {
        unsafe
        {
            return InvokeJsonAsync<string>(
                (engine, cancel, cb, ud) => NativeMethods.forgecue_engine_open_notification(
                    engine, accountId, notificationId, cancel, cb, ud),
                cancellationToken);
        }
    }

    public Task SetLocalAccountFiltersAsync(IReadOnlyList<string> accountIds)
    {
        string json = JsonSerializer.Serialize(accountIds, ForgeCueJson.WriteOptions);
        unsafe
        {
            return InvokeVoidAsync(
                (engine, cb, ud) => NativeMethods.forgecue_engine_set_local_account_filters(engine, json, cb, ud));
        }
    }

    public Task FullResetAsync()
    {
        unsafe
        {
            return InvokeVoidAsync((engine, cb, ud) => NativeMethods.forgecue_engine_full_reset(engine, cb, ud));
        }
    }

    /* ---- Disposal ---- */

    public async ValueTask DisposeAsync()
    {
        if (Interlocked.Exchange(ref _disposed, 1) != 0)
        {
            return;
        }

        Task? shutdownTask = null;
        _engineLock.EnterReadLock();
        try
        {
            nint engine = _engine;
            if (engine != 0 && NativeMethods.forgecue_engine_is_running(engine) != 0)
            {
                shutdownTask = InvokeShutdownLocked(engine);
            }
        }
        finally
        {
            _engineLock.ExitReadLock();
        }

        if (shutdownTask is not null)
        {
            try
            {
                await shutdownTask.ConfigureAwait(false);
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
        nint toFree;
        _engineLock.EnterWriteLock();
        try
        {
            toFree = _engine;
            _engine = 0;
        }
        finally
        {
            _engineLock.ExitWriteLock();
        }

        if (toFree != 0)
        {
            NativeMethods.forgecue_engine_free(toFree);
        }
    }

    /* ---- Internal Helpers ---- */

    private unsafe delegate void NativeEngineAsyncCallNoCancel(
        nint engine,
        delegate* unmanaged[Cdecl]<nint, int, byte*, byte*, void> cb,
        nint userData);

    private unsafe delegate void NativeEngineAsyncCallWithCancel(
        nint engine,
        nint cancelToken,
        delegate* unmanaged[Cdecl]<nint, int, byte*, byte*, void> cb,
        nint userData);

    private unsafe Task InvokeVoidAsync(NativeEngineAsyncCallNoCancel call)
    {
        GCHandle gcHandle = default;
        try
        {
            var completion = new AsyncVoidCompletion();
            gcHandle = GCHandle.Alloc(completion);
            nint userData = GCHandle.ToIntPtr(gcHandle);

            _engineLock.EnterReadLock();
            try
            {
                nint engine = _engine;
                ObjectDisposedException.ThrowIf(engine == 0, this);
                call(engine, &NativeMethods.AsyncJsonCallbackTrampoline, userData);
            }
            finally
            {
                _engineLock.ExitReadLock();
            }

            gcHandle = default;
            return completion.Task;
        }
        catch
        {
            if (gcHandle.IsAllocated)
            {
                gcHandle.Free();
            }
            throw;
        }
    }

    private unsafe Task InvokeVoidAsync(
        NativeEngineAsyncCallWithCancel call,
        CancellationToken cancellationToken)
    {
        CancelTokenBridge? cancelBridge = null;
        GCHandle gcHandle = default;
        try
        {
            cancelBridge = new CancelTokenBridge(cancellationToken);
            var completion = new AsyncVoidCompletion(cancellationToken);
            gcHandle = GCHandle.Alloc(completion);
            nint userData = GCHandle.ToIntPtr(gcHandle);

            _engineLock.EnterReadLock();
            try
            {
                nint engine = _engine;
                ObjectDisposedException.ThrowIf(engine == 0, this);
                call(engine, cancelBridge.Handle, &NativeMethods.AsyncJsonCallbackTrampoline, userData);
            }
            finally
            {
                _engineLock.ExitReadLock();
            }

            CancelTokenBridge ownedBridge = cancelBridge;
            cancelBridge = null;
            gcHandle = default;
            return AwaitWithDisposeAsync(completion.Task, ownedBridge);
        }
        catch
        {
            if (gcHandle.IsAllocated)
            {
                gcHandle.Free();
            }
            cancelBridge?.Dispose();
            throw;
        }
    }

    private unsafe Task<T> InvokeJsonAsync<T>(NativeEngineAsyncCallNoCancel call)
    {
        GCHandle gcHandle = default;
        try
        {
            var completion = new AsyncJsonCompletion<T>();
            gcHandle = GCHandle.Alloc(completion);
            nint userData = GCHandle.ToIntPtr(gcHandle);

            _engineLock.EnterReadLock();
            try
            {
                nint engine = _engine;
                ObjectDisposedException.ThrowIf(engine == 0, this);
                call(engine, &NativeMethods.AsyncJsonCallbackTrampoline, userData);
            }
            finally
            {
                _engineLock.ExitReadLock();
            }

            gcHandle = default;
            return completion.Task;
        }
        catch
        {
            if (gcHandle.IsAllocated)
            {
                gcHandle.Free();
            }
            throw;
        }
    }

    private unsafe Task<T> InvokeJsonAsync<T>(
        NativeEngineAsyncCallWithCancel call,
        CancellationToken cancellationToken)
    {
        CancelTokenBridge? cancelBridge = null;
        GCHandle gcHandle = default;
        try
        {
            cancelBridge = new CancelTokenBridge(cancellationToken);
            var completion = new AsyncJsonCompletion<T>(cancellationToken);
            gcHandle = GCHandle.Alloc(completion);
            nint userData = GCHandle.ToIntPtr(gcHandle);

            _engineLock.EnterReadLock();
            try
            {
                nint engine = _engine;
                ObjectDisposedException.ThrowIf(engine == 0, this);
                call(engine, cancelBridge.Handle, &NativeMethods.AsyncJsonCallbackTrampoline, userData);
            }
            finally
            {
                _engineLock.ExitReadLock();
            }

            CancelTokenBridge ownedBridge = cancelBridge;
            cancelBridge = null;
            gcHandle = default;
            return AwaitWithDisposeAsync(completion.Task, ownedBridge);
        }
        catch
        {
            if (gcHandle.IsAllocated)
            {
                gcHandle.Free();
            }
            cancelBridge?.Dispose();
            throw;
        }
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

    private static async Task<T> AwaitWithDisposeAsync<T>(
        Task<T> task,
        IDisposable resource1,
        IDisposable resource2)
    {
        using (resource1)
        using (resource2)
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

    private static bool IsCancelledError(ForgeCueException ex)
    {
        return string.Equals(ex.Code, "cancelled", StringComparison.OrdinalIgnoreCase);
    }

    private sealed class AsyncVoidCompletion : IAsyncJsonCompletion
    {
        private readonly TaskCompletionSource _tcs = new(TaskCreationOptions.RunContinuationsAsynchronously);
        private readonly CancellationToken _cancellationToken;

        public Task Task => _tcs.Task;

        public AsyncVoidCompletion(CancellationToken cancellationToken = default)
        {
            _cancellationToken = cancellationToken;
        }

        public void Complete(bool ok, string? dataJson, string? errorJson)
        {
            if (ok)
            {
                _tcs.TrySetResult();
                return;
            }

            ForgeCueException ex = ForgeCueException.FromErrorJson(errorJson);
            if (IsCancelledError(ex))
            {
                if (_cancellationToken.IsCancellationRequested)
                {
                    _tcs.TrySetCanceled(_cancellationToken);
                }
                else
                {
                    _tcs.TrySetCanceled();
                }
                return;
            }

            _tcs.TrySetException(ex);
        }
    }

    private sealed class AsyncJsonCompletion<T> : IAsyncJsonCompletion
    {
        private readonly TaskCompletionSource<T> _tcs = new(TaskCreationOptions.RunContinuationsAsynchronously);
        private readonly CancellationToken _cancellationToken;

        public Task<T> Task => _tcs.Task;

        public AsyncJsonCompletion(CancellationToken cancellationToken = default)
        {
            _cancellationToken = cancellationToken;
        }

        public void Complete(bool ok, string? dataJson, string? errorJson)
        {
            if (!ok)
            {
                ForgeCueException ex = ForgeCueException.FromErrorJson(errorJson);
                if (IsCancelledError(ex))
                {
                    if (_cancellationToken.IsCancellationRequested)
                    {
                        _tcs.TrySetCanceled(_cancellationToken);
                    }
                    else
                    {
                        _tcs.TrySetCanceled();
                    }
                    return;
                }

                _tcs.TrySetException(ex);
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
        private readonly CancellationToken _cancellationToken;

        public Task<ForgeCueDeviceFlowSession> Task => _tcs.Task;

        public DeviceFlowStartCompletion(CancellationToken cancellationToken = default)
        {
            _cancellationToken = cancellationToken;
        }

        public void Complete(bool ok, nint sessionPtr, string? infoJson, string? errorJson)
        {
            if (!ok || sessionPtr == 0)
            {
                if (sessionPtr != 0)
                {
                    NativeMethods.forgecue_device_flow_session_free(sessionPtr);
                }

                ForgeCueException ex = ForgeCueException.FromErrorJson(errorJson);
                if (IsCancelledError(ex))
                {
                    if (_cancellationToken.IsCancellationRequested)
                    {
                        _tcs.TrySetCanceled(_cancellationToken);
                    }
                    else
                    {
                        _tcs.TrySetCanceled();
                    }
                    return;
                }

                _tcs.TrySetException(ex);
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
