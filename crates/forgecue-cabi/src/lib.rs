//! Panic-free C99 ABI adapter exposing the public `forgecue` Rust SDK to native Windows
//! (C# / WinUI 3) and Linux KDE (C++20 / Qt 6 / Kirigami 6) frontends.
//!
//! Architectural invariants:
//! - Depends strictly on the public `forgecue` SDK crate; zero notification business logic.
//! - `#![deny(clippy::panic)]` and `std::panic::catch_unwind` at every `extern "C"` boundary.
//! - Every `unsafe` block carries an explicit `SAFETY:` justification.

#![allow(unsafe_code)]
#![allow(clippy::missing_safety_doc)]
#![deny(clippy::panic)]
#![deny(clippy::undocumented_unsafe_blocks)]

mod engine;
mod error;
mod types;

use std::ffi::{CString, c_char, c_void};
use std::ptr;
use std::sync::Arc;
use std::sync::atomic::Ordering;

use forgecue::AccountId;

pub use engine::{
    ForgeCueAsyncCallback, ForgeCueCancelToken, ForgeCueDeviceFlowSession,
    ForgeCueDeviceFlowStartCallback, ForgeCueEngine, ForgeCueEventCallback,
    ForgeCueProgressCallback, ForgeCueResyncCallback, ForgeCueSubscription, ForgeCueUserDataDrop,
};
pub use error::ForgeCueJsonResult;

use engine::{ACTIVE_CABI_ENGINE_INSTANCES, deliver_async_result};
use error::{
    CabiError, guard_json, guard_value, guard_void, read_optional_str, read_required_str,
    write_out_error,
};
use types::{
    AddAccountGhCliRequest, AddAccountPatRequest, AddAccountPublicRequest, CabiEngineConfig,
    CabiQueryParams, MarkRepositoryRequest, NotificationIdsRequest, SetDeliveryPolicyRequest,
    StartDeviceFlowRequest,
};

const CONTRACT_VERSION: &[u8] = b"0.6.0\0";

/* ---- Helpers ---- */

/// Borrow an immutable reference to `ForgeCueEngine` or return a structured invalid-input error.
///
/// # Safety
/// Caller must pass a valid, live `ForgeCueEngine*` or NULL.
unsafe fn engine_ref<'a>(ptr: *const ForgeCueEngine) -> Result<&'a ForgeCueEngine, CabiError> {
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
unsafe fn clone_cancel_token(
    ptr: *const ForgeCueCancelToken,
) -> Option<forgecue::CancellationToken> {
    if ptr.is_null() {
        return None;
    }
    // SAFETY: Caller guarantees `ptr` points to a live `ForgeCueCancelToken`.
    Some(unsafe { &*ptr }.token.clone())
}

/* ---- Contract & Memory ---- */

#[unsafe(no_mangle)]
pub extern "C" fn forgecue_cabi_contract_version() -> *const c_char {
    CONTRACT_VERSION.as_ptr().cast::<c_char>()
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

/* ---- Cancellation Tokens ---- */

#[unsafe(no_mangle)]
pub extern "C" fn forgecue_cancel_token_new() -> *mut ForgeCueCancelToken {
    guard_value(ptr::null_mut(), || {
        Box::into_raw(Box::new(ForgeCueCancelToken::new()))
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn forgecue_cancel_token_cancel(token: *const ForgeCueCancelToken) {
    guard_void(|| {
        if !token.is_null() {
            // SAFETY: Caller guarantees `token` is valid when non-null.
            unsafe { &*token }.token.cancel();
        }
    });
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn forgecue_cancel_token_is_cancelled(
    token: *const ForgeCueCancelToken,
) -> i32 {
    guard_value(0, || {
        if token.is_null() {
            return 0;
        }
        // SAFETY: Caller guarantees `token` is valid when non-null.
        i32::from(unsafe { &*token }.token.is_cancelled())
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn forgecue_cancel_token_free(token: *mut ForgeCueCancelToken) {
    guard_void(|| {
        if !token.is_null() {
            // SAFETY: `token` was allocated via `Box::into_raw` in `forgecue_cancel_token_new`.
            drop(unsafe { Box::from_raw(token) });
        }
    });
}

/* ---- Engine Lifecycle ---- */

#[unsafe(no_mangle)]
pub unsafe extern "C" fn forgecue_engine_new(
    config_json: *const c_char,
    out_error_json: *mut *mut c_char,
) -> *mut ForgeCueEngine {
    guard_value(ptr::null_mut(), || {
        let cfg_res = (|| -> Result<CabiEngineConfig, CabiError> {
            // SAFETY: `config_json` is a valid C string or NULL per header contract.
            let raw = unsafe { read_optional_str(config_json, "config_json") }?;
            match raw.map(str::trim) {
                None | Some("") => Ok(CabiEngineConfig::default()),
                Some(s) => serde_json::from_str(s)
                    .map_err(|e| CabiError::invalid_input(format!("invalid engine config: {e}"))),
            }
        })();

        match cfg_res.and_then(ForgeCueEngine::new) {
            Ok(engine) => Box::into_raw(Box::new(engine)),
            Err(err) => {
                // SAFETY: `out_error_json` is writable when non-null per header contract.
                unsafe { write_out_error(out_error_json, &err) };
                ptr::null_mut()
            }
        }
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn forgecue_engine_free(engine: *mut ForgeCueEngine) {
    guard_void(|| {
        if !engine.is_null() {
            // SAFETY: `engine` was allocated via `Box::into_raw` in `forgecue_engine_new`.
            drop(unsafe { Box::from_raw(engine) });
        }
    });
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn forgecue_engine_is_running(engine: *const ForgeCueEngine) -> i32 {
    guard_value(0, || {
        // SAFETY: Valid engine pointer or NULL.
        match unsafe { engine_ref(engine) } {
            Ok(e) => i32::from(e.inner.engine.is_running()),
            Err(_) => 0,
        }
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn forgecue_engine_start(
    engine: *const ForgeCueEngine,
    cb: ForgeCueAsyncCallback,
    user_data: *mut c_void,
) {
    guard_void(|| {
        // SAFETY: Valid engine pointer or NULL.
        match unsafe { engine_ref(engine) } {
            Ok(e) => e.spawn_json(cb, user_data, |inner| async move {
                inner.engine.start().await.map_err(CabiError::from)
            }),
            Err(err) => deliver_async_result::<()>(cb, user_data as usize, Err(err)),
        }
    });
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn forgecue_engine_shutdown(
    engine: *const ForgeCueEngine,
    cb: ForgeCueAsyncCallback,
    user_data: *mut c_void,
) {
    guard_void(|| {
        // SAFETY: Valid engine pointer or NULL.
        match unsafe { engine_ref(engine) } {
            Ok(e) => e.spawn_json(cb, user_data, |inner| async move { inner.shutdown().await }),
            Err(err) => deliver_async_result::<()>(cb, user_data as usize, Err(err)),
        }
    });
}

/* ---- Subscriptions ---- */

#[unsafe(no_mangle)]
pub unsafe extern "C" fn forgecue_engine_subscribe(
    engine: *const ForgeCueEngine,
    on_event: ForgeCueEventCallback,
    on_progress: ForgeCueProgressCallback,
    on_resync: ForgeCueResyncCallback,
    on_drop: ForgeCueUserDataDrop,
    user_data: *mut c_void,
    out_error_json: *mut *mut c_char,
) -> *mut ForgeCueSubscription {
    guard_value(ptr::null_mut(), || {
        // SAFETY: Valid engine pointer or NULL.
        let res = unsafe { engine_ref(engine) }
            .and_then(|e| e.subscribe(on_event, on_progress, on_resync, on_drop, user_data));
        match res {
            Ok(sub) => Box::into_raw(Box::new(sub)),
            Err(err) => {
                // SAFETY: `out_error_json` is writable when non-null per header contract.
                unsafe { write_out_error(out_error_json, &err) };
                ptr::null_mut()
            }
        }
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn forgecue_subscription_initial_snapshot(
    sub: *const ForgeCueSubscription,
) -> ForgeCueJsonResult {
    guard_json(|| {
        if sub.is_null() {
            return ForgeCueJsonResult::err(&CabiError::invalid_input(
                "subscription must not be null",
            ));
        }
        // SAFETY: Caller guarantees `sub` is valid when non-null.
        let snap = &unsafe { &*sub }.initial_snapshot;
        ForgeCueJsonResult::from_result(Ok(snap))
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn forgecue_subscription_unsubscribe(sub: *const ForgeCueSubscription) {
    guard_void(|| {
        if !sub.is_null() {
            // SAFETY: Caller guarantees `sub` is valid when non-null.
            unsafe { &*sub }.cancel.cancel();
        }
    });
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn forgecue_subscription_free(sub: *mut ForgeCueSubscription) {
    guard_void(|| {
        if !sub.is_null() {
            // SAFETY: `sub` was allocated via `Box::into_raw` in `forgecue_engine_subscribe`.
            drop(unsafe { Box::from_raw(sub) });
        }
    });
}

/* ---- Power & Network Hooks ---- */

#[unsafe(no_mangle)]
pub unsafe extern "C" fn forgecue_engine_notify_system_sleep(engine: *const ForgeCueEngine) {
    guard_void(|| {
        // SAFETY: Valid engine pointer or NULL.
        if let Ok(e) = unsafe { engine_ref(engine) } {
            e.inner.engine.notify_system_sleep();
        }
    });
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn forgecue_engine_notify_system_wake(engine: *const ForgeCueEngine) {
    guard_void(|| {
        // SAFETY: Valid engine pointer or NULL.
        if let Ok(e) = unsafe { engine_ref(engine) } {
            e.inner.engine.notify_system_wake();
        }
    });
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn forgecue_engine_notify_network_change(
    engine: *const ForgeCueEngine,
    online: i32,
) {
    guard_void(|| {
        // SAFETY: Valid engine pointer or NULL.
        if let Ok(e) = unsafe { engine_ref(engine) } {
            e.inner.engine.notify_network_change(online != 0);
        }
    });
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn forgecue_engine_notify_window_focused(
    engine: *const ForgeCueEngine,
    cb: ForgeCueAsyncCallback,
    user_data: *mut c_void,
) {
    guard_void(|| {
        // SAFETY: Valid engine pointer or NULL.
        match unsafe { engine_ref(engine) } {
            Ok(e) => e.spawn_json(cb, user_data, |inner| async move {
                inner
                    .engine
                    .notify_window_focused()
                    .await
                    .map_err(CabiError::from)
            }),
            Err(err) => deliver_async_result::<bool>(cb, user_data as usize, Err(err)),
        }
    });
}

/* ---- Synchronous Reads & Configuration ---- */

#[unsafe(no_mangle)]
pub unsafe extern "C" fn forgecue_engine_snapshot(
    engine: *const ForgeCueEngine,
) -> ForgeCueJsonResult {
    guard_json(|| {
        // SAFETY: Valid engine pointer or NULL.
        let res =
            unsafe { engine_ref(engine) }.map(|e| e.inner.map_snapshot(&e.inner.engine.snapshot()));
        ForgeCueJsonResult::from_result(res)
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn forgecue_engine_list_providers(
    engine: *const ForgeCueEngine,
) -> ForgeCueJsonResult {
    guard_json(|| {
        // SAFETY: Valid engine pointer or NULL.
        let res = unsafe { engine_ref(engine) }.map(|e| e.inner.list_providers());
        ForgeCueJsonResult::from_result(res)
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn forgecue_engine_list_accounts(
    engine: *const ForgeCueEngine,
) -> ForgeCueJsonResult {
    guard_json(|| {
        // SAFETY: Valid engine pointer or NULL.
        let res = unsafe { engine_ref(engine) }.map(|e| e.inner.list_accounts());
        ForgeCueJsonResult::from_result(res)
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn forgecue_engine_account_web_urls(
    engine: *const ForgeCueEngine,
    account_id: *const c_char,
) -> ForgeCueJsonResult {
    guard_json(|| {
        let res = (|| {
            // SAFETY: Valid pointers per header contract.
            let e = unsafe { engine_ref(engine) }?;
            // SAFETY: Valid C string or NULL.
            let id = unsafe { read_required_str(account_id, "account_id") }?;
            e.inner.account_web_urls(id)
        })();
        ForgeCueJsonResult::from_result(res)
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn forgecue_engine_query_notifications(
    engine: *const ForgeCueEngine,
    params_json: *const c_char,
) -> ForgeCueJsonResult {
    guard_json(|| {
        let res = (|| {
            // SAFETY: Valid pointers per header contract.
            let e = unsafe { engine_ref(engine) }?;
            // SAFETY: Valid C string or NULL.
            let raw = unsafe { read_optional_str(params_json, "params_json") }?;
            let params: CabiQueryParams = match raw.map(str::trim) {
                None | Some("") => CabiQueryParams::default(),
                Some(s) => serde_json::from_str(s).map_err(|err| {
                    CabiError::invalid_input(format!("invalid query JSON: {err}"))
                })?,
            };
            e.inner.query_notifications(params)
        })();
        ForgeCueJsonResult::from_result(res)
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn forgecue_engine_query_grouped_notifications(
    engine: *const ForgeCueEngine,
    params_json: *const c_char,
) -> ForgeCueJsonResult {
    guard_json(|| {
        let res = (|| {
            // SAFETY: Valid pointers per header contract.
            let e = unsafe { engine_ref(engine) }?;
            // SAFETY: Valid C string or NULL.
            let raw = unsafe { read_optional_str(params_json, "params_json") }?;
            let params: CabiQueryParams = match raw.map(str::trim) {
                None | Some("") => CabiQueryParams::default(),
                Some(s) => serde_json::from_str(s).map_err(|err| {
                    CabiError::invalid_input(format!("invalid query JSON: {err}"))
                })?,
            };
            e.inner.query_grouped_notifications(params)
        })();
        ForgeCueJsonResult::from_result(res)
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn forgecue_engine_query_groups(
    engine: *const ForgeCueEngine,
    params_json: *const c_char,
) -> ForgeCueJsonResult {
    guard_json(|| {
        let res = (|| {
            // SAFETY: Valid pointers per header contract.
            let e = unsafe { engine_ref(engine) }?;
            // SAFETY: Valid C string or NULL.
            let raw = unsafe { read_optional_str(params_json, "params_json") }?;
            let params: CabiQueryParams = match raw.map(str::trim) {
                None | Some("") => CabiQueryParams::default(),
                Some(s) => serde_json::from_str(s).map_err(|err| {
                    CabiError::invalid_input(format!("invalid query JSON: {err}"))
                })?,
            };
            e.inner.query_groups(params)
        })();
        ForgeCueJsonResult::from_result(res)
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn forgecue_engine_container_summaries(
    engine: *const ForgeCueEngine,
) -> ForgeCueJsonResult {
    guard_json(|| {
        // SAFETY: Valid engine pointer or NULL.
        let res = unsafe { engine_ref(engine) }.map(|e| e.inner.container_summaries());
        ForgeCueJsonResult::from_result(res)
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn forgecue_engine_facet_counts(
    engine: *const ForgeCueEngine,
) -> ForgeCueJsonResult {
    guard_json(|| {
        // SAFETY: Valid engine pointer or NULL.
        let res = unsafe { engine_ref(engine) }.map(|e| e.inner.facet_counts());
        ForgeCueJsonResult::from_result(res)
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn forgecue_engine_get_config(
    engine: *const ForgeCueEngine,
) -> ForgeCueJsonResult {
    guard_json(|| {
        // SAFETY: Valid engine pointer or NULL.
        let res = unsafe { engine_ref(engine) }.map(|e| e.inner.get_config());
        ForgeCueJsonResult::from_result(res)
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn forgecue_engine_update_config(
    engine: *const ForgeCueEngine,
    config_json: *const c_char,
) -> ForgeCueJsonResult {
    guard_json(|| {
        let res = (|| {
            // SAFETY: Valid pointers per header contract.
            let e = unsafe { engine_ref(engine) }?;
            // SAFETY: Valid C string or NULL.
            let raw = unsafe { read_required_str(config_json, "config_json") }?;
            e.inner.update_config(raw)
        })();
        ForgeCueJsonResult::from_result(res)
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn forgecue_engine_reload_config(
    engine: *const ForgeCueEngine,
) -> ForgeCueJsonResult {
    guard_json(|| {
        // SAFETY: Valid engine pointer or NULL.
        let res = unsafe { engine_ref(engine) }.map(|e| e.inner.reload_config());
        ForgeCueJsonResult::from_result(res)
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn forgecue_engine_config_path(
    engine: *const ForgeCueEngine,
) -> ForgeCueJsonResult {
    guard_json(|| {
        // SAFETY: Valid engine pointer or NULL.
        let res = unsafe { engine_ref(engine) }.map(|e| e.inner.config_path());
        ForgeCueJsonResult::from_result(res)
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn forgecue_engine_config_check(
    engine: *const ForgeCueEngine,
) -> ForgeCueJsonResult {
    guard_json(|| {
        // SAFETY: Valid engine pointer or NULL.
        let res = unsafe { engine_ref(engine) }.map(|e| e.inner.engine.config().check_strict());
        ForgeCueJsonResult::from_result(res)
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn forgecue_engine_local_account_filters(
    engine: *const ForgeCueEngine,
) -> ForgeCueJsonResult {
    guard_json(|| {
        // SAFETY: Valid engine pointer or NULL.
        let res = unsafe { engine_ref(engine) }.map(|e| {
            e.inner
                .engine
                .config()
                .local_account_filters()
                .into_iter()
                .map(|id| id.to_string())
                .collect::<Vec<_>>()
        });
        ForgeCueJsonResult::from_result(res)
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn forgecue_engine_validate_search_token(
    engine: *const ForgeCueEngine,
    raw_token: *const c_char,
) -> ForgeCueJsonResult {
    guard_json(|| {
        let res = (|| {
            // SAFETY: Valid pointers per header contract.
            let _ = unsafe { engine_ref(engine) }?;
            // SAFETY: Valid C string or NULL.
            let raw = unsafe { read_required_str(raw_token, "raw_token") }?;
            engine::EngineInner::validate_search_token(raw)
        })();
        ForgeCueJsonResult::from_result(res)
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn forgecue_engine_import_gitify_config(
    engine: *const ForgeCueEngine,
    path: *const c_char,
) -> ForgeCueJsonResult {
    guard_json(|| {
        let res = (|| {
            // SAFETY: Valid pointers per header contract.
            let e = unsafe { engine_ref(engine) }?;
            // SAFETY: Valid C string or NULL.
            let p = unsafe { read_required_str(path, "path") }?;
            e.inner.import_gitify_config(p)
        })();
        ForgeCueJsonResult::from_result(res)
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn forgecue_engine_reset_settings(
    engine: *const ForgeCueEngine,
) -> ForgeCueJsonResult {
    guard_json(|| {
        let res = (|| {
            // SAFETY: Valid engine pointer or NULL.
            let e = unsafe { engine_ref(engine) }?;
            e.inner
                .engine
                .config()
                .reset_settings()
                .map_err(CabiError::from)
        })();
        ForgeCueJsonResult::from_result(res)
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn forgecue_engine_reset_config_file(
    engine: *const ForgeCueEngine,
) -> ForgeCueJsonResult {
    guard_json(|| {
        let res = (|| {
            // SAFETY: Valid engine pointer or NULL.
            let e = unsafe { engine_ref(engine) }?;
            e.inner
                .engine
                .config()
                .reset_file()
                .map_err(CabiError::from)
        })();
        ForgeCueJsonResult::from_result(res)
    })
}

/* ---- Asynchronous Accounts & Authentication ---- */

#[unsafe(no_mangle)]
pub unsafe extern "C" fn forgecue_engine_add_account_pat(
    engine: *const ForgeCueEngine,
    request_json: *const c_char,
    cancel: *const ForgeCueCancelToken,
    cb: ForgeCueAsyncCallback,
    user_data: *mut c_void,
) {
    guard_void(|| {
        let parsed = (|| -> Result<(&ForgeCueEngine, AddAccountPatRequest), CabiError> {
            // SAFETY: Valid pointers per header contract.
            let e = unsafe { engine_ref(engine) }?;
            // SAFETY: Valid C string or NULL.
            let raw = unsafe { read_required_str(request_json, "request_json") }?;
            let req: AddAccountPatRequest = serde_json::from_str(raw)
                .map_err(|err| CabiError::invalid_input(format!("invalid request JSON: {err}")))?;
            Ok((e, req))
        })();
        match parsed {
            Ok((e, req)) => {
                // SAFETY: Valid cancel token or NULL.
                let tok = unsafe { clone_cancel_token(cancel) };
                e.spawn_json(cb, user_data, move |inner| async move {
                    inner.add_account_pat(req, tok.as_ref()).await
                });
            }
            Err(err) => deliver_async_result::<()>(cb, user_data as usize, Err(err)),
        }
    });
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn forgecue_engine_add_account_public(
    engine: *const ForgeCueEngine,
    request_json: *const c_char,
    cancel: *const ForgeCueCancelToken,
    cb: ForgeCueAsyncCallback,
    user_data: *mut c_void,
) {
    guard_void(|| {
        let parsed = (|| -> Result<(&ForgeCueEngine, AddAccountPublicRequest), CabiError> {
            // SAFETY: Valid pointers per header contract.
            let e = unsafe { engine_ref(engine) }?;
            // SAFETY: Valid C string or NULL.
            let raw = unsafe { read_required_str(request_json, "request_json") }?;
            let req: AddAccountPublicRequest = serde_json::from_str(raw)
                .map_err(|err| CabiError::invalid_input(format!("invalid request JSON: {err}")))?;
            Ok((e, req))
        })();
        match parsed {
            Ok((e, req)) => {
                // SAFETY: Valid cancel token or NULL.
                let tok = unsafe { clone_cancel_token(cancel) };
                e.spawn_json(cb, user_data, move |inner| async move {
                    inner.add_account_public(req, tok.as_ref()).await
                });
            }
            Err(err) => deliver_async_result::<()>(cb, user_data as usize, Err(err)),
        }
    });
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn forgecue_engine_start_github_device_flow(
    engine: *const ForgeCueEngine,
    request_json: *const c_char,
    cancel: *const ForgeCueCancelToken,
    cb: ForgeCueDeviceFlowStartCallback,
    user_data: *mut c_void,
) {
    guard_void(|| {
        let parsed = (|| -> Result<(&ForgeCueEngine, StartDeviceFlowRequest), CabiError> {
            // SAFETY: Valid pointers per header contract.
            let e = unsafe { engine_ref(engine) }?;
            // SAFETY: Valid C string or NULL.
            let raw = unsafe { read_required_str(request_json, "request_json") }?;
            let req: StartDeviceFlowRequest = serde_json::from_str(raw)
                .map_err(|err| CabiError::invalid_input(format!("invalid request JSON: {err}")))?;
            Ok((e, req))
        })();
        match parsed {
            Ok((e, req)) => {
                // SAFETY: Valid cancel token or NULL.
                let tok = unsafe { clone_cancel_token(cancel) };
                e.spawn_device_flow_start(req, tok, cb, user_data);
            }
            Err(err) => {
                if let Some(cb) = cb {
                    let cstr = error::to_c_string(err.to_json());
                    // SAFETY: Borrowed error JSON stays valid until callback returns.
                    unsafe { cb(user_data, 0, ptr::null_mut(), ptr::null(), cstr.as_ptr()) };
                }
            }
        }
    });
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn forgecue_device_flow_session_info(
    session: *const ForgeCueDeviceFlowSession,
) -> ForgeCueJsonResult {
    guard_json(|| {
        if session.is_null() {
            return ForgeCueJsonResult::err(&CabiError::invalid_input("session must not be null"));
        }
        // SAFETY: Caller guarantees `session` is valid when non-null.
        let info = unsafe { &*session }.info();
        ForgeCueJsonResult::from_result(Ok(info))
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn forgecue_device_flow_session_free(
    session: *mut ForgeCueDeviceFlowSession,
) {
    guard_void(|| {
        if !session.is_null() {
            // SAFETY: `session` was allocated via `Box::into_raw` in device flow start.
            drop(unsafe { Box::from_raw(session) });
        }
    });
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn forgecue_engine_poll_github_device_flow(
    engine: *const ForgeCueEngine,
    session: *const ForgeCueDeviceFlowSession,
    is_custom_app: i32,
    cancel: *const ForgeCueCancelToken,
    cb: ForgeCueAsyncCallback,
    user_data: *mut c_void,
) {
    guard_void(|| {
        if session.is_null() {
            deliver_async_result::<()>(
                cb,
                user_data as usize,
                Err(CabiError::invalid_input("session must not be null")),
            );
            return;
        }
        // SAFETY: Valid engine pointer or NULL.
        let Ok(e) = (unsafe { engine_ref(engine) }) else {
            deliver_async_result::<()>(
                cb,
                user_data as usize,
                Err(CabiError::invalid_input("engine must not be null")),
            );
            return;
        };
        // SAFETY: Valid cancel token or NULL.
        let tok = unsafe { clone_cancel_token(cancel) };
        let session_addr = session as usize;
        let custom = is_custom_app != 0;
        e.spawn_json(cb, user_data, move |inner| async move {
            // SAFETY: Caller contract keeps `session` alive until poll callback completes.
            let sess = unsafe { &*(session_addr as *const ForgeCueDeviceFlowSession) };
            inner
                .poll_github_device_flow(sess, custom, tok.as_ref())
                .await
        });
    });
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn forgecue_engine_discover_github_cli_accounts(
    engine: *const ForgeCueEngine,
    hostname: *const c_char,
    cancel: *const ForgeCueCancelToken,
    cb: ForgeCueAsyncCallback,
    user_data: *mut c_void,
) {
    guard_void(|| {
        let parsed = (|| -> Result<(&ForgeCueEngine, String), CabiError> {
            // SAFETY: Valid pointers per header contract.
            let e = unsafe { engine_ref(engine) }?;
            // SAFETY: Valid C string or NULL.
            let host = unsafe { read_required_str(hostname, "hostname") }?.to_string();
            Ok((e, host))
        })();
        match parsed {
            Ok((e, host)) => {
                // SAFETY: Valid cancel token or NULL.
                let tok = unsafe { clone_cancel_token(cancel) };
                e.spawn_json(cb, user_data, move |inner| async move {
                    inner
                        .discover_github_cli_accounts(&host, tok.as_ref())
                        .await
                });
            }
            Err(err) => deliver_async_result::<()>(cb, user_data as usize, Err(err)),
        }
    });
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn forgecue_engine_add_account_github_cli(
    engine: *const ForgeCueEngine,
    request_json: *const c_char,
    cancel: *const ForgeCueCancelToken,
    cb: ForgeCueAsyncCallback,
    user_data: *mut c_void,
) {
    guard_void(|| {
        let parsed = (|| -> Result<(&ForgeCueEngine, AddAccountGhCliRequest), CabiError> {
            // SAFETY: Valid pointers per header contract.
            let e = unsafe { engine_ref(engine) }?;
            // SAFETY: Valid C string or NULL.
            let raw = unsafe { read_required_str(request_json, "request_json") }?;
            let req: AddAccountGhCliRequest = serde_json::from_str(raw)
                .map_err(|err| CabiError::invalid_input(format!("invalid request JSON: {err}")))?;
            Ok((e, req))
        })();
        match parsed {
            Ok((e, req)) => {
                // SAFETY: Valid cancel token or NULL.
                let tok = unsafe { clone_cancel_token(cancel) };
                e.spawn_json(cb, user_data, move |inner| async move {
                    inner.add_account_github_cli(req, tok.as_ref()).await
                });
            }
            Err(err) => deliver_async_result::<()>(cb, user_data as usize, Err(err)),
        }
    });
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn forgecue_engine_remove_account(
    engine: *const ForgeCueEngine,
    account_id: *const c_char,
    cb: ForgeCueAsyncCallback,
    user_data: *mut c_void,
) {
    guard_void(|| {
        let parsed = (|| -> Result<(&ForgeCueEngine, String), CabiError> {
            // SAFETY: Valid pointers per header contract.
            let e = unsafe { engine_ref(engine) }?;
            // SAFETY: Valid C string or NULL.
            let id = unsafe { read_required_str(account_id, "account_id") }?.to_string();
            Ok((e, id))
        })();
        match parsed {
            Ok((e, id)) => e.spawn_json(cb, user_data, move |inner| async move {
                inner
                    .engine
                    .accounts()
                    .remove(&AccountId::from_raw(id))
                    .await
                    .map_err(CabiError::from)
            }),
            Err(err) => deliver_async_result::<bool>(cb, user_data as usize, Err(err)),
        }
    });
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn forgecue_engine_set_primary_account(
    engine: *const ForgeCueEngine,
    account_id: *const c_char,
    cb: ForgeCueAsyncCallback,
    user_data: *mut c_void,
) {
    guard_void(|| {
        let parsed = (|| -> Result<(&ForgeCueEngine, String), CabiError> {
            // SAFETY: Valid pointers per header contract.
            let e = unsafe { engine_ref(engine) }?;
            // SAFETY: Valid C string or NULL.
            let id = unsafe { read_required_str(account_id, "account_id") }?.to_string();
            Ok((e, id))
        })();
        match parsed {
            Ok((e, id)) => e.spawn_json(cb, user_data, move |inner| async move {
                inner
                    .engine
                    .accounts()
                    .set_primary(&AccountId::from_raw(id))
                    .await
                    .map_err(CabiError::from)
            }),
            Err(err) => deliver_async_result::<()>(cb, user_data as usize, Err(err)),
        }
    });
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn forgecue_engine_set_account_delivery_policy(
    engine: *const ForgeCueEngine,
    request_json: *const c_char,
    cb: ForgeCueAsyncCallback,
    user_data: *mut c_void,
) {
    guard_void(|| {
        let parsed = (|| -> Result<(&ForgeCueEngine, SetDeliveryPolicyRequest), CabiError> {
            // SAFETY: Valid pointers per header contract.
            let e = unsafe { engine_ref(engine) }?;
            // SAFETY: Valid C string or NULL.
            let raw = unsafe { read_required_str(request_json, "request_json") }?;
            let req: SetDeliveryPolicyRequest = serde_json::from_str(raw)
                .map_err(|err| CabiError::invalid_input(format!("invalid request JSON: {err}")))?;
            Ok((e, req))
        })();
        match parsed {
            Ok((e, req)) => e.spawn_json(cb, user_data, move |inner| async move {
                inner.set_account_delivery_policy(req).await
            }),
            Err(err) => deliver_async_result::<()>(cb, user_data as usize, Err(err)),
        }
    });
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn forgecue_engine_reset_account_delivery_policy(
    engine: *const ForgeCueEngine,
    account_id: *const c_char,
    cb: ForgeCueAsyncCallback,
    user_data: *mut c_void,
) {
    guard_void(|| {
        let parsed = (|| -> Result<(&ForgeCueEngine, String), CabiError> {
            // SAFETY: Valid pointers per header contract.
            let e = unsafe { engine_ref(engine) }?;
            // SAFETY: Valid C string or NULL.
            let id = unsafe { read_required_str(account_id, "account_id") }?.to_string();
            Ok((e, id))
        })();
        match parsed {
            Ok((e, id)) => e.spawn_json(cb, user_data, move |inner| async move {
                let acct = inner
                    .engine
                    .accounts()
                    .set_delivery_policy(&AccountId::from_raw(id), None)
                    .await?;
                Ok(inner.map_account(&acct))
            }),
            Err(err) => deliver_async_result::<()>(cb, user_data as usize, Err(err)),
        }
    });
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn forgecue_engine_refresh_account_metadata(
    engine: *const ForgeCueEngine,
    account_id: *const c_char,
    cancel: *const ForgeCueCancelToken,
    cb: ForgeCueAsyncCallback,
    user_data: *mut c_void,
) {
    guard_void(|| {
        let parsed = (|| -> Result<(&ForgeCueEngine, String), CabiError> {
            // SAFETY: Valid pointers per header contract.
            let e = unsafe { engine_ref(engine) }?;
            // SAFETY: Valid C string or NULL.
            let id = unsafe { read_required_str(account_id, "account_id") }?.to_string();
            Ok((e, id))
        })();
        match parsed {
            Ok((e, id)) => {
                // SAFETY: Valid cancel token or NULL.
                let tok = unsafe { clone_cancel_token(cancel) };
                e.spawn_json(cb, user_data, move |inner| async move {
                    let acct = inner
                        .engine
                        .accounts()
                        .refresh_metadata(&AccountId::from_raw(id), tok.as_ref())
                        .await?;
                    Ok(inner.map_account(&acct))
                });
            }
            Err(err) => deliver_async_result::<()>(cb, user_data as usize, Err(err)),
        }
    });
}

/* ---- Asynchronous Notifications & Configuration ---- */

#[unsafe(no_mangle)]
pub unsafe extern "C" fn forgecue_engine_refresh(
    engine: *const ForgeCueEngine,
    force: i32,
    cancel: *const ForgeCueCancelToken,
    cb: ForgeCueAsyncCallback,
    user_data: *mut c_void,
) {
    guard_void(|| {
        // SAFETY: Valid engine pointer or NULL.
        match unsafe { engine_ref(engine) } {
            Ok(e) => {
                // SAFETY: Valid cancel token or NULL.
                let tok = unsafe { clone_cancel_token(cancel) };
                let force_flag = force != 0;
                e.spawn_json(cb, user_data, move |inner| async move {
                    let snap = inner
                        .engine
                        .notifications()
                        .refresh(force_flag, tok.as_ref())
                        .await?;
                    Ok(inner.map_snapshot(&snap))
                });
            }
            Err(err) => deliver_async_result::<()>(cb, user_data as usize, Err(err)),
        }
    });
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn forgecue_engine_mark_as_read(
    engine: *const ForgeCueEngine,
    request_json: *const c_char,
    cancel: *const ForgeCueCancelToken,
    cb: ForgeCueAsyncCallback,
    user_data: *mut c_void,
) {
    guard_void(|| {
        let parsed = (|| -> Result<(&ForgeCueEngine, NotificationIdsRequest), CabiError> {
            // SAFETY: Valid pointers per header contract.
            let e = unsafe { engine_ref(engine) }?;
            // SAFETY: Valid C string or NULL.
            let raw = unsafe { read_required_str(request_json, "request_json") }?;
            let req: NotificationIdsRequest = serde_json::from_str(raw)
                .map_err(|err| CabiError::invalid_input(format!("invalid request JSON: {err}")))?;
            Ok((e, req))
        })();
        match parsed {
            Ok((e, req)) => {
                // SAFETY: Valid cancel token or NULL.
                let tok = unsafe { clone_cancel_token(cancel) };
                e.spawn_json(cb, user_data, move |inner| async move {
                    inner.mark_as_read(req, tok.as_ref()).await
                });
            }
            Err(err) => deliver_async_result::<()>(cb, user_data as usize, Err(err)),
        }
    });
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn forgecue_engine_mark_as_done(
    engine: *const ForgeCueEngine,
    request_json: *const c_char,
    cancel: *const ForgeCueCancelToken,
    cb: ForgeCueAsyncCallback,
    user_data: *mut c_void,
) {
    guard_void(|| {
        let parsed = (|| -> Result<(&ForgeCueEngine, NotificationIdsRequest), CabiError> {
            // SAFETY: Valid pointers per header contract.
            let e = unsafe { engine_ref(engine) }?;
            // SAFETY: Valid C string or NULL.
            let raw = unsafe { read_required_str(request_json, "request_json") }?;
            let req: NotificationIdsRequest = serde_json::from_str(raw)
                .map_err(|err| CabiError::invalid_input(format!("invalid request JSON: {err}")))?;
            Ok((e, req))
        })();
        match parsed {
            Ok((e, req)) => {
                // SAFETY: Valid cancel token or NULL.
                let tok = unsafe { clone_cancel_token(cancel) };
                e.spawn_json(cb, user_data, move |inner| async move {
                    inner.mark_as_done(req, tok.as_ref()).await
                });
            }
            Err(err) => deliver_async_result::<()>(cb, user_data as usize, Err(err)),
        }
    });
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn forgecue_engine_resolve_notifications(
    engine: *const ForgeCueEngine,
    request_json: *const c_char,
    cancel: *const ForgeCueCancelToken,
    cb: ForgeCueAsyncCallback,
    user_data: *mut c_void,
) {
    guard_void(|| {
        let parsed = (|| -> Result<(&ForgeCueEngine, NotificationIdsRequest), CabiError> {
            // SAFETY: Valid pointers per header contract.
            let e = unsafe { engine_ref(engine) }?;
            // SAFETY: Valid C string or NULL.
            let raw = unsafe { read_required_str(request_json, "request_json") }?;
            let req: NotificationIdsRequest = serde_json::from_str(raw)
                .map_err(|err| CabiError::invalid_input(format!("invalid request JSON: {err}")))?;
            Ok((e, req))
        })();
        match parsed {
            Ok((e, req)) => {
                // SAFETY: Valid cancel token or NULL.
                let tok = unsafe { clone_cancel_token(cancel) };
                e.spawn_json(cb, user_data, move |inner| async move {
                    inner.resolve_notifications(req, tok.as_ref()).await
                });
            }
            Err(err) => deliver_async_result::<()>(cb, user_data as usize, Err(err)),
        }
    });
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn forgecue_engine_mark_repository(
    engine: *const ForgeCueEngine,
    request_json: *const c_char,
    cancel: *const ForgeCueCancelToken,
    cb: ForgeCueAsyncCallback,
    user_data: *mut c_void,
) {
    guard_void(|| {
        let parsed = (|| -> Result<(&ForgeCueEngine, MarkRepositoryRequest), CabiError> {
            // SAFETY: Valid pointers per header contract.
            let e = unsafe { engine_ref(engine) }?;
            // SAFETY: Valid C string or NULL.
            let raw = unsafe { read_required_str(request_json, "request_json") }?;
            let req: MarkRepositoryRequest = serde_json::from_str(raw)
                .map_err(|err| CabiError::invalid_input(format!("invalid request JSON: {err}")))?;
            Ok((e, req))
        })();
        match parsed {
            Ok((e, req)) => {
                // SAFETY: Valid cancel token or NULL.
                let tok = unsafe { clone_cancel_token(cancel) };
                e.spawn_json(cb, user_data, move |inner| async move {
                    inner.mark_repository(req, tok.as_ref()).await
                });
            }
            Err(err) => deliver_async_result::<()>(cb, user_data as usize, Err(err)),
        }
    });
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn forgecue_engine_mark_all(
    engine: *const ForgeCueEngine,
    as_done: i32,
    cancel: *const ForgeCueCancelToken,
    cb: ForgeCueAsyncCallback,
    user_data: *mut c_void,
) {
    guard_void(|| {
        // SAFETY: Valid engine pointer or NULL.
        match unsafe { engine_ref(engine) } {
            Ok(e) => {
                // SAFETY: Valid cancel token or NULL.
                let tok = unsafe { clone_cancel_token(cancel) };
                let done_flag = as_done != 0;
                e.spawn_json(cb, user_data, move |inner| async move {
                    let report = inner
                        .engine
                        .notifications()
                        .mark_all(done_flag, tok.as_ref())
                        .await?;
                    Ok(types::CabiBulkActionReport::from(report))
                });
            }
            Err(err) => deliver_async_result::<()>(cb, user_data as usize, Err(err)),
        }
    });
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn forgecue_engine_unsubscribe(
    engine: *const ForgeCueEngine,
    account_id: *const c_char,
    notification_id: *const c_char,
    cancel: *const ForgeCueCancelToken,
    cb: ForgeCueAsyncCallback,
    user_data: *mut c_void,
) {
    guard_void(|| {
        let parsed = (|| -> Result<(&ForgeCueEngine, String, String), CabiError> {
            // SAFETY: Valid pointers per header contract.
            let e = unsafe { engine_ref(engine) }?;
            // SAFETY: Valid C strings or NULL.
            let aid = unsafe { read_required_str(account_id, "account_id") }?.to_string();
            // SAFETY: Valid C strings or NULL.
            let nid = unsafe { read_required_str(notification_id, "notification_id") }?.to_string();
            Ok((e, aid, nid))
        })();
        match parsed {
            Ok((e, aid, nid)) => {
                // SAFETY: Valid cancel token or NULL.
                let tok = unsafe { clone_cancel_token(cancel) };
                e.spawn_json(cb, user_data, move |inner| async move {
                    inner
                        .engine
                        .notifications()
                        .unsubscribe(&AccountId::from_raw(aid), &nid, tok.as_ref())
                        .await
                        .map_err(CabiError::from)
                });
            }
            Err(err) => deliver_async_result::<()>(cb, user_data as usize, Err(err)),
        }
    });
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn forgecue_engine_resolve_notification_url(
    engine: *const ForgeCueEngine,
    account_id: *const c_char,
    notification_id: *const c_char,
    shareable: i32,
    cancel: *const ForgeCueCancelToken,
    cb: ForgeCueAsyncCallback,
    user_data: *mut c_void,
) {
    guard_void(|| {
        let parsed = (|| -> Result<(&ForgeCueEngine, String, String), CabiError> {
            // SAFETY: Valid pointers per header contract.
            let e = unsafe { engine_ref(engine) }?;
            // SAFETY: Valid C string or NULL.
            let aid = unsafe { read_required_str(account_id, "account_id") }?.to_string();
            // SAFETY: Valid C string or NULL.
            let nid = unsafe { read_required_str(notification_id, "notification_id") }?.to_string();
            Ok((e, aid, nid))
        })();
        match parsed {
            Ok((e, aid, nid)) => {
                // SAFETY: Valid cancel token or NULL.
                let tok = unsafe { clone_cancel_token(cancel) };
                let share = shareable != 0;
                e.spawn_json(cb, user_data, move |inner| async move {
                    inner
                        .resolve_notification_url(&aid, &nid, share, tok.as_ref())
                        .await
                });
            }
            Err(err) => deliver_async_result::<()>(cb, user_data as usize, Err(err)),
        }
    });
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn forgecue_engine_open_notification(
    engine: *const ForgeCueEngine,
    account_id: *const c_char,
    notification_id: *const c_char,
    cancel: *const ForgeCueCancelToken,
    cb: ForgeCueAsyncCallback,
    user_data: *mut c_void,
) {
    guard_void(|| {
        let parsed = (|| -> Result<(&ForgeCueEngine, String, String), CabiError> {
            // SAFETY: Valid pointers per header contract.
            let e = unsafe { engine_ref(engine) }?;
            // SAFETY: Valid C string or NULL.
            let aid = unsafe { read_required_str(account_id, "account_id") }?.to_string();
            // SAFETY: Valid C string or NULL.
            let nid = unsafe { read_required_str(notification_id, "notification_id") }?.to_string();
            Ok((e, aid, nid))
        })();
        match parsed {
            Ok((e, aid, nid)) => {
                // SAFETY: Valid cancel token or NULL.
                let tok = unsafe { clone_cancel_token(cancel) };
                e.spawn_json(cb, user_data, move |inner| async move {
                    let url = inner
                        .engine
                        .notifications()
                        .open(&AccountId::from_raw(aid), &nid, tok.as_ref())
                        .await?;
                    Ok(url.to_string())
                });
            }
            Err(err) => deliver_async_result::<()>(cb, user_data as usize, Err(err)),
        }
    });
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn forgecue_engine_set_local_account_filters(
    engine: *const ForgeCueEngine,
    account_ids_json: *const c_char,
    cb: ForgeCueAsyncCallback,
    user_data: *mut c_void,
) {
    guard_void(|| {
        let parsed = (|| -> Result<(&ForgeCueEngine, Vec<String>), CabiError> {
            // SAFETY: Valid pointers per header contract.
            let e = unsafe { engine_ref(engine) }?;
            // SAFETY: Valid C string or NULL.
            let raw = unsafe { read_required_str(account_ids_json, "account_ids_json") }?;
            let ids: Vec<String> = serde_json::from_str(raw).map_err(|err| {
                CabiError::invalid_input(format!("invalid account IDs JSON: {err}"))
            })?;
            Ok((e, ids))
        })();
        match parsed {
            Ok((e, ids)) => e.spawn_json(cb, user_data, move |inner| async move {
                let mapped = ids.into_iter().map(AccountId::from_raw).collect();
                inner
                    .engine
                    .config()
                    .set_local_account_filters(mapped)
                    .await
                    .map_err(CabiError::from)
            }),
            Err(err) => deliver_async_result::<()>(cb, user_data as usize, Err(err)),
        }
    });
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn forgecue_engine_full_reset(
    engine: *const ForgeCueEngine,
    cb: ForgeCueAsyncCallback,
    user_data: *mut c_void,
) {
    guard_void(|| {
        // SAFETY: Valid engine pointer or NULL.
        match unsafe { engine_ref(engine) } {
            Ok(e) => e.spawn_json(cb, user_data, |inner| async move {
                inner
                    .engine
                    .config()
                    .full_reset()
                    .await
                    .map_err(CabiError::from)
            }),
            Err(err) => deliver_async_result::<()>(cb, user_data as usize, Err(err)),
        }
    });
}

// Keep `Arc` imported even if future refactors drop direct use at root.
#[allow(dead_code)]
fn _assert_send_sync() {
    fn assert_send<T: Send>() {}
    assert_send::<Arc<engine::EngineInner>>();
}

#[cfg(test)]
mod tests {
    use std::ffi::{CStr, CString, c_char, c_void};
    use std::ptr;
    use std::sync::{Arc, Condvar, Mutex};
    use std::time::Duration;

    use super::*;

    type CallbackOutcome = (bool, Option<String>, Option<String>);

    struct CallbackLatch {
        done: Mutex<Option<CallbackOutcome>>,
        cv: Condvar,
    }

    struct SubState {
        saw_stopped: std::sync::atomic::AtomicBool,
        dropped: std::sync::atomic::AtomicUsize,
    }

    unsafe extern "C" fn on_ev(ud: *mut c_void, ev_json: *const c_char) {
        // SAFETY: Valid Arc pointer kept alive until `on_drop`.
        let st = unsafe { &*ud.cast::<SubState>() };
        // SAFETY: Borrowed C string.
        let txt = unsafe { CStr::from_ptr(ev_json) }.to_string_lossy();
        if txt.contains(r#""type":"engineStopped""#) {
            st.saw_stopped.store(true, Ordering::SeqCst);
        }
    }

    unsafe extern "C" fn on_drop_fn(ud: *mut c_void) {
        // SAFETY: Reclaims raw Arc exactly once.
        let st = unsafe { Arc::from_raw(ud.cast::<SubState>()) };
        st.dropped.fetch_add(1, Ordering::SeqCst);
    }

    impl CallbackLatch {
        fn new() -> Arc<Self> {
            Arc::new(Self {
                done: Mutex::new(None),
                cv: Condvar::new(),
            })
        }

        fn wait(&self) -> (bool, Option<String>, Option<String>) {
            let mut guard = self.done.lock().expect("lock");
            let timeout = Duration::from_secs(5);
            while guard.is_none() {
                let (g, res) = self.cv.wait_timeout(guard, timeout).expect("wait");
                guard = g;
                assert!(!res.timed_out(), "C ABI callback timed out");
            }
            guard.take().expect("result")
        }
    }

    unsafe extern "C" fn latch_cb(
        user_data: *mut c_void,
        ok: i32,
        data_json: *const c_char,
        error_json: *const c_char,
    ) {
        // SAFETY: `user_data` is a raw `Arc<CallbackLatch>` pointer passed by the test.
        let latch = unsafe { Arc::from_raw(user_data.cast::<CallbackLatch>()) };
        let data = if data_json.is_null() {
            None
        } else {
            // SAFETY: Borrowed C string valid for callback duration.
            Some(
                unsafe { CStr::from_ptr(data_json) }
                    .to_string_lossy()
                    .into_owned(),
            )
        };
        let error = if error_json.is_null() {
            None
        } else {
            // SAFETY: Borrowed C string valid for callback duration.
            Some(
                unsafe { CStr::from_ptr(error_json) }
                    .to_string_lossy()
                    .into_owned(),
            )
        };
        *latch.done.lock().expect("lock") = Some((ok == 1, data, error));
        latch.cv.notify_all();
    }

    fn take_json_result(res: ForgeCueJsonResult) -> (bool, Option<String>, Option<String>) {
        let ok = res.ok == 1;
        let data = if res.data.is_null() {
            None
        } else {
            // SAFETY: Valid C string allocated by Rust.
            Some(
                unsafe { CStr::from_ptr(res.data) }
                    .to_string_lossy()
                    .into_owned(),
            )
        };
        let err = if res.error.is_null() {
            None
        } else {
            // SAFETY: Valid C string allocated by Rust.
            Some(
                unsafe { CStr::from_ptr(res.error) }
                    .to_string_lossy()
                    .into_owned(),
            )
        };
        // SAFETY: Releases both strings allocated by Rust.
        unsafe { forgecue_json_result_free(res) };
        (ok, data, err)
    }

    #[test]
    fn cabi_lifecycle_providers_queries_and_strict_errors() {
        // SAFETY: Static contract version string.
        let ver = unsafe { CStr::from_ptr(forgecue_cabi_contract_version()) }
            .to_str()
            .expect("utf8");
        assert_eq!(ver, "0.6.0");

        let cfg = CString::new(
            r#"{"inMemoryStorage":true,"inMemoryCredentials":true,"enableBackgroundScheduler":false}"#,
        )
        .expect("cstr");
        let mut err_ptr: *mut c_char = ptr::null_mut();
        // SAFETY: Valid C string and writable out pointer.
        let engine = unsafe { forgecue_engine_new(cfg.as_ptr(), &raw mut err_ptr) };
        assert!(!engine.is_null());
        assert!(err_ptr.is_null());
        assert!(forgecue_cabi_active_engine_count() >= 1);

        // Start
        let start_latch = CallbackLatch::new();
        // SAFETY: Valid engine and latch context.
        unsafe {
            forgecue_engine_start(
                engine,
                Some(latch_cb),
                Arc::into_raw(Arc::clone(&start_latch)).cast_mut().cast(),
            );
        }
        let (ok, _, err) = start_latch.wait();
        assert!(ok, "start failed: {err:?}");
        // SAFETY: Valid engine pointer.
        assert_eq!(unsafe { forgecue_engine_is_running(engine) }, 1);

        // Providers (all 15 built-in)
        // SAFETY: Valid engine pointer.
        let (ok, data, _) = take_json_result(unsafe { forgecue_engine_list_providers(engine) });
        assert!(ok);
        let providers: Vec<serde_json::Value> =
            serde_json::from_str(&data.expect("providers")).expect("json");
        assert_eq!(providers.len(), 15);
        assert!(providers.iter().any(|p| p["id"] == "github"));
        assert!(
            providers
                .iter()
                .any(|p| p["id"] == "sentry" && p["supportsRemoteResolve"] == true)
        );
        assert!(
            providers
                .iter()
                .any(|p| p["id"] == "gotify" && p["doneSemantics"] == "delete_remote")
        );

        // Strict query validation
        let bad_q = CString::new(r#"{"forges":["nonexistent_forge"]}"#).expect("cstr");
        // SAFETY: Valid engine and C string.
        let (ok, _, err) = take_json_result(unsafe {
            forgecue_engine_query_notifications(engine, bad_q.as_ptr())
        });
        assert!(!ok);
        let err_val: serde_json::Value = serde_json::from_str(&err.expect("err")).expect("json");
        assert_eq!(err_val["code"], "invalid_input");

        // Search token validation
        let raw_tok = CString::new("ORG:ForgeCue").expect("cstr");
        // SAFETY: Valid engine and C string.
        let (ok, data, _) = take_json_result(unsafe {
            forgecue_engine_validate_search_token(engine, raw_tok.as_ptr())
        });
        assert!(ok);
        assert_eq!(data.expect("token"), r#""org:ForgeCue""#);

        // Config roundtrip
        // SAFETY: Valid engine pointer.
        let (ok, cfg_data, _) = take_json_result(unsafe { forgecue_engine_get_config(engine) });
        assert!(ok);
        assert!(cfg_data.expect("cfg").contains("schemaVersion"));

        // Event subscription + EngineStopped delivery + on_drop exactly once
        let sub_state = Arc::new(SubState {
            saw_stopped: std::sync::atomic::AtomicBool::new(false),
            dropped: std::sync::atomic::AtomicUsize::new(0),
        });
        let mut sub_err: *mut c_char = ptr::null_mut();
        // SAFETY: Valid engine, callbacks, and owned Arc passed to `on_drop_fn`.
        let sub = unsafe {
            forgecue_engine_subscribe(
                engine,
                Some(on_ev),
                None,
                None,
                Some(on_drop_fn),
                Arc::into_raw(Arc::clone(&sub_state)).cast_mut().cast(),
                &raw mut sub_err,
            )
        };
        assert!(!sub.is_null());
        assert!(sub_err.is_null());

        // Initial snapshot
        // SAFETY: Valid subscription pointer.
        let (ok, snap_data, _) =
            take_json_result(unsafe { forgecue_subscription_initial_snapshot(sub) });
        assert!(ok);
        assert!(snap_data.expect("snap").contains(r#""revision""#));

        // Shutdown
        let stop_latch = CallbackLatch::new();
        // SAFETY: Valid engine and latch.
        unsafe {
            forgecue_engine_shutdown(
                engine,
                Some(latch_cb),
                Arc::into_raw(Arc::clone(&stop_latch)).cast_mut().cast(),
            );
        }
        let (ok, _, err) = stop_latch.wait();
        assert!(ok, "shutdown failed: {err:?}");
        // SAFETY: Valid pointers allocated by this library.
        unsafe {
            forgecue_subscription_free(sub);
            forgecue_engine_free(engine);
        }

        assert!(
            sub_state.saw_stopped.load(Ordering::SeqCst),
            "C ABI observer must receive engineStopped during graceful shutdown"
        );
        assert_eq!(
            sub_state.dropped.load(Ordering::SeqCst),
            1,
            "on_drop must run exactly once"
        );
    }

    #[test]
    fn cabi_null_safety_never_panics() {
        // SAFETY: Passing NULL pointers is explicitly handled safely by every entrypoint.
        unsafe {
            let (ok, _, err) = take_json_result(forgecue_engine_snapshot(ptr::null()));
            assert!(!ok);
            assert!(err.expect("err").contains("invalid_input"));
            assert_eq!(forgecue_engine_is_running(ptr::null()), 0);
            forgecue_engine_free(ptr::null_mut());
            forgecue_string_free(ptr::null_mut());
            forgecue_cancel_token_free(ptr::null_mut());
            forgecue_subscription_free(ptr::null_mut());
            forgecue_device_flow_session_free(ptr::null_mut());
        }
    }

    #[test]
    fn cabi_github_api_base_override_is_strictly_ephemeral_loopback_only() {
        let rejected_cases = [
            // Non-ephemeral storage must fail closed.
            r#"{"inMemoryStorage":false,"inMemoryCredentials":true,"githubApiBaseOverride":"http://127.0.0.1:18080/"}"#,
            // Non-ephemeral credentials must fail closed.
            r#"{"inMemoryStorage":true,"inMemoryCredentials":false,"githubApiBaseOverride":"http://127.0.0.1:18080/"}"#,
            // Remote host must fail closed.
            r#"{"inMemoryStorage":true,"inMemoryCredentials":true,"githubApiBaseOverride":"https://api.example.com/"}"#,
            // Private LAN IP must fail closed.
            r#"{"inMemoryStorage":true,"inMemoryCredentials":true,"githubApiBaseOverride":"http://192.168.1.5:8080/"}"#,
            // DNS hostname must fail closed (strict numeric loopback only).
            r#"{"inMemoryStorage":true,"inMemoryCredentials":true,"githubApiBaseOverride":"http://localhost:18080/"}"#,
            // Credentials embedded in URL must fail closed.
            r#"{"inMemoryStorage":true,"inMemoryCredentials":true,"githubApiBaseOverride":"http://user:pass@127.0.0.1:18080/"}"#,
        ];

        for raw in rejected_cases {
            let cfg = CString::new(raw).expect("cstr");
            let mut err_ptr: *mut c_char = ptr::null_mut();
            // SAFETY: Valid C string and writable out pointer.
            let engine = unsafe { forgecue_engine_new(cfg.as_ptr(), &raw mut err_ptr) };
            assert!(engine.is_null(), "expected rejection for {raw}");
            assert!(!err_ptr.is_null(), "expected error JSON for {raw}");
            // SAFETY: Rust-owned C string.
            let error_json = unsafe { CStr::from_ptr(err_ptr) }
                .to_string_lossy()
                .into_owned();
            // SAFETY: Releases Rust-owned error string.
            unsafe { forgecue_string_free(err_ptr) };
            assert!(
                error_json.contains("invalid_input"),
                "expected invalid_input for {raw}, got {error_json}"
            );
        }

        // Valid ephemeral IPv4 loopback succeeds.
        let valid = CString::new(
            r#"{"inMemoryStorage":true,"inMemoryCredentials":true,"enableBackgroundScheduler":false,"githubApiBaseOverride":"http://127.0.0.1:18080/"}"#,
        )
        .expect("cstr");
        let mut err_ptr: *mut c_char = ptr::null_mut();
        // SAFETY: Valid C string and writable out pointer.
        let engine = unsafe { forgecue_engine_new(valid.as_ptr(), &raw mut err_ptr) };
        assert!(!engine.is_null(), "valid loopback override should succeed");
        assert!(err_ptr.is_null());
        // SAFETY: Releases Rust-owned engine handle.
        unsafe { forgecue_engine_free(engine) };
    }
}
