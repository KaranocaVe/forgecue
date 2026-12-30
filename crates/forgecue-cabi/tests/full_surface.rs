//! Full-surface coverage tests exercising EVERY exported `extern "C"` symbol in `forgecue_cabi.h`
//! (both happy paths and NULL/invalid-JSON panic-free error paths).

#![allow(unsafe_code)]
#![allow(clippy::expect_used)]
#![deny(clippy::panic)]
#![deny(clippy::undocumented_unsafe_blocks)]

use std::collections::BTreeSet;
use std::ffi::{CStr, CString, c_char, c_void};
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener};
use std::ptr;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

use forgecue_cabi::{
    ForgeCueAsyncCallback, ForgeCueDeviceFlowSession, ForgeCueEngine, ForgeCueJsonResult,
    forgecue_avatar_palette_index, forgecue_cabi_active_engine_count,
    forgecue_cabi_contract_version, forgecue_cancel_token_cancel, forgecue_cancel_token_free,
    forgecue_cancel_token_is_cancelled, forgecue_cancel_token_new, forgecue_classify_batch_done,
    forgecue_classify_date_group, forgecue_classify_relative_time,
    forgecue_device_flow_session_free, forgecue_device_flow_session_info,
    forgecue_engine_account_web_urls, forgecue_engine_add_account_github_cli,
    forgecue_engine_add_account_pat, forgecue_engine_add_account_public,
    forgecue_engine_config_check, forgecue_engine_config_path, forgecue_engine_config_schema_json,
    forgecue_engine_container_summaries, forgecue_engine_discover_github_cli_accounts,
    forgecue_engine_facet_counts, forgecue_engine_facet_counts_filtered, forgecue_engine_free,
    forgecue_engine_full_reset, forgecue_engine_get_config, forgecue_engine_get_notification,
    forgecue_engine_import_gitify_config, forgecue_engine_import_gitify_config_async,
    forgecue_engine_is_running, forgecue_engine_list_accounts, forgecue_engine_list_providers,
    forgecue_engine_local_account_filters, forgecue_engine_mark_all, forgecue_engine_mark_as_done,
    forgecue_engine_mark_as_read, forgecue_engine_mark_repository, forgecue_engine_new,
    forgecue_engine_notify_network_change, forgecue_engine_notify_system_sleep,
    forgecue_engine_notify_system_wake, forgecue_engine_notify_window_focused,
    forgecue_engine_open_notification, forgecue_engine_patch_config_json,
    forgecue_engine_patch_config_json_async, forgecue_engine_poll_github_device_flow,
    forgecue_engine_query_grouped_notifications, forgecue_engine_query_groups,
    forgecue_engine_query_notifications, forgecue_engine_refresh,
    forgecue_engine_refresh_account_async, forgecue_engine_refresh_account_metadata,
    forgecue_engine_reload_config, forgecue_engine_reload_config_async,
    forgecue_engine_remove_account, forgecue_engine_reset_account_delivery_policy,
    forgecue_engine_reset_config_file, forgecue_engine_reset_config_file_async,
    forgecue_engine_reset_settings, forgecue_engine_reset_settings_async,
    forgecue_engine_resolve_notification_url, forgecue_engine_resolve_notifications,
    forgecue_engine_set_account_delivery_policy, forgecue_engine_set_local_account_filters,
    forgecue_engine_set_primary_account, forgecue_engine_shutdown, forgecue_engine_snapshot,
    forgecue_engine_start, forgecue_engine_start_github_device_flow, forgecue_engine_subscribe,
    forgecue_engine_unsubscribe, forgecue_engine_update_config,
    forgecue_engine_update_config_json_async, forgecue_engine_validate_search_token,
    forgecue_is_network_host_label, forgecue_json_result_free, forgecue_parse_filter_token_list,
    forgecue_plan_notification_delivery, forgecue_plural_category, forgecue_resolve_language,
    forgecue_semantic_tone, forgecue_string_free, forgecue_subscription_free,
    forgecue_subscription_initial_snapshot, forgecue_subscription_unsubscribe,
    forgecue_supported_languages, forgecue_validate_shortcut, forgecue_wcag_adjusted_label_rgb,
};
use serde_json::Value;

/* ---- Shared Sync/Async Test Harness ---- */

type CallbackOutcome = (bool, Option<String>, Option<String>);
type DeviceFlowStored = (bool, usize, Option<String>, Option<String>);
type DeviceFlowOutcome = (
    bool,
    *mut ForgeCueDeviceFlowSession,
    Option<String>,
    Option<String>,
);

struct AsyncLatch {
    done: Mutex<Option<CallbackOutcome>>,
    cv: Condvar,
}

impl AsyncLatch {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            done: Mutex::new(None),
            cv: Condvar::new(),
        })
    }

    fn wait(&self) -> CallbackOutcome {
        let mut guard = self.done.lock().expect("lock");
        let timeout = Duration::from_secs(10);
        while guard.is_none() {
            let (g, res) = self.cv.wait_timeout(guard, timeout).expect("wait");
            guard = g;
            assert!(!res.timed_out(), "C-ABI async callback timed out");
        }
        guard.take().expect("outcome")
    }
}

unsafe extern "C" fn latch_cb(
    user_data: *mut c_void,
    ok: i32,
    data_json: *const c_char,
    error_json: *const c_char,
) {
    // SAFETY: `user_data` is a raw `Arc<AsyncLatch>` allocated by `call_async`.
    let latch = unsafe { Arc::from_raw(user_data.cast::<AsyncLatch>()) };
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
    let err = if error_json.is_null() {
        None
    } else {
        // SAFETY: Borrowed C string valid for callback duration.
        Some(
            unsafe { CStr::from_ptr(error_json) }
                .to_string_lossy()
                .into_owned(),
        )
    };
    *latch.done.lock().expect("lock") = Some((ok == 1, data, err));
    latch.cv.notify_all();
}

struct DeviceFlowLatch {
    done: Mutex<Option<DeviceFlowStored>>,
    cv: Condvar,
}

impl DeviceFlowLatch {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            done: Mutex::new(None),
            cv: Condvar::new(),
        })
    }

    fn wait(&self) -> DeviceFlowOutcome {
        let mut guard = self.done.lock().expect("lock");
        let timeout = Duration::from_secs(10);
        while guard.is_none() {
            let (g, res) = self.cv.wait_timeout(guard, timeout).expect("wait");
            guard = g;
            assert!(!res.timed_out(), "device flow callback timed out");
        }
        let (ok, ptr_bits, info, err) = guard.take().expect("outcome");
        (ok, ptr_bits as *mut ForgeCueDeviceFlowSession, info, err)
    }
}

unsafe extern "C" fn device_flow_cb(
    user_data: *mut c_void,
    ok: i32,
    session: *mut ForgeCueDeviceFlowSession,
    info_json: *const c_char,
    error_json: *const c_char,
) {
    // SAFETY: `user_data` is a raw `Arc<DeviceFlowLatch>` passed by the caller.
    let latch = unsafe { Arc::from_raw(user_data.cast::<DeviceFlowLatch>()) };
    let info = if info_json.is_null() {
        None
    } else {
        // SAFETY: Borrowed C string valid for callback duration.
        Some(
            unsafe { CStr::from_ptr(info_json) }
                .to_string_lossy()
                .into_owned(),
        )
    };
    let err = if error_json.is_null() {
        None
    } else {
        // SAFETY: Borrowed C string valid for callback duration.
        Some(
            unsafe { CStr::from_ptr(error_json) }
                .to_string_lossy()
                .into_owned(),
        )
    };
    *latch.done.lock().expect("lock") = Some((ok == 1, session as usize, info, err));
    latch.cv.notify_all();
}

fn call_async<F>(f: F) -> CallbackOutcome
where
    F: FnOnce(ForgeCueAsyncCallback, *mut c_void),
{
    let latch = AsyncLatch::new();
    f(
        Some(latch_cb),
        Arc::into_raw(Arc::clone(&latch)).cast_mut().cast(),
    );
    latch.wait()
}

fn take_json(res: ForgeCueJsonResult) -> CallbackOutcome {
    let ok = res.ok == 1;
    let data = if res.data.is_null() {
        None
    } else {
        // SAFETY: Valid Rust-owned C string.
        Some(
            unsafe { CStr::from_ptr(res.data) }
                .to_string_lossy()
                .into_owned(),
        )
    };
    let err = if res.error.is_null() {
        None
    } else {
        // SAFETY: Valid Rust-owned C string.
        Some(
            unsafe { CStr::from_ptr(res.error) }
                .to_string_lossy()
                .into_owned(),
        )
    };
    // SAFETY: Releases both strings allocated by `forgecue-cabi`.
    unsafe { forgecue_json_result_free(res) };
    (ok, data, err)
}

fn cstr(s: &str) -> CString {
    CString::new(s).expect("valid cstr")
}

/* ---- Local Loopback Mock GitHub + Atom Server ---- */

struct MockForgeServer {
    addr: SocketAddr,
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl MockForgeServer {
    fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
        let addr = listener.local_addr().expect("local addr");
        listener.set_nonblocking(true).expect("nonblocking");
        let stop = Arc::new(AtomicBool::new(false));
        let stop_srv = Arc::clone(&stop);
        let device_polls = Arc::new(AtomicUsize::new(0));

        let handle = std::thread::spawn(move || {
            while !stop_srv.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        let _ = stream.set_nonblocking(false);
                        let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
                        let mut buf = [0u8; 4096];
                        let n = stream.read(&mut buf).unwrap_or(0);
                        let req = String::from_utf8_lossy(&buf[..n]);
                        let first_line = req.lines().next().unwrap_or("");
                        let mut parts = first_line.split_whitespace();
                        let method = parts.next().unwrap_or("GET");
                        let path = parts.next().unwrap_or("/");
                        let (status, content_type, body) =
                            route_mock_request(method, path, &device_polls);
                        let extra_headers = if path == "/user" {
                            "X-OAuth-Scopes: notifications, read:user, repo\r\n"
                        } else {
                            ""
                        };
                        let resp = format!(
                            "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\n{extra_headers}Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
                            body.len()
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

        Self {
            addr,
            stop,
            handle: Some(handle),
        }
    }

    fn base_url(&self) -> String {
        format!("http://{}/", self.addr)
    }

    fn feed_url(&self) -> String {
        format!("http://{}/feed.xml", self.addr)
    }
}

impl Drop for MockForgeServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

fn route_mock_request(
    method: &str,
    path: &str,
    device_polls: &AtomicUsize,
) -> (&'static str, &'static str, String) {
    let clean_path = path.split('?').next().unwrap_or(path);
    match (method, clean_path) {
        ("GET", "/user") => (
            "200 OK",
            "application/json",
            r#"{"id":101,"login":"octocat","name":"The Octocat","avatar_url":"https://avatars.githubusercontent.com/u/101"}"#.to_string(),
        ),
        ("GET", "/notifications") => (
            "200 OK",
            "application/json",
            r#"[
              {
                "id": "notif-1",
                "unread": true,
                "reason": "mention",
                "updated_at": "2026-12-28T10:00:00Z",
                "subject": {
                  "title": "Fix race condition",
                  "url": null,
                  "latest_comment_url": null,
                  "type": "PullRequest"
                },
                "repository": {
                  "id": 1,
                  "name": "forgecue",
                  "full_name": "acme/forgecue",
                  "html_url": "https://github.com/acme/forgecue",
                  "owner": { "login": "acme", "type": "Organization" }
                }
              },
              {
                "id": "notif-2",
                "unread": true,
                "reason": "review_requested",
                "updated_at": "2026-12-28T09:00:00Z",
                "subject": {
                  "title": "Add bridge crate",
                  "url": null,
                  "latest_comment_url": null,
                  "type": "Issue"
                },
                "repository": {
                  "id": 1,
                  "name": "forgecue",
                  "full_name": "acme/forgecue",
                  "html_url": "https://github.com/acme/forgecue",
                  "owner": { "login": "acme", "type": "Organization" }
                }
              }
            ]"#
            .to_string(),
        ),
        ("PATCH" | "DELETE", p) if p.starts_with("/notifications/threads/") => {
            ("204 No Content", "application/json", String::new())
        }
        ("PUT", p) if p.starts_with("/notifications/threads/") && p.ends_with("/subscription") => (
            "200 OK",
            "application/json",
            r#"{"subscribed":false,"ignored":true}"#.to_string(),
        ),
        ("POST", "/login/device/code") => (
            "200 OK",
            "application/json",
            r#"{"device_code":"dev_mock_secret","user_code":"WXYZ-5678","verification_uri":"https://github.com/login/device","expires_in":900,"interval":1}"#.to_string(),
        ),
        ("POST", "/login/oauth/access_token") => {
            let count = device_polls.fetch_add(1, Ordering::SeqCst);
            if count == 0 {
                (
                    "200 OK",
                    "application/json",
                    r#"{"error":"authorization_pending"}"#.to_string(),
                )
            } else {
                (
                    "200 OK",
                    "application/json",
                    r#"{"access_token":"gho_mockdeviceflowtoken1234567890","token_type":"bearer","scope":"notifications,read:user"}"#.to_string(),
                )
            }
        }
        ("GET", "/feed.xml") => (
            "200 OK",
            "application/atom+xml",
            r#"<?xml version="1.0" encoding="utf-8"?>
<feed xmlns="http://www.w3.org/2005/Atom">
  <id>tag:example.org,2026:cabi-full-surface-feed</id>
  <title>Surface Feed</title>
  <updated>2026-12-28T11:00:00Z</updated>
  <entry>
    <id>tag:example.org,2026:entry-1</id>
    <title>Feed Release 0.7</title>
    <updated>2026-12-28T11:00:00Z</updated>
    <link href="https://example.org/releases/0.7"/>
  </entry>
</feed>"#
                .to_string(),
        ),
        _ => (
            "404 Not Found",
            "application/json",
            r#"{"message":"not found"}"#.to_string(),
        ),
    }
}

fn new_mock_engine(server: &MockForgeServer) -> *mut ForgeCueEngine {
    let cfg = cstr(&format!(
        r#"{{"inMemoryStorage":true,"inMemoryCredentials":true,"enableBackgroundScheduler":false,"githubApiBaseOverride":"{}"}}"#,
        server.base_url()
    ));
    let mut err_ptr: *mut c_char = ptr::null_mut();
    // SAFETY: Valid C string and writable out pointer.
    let engine = unsafe { forgecue_engine_new(cfg.as_ptr(), &raw mut err_ptr) };
    assert!(!engine.is_null(), "mock engine creation must succeed");
    assert!(err_ptr.is_null());
    engine
}

/* ---- 1. Header Manifest Parity Check (All 88 Symbols) ---- */

const ALL_88_HEADER_SYMBOLS: [&str; 88] = [
    "forgecue_cabi_contract_version",
    "forgecue_cabi_active_engine_count",
    "forgecue_string_free",
    "forgecue_json_result_free",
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
    "forgecue_cancel_token_new",
    "forgecue_cancel_token_cancel",
    "forgecue_cancel_token_is_cancelled",
    "forgecue_cancel_token_free",
    "forgecue_engine_new",
    "forgecue_engine_free",
    "forgecue_engine_is_running",
    "forgecue_engine_start",
    "forgecue_engine_shutdown",
    "forgecue_engine_subscribe",
    "forgecue_subscription_initial_snapshot",
    "forgecue_subscription_unsubscribe",
    "forgecue_subscription_free",
    "forgecue_engine_notify_system_sleep",
    "forgecue_engine_notify_system_wake",
    "forgecue_engine_notify_network_change",
    "forgecue_engine_notify_window_focused",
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

#[test]
fn header_declares_exact_88_exported_symbols() {
    let header = include_str!("../include/forgecue_cabi.h");
    let mut parsed = BTreeSet::new();
    for line in header.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("/*") || trimmed.starts_with('*') || trimmed.starts_with("typedef") {
            continue;
        }
        if let Some(pos) = trimmed.find("forgecue_") {
            let rest = &trimmed[pos..];
            if let Some(paren) = rest.find('(') {
                let name = &rest[..paren];
                if name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
                    parsed.insert(name.to_string());
                }
            }
        }
    }
    let expected: BTreeSet<String> = ALL_88_HEADER_SYMBOLS
        .iter()
        .map(|s| (*s).to_string())
        .collect();
    assert_eq!(parsed.len(), 88, "expected 88 symbols in forgecue_cabi.h");
    assert_eq!(parsed, expected);
}

/* ---- 2. Contract, Memory, Pure Helpers, and Cancel Tokens (21 symbols) ---- */

#[test]
fn surface_contract_language_shortcut_and_delivery() {
    // SAFETY: Static NUL-terminated version string.
    let ver = unsafe { CStr::from_ptr(forgecue_cabi_contract_version()) }
        .to_str()
        .expect("utf8");
    assert_eq!(ver, "0.8.0");
    let _ = forgecue_cabi_active_engine_count();

    let (ok, langs_json, _) = take_json(forgecue_supported_languages());
    assert!(ok);
    let langs: Vec<Value> = serde_json::from_str(&langs_json.expect("langs")).expect("json");
    assert_eq!(langs.len(), 12);

    let locales = cstr(r#"["ja-JP","en-US"]"#);
    // SAFETY: Valid C string / NULL.
    let (ok, resolved, _) =
        take_json(unsafe { forgecue_resolve_language(ptr::null(), locales.as_ptr()) });
    assert!(ok);
    assert_eq!(resolved.expect("resolved"), r#""ja""#);

    let ru = cstr("ru");
    // SAFETY: Valid C string.
    let (ok, cat, _) = take_json(unsafe { forgecue_plural_category(ru.as_ptr(), 2) });
    assert!(ok);
    assert_eq!(cat.expect("cat"), r#""few""#);
    // SAFETY: NULL handled safely.
    let (ok, _, err) = take_json(unsafe { forgecue_plural_category(ptr::null(), 1) });
    assert!(!ok);
    assert!(err.expect("err").contains("invalid_input"));

    let sc_raw = cstr("Alt+Shift+CommandOrControl+g");
    // SAFETY: Valid C string.
    let (ok, sc_json, _) = take_json(unsafe { forgecue_validate_shortcut(sc_raw.as_ptr()) });
    assert!(ok);
    let sc: Value = serde_json::from_str(&sc_json.expect("sc")).expect("json");
    assert_eq!(sc["canonical"], "CommandOrControl+Shift+Alt+G");
    let bad_sc = cstr("Shift+G");
    // SAFETY: Valid C string.
    let (ok, _, err) = take_json(unsafe { forgecue_validate_shortcut(bad_sc.as_ptr()) });
    assert!(!ok);
    assert!(err.expect("err").contains("invalid_input"));
    // SAFETY: NULL handled safely.
    assert!(!take_json(unsafe { forgecue_validate_shortcut(ptr::null()) }).0);

    let plan_req = cstr(
        r#"{"newItems":[{"accountId":"a","notificationId":"1"},{"accountId":"a","notificationId":"2"},{"accountId":"a","notificationId":"3"},{"accountId":"a","notificationId":"4"}],"activeBatchKeys":[],"removedKeys":[],"hasRemainingUnread":true}"#,
    );
    // SAFETY: Valid C string.
    let (ok, plan_json, _) =
        take_json(unsafe { forgecue_plan_notification_delivery(plan_req.as_ptr()) });
    assert!(ok);
    let plan: Value = serde_json::from_str(&plan_json.expect("plan")).expect("json");
    assert_eq!(plan["summary"]["notificationId"], "forgecue-batch");
    assert_eq!(plan["summary"]["count"], 4);

    // P0-6: hasRemainingUnread = false withdraws active summary batch
    let clear_req = cstr(
        r#"{"newItems":[],"activeBatchKeys":["a:1","a:2"],"removedKeys":[],"hasRemainingUnread":false}"#,
    );
    // SAFETY: Valid C string.
    let (ok, cleared_json, _) =
        take_json(unsafe { forgecue_plan_notification_delivery(clear_req.as_ptr()) });
    assert!(ok);
    let cleared: Value = serde_json::from_str(&cleared_json.expect("cleared")).expect("json");
    assert_eq!(
        cleared["withdrawIds"],
        serde_json::json!(["forgecue-batch"])
    );
    assert_eq!(cleared["nextActiveBatchKeys"], serde_json::json!([]));

    // SAFETY: NULL -> empty plan, invalid JSON -> error.
    assert!(take_json(unsafe { forgecue_plan_notification_delivery(ptr::null()) }).0);
    let bad_plan = cstr("{not-json");
    // SAFETY: Valid C string with invalid JSON.
    assert!(!take_json(unsafe { forgecue_plan_notification_delivery(bad_plan.as_ptr()) }).0);
}

#[test]
fn surface_presentation_time_date_and_batch_helpers() {
    let bad_plan = cstr("{not-json");

    let tok_list = cstr(r#"ORG:Acme, repo:"Release notes, v2" org:acme"#);
    // SAFETY: Valid C string.
    let (ok, tok_list_json, _) =
        take_json(unsafe { forgecue_parse_filter_token_list(tok_list.as_ptr()) });
    assert!(ok);
    let parsed_toks: Vec<String> =
        serde_json::from_str(&tok_list_json.expect("toks")).expect("json");
    assert_eq!(parsed_toks, vec!["org:Acme", r#"repo:"Release notes, v2""#]);
    // SAFETY: NULL handled safely.
    assert!(!take_json(unsafe { forgecue_parse_filter_token_list(ptr::null()) }).0);

    let (ok, rel_json, _) = take_json(forgecue_classify_relative_time(1_000_000, 1_300_000, -1));
    assert!(ok);
    let rel: Value = serde_json::from_str(&rel_json.expect("rel")).expect("json");
    assert_eq!(rel["bucket"], "minutes");
    assert_eq!(rel["count"], 5);
    let (ok, cal_json, _) = take_json(forgecue_classify_relative_time(
        1_780_000_000_000,
        1_781_000_000_000,
        7,
    ));
    assert!(ok);
    let cal: Value = serde_json::from_str(&cal_json.expect("cal")).expect("json");
    assert_eq!(cal["bucket"], "calendar_date");

    let d1 = cstr("2026-06-19");
    let today = cstr("2026-06-20");
    // SAFETY: Valid C strings.
    let (ok, dg_json, _) =
        take_json(unsafe { forgecue_classify_date_group(d1.as_ptr(), today.as_ptr()) });
    assert!(ok);
    let dg: Value = serde_json::from_str(&dg_json.expect("dg")).expect("json");
    assert_eq!(dg["bucket"], "yesterday");
    let bad_date = cstr("not-a-date");
    // SAFETY: Valid C strings.
    let (ok, null_dg, _) =
        take_json(unsafe { forgecue_classify_date_group(bad_date.as_ptr(), today.as_ptr()) });
    assert!(ok);
    assert_eq!(null_dg.expect("null"), "null");
    // SAFETY: NULL handled safely.
    assert!(!take_json(unsafe { forgecue_classify_date_group(ptr::null(), today.as_ptr()) }).0);

    let batch_items = cstr(
        r#"[{"accountId":"gotify:1","eligibility":{"canMarkRead":true,"canMarkDone":true,"isDestructiveDone":true,"isSafeForAutoDone":false,"doneSemantics":"delete_remote","canResolve":false,"canUnsubscribe":false}}]"#,
    );
    // SAFETY: Valid C string.
    let (ok, batch_json, _) =
        take_json(unsafe { forgecue_classify_batch_done(batch_items.as_ptr()) });
    assert!(ok);
    let batch: Value = serde_json::from_str(&batch_json.expect("batch")).expect("json");
    assert_eq!(batch["eligibleCount"], 1);
    assert_eq!(batch["destructiveCount"], 1);
    assert_eq!(batch["dominantSemantics"], "delete_remote");
    assert_eq!(batch["requiresConfirmation"], true);
    // SAFETY: NULL -> empty summary.
    assert!(take_json(unsafe { forgecue_classify_batch_done(ptr::null()) }).0);
    // SAFETY: Valid C string with invalid JSON -> structured error.
    assert!(!take_json(unsafe { forgecue_classify_batch_done(bad_plan.as_ptr()) }).0);
}

#[test]
fn surface_presentation_host_color_tone_and_cancel_tokens() {
    let host_yes = cstr("127.0.0.1:8080");
    let host_no = cstr("octocat");
    // SAFETY: Valid C strings / NULL.
    unsafe {
        assert_eq!(forgecue_is_network_host_label(host_yes.as_ptr()), 1);
        assert_eq!(forgecue_is_network_host_label(host_no.as_ptr()), 0);
        assert_eq!(forgecue_is_network_host_label(ptr::null()), 0);

        let idx = forgecue_avatar_palette_index(host_no.as_ptr(), 12);
        assert!(idx < 12);
        assert_eq!(forgecue_avatar_palette_index(host_no.as_ptr(), 0), 0);
        assert_eq!(forgecue_avatar_palette_index(ptr::null(), 12), 0);
    }

    let hex = cstr("#112233");
    let bad_hex = cstr("zzzzzz");
    // SAFETY: Valid C strings / NULL.
    let (ok, rgb_json, _) = take_json(unsafe { forgecue_wcag_adjusted_label_rgb(hex.as_ptr(), 1) });
    assert!(ok);
    let rgb: Value = serde_json::from_str(&rgb_json.expect("rgb")).expect("json");
    assert!(rgb["r"].is_u64() && rgb["g"].is_u64() && rgb["b"].is_u64());
    // SAFETY: Valid invalid hex returns JSON null.
    let (ok, null_rgb, _) =
        take_json(unsafe { forgecue_wcag_adjusted_label_rgb(bad_hex.as_ptr(), 0) });
    assert!(ok);
    assert_eq!(null_rgb.expect("null"), "null");
    // SAFETY: NULL handled safely.
    assert!(!take_json(unsafe { forgecue_wcag_adjusted_label_rgb(ptr::null(), 1) }).0);

    let k_state = cstr("subject_state");
    let v_open = cstr("open");
    let st_alert = cstr("Alert");
    let k_urg = cstr("urgency");
    let v_urg = cstr("urgent");
    let k_chk = cstr("check_status");
    let v_chk = cstr("success");
    let k_rev = cstr("review_decision");
    let v_rev = cstr("changes_requested");
    let k_bad = cstr("bogus_kind");
    // SAFETY: Valid C strings / NULL.
    unsafe {
        assert_eq!(
            take_json(forgecue_semantic_tone(
                k_state.as_ptr(),
                v_open.as_ptr(),
                st_alert.as_ptr()
            ))
            .1
            .expect("tone"),
            r#""critical""#
        );
        assert_eq!(
            take_json(forgecue_semantic_tone(
                k_urg.as_ptr(),
                v_urg.as_ptr(),
                ptr::null()
            ))
            .1
            .expect("tone"),
            r#""critical""#
        );
        assert_eq!(
            take_json(forgecue_semantic_tone(
                k_chk.as_ptr(),
                v_chk.as_ptr(),
                ptr::null()
            ))
            .1
            .expect("tone"),
            r#""positive""#
        );
        assert_eq!(
            take_json(forgecue_semantic_tone(
                k_rev.as_ptr(),
                v_rev.as_ptr(),
                ptr::null()
            ))
            .1
            .expect("tone"),
            r#""critical""#
        );
        assert!(
            !take_json(forgecue_semantic_tone(
                k_bad.as_ptr(),
                v_urg.as_ptr(),
                ptr::null()
            ))
            .0
        );
        assert!(
            !take_json(forgecue_semantic_tone(
                ptr::null(),
                ptr::null(),
                ptr::null()
            ))
            .0
        );
    }

    let tok = forgecue_cancel_token_new();
    assert!(!tok.is_null());
    // SAFETY: Valid token handle and NULL safety checks.
    unsafe {
        assert_eq!(forgecue_cancel_token_is_cancelled(tok), 0);
        forgecue_cancel_token_cancel(tok);
        assert_eq!(forgecue_cancel_token_is_cancelled(tok), 1);
        forgecue_cancel_token_free(tok);
        assert_eq!(forgecue_cancel_token_is_cancelled(ptr::null()), 0);
        forgecue_cancel_token_cancel(ptr::null());
        forgecue_cancel_token_free(ptr::null_mut());
    }
}

/* ---- 3. Full End-to-End Account, Device Flow, Query, Notification & Action Surface ---- */

#[test]
fn surface_accounts_device_flow_queries_and_actions() {
    let server = MockForgeServer::start();
    let engine = new_mock_engine(&server);

    exercise_lifecycle_and_subscription(engine);
    let (gh_id, feed_id) = enroll_and_manage_accounts(engine, &server);
    exercise_sync_queries_and_actions(engine, &gh_id);
    exercise_device_flow_and_cli_symbols(engine);

    let feed_id_c = cstr(&feed_id);
    let (ok, removed_json, err) = call_async(|cb, ud| {
        // SAFETY: Valid engine and C string.
        unsafe { forgecue_engine_remove_account(engine, feed_id_c.as_ptr(), cb, ud) };
    });
    assert!(ok, "remove_account failed: {err:?}");
    assert_eq!(removed_json.expect("removed"), "true");

    let (ok, _, err) = call_async(|cb, ud| {
        // SAFETY: Valid engine and callback.
        unsafe { forgecue_engine_full_reset(engine, cb, ud) };
    });
    assert!(ok, "full_reset failed: {err:?}");

    let (ok, _, err) = call_async(|cb, ud| {
        // SAFETY: Valid engine and callback.
        unsafe { forgecue_engine_shutdown(engine, cb, ud) };
    });
    assert!(ok, "shutdown failed: {err:?}");
    // SAFETY: Releases engine handle.
    unsafe { forgecue_engine_free(engine) };
}

fn exercise_lifecycle_and_subscription(engine: *mut ForgeCueEngine) {
    let (ok, _, err) = call_async(|cb, ud| {
        // SAFETY: Valid engine and callback.
        unsafe { forgecue_engine_start(engine, cb, ud) };
    });
    assert!(ok, "start failed: {err:?}");
    // SAFETY: Valid engine pointer.
    unsafe {
        assert_eq!(forgecue_engine_is_running(engine), 1);
        forgecue_engine_notify_system_sleep(engine);
        forgecue_engine_notify_system_wake(engine);
        forgecue_engine_notify_network_change(engine, 0);
        forgecue_engine_notify_network_change(engine, 1);
    }
    let (ok, _, err) = call_async(|cb, ud| {
        // SAFETY: Valid engine and callback.
        unsafe { forgecue_engine_notify_window_focused(engine, cb, ud) };
    });
    assert!(ok, "notify_window_focused failed: {err:?}");

    let mut sub_err: *mut c_char = ptr::null_mut();
    // SAFETY: Valid engine and out pointer.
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
    assert!(sub_err.is_null());
    // SAFETY: Valid subscription handle.
    assert!(take_json(unsafe { forgecue_subscription_initial_snapshot(sub) }).0);
    // SAFETY: Valid subscription handle.
    unsafe {
        forgecue_subscription_unsubscribe(sub);
        forgecue_subscription_free(sub);
    }
}

fn enroll_and_manage_accounts(
    engine: *mut ForgeCueEngine,
    server: &MockForgeServer,
) -> (String, String) {
    let pat_req = cstr(
        r#"{"forge":"github","hostname":"github.com","token":"ghp_1234567890abcdef1234567890abcdef1234"}"#,
    );
    let (ok, gh_json, err) = call_async(|cb, ud| {
        // SAFETY: Valid engine, request, and callback.
        unsafe { forgecue_engine_add_account_pat(engine, pat_req.as_ptr(), ptr::null(), cb, ud) };
    });
    assert!(ok, "add_account_pat failed: {err:?}");
    let gh_acct: Value = serde_json::from_str(&gh_json.expect("gh")).expect("json");
    let gh_id = gh_acct["id"].as_str().expect("gh id").to_string();
    assert_eq!(gh_acct["displayHandle"], "@octocat");
    assert_eq!(gh_acct["capabilities"]["isDestructiveDone"], false);
    assert_eq!(gh_acct["capabilities"]["isSafeForAutoDone"], true);

    let feed_req = cstr(&format!(
        r#"{{"forge":"feed","hostname":"{}"}}"#,
        server.feed_url()
    ));
    let (ok, feed_json, err) = call_async(|cb, ud| {
        // SAFETY: Valid engine, request, and callback.
        unsafe {
            forgecue_engine_add_account_public(engine, feed_req.as_ptr(), ptr::null(), cb, ud);
        }
    });
    assert!(ok, "add_account_public failed: {err:?}");
    let feed_acct: Value = serde_json::from_str(&feed_json.expect("feed")).expect("json");
    let feed_id = feed_acct["id"].as_str().expect("feed id").to_string();

    // SAFETY: Valid engine pointer.
    let (ok, accts_json, _) = take_json(unsafe { forgecue_engine_list_accounts(engine) });
    assert!(ok);
    let accts: Vec<Value> = serde_json::from_str(&accts_json.expect("accts")).expect("json");
    assert_eq!(accts.len(), 2);

    let gh_id_c = cstr(&gh_id);
    let feed_id_c = cstr(&feed_id);
    // SAFETY: Valid engine and C string.
    let (ok, web_urls_json, _) =
        take_json(unsafe { forgecue_engine_account_web_urls(engine, gh_id_c.as_ptr()) });
    assert!(ok);
    assert!(web_urls_json.expect("urls").contains("github.com"));

    let (ok, _, err) = call_async(|cb, ud| {
        // SAFETY: Valid engine and C string.
        unsafe { forgecue_engine_set_primary_account(engine, feed_id_c.as_ptr(), cb, ud) };
    });
    assert!(ok, "set_primary failed: {err:?}");

    let policy_req = cstr(&format!(
        r#"{{"accountId":"{gh_id}","includeInBadge":false,"notifyOs":true,"minNotifyUrgency":"high"}}"#
    ));
    let (ok, pol_json, err) = call_async(|cb, ud| {
        // SAFETY: Valid engine and request.
        unsafe {
            forgecue_engine_set_account_delivery_policy(engine, policy_req.as_ptr(), cb, ud);
        }
    });
    assert!(ok, "set_delivery_policy failed: {err:?}");
    let pol: Value = serde_json::from_str(&pol_json.expect("pol")).expect("json");
    assert_eq!(pol["includeInBadge"], false);
    assert_eq!(pol["minNotifyUrgency"], "high");

    let (ok, _, err) = call_async(|cb, ud| {
        // SAFETY: Valid engine and C string.
        unsafe { forgecue_engine_reset_account_delivery_policy(engine, gh_id_c.as_ptr(), cb, ud) };
    });
    assert!(ok, "reset_delivery_policy failed: {err:?}");

    let (ok, _, err) = call_async(|cb, ud| {
        // SAFETY: Valid engine and C string.
        unsafe {
            forgecue_engine_refresh_account_metadata(engine, gh_id_c.as_ptr(), ptr::null(), cb, ud);
        }
    });
    assert!(ok, "refresh_account_metadata failed: {err:?}");

    (gh_id, feed_id)
}

fn exercise_sync_queries_and_actions(engine: *mut ForgeCueEngine, gh_id: &str) {
    exercise_sync_and_read_queries(engine, gh_id);
    exercise_notification_mutations(engine, gh_id);
}

fn exercise_sync_and_read_queries(engine: *mut ForgeCueEngine, gh_id: &str) {
    let gh_id_c = cstr(gh_id);
    let n1_c = cstr("notif-1");

    let (ok, _, err) = call_async(|cb, ud| {
        // SAFETY: Valid engine and callback.
        unsafe { forgecue_engine_refresh(engine, 1, ptr::null(), cb, ud) };
    });
    assert!(ok, "refresh failed: {err:?}");

    let (ok, _, err) = call_async(|cb, ud| {
        // SAFETY: Valid engine and C string.
        unsafe {
            forgecue_engine_refresh_account_async(engine, gh_id_c.as_ptr(), 1, ptr::null(), cb, ud);
        }
    });
    assert!(ok, "refresh_account_async failed: {err:?}");

    // SAFETY: Valid engine and C strings.
    let (ok, single_json, _) = take_json(unsafe {
        forgecue_engine_get_notification(engine, gh_id_c.as_ptr(), n1_c.as_ptr())
    });
    assert!(ok);
    let single: Value = serde_json::from_str(&single_json.expect("single")).expect("json");
    assert_eq!(single["id"], "notif-1");
    assert_eq!(single["displayContainerName"], "acme/forgecue");
    assert_eq!(single["eligibility"]["canMarkRead"], true);
    assert_eq!(single["eligibility"]["canMarkDone"], true);
    assert_eq!(single["eligibility"]["doneSemantics"], "archive_inbox");
    assert_eq!(single["stateTone"], "neutral");
    assert!(single["urgencyTone"].is_string());

    let page_q = cstr(r#"{"offset":1,"limit":1,"applyAccountFilter":false}"#);
    // SAFETY: Valid engine and query JSON.
    let (ok, page_json, _) =
        take_json(unsafe { forgecue_engine_query_notifications(engine, page_q.as_ptr()) });
    assert!(ok);
    let paged: Vec<Value> = serde_json::from_str(&page_json.expect("page")).expect("json");
    assert_eq!(paged.len(), 1);

    // SAFETY: Valid engine pointer for read queries.
    unsafe {
        assert!(
            take_json(forgecue_engine_query_grouped_notifications(
                engine,
                ptr::null()
            ))
            .0
        );
        assert!(take_json(forgecue_engine_query_groups(engine, ptr::null())).0);
        assert!(take_json(forgecue_engine_container_summaries(engine)).0);
        assert!(take_json(forgecue_engine_facet_counts(engine)).0);
        assert!(take_json(forgecue_engine_facet_counts_filtered(engine, -1)).0);
        assert!(take_json(forgecue_engine_facet_counts_filtered(engine, 1)).0);
        let (ok, read_only_facets, _) = take_json(forgecue_engine_facet_counts_filtered(engine, 0));
        assert!(ok);
        let ro_val: Value = serde_json::from_str(&read_only_facets.expect("ro")).expect("json");
        assert_eq!(ro_val["reasons"].as_array().expect("arr").len(), 0);
        assert!(take_json(forgecue_engine_snapshot(engine)).0);
        assert!(take_json(forgecue_engine_list_providers(engine)).0);
    }
}

fn exercise_notification_mutations(engine: *mut ForgeCueEngine, gh_id: &str) {
    let gh_id_c = cstr(gh_id);
    let n1_c = cstr("notif-1");
    let n2_c = cstr("notif-2");

    let (ok, resolved_url_json, err) = call_async(|cb, ud| {
        // SAFETY: Valid engine and C strings.
        unsafe {
            forgecue_engine_resolve_notification_url(
                engine,
                gh_id_c.as_ptr(),
                n1_c.as_ptr(),
                1,
                ptr::null(),
                cb,
                ud,
            );
        }
    });
    assert!(ok, "resolve_notification_url failed: {err:?}");
    assert!(resolved_url_json.expect("url").contains("github.com"));

    let (ok, _, err) = call_async(|cb, ud| {
        // SAFETY: Valid engine and C strings.
        unsafe {
            forgecue_engine_open_notification(
                engine,
                gh_id_c.as_ptr(),
                n1_c.as_ptr(),
                ptr::null(),
                cb,
                ud,
            );
        }
    });
    assert!(ok, "open_notification failed: {err:?}");

    let ids_req = cstr(&format!(
        r#"{{"accountId":"{gh_id}","notificationIds":["notif-1"]}}"#
    ));
    let (ok, _, err) = call_async(|cb, ud| {
        // SAFETY: Valid engine and request.
        unsafe { forgecue_engine_mark_as_read(engine, ids_req.as_ptr(), ptr::null(), cb, ud) };
    });
    assert!(ok, "mark_as_read failed: {err:?}");

    let (ok, _, err) = call_async(|cb, ud| {
        // SAFETY: Valid engine and request.
        unsafe { forgecue_engine_mark_as_done(engine, ids_req.as_ptr(), ptr::null(), cb, ud) };
    });
    assert!(ok, "mark_as_done failed: {err:?}");

    let (ok, _, err) = call_async(|cb, ud| {
        // SAFETY: Valid engine and request.
        unsafe {
            forgecue_engine_resolve_notifications(engine, ids_req.as_ptr(), ptr::null(), cb, ud);
        }
    });
    assert!(!ok);
    assert!(err.expect("err").contains("UNSUPPORTED_CAPABILITY"));

    let repo_req = cstr(&format!(
        r#"{{"accountId":"{gh_id}","repositoryFullName":"acme/forgecue","asDone":false}}"#
    ));
    let (ok, _, err) = call_async(|cb, ud| {
        // SAFETY: Valid engine and request.
        unsafe { forgecue_engine_mark_repository(engine, repo_req.as_ptr(), ptr::null(), cb, ud) };
    });
    assert!(ok, "mark_repository failed: {err:?}");

    let (ok, _, err) = call_async(|cb, ud| {
        // SAFETY: Valid engine and C strings.
        unsafe {
            forgecue_engine_unsubscribe(
                engine,
                gh_id_c.as_ptr(),
                n2_c.as_ptr(),
                ptr::null(),
                cb,
                ud,
            );
        }
    });
    assert!(ok, "unsubscribe failed: {err:?}");

    let (ok, _, err) = call_async(|cb, ud| {
        // SAFETY: Valid engine and callback.
        unsafe { forgecue_engine_mark_all(engine, 0, ptr::null(), cb, ud) };
    });
    assert!(ok, "mark_all failed: {err:?}");
}

fn exercise_device_flow_and_cli_symbols(engine: *mut ForgeCueEngine) {
    let df_req =
        cstr(r#"{"hostname":"github.com","clientId":"Ov23liTestClientId1","fullScopes":false}"#);
    let df_latch = DeviceFlowLatch::new();
    // SAFETY: Valid engine, request, and latch.
    unsafe {
        forgecue_engine_start_github_device_flow(
            engine,
            df_req.as_ptr(),
            ptr::null(),
            Some(device_flow_cb),
            Arc::into_raw(Arc::clone(&df_latch)).cast_mut().cast(),
        );
    }
    let (ok, session, info_json, err) = df_latch.wait();
    assert!(ok, "start_github_device_flow failed: {err:?}");
    assert!(!session.is_null());
    assert!(info_json.expect("info").contains("WXYZ-5678"));

    // SAFETY: Valid session handle.
    let (ok, s_info, _) = take_json(unsafe { forgecue_device_flow_session_info(session) });
    assert!(ok);
    assert!(s_info.expect("s_info").contains("WXYZ-5678"));

    let (ok, poll1_json, err) = call_async(|cb, ud| {
        // SAFETY: Valid engine and live session.
        unsafe { forgecue_engine_poll_github_device_flow(engine, session, 0, ptr::null(), cb, ud) };
    });
    assert!(ok, "poll 1 failed: {err:?}");
    let poll1: Value = serde_json::from_str(&poll1_json.expect("poll1")).expect("json");
    assert_eq!(poll1["authorized"], false);

    let (ok, poll2_json, err) = call_async(|cb, ud| {
        // SAFETY: Valid engine and live session.
        unsafe { forgecue_engine_poll_github_device_flow(engine, session, 0, ptr::null(), cb, ud) };
    });
    assert!(ok, "poll 2 failed: {err:?}");
    let poll2: Value = serde_json::from_str(&poll2_json.expect("poll2")).expect("json");
    assert_eq!(poll2["authorized"], true);
    assert_eq!(poll2["account"]["login"], "octocat");

    // SAFETY: Releases device flow session handle.
    unsafe { forgecue_device_flow_session_free(session) };

    let cancelled = forgecue_cancel_token_new();
    let host = cstr("github.com");
    // SAFETY: Valid cancel token.
    unsafe { forgecue_cancel_token_cancel(cancelled) };
    let (ok, _, _) = call_async(|cb, ud| {
        // SAFETY: Valid engine, host, cancel token, and callback.
        unsafe {
            forgecue_engine_discover_github_cli_accounts(engine, host.as_ptr(), cancelled, cb, ud);
        }
    });
    assert!(!ok);
    // SAFETY: Releases cancel token.
    unsafe { forgecue_cancel_token_free(cancelled) };

    let bad_cli = cstr(r#"{"hostname":"github.com","identityKind":"bogus"}"#);
    let (ok, _, err) = call_async(|cb, ud| {
        // SAFETY: Valid engine, request, and callback.
        unsafe {
            forgecue_engine_add_account_github_cli(engine, bad_cli.as_ptr(), ptr::null(), cb, ud);
        }
    });
    assert!(!ok);
    assert!(err.expect("err").contains("invalid_input"));
}

/* ---- 4. Full Configuration Surface (Sync + Async + Schema + Patch + Import + Resets) ---- */

#[test]
fn surface_configuration_sync_async_schema_patch_import_and_resets() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let cfg_path = tmp.path().join("config.json");
    let gitify_path = tmp.path().join("gitify.json");
    std::fs::write(
        &gitify_path,
        r#"{"settings":{"participating":true,"playSound":false}}"#,
    )
    .expect("write");

    let cfg_init = cstr(&format!(
        r#"{{"storageDir":{},"configPath":{},"inMemoryStorage":true,"inMemoryCredentials":true,"enableBackgroundScheduler":false}}"#,
        serde_json::to_string(&tmp.path().display().to_string()).expect("json"),
        serde_json::to_string(&cfg_path.display().to_string()).expect("json"),
    ));
    let mut err_ptr: *mut c_char = ptr::null_mut();
    // SAFETY: Valid C string and out pointer.
    let engine = unsafe { forgecue_engine_new(cfg_init.as_ptr(), &raw mut err_ptr) };
    assert!(!engine.is_null());
    assert!(err_ptr.is_null());

    exercise_config_reads(engine);
    exercise_config_writes_and_resets(engine, &gitify_path);

    // SAFETY: Releases engine handle.
    unsafe { forgecue_engine_free(engine) };
}

fn exercise_config_reads(engine: *mut ForgeCueEngine) {
    // SAFETY: Valid engine pointer.
    let (ok, path_json, _) = take_json(unsafe { forgecue_engine_config_path(engine) });
    assert!(ok);
    assert!(path_json.expect("path").contains("config.json"));

    // SAFETY: Valid engine pointer (before first save, file does not yet exist on disk).
    let (ok, check_before, _) = take_json(unsafe { forgecue_engine_config_check(engine) });
    assert!(ok);
    assert!(
        check_before
            .expect("check")
            .contains(r#""error":"missing""#)
    );

    // SAFETY: Valid engine pointer.
    let (ok, schema_json, _) = take_json(unsafe { forgecue_engine_config_schema_json(engine) });
    assert!(ok);
    let schema: Value = serde_json::from_str(&schema_json.expect("schema")).expect("json");
    assert!(schema["properties"]["schemaVersion"].is_object());

    // SAFETY: Valid engine pointer.
    let (ok, filters_json, _) = take_json(unsafe { forgecue_engine_local_account_filters(engine) });
    assert!(ok);
    assert_eq!(filters_json.expect("filters"), "[]");

    let raw_tok = cstr("ORG:ForgeCue");
    // SAFETY: Valid engine and C string.
    let (ok, tok_json, _) =
        take_json(unsafe { forgecue_engine_validate_search_token(engine, raw_tok.as_ptr()) });
    assert!(ok);
    assert_eq!(tok_json.expect("tok"), r#""org:ForgeCue""#);
}

fn exercise_config_writes_and_resets(engine: *mut ForgeCueEngine, gitify_path: &std::path::Path) {
    // SAFETY: Valid engine pointer.
    let (ok, cur_cfg, _) = take_json(unsafe { forgecue_engine_get_config(engine) });
    assert!(ok);
    let mut cfg_val: Value = serde_json::from_str(&cur_cfg.expect("cfg")).expect("json");
    cfg_val["settings"]["participating"] = Value::Bool(true);
    let upd_c = cstr(&cfg_val.to_string());

    // SAFETY: Valid engine and JSON.
    let (ok, saved_sync, _) =
        take_json(unsafe { forgecue_engine_update_config(engine, upd_c.as_ptr()) });
    assert!(ok);
    assert!(
        saved_sync
            .expect("saved")
            .contains(r#""participating":true"#)
    );

    // SAFETY: Valid engine pointer (after save, file exists and validates cleanly).
    let (ok, check_after, _) = take_json(unsafe { forgecue_engine_config_check(engine) });
    assert!(ok);
    assert!(check_after.expect("check").contains(r#""valid":true"#));

    let patch_sync = cstr(r#"{"settings":{"participating":false}}"#);
    // SAFETY: Valid engine and JSON.
    let (ok, patched_sync, _) =
        take_json(unsafe { forgecue_engine_patch_config_json(engine, patch_sync.as_ptr()) });
    assert!(ok);
    assert!(
        patched_sync
            .expect("patched")
            .contains(r#""participating":false"#)
    );

    let (ok, async_updated, err) = call_async(|cb, ud| {
        // SAFETY: Valid engine and JSON.
        unsafe { forgecue_engine_update_config_json_async(engine, upd_c.as_ptr(), cb, ud) };
    });
    assert!(ok, "update_config_json_async failed: {err:?}");
    assert!(
        async_updated
            .expect("async_updated")
            .contains(r#""participating":true"#)
    );

    let (ok, async_merged, err) = call_async(|cb, ud| {
        // SAFETY: Valid engine and JSON.
        unsafe { forgecue_engine_patch_config_json_async(engine, patch_sync.as_ptr(), cb, ud) };
    });
    assert!(ok, "patch_config_json_async failed: {err:?}");
    assert!(
        async_merged
            .expect("async_merged")
            .contains(r#""participating":false"#)
    );

    // SAFETY: Valid engine pointer.
    assert!(take_json(unsafe { forgecue_engine_reload_config(engine) }).0);

    let ids = cstr(r#"["github:github.com:1:pat"]"#);
    let (ok, _, err) = call_async(|cb, ud| {
        // SAFETY: Valid engine and JSON.
        unsafe { forgecue_engine_set_local_account_filters(engine, ids.as_ptr(), cb, ud) };
    });
    assert!(ok, "set_local_account_filters failed: {err:?}");

    let gp_c = cstr(&gitify_path.display().to_string());
    // SAFETY: Valid engine and path.
    assert!(take_json(unsafe { forgecue_engine_import_gitify_config(engine, gp_c.as_ptr()) }).0);
    // SAFETY: Valid engine pointer.
    assert!(take_json(unsafe { forgecue_engine_reset_settings(engine) }).0);
    // SAFETY: Valid engine pointer.
    assert!(take_json(unsafe { forgecue_engine_reset_config_file(engine) }).0);

    // 4 new non-blocking async configuration endpoints
    let (ok, _, err) = call_async(|cb, ud| {
        // SAFETY: Valid engine and callback.
        unsafe { forgecue_engine_reload_config_async(engine, cb, ud) };
    });
    assert!(ok, "reload_config_async failed: {err:?}");

    let (ok, _, err) = call_async(|cb, ud| {
        // SAFETY: Valid engine, path, and callback.
        unsafe { forgecue_engine_import_gitify_config_async(engine, gp_c.as_ptr(), cb, ud) };
    });
    assert!(ok, "import_gitify_config_async failed: {err:?}");

    let (ok, _, err) = call_async(|cb, ud| {
        // SAFETY: Valid engine and callback.
        unsafe { forgecue_engine_reset_settings_async(engine, cb, ud) };
    });
    assert!(ok, "reset_settings_async failed: {err:?}");

    let (ok, _, err) = call_async(|cb, ud| {
        // SAFETY: Valid engine and callback.
        unsafe { forgecue_engine_reset_config_file_async(engine, cb, ud) };
    });
    assert!(ok, "reset_config_file_async failed: {err:?}");
}

/* ---- 5. Panic-Free NULL & Invalid-JSON Guard Coverage Across Remaining Entrypoints ---- */

#[test]
fn surface_null_and_invalid_json_guards_never_panic() {
    let bad = cstr("{invalid");
    verify_null_sync_guards(&bad);
    verify_null_async_account_guards(&bad);
    verify_null_async_notification_guards(&bad);
}

fn verify_null_sync_guards(bad: &CString) {
    // SAFETY: Every C-ABI entrypoint explicitly guards NULL and invalid JSON without panicking.
    unsafe {
        let mut err_ptr: *mut c_char = ptr::null_mut();
        assert!(forgecue_engine_new(bad.as_ptr(), &raw mut err_ptr).is_null());
        assert!(!err_ptr.is_null());
        forgecue_string_free(err_ptr);

        assert!(
            forgecue_engine_subscribe(
                ptr::null(),
                None,
                None,
                None,
                None,
                ptr::null_mut(),
                ptr::null_mut()
            )
            .is_null()
        );
        assert!(!take_json(forgecue_subscription_initial_snapshot(ptr::null())).0);
        forgecue_subscription_unsubscribe(ptr::null());
        forgecue_engine_notify_system_sleep(ptr::null());
        forgecue_engine_notify_system_wake(ptr::null());
        forgecue_engine_notify_network_change(ptr::null(), 1);

        let sync_failures = [
            forgecue_engine_list_providers(ptr::null()),
            forgecue_engine_list_accounts(ptr::null()),
            forgecue_engine_account_web_urls(ptr::null(), ptr::null()),
            forgecue_engine_get_notification(ptr::null(), ptr::null(), ptr::null()),
            forgecue_engine_query_notifications(ptr::null(), bad.as_ptr()),
            forgecue_engine_query_grouped_notifications(ptr::null(), bad.as_ptr()),
            forgecue_engine_query_groups(ptr::null(), bad.as_ptr()),
            forgecue_engine_container_summaries(ptr::null()),
            forgecue_engine_facet_counts(ptr::null()),
            forgecue_engine_facet_counts_filtered(ptr::null(), 1),
            forgecue_engine_get_config(ptr::null()),
            forgecue_engine_update_config(ptr::null(), ptr::null()),
            forgecue_engine_patch_config_json(ptr::null(), ptr::null()),
            forgecue_engine_reload_config(ptr::null()),
            forgecue_engine_config_path(ptr::null()),
            forgecue_engine_config_check(ptr::null()),
            forgecue_engine_config_schema_json(ptr::null()),
            forgecue_engine_local_account_filters(ptr::null()),
            forgecue_engine_validate_search_token(ptr::null(), ptr::null()),
            forgecue_engine_import_gitify_config(ptr::null(), ptr::null()),
            forgecue_engine_reset_settings(ptr::null()),
            forgecue_engine_reset_config_file(ptr::null()),
            forgecue_device_flow_session_info(ptr::null()),
        ];
        for res in sync_failures {
            assert!(!take_json(res).0);
        }
    }
}

fn verify_null_async_account_guards(bad: &CString) {
    let calls: [fn(&CString, ForgeCueAsyncCallback, *mut c_void); 13] = [
        |_, cb, ud| {
            // SAFETY: NULL engine handled safely.
            unsafe { forgecue_engine_start(ptr::null(), cb, ud) };
        },
        |_, cb, ud| {
            // SAFETY: NULL engine handled safely.
            unsafe { forgecue_engine_shutdown(ptr::null(), cb, ud) };
        },
        |_, cb, ud| {
            // SAFETY: NULL engine handled safely.
            unsafe { forgecue_engine_notify_window_focused(ptr::null(), cb, ud) };
        },
        |b, cb, ud| {
            // SAFETY: NULL engine and invalid JSON handled safely.
            unsafe {
                forgecue_engine_add_account_pat(ptr::null(), b.as_ptr(), ptr::null(), cb, ud);
            }
        },
        |b, cb, ud| {
            // SAFETY: NULL engine and invalid JSON handled safely.
            unsafe {
                forgecue_engine_add_account_public(ptr::null(), b.as_ptr(), ptr::null(), cb, ud);
            }
        },
        |_, cb, ud| {
            // SAFETY: NULL engine and session handled safely.
            unsafe {
                forgecue_engine_poll_github_device_flow(
                    ptr::null(),
                    ptr::null(),
                    0,
                    ptr::null(),
                    cb,
                    ud,
                );
            }
        },
        |_, cb, ud| {
            // SAFETY: NULL pointers handled safely.
            unsafe {
                forgecue_engine_discover_github_cli_accounts(
                    ptr::null(),
                    ptr::null(),
                    ptr::null(),
                    cb,
                    ud,
                );
            }
        },
        |b, cb, ud| {
            // SAFETY: NULL engine and invalid JSON handled safely.
            unsafe {
                forgecue_engine_add_account_github_cli(
                    ptr::null(),
                    b.as_ptr(),
                    ptr::null(),
                    cb,
                    ud,
                );
            }
        },
        |_, cb, ud| {
            // SAFETY: NULL pointers handled safely.
            unsafe { forgecue_engine_remove_account(ptr::null(), ptr::null(), cb, ud) };
        },
        |_, cb, ud| {
            // SAFETY: NULL pointers handled safely.
            unsafe { forgecue_engine_set_primary_account(ptr::null(), ptr::null(), cb, ud) };
        },
        |b, cb, ud| {
            // SAFETY: NULL engine and invalid JSON handled safely.
            unsafe {
                forgecue_engine_set_account_delivery_policy(ptr::null(), b.as_ptr(), cb, ud);
            }
        },
        |_, cb, ud| {
            // SAFETY: NULL pointers handled safely.
            unsafe {
                forgecue_engine_reset_account_delivery_policy(ptr::null(), ptr::null(), cb, ud);
            }
        },
        |_, cb, ud| {
            // SAFETY: NULL pointers handled safely.
            unsafe {
                forgecue_engine_refresh_account_metadata(
                    ptr::null(),
                    ptr::null(),
                    ptr::null(),
                    cb,
                    ud,
                );
            }
        },
    ];
    for f in calls {
        assert!(!call_async(|cb, ud| f(bad, cb, ud)).0);
    }

    let df_latch = DeviceFlowLatch::new();
    // SAFETY: NULL engine handled safely.
    unsafe {
        forgecue_engine_start_github_device_flow(
            ptr::null(),
            bad.as_ptr(),
            ptr::null(),
            Some(device_flow_cb),
            Arc::into_raw(Arc::clone(&df_latch)).cast_mut().cast(),
        );
    }
    let (ok, sess, _, err) = df_latch.wait();
    assert!(!ok);
    assert!(sess.is_null());
    assert!(err.expect("err").contains("invalid_input"));
}

fn verify_null_async_notification_guards(bad: &CString) {
    let calls: [fn(&CString, ForgeCueAsyncCallback, *mut c_void); 18] = [
        |_, cb, ud| {
            // SAFETY: NULL engine handled safely.
            unsafe { forgecue_engine_refresh(ptr::null(), 0, ptr::null(), cb, ud) };
        },
        |_, cb, ud| {
            // SAFETY: NULL pointers handled safely.
            unsafe {
                forgecue_engine_refresh_account_async(
                    ptr::null(),
                    ptr::null(),
                    0,
                    ptr::null(),
                    cb,
                    ud,
                );
            }
        },
        |b, cb, ud| {
            // SAFETY: NULL engine and invalid JSON handled safely.
            unsafe { forgecue_engine_mark_as_read(ptr::null(), b.as_ptr(), ptr::null(), cb, ud) };
        },
        |b, cb, ud| {
            // SAFETY: NULL engine and invalid JSON handled safely.
            unsafe { forgecue_engine_mark_as_done(ptr::null(), b.as_ptr(), ptr::null(), cb, ud) };
        },
        |b, cb, ud| {
            // SAFETY: NULL engine and invalid JSON handled safely.
            unsafe {
                forgecue_engine_resolve_notifications(ptr::null(), b.as_ptr(), ptr::null(), cb, ud);
            }
        },
        |b, cb, ud| {
            // SAFETY: NULL engine and invalid JSON handled safely.
            unsafe {
                forgecue_engine_mark_repository(ptr::null(), b.as_ptr(), ptr::null(), cb, ud);
            }
        },
        |_, cb, ud| {
            // SAFETY: NULL engine handled safely.
            unsafe { forgecue_engine_mark_all(ptr::null(), 0, ptr::null(), cb, ud) };
        },
        |_, cb, ud| {
            // SAFETY: NULL pointers handled safely.
            unsafe {
                forgecue_engine_unsubscribe(
                    ptr::null(),
                    ptr::null(),
                    ptr::null(),
                    ptr::null(),
                    cb,
                    ud,
                );
            }
        },
        |_, cb, ud| {
            // SAFETY: NULL pointers handled safely.
            unsafe {
                forgecue_engine_resolve_notification_url(
                    ptr::null(),
                    ptr::null(),
                    ptr::null(),
                    0,
                    ptr::null(),
                    cb,
                    ud,
                );
            }
        },
        |_, cb, ud| {
            // SAFETY: NULL pointers handled safely.
            unsafe {
                forgecue_engine_open_notification(
                    ptr::null(),
                    ptr::null(),
                    ptr::null(),
                    ptr::null(),
                    cb,
                    ud,
                );
            }
        },
        |b, cb, ud| {
            // SAFETY: NULL engine and invalid JSON handled safely.
            unsafe { forgecue_engine_set_local_account_filters(ptr::null(), b.as_ptr(), cb, ud) };
        },
        |_, cb, ud| {
            // SAFETY: NULL pointers handled safely.
            unsafe { forgecue_engine_update_config_json_async(ptr::null(), ptr::null(), cb, ud) };
        },
        |_, cb, ud| {
            // SAFETY: NULL pointers handled safely.
            unsafe { forgecue_engine_patch_config_json_async(ptr::null(), ptr::null(), cb, ud) };
        },
        |_, cb, ud| {
            // SAFETY: NULL engine handled safely.
            unsafe { forgecue_engine_reload_config_async(ptr::null(), cb, ud) };
        },
        |_, cb, ud| {
            // SAFETY: NULL pointers handled safely.
            unsafe {
                forgecue_engine_import_gitify_config_async(ptr::null(), ptr::null(), cb, ud);
            }
        },
        |_, cb, ud| {
            // SAFETY: NULL engine handled safely.
            unsafe { forgecue_engine_reset_settings_async(ptr::null(), cb, ud) };
        },
        |_, cb, ud| {
            // SAFETY: NULL engine handled safely.
            unsafe { forgecue_engine_reset_config_file_async(ptr::null(), cb, ud) };
        },
        |_, cb, ud| {
            // SAFETY: NULL engine handled safely.
            unsafe { forgecue_engine_full_reset(ptr::null(), cb, ud) };
        },
    ];
    for f in calls {
        assert!(!call_async(|cb, ud| f(bad, cb, ud)).0);
    }
}
