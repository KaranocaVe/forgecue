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
    CabiError, guard_json, guard_out_error_ptr, guard_value, guard_void, read_optional_str,
    read_required_str,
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

/* ---- Localization Metadata & Locale Resolution ---- */

#[unsafe(no_mangle)]
pub extern "C" fn forgecue_supported_languages() -> ForgeCueJsonResult {
    guard_json(|| {
        let langs = forgecue::Language::descriptors();
        ForgeCueJsonResult::from_result(Ok(langs))
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn forgecue_resolve_language(
    preference: *const c_char,
    system_locales_json: *const c_char,
) -> ForgeCueJsonResult {
    guard_json(|| {
        let res = (|| -> Result<String, CabiError> {
            // SAFETY: Valid C string or NULL per header contract.
            let pref = unsafe { read_optional_str(preference, "preference") }?;
            // SAFETY: Valid C string or NULL per header contract.
            let locales_raw =
                unsafe { read_optional_str(system_locales_json, "system_locales_json") }?;
            let locales: Vec<String> = match locales_raw.map(str::trim) {
                None | Some("") => Vec::new(),
                Some(raw) => serde_json::from_str(raw).map_err(|err| {
                    CabiError::invalid_input(format!("invalid system_locales_json: {err}"))
                })?,
            };
            Ok(forgecue::Language::resolve_tag(pref, &locales)
                .code()
                .to_string())
        })();
        ForgeCueJsonResult::from_result(res)
    })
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
    let init = || {
        // SAFETY: `config_json` is a valid C string or NULL per header contract.
        let raw = unsafe { read_optional_str(config_json, "config_json") }?;
        let cfg = match raw.map(str::trim) {
            None | Some("") => CabiEngineConfig::default(),
            Some(s) => serde_json::from_str(s)
                .map_err(|e| CabiError::invalid_input(format!("invalid engine config: {e}")))?,
        };
        ForgeCueEngine::new(cfg)
    };
    // SAFETY: `out_error_json` is writable when non-null per header contract.
    unsafe { guard_out_error_ptr(out_error_json, init) }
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
    let init = || {
        // SAFETY: Valid engine pointer or NULL.
        let e = unsafe { engine_ref(engine) }?;
        e.subscribe(on_event, on_progress, on_resync, on_drop, user_data)
    };
    // SAFETY: `out_error_json` is writable when non-null per header contract.
    unsafe { guard_out_error_ptr(out_error_json, init) }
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
        // SAFETY: Caller guarantees `session` is valid for the synchronous call duration;
        // cloning its interior `Arc` keeps the session alive across `.await` even if the
        // caller frees `ForgeCueDeviceFlowSession` before polling completes.
        let session_inner = Arc::clone(&unsafe { &*session }.inner);
        let custom = is_custom_app != 0;
        e.spawn_json(cb, user_data, move |inner| async move {
            inner
                .poll_github_device_flow(&session_inner, custom, tok.as_ref())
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
    fn cabi_supported_languages_and_locale_resolution() {
        let (ok, data, err) = take_json_result(forgecue_supported_languages());
        assert!(ok, "err={err:?}");
        let langs: Vec<serde_json::Value> =
            serde_json::from_str(&data.expect("langs")).expect("json");
        assert_eq!(langs.len(), 12);
        assert_eq!(langs[0]["code"], "en");
        assert_eq!(langs[1]["code"], "zh-Hans");
        assert_eq!(langs[2]["code"], "zh-Hant");
        assert_eq!(langs[2]["posixLocale"], "zh_TW");
        assert_eq!(langs[2]["windowsTag"], "zh-Hant");

        let locales = CString::new(r#"["sv-SE","zh_HK.UTF-8","en-US"]"#).expect("cstr");
        // SAFETY: Valid C strings / NULL.
        let (ok, data, err) =
            take_json_result(unsafe { forgecue_resolve_language(ptr::null(), locales.as_ptr()) });
        assert!(ok, "err={err:?}");
        let code: String = serde_json::from_str(&data.expect("code")).expect("json");
        assert_eq!(code, "zh-Hant");

        let pref = CString::new("pl-PL").expect("cstr");
        // SAFETY: Valid C strings / NULL.
        let (ok, data, err) =
            take_json_result(unsafe { forgecue_resolve_language(pref.as_ptr(), locales.as_ptr()) });
        assert!(ok, "err={err:?}");
        let code: String = serde_json::from_str(&data.expect("code")).expect("json");
        assert_eq!(code, "pl");

        let bad_locales = CString::new("not-json").expect("cstr");
        // SAFETY: Valid C strings / NULL.
        let (ok, _, err) = take_json_result(unsafe {
            forgecue_resolve_language(ptr::null(), bad_locales.as_ptr())
        });
        assert!(!ok);
        assert!(err.expect("err").contains("invalid_input"));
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
            // Persistent storageDir must fail closed.
            r#"{"inMemoryStorage":true,"inMemoryCredentials":true,"storageDir":"/tmp/fc-test","githubApiBaseOverride":"http://127.0.0.1:18080/"}"#,
            // Persistent configPath must fail closed.
            r#"{"inMemoryStorage":true,"inMemoryCredentials":true,"configPath":"/tmp/fc-cfg.json","githubApiBaseOverride":"http://127.0.0.1:18080/"}"#,
            // Remote host must fail closed.
            r#"{"inMemoryStorage":true,"inMemoryCredentials":true,"githubApiBaseOverride":"https://api.example.com:8443/"}"#,
            // Private LAN IP must fail closed.
            r#"{"inMemoryStorage":true,"inMemoryCredentials":true,"githubApiBaseOverride":"http://192.168.1.5:8080/"}"#,
            // DNS hostname must fail closed (strict numeric loopback only).
            r#"{"inMemoryStorage":true,"inMemoryCredentials":true,"githubApiBaseOverride":"http://localhost:18080/"}"#,
            // Credentials embedded in URL must fail closed.
            r#"{"inMemoryStorage":true,"inMemoryCredentials":true,"githubApiBaseOverride":"http://user:pass@127.0.0.1:18080/"}"#,
            // Query parameters must fail closed.
            r#"{"inMemoryStorage":true,"inMemoryCredentials":true,"githubApiBaseOverride":"http://127.0.0.1:18080/?foo=bar"}"#,
            // Fragments must fail closed.
            r#"{"inMemoryStorage":true,"inMemoryCredentials":true,"githubApiBaseOverride":"http://127.0.0.1:18080/#frag"}"#,
            // Missing explicit port (or implicit port 80) must fail closed.
            r#"{"inMemoryStorage":true,"inMemoryCredentials":true,"githubApiBaseOverride":"http://127.0.0.1/"}"#,
            r#"{"inMemoryStorage":true,"inMemoryCredentials":true,"githubApiBaseOverride":"http://127.0.0.1:80/"}"#,
            r#"{"inMemoryStorage":true,"inMemoryCredentials":true,"githubApiBaseOverride":"http://[::1]/"}"#,
            // Port 0 must fail closed.
            r#"{"inMemoryStorage":true,"inMemoryCredentials":true,"githubApiBaseOverride":"http://127.0.0.1:0/"}"#,
            r#"{"inMemoryStorage":true,"inMemoryCredentials":true,"githubApiBaseOverride":"http://[::1]:0/"}"#,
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

        // Valid ephemeral IPv4 & IPv6 loopback overrides succeed and stay strictly in-memory.
        for valid_raw in [
            r#"{"inMemoryStorage":true,"inMemoryCredentials":true,"enableBackgroundScheduler":false,"githubApiBaseOverride":"http://127.0.0.1:18080/"}"#,
            r#"{"inMemoryStorage":true,"inMemoryCredentials":true,"enableBackgroundScheduler":false,"githubApiBaseOverride":"http://[::1]:18080/"}"#,
        ] {
            let valid = CString::new(valid_raw).expect("cstr");
            let mut err_ptr: *mut c_char = ptr::null_mut();
            // SAFETY: Valid C string and writable out pointer.
            let engine = unsafe { forgecue_engine_new(valid.as_ptr(), &raw mut err_ptr) };
            assert!(!engine.is_null(), "valid loopback override should succeed");
            assert!(err_ptr.is_null());
            // SAFETY: Valid engine handle.
            let (ok, path_json, _) =
                take_json_result(unsafe { forgecue_engine_config_path(engine) });
            assert!(ok);
            assert!(
                path_json.expect("path").contains(":memory:"),
                "githubApiBaseOverride must keep config strictly in-memory"
            );
            // SAFETY: Releases Rust-owned engine handle.
            unsafe { forgecue_engine_free(engine) };
        }
    }

    #[test]
    fn cabi_out_error_json_zeroed_on_success_and_populated_on_panic() {
        #[allow(clippy::panic)]
        fn trigger_panic() -> Result<u8, CabiError> {
            panic!("simulated internal panic");
        }

        let cfg = CString::new(
            r#"{"inMemoryStorage":true,"inMemoryCredentials":true,"enableBackgroundScheduler":false}"#,
        )
        .expect("cstr");
        // Sentinel non-null pointer simulates uninitialized C stack memory.
        let mut err_ptr: *mut c_char = ptr::dangling_mut();
        // SAFETY: Valid C string and writable out pointer (never dereferenced before overwrite).
        let engine = unsafe { forgecue_engine_new(cfg.as_ptr(), &raw mut err_ptr) };
        assert!(!engine.is_null());
        assert!(
            err_ptr.is_null(),
            "forgecue_engine_new must zero *out_error_json on success"
        );

        let mut sub_err: *mut c_char = ptr::dangling_mut();
        // SAFETY: Valid engine pointer and writable out pointer.
        let sub = unsafe {
            forgecue_engine_subscribe(
                engine,
                None,
                None,
                None,
                None,
                ptr::null_mut(),
                &raw mut sub_err,
            )
        };
        assert!(!sub.is_null());
        assert!(
            sub_err.is_null(),
            "forgecue_engine_subscribe must zero *out_error_json on success"
        );
        // SAFETY: Valid handles allocated by this library.
        unsafe {
            forgecue_subscription_free(sub);
            forgecue_engine_free(engine);
        }

        // Verify panic population via guard_out_error_ptr writes internal_panic JSON.
        let mut panic_err: *mut c_char = ptr::dangling_mut();
        // SAFETY: Writable out pointer.
        let res = unsafe { error::guard_out_error_ptr::<u8, _>(&raw mut panic_err, trigger_panic) };
        assert!(res.is_null());
        assert!(!panic_err.is_null());
        // SAFETY: Rust-owned C string.
        let json = unsafe { CStr::from_ptr(panic_err) }
            .to_string_lossy()
            .into_owned();
        // SAFETY: Releases Rust-owned error string.
        unsafe { forgecue_string_free(panic_err) };
        let parsed: serde_json::Value = serde_json::from_str(&json).expect("valid error json");
        assert_eq!(parsed["code"], "internal_panic");
        assert_eq!(parsed["kind"], "UNKNOWN");
    }

    #[test]
    fn cabi_null_defaults_respect_account_filter_and_background_scheduler() {
        use std::io::{Read, Write};
        use std::net::TcpListener;

        // 1. CabiEngineConfig::default() matches "{}" and EngineConfig::default().
        let default_cfg = CabiEngineConfig::default();
        let empty_obj_cfg: CabiEngineConfig = serde_json::from_str("{}").expect("empty obj");
        assert!(default_cfg.enable_background_scheduler);
        assert_eq!(
            default_cfg.enable_background_scheduler,
            empty_obj_cfg.enable_background_scheduler
        );
        assert_eq!(
            default_cfg.enable_background_scheduler,
            forgecue::EngineConfig::default().enable_background_scheduler
        );

        // 2. CabiQueryParams::default() matches "{}" with apply_account_filter = true.
        let default_q = CabiQueryParams::default();
        let empty_obj_q: CabiQueryParams = serde_json::from_str("{}").expect("empty obj");
        assert!(default_q.apply_account_filter);
        assert_eq!(
            default_q.apply_account_filter,
            empty_obj_q.apply_account_filter
        );

        // 3. End-to-end verification: NULL params_json applies local account filters!
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let addr = listener.local_addr().expect("addr");
        listener.set_nonblocking(true).expect("nonblocking");
        let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let stop_srv = Arc::clone(&stop);

        let atom_body_1 = r#"<?xml version="1.0" encoding="utf-8"?>
<feed xmlns="http://www.w3.org/2005/Atom">
  <id>tag:example.org,2026:cabi-default-test-1</id>
  <title>Default Filter Feed 1</title>
  <updated>2026-12-25T10:00:00Z</updated>
  <entry>
    <id>tag:example.org,2026:item-1</id>
    <title>Item 1</title>
    <updated>2026-12-25T10:00:00Z</updated>
    <link href="https://example.org/items/1"/>
  </entry>
</feed>"#;
        let atom_body_2 = r#"<?xml version="1.0" encoding="utf-8"?>
<feed xmlns="http://www.w3.org/2005/Atom">
  <id>tag:example.org,2026:cabi-default-test-2</id>
  <title>Default Filter Feed 2</title>
  <updated>2026-12-25T10:00:00Z</updated>
</feed>"#;
        let srv = std::thread::spawn(move || {
            while !stop_srv.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        let _ = stream.set_nonblocking(false);
                        let mut buf = [0u8; 1024];
                        let n = stream.read(&mut buf).unwrap_or(0);
                        let req_txt = String::from_utf8_lossy(&buf[..n]);
                        let body = if req_txt.contains("/feed2.xml") {
                            atom_body_2
                        } else {
                            atom_body_1
                        };
                        let resp = format!(
                            "HTTP/1.1 200 OK\r\nContent-Type: application/atom+xml\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                            body.len(),
                            body
                        );
                        let _ = stream.write_all(resp.as_bytes());
                        let _ = stream.flush();
                    }
                    Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(5));
                    }
                    Err(_) => break,
                }
            }
        });

        let cfg = CString::new(
            r#"{"inMemoryStorage":true,"inMemoryCredentials":true,"enableBackgroundScheduler":false}"#,
        )
        .expect("cstr");
        let mut err_ptr: *mut c_char = ptr::null_mut();
        // SAFETY: Valid C string and out pointer.
        let engine = unsafe { forgecue_engine_new(cfg.as_ptr(), &raw mut err_ptr) };
        assert!(!engine.is_null());

        let start_latch = CallbackLatch::new();
        // SAFETY: Valid engine and latch.
        unsafe {
            forgecue_engine_start(
                engine,
                Some(latch_cb),
                Arc::into_raw(Arc::clone(&start_latch)).cast_mut().cast(),
            );
        }
        assert!(start_latch.wait().0);

        let add_req_1 = CString::new(format!(
            r#"{{"forge":"feed","hostname":"http://{addr}/feed1.xml"}}"#
        ))
        .expect("cstr");
        let add_latch_1 = CallbackLatch::new();
        // SAFETY: Valid engine, request, and latch.
        unsafe {
            forgecue_engine_add_account_public(
                engine,
                add_req_1.as_ptr(),
                ptr::null(),
                Some(latch_cb),
                Arc::into_raw(Arc::clone(&add_latch_1)).cast_mut().cast(),
            );
        }
        assert!(add_latch_1.wait().0);

        let add_req_2 = CString::new(format!(
            r#"{{"forge":"feed","hostname":"http://{addr}/feed2.xml"}}"#
        ))
        .expect("cstr");
        let add_latch_2 = CallbackLatch::new();
        // SAFETY: Valid engine, request, and latch.
        unsafe {
            forgecue_engine_add_account_public(
                engine,
                add_req_2.as_ptr(),
                ptr::null(),
                Some(latch_cb),
                Arc::into_raw(Arc::clone(&add_latch_2)).cast_mut().cast(),
            );
        }
        let (ok2, acct2_data, err2) = add_latch_2.wait();
        assert!(ok2, "add feed2 failed: {err2:?}");
        let acct2: serde_json::Value =
            serde_json::from_str(&acct2_data.expect("acct2")).expect("json");
        let acct2_id = acct2["id"].as_str().expect("acct2 id");

        let ref_latch = CallbackLatch::new();
        // SAFETY: Valid engine and latch.
        unsafe {
            forgecue_engine_refresh(
                engine,
                1,
                ptr::null(),
                Some(latch_cb),
                Arc::into_raw(Arc::clone(&ref_latch)).cast_mut().cast(),
            );
        }
        assert!(ref_latch.wait().0);

        // Pin local account filters to feed2 (which has 0 entries), excluding feed1's entry.
        let filter_ids =
            CString::new(serde_json::to_string(&[acct2_id]).expect("json")).expect("cstr");
        let filt_latch = CallbackLatch::new();
        // SAFETY: Valid engine, JSON, and latch.
        unsafe {
            forgecue_engine_set_local_account_filters(
                engine,
                filter_ids.as_ptr(),
                Some(latch_cb),
                Arc::into_raw(Arc::clone(&filt_latch)).cast_mut().cast(),
            );
        }
        let (filt_ok, _, filt_err) = filt_latch.wait();
        assert!(filt_ok, "set_local_account_filters failed: {filt_err:?}");

        // NULL params_json must enforce apply_account_filter = true (returns 0 items).
        // SAFETY: Valid engine pointer and NULL params_json.
        let (ok, null_data, _) =
            take_json_result(unsafe { forgecue_engine_query_notifications(engine, ptr::null()) });
        assert!(ok);
        let null_items: Vec<serde_json::Value> =
            serde_json::from_str(&null_data.expect("data")).expect("json");
        assert!(
            null_items.is_empty(),
            "NULL params_json must respect apply_account_filter = true"
        );

        // Explicit applyAccountFilter=false returns the item.
        let bypass_q = CString::new(r#"{"applyAccountFilter":false}"#).expect("cstr");
        // SAFETY: Valid engine and query JSON.
        let (ok, bypass_data, _) = take_json_result(unsafe {
            forgecue_engine_query_notifications(engine, bypass_q.as_ptr())
        });
        assert!(ok);
        let bypass_items: Vec<serde_json::Value> =
            serde_json::from_str(&bypass_data.expect("data")).expect("json");
        assert_eq!(bypass_items.len(), 1);

        // SAFETY: Releases Rust-owned engine handle.
        unsafe { forgecue_engine_free(engine) };
        stop.store(true, Ordering::Relaxed);
        let _ = srv.join();
    }

    #[test]
    fn cabi_device_flow_session_freed_immediately_while_poll_in_flight() {
        let cfg = CString::new(
            r#"{"inMemoryStorage":true,"inMemoryCredentials":true,"enableBackgroundScheduler":false}"#,
        )
        .expect("cstr");
        let mut err_ptr: *mut c_char = ptr::null_mut();
        // SAFETY: Valid C string and out pointer.
        let engine = unsafe { forgecue_engine_new(cfg.as_ptr(), &raw mut err_ptr) };
        assert!(!engine.is_null());

        let start_latch = CallbackLatch::new();
        // SAFETY: Valid engine and latch.
        unsafe {
            forgecue_engine_start(
                engine,
                Some(latch_cb),
                Arc::into_raw(Arc::clone(&start_latch)).cast_mut().cast(),
            );
        }
        assert!(start_latch.wait().0);

        // Construct an already-expired session (so polling never hits external network once
        // the mutex unlocks) and hold its interior async mutex so `poll_github_device_flow`
        // deterministically suspends across `.await` while the C handle is freed.
        let session_obj = ForgeCueDeviceFlowSession::from_core(forgecue::DeviceFlowSession::new(
            "github.com",
            "Ov23liTestClientId1",
            forgecue::SecretToken::from("dev_secret_123".to_string()),
            "ABCD-1234",
            forgecue::Url::parse("https://github.com/login/device").expect("url"),
            5,
            forgecue::Utc::now() - forgecue::chrono::Duration::seconds(60),
        ));
        let session_inner = Arc::clone(&session_obj.inner);
        let held_guard = session_inner
            .session
            .try_lock()
            .expect("uncontended session mutex");
        let session = Box::into_raw(Box::new(session_obj));

        // Start poll and IMMEDIATELY free `session` while the async task is parked on `.await`!
        let poll_latch = CallbackLatch::new();
        // SAFETY: Valid engine, live session, and latch.
        unsafe {
            forgecue_engine_poll_github_device_flow(
                engine,
                session,
                0,
                ptr::null(),
                Some(latch_cb),
                Arc::into_raw(Arc::clone(&poll_latch)).cast_mut().cast(),
            );
            forgecue_device_flow_session_free(session);
        }

        // Let the spawned task park on `session.session.lock().await` after the C handle is freed.
        std::thread::sleep(Duration::from_millis(30));
        drop(held_guard);

        let (poll_ok, _, poll_err) = poll_latch.wait();
        assert!(!poll_ok, "expired session poll must report error cleanly");
        let err_val: serde_json::Value =
            serde_json::from_str(&poll_err.expect("poll err")).expect("json");
        assert_eq!(err_val["code"], "core");

        // SAFETY: Releases Rust-owned engine handle.
        unsafe { forgecue_engine_free(engine) };
    }

    #[test]
    fn cabi_engine_free_with_in_flight_async_delivers_callback_exactly_once() {
        use std::io::Read;
        use std::net::TcpListener;
        use std::sync::atomic::AtomicUsize;

        struct CountingLatch {
            calls: AtomicUsize,
            last: Mutex<Option<(bool, Option<String>)>>,
            cv: Condvar,
        }

        unsafe extern "C" fn counting_cb(
            user_data: *mut c_void,
            ok: i32,
            _data_json: *const c_char,
            error_json: *const c_char,
        ) {
            // SAFETY: Raw pointer kept alive by test Arc until after `forgecue_engine_free`.
            let latch = unsafe { &*user_data.cast::<CountingLatch>() };
            latch.calls.fetch_add(1, Ordering::SeqCst);
            let err = if error_json.is_null() {
                None
            } else {
                // SAFETY: Borrowed C string.
                Some(
                    unsafe { CStr::from_ptr(error_json) }
                        .to_string_lossy()
                        .into_owned(),
                )
            };
            *latch.last.lock().expect("lock") = Some((ok == 1, err));
            latch.cv.notify_all();
        }

        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let addr = listener.local_addr().expect("addr");
        let accepted = Arc::new((Mutex::new(false), Condvar::new()));
        let accepted_srv = Arc::clone(&accepted);
        let release = Arc::new((Mutex::new(false), Condvar::new()));
        let release_srv = Arc::clone(&release);

        let srv = std::thread::spawn(move || {
            if let Ok((mut stream, _)) = listener.accept() {
                let mut buf = [0u8; 512];
                let _ = stream.read(&mut buf);
                {
                    let (lock, cv) = &*accepted_srv;
                    *lock.lock().expect("lock") = true;
                    cv.notify_all();
                }
                // Hold the socket open without writing a response until the test finishes.
                let (lock, cv) = &*release_srv;
                let mut done = lock.lock().expect("lock");
                while !*done {
                    let (next, res) = cv
                        .wait_timeout(done, Duration::from_secs(30))
                        .expect("wait");
                    done = next;
                    if res.timed_out() {
                        break;
                    }
                }
            }
        });

        let cfg = CString::new(format!(
            r#"{{"inMemoryStorage":true,"inMemoryCredentials":true,"enableBackgroundScheduler":false,"githubApiBaseOverride":"http://{addr}/"}}"#
        ))
        .expect("cstr");
        let mut err_ptr: *mut c_char = ptr::null_mut();
        // SAFETY: Valid C string and out pointer.
        let engine = unsafe { forgecue_engine_new(cfg.as_ptr(), &raw mut err_ptr) };
        assert!(!engine.is_null());

        let start_latch = CallbackLatch::new();
        // SAFETY: Valid engine and latch.
        unsafe {
            forgecue_engine_start(
                engine,
                Some(latch_cb),
                Arc::into_raw(Arc::clone(&start_latch)).cast_mut().cast(),
            );
        }
        assert!(start_latch.wait().0);

        let counter = Arc::new(CountingLatch {
            calls: AtomicUsize::new(0),
            last: Mutex::new(None),
            cv: Condvar::new(),
        });
        let req = CString::new(
            r#"{"forge":"github","hostname":"github.com","token":"ghp_1234567890abcdef1234567890abcdef1234"}"#,
        )
        .expect("cstr");
        // SAFETY: Valid engine, request, and pinned Arc pointer living beyond `forgecue_engine_free`.
        unsafe {
            forgecue_engine_add_account_pat(
                engine,
                req.as_ptr(),
                ptr::null(),
                Some(counting_cb),
                Arc::as_ptr(&counter).cast_mut().cast(),
            );
        }

        // Wait until the HTTP request has reached our loopback server (genuinely in-flight).
        {
            let (lock, cv) = &*accepted;
            let mut g = lock.lock().expect("lock");
            while !*g {
                let (next, res) = cv.wait_timeout(g, Duration::from_secs(5)).expect("wait");
                g = next;
                assert!(!res.timed_out(), "request never reached loopback server");
            }
        }

        // Free the engine while the async call is still in-flight!
        // SAFETY: Releases engine handle and shuts down its private runtime.
        unsafe { forgecue_engine_free(engine) };

        // Release server thread.
        {
            let (lock, cv) = &*release;
            *lock.lock().expect("lock") = true;
            cv.notify_all();
        }
        let _ = srv.join();

        let (ok, err_json) = {
            let mut g = counter.last.lock().expect("lock");
            while g.is_none() {
                let (next, res) = counter
                    .cv
                    .wait_timeout(g, Duration::from_secs(5))
                    .expect("wait");
                g = next;
                assert!(!res.timed_out(), "async callback was never delivered");
            }
            g.take().expect("outcome")
        };
        assert!(!ok, "in-flight request during engine_free must fail");
        let err_val: serde_json::Value =
            serde_json::from_str(&err_json.expect("err json")).expect("json");
        assert!(
            matches!(err_val["code"].as_str(), Some("not_running" | "cancelled")),
            "expected not_running or cancelled, got {err_val}"
        );
        assert_eq!(
            counter.calls.load(Ordering::SeqCst),
            1,
            "async callback must be invoked strictly once"
        );
    }

    #[test]
    fn cabi_subscribe_followed_immediately_by_shutdown_delivers_engine_stopped() {
        let cfg = CString::new(
            r#"{"inMemoryStorage":true,"inMemoryCredentials":true,"enableBackgroundScheduler":false}"#,
        )
        .expect("cstr");

        for iter in 0..15 {
            let mut err_ptr: *mut c_char = ptr::null_mut();
            // SAFETY: Valid C string and out pointer.
            let engine = unsafe { forgecue_engine_new(cfg.as_ptr(), &raw mut err_ptr) };
            assert!(!engine.is_null(), "iter {iter}: engine_new failed");

            let start_latch = CallbackLatch::new();
            // SAFETY: Valid engine and latch.
            unsafe {
                forgecue_engine_start(
                    engine,
                    Some(latch_cb),
                    Arc::into_raw(Arc::clone(&start_latch)).cast_mut().cast(),
                );
            }
            assert!(start_latch.wait().0, "iter {iter}: start failed");

            let sub_state = Arc::new(SubState {
                saw_stopped: std::sync::atomic::AtomicBool::new(false),
                dropped: std::sync::atomic::AtomicUsize::new(0),
            });
            let mut sub_err: *mut c_char = ptr::null_mut();
            // Subscribe and IMMEDIATELY call shutdown with zero delay.
            let stop_latch = CallbackLatch::new();
            // SAFETY: Valid engine, callbacks, and owned Arcs.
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
            assert!(!sub.is_null(), "iter {iter}: subscribe failed");
            assert!(sub_err.is_null());

            // SAFETY: Valid engine and latch.
            unsafe {
                forgecue_engine_shutdown(
                    engine,
                    Some(latch_cb),
                    Arc::into_raw(Arc::clone(&stop_latch)).cast_mut().cast(),
                );
            }
            let (ok, _, err) = stop_latch.wait();
            assert!(ok, "iter {iter}: shutdown failed: {err:?}");
            assert!(
                sub_state.saw_stopped.load(Ordering::SeqCst),
                "iter {iter}: immediate shutdown after subscribe must deliver engineStopped"
            );
            assert_eq!(
                sub_state.dropped.load(Ordering::SeqCst),
                1,
                "iter {iter}: on_drop must complete once before shutdown returns"
            );

            // SAFETY: Valid pointers allocated by this library.
            unsafe {
                forgecue_subscription_free(sub);
                forgecue_engine_free(engine);
            }
        }
    }

    #[test]
    fn cabi_add_account_github_cli_rejects_unknown_identity_kind() {
        let cfg = CString::new(
            r#"{"inMemoryStorage":true,"inMemoryCredentials":true,"enableBackgroundScheduler":false}"#,
        )
        .expect("cstr");
        let mut err_ptr: *mut c_char = ptr::null_mut();
        // SAFETY: Valid C string and out pointer.
        let engine = unsafe { forgecue_engine_new(cfg.as_ptr(), &raw mut err_ptr) };
        assert!(!engine.is_null());

        let start_latch = CallbackLatch::new();
        // SAFETY: Valid engine and latch.
        unsafe {
            forgecue_engine_start(
                engine,
                Some(latch_cb),
                Arc::into_raw(Arc::clone(&start_latch)).cast_mut().cast(),
            );
        }
        assert!(start_latch.wait().0);

        let req =
            CString::new(r#"{"hostname":"github.com","identityKind":"bogus"}"#).expect("cstr");
        let latch = CallbackLatch::new();
        // SAFETY: Valid engine, request, and latch.
        unsafe {
            forgecue_engine_add_account_github_cli(
                engine,
                req.as_ptr(),
                ptr::null(),
                Some(latch_cb),
                Arc::into_raw(Arc::clone(&latch)).cast_mut().cast(),
            );
        }
        let (ok, _, err) = latch.wait();
        assert!(!ok);
        let err_val: serde_json::Value = serde_json::from_str(&err.expect("err")).expect("json");
        assert_eq!(err_val["code"], "invalid_input");

        // SAFETY: Releases Rust-owned engine handle.
        unsafe { forgecue_engine_free(engine) };
    }
}
