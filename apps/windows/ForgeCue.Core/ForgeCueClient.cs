using System.Runtime.InteropServices;
using System.Text.Json;

namespace ForgeCue.Core;

/// <summary>
/// Thread-safe managed wrapper around <c>ForgeCueEngine*</c> in <c>forgecue_cabi.dll</c>.
/// Zero business logic lives in C#; all notification, filter, grouping, capability, and sync
/// semantics are delegated to the shared Rust Core.
/// </summary>
public sealed partial class ForgeCueClient : IAsyncDisposable, IDisposable
{
    private static readonly TimeSpan SyncDisposeShutdownTimeout = TimeSpan.FromSeconds(2);

    private readonly ReaderWriterLockSlim _engineLock = new(LockRecursionPolicy.NoRecursion);
    private nint _engine;
    private int _disposed;
    private int _lockUsers = 1;
    private int _lockRefReleased;

    /// <summary>
    /// Returns the static contract version exported by <c>forgecue_cabi</c> (e.g. <c>"0.8.0"</c>).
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

    /// <summary>
    /// Evaluates the exact CLDR cardinal plural category (<c>"one"</c>, <c>"few"</c>, <c>"many"</c>,
    /// or <c>"other"</c>) for <paramref name="count"/> in <paramref name="languageCode"/>.
    /// </summary>
    public static string PluralCategory(string languageCode, ulong count)
    {
        ArgumentNullException.ThrowIfNull(languageCode);
        return ConsumeJsonResult<string>(
            NativeMethods.forgecue_plural_category(languageCode, count));
    }

    /// <summary>
    /// Parses, validates, and normalizes a global keyboard shortcut accelerator string
    /// (e.g. <c>"CommandOrControl+Shift+Alt+G"</c>) using Rust Core's canonical shortcut parser.
    /// </summary>
    public static CabiShortcut ValidateShortcut(string rawShortcut)
    {
        ArgumentNullException.ThrowIfNull(rawShortcut);
        return ConsumeJsonResult<CabiShortcut>(
            NativeMethods.forgecue_validate_shortcut(rawShortcut));
    }

    /// <summary>
    /// Plans OS notification delivery, burst coalescing, and withdrawal using Rust Core's
    /// <c>BurstNotificationPlanner</c>.
    /// </summary>
    public static CabiDeliveryPlan PlanNotificationDelivery(PlanNotificationDeliveryRequest? request = null)
    {
        string? json = request is null
            ? null
            : JsonSerializer.Serialize(request, ForgeCueJson.WriteOptions);
        return ConsumeJsonResult<CabiDeliveryPlan>(
            NativeMethods.forgecue_plan_notification_delivery(json));
    }

    /// <summary>
    /// Parses a quote-aware whitespace- and/or comma-separated list of search filter tokens into
    /// deduplicated canonical strings preserving first-seen order.
    /// </summary>
    public static List<string> ParseFilterTokenList(string input)
    {
        ArgumentNullException.ThrowIfNull(input);
        return ConsumeJsonResult<List<string>>(
            NativeMethods.forgecue_parse_filter_token_list(input));
    }

    /// <summary>
    /// Classifies elapsed time between <paramref name="updatedAtEpochMs"/> and
    /// <paramref name="nowEpochMs"/> into a locale-independent <see cref="CabiRelativeTime"/> bucket.
    /// Pass <see langword="null"/> for <paramref name="useCalendarAfterDays"/> for no calendar cutoff.
    /// </summary>
    public static CabiRelativeTime ClassifyRelativeTime(
        long updatedAtEpochMs,
        long nowEpochMs,
        long? useCalendarAfterDays = null)
    {
        long cutoff = useCalendarAfterDays is >= 0 ? useCalendarAfterDays.Value : -1L;
        return ConsumeJsonResult<CabiRelativeTime>(
            NativeMethods.forgecue_classify_relative_time(updatedAtEpochMs, nowEpochMs, cutoff));
    }

    /// <summary>
    /// Classifies a <c>YYYY-MM-DD</c> date group header against the caller's local
    /// <c>YYYY-MM-DD</c> today string, returning <see langword="null"/> if either date is invalid.
    /// </summary>
    public static CabiDateGroup? ClassifyDateGroup(string isoDate, string localTodayIso)
    {
        ArgumentNullException.ThrowIfNull(isoDate);
        ArgumentNullException.ThrowIfNull(localTodayIso);
        return ConsumeNullableJsonResult<CabiDateGroup>(
            NativeMethods.forgecue_classify_date_group(isoDate, localTodayIso));
    }

    /// <summary>
    /// Classifies a heterogeneous batch of notification eligibilities for batch
    /// "Mark as Done / Dismiss / Delete" presentation and confirmation gating.
    /// </summary>
    public static CabiBatchDoneSummary ClassifyBatchDone(IReadOnlyList<CabiBatchDoneItem>? items)
    {
        string? json = items is null || items.Count == 0
            ? null
            : JsonSerializer.Serialize(items, ForgeCueJson.WriteOptions);
        return ConsumeJsonResult<CabiBatchDoneSummary>(
            NativeMethods.forgecue_classify_batch_done(json));
    }

    /// <summary>
    /// Returns <see langword="true"/> when <paramref name="label"/> represents a network host literal
    /// (<c>localhost</c>, IPv4, IPv6, bracketed IPv6, or any with <c>:port</c>).
    /// </summary>
    public static bool IsNetworkHostLabel(string? label)
    {
        return NativeMethods.forgecue_is_network_host_label(label) != 0;
    }

    /// <summary>
    /// Computes a deterministic avatar palette index in <c>[0, paletteLen)</c> via canonical 64-bit DJB2 hashing.
    /// </summary>
    public static uint AvatarPaletteIndex(string? seed, uint paletteLen)
    {
        return NativeMethods.forgecue_avatar_palette_index(seed, paletteLen);
    }

    /// <summary>
    /// Adjusts a 6-character RGB hex label color minimally for &gt;= 4.5:1 WCAG AA contrast
    /// against dark (<c>#1e1e1e</c>) or light (<c>#ffffff</c>) surfaces, returning <see langword="null"/> on invalid hex.
    /// </summary>
    public static CabiRgb? WcagAdjustedLabelRgb(string hex, bool isDark)
    {
        ArgumentNullException.ThrowIfNull(hex);
        return ConsumeNullableJsonResult<CabiRgb>(
            NativeMethods.forgecue_wcag_adjusted_label_rgb(hex, isDark ? 1 : 0));
    }

    /// <summary>
    /// Maps a domain presentation value to its canonical semantic tone string
    /// (<c>"neutral"</c>, <c>"accent"</c>, <c>"positive"</c>, <c>"warning"</c>, <c>"critical"</c>, <c>"merged"</c>).
    /// <paramref name="kind"/> must be <c>"subject_state"</c>, <c>"urgency"</c>, <c>"check_status"</c>, or <c>"review_decision"</c>.
    /// </summary>
    public static string SemanticTone(string kind, string value, string? subjectType = null)
    {
        ArgumentNullException.ThrowIfNull(kind);
        ArgumentNullException.ThrowIfNull(value);
        return ConsumeJsonResult<string>(
            NativeMethods.forgecue_semantic_tone(kind, value, subjectType));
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
            _engineLock.Dispose();
            throw ForgeCueException.FromErrorJson(errJson);
        }

        if (errorPtr != 0)
        {
            NativeMethods.forgecue_string_free(errorPtr);
        }

        _engine = engine;
    }

    private bool TryAcquireEngineLockRef()
    {
        while (true)
        {
            int current = Volatile.Read(ref _lockUsers);
            if (current <= 0)
            {
                return false;
            }

            if (Interlocked.CompareExchange(ref _lockUsers, current + 1, current) == current)
            {
                return true;
            }
        }
    }

    private void ReleaseEngineLockRef()
    {
        if (Interlocked.Decrement(ref _lockUsers) == 0)
        {
            _engineLock.Dispose();
        }
    }

    private T WithEngineReadLock<T>(Func<nint, T> action)
    {
        ObjectDisposedException.ThrowIf(Volatile.Read(ref _disposed) != 0, this);
        if (!TryAcquireEngineLockRef())
        {
            throw new ObjectDisposedException(nameof(ForgeCueClient));
        }

        try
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
        finally
        {
            ReleaseEngineLockRef();
        }
    }

    private void TryWithEngineReadLock(Action<nint> action)
    {
        if (Volatile.Read(ref _disposed) != 0 || !TryAcquireEngineLockRef())
        {
            return;
        }

        try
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
        finally
        {
            ReleaseEngineLockRef();
        }
    }

    public bool IsRunning
    {
        get
        {
            if (Volatile.Read(ref _disposed) != 0 || !TryAcquireEngineLockRef())
            {
                return false;
            }

            try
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
            finally
            {
                ReleaseEngineLockRef();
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

    /* ---- Disposal ---- */

    public async ValueTask DisposeAsync()
    {
        if (Interlocked.Exchange(ref _disposed, 1) != 0)
        {
            return;
        }

        Task? shutdownTask = TryStartShutdownBeforeFree();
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
        if (Interlocked.Exchange(ref _disposed, 1) != 0)
        {
            return;
        }

        // Trigger bounded graceful shutdown even when callers use synchronous Dispose() so
        // SQLite WAL checkpoints cleanly and background tasks stop before freeing the engine.
        Task? shutdownTask = TryStartShutdownBeforeFree();
        if (shutdownTask is not null)
        {
            try
            {
                shutdownTask.Wait(SyncDisposeShutdownTimeout);
            }
            catch
            {
                // Best-effort bounded wait before freeing native handle.
            }
        }

        FreeNativeEngine();
    }

    private Task? TryStartShutdownBeforeFree()
    {
        if (!TryAcquireEngineLockRef())
        {
            return null;
        }

        try
        {
            _engineLock.EnterReadLock();
            try
            {
                nint engine = _engine;
                if (engine != 0 && NativeMethods.forgecue_engine_is_running(engine) != 0)
                {
                    return InvokeShutdownLocked(engine);
                }

                return null;
            }
            finally
            {
                _engineLock.ExitReadLock();
            }
        }
        finally
        {
            ReleaseEngineLockRef();
        }
    }

    private void FreeNativeEngine()
    {
        if (Interlocked.Exchange(ref _lockRefReleased, 1) != 0)
        {
            return;
        }

        nint toFree = 0;
        try
        {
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
        finally
        {
            ReleaseEngineLockRef();
        }
    }

    /* ---- Internal Async & JSON Helpers ---- */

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
        ObjectDisposedException.ThrowIf(Volatile.Read(ref _disposed) != 0, this);
        GCHandle gcHandle = default;
        try
        {
            var completion = new AsyncVoidCompletion();
            gcHandle = GCHandle.Alloc(completion);
            nint userData = GCHandle.ToIntPtr(gcHandle);

            WithEngineReadLock(engine =>
            {
                call(engine, &NativeMethods.AsyncJsonCallbackTrampoline, userData);
                return 0;
            });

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
        ObjectDisposedException.ThrowIf(Volatile.Read(ref _disposed) != 0, this);
        CancelTokenBridge? cancelBridge = null;
        GCHandle gcHandle = default;
        try
        {
            cancelBridge = new CancelTokenBridge(cancellationToken);
            var completion = new AsyncVoidCompletion(cancellationToken);
            gcHandle = GCHandle.Alloc(completion);
            nint userData = GCHandle.ToIntPtr(gcHandle);
            nint cancelHandle = cancelBridge.Handle;

            WithEngineReadLock(engine =>
            {
                call(engine, cancelHandle, &NativeMethods.AsyncJsonCallbackTrampoline, userData);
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

    private unsafe Task<string> InvokeRawJsonAsync(NativeEngineAsyncCallNoCancel call)
    {
        ObjectDisposedException.ThrowIf(Volatile.Read(ref _disposed) != 0, this);
        GCHandle gcHandle = default;
        try
        {
            var completion = new AsyncRawJsonCompletion();
            gcHandle = GCHandle.Alloc(completion);
            nint userData = GCHandle.ToIntPtr(gcHandle);

            WithEngineReadLock(engine =>
            {
                call(engine, &NativeMethods.AsyncJsonCallbackTrampoline, userData);
                return 0;
            });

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

    private unsafe Task<T> InvokeJsonAsync<T>(NativeEngineAsyncCallNoCancel call)
    {
        ObjectDisposedException.ThrowIf(Volatile.Read(ref _disposed) != 0, this);
        GCHandle gcHandle = default;
        try
        {
            var completion = new AsyncJsonCompletion<T>();
            gcHandle = GCHandle.Alloc(completion);
            nint userData = GCHandle.ToIntPtr(gcHandle);

            WithEngineReadLock(engine =>
            {
                call(engine, &NativeMethods.AsyncJsonCallbackTrampoline, userData);
                return 0;
            });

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
        ObjectDisposedException.ThrowIf(Volatile.Read(ref _disposed) != 0, this);
        CancelTokenBridge? cancelBridge = null;
        GCHandle gcHandle = default;
        try
        {
            cancelBridge = new CancelTokenBridge(cancellationToken);
            var completion = new AsyncJsonCompletion<T>(cancellationToken);
            gcHandle = GCHandle.Alloc(completion);
            nint userData = GCHandle.ToIntPtr(gcHandle);
            nint cancelHandle = cancelBridge.Handle;

            WithEngineReadLock(engine =>
            {
                call(engine, cancelHandle, &NativeMethods.AsyncJsonCallbackTrampoline, userData);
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

    internal static T? ConsumeNullableJsonResult<T>(ForgeCueJsonResult result) where T : class
    {
        string raw = ConsumeRawJsonResult(result);
        if (string.IsNullOrWhiteSpace(raw) || string.Equals(raw.Trim(), "null", StringComparison.Ordinal))
        {
            return null;
        }

        return JsonSerializer.Deserialize<T>(raw, ForgeCueJson.ReadOptions);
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

    private sealed class AsyncRawJsonCompletion : IAsyncJsonCompletion
    {
        private readonly TaskCompletionSource<string> _tcs = new(TaskCreationOptions.RunContinuationsAsynchronously);

        public Task<string> Task => _tcs.Task;

        public void Complete(bool ok, string? dataJson, string? errorJson)
        {
            if (!ok)
            {
                _tcs.TrySetException(ForgeCueException.FromErrorJson(errorJson));
                return;
            }

            _tcs.TrySetResult(string.IsNullOrEmpty(dataJson) ? "null" : dataJson);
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
