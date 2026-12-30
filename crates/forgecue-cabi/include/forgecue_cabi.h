#ifndef FORGECUE_CABI_H
#define FORGECUE_CABI_H

/*
 * ForgeCue C99 ABI (Contract Version 0.8.0 — 88 exported C99 ABI symbols)
 *
 * Thin, panic-free C ABI wrapping the public `forgecue` Rust SDK (via shared
 * `forgecue-bridge`) for native Windows (C# / WinUI 3) and Linux KDE
 * (C++20 / Qt 6 / Kirigami 6) frontends.
 *
 * Memory & Threading Rules:
 * - All strings are NUL-terminated UTF-8.
 * - Boolean parameters and boolean return values use `int32_t` (0 = false, non-zero/1 = true).
 * - Synchronous functions returning `ForgeCueJsonResult` transfer ownership of
 *   `data` and `error` to the caller; release via `forgecue_json_result_free`.
 * - Out-parameter `*out_error_json` strings are released via `forgecue_string_free`.
 * - Asynchronous callbacks (`ForgeCueAsyncCallback`) receive BORROWED `const char*`
 *   pointers valid only for the duration of the callback; callers MUST copy any
 *   needed payload and MUST NOT free those pointers.
 * - Event subscription callbacks (`on_event`, `on_progress`, `on_resync`) run on
 *   worker threads in strict FIFO order per subscription with borrowed UTF-8 JSON.
 *   When a subscription stops (via unsubscribe, free, or engine shutdown), `on_drop`
 *   is invoked exactly once after all in-flight callbacks have completed.
 * - `ForgeCueEngine*` is thread-safe for concurrent calls across threads except
 *   `forgecue_engine_free`, which must be called once after no further calls use it.
 */

#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef struct ForgeCueEngine ForgeCueEngine;
typedef struct ForgeCueCancelToken ForgeCueCancelToken;
typedef struct ForgeCueSubscription ForgeCueSubscription;
typedef struct ForgeCueDeviceFlowSession ForgeCueDeviceFlowSession;

typedef struct ForgeCueJsonResult {
    int32_t ok;   /* 1 = success, 0 = error */
    char* data;   /* Owned UTF-8 JSON payload when ok == 1, else NULL */
    char* error;  /* Owned UTF-8 JSON CabiError when ok == 0, else NULL */
} ForgeCueJsonResult;

/* Async JSON callback: `data_json` / `error_json` are BORROWED for the call duration. */
typedef void (*ForgeCueAsyncCallback)(
    void* user_data,
    int32_t ok,
    const char* data_json,
    const char* error_json
);

/* Async device flow start callback: transfers ownership of `session` on ok == 1. */
typedef void (*ForgeCueDeviceFlowStartCallback)(
    void* user_data,
    int32_t ok,
    ForgeCueDeviceFlowSession* session,
    const char* info_json,
    const char* error_json
);

/* Event subscription callbacks (`event_json`/`progress_json` are BORROWED). */
typedef void (*ForgeCueEventCallback)(void* user_data, const char* event_json);
typedef void (*ForgeCueProgressCallback)(void* user_data, const char* progress_json);
typedef void (*ForgeCueResyncCallback)(void* user_data, uint64_t latest_revision);
typedef void (*ForgeCueUserDataDrop)(void* user_data);

/* ---- Contract & Memory (4) ---- */

/* Returns static NUL-terminated contract version string (do NOT free). */
const char* forgecue_cabi_contract_version(void);

/* Active engine handle count (for leak verification tests). */
uint64_t forgecue_cabi_active_engine_count(void);

/* Free a Rust-allocated UTF-8 string (safe on NULL). */
void forgecue_string_free(char* ptr);

/* Free both `data` and `error` inside a `ForgeCueJsonResult` (safe on NULL fields). */
void forgecue_json_result_free(ForgeCueJsonResult result);

/* ---- Localization, Shortcuts, Delivery & Presentation Helpers (13) ---- */

/* Returns JSON array of canonical LanguageDescriptor objects for all supported UI languages. */
ForgeCueJsonResult forgecue_supported_languages(void);

/*
 * Resolve an optional language preference (NULL, "", "system", or BCP-47/POSIX tag) against
 * a JSON array of ordered OS system locale tags (NULL or "[]" if unavailable).
 * Returns a JSON string with the canonical BCP-47 language code (e.g. `"zh-Hant"`).
 */
ForgeCueJsonResult forgecue_resolve_language(
    const char* preference,
    const char* system_locales_json
);

/*
 * Evaluate the CLDR cardinal plural category ("one", "few", "many", "other") for `count`
 * in `language_code` (BCP-47 or POSIX tag; falls back to English if unrecognized).
 * Returns a JSON string (e.g. `"few"`).
 */
ForgeCueJsonResult forgecue_plural_category(
    const char* language_code,
    uint64_t count
);

/*
 * Parse, validate, and normalize a global keyboard shortcut string (e.g. "Alt+CommandOrControl+g").
 * Returns a JSON `BridgeShortcut` object on success or `invalid_input` CabiError on failure.
 */
ForgeCueJsonResult forgecue_validate_shortcut(const char* raw_shortcut);

/*
 * Plan OS notification delivery & withdrawal via `BurstNotificationPlanner`.
 * `request_json` is a JSON object:
 * `{ "newItems": [...], "activeBatchKeys": [...], "removedKeys": [...], "hasRemainingUnread": true }`
 * (or NULL/"{}" for empty input; `hasRemainingUnread` defaults to `true` when omitted).
 * Returns a JSON `BridgeDeliveryPlan` object.
 */
ForgeCueJsonResult forgecue_plan_notification_delivery(const char* request_json);

/*
 * Parse a quote-aware whitespace- and/or comma-separated list of search filter tokens into
 * a deduplicated JSON array of canonical filter strings (e.g. `["org:Acme","repo:\"my repo\""]`).
 */
ForgeCueJsonResult forgecue_parse_filter_token_list(const char* input);

/*
 * Classify elapsed time between `updated_at_epoch_ms` and `now_epoch_ms` into a JSON
 * `BridgeRelativeTime` object (`{ "bucket": ..., "count": ..., "year": ..., "month": ..., "day": ... }`).
 * Pass `use_calendar_after_days < 0` for `None` (no calendar cutoff).
 */
ForgeCueJsonResult forgecue_classify_relative_time(
    int64_t updated_at_epoch_ms,
    int64_t now_epoch_ms,
    int64_t use_calendar_after_days
);

/*
 * Classify a `YYYY-MM-DD` date group header against the caller's local `YYYY-MM-DD` today string.
 * Returns a JSON `BridgeDateGroup` object or JSON `null` if either date string is invalid.
 */
ForgeCueJsonResult forgecue_classify_date_group(
    const char* iso_date,
    const char* local_today_iso
);

/*
 * Classify a JSON array of `BridgeBatchDoneItem` objects (`[{"accountId":"...","eligibility":{...}}]`,
 * or NULL/"[]" for empty) into a JSON `BridgeBatchDoneSummary` object.
 */
ForgeCueJsonResult forgecue_classify_batch_done(const char* items_json);

/*
 * Returns 1 when `label` represents a network host literal (`localhost`, IPv4, IPv6, bracketed IPv6,
 * or any of them with `:port`), otherwise 0 (safe on NULL).
 */
int32_t forgecue_is_network_host_label(const char* label);

/*
 * Deterministic avatar palette index in `[0, palette_len)` derived via canonical 64-bit DJB2 hashing.
 * Returns 0 safely when `seed` is NULL or `palette_len == 0`.
 */
uint32_t forgecue_avatar_palette_index(const char* seed, uint32_t palette_len);

/*
 * Adjust a 6-character RGB hex label color minimally for >= 4.5:1 WCAG AA contrast against
 * dark (`is_dark != 0`, `#1e1e1e`) or light (`is_dark == 0`, `#ffffff`) surfaces.
 * Returns a JSON `BridgeRgb` object (`{"r":...,"g":...,"b":...}`) or JSON `null` on invalid hex.
 */
ForgeCueJsonResult forgecue_wcag_adjusted_label_rgb(const char* hex, int32_t is_dark);

/*
 * Map a domain presentation value to its canonical semantic tone JSON string
 * (`"neutral"`, `"accent"`, `"positive"`, `"warning"`, `"critical"`, `"merged"`).
 * `kind` must be one of `"subject_state"`, `"urgency"`, `"check_status"`, or `"review_decision"`.
 * `subject_type_or_null` is used when `kind` is `"subject_state"` (pass NULL otherwise).
 */
ForgeCueJsonResult forgecue_semantic_tone(
    const char* kind,
    const char* value,
    const char* subject_type_or_null
);

/* ---- Cancellation Tokens (4) ---- */

ForgeCueCancelToken* forgecue_cancel_token_new(void);
void forgecue_cancel_token_cancel(const ForgeCueCancelToken* token);
int32_t forgecue_cancel_token_is_cancelled(const ForgeCueCancelToken* token);
void forgecue_cancel_token_free(ForgeCueCancelToken* token);

/* ---- Engine Lifecycle (5) ---- */

/*
 * Construct a new engine from a `BridgeEngineConfig` JSON object (or NULL/"{}" for defaults).
 * Returns NULL on failure and writes an owned JSON error string to `*out_error_json` (if non-NULL).
 */
ForgeCueEngine* forgecue_engine_new(const char* config_json, char** out_error_json);

/* Destroy an engine handle, stopping background tasks and waiting up to a bounded timeout. */
void forgecue_engine_free(ForgeCueEngine* engine);

int32_t forgecue_engine_is_running(const ForgeCueEngine* engine);

void forgecue_engine_start(
    const ForgeCueEngine* engine,
    ForgeCueAsyncCallback cb,
    void* user_data
);

void forgecue_engine_shutdown(
    const ForgeCueEngine* engine,
    ForgeCueAsyncCallback cb,
    void* user_data
);

/* ---- Event Subscription (4) ---- */

/*
 * Subscribe to reliable state events and coalescing sync progress updates.
 * On failure returns NULL, writes `*out_error_json` (if non-NULL), and does NOT invoke `on_drop`.
 * On success, `on_drop(user_data)` is guaranteed to run exactly once after all callbacks finish.
 */
ForgeCueSubscription* forgecue_engine_subscribe(
    const ForgeCueEngine* engine,
    ForgeCueEventCallback on_event,
    ForgeCueProgressCallback on_progress,
    ForgeCueResyncCallback on_resync,
    ForgeCueUserDataDrop on_drop,
    void* user_data,
    char** out_error_json
);

ForgeCueJsonResult forgecue_subscription_initial_snapshot(const ForgeCueSubscription* sub);
void forgecue_subscription_unsubscribe(const ForgeCueSubscription* sub);
void forgecue_subscription_free(ForgeCueSubscription* sub);

/* ---- Power & Network Hooks (4) ---- */

void forgecue_engine_notify_system_sleep(const ForgeCueEngine* engine);
void forgecue_engine_notify_system_wake(const ForgeCueEngine* engine);
void forgecue_engine_notify_network_change(const ForgeCueEngine* engine, int32_t online);

void forgecue_engine_notify_window_focused(
    const ForgeCueEngine* engine,
    ForgeCueAsyncCallback cb,
    void* user_data
);

/* ---- Synchronous Reads & Configuration (23) ---- */

ForgeCueJsonResult forgecue_engine_snapshot(const ForgeCueEngine* engine);
ForgeCueJsonResult forgecue_engine_list_providers(const ForgeCueEngine* engine);
ForgeCueJsonResult forgecue_engine_list_accounts(const ForgeCueEngine* engine);
ForgeCueJsonResult forgecue_engine_account_web_urls(
    const ForgeCueEngine* engine,
    const char* account_id
);

ForgeCueJsonResult forgecue_engine_get_notification(
    const ForgeCueEngine* engine,
    const char* account_id,
    const char* notification_id
);
ForgeCueJsonResult forgecue_engine_query_notifications(
    const ForgeCueEngine* engine,
    const char* params_json
);
ForgeCueJsonResult forgecue_engine_query_grouped_notifications(
    const ForgeCueEngine* engine,
    const char* params_json
);
ForgeCueJsonResult forgecue_engine_query_groups(
    const ForgeCueEngine* engine,
    const char* params_json
);
ForgeCueJsonResult forgecue_engine_container_summaries(const ForgeCueEngine* engine);
ForgeCueJsonResult forgecue_engine_facet_counts(const ForgeCueEngine* engine);

/*
 * Compute filter facet counts optionally restricted by unread state:
 * `unread_only_mode < 0` => all notifications, `0` => read only, `> 0` => unread only.
 */
ForgeCueJsonResult forgecue_engine_facet_counts_filtered(
    const ForgeCueEngine* engine,
    int32_t unread_only_mode
);

ForgeCueJsonResult forgecue_engine_get_config(const ForgeCueEngine* engine);
ForgeCueJsonResult forgecue_engine_update_config(
    const ForgeCueEngine* engine,
    const char* config_json
);
ForgeCueJsonResult forgecue_engine_patch_config_json(
    const ForgeCueEngine* engine,
    const char* patch_json
);
ForgeCueJsonResult forgecue_engine_reload_config(const ForgeCueEngine* engine);
ForgeCueJsonResult forgecue_engine_config_path(const ForgeCueEngine* engine);
ForgeCueJsonResult forgecue_engine_config_check(const ForgeCueEngine* engine);
ForgeCueJsonResult forgecue_engine_config_schema_json(const ForgeCueEngine* engine);
ForgeCueJsonResult forgecue_engine_local_account_filters(const ForgeCueEngine* engine);
ForgeCueJsonResult forgecue_engine_validate_search_token(
    const ForgeCueEngine* engine,
    const char* raw_token
);
ForgeCueJsonResult forgecue_engine_import_gitify_config(
    const ForgeCueEngine* engine,
    const char* path
);
ForgeCueJsonResult forgecue_engine_reset_settings(const ForgeCueEngine* engine);
ForgeCueJsonResult forgecue_engine_reset_config_file(const ForgeCueEngine* engine);

/* ---- Asynchronous Accounts & Authentication (13) ---- */

void forgecue_engine_add_account_pat(
    const ForgeCueEngine* engine,
    const char* request_json,
    const ForgeCueCancelToken* cancel,
    ForgeCueAsyncCallback cb,
    void* user_data
);

void forgecue_engine_add_account_public(
    const ForgeCueEngine* engine,
    const char* request_json,
    const ForgeCueCancelToken* cancel,
    ForgeCueAsyncCallback cb,
    void* user_data
);

void forgecue_engine_start_github_device_flow(
    const ForgeCueEngine* engine,
    const char* request_json,
    const ForgeCueCancelToken* cancel,
    ForgeCueDeviceFlowStartCallback cb,
    void* user_data
);

ForgeCueJsonResult forgecue_device_flow_session_info(
    const ForgeCueDeviceFlowSession* session
);
void forgecue_device_flow_session_free(ForgeCueDeviceFlowSession* session);

void forgecue_engine_poll_github_device_flow(
    const ForgeCueEngine* engine,
    const ForgeCueDeviceFlowSession* session,
    int32_t is_custom_app,
    const ForgeCueCancelToken* cancel,
    ForgeCueAsyncCallback cb,
    void* user_data
);

void forgecue_engine_discover_github_cli_accounts(
    const ForgeCueEngine* engine,
    const char* hostname,
    const ForgeCueCancelToken* cancel,
    ForgeCueAsyncCallback cb,
    void* user_data
);

void forgecue_engine_add_account_github_cli(
    const ForgeCueEngine* engine,
    const char* request_json,
    const ForgeCueCancelToken* cancel,
    ForgeCueAsyncCallback cb,
    void* user_data
);

void forgecue_engine_remove_account(
    const ForgeCueEngine* engine,
    const char* account_id,
    ForgeCueAsyncCallback cb,
    void* user_data
);

void forgecue_engine_set_primary_account(
    const ForgeCueEngine* engine,
    const char* account_id,
    ForgeCueAsyncCallback cb,
    void* user_data
);

void forgecue_engine_set_account_delivery_policy(
    const ForgeCueEngine* engine,
    const char* request_json,
    ForgeCueAsyncCallback cb,
    void* user_data
);

void forgecue_engine_reset_account_delivery_policy(
    const ForgeCueEngine* engine,
    const char* account_id,
    ForgeCueAsyncCallback cb,
    void* user_data
);

void forgecue_engine_refresh_account_metadata(
    const ForgeCueEngine* engine,
    const char* account_id,
    const ForgeCueCancelToken* cancel,
    ForgeCueAsyncCallback cb,
    void* user_data
);

/* ---- Asynchronous Notifications & Configuration (18) ---- */

void forgecue_engine_refresh(
    const ForgeCueEngine* engine,
    int32_t force,
    const ForgeCueCancelToken* cancel,
    ForgeCueAsyncCallback cb,
    void* user_data
);

void forgecue_engine_refresh_account_async(
    const ForgeCueEngine* engine,
    const char* account_id,
    int32_t force,
    const ForgeCueCancelToken* cancel,
    ForgeCueAsyncCallback cb,
    void* user_data
);

void forgecue_engine_mark_as_read(
    const ForgeCueEngine* engine,
    const char* request_json,
    const ForgeCueCancelToken* cancel,
    ForgeCueAsyncCallback cb,
    void* user_data
);

void forgecue_engine_mark_as_done(
    const ForgeCueEngine* engine,
    const char* request_json,
    const ForgeCueCancelToken* cancel,
    ForgeCueAsyncCallback cb,
    void* user_data
);

void forgecue_engine_resolve_notifications(
    const ForgeCueEngine* engine,
    const char* request_json,
    const ForgeCueCancelToken* cancel,
    ForgeCueAsyncCallback cb,
    void* user_data
);

void forgecue_engine_mark_repository(
    const ForgeCueEngine* engine,
    const char* request_json,
    const ForgeCueCancelToken* cancel,
    ForgeCueAsyncCallback cb,
    void* user_data
);

void forgecue_engine_mark_all(
    const ForgeCueEngine* engine,
    int32_t as_done,
    const ForgeCueCancelToken* cancel,
    ForgeCueAsyncCallback cb,
    void* user_data
);

void forgecue_engine_unsubscribe(
    const ForgeCueEngine* engine,
    const char* account_id,
    const char* notification_id,
    const ForgeCueCancelToken* cancel,
    ForgeCueAsyncCallback cb,
    void* user_data
);

void forgecue_engine_resolve_notification_url(
    const ForgeCueEngine* engine,
    const char* account_id,
    const char* notification_id,
    int32_t shareable,
    const ForgeCueCancelToken* cancel,
    ForgeCueAsyncCallback cb,
    void* user_data
);

void forgecue_engine_open_notification(
    const ForgeCueEngine* engine,
    const char* account_id,
    const char* notification_id,
    const ForgeCueCancelToken* cancel,
    ForgeCueAsyncCallback cb,
    void* user_data
);

void forgecue_engine_set_local_account_filters(
    const ForgeCueEngine* engine,
    const char* account_ids_json,
    ForgeCueAsyncCallback cb,
    void* user_data
);

void forgecue_engine_update_config_json_async(
    const ForgeCueEngine* engine,
    const char* config_json,
    ForgeCueAsyncCallback cb,
    void* user_data
);

void forgecue_engine_patch_config_json_async(
    const ForgeCueEngine* engine,
    const char* patch_json,
    ForgeCueAsyncCallback cb,
    void* user_data
);

void forgecue_engine_reload_config_async(
    const ForgeCueEngine* engine,
    ForgeCueAsyncCallback cb,
    void* user_data
);

void forgecue_engine_import_gitify_config_async(
    const ForgeCueEngine* engine,
    const char* path,
    ForgeCueAsyncCallback cb,
    void* user_data
);

void forgecue_engine_reset_settings_async(
    const ForgeCueEngine* engine,
    ForgeCueAsyncCallback cb,
    void* user_data
);

void forgecue_engine_reset_config_file_async(
    const ForgeCueEngine* engine,
    ForgeCueAsyncCallback cb,
    void* user_data
);

void forgecue_engine_full_reset(
    const ForgeCueEngine* engine,
    ForgeCueAsyncCallback cb,
    void* user_data
);

#ifdef __cplusplus
}
#endif

#endif /* FORGECUE_CABI_H */
