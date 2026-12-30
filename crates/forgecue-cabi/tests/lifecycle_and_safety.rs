//! Relocated lifecycle, concurrency, shutdown, NULL-safety, and observer-drop tests for `forgecue-cabi`.

#![allow(unsafe_code)]
#![allow(clippy::expect_used)]
#![deny(clippy::panic)]
#![deny(clippy::undocumented_unsafe_blocks)]

use std::ffi::{CStr, CString, c_char, c_void};
use std::ptr;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

use forgecue_bridge::{BridgeEngineConfig, BridgeQueryParams};
use forgecue_cabi::{
    ForgeCueJsonResult, forgecue_cabi_active_engine_count, forgecue_cabi_contract_version,
    forgecue_cancel_token_free, forgecue_device_flow_session_free,
    forgecue_engine_add_account_github_cli, forgecue_engine_add_account_pat,
    forgecue_engine_add_account_public, forgecue_engine_config_path, forgecue_engine_free,
    forgecue_engine_get_config, forgecue_engine_is_running, forgecue_engine_list_providers,
    forgecue_engine_new, forgecue_engine_query_notifications, forgecue_engine_refresh,
    forgecue_engine_set_local_account_filters, forgecue_engine_shutdown, forgecue_engine_snapshot,
    forgecue_engine_start, forgecue_engine_subscribe, forgecue_engine_validate_search_token,
    forgecue_json_result_free, forgecue_resolve_language, forgecue_string_free,
    forgecue_subscription_free, forgecue_subscription_initial_snapshot,
    forgecue_supported_languages,
};

type CallbackOutcome = (bool, Option<String>, Option<String>);

struct CallbackLatch {
    done: Mutex<Option<CallbackOutcome>>,
    cv: Condvar,
}

struct SubState {
    saw_stopped: AtomicBool,
    dropped: AtomicUsize,
    drop_thread_id: Mutex<Option<std::thread::ThreadId>>,
    drop_cv: Condvar,
}

impl SubState {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            saw_stopped: AtomicBool::new(false),
            dropped: AtomicUsize::new(0),
            drop_thread_id: Mutex::new(None),
            drop_cv: Condvar::new(),
        })
    }

    fn wait_dropped(&self) -> std::thread::ThreadId {
        let mut guard = self.drop_thread_id.lock().expect("lock");
        while guard.is_none() {
            let (next, res) = self
                .drop_cv
                .wait_timeout(guard, Duration::from_secs(5))
                .expect("wait");
            guard = next;
            assert!(!res.timed_out(), "on_drop callback was never invoked");
        }
        guard.expect("thread id")
    }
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
    *st.drop_thread_id.lock().expect("lock") = Some(std::thread::current().id());
    st.drop_cv.notify_all();
}

impl CallbackLatch {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            done: Mutex::new(None),
            cv: Condvar::new(),
        })
    }

    fn wait(&self) -> CallbackOutcome {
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

fn take_json_result(res: ForgeCueJsonResult) -> CallbackOutcome {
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
    let langs: Vec<serde_json::Value> = serde_json::from_str(&data.expect("langs")).expect("json");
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
    let (ok, _, err) =
        take_json_result(unsafe { forgecue_resolve_language(ptr::null(), bad_locales.as_ptr()) });
    assert!(!ok);
    assert!(err.expect("err").contains("invalid_input"));
}

#[test]
fn cabi_lifecycle_providers_queries_and_strict_errors() {
    // SAFETY: Static contract version string.
    let ver = unsafe { CStr::from_ptr(forgecue_cabi_contract_version()) }
        .to_str()
        .expect("utf8");
    assert_eq!(ver, "0.8.0");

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
    assert!(providers.iter().any(|p| p["id"] == "gotify"
        && p["doneSemantics"] == "delete_remote"
        && p["isDestructiveDone"] == true
        && p["isSafeForAutoDone"] == false));

    let bad_q = CString::new(r#"{"forges":["nonexistent_forge"]}"#).expect("cstr");
    // SAFETY: Valid engine and C string.
    let (ok, _, err) =
        take_json_result(unsafe { forgecue_engine_query_notifications(engine, bad_q.as_ptr()) });
    assert!(!ok);
    let err_val: serde_json::Value = serde_json::from_str(&err.expect("err")).expect("json");
    assert_eq!(err_val["code"], "invalid_input");

    let raw_tok = CString::new("ORG:ForgeCue").expect("cstr");
    // SAFETY: Valid engine and C string.
    let (ok, data, _) = take_json_result(unsafe {
        forgecue_engine_validate_search_token(engine, raw_tok.as_ptr())
    });
    assert!(ok);
    assert_eq!(data.expect("token"), r#""org:ForgeCue""#);

    // SAFETY: Valid engine pointer.
    let (ok, cfg_data, _) = take_json_result(unsafe { forgecue_engine_get_config(engine) });
    assert!(ok);
    assert!(cfg_data.expect("cfg").contains("schemaVersion"));

    let sub_state = SubState::new();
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

    // SAFETY: Valid subscription pointer.
    let (ok, snap_data, _) =
        take_json_result(unsafe { forgecue_subscription_initial_snapshot(sub) });
    assert!(ok);
    assert!(snap_data.expect("snap").contains(r#""revision""#));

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
fn cabi_abrupt_engine_free_runs_observer_drop_off_calling_thread() {
    let cfg = CString::new(
        r#"{"inMemoryStorage":true,"inMemoryCredentials":true,"enableBackgroundScheduler":false}"#,
    )
    .expect("cstr");
    let mut err_ptr: *mut c_char = ptr::null_mut();
    // SAFETY: Valid C string and out pointer.
    let engine = unsafe { forgecue_engine_new(cfg.as_ptr(), &raw mut err_ptr) };
    assert!(!engine.is_null());

    let sub_state = SubState::new();
    let mut sub_err: *mut c_char = ptr::null_mut();
    // SAFETY: Valid engine, callbacks, and owned Arc.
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

    let caller_tid = std::thread::current().id();
    // Free engine abruptly without calling shutdown() first.
    // SAFETY: Valid handles allocated by this library.
    unsafe {
        forgecue_engine_free(engine);
        forgecue_subscription_free(sub);
    }

    let drop_tid = sub_state.wait_dropped();
    assert_ne!(
        drop_tid, caller_tid,
        "CabiObserver::drop must never invoke foreign on_drop synchronously on the dropping thread"
    );
    assert_eq!(sub_state.dropped.load(Ordering::SeqCst), 1);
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
        r#"{"inMemoryStorage":false,"inMemoryCredentials":true,"githubApiBaseOverride":"http://127.0.0.1:18080/"}"#,
        r#"{"inMemoryStorage":true,"inMemoryCredentials":false,"githubApiBaseOverride":"http://127.0.0.1:18080/"}"#,
        r#"{"inMemoryStorage":true,"inMemoryCredentials":true,"storageDir":"/tmp/fc-test","githubApiBaseOverride":"http://127.0.0.1:18080/"}"#,
        r#"{"inMemoryStorage":true,"inMemoryCredentials":true,"configPath":"/tmp/fc-cfg.json","githubApiBaseOverride":"http://127.0.0.1:18080/"}"#,
        r#"{"inMemoryStorage":true,"inMemoryCredentials":true,"githubApiBaseOverride":"https://api.example.com:8443/"}"#,
        r#"{"inMemoryStorage":true,"inMemoryCredentials":true,"githubApiBaseOverride":"http://192.168.1.5:8080/"}"#,
        r#"{"inMemoryStorage":true,"inMemoryCredentials":true,"githubApiBaseOverride":"http://localhost:18080/"}"#,
        r#"{"inMemoryStorage":true,"inMemoryCredentials":true,"githubApiBaseOverride":"http://user:pass@127.0.0.1:18080/"}"#,
        r#"{"inMemoryStorage":true,"inMemoryCredentials":true,"githubApiBaseOverride":"http://127.0.0.1:18080/?foo=bar"}"#,
        r#"{"inMemoryStorage":true,"inMemoryCredentials":true,"githubApiBaseOverride":"http://127.0.0.1:18080/#frag"}"#,
        r#"{"inMemoryStorage":true,"inMemoryCredentials":true,"githubApiBaseOverride":"http://127.0.0.1/"}"#,
        r#"{"inMemoryStorage":true,"inMemoryCredentials":true,"githubApiBaseOverride":"http://127.0.0.1:80/"}"#,
        r#"{"inMemoryStorage":true,"inMemoryCredentials":true,"githubApiBaseOverride":"http://[::1]/"}"#,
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
        let (ok, path_json, _) = take_json_result(unsafe { forgecue_engine_config_path(engine) });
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
fn cabi_out_error_json_zeroed_on_success() {
    let cfg = CString::new(
        r#"{"inMemoryStorage":true,"inMemoryCredentials":true,"enableBackgroundScheduler":false}"#,
    )
    .expect("cstr");
    let mut err_ptr: *mut c_char = ptr::dangling_mut();
    // SAFETY: Valid C string and writable out pointer.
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
}

#[test]
fn cabi_null_defaults_respect_account_filter_and_background_scheduler() {
    use std::io::{Read, Write};
    use std::net::TcpListener;

    let default_cfg = BridgeEngineConfig::default();
    let empty_obj_cfg: BridgeEngineConfig = serde_json::from_str("{}").expect("empty obj");
    assert!(default_cfg.enable_background_scheduler);
    assert_eq!(
        default_cfg.enable_background_scheduler,
        empty_obj_cfg.enable_background_scheduler
    );
    assert_eq!(
        default_cfg.enable_background_scheduler,
        forgecue::EngineConfig::default().enable_background_scheduler
    );

    let default_q = BridgeQueryParams::default();
    let empty_obj_q: BridgeQueryParams = serde_json::from_str("{}").expect("empty obj");
    assert!(default_q.apply_account_filter);
    assert_eq!(
        default_q.apply_account_filter,
        empty_obj_q.apply_account_filter
    );

    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let addr = listener.local_addr().expect("addr");
    listener.set_nonblocking(true).expect("nonblocking");
    let stop = Arc::new(AtomicBool::new(false));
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
    let acct2: serde_json::Value = serde_json::from_str(&acct2_data.expect("acct2")).expect("json");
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

    let filter_ids = CString::new(serde_json::to_string(&[acct2_id]).expect("json")).expect("cstr");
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

    let bypass_q = CString::new(r#"{"applyAccountFilter":false}"#).expect("cstr");
    // SAFETY: Valid engine and query JSON.
    let (ok, bypass_data, _) =
        take_json_result(unsafe { forgecue_engine_query_notifications(engine, bypass_q.as_ptr()) });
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
fn cabi_engine_free_with_in_flight_async_delivers_callback_exactly_once() {
    use std::io::Read;
    use std::net::TcpListener;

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

    {
        let (lock, cv) = &*accepted;
        let mut g = lock.lock().expect("lock");
        while !*g {
            let (next, res) = cv.wait_timeout(g, Duration::from_secs(5)).expect("wait");
            g = next;
            assert!(!res.timed_out(), "request never reached loopback server");
        }
    }

    // SAFETY: Releases engine handle and shuts down its private runtime.
    unsafe { forgecue_engine_free(engine) };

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

        let sub_state = SubState::new();
        let mut sub_err: *mut c_char = ptr::null_mut();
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

    let req = CString::new(r#"{"hostname":"github.com","identityKind":"bogus"}"#).expect("cstr");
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
