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

public sealed partial class ForgeCueClient
{
    public event Action<CabiStateEvent>? StateEventReceived;
    public event Action<CabiSyncProgress>? SyncProgressChanged;
    public event Action<ulong>? ResyncRequired;

    public CabiStateSnapshot GetSnapshot()
    {
        return WithEngineReadLock(static engine =>
            ConsumeJsonResult<CabiStateSnapshot>(NativeMethods.forgecue_engine_snapshot(engine)));
    }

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
        ObjectDisposedException.ThrowIf(Volatile.Read(ref _disposed) != 0, this);
        var ctx = new SubscriptionCallbackContext(onEvent, onProgress, onResync, onDropped);
        GCHandle gcHandle = GCHandle.Alloc(ctx);
        nint userData = GCHandle.ToIntPtr(gcHandle);

        nint sub = 0;
        nint errorPtr = 0;
        try
        {
            WithEngineReadLock(engine =>
            {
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
                return 0;
            });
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
}
