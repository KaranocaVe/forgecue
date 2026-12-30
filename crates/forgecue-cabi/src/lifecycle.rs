//! Engine lifecycle, cancellation token, event subscription, and power/network C-ABI endpoints.

use std::ffi::{c_char, c_void};
use std::ptr;

use forgecue_bridge::BridgeEngineConfig;

use crate::engine::{
    ForgeCueCancelToken, ForgeCueEngine, ForgeCueEventCallback, ForgeCueProgressCallback,
    ForgeCueResyncCallback, ForgeCueSubscription, ForgeCueUserDataDrop,
};
use crate::engine_ref;
use crate::error::{
    CabiError, ForgeCueJsonResult, guard_json, guard_out_error_ptr, guard_value, guard_void,
    read_optional_str,
};

/* ---- Cancellation Tokens (4) ---- */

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

/* ---- Engine Lifecycle (5) ---- */

#[unsafe(no_mangle)]
pub unsafe extern "C" fn forgecue_engine_new(
    config_json: *const c_char,
    out_error_json: *mut *mut c_char,
) -> *mut ForgeCueEngine {
    let init = || {
        // SAFETY: `config_json` is a valid C string or NULL per header contract.
        let raw = unsafe { read_optional_str(config_json, "config_json") }?;
        let cfg = match raw.map(str::trim) {
            None | Some("") => BridgeEngineConfig::default(),
            Some(s) => serde_json::from_str(s)
                .map_err(|e| CabiError::invalid_input(format!("invalid engine config: {e}")))?,
        };
        ForgeCueEngine::new(&cfg)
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
            Ok(e) => i32::from(e.inner().is_running()),
            Err(_) => 0,
        }
    })
}

cabi_async_unit!(forgecue_engine_start, |inner| inner.start());
cabi_async_unit!(forgecue_engine_shutdown, |inner| inner.shutdown());

/* ---- Subscriptions (4) ---- */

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
        let snap = unsafe { &*sub }.inner.initial_snapshot();
        ForgeCueJsonResult::from_result(Ok(snap))
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn forgecue_subscription_unsubscribe(sub: *const ForgeCueSubscription) {
    guard_void(|| {
        if !sub.is_null() {
            // SAFETY: Caller guarantees `sub` is valid when non-null.
            unsafe { &*sub }.inner.unsubscribe();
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

/* ---- Power & Network Hooks (4) ---- */

#[unsafe(no_mangle)]
pub unsafe extern "C" fn forgecue_engine_notify_system_sleep(engine: *const ForgeCueEngine) {
    guard_void(|| {
        // SAFETY: Valid engine pointer or NULL.
        if let Ok(e) = unsafe { engine_ref(engine) } {
            e.inner().notify_system_sleep();
        }
    });
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn forgecue_engine_notify_system_wake(engine: *const ForgeCueEngine) {
    guard_void(|| {
        // SAFETY: Valid engine pointer or NULL.
        if let Ok(e) = unsafe { engine_ref(engine) } {
            e.inner().notify_system_wake();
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
            e.inner().notify_network_change(online != 0);
        }
    });
}

cabi_async_unit!(forgecue_engine_notify_window_focused, |inner| {
    inner.notify_window_focused()
});
