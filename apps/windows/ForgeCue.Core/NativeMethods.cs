using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;

namespace ForgeCue.Core;

/// <summary>
/// C-ABI result struct matching <c>ForgeCueJsonResult</c> in <c>forgecue_cabi.h</c>.
/// </summary>
[StructLayout(LayoutKind.Sequential)]
internal struct ForgeCueJsonResult
{
    public int Ok;
    public nint Data;
    public nint Error;
}

/// <summary>
/// Source-generated P/Invoke declarations matching every exported symbol in
/// <c>crates/forgecue-cabi/include/forgecue_cabi.h</c> (Contract Version 0.8.0 — 88 symbols).
/// </summary>
internal static unsafe partial class NativeMethods
{
    private const string LibraryName = "forgecue_cabi";

    /* ---- Contract & Memory ---- */

    [LibraryImport(LibraryName)]
    internal static partial nint forgecue_cabi_contract_version();

    [LibraryImport(LibraryName)]
    internal static partial ulong forgecue_cabi_active_engine_count();

    [LibraryImport(LibraryName)]
    internal static partial void forgecue_string_free(nint ptr);

    [LibraryImport(LibraryName)]
    internal static partial void forgecue_json_result_free(ForgeCueJsonResult result);

    /* ---- Localization, Shortcuts, Delivery & Presentation Helpers (13) ---- */

    [LibraryImport(LibraryName)]
    internal static partial ForgeCueJsonResult forgecue_supported_languages();

    [LibraryImport(LibraryName, StringMarshalling = StringMarshalling.Utf8)]
    internal static partial ForgeCueJsonResult forgecue_resolve_language(
        string? preference,
        string? systemLocalesJson);

    [LibraryImport(LibraryName, StringMarshalling = StringMarshalling.Utf8)]
    internal static partial ForgeCueJsonResult forgecue_plural_category(
        string languageCode,
        ulong count);

    [LibraryImport(LibraryName, StringMarshalling = StringMarshalling.Utf8)]
    internal static partial ForgeCueJsonResult forgecue_validate_shortcut(
        string rawShortcut);

    [LibraryImport(LibraryName, StringMarshalling = StringMarshalling.Utf8)]
    internal static partial ForgeCueJsonResult forgecue_plan_notification_delivery(
        string? requestJson);

    [LibraryImport(LibraryName, StringMarshalling = StringMarshalling.Utf8)]
    internal static partial ForgeCueJsonResult forgecue_parse_filter_token_list(
        string input);

    [LibraryImport(LibraryName)]
    internal static partial ForgeCueJsonResult forgecue_classify_relative_time(
        long updatedAtEpochMs,
        long nowEpochMs,
        long useCalendarAfterDays);

    [LibraryImport(LibraryName, StringMarshalling = StringMarshalling.Utf8)]
    internal static partial ForgeCueJsonResult forgecue_classify_date_group(
        string isoDate,
        string localTodayIso);

    [LibraryImport(LibraryName, StringMarshalling = StringMarshalling.Utf8)]
    internal static partial ForgeCueJsonResult forgecue_classify_batch_done(
        string? itemsJson);

    [LibraryImport(LibraryName, StringMarshalling = StringMarshalling.Utf8)]
    internal static partial int forgecue_is_network_host_label(
        string? label);

    [LibraryImport(LibraryName, StringMarshalling = StringMarshalling.Utf8)]
    internal static partial uint forgecue_avatar_palette_index(
        string? seed,
        uint paletteLen);

    [LibraryImport(LibraryName, StringMarshalling = StringMarshalling.Utf8)]
    internal static partial ForgeCueJsonResult forgecue_wcag_adjusted_label_rgb(
        string hex,
        int isDark);

    [LibraryImport(LibraryName, StringMarshalling = StringMarshalling.Utf8)]
    internal static partial ForgeCueJsonResult forgecue_semantic_tone(
        string kind,
        string value,
        string? subjectTypeOrNull);

    /* ---- Cancellation Tokens ---- */

    [LibraryImport(LibraryName)]
    internal static partial nint forgecue_cancel_token_new();

    [LibraryImport(LibraryName)]
    internal static partial void forgecue_cancel_token_cancel(nint token);

    [LibraryImport(LibraryName)]
    internal static partial int forgecue_cancel_token_is_cancelled(nint token);

    [LibraryImport(LibraryName)]
    internal static partial void forgecue_cancel_token_free(nint token);

    /* ---- Engine Lifecycle ---- */

    [LibraryImport(LibraryName, StringMarshalling = StringMarshalling.Utf8)]
    internal static partial nint forgecue_engine_new(string? configJson, out nint outErrorJson);

    [LibraryImport(LibraryName)]
    internal static partial void forgecue_engine_free(nint engine);

    [LibraryImport(LibraryName)]
    internal static partial int forgecue_engine_is_running(nint engine);

    [LibraryImport(LibraryName)]
    internal static partial void forgecue_engine_start(
        nint engine,
        delegate* unmanaged[Cdecl]<nint, int, byte*, byte*, void> cb,
        nint userData);

    [LibraryImport(LibraryName)]
    internal static partial void forgecue_engine_shutdown(
        nint engine,
        delegate* unmanaged[Cdecl]<nint, int, byte*, byte*, void> cb,
        nint userData);

    /* ---- Event Subscription ---- */

    [LibraryImport(LibraryName)]
    internal static partial nint forgecue_engine_subscribe(
        nint engine,
        delegate* unmanaged[Cdecl]<nint, byte*, void> onEvent,
        delegate* unmanaged[Cdecl]<nint, byte*, void> onProgress,
        delegate* unmanaged[Cdecl]<nint, ulong, void> onResync,
        delegate* unmanaged[Cdecl]<nint, void> onDrop,
        nint userData,
        out nint outErrorJson);

    [LibraryImport(LibraryName)]
    internal static partial ForgeCueJsonResult forgecue_subscription_initial_snapshot(nint sub);

    [LibraryImport(LibraryName)]
    internal static partial void forgecue_subscription_unsubscribe(nint sub);

    [LibraryImport(LibraryName)]
    internal static partial void forgecue_subscription_free(nint sub);

    /* ---- Power & Network Hooks ---- */

    [LibraryImport(LibraryName)]
    internal static partial void forgecue_engine_notify_system_sleep(nint engine);

    [LibraryImport(LibraryName)]
    internal static partial void forgecue_engine_notify_system_wake(nint engine);

    [LibraryImport(LibraryName)]
    internal static partial void forgecue_engine_notify_network_change(nint engine, int online);

    [LibraryImport(LibraryName)]
    internal static partial void forgecue_engine_notify_window_focused(
        nint engine,
        delegate* unmanaged[Cdecl]<nint, int, byte*, byte*, void> cb,
        nint userData);

    /* ---- Synchronous Reads & Configuration ---- */

    [LibraryImport(LibraryName)]
    internal static partial ForgeCueJsonResult forgecue_engine_snapshot(nint engine);

    [LibraryImport(LibraryName)]
    internal static partial ForgeCueJsonResult forgecue_engine_list_providers(nint engine);

    [LibraryImport(LibraryName)]
    internal static partial ForgeCueJsonResult forgecue_engine_list_accounts(nint engine);

    [LibraryImport(LibraryName, StringMarshalling = StringMarshalling.Utf8)]
    internal static partial ForgeCueJsonResult forgecue_engine_account_web_urls(
        nint engine,
        string accountId);

    [LibraryImport(LibraryName, StringMarshalling = StringMarshalling.Utf8)]
    internal static partial ForgeCueJsonResult forgecue_engine_get_notification(
        nint engine,
        string accountId,
        string notificationId);

    [LibraryImport(LibraryName, StringMarshalling = StringMarshalling.Utf8)]
    internal static partial ForgeCueJsonResult forgecue_engine_query_notifications(
        nint engine,
        string? paramsJson);

    [LibraryImport(LibraryName, StringMarshalling = StringMarshalling.Utf8)]
    internal static partial ForgeCueJsonResult forgecue_engine_query_grouped_notifications(
        nint engine,
        string? paramsJson);

    [LibraryImport(LibraryName, StringMarshalling = StringMarshalling.Utf8)]
    internal static partial ForgeCueJsonResult forgecue_engine_query_groups(
        nint engine,
        string? paramsJson);

    [LibraryImport(LibraryName)]
    internal static partial ForgeCueJsonResult forgecue_engine_container_summaries(nint engine);

    [LibraryImport(LibraryName)]
    internal static partial ForgeCueJsonResult forgecue_engine_facet_counts(nint engine);

    [LibraryImport(LibraryName)]
    internal static partial ForgeCueJsonResult forgecue_engine_facet_counts_filtered(
        nint engine,
        int unreadOnlyMode);

    [LibraryImport(LibraryName)]
    internal static partial ForgeCueJsonResult forgecue_engine_get_config(nint engine);

    [LibraryImport(LibraryName, StringMarshalling = StringMarshalling.Utf8)]
    internal static partial ForgeCueJsonResult forgecue_engine_update_config(
        nint engine,
        string configJson);

    [LibraryImport(LibraryName, StringMarshalling = StringMarshalling.Utf8)]
    internal static partial ForgeCueJsonResult forgecue_engine_patch_config_json(
        nint engine,
        string patchJson);

    [LibraryImport(LibraryName)]
    internal static partial ForgeCueJsonResult forgecue_engine_reload_config(nint engine);

    [LibraryImport(LibraryName)]
    internal static partial ForgeCueJsonResult forgecue_engine_config_path(nint engine);

    [LibraryImport(LibraryName)]
    internal static partial ForgeCueJsonResult forgecue_engine_config_check(nint engine);

    [LibraryImport(LibraryName)]
    internal static partial ForgeCueJsonResult forgecue_engine_config_schema_json(nint engine);

    [LibraryImport(LibraryName)]
    internal static partial ForgeCueJsonResult forgecue_engine_local_account_filters(nint engine);

    [LibraryImport(LibraryName, StringMarshalling = StringMarshalling.Utf8)]
    internal static partial ForgeCueJsonResult forgecue_engine_validate_search_token(
        nint engine,
        string rawToken);

    [LibraryImport(LibraryName, StringMarshalling = StringMarshalling.Utf8)]
    internal static partial ForgeCueJsonResult forgecue_engine_import_gitify_config(
        nint engine,
        string path);

    [LibraryImport(LibraryName)]
    internal static partial ForgeCueJsonResult forgecue_engine_reset_settings(nint engine);

    [LibraryImport(LibraryName)]
    internal static partial ForgeCueJsonResult forgecue_engine_reset_config_file(nint engine);

    /* ---- Asynchronous Accounts & Authentication ---- */

    [LibraryImport(LibraryName, StringMarshalling = StringMarshalling.Utf8)]
    internal static partial void forgecue_engine_add_account_pat(
        nint engine,
        string requestJson,
        nint cancel,
        delegate* unmanaged[Cdecl]<nint, int, byte*, byte*, void> cb,
        nint userData);

    [LibraryImport(LibraryName, StringMarshalling = StringMarshalling.Utf8)]
    internal static partial void forgecue_engine_add_account_public(
        nint engine,
        string requestJson,
        nint cancel,
        delegate* unmanaged[Cdecl]<nint, int, byte*, byte*, void> cb,
        nint userData);

    [LibraryImport(LibraryName, StringMarshalling = StringMarshalling.Utf8)]
    internal static partial void forgecue_engine_start_github_device_flow(
        nint engine,
        string requestJson,
        nint cancel,
        delegate* unmanaged[Cdecl]<nint, int, nint, byte*, byte*, void> cb,
        nint userData);

    [LibraryImport(LibraryName)]
    internal static partial ForgeCueJsonResult forgecue_device_flow_session_info(nint session);

    [LibraryImport(LibraryName)]
    internal static partial void forgecue_device_flow_session_free(nint session);

    [LibraryImport(LibraryName)]
    internal static partial void forgecue_engine_poll_github_device_flow(
        nint engine,
        nint session,
        int isCustomApp,
        nint cancel,
        delegate* unmanaged[Cdecl]<nint, int, byte*, byte*, void> cb,
        nint userData);

    [LibraryImport(LibraryName, StringMarshalling = StringMarshalling.Utf8)]
    internal static partial void forgecue_engine_discover_github_cli_accounts(
        nint engine,
        string hostname,
        nint cancel,
        delegate* unmanaged[Cdecl]<nint, int, byte*, byte*, void> cb,
        nint userData);

    [LibraryImport(LibraryName, StringMarshalling = StringMarshalling.Utf8)]
    internal static partial void forgecue_engine_add_account_github_cli(
        nint engine,
        string requestJson,
        nint cancel,
        delegate* unmanaged[Cdecl]<nint, int, byte*, byte*, void> cb,
        nint userData);

    [LibraryImport(LibraryName, StringMarshalling = StringMarshalling.Utf8)]
    internal static partial void forgecue_engine_remove_account(
        nint engine,
        string accountId,
        delegate* unmanaged[Cdecl]<nint, int, byte*, byte*, void> cb,
        nint userData);

    [LibraryImport(LibraryName, StringMarshalling = StringMarshalling.Utf8)]
    internal static partial void forgecue_engine_set_primary_account(
        nint engine,
        string accountId,
        delegate* unmanaged[Cdecl]<nint, int, byte*, byte*, void> cb,
        nint userData);

    [LibraryImport(LibraryName, StringMarshalling = StringMarshalling.Utf8)]
    internal static partial void forgecue_engine_set_account_delivery_policy(
        nint engine,
        string requestJson,
        delegate* unmanaged[Cdecl]<nint, int, byte*, byte*, void> cb,
        nint userData);

    [LibraryImport(LibraryName, StringMarshalling = StringMarshalling.Utf8)]
    internal static partial void forgecue_engine_reset_account_delivery_policy(
        nint engine,
        string accountId,
        delegate* unmanaged[Cdecl]<nint, int, byte*, byte*, void> cb,
        nint userData);

    [LibraryImport(LibraryName, StringMarshalling = StringMarshalling.Utf8)]
    internal static partial void forgecue_engine_refresh_account_metadata(
        nint engine,
        string accountId,
        nint cancel,
        delegate* unmanaged[Cdecl]<nint, int, byte*, byte*, void> cb,
        nint userData);

    /* ---- Asynchronous Notifications & Configuration ---- */

    [LibraryImport(LibraryName)]
    internal static partial void forgecue_engine_refresh(
        nint engine,
        int force,
        nint cancel,
        delegate* unmanaged[Cdecl]<nint, int, byte*, byte*, void> cb,
        nint userData);

    [LibraryImport(LibraryName, StringMarshalling = StringMarshalling.Utf8)]
    internal static partial void forgecue_engine_refresh_account_async(
        nint engine,
        string accountId,
        int force,
        nint cancel,
        delegate* unmanaged[Cdecl]<nint, int, byte*, byte*, void> cb,
        nint userData);

    [LibraryImport(LibraryName, StringMarshalling = StringMarshalling.Utf8)]
    internal static partial void forgecue_engine_mark_as_read(
        nint engine,
        string requestJson,
        nint cancel,
        delegate* unmanaged[Cdecl]<nint, int, byte*, byte*, void> cb,
        nint userData);

    [LibraryImport(LibraryName, StringMarshalling = StringMarshalling.Utf8)]
    internal static partial void forgecue_engine_mark_as_done(
        nint engine,
        string requestJson,
        nint cancel,
        delegate* unmanaged[Cdecl]<nint, int, byte*, byte*, void> cb,
        nint userData);

    [LibraryImport(LibraryName, StringMarshalling = StringMarshalling.Utf8)]
    internal static partial void forgecue_engine_resolve_notifications(
        nint engine,
        string requestJson,
        nint cancel,
        delegate* unmanaged[Cdecl]<nint, int, byte*, byte*, void> cb,
        nint userData);

    [LibraryImport(LibraryName, StringMarshalling = StringMarshalling.Utf8)]
    internal static partial void forgecue_engine_mark_repository(
        nint engine,
        string requestJson,
        nint cancel,
        delegate* unmanaged[Cdecl]<nint, int, byte*, byte*, void> cb,
        nint userData);

    [LibraryImport(LibraryName)]
    internal static partial void forgecue_engine_mark_all(
        nint engine,
        int asDone,
        nint cancel,
        delegate* unmanaged[Cdecl]<nint, int, byte*, byte*, void> cb,
        nint userData);

    [LibraryImport(LibraryName, StringMarshalling = StringMarshalling.Utf8)]
    internal static partial void forgecue_engine_unsubscribe(
        nint engine,
        string accountId,
        string notificationId,
        nint cancel,
        delegate* unmanaged[Cdecl]<nint, int, byte*, byte*, void> cb,
        nint userData);

    [LibraryImport(LibraryName, StringMarshalling = StringMarshalling.Utf8)]
    internal static partial void forgecue_engine_resolve_notification_url(
        nint engine,
        string accountId,
        string notificationId,
        int shareable,
        nint cancel,
        delegate* unmanaged[Cdecl]<nint, int, byte*, byte*, void> cb,
        nint userData);

    [LibraryImport(LibraryName, StringMarshalling = StringMarshalling.Utf8)]
    internal static partial void forgecue_engine_open_notification(
        nint engine,
        string accountId,
        string notificationId,
        nint cancel,
        delegate* unmanaged[Cdecl]<nint, int, byte*, byte*, void> cb,
        nint userData);

    [LibraryImport(LibraryName, StringMarshalling = StringMarshalling.Utf8)]
    internal static partial void forgecue_engine_set_local_account_filters(
        nint engine,
        string accountIdsJson,
        delegate* unmanaged[Cdecl]<nint, int, byte*, byte*, void> cb,
        nint userData);

    [LibraryImport(LibraryName, StringMarshalling = StringMarshalling.Utf8)]
    internal static partial void forgecue_engine_update_config_json_async(
        nint engine,
        string configJson,
        delegate* unmanaged[Cdecl]<nint, int, byte*, byte*, void> cb,
        nint userData);

    [LibraryImport(LibraryName, StringMarshalling = StringMarshalling.Utf8)]
    internal static partial void forgecue_engine_patch_config_json_async(
        nint engine,
        string patchJson,
        delegate* unmanaged[Cdecl]<nint, int, byte*, byte*, void> cb,
        nint userData);

    [LibraryImport(LibraryName)]
    internal static partial void forgecue_engine_reload_config_async(
        nint engine,
        delegate* unmanaged[Cdecl]<nint, int, byte*, byte*, void> cb,
        nint userData);

    [LibraryImport(LibraryName, StringMarshalling = StringMarshalling.Utf8)]
    internal static partial void forgecue_engine_import_gitify_config_async(
        nint engine,
        string path,
        delegate* unmanaged[Cdecl]<nint, int, byte*, byte*, void> cb,
        nint userData);

    [LibraryImport(LibraryName)]
    internal static partial void forgecue_engine_reset_settings_async(
        nint engine,
        delegate* unmanaged[Cdecl]<nint, int, byte*, byte*, void> cb,
        nint userData);

    [LibraryImport(LibraryName)]
    internal static partial void forgecue_engine_reset_config_file_async(
        nint engine,
        delegate* unmanaged[Cdecl]<nint, int, byte*, byte*, void> cb,
        nint userData);

    [LibraryImport(LibraryName)]
    internal static partial void forgecue_engine_full_reset(
        nint engine,
        delegate* unmanaged[Cdecl]<nint, int, byte*, byte*, void> cb,
        nint userData);

    /* ---- Static Unmanaged Trampolines ---- */

    [UnmanagedCallersOnly(CallConvs = new[] { typeof(CallConvCdecl) })]
    internal static void AsyncJsonCallbackTrampoline(
        nint userData,
        int ok,
        byte* dataJson,
        byte* errorJson)
    {
        if (userData == 0)
        {
            return;
        }

        GCHandle handle = GCHandle.FromIntPtr(userData);
        try
        {
            string? data = dataJson is null ? null : Marshal.PtrToStringUTF8((nint)dataJson);
            string? error = errorJson is null ? null : Marshal.PtrToStringUTF8((nint)errorJson);
            if (handle.Target is IAsyncJsonCompletion completion)
            {
                completion.Complete(ok != 0, data, error);
            }
        }
        catch
        {
            // Never allow managed exceptions to unwind across the C ABI boundary.
        }
        finally
        {
            if (handle.IsAllocated)
            {
                handle.Free();
            }
        }
    }

    [UnmanagedCallersOnly(CallConvs = new[] { typeof(CallConvCdecl) })]
    internal static void DeviceFlowStartCallbackTrampoline(
        nint userData,
        int ok,
        nint session,
        byte* infoJson,
        byte* errorJson)
    {
        if (userData == 0)
        {
            if (session != 0)
            {
                forgecue_device_flow_session_free(session);
            }
            return;
        }

        GCHandle handle = GCHandle.FromIntPtr(userData);
        try
        {
            string? info = infoJson is null ? null : Marshal.PtrToStringUTF8((nint)infoJson);
            string? error = errorJson is null ? null : Marshal.PtrToStringUTF8((nint)errorJson);
            if (handle.Target is IDeviceFlowStartCompletion completion)
            {
                completion.Complete(ok != 0, session, info, error);
            }
            else if (session != 0)
            {
                forgecue_device_flow_session_free(session);
            }
        }
        catch
        {
            if (session != 0)
            {
                forgecue_device_flow_session_free(session);
            }
        }
        finally
        {
            if (handle.IsAllocated)
            {
                handle.Free();
            }
        }
    }

    [UnmanagedCallersOnly(CallConvs = new[] { typeof(CallConvCdecl) })]
    internal static void SubscriptionEventTrampoline(nint userData, byte* eventJson)
    {
        if (userData == 0 || eventJson is null)
        {
            return;
        }

        try
        {
            GCHandle handle = GCHandle.FromIntPtr(userData);
            if (handle.Target is SubscriptionCallbackContext ctx)
            {
                string? json = Marshal.PtrToStringUTF8((nint)eventJson);
                if (json is not null)
                {
                    ctx.DispatchEvent(json);
                }
            }
        }
        catch
        {
            // Never unwind into native code.
        }
    }

    [UnmanagedCallersOnly(CallConvs = new[] { typeof(CallConvCdecl) })]
    internal static void SubscriptionProgressTrampoline(nint userData, byte* progressJson)
    {
        if (userData == 0 || progressJson is null)
        {
            return;
        }

        try
        {
            GCHandle handle = GCHandle.FromIntPtr(userData);
            if (handle.Target is SubscriptionCallbackContext ctx)
            {
                string? json = Marshal.PtrToStringUTF8((nint)progressJson);
                if (json is not null)
                {
                    ctx.DispatchProgress(json);
                }
            }
        }
        catch
        {
            // Never unwind into native code.
        }
    }

    [UnmanagedCallersOnly(CallConvs = new[] { typeof(CallConvCdecl) })]
    internal static void SubscriptionResyncTrampoline(nint userData, ulong latestRevision)
    {
        if (userData == 0)
        {
            return;
        }

        try
        {
            GCHandle handle = GCHandle.FromIntPtr(userData);
            if (handle.Target is SubscriptionCallbackContext ctx)
            {
                ctx.DispatchResync(latestRevision);
            }
        }
        catch
        {
            // Never unwind into native code.
        }
    }

    [UnmanagedCallersOnly(CallConvs = new[] { typeof(CallConvCdecl) })]
    internal static void SubscriptionDropTrampoline(nint userData)
    {
        if (userData == 0)
        {
            return;
        }

        GCHandle handle = GCHandle.FromIntPtr(userData);
        try
        {
            if (handle.Target is SubscriptionCallbackContext ctx)
            {
                ctx.NotifyDropped();
            }
        }
        catch
        {
            // Never unwind into native code.
        }
        finally
        {
            if (handle.IsAllocated)
            {
                handle.Free();
            }
        }
    }
}

internal interface IAsyncJsonCompletion
{
    void Complete(bool ok, string? dataJson, string? errorJson);
}

internal interface IDeviceFlowStartCompletion
{
    void Complete(bool ok, nint sessionPtr, string? infoJson, string? errorJson);
}
