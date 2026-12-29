using System.Runtime.InteropServices;
using System.Text.Json;

namespace ForgeCue.Core;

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

public sealed partial class ForgeCueClient
{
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
        ObjectDisposedException.ThrowIf(Volatile.Read(ref _disposed) != 0, this);
        string json = JsonSerializer.Serialize(request, ForgeCueJson.WriteOptions);
        CancelTokenBridge? cancelBridge = null;
        GCHandle gcHandle = default;
        try
        {
            cancelBridge = new CancelTokenBridge(cancellationToken);
            var completion = new DeviceFlowStartCompletion(cancellationToken);
            gcHandle = GCHandle.Alloc(completion);
            nint userData = GCHandle.ToIntPtr(gcHandle);
            nint cancelHandle = cancelBridge.Handle;

            WithEngineReadLock(engine =>
            {
                unsafe
                {
                    NativeMethods.forgecue_engine_start_github_device_flow(
                        engine,
                        json,
                        cancelHandle,
                        &NativeMethods.DeviceFlowStartCallbackTrampoline,
                        userData);
                }
                return 0;
            });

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
        ObjectDisposedException.ThrowIf(Volatile.Read(ref _disposed) != 0, this);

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
            nint sessionHandle = sessionLease.Handle;
            nint cancelHandle = cancelBridge.Handle;
            int customFlag = isCustomApp ? 1 : 0;

            WithEngineReadLock(engine =>
            {
                unsafe
                {
                    NativeMethods.forgecue_engine_poll_github_device_flow(
                        engine,
                        sessionHandle,
                        customFlag,
                        cancelHandle,
                        &NativeMethods.AsyncJsonCallbackTrampoline,
                        userData);
                }
                return 0;
            });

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
}
