//! Panic-free C99 ABI adapter exposing the public `forgecue` Rust SDK (via shared
//! `forgecue-bridge`) to native Windows (C# / WinUI 3) and Linux KDE (C++20 / Qt 6 / Kirigami 6)
//! frontends.
//!
//! Architectural invariants:
//! - Depends strictly on `forgecue` + `forgecue-bridge` (never `forgecue-core` or `forgecue-adapters`).
//! - `#![deny(clippy::panic)]` and `std::panic::catch_unwind` at every `extern "C"` boundary.
//! - Every `unsafe` block carries an explicit `SAFETY:` justification.

#![allow(unsafe_code)]
#![allow(clippy::missing_safety_doc)]
#![deny(clippy::panic)]
#![deny(clippy::undocumented_unsafe_blocks)]

use std::ffi::{CString, c_char};
use std::sync::Arc;
use std::sync::atomic::Ordering;

use forgecue_bridge::{BRIDGE_CONTRACT_VERSION_CSTR, BridgeEngineInner};

/* ---- Declarative C-ABI Transport Macros (shared across submodules) ---- */

macro_rules! cabi_sync_read {
    ($name:ident, |$inner:ident| $body:expr) => {
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn $name(
            engine: *const $crate::ForgeCueEngine,
        ) -> $crate::ForgeCueJsonResult {
            $crate::error::guard_json(|| {
                // SAFETY: Valid engine pointer or NULL per header contract.
                let res = unsafe { $crate::engine_ref(engine) }.map(|e| {
                    let $inner = e.inner();
                    $body
                });
                $crate::ForgeCueJsonResult::from_result(res)
            })
        }
    };
}

macro_rules! cabi_sync_query {
    ($name:ident, $method:ident) => {
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn $name(
            engine: *const $crate::ForgeCueEngine,
            params_json: *const ::std::ffi::c_char,
        ) -> $crate::ForgeCueJsonResult {
            $crate::error::guard_json(|| {
                let res = (|| {
                    // SAFETY: Valid engine pointer or NULL per header contract.
                    let e = unsafe { $crate::engine_ref(engine) }?;
                    let raw = {
                        // SAFETY: Valid C string or NULL per header contract.
                        unsafe { $crate::error::read_optional_str(params_json, "params_json") }?
                    };
                    let params: forgecue_bridge::BridgeQueryParams = match raw.map(str::trim) {
                        None | Some("") => forgecue_bridge::BridgeQueryParams::default(),
                        Some(s) => serde_json::from_str(s).map_err(|err| {
                            $crate::error::CabiError::invalid_input(format!(
                                "invalid query JSON: {err}"
                            ))
                        })?,
                    };
                    e.inner()
                        .$method(params)
                        .map_err($crate::error::CabiError::from)
                })();
                $crate::ForgeCueJsonResult::from_result(res)
            })
        }
    };
}

macro_rules! cabi_async_unit {
    ($name:ident, |$inner:ident| $body:expr) => {
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn $name(
            engine: *const $crate::ForgeCueEngine,
            cb: $crate::ForgeCueAsyncCallback,
            user_data: *mut ::std::ffi::c_void,
        ) {
            $crate::error::guard_void(|| {
                // SAFETY: Valid engine pointer or NULL per header contract.
                match unsafe { $crate::engine_ref(engine) } {
                    Ok(e) => e.spawn_json(cb, user_data, |$inner| async move {
                        $body.await.map_err($crate::error::CabiError::from)
                    }),
                    Err(err) => {
                        $crate::engine::deliver_async_result::<()>(
                            cb,
                            user_data as usize,
                            Err(err),
                        );
                    }
                }
            });
        }
    };
}

macro_rules! cabi_async_str {
    ($name:ident, $param:ident, |$inner:ident, $val:ident| $body:expr) => {
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn $name(
            engine: *const $crate::ForgeCueEngine,
            $param: *const ::std::ffi::c_char,
            cb: $crate::ForgeCueAsyncCallback,
            user_data: *mut ::std::ffi::c_void,
        ) {
            $crate::error::guard_void(|| {
                let parsed =
                    (|| -> Result<(&$crate::ForgeCueEngine, String), $crate::error::CabiError> {
                        // SAFETY: Valid engine pointer or NULL per header contract.
                        let e = unsafe { $crate::engine_ref(engine) }?;
                        // SAFETY: Valid C string or NULL per header contract.
                        let s = unsafe {
                            $crate::error::read_required_str($param, stringify!($param))
                        }?
                        .to_string();
                        Ok((e, s))
                    })();
                match parsed {
                    Ok((e, $val)) => e.spawn_json(cb, user_data, move |$inner| async move {
                        $body.await.map_err($crate::error::CabiError::from)
                    }),
                    Err(err) => {
                        $crate::engine::deliver_async_result::<()>(
                            cb,
                            user_data as usize,
                            Err(err),
                        );
                    }
                }
            });
        }
    };
    ($name:ident, $param:ident, cancel, |$inner:ident, $val:ident, $tok:ident| $body:expr) => {
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn $name(
            engine: *const $crate::ForgeCueEngine,
            $param: *const ::std::ffi::c_char,
            cancel: *const $crate::ForgeCueCancelToken,
            cb: $crate::ForgeCueAsyncCallback,
            user_data: *mut ::std::ffi::c_void,
        ) {
            $crate::error::guard_void(|| {
                let parsed =
                    (|| -> Result<(&$crate::ForgeCueEngine, String), $crate::error::CabiError> {
                        // SAFETY: Valid engine pointer or NULL per header contract.
                        let e = unsafe { $crate::engine_ref(engine) }?;
                        // SAFETY: Valid C string or NULL per header contract.
                        let s = unsafe {
                            $crate::error::read_required_str($param, stringify!($param))
                        }?
                        .to_string();
                        Ok((e, s))
                    })();
                match parsed {
                    Ok((e, $val)) => {
                        // SAFETY: Valid cancel token or NULL per header contract.
                        let $tok = unsafe { $crate::clone_cancel_token(cancel) };
                        e.spawn_json(cb, user_data, move |$inner| async move {
                            $body.await.map_err($crate::error::CabiError::from)
                        });
                    }
                    Err(err) => {
                        $crate::engine::deliver_async_result::<()>(
                            cb,
                            user_data as usize,
                            Err(err),
                        );
                    }
                }
            });
        }
    };
}

macro_rules! cabi_async_json_req {
    ($name:ident, $param:ident: $req_ty:ty, |$inner:ident, $req:ident| $body:expr) => {
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn $name(
            engine: *const $crate::ForgeCueEngine,
            $param: *const ::std::ffi::c_char,
            cb: $crate::ForgeCueAsyncCallback,
            user_data: *mut ::std::ffi::c_void,
        ) {
            $crate::error::guard_void(|| {
                let parsed =
                    (|| -> Result<(&$crate::ForgeCueEngine, $req_ty), $crate::error::CabiError> {
                        // SAFETY: Valid engine pointer or NULL per header contract.
                        let e = unsafe { $crate::engine_ref(engine) }?;
                        // SAFETY: Valid C string or NULL per header contract.
                        let raw = unsafe {
                            $crate::error::read_required_str($param, stringify!($param))
                        }?;
                        let req: $req_ty = serde_json::from_str(raw).map_err(|err| {
                            $crate::error::CabiError::invalid_input(format!(
                                "invalid request JSON: {err}"
                            ))
                        })?;
                        Ok((e, req))
                    })();
                match parsed {
                    Ok((e, $req)) => e.spawn_json(cb, user_data, move |$inner| async move {
                        $body.await.map_err($crate::error::CabiError::from)
                    }),
                    Err(err) => {
                        $crate::engine::deliver_async_result::<()>(
                            cb,
                            user_data as usize,
                            Err(err),
                        );
                    }
                }
            });
        }
    };
    ($name:ident, $param:ident: $req_ty:ty, cancel, |$inner:ident, $req:ident, $tok:ident| $body:expr) => {
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn $name(
            engine: *const $crate::ForgeCueEngine,
            $param: *const ::std::ffi::c_char,
            cancel: *const $crate::ForgeCueCancelToken,
            cb: $crate::ForgeCueAsyncCallback,
            user_data: *mut ::std::ffi::c_void,
        ) {
            $crate::error::guard_void(|| {
                let parsed =
                    (|| -> Result<(&$crate::ForgeCueEngine, $req_ty), $crate::error::CabiError> {
                        // SAFETY: Valid engine pointer or NULL per header contract.
                        let e = unsafe { $crate::engine_ref(engine) }?;
                        // SAFETY: Valid C string or NULL per header contract.
                        let raw = unsafe {
                            $crate::error::read_required_str($param, stringify!($param))
                        }?;
                        let req: $req_ty = serde_json::from_str(raw).map_err(|err| {
                            $crate::error::CabiError::invalid_input(format!(
                                "invalid request JSON: {err}"
                            ))
                        })?;
                        Ok((e, req))
                    })();
                match parsed {
                    Ok((e, $req)) => {
                        // SAFETY: Valid cancel token or NULL per header contract.
                        let $tok = unsafe { $crate::clone_cancel_token(cancel) };
                        e.spawn_json(cb, user_data, move |$inner| async move {
                            $body.await.map_err($crate::error::CabiError::from)
                        });
                    }
                    Err(err) => {
                        $crate::engine::deliver_async_result::<()>(
                            cb,
                            user_data as usize,
                            Err(err),
                        );
                    }
                }
            });
        }
    };
}

macro_rules! cabi_async_two_str {
    ($name:ident, $p1:ident, $p2:ident, |$inner:ident, $v1:ident, $v2:ident, $tok:ident| $body:expr) => {
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn $name(
            engine: *const $crate::ForgeCueEngine,
            $p1: *const ::std::ffi::c_char,
            $p2: *const ::std::ffi::c_char,
            cancel: *const $crate::ForgeCueCancelToken,
            cb: $crate::ForgeCueAsyncCallback,
            user_data: *mut ::std::ffi::c_void,
        ) {
            $crate::error::guard_void(|| {
                let parsed = (|| -> Result<(&$crate::ForgeCueEngine, String, String), $crate::error::CabiError> {
                    // SAFETY: Valid engine pointer or NULL per header contract.
                    let e = unsafe { $crate::engine_ref(engine) }?;
                    // SAFETY: Valid C string or NULL per header contract.
                    let a = unsafe { $crate::error::read_required_str($p1, stringify!($p1)) }?
                        .to_string();
                    // SAFETY: Valid C string or NULL per header contract.
                    let b = unsafe { $crate::error::read_required_str($p2, stringify!($p2)) }?
                        .to_string();
                    Ok((e, a, b))
                })();
                match parsed {
                    Ok((e, $v1, $v2)) => {
                        // SAFETY: Valid cancel token or NULL per header contract.
                        let $tok = unsafe { $crate::clone_cancel_token(cancel) };
                        e.spawn_json(cb, user_data, move |$inner| async move {
                            $body.await.map_err($crate::error::CabiError::from)
                        });
                    }
                    Err(err) => {
                        $crate::engine::deliver_async_result::<()>(cb, user_data as usize, Err(err));
                    }
                }
            });
        }
    };
}

mod accounts;
mod config;
mod engine;
mod error;
mod helpers;
mod lifecycle;
mod notifications;

pub use accounts::{
    forgecue_device_flow_session_free, forgecue_device_flow_session_info,
    forgecue_engine_account_web_urls, forgecue_engine_add_account_github_cli,
    forgecue_engine_add_account_pat, forgecue_engine_add_account_public,
    forgecue_engine_discover_github_cli_accounts, forgecue_engine_list_accounts,
    forgecue_engine_list_providers, forgecue_engine_poll_github_device_flow,
    forgecue_engine_refresh_account_metadata, forgecue_engine_remove_account,
    forgecue_engine_reset_account_delivery_policy, forgecue_engine_set_account_delivery_policy,
    forgecue_engine_set_primary_account, forgecue_engine_start_github_device_flow,
};
pub use config::{
    forgecue_engine_config_check, forgecue_engine_config_path, forgecue_engine_config_schema_json,
    forgecue_engine_full_reset, forgecue_engine_get_config, forgecue_engine_import_gitify_config,
    forgecue_engine_import_gitify_config_async, forgecue_engine_local_account_filters,
    forgecue_engine_patch_config_json, forgecue_engine_patch_config_json_async,
    forgecue_engine_reload_config, forgecue_engine_reload_config_async,
    forgecue_engine_reset_config_file, forgecue_engine_reset_config_file_async,
    forgecue_engine_reset_settings, forgecue_engine_reset_settings_async,
    forgecue_engine_set_local_account_filters, forgecue_engine_update_config,
    forgecue_engine_update_config_json_async,
};
pub use engine::{
    ForgeCueAsyncCallback, ForgeCueCancelToken, ForgeCueDeviceFlowSession,
    ForgeCueDeviceFlowStartCallback, ForgeCueEngine, ForgeCueEventCallback,
    ForgeCueProgressCallback, ForgeCueResyncCallback, ForgeCueSubscription, ForgeCueUserDataDrop,
};
pub use error::ForgeCueJsonResult;
pub use helpers::{
    forgecue_avatar_palette_index, forgecue_classify_batch_done, forgecue_classify_date_group,
    forgecue_classify_relative_time, forgecue_engine_validate_search_token,
    forgecue_is_network_host_label, forgecue_parse_filter_token_list,
    forgecue_plan_notification_delivery, forgecue_plural_category, forgecue_resolve_language,
    forgecue_semantic_tone, forgecue_supported_languages, forgecue_validate_shortcut,
    forgecue_wcag_adjusted_label_rgb,
};
pub use lifecycle::{
    forgecue_cancel_token_cancel, forgecue_cancel_token_free, forgecue_cancel_token_is_cancelled,
    forgecue_cancel_token_new, forgecue_engine_free, forgecue_engine_is_running,
    forgecue_engine_new, forgecue_engine_notify_network_change,
    forgecue_engine_notify_system_sleep, forgecue_engine_notify_system_wake,
    forgecue_engine_notify_window_focused, forgecue_engine_shutdown, forgecue_engine_start,
    forgecue_engine_subscribe, forgecue_subscription_free, forgecue_subscription_initial_snapshot,
    forgecue_subscription_unsubscribe,
};
pub use notifications::{
    forgecue_engine_container_summaries, forgecue_engine_facet_counts,
    forgecue_engine_facet_counts_filtered, forgecue_engine_get_notification,
    forgecue_engine_mark_all, forgecue_engine_mark_as_done, forgecue_engine_mark_as_read,
    forgecue_engine_mark_repository, forgecue_engine_open_notification,
    forgecue_engine_query_grouped_notifications, forgecue_engine_query_groups,
    forgecue_engine_query_notifications, forgecue_engine_refresh,
    forgecue_engine_refresh_account_async, forgecue_engine_resolve_notification_url,
    forgecue_engine_resolve_notifications, forgecue_engine_snapshot, forgecue_engine_unsubscribe,
};

use engine::ACTIVE_CABI_ENGINE_INSTANCES;
use error::{CabiError, guard_void};

/* ---- Pointer Borrow Helpers ---- */

/// Borrow an immutable reference to `ForgeCueEngine` or return a structured invalid-input error.
///
/// # Safety
/// Caller must pass a valid, live `ForgeCueEngine*` or NULL.
pub(crate) unsafe fn engine_ref<'a>(
    ptr: *const ForgeCueEngine,
) -> Result<&'a ForgeCueEngine, CabiError> {
    if ptr.is_null() {
        return Err(CabiError::invalid_input("engine must not be null"));
    }
    // SAFETY: Caller guarantees `ptr` points to a live `ForgeCueEngine` until freed.
    Ok(unsafe { &*ptr })
}

/// Clone a `CancellationToken` from an optional raw handle (`NULL` -> `None`).
///
/// # Safety
/// If non-null, `ptr` must point to a live `ForgeCueCancelToken`.
pub(crate) unsafe fn clone_cancel_token(
    ptr: *const ForgeCueCancelToken,
) -> Option<forgecue::CancellationToken> {
    if ptr.is_null() {
        return None;
    }
    // SAFETY: Caller guarantees `ptr` points to a live `ForgeCueCancelToken`.
    Some(unsafe { &*ptr }.token.clone())
}

/* ---- Contract & Memory (4) ---- */

#[unsafe(no_mangle)]
pub extern "C" fn forgecue_cabi_contract_version() -> *const c_char {
    BRIDGE_CONTRACT_VERSION_CSTR.as_ptr()
}

#[unsafe(no_mangle)]
pub extern "C" fn forgecue_cabi_active_engine_count() -> u64 {
    ACTIVE_CABI_ENGINE_INSTANCES.load(Ordering::SeqCst) as u64
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn forgecue_string_free(ptr: *mut c_char) {
    guard_void(|| {
        if !ptr.is_null() {
            // SAFETY: `ptr` was allocated via `CString::into_raw` by this library.
            drop(unsafe { CString::from_raw(ptr) });
        }
    });
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn forgecue_json_result_free(result: ForgeCueJsonResult) {
    guard_void(|| {
        // SAFETY: Both pointers were allocated via `CString::into_raw` or are NULL.
        unsafe {
            forgecue_string_free(result.data);
            forgecue_string_free(result.error);
        }
    });
}

const _: fn() = || {
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<Arc<BridgeEngineInner>>();
};
