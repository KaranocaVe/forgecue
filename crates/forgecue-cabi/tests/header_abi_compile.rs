//! P0.3 Real C99-compiled header verification test for `forgecue_cabi.h`.
//!
//! Guarantees at test time that:
//! 1. `include/forgecue_cabi.h` compiles cleanly under strict pedantic C99
//!    (`cc -std=c99 -Wall -Wextra -Werror -pedantic -fsyntax-only`) AND C++20 (when available).
//! 2. Every single exported symbol has an EXACT matching C99 typed function pointer in the
//!    compiled `.c` program AND an EXACT matching Rust `extern "C" fn(...)` signature in Rust.
//! 3. The set of symbols declared in `include/forgecue_cabi.h`, the set of symbols exported
//!    across `src/*.rs`, and `ALL_HEADER_SYMBOLS` (88 symbols) are strictly identical — and
//!    every symbol's parameter count matches between C header and Rust source!

#![allow(unsafe_code)]
#![allow(clippy::expect_used)]
#![deny(clippy::panic)]
#![deny(clippy::undocumented_unsafe_blocks)]

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::{c_char, c_void};
use std::path::Path;
use std::process::Command;

use forgecue_cabi::{
    ForgeCueAsyncCallback, ForgeCueCancelToken, ForgeCueDeviceFlowSession,
    ForgeCueDeviceFlowStartCallback, ForgeCueEngine, ForgeCueEventCallback, ForgeCueJsonResult,
    ForgeCueProgressCallback, ForgeCueResyncCallback, ForgeCueSubscription, ForgeCueUserDataDrop,
};

/// Canonical list of all 88 exported C99 ABI symbols (Contract Version 0.8.0).
pub const ALL_HEADER_SYMBOLS: [&str; 88] = [
    // Contract & Memory (4)
    "forgecue_cabi_contract_version",
    "forgecue_cabi_active_engine_count",
    "forgecue_string_free",
    "forgecue_json_result_free",
    // Localization, Shortcuts, Delivery & Presentation Helpers (13)
    "forgecue_supported_languages",
    "forgecue_resolve_language",
    "forgecue_plural_category",
    "forgecue_validate_shortcut",
    "forgecue_plan_notification_delivery",
    "forgecue_parse_filter_token_list",
    "forgecue_classify_relative_time",
    "forgecue_classify_date_group",
    "forgecue_classify_batch_done",
    "forgecue_is_network_host_label",
    "forgecue_avatar_palette_index",
    "forgecue_wcag_adjusted_label_rgb",
    "forgecue_semantic_tone",
    // Cancellation Tokens (4)
    "forgecue_cancel_token_new",
    "forgecue_cancel_token_cancel",
    "forgecue_cancel_token_is_cancelled",
    "forgecue_cancel_token_free",
    // Engine Lifecycle (5)
    "forgecue_engine_new",
    "forgecue_engine_free",
    "forgecue_engine_is_running",
    "forgecue_engine_start",
    "forgecue_engine_shutdown",
    // Event Subscription (4)
    "forgecue_engine_subscribe",
    "forgecue_subscription_initial_snapshot",
    "forgecue_subscription_unsubscribe",
    "forgecue_subscription_free",
    // Power & Network Hooks (4)
    "forgecue_engine_notify_system_sleep",
    "forgecue_engine_notify_system_wake",
    "forgecue_engine_notify_network_change",
    "forgecue_engine_notify_window_focused",
    // Synchronous Reads & Configuration (23)
    "forgecue_engine_snapshot",
    "forgecue_engine_list_providers",
    "forgecue_engine_list_accounts",
    "forgecue_engine_account_web_urls",
    "forgecue_engine_get_notification",
    "forgecue_engine_query_notifications",
    "forgecue_engine_query_grouped_notifications",
    "forgecue_engine_query_groups",
    "forgecue_engine_container_summaries",
    "forgecue_engine_facet_counts",
    "forgecue_engine_facet_counts_filtered",
    "forgecue_engine_get_config",
    "forgecue_engine_update_config",
    "forgecue_engine_patch_config_json",
    "forgecue_engine_reload_config",
    "forgecue_engine_config_path",
    "forgecue_engine_config_check",
    "forgecue_engine_config_schema_json",
    "forgecue_engine_local_account_filters",
    "forgecue_engine_validate_search_token",
    "forgecue_engine_import_gitify_config",
    "forgecue_engine_reset_settings",
    "forgecue_engine_reset_config_file",
    // Asynchronous Accounts & Authentication (13)
    "forgecue_engine_add_account_pat",
    "forgecue_engine_add_account_public",
    "forgecue_engine_start_github_device_flow",
    "forgecue_device_flow_session_info",
    "forgecue_device_flow_session_free",
    "forgecue_engine_poll_github_device_flow",
    "forgecue_engine_discover_github_cli_accounts",
    "forgecue_engine_add_account_github_cli",
    "forgecue_engine_remove_account",
    "forgecue_engine_set_primary_account",
    "forgecue_engine_set_account_delivery_policy",
    "forgecue_engine_reset_account_delivery_policy",
    "forgecue_engine_refresh_account_metadata",
    // Asynchronous Notifications & Configuration (18)
    "forgecue_engine_refresh",
    "forgecue_engine_refresh_account_async",
    "forgecue_engine_mark_as_read",
    "forgecue_engine_mark_as_done",
    "forgecue_engine_resolve_notifications",
    "forgecue_engine_mark_repository",
    "forgecue_engine_mark_all",
    "forgecue_engine_unsubscribe",
    "forgecue_engine_resolve_notification_url",
    "forgecue_engine_open_notification",
    "forgecue_engine_set_local_account_filters",
    "forgecue_engine_update_config_json_async",
    "forgecue_engine_patch_config_json_async",
    "forgecue_engine_reload_config_async",
    "forgecue_engine_import_gitify_config_async",
    "forgecue_engine_reset_settings_async",
    "forgecue_engine_reset_config_file_async",
    "forgecue_engine_full_reset",
];

/// Single-source signature matrix: each entry binds the Rust `extern "C"` export at compile time
/// AND emits a C99 typed function pointer check for real `cc -std=c99 -Werror -pedantic` compilation.
#[test]
fn rust_exports_and_c99_header_compile_with_exact_signatures() {
    let mut c_checks: Vec<(&'static str, &'static str, usize)> = Vec::with_capacity(88);

    macro_rules! check_sym {
        ($sym:ident, $rust_ty:ty, $c_ptr_decl:literal, $arity:literal) => {{
            let _rust_fn: $rust_ty = forgecue_cabi::$sym;
            let _ = _rust_fn;
            c_checks.push((stringify!($sym), $c_ptr_decl, $arity));
        }};
    }

    // Contract & Memory (4)
    check_sym!(
        forgecue_cabi_contract_version,
        extern "C" fn() -> *const c_char,
        "const char* (*p)(void) = &forgecue_cabi_contract_version;",
        0
    );
    check_sym!(
        forgecue_cabi_active_engine_count,
        extern "C" fn() -> u64,
        "uint64_t (*p)(void) = &forgecue_cabi_active_engine_count;",
        0
    );
    check_sym!(
        forgecue_string_free,
        unsafe extern "C" fn(*mut c_char),
        "void (*p)(char*) = &forgecue_string_free;",
        1
    );
    check_sym!(
        forgecue_json_result_free,
        unsafe extern "C" fn(ForgeCueJsonResult),
        "void (*p)(ForgeCueJsonResult) = &forgecue_json_result_free;",
        1
    );

    // Localization, Shortcuts, Delivery & Presentation Helpers (13)
    check_sym!(
        forgecue_supported_languages,
        extern "C" fn() -> ForgeCueJsonResult,
        "ForgeCueJsonResult (*p)(void) = &forgecue_supported_languages;",
        0
    );
    check_sym!(
        forgecue_resolve_language,
        unsafe extern "C" fn(*const c_char, *const c_char) -> ForgeCueJsonResult,
        "ForgeCueJsonResult (*p)(const char*, const char*) = &forgecue_resolve_language;",
        2
    );
    check_sym!(
        forgecue_plural_category,
        unsafe extern "C" fn(*const c_char, u64) -> ForgeCueJsonResult,
        "ForgeCueJsonResult (*p)(const char*, uint64_t) = &forgecue_plural_category;",
        2
    );
    check_sym!(
        forgecue_validate_shortcut,
        unsafe extern "C" fn(*const c_char) -> ForgeCueJsonResult,
        "ForgeCueJsonResult (*p)(const char*) = &forgecue_validate_shortcut;",
        1
    );
    check_sym!(
        forgecue_plan_notification_delivery,
        unsafe extern "C" fn(*const c_char) -> ForgeCueJsonResult,
        "ForgeCueJsonResult (*p)(const char*) = &forgecue_plan_notification_delivery;",
        1
    );
    check_sym!(
        forgecue_parse_filter_token_list,
        unsafe extern "C" fn(*const c_char) -> ForgeCueJsonResult,
        "ForgeCueJsonResult (*p)(const char*) = &forgecue_parse_filter_token_list;",
        1
    );
    check_sym!(
        forgecue_classify_relative_time,
        extern "C" fn(i64, i64, i64) -> ForgeCueJsonResult,
        "ForgeCueJsonResult (*p)(int64_t, int64_t, int64_t) = &forgecue_classify_relative_time;",
        3
    );
    check_sym!(
        forgecue_classify_date_group,
        unsafe extern "C" fn(*const c_char, *const c_char) -> ForgeCueJsonResult,
        "ForgeCueJsonResult (*p)(const char*, const char*) = &forgecue_classify_date_group;",
        2
    );
    check_sym!(
        forgecue_classify_batch_done,
        unsafe extern "C" fn(*const c_char) -> ForgeCueJsonResult,
        "ForgeCueJsonResult (*p)(const char*) = &forgecue_classify_batch_done;",
        1
    );
    check_sym!(
        forgecue_is_network_host_label,
        unsafe extern "C" fn(*const c_char) -> i32,
        "int32_t (*p)(const char*) = &forgecue_is_network_host_label;",
        1
    );
    check_sym!(
        forgecue_avatar_palette_index,
        unsafe extern "C" fn(*const c_char, u32) -> u32,
        "uint32_t (*p)(const char*, uint32_t) = &forgecue_avatar_palette_index;",
        2
    );
    check_sym!(
        forgecue_wcag_adjusted_label_rgb,
        unsafe extern "C" fn(*const c_char, i32) -> ForgeCueJsonResult,
        "ForgeCueJsonResult (*p)(const char*, int32_t) = &forgecue_wcag_adjusted_label_rgb;",
        2
    );
    check_sym!(
        forgecue_semantic_tone,
        unsafe extern "C" fn(*const c_char, *const c_char, *const c_char) -> ForgeCueJsonResult,
        "ForgeCueJsonResult (*p)(const char*, const char*, const char*) = &forgecue_semantic_tone;",
        3
    );

    // Cancellation Tokens (4)
    check_sym!(
        forgecue_cancel_token_new,
        extern "C" fn() -> *mut ForgeCueCancelToken,
        "ForgeCueCancelToken* (*p)(void) = &forgecue_cancel_token_new;",
        0
    );
    check_sym!(
        forgecue_cancel_token_cancel,
        unsafe extern "C" fn(*const ForgeCueCancelToken),
        "void (*p)(const ForgeCueCancelToken*) = &forgecue_cancel_token_cancel;",
        1
    );
    check_sym!(
        forgecue_cancel_token_is_cancelled,
        unsafe extern "C" fn(*const ForgeCueCancelToken) -> i32,
        "int32_t (*p)(const ForgeCueCancelToken*) = &forgecue_cancel_token_is_cancelled;",
        1
    );
    check_sym!(
        forgecue_cancel_token_free,
        unsafe extern "C" fn(*mut ForgeCueCancelToken),
        "void (*p)(ForgeCueCancelToken*) = &forgecue_cancel_token_free;",
        1
    );

    // Engine Lifecycle (5)
    check_sym!(
        forgecue_engine_new,
        unsafe extern "C" fn(*const c_char, *mut *mut c_char) -> *mut ForgeCueEngine,
        "ForgeCueEngine* (*p)(const char*, char**) = &forgecue_engine_new;",
        2
    );
    check_sym!(
        forgecue_engine_free,
        unsafe extern "C" fn(*mut ForgeCueEngine),
        "void (*p)(ForgeCueEngine*) = &forgecue_engine_free;",
        1
    );
    check_sym!(
        forgecue_engine_is_running,
        unsafe extern "C" fn(*const ForgeCueEngine) -> i32,
        "int32_t (*p)(const ForgeCueEngine*) = &forgecue_engine_is_running;",
        1
    );
    check_sym!(
        forgecue_engine_start,
        unsafe extern "C" fn(*const ForgeCueEngine, ForgeCueAsyncCallback, *mut c_void),
        "void (*p)(const ForgeCueEngine*, ForgeCueAsyncCallback, void*) = &forgecue_engine_start;",
        3
    );
    check_sym!(
        forgecue_engine_shutdown,
        unsafe extern "C" fn(*const ForgeCueEngine, ForgeCueAsyncCallback, *mut c_void),
        "void (*p)(const ForgeCueEngine*, ForgeCueAsyncCallback, void*) = &forgecue_engine_shutdown;",
        3
    );

    // Event Subscription (4)
    check_sym!(
        forgecue_engine_subscribe,
        unsafe extern "C" fn(
            *const ForgeCueEngine,
            ForgeCueEventCallback,
            ForgeCueProgressCallback,
            ForgeCueResyncCallback,
            ForgeCueUserDataDrop,
            *mut c_void,
            *mut *mut c_char,
        ) -> *mut ForgeCueSubscription,
        "ForgeCueSubscription* (*p)(const ForgeCueEngine*, ForgeCueEventCallback, ForgeCueProgressCallback, ForgeCueResyncCallback, ForgeCueUserDataDrop, void*, char**) = &forgecue_engine_subscribe;",
        7
    );
    check_sym!(
        forgecue_subscription_initial_snapshot,
        unsafe extern "C" fn(*const ForgeCueSubscription) -> ForgeCueJsonResult,
        "ForgeCueJsonResult (*p)(const ForgeCueSubscription*) = &forgecue_subscription_initial_snapshot;",
        1
    );
    check_sym!(
        forgecue_subscription_unsubscribe,
        unsafe extern "C" fn(*const ForgeCueSubscription),
        "void (*p)(const ForgeCueSubscription*) = &forgecue_subscription_unsubscribe;",
        1
    );
    check_sym!(
        forgecue_subscription_free,
        unsafe extern "C" fn(*mut ForgeCueSubscription),
        "void (*p)(ForgeCueSubscription*) = &forgecue_subscription_free;",
        1
    );

    // Power & Network Hooks (4)
    check_sym!(
        forgecue_engine_notify_system_sleep,
        unsafe extern "C" fn(*const ForgeCueEngine),
        "void (*p)(const ForgeCueEngine*) = &forgecue_engine_notify_system_sleep;",
        1
    );
    check_sym!(
        forgecue_engine_notify_system_wake,
        unsafe extern "C" fn(*const ForgeCueEngine),
        "void (*p)(const ForgeCueEngine*) = &forgecue_engine_notify_system_wake;",
        1
    );
    check_sym!(
        forgecue_engine_notify_network_change,
        unsafe extern "C" fn(*const ForgeCueEngine, i32),
        "void (*p)(const ForgeCueEngine*, int32_t) = &forgecue_engine_notify_network_change;",
        2
    );
    check_sym!(
        forgecue_engine_notify_window_focused,
        unsafe extern "C" fn(*const ForgeCueEngine, ForgeCueAsyncCallback, *mut c_void),
        "void (*p)(const ForgeCueEngine*, ForgeCueAsyncCallback, void*) = &forgecue_engine_notify_window_focused;",
        3
    );

    // Synchronous Reads & Configuration (23)
    check_sym!(
        forgecue_engine_snapshot,
        unsafe extern "C" fn(*const ForgeCueEngine) -> ForgeCueJsonResult,
        "ForgeCueJsonResult (*p)(const ForgeCueEngine*) = &forgecue_engine_snapshot;",
        1
    );
    check_sym!(
        forgecue_engine_list_providers,
        unsafe extern "C" fn(*const ForgeCueEngine) -> ForgeCueJsonResult,
        "ForgeCueJsonResult (*p)(const ForgeCueEngine*) = &forgecue_engine_list_providers;",
        1
    );
    check_sym!(
        forgecue_engine_list_accounts,
        unsafe extern "C" fn(*const ForgeCueEngine) -> ForgeCueJsonResult,
        "ForgeCueJsonResult (*p)(const ForgeCueEngine*) = &forgecue_engine_list_accounts;",
        1
    );
    check_sym!(
        forgecue_engine_account_web_urls,
        unsafe extern "C" fn(*const ForgeCueEngine, *const c_char) -> ForgeCueJsonResult,
        "ForgeCueJsonResult (*p)(const ForgeCueEngine*, const char*) = &forgecue_engine_account_web_urls;",
        2
    );
    check_sym!(
        forgecue_engine_get_notification,
        unsafe extern "C" fn(
            *const ForgeCueEngine,
            *const c_char,
            *const c_char,
        ) -> ForgeCueJsonResult,
        "ForgeCueJsonResult (*p)(const ForgeCueEngine*, const char*, const char*) = &forgecue_engine_get_notification;",
        3
    );
    check_sym!(
        forgecue_engine_query_notifications,
        unsafe extern "C" fn(*const ForgeCueEngine, *const c_char) -> ForgeCueJsonResult,
        "ForgeCueJsonResult (*p)(const ForgeCueEngine*, const char*) = &forgecue_engine_query_notifications;",
        2
    );
    check_sym!(
        forgecue_engine_query_grouped_notifications,
        unsafe extern "C" fn(*const ForgeCueEngine, *const c_char) -> ForgeCueJsonResult,
        "ForgeCueJsonResult (*p)(const ForgeCueEngine*, const char*) = &forgecue_engine_query_grouped_notifications;",
        2
    );
    check_sym!(
        forgecue_engine_query_groups,
        unsafe extern "C" fn(*const ForgeCueEngine, *const c_char) -> ForgeCueJsonResult,
        "ForgeCueJsonResult (*p)(const ForgeCueEngine*, const char*) = &forgecue_engine_query_groups;",
        2
    );
    check_sym!(
        forgecue_engine_container_summaries,
        unsafe extern "C" fn(*const ForgeCueEngine) -> ForgeCueJsonResult,
        "ForgeCueJsonResult (*p)(const ForgeCueEngine*) = &forgecue_engine_container_summaries;",
        1
    );
    check_sym!(
        forgecue_engine_facet_counts,
        unsafe extern "C" fn(*const ForgeCueEngine) -> ForgeCueJsonResult,
        "ForgeCueJsonResult (*p)(const ForgeCueEngine*) = &forgecue_engine_facet_counts;",
        1
    );
    check_sym!(
        forgecue_engine_facet_counts_filtered,
        unsafe extern "C" fn(*const ForgeCueEngine, i32) -> ForgeCueJsonResult,
        "ForgeCueJsonResult (*p)(const ForgeCueEngine*, int32_t) = &forgecue_engine_facet_counts_filtered;",
        2
    );
    check_sym!(
        forgecue_engine_get_config,
        unsafe extern "C" fn(*const ForgeCueEngine) -> ForgeCueJsonResult,
        "ForgeCueJsonResult (*p)(const ForgeCueEngine*) = &forgecue_engine_get_config;",
        1
    );
    check_sym!(
        forgecue_engine_update_config,
        unsafe extern "C" fn(*const ForgeCueEngine, *const c_char) -> ForgeCueJsonResult,
        "ForgeCueJsonResult (*p)(const ForgeCueEngine*, const char*) = &forgecue_engine_update_config;",
        2
    );
    check_sym!(
        forgecue_engine_patch_config_json,
        unsafe extern "C" fn(*const ForgeCueEngine, *const c_char) -> ForgeCueJsonResult,
        "ForgeCueJsonResult (*p)(const ForgeCueEngine*, const char*) = &forgecue_engine_patch_config_json;",
        2
    );
    check_sym!(
        forgecue_engine_reload_config,
        unsafe extern "C" fn(*const ForgeCueEngine) -> ForgeCueJsonResult,
        "ForgeCueJsonResult (*p)(const ForgeCueEngine*) = &forgecue_engine_reload_config;",
        1
    );
    check_sym!(
        forgecue_engine_config_path,
        unsafe extern "C" fn(*const ForgeCueEngine) -> ForgeCueJsonResult,
        "ForgeCueJsonResult (*p)(const ForgeCueEngine*) = &forgecue_engine_config_path;",
        1
    );
    check_sym!(
        forgecue_engine_config_check,
        unsafe extern "C" fn(*const ForgeCueEngine) -> ForgeCueJsonResult,
        "ForgeCueJsonResult (*p)(const ForgeCueEngine*) = &forgecue_engine_config_check;",
        1
    );
    check_sym!(
        forgecue_engine_config_schema_json,
        unsafe extern "C" fn(*const ForgeCueEngine) -> ForgeCueJsonResult,
        "ForgeCueJsonResult (*p)(const ForgeCueEngine*) = &forgecue_engine_config_schema_json;",
        1
    );
    check_sym!(
        forgecue_engine_local_account_filters,
        unsafe extern "C" fn(*const ForgeCueEngine) -> ForgeCueJsonResult,
        "ForgeCueJsonResult (*p)(const ForgeCueEngine*) = &forgecue_engine_local_account_filters;",
        1
    );
    check_sym!(
        forgecue_engine_validate_search_token,
        unsafe extern "C" fn(*const ForgeCueEngine, *const c_char) -> ForgeCueJsonResult,
        "ForgeCueJsonResult (*p)(const ForgeCueEngine*, const char*) = &forgecue_engine_validate_search_token;",
        2
    );
    check_sym!(
        forgecue_engine_import_gitify_config,
        unsafe extern "C" fn(*const ForgeCueEngine, *const c_char) -> ForgeCueJsonResult,
        "ForgeCueJsonResult (*p)(const ForgeCueEngine*, const char*) = &forgecue_engine_import_gitify_config;",
        2
    );
    check_sym!(
        forgecue_engine_reset_settings,
        unsafe extern "C" fn(*const ForgeCueEngine) -> ForgeCueJsonResult,
        "ForgeCueJsonResult (*p)(const ForgeCueEngine*) = &forgecue_engine_reset_settings;",
        1
    );
    check_sym!(
        forgecue_engine_reset_config_file,
        unsafe extern "C" fn(*const ForgeCueEngine) -> ForgeCueJsonResult,
        "ForgeCueJsonResult (*p)(const ForgeCueEngine*) = &forgecue_engine_reset_config_file;",
        1
    );

    // Asynchronous Accounts & Authentication (13)
    check_sym!(
        forgecue_engine_add_account_pat,
        unsafe extern "C" fn(
            *const ForgeCueEngine,
            *const c_char,
            *const ForgeCueCancelToken,
            ForgeCueAsyncCallback,
            *mut c_void,
        ),
        "void (*p)(const ForgeCueEngine*, const char*, const ForgeCueCancelToken*, ForgeCueAsyncCallback, void*) = &forgecue_engine_add_account_pat;",
        5
    );
    check_sym!(
        forgecue_engine_add_account_public,
        unsafe extern "C" fn(
            *const ForgeCueEngine,
            *const c_char,
            *const ForgeCueCancelToken,
            ForgeCueAsyncCallback,
            *mut c_void,
        ),
        "void (*p)(const ForgeCueEngine*, const char*, const ForgeCueCancelToken*, ForgeCueAsyncCallback, void*) = &forgecue_engine_add_account_public;",
        5
    );
    check_sym!(
        forgecue_engine_start_github_device_flow,
        unsafe extern "C" fn(
            *const ForgeCueEngine,
            *const c_char,
            *const ForgeCueCancelToken,
            ForgeCueDeviceFlowStartCallback,
            *mut c_void,
        ),
        "void (*p)(const ForgeCueEngine*, const char*, const ForgeCueCancelToken*, ForgeCueDeviceFlowStartCallback, void*) = &forgecue_engine_start_github_device_flow;",
        5
    );
    check_sym!(
        forgecue_device_flow_session_info,
        unsafe extern "C" fn(*const ForgeCueDeviceFlowSession) -> ForgeCueJsonResult,
        "ForgeCueJsonResult (*p)(const ForgeCueDeviceFlowSession*) = &forgecue_device_flow_session_info;",
        1
    );
    check_sym!(
        forgecue_device_flow_session_free,
        unsafe extern "C" fn(*mut ForgeCueDeviceFlowSession),
        "void (*p)(ForgeCueDeviceFlowSession*) = &forgecue_device_flow_session_free;",
        1
    );
    check_sym!(
        forgecue_engine_poll_github_device_flow,
        unsafe extern "C" fn(
            *const ForgeCueEngine,
            *const ForgeCueDeviceFlowSession,
            i32,
            *const ForgeCueCancelToken,
            ForgeCueAsyncCallback,
            *mut c_void,
        ),
        "void (*p)(const ForgeCueEngine*, const ForgeCueDeviceFlowSession*, int32_t, const ForgeCueCancelToken*, ForgeCueAsyncCallback, void*) = &forgecue_engine_poll_github_device_flow;",
        6
    );
    check_sym!(
        forgecue_engine_discover_github_cli_accounts,
        unsafe extern "C" fn(
            *const ForgeCueEngine,
            *const c_char,
            *const ForgeCueCancelToken,
            ForgeCueAsyncCallback,
            *mut c_void,
        ),
        "void (*p)(const ForgeCueEngine*, const char*, const ForgeCueCancelToken*, ForgeCueAsyncCallback, void*) = &forgecue_engine_discover_github_cli_accounts;",
        5
    );
    check_sym!(
        forgecue_engine_add_account_github_cli,
        unsafe extern "C" fn(
            *const ForgeCueEngine,
            *const c_char,
            *const ForgeCueCancelToken,
            ForgeCueAsyncCallback,
            *mut c_void,
        ),
        "void (*p)(const ForgeCueEngine*, const char*, const ForgeCueCancelToken*, ForgeCueAsyncCallback, void*) = &forgecue_engine_add_account_github_cli;",
        5
    );
    check_sym!(
        forgecue_engine_remove_account,
        unsafe extern "C" fn(
            *const ForgeCueEngine,
            *const c_char,
            ForgeCueAsyncCallback,
            *mut c_void,
        ),
        "void (*p)(const ForgeCueEngine*, const char*, ForgeCueAsyncCallback, void*) = &forgecue_engine_remove_account;",
        4
    );
    check_sym!(
        forgecue_engine_set_primary_account,
        unsafe extern "C" fn(
            *const ForgeCueEngine,
            *const c_char,
            ForgeCueAsyncCallback,
            *mut c_void,
        ),
        "void (*p)(const ForgeCueEngine*, const char*, ForgeCueAsyncCallback, void*) = &forgecue_engine_set_primary_account;",
        4
    );
    check_sym!(
        forgecue_engine_set_account_delivery_policy,
        unsafe extern "C" fn(
            *const ForgeCueEngine,
            *const c_char,
            ForgeCueAsyncCallback,
            *mut c_void,
        ),
        "void (*p)(const ForgeCueEngine*, const char*, ForgeCueAsyncCallback, void*) = &forgecue_engine_set_account_delivery_policy;",
        4
    );
    check_sym!(
        forgecue_engine_reset_account_delivery_policy,
        unsafe extern "C" fn(
            *const ForgeCueEngine,
            *const c_char,
            ForgeCueAsyncCallback,
            *mut c_void,
        ),
        "void (*p)(const ForgeCueEngine*, const char*, ForgeCueAsyncCallback, void*) = &forgecue_engine_reset_account_delivery_policy;",
        4
    );
    check_sym!(
        forgecue_engine_refresh_account_metadata,
        unsafe extern "C" fn(
            *const ForgeCueEngine,
            *const c_char,
            *const ForgeCueCancelToken,
            ForgeCueAsyncCallback,
            *mut c_void,
        ),
        "void (*p)(const ForgeCueEngine*, const char*, const ForgeCueCancelToken*, ForgeCueAsyncCallback, void*) = &forgecue_engine_refresh_account_metadata;",
        5
    );

    // Asynchronous Notifications & Configuration (18)
    check_sym!(
        forgecue_engine_refresh,
        unsafe extern "C" fn(
            *const ForgeCueEngine,
            i32,
            *const ForgeCueCancelToken,
            ForgeCueAsyncCallback,
            *mut c_void,
        ),
        "void (*p)(const ForgeCueEngine*, int32_t, const ForgeCueCancelToken*, ForgeCueAsyncCallback, void*) = &forgecue_engine_refresh;",
        5
    );
    check_sym!(
        forgecue_engine_refresh_account_async,
        unsafe extern "C" fn(
            *const ForgeCueEngine,
            *const c_char,
            i32,
            *const ForgeCueCancelToken,
            ForgeCueAsyncCallback,
            *mut c_void,
        ),
        "void (*p)(const ForgeCueEngine*, const char*, int32_t, const ForgeCueCancelToken*, ForgeCueAsyncCallback, void*) = &forgecue_engine_refresh_account_async;",
        6
    );
    check_sym!(
        forgecue_engine_mark_as_read,
        unsafe extern "C" fn(
            *const ForgeCueEngine,
            *const c_char,
            *const ForgeCueCancelToken,
            ForgeCueAsyncCallback,
            *mut c_void,
        ),
        "void (*p)(const ForgeCueEngine*, const char*, const ForgeCueCancelToken*, ForgeCueAsyncCallback, void*) = &forgecue_engine_mark_as_read;",
        5
    );
    check_sym!(
        forgecue_engine_mark_as_done,
        unsafe extern "C" fn(
            *const ForgeCueEngine,
            *const c_char,
            *const ForgeCueCancelToken,
            ForgeCueAsyncCallback,
            *mut c_void,
        ),
        "void (*p)(const ForgeCueEngine*, const char*, const ForgeCueCancelToken*, ForgeCueAsyncCallback, void*) = &forgecue_engine_mark_as_done;",
        5
    );
    check_sym!(
        forgecue_engine_resolve_notifications,
        unsafe extern "C" fn(
            *const ForgeCueEngine,
            *const c_char,
            *const ForgeCueCancelToken,
            ForgeCueAsyncCallback,
            *mut c_void,
        ),
        "void (*p)(const ForgeCueEngine*, const char*, const ForgeCueCancelToken*, ForgeCueAsyncCallback, void*) = &forgecue_engine_resolve_notifications;",
        5
    );
    check_sym!(
        forgecue_engine_mark_repository,
        unsafe extern "C" fn(
            *const ForgeCueEngine,
            *const c_char,
            *const ForgeCueCancelToken,
            ForgeCueAsyncCallback,
            *mut c_void,
        ),
        "void (*p)(const ForgeCueEngine*, const char*, const ForgeCueCancelToken*, ForgeCueAsyncCallback, void*) = &forgecue_engine_mark_repository;",
        5
    );
    check_sym!(
        forgecue_engine_mark_all,
        unsafe extern "C" fn(
            *const ForgeCueEngine,
            i32,
            *const ForgeCueCancelToken,
            ForgeCueAsyncCallback,
            *mut c_void,
        ),
        "void (*p)(const ForgeCueEngine*, int32_t, const ForgeCueCancelToken*, ForgeCueAsyncCallback, void*) = &forgecue_engine_mark_all;",
        5
    );
    check_sym!(
        forgecue_engine_unsubscribe,
        unsafe extern "C" fn(
            *const ForgeCueEngine,
            *const c_char,
            *const c_char,
            *const ForgeCueCancelToken,
            ForgeCueAsyncCallback,
            *mut c_void,
        ),
        "void (*p)(const ForgeCueEngine*, const char*, const char*, const ForgeCueCancelToken*, ForgeCueAsyncCallback, void*) = &forgecue_engine_unsubscribe;",
        6
    );
    check_sym!(
        forgecue_engine_resolve_notification_url,
        unsafe extern "C" fn(
            *const ForgeCueEngine,
            *const c_char,
            *const c_char,
            i32,
            *const ForgeCueCancelToken,
            ForgeCueAsyncCallback,
            *mut c_void,
        ),
        "void (*p)(const ForgeCueEngine*, const char*, const char*, int32_t, const ForgeCueCancelToken*, ForgeCueAsyncCallback, void*) = &forgecue_engine_resolve_notification_url;",
        7
    );
    check_sym!(
        forgecue_engine_open_notification,
        unsafe extern "C" fn(
            *const ForgeCueEngine,
            *const c_char,
            *const c_char,
            *const ForgeCueCancelToken,
            ForgeCueAsyncCallback,
            *mut c_void,
        ),
        "void (*p)(const ForgeCueEngine*, const char*, const char*, const ForgeCueCancelToken*, ForgeCueAsyncCallback, void*) = &forgecue_engine_open_notification;",
        6
    );
    check_sym!(
        forgecue_engine_set_local_account_filters,
        unsafe extern "C" fn(
            *const ForgeCueEngine,
            *const c_char,
            ForgeCueAsyncCallback,
            *mut c_void,
        ),
        "void (*p)(const ForgeCueEngine*, const char*, ForgeCueAsyncCallback, void*) = &forgecue_engine_set_local_account_filters;",
        4
    );
    check_sym!(
        forgecue_engine_update_config_json_async,
        unsafe extern "C" fn(
            *const ForgeCueEngine,
            *const c_char,
            ForgeCueAsyncCallback,
            *mut c_void,
        ),
        "void (*p)(const ForgeCueEngine*, const char*, ForgeCueAsyncCallback, void*) = &forgecue_engine_update_config_json_async;",
        4
    );
    check_sym!(
        forgecue_engine_patch_config_json_async,
        unsafe extern "C" fn(
            *const ForgeCueEngine,
            *const c_char,
            ForgeCueAsyncCallback,
            *mut c_void,
        ),
        "void (*p)(const ForgeCueEngine*, const char*, ForgeCueAsyncCallback, void*) = &forgecue_engine_patch_config_json_async;",
        4
    );
    check_sym!(
        forgecue_engine_reload_config_async,
        unsafe extern "C" fn(*const ForgeCueEngine, ForgeCueAsyncCallback, *mut c_void),
        "void (*p)(const ForgeCueEngine*, ForgeCueAsyncCallback, void*) = &forgecue_engine_reload_config_async;",
        3
    );
    check_sym!(
        forgecue_engine_import_gitify_config_async,
        unsafe extern "C" fn(
            *const ForgeCueEngine,
            *const c_char,
            ForgeCueAsyncCallback,
            *mut c_void,
        ),
        "void (*p)(const ForgeCueEngine*, const char*, ForgeCueAsyncCallback, void*) = &forgecue_engine_import_gitify_config_async;",
        4
    );
    check_sym!(
        forgecue_engine_reset_settings_async,
        unsafe extern "C" fn(*const ForgeCueEngine, ForgeCueAsyncCallback, *mut c_void),
        "void (*p)(const ForgeCueEngine*, ForgeCueAsyncCallback, void*) = &forgecue_engine_reset_settings_async;",
        3
    );
    check_sym!(
        forgecue_engine_reset_config_file_async,
        unsafe extern "C" fn(*const ForgeCueEngine, ForgeCueAsyncCallback, *mut c_void),
        "void (*p)(const ForgeCueEngine*, ForgeCueAsyncCallback, void*) = &forgecue_engine_reset_config_file_async;",
        3
    );
    check_sym!(
        forgecue_engine_full_reset,
        unsafe extern "C" fn(*const ForgeCueEngine, ForgeCueAsyncCallback, *mut c_void),
        "void (*p)(const ForgeCueEngine*, ForgeCueAsyncCallback, void*) = &forgecue_engine_full_reset;",
        3
    );

    assert_eq!(c_checks.len(), ALL_HEADER_SYMBOLS.len());

    // 1. Verify exact set equality across ALL_HEADER_SYMBOLS, checked table, header declarations,
    //    and Rust `src/*.rs` exported symbols.
    let expected_set: BTreeSet<String> = ALL_HEADER_SYMBOLS
        .iter()
        .map(|s| (*s).to_string())
        .collect();
    let checked_map: BTreeMap<String, usize> = c_checks
        .iter()
        .map(|(name, _, arity)| ((*name).to_string(), *arity))
        .collect();
    assert_eq!(
        checked_map.keys().cloned().collect::<BTreeSet<_>>(),
        expected_set,
        "checked signature table must cover every symbol in ALL_HEADER_SYMBOLS"
    );

    let header_arities = parse_header_function_arities(include_str!("../include/forgecue_cabi.h"));
    assert_eq!(
        header_arities, checked_map,
        "forgecue_cabi.h symbol names or parameter counts drifted from Rust exports"
    );

    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let rust_exports = collect_rust_exported_symbols(&manifest_dir.join("src"));
    assert_eq!(
        rust_exports, expected_set,
        "exported Rust symbols in crates/forgecue-cabi/src/ drifted from forgecue_cabi.h"
    );

    // 2. Generate a real C99 program that #includes "forgecue_cabi.h" and assigns every single
    //    exported symbol to its exact typed C99 function pointer, then compile with strict flags.
    let mut c_src =
        String::from("#include \"forgecue_cabi.h\"\n\nvoid verify_all_abi_signatures(void) {\n");
    for (_, decl, _) in &c_checks {
        c_src.push_str("    { ");
        c_src.push_str(decl);
        c_src.push_str(" (void)p; }\n");
    }
    c_src.push_str("}\n");

    let tmp = tempfile::tempdir().expect("tempdir");
    let c_path = tmp.path().join("verify_cabi.c");
    std::fs::write(&c_path, &c_src).expect("write verify_cabi.c");

    let include_dir = manifest_dir.join("include");
    let cc_out = Command::new("cc")
        .args([
            "-std=c99",
            "-Wall",
            "-Wextra",
            "-Werror",
            "-pedantic",
            "-fsyntax-only",
            "-I",
        ])
        .arg(&include_dir)
        .arg(&c_path)
        .output()
        .expect("system C compiler `cc` must be available");
    assert!(
        cc_out.status.success(),
        "C99 header verification failed:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&cc_out.stdout),
        String::from_utf8_lossy(&cc_out.stderr),
    );

    // 3. Also verify C++20 `extern "C"` header compatibility if `c++` is available on the host.
    if let Ok(cxx_out) = Command::new("c++")
        .args([
            "-std=c++20",
            "-Wall",
            "-Wextra",
            "-Werror",
            "-fsyntax-only",
            "-x",
            "c++",
            "-I",
        ])
        .arg(&include_dir)
        .arg(&c_path)
        .output()
    {
        assert!(
            cxx_out.status.success(),
            "C++20 header verification failed:\nstdout:\n{}\nstderr:\n{}",
            String::from_utf8_lossy(&cxx_out.stdout),
            String::from_utf8_lossy(&cxx_out.stderr),
        );
    }
}

/// Parse every non-typedef `forgecue_*` function declaration in `forgecue_cabi.h` and count its parameters.
fn parse_header_function_arities(header: &str) -> BTreeMap<String, usize> {
    // Strip block comments first so example code inside doc comments cannot confuse parsing.
    let mut stripped = String::with_capacity(header.len());
    let bytes = header.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if i + 1 < bytes.len() && bytes[i] == b'/' && bytes[i + 1] == b'*' {
            i += 2;
            while i + 1 < bytes.len() && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                i += 1;
            }
            i += 2;
        } else {
            stripped.push(bytes[i] as char);
            i += 1;
        }
    }

    let mut out = BTreeMap::new();
    for stmt in stripped.split(';') {
        let s = stmt.trim();
        if s.is_empty() || s.contains("typedef") {
            continue;
        }
        let Some(pos) = s.find("forgecue_") else {
            continue;
        };
        let rest = &s[pos..];
        let Some(open) = rest.find('(') else {
            continue;
        };
        let Some(close) = rest.rfind(')') else {
            continue;
        };
        let name = rest[..open].trim();
        if !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
            continue;
        }
        let params = rest[open + 1..close].trim();
        let arity = if params.is_empty() || params == "void" {
            0
        } else {
            params.split(',').count()
        };
        out.insert(name.to_string(), arity);
    }
    out
}

/// Collect every exported `forgecue_*` symbol defined across `crates/forgecue-cabi/src/*.rs`
/// (both explicit `pub [unsafe] extern "C" fn forgecue_*` and `cabi_*!(forgecue_*, ...)` macro invocations).
fn collect_rust_exported_symbols(src_dir: &Path) -> BTreeSet<String> {
    let mut symbols = BTreeSet::new();
    let entries = std::fs::read_dir(src_dir).expect("read src dir");
    for entry in entries {
        let path = entry.expect("dir entry").path();
        if path.extension().and_then(|s| s.to_str()) != Some("rs") {
            continue;
        }
        let src = std::fs::read_to_string(&path).expect("read rs");
        for marker in [
            "extern \"C\" fn ",
            "cabi_sync_read!(",
            "cabi_sync_query!(",
            "cabi_async_unit!(",
            "cabi_async_str!(",
            "cabi_async_json_req!(",
            "cabi_async_two_str!(",
        ] {
            let mut rest = src.as_str();
            while let Some(idx) = rest.find(marker) {
                rest = &rest[idx + marker.len()..];
                let trimmed = rest.trim_start();
                let end = trimmed
                    .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
                    .unwrap_or(trimmed.len());
                let ident = &trimmed[..end];
                if ident.starts_with("forgecue_") {
                    symbols.insert(ident.to_string());
                }
            }
        }
    }
    symbols
}
