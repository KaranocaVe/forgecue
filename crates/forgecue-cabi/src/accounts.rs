//! Provider discovery, account enrollment, OAuth device flow, and delivery policy C-ABI endpoints.

use std::ffi::{c_char, c_void};
use std::ptr;

use crate::engine::{
    AddAccountGhCliRequest, AddAccountPatRequest, AddAccountPublicRequest, ForgeCueAsyncCallback,
    ForgeCueCancelToken, ForgeCueDeviceFlowSession, ForgeCueDeviceFlowStartCallback,
    ForgeCueEngine, SetDeliveryPolicyRequest, StartDeviceFlowRequest, deliver_async_result,
};
use crate::error::{
    CabiError, ForgeCueJsonResult, guard_json, guard_void, read_required_str, to_c_string,
};
use crate::{clone_cancel_token, engine_ref};

/* ---- Synchronous Provider & Account Reads (3) ---- */

cabi_sync_read!(forgecue_engine_list_providers, |inner| {
    inner.list_providers()
});
cabi_sync_read!(forgecue_engine_list_accounts, |inner| {
    inner.list_accounts()
});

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
            e.inner().account_web_urls(id).map_err(CabiError::from)
        })();
        ForgeCueJsonResult::from_result(res)
    })
}

/* ---- Asynchronous Accounts & Authentication (13) ---- */

cabi_async_json_req!(
    forgecue_engine_add_account_pat,
    request_json: AddAccountPatRequest,
    cancel,
    |inner, req, tok| inner.add_account_pat(
        &req.forge,
        &req.hostname,
        req.token,
        req.username,
        tok.as_ref(),
    )
);

cabi_async_json_req!(
    forgecue_engine_add_account_public,
    request_json: AddAccountPublicRequest,
    cancel,
    |inner, req, tok| inner.add_account_public(&req.forge, &req.hostname, tok.as_ref())
);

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
                    let cstr = to_c_string(err.to_json());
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
        // cloning the `Arc`-backed `BridgeDeviceFlowSession` keeps it alive across `.await` even
        // if the caller frees `ForgeCueDeviceFlowSession` before polling completes.
        let cloned = unsafe { &*session }.session.clone();
        let custom = is_custom_app != 0;
        e.spawn_json(cb, user_data, move |inner| async move {
            inner
                .poll_github_device_flow(&cloned, custom, tok.as_ref())
                .await
                .map_err(CabiError::from)
        });
    });
}

cabi_async_str!(
    forgecue_engine_discover_github_cli_accounts,
    hostname,
    cancel,
    |inner, host, tok| inner.discover_github_cli_accounts(&host, tok.as_ref())
);

cabi_async_json_req!(
    forgecue_engine_add_account_github_cli,
    request_json: AddAccountGhCliRequest,
    cancel,
    |inner, req, tok| inner.add_account_github_cli(
        &req.hostname,
        req.identity_kind.as_deref(),
        req.cli_login,
        tok.as_ref(),
    )
);

cabi_async_str!(forgecue_engine_remove_account, account_id, |inner, id| {
    inner.remove_account(&id)
});

cabi_async_str!(
    forgecue_engine_set_primary_account,
    account_id,
    |inner, id| inner.set_primary_account(&id)
);

cabi_async_json_req!(
    forgecue_engine_set_account_delivery_policy,
    request_json: SetDeliveryPolicyRequest,
    |inner, req| inner.set_account_delivery_policy(
        &req.account_id,
        req.include_in_badge,
        req.notify_os,
        req.min_notify_urgency.as_deref(),
    )
);

cabi_async_str!(
    forgecue_engine_reset_account_delivery_policy,
    account_id,
    |inner, id| inner.reset_account_delivery_policy(&id)
);

cabi_async_str!(
    forgecue_engine_refresh_account_metadata,
    account_id,
    cancel,
    |inner, id, tok| inner.refresh_account_metadata(&id, tok.as_ref())
);

#[cfg(test)]
mod tests {
    use std::ffi::{CStr, CString, c_char, c_void};
    use std::ptr;
    use std::sync::{Arc, Condvar, Mutex};
    use std::time::Duration;

    use forgecue_bridge::BridgeDeviceFlowSession;

    use super::*;
    use crate::lifecycle::{forgecue_engine_free, forgecue_engine_new, forgecue_engine_start};

    type Outcome = (bool, Option<String>, Option<String>);

    struct Latch {
        done: Mutex<Option<Outcome>>,
        cv: Condvar,
    }

    impl Latch {
        fn new() -> Arc<Self> {
            Arc::new(Self {
                done: Mutex::new(None),
                cv: Condvar::new(),
            })
        }

        fn wait(&self) -> Outcome {
            let mut g = self.done.lock().expect("lock");
            while g.is_none() {
                let (next, res) = self
                    .cv
                    .wait_timeout(g, Duration::from_secs(5))
                    .expect("wait");
                g = next;
                assert!(!res.timed_out(), "callback timed out");
            }
            g.take().expect("result")
        }
    }

    unsafe extern "C" fn latch_cb(
        ud: *mut c_void,
        ok: i32,
        data: *const c_char,
        err: *const c_char,
    ) {
        // SAFETY: `ud` is a raw `Arc<Latch>` allocated by the test.
        let latch = unsafe { Arc::from_raw(ud.cast::<Latch>()) };
        let d = (!data.is_null()).then(|| {
            // SAFETY: Borrowed C string valid for callback duration.
            unsafe { CStr::from_ptr(data) }
                .to_string_lossy()
                .into_owned()
        });
        let e = (!err.is_null()).then(|| {
            // SAFETY: Borrowed C string valid for callback duration.
            unsafe { CStr::from_ptr(err) }
                .to_string_lossy()
                .into_owned()
        });
        *latch.done.lock().expect("lock") = Some((ok == 1, d, e));
        latch.cv.notify_all();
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

        let start_latch = Latch::new();
        // SAFETY: Valid engine and latch.
        unsafe {
            forgecue_engine_start(
                engine,
                Some(latch_cb),
                Arc::into_raw(Arc::clone(&start_latch)).cast_mut().cast(),
            );
        }
        assert!(start_latch.wait().0);

        let bridge_session = BridgeDeviceFlowSession::from_core(forgecue::DeviceFlowSession::new(
            "github.com",
            "Ov23liTestClientId1",
            forgecue::SecretToken::from("dev_secret_123".to_string()),
            "ABCD-1234",
            forgecue::Url::parse("https://github.com/login/device").expect("url"),
            5,
            forgecue::Utc::now() - forgecue::chrono::Duration::seconds(60),
        ));
        let session_handle = bridge_session.clone();
        let held_guard = session_handle
            .try_lock_session()
            .expect("uncontended session mutex");
        let session = Box::into_raw(Box::new(ForgeCueDeviceFlowSession::from_bridge(
            bridge_session,
        )));

        let poll_latch = Latch::new();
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
}
