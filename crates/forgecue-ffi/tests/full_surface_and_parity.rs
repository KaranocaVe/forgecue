//! Full `FfiEngine` surface tests + direct cross-layer FFI ↔ C-ABI contract parity verification.

#![allow(unsafe_code)]
#![allow(clippy::expect_used)]
#![deny(clippy::panic)]
#![deny(clippy::undocumented_unsafe_blocks)]

use std::collections::HashMap;
use std::ffi::{CStr, CString, c_char, c_void};
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener};
use std::ptr;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

use forgecue::{
    AccountId, ActionFailure, ConfigStatus, ErrorInfo, ErrorKind, ForgeKind, InboxStatus,
    Notification, NotificationActionKind, NotificationReason, ReactionContent, ReactionGroup,
    Repository, RepositoryOwner, StateEvent, Subject, SubjectType, Url, UserType, Utc,
};
use forgecue_bridge::{BRIDGE_CONTRACT_VERSION, map_state_event};
use forgecue_cabi::{
    ForgeCueAsyncCallback, ForgeCueJsonResult, forgecue_avatar_palette_index,
    forgecue_cabi_contract_version, forgecue_classify_batch_done, forgecue_classify_date_group,
    forgecue_classify_relative_time, forgecue_engine_add_account_pat,
    forgecue_engine_facet_counts_filtered, forgecue_engine_free, forgecue_engine_get_notification,
    forgecue_engine_list_providers, forgecue_engine_new, forgecue_engine_refresh,
    forgecue_engine_shutdown, forgecue_engine_snapshot, forgecue_engine_start,
    forgecue_is_network_host_label, forgecue_json_result_free, forgecue_parse_filter_token_list,
    forgecue_plan_notification_delivery, forgecue_plural_category, forgecue_resolve_language,
    forgecue_semantic_tone, forgecue_supported_languages, forgecue_validate_shortcut,
    forgecue_wcag_adjusted_label_rgb,
};
use forgecue_ffi::{
    FfiActionEligibility, FfiBatchDoneItem, FfiCancelToken, FfiEngine, FfiEngineConfig, FfiError,
    FfiNotificationKey, FfiQueryParams, FfiStateEvent, ffi_avatar_palette_index,
    ffi_classify_batch_done, ffi_classify_date_group, ffi_classify_relative_time,
    ffi_contract_version, ffi_is_network_host_label, ffi_parse_filter_token_list,
    ffi_plan_notification_delivery, ffi_plural_category, ffi_semantic_tone_for_check_status,
    ffi_semantic_tone_for_review_decision, ffi_semantic_tone_for_subject_state,
    ffi_semantic_tone_for_urgency, ffi_validate_shortcut, ffi_wcag_adjusted_label_rgb,
    resolve_language, supported_languages,
};
use serde_json::Value;

type CallbackOutcome = (bool, Option<String>, Option<String>);

/* ---- Deterministic Loopback Mock Server ---- */

struct MockServer {
    addr: SocketAddr,
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl MockServer {
    fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
        let addr = listener.local_addr().expect("local addr");
        listener.set_nonblocking(true).expect("nonblocking");
        let stop = Arc::new(AtomicBool::new(false));
        let stop_srv = Arc::clone(&stop);
        let polls = Arc::new(AtomicUsize::new(0));

        let handle = std::thread::spawn(move || {
            while !stop_srv.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        let _ = stream.set_nonblocking(false);
                        let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
                        let mut buf = [0u8; 4096];
                        let n = stream.read(&mut buf).unwrap_or(0);
                        let req = String::from_utf8_lossy(&buf[..n]);
                        let first = req.lines().next().unwrap_or("");
                        let mut parts = first.split_whitespace();
                        let method = parts.next().unwrap_or("GET");
                        let path = parts.next().unwrap_or("/");
                        let (status, ct, body) = mock_route(method, path, &polls);
                        let extra = if path == "/user" {
                            "X-OAuth-Scopes: notifications, read:user\r\n"
                        } else {
                            ""
                        };
                        let resp = format!(
                            "HTTP/1.1 {status}\r\nContent-Type: {ct}\r\n{extra}Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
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

impl Drop for MockServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

fn mock_route(
    method: &str,
    path: &str,
    polls: &AtomicUsize,
) -> (&'static str, &'static str, String) {
    let clean = path.split('?').next().unwrap_or(path);
    match (method, clean) {
        ("GET", "/user") => (
            "200 OK",
            "application/json",
            r#"{"id":42,"login":"parity-user","name":"Parity Tester"}"#.to_string(),
        ),
        ("GET", "/notifications") => (
            "200 OK",
            "application/json",
            r#"[
              {
                "id": "p-1",
                "unread": true,
                "reason": "mention",
                "updated_at": "2026-12-28T12:00:00Z",
                "subject": {
                  "title": "Unify bridge layer",
                  "url": null,
                  "latest_comment_url": null,
                  "type": "PullRequest"
                },
                "repository": {
                  "id": 7,
                  "name": "forgecue",
                  "full_name": "acme/forgecue",
                  "html_url": "https://github.com/acme/forgecue",
                  "owner": { "login": "acme", "type": "Organization" }
                }
              },
              {
                "id": "p-2",
                "unread": true,
                "reason": "assign",
                "updated_at": "2026-12-28T11:00:00Z",
                "subject": {
                  "title": "Add parity tests",
                  "url": null,
                  "latest_comment_url": null,
                  "type": "Issue"
                },
                "repository": {
                  "id": 7,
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
            r#"{"device_code":"dev_ffi_secret","user_code":"FFI-9999","verification_uri":"https://github.com/login/device","expires_in":900,"interval":1}"#.to_string(),
        ),
        ("POST", "/login/oauth/access_token") => {
            let n = polls.fetch_add(1, Ordering::SeqCst);
            if n == 0 {
                (
                    "200 OK",
                    "application/json",
                    r#"{"error":"authorization_pending"}"#.to_string(),
                )
            } else {
                (
                    "200 OK",
                    "application/json",
                    r#"{"access_token":"gho_ffideviceflowtoken1234567890","token_type":"bearer","scope":"notifications"}"#.to_string(),
                )
            }
        }
        ("GET", "/feed.xml") => (
            "200 OK",
            "application/atom+xml",
            r#"<?xml version="1.0" encoding="utf-8"?>
<feed xmlns="http://www.w3.org/2005/Atom">
  <id>tag:example.org,2026:ffi-surface-feed</id>
  <title>FFI Feed</title>
  <updated>2026-12-28T12:00:00Z</updated>
  <entry>
    <id>tag:example.org,2026:ffi-entry-1</id>
    <title>FFI Atom Entry</title>
    <updated>2026-12-28T12:00:00Z</updated>
    <link href="https://example.org/ffi/1"/>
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

/* ---- C-ABI Helpers for Parity Comparison ---- */

struct CabiLatch {
    done: Mutex<Option<CallbackOutcome>>,
    cv: Condvar,
}

impl CabiLatch {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            done: Mutex::new(None),
            cv: Condvar::new(),
        })
    }

    fn wait(&self) -> CallbackOutcome {
        let mut g = self.done.lock().expect("lock");
        while g.is_none() {
            let (next, res) = self
                .cv
                .wait_timeout(g, Duration::from_secs(10))
                .expect("wait");
            g = next;
            assert!(!res.timed_out(), "cabi callback timed out");
        }
        g.take().expect("result")
    }
}

unsafe extern "C" fn cabi_cb(ud: *mut c_void, ok: i32, data: *const c_char, err: *const c_char) {
    // SAFETY: `ud` is a raw `Arc<CabiLatch>` allocated by `cabi_async`.
    let latch = unsafe { Arc::from_raw(ud.cast::<CabiLatch>()) };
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

fn cabi_async<F>(f: F) -> CallbackOutcome
where
    F: FnOnce(ForgeCueAsyncCallback, *mut c_void),
{
    let l = CabiLatch::new();
    f(
        Some(cabi_cb),
        Arc::into_raw(Arc::clone(&l)).cast_mut().cast(),
    );
    l.wait()
}

fn cabi_take(res: ForgeCueJsonResult) -> CallbackOutcome {
    let ok = res.ok == 1;
    let d = (!res.data.is_null()).then(|| {
        // SAFETY: Valid Rust-owned C string.
        unsafe { CStr::from_ptr(res.data) }
            .to_string_lossy()
            .into_owned()
    });
    let e = (!res.error.is_null()).then(|| {
        // SAFETY: Valid Rust-owned C string.
        unsafe { CStr::from_ptr(res.error) }
            .to_string_lossy()
            .into_owned()
    });
    // SAFETY: Releases both strings allocated by `forgecue-cabi`.
    unsafe { forgecue_json_result_free(res) };
    (ok, d, e)
}

/* ---- 1. Full FfiEngine Surface Coverage Tests ---- */

#[tokio::test]
async fn ffi_engine_full_accounts_device_flow_and_notification_surface() {
    let server = MockServer::start();
    let engine = FfiEngine::new(FfiEngineConfig {
        storage_dir: None,
        config_path: None,
        in_memory_storage: true,
        in_memory_credentials: true,
        enable_background_scheduler: false,
        github_api_base_override: Some(server.base_url()),
    })
    .expect("new mock ffi engine");

    engine.start().await.expect("start");
    let _ = engine
        .notify_window_focused()
        .await
        .expect("window focused");

    let (gh_id, feed_id) = enroll_and_manage_ffi_accounts(&engine, &server).await;
    exercise_ffi_sync_and_actions(&engine, &gh_id).await;
    exercise_ffi_device_flow_and_cli(&engine).await;

    assert!(engine.remove_account(feed_id).await.expect("remove"));
    engine.full_reset().await.expect("full_reset");
    assert_eq!(engine.list_accounts(), Vec::new());

    engine.shutdown().await.expect("shutdown");
}

async fn enroll_and_manage_ffi_accounts(
    engine: &FfiEngine,
    server: &MockServer,
) -> (String, String) {
    let gh = engine
        .add_account_pat(
            "github".to_string(),
            "github.com".to_string(),
            "ghp_1234567890abcdef1234567890abcdef1234".to_string(),
            None,
            None,
        )
        .await
        .expect("add pat");
    assert_eq!(gh.login, "parity-user");
    assert!(!gh.capabilities.is_destructive_done);
    assert!(gh.capabilities.is_safe_for_auto_done);

    let feed = engine
        .add_account_public("feed".to_string(), server.feed_url(), None)
        .await
        .expect("add public feed");
    assert_eq!(engine.list_accounts().len(), 2);

    let urls = engine.account_web_urls(&gh.id).expect("web urls");
    assert!(urls.profile.expect("profile").contains("parity-user"));

    engine
        .set_primary_account(feed.id.clone())
        .await
        .expect("set primary");
    let updated_policy = engine
        .set_account_delivery_policy(gh.id.clone(), false, true, Some("high".to_string()))
        .await
        .expect("set policy");
    assert!(!updated_policy.include_in_badge);
    assert_eq!(updated_policy.min_notify_urgency.as_deref(), Some("high"));

    let reset_policy = engine
        .reset_account_delivery_policy(gh.id.clone())
        .await
        .expect("reset policy");
    assert!(reset_policy.include_in_badge);

    let refreshed_meta = engine
        .refresh_account_metadata(gh.id.clone(), None)
        .await
        .expect("refresh metadata");
    assert_eq!(refreshed_meta.login, "parity-user");

    engine
        .set_local_account_filters(vec![gh.id.clone()])
        .await
        .expect("set local account filters");
    assert_eq!(engine.local_account_filters(), vec![gh.id.clone()]);
    engine
        .set_local_account_filters(vec![])
        .await
        .expect("clear local account filters");

    (gh.id, feed.id)
}

async fn exercise_ffi_sync_and_actions(engine: &FfiEngine, gh_id: &str) {
    let snap = engine.refresh(true, None).await.expect("refresh");
    assert!(snap.total_count >= 2);
    engine
        .refresh_account(gh_id.to_string(), true, None)
        .await
        .expect("refresh_account");

    let item = engine
        .get_notification(gh_id, "p-1")
        .expect("get_notification p-1");
    assert_eq!(item.display_container_name, "acme/forgecue");

    let paged = engine
        .query_notifications(FfiQueryParams {
            search_query: None,
            account_ids: vec![],
            unread_only: None,
            reasons: vec![],
            forges: vec![],
            source_categories: vec![],
            urgencies: vec![],
            repository: None,
            category: None,
            group_by: None,
            sort_order: "stabilized".to_string(),
            apply_account_filter: false,
            deduplicate_by_url: false,
            limit: Some(1),
            offset: Some(1),
        })
        .expect("paged query");
    assert_eq!(paged.len(), 1);
    assert_ne!(engine.facet_counts_json().expect("facets json"), "");

    let share_url = engine
        .resolve_notification_url(gh_id.to_string(), "p-1".to_string(), true, None)
        .await
        .expect("resolve copy url");
    let open_url = engine
        .resolve_notification_url(gh_id.to_string(), "p-1".to_string(), false, None)
        .await
        .expect("resolve open url");
    assert!(!share_url.contains("notification_referrer_id"));
    assert!(open_url.contains("notification_referrer_id"));

    let _ = engine
        .open_notification(gh_id.to_string(), "p-1".to_string(), None)
        .await
        .expect("open_notification");
    let _ = engine
        .mark_as_read(gh_id.to_string(), vec!["p-1".to_string()], None)
        .await
        .expect("mark_as_read");
    let _ = engine
        .mark_as_done(gh_id.to_string(), vec!["p-1".to_string()], None)
        .await
        .expect("mark_as_done");
    let _ = engine
        .mark_repository(gh_id.to_string(), "acme/forgecue".to_string(), false, None)
        .await
        .expect("mark_repository");
    engine
        .unsubscribe(gh_id.to_string(), "p-2".to_string(), None)
        .await
        .expect("unsubscribe");
    let _ = engine.mark_all(false, None).await.expect("mark_all");
}

async fn exercise_ffi_device_flow_and_cli(engine: &FfiEngine) {
    let session = engine
        .start_github_device_flow(
            "github.com".to_string(),
            "Ov23liTestClientId1".to_string(),
            false,
            None,
        )
        .await
        .expect("start device flow");
    assert_eq!(session.user_code(), "FFI-9999");
    let poll1 = engine
        .poll_github_device_flow(Arc::clone(&session), false, None)
        .await
        .expect("poll 1");
    assert!(!poll1.authorized);
    let poll2 = engine
        .poll_github_device_flow(Arc::clone(&session), false, None)
        .await
        .expect("poll 2");
    assert!(poll2.authorized);
    assert_eq!(poll2.account.expect("acct").login, "parity-user");

    let cancel = FfiCancelToken::new();
    cancel.cancel();
    assert!(matches!(
        engine
            .discover_github_cli_accounts("github.com".to_string(), Some(cancel))
            .await,
        Err(FfiError::Cancelled)
    ));
}

#[tokio::test]
async fn ffi_engine_config_import_and_reset_surface() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let cfg_path = tmp.path().join("config.json");
    let gitify_path = tmp.path().join("gitify.json");
    std::fs::write(&gitify_path, r#"{"settings":{"participating":true}}"#).expect("write gitify");

    let engine = FfiEngine::new(FfiEngineConfig {
        storage_dir: Some(tmp.path().display().to_string()),
        config_path: Some(cfg_path.display().to_string()),
        in_memory_storage: true,
        in_memory_credentials: true,
        enable_background_scheduler: false,
        github_api_base_override: None,
    })
    .expect("new ffi engine");

    assert!(engine.config_path().contains("config.json"));
    let _ = engine
        .import_gitify_config(gitify_path.display().to_string())
        .await
        .expect("import gitify");
    let reloaded = engine.reload_config_json().await.expect("reload");
    assert!(reloaded.contains("\"participating\": true"));

    engine
        .set_local_account_filters(vec![])
        .await
        .expect("set filters");
    assert_eq!(engine.local_account_filters(), Vec::<String>::new());

    let _ = engine.reset_settings().await.expect("reset settings");
    let _ = engine.reset_config_file().await.expect("reset file");
}

/* ---- 2. Cross-Layer FFI ↔ C-ABI Parity Tests ---- */

#[test]
fn parity_contract_version_pure_helpers_and_state_event_variants() {
    // SAFETY: Static NUL-terminated contract version string.
    let cabi_ver = unsafe { CStr::from_ptr(forgecue_cabi_contract_version()) }
        .to_str()
        .expect("utf8");
    assert_eq!(ffi_contract_version(), BRIDGE_CONTRACT_VERSION);
    assert_eq!(cabi_ver, BRIDGE_CONTRACT_VERSION);
    assert_eq!(ffi_contract_version(), cabi_ver);

    let ffi_langs = supported_languages();
    let (ok, cabi_langs_json, _) = cabi_take(forgecue_supported_languages());
    assert!(ok);
    let cabi_langs: Vec<Value> =
        serde_json::from_str(&cabi_langs_json.expect("langs")).expect("json");
    assert_eq!(ffi_langs.len(), cabi_langs.len());
    for (f, c) in ffi_langs.iter().zip(cabi_langs.iter()) {
        assert_eq!(f.code, c["code"]);
        assert_eq!(f.native_name, c["nativeName"]);
        assert_eq!(f.posix_locale, c["posixLocale"]);
        assert_eq!(f.windows_tag, c["windowsTag"]);
        assert_eq!(f.is_rtl, c["isRtl"]);
    }

    let locales_c = CString::new(r#"["zh_TW.UTF-8","en-US"]"#).expect("cstr");
    // SAFETY: Valid C string / NULL.
    let (_, cabi_res, _) =
        cabi_take(unsafe { forgecue_resolve_language(ptr::null(), locales_c.as_ptr()) });
    assert_eq!(
        resolve_language(None, vec!["zh_TW.UTF-8".to_string(), "en-US".to_string()]),
        serde_json::from_str::<String>(&cabi_res.expect("res")).expect("json")
    );

    for (lang, count) in [
        ("ru", 1),
        ("ru", 2),
        ("ru", 5),
        ("pl", 21),
        ("fr", 0),
        ("zh-Hans", 1),
    ] {
        let lang_c = CString::new(lang).expect("cstr");
        // SAFETY: Valid C string.
        let (ok, cabi_cat, _) =
            cabi_take(unsafe { forgecue_plural_category(lang_c.as_ptr(), count) });
        assert!(ok);
        let cabi_val: String = serde_json::from_str(&cabi_cat.expect("cat")).expect("json");
        assert_eq!(ffi_plural_category(lang.to_string(), count), cabi_val);
    }

    let raw = "Alt+Shift+CommandOrControl+k";
    let raw_c = CString::new(raw).expect("cstr");
    let ffi_sc = ffi_validate_shortcut(raw.to_string()).expect("ffi shortcut");
    // SAFETY: Valid C string.
    let (ok, cabi_sc_json, _) = cabi_take(unsafe { forgecue_validate_shortcut(raw_c.as_ptr()) });
    assert!(ok);
    let cabi_sc: Value = serde_json::from_str(&cabi_sc_json.expect("sc")).expect("json");
    assert_eq!(ffi_sc.canonical, cabi_sc["canonical"]);
    assert_eq!(ffi_sc.has_shift, cabi_sc["hasShift"]);
    assert_eq!(ffi_sc.has_alt, cabi_sc["hasAlt"]);
    assert_eq!(ffi_sc.key, cabi_sc["key"]);

    let ffi_plan = ffi_plan_notification_delivery(
        (1..=4)
            .map(|i| FfiNotificationKey {
                account_id: "acct".to_string(),
                notification_id: i.to_string(),
            })
            .collect(),
        vec![],
        vec![],
        true,
    );
    let req_c = CString::new(
        r#"{"newItems":[{"accountId":"acct","notificationId":"1"},{"accountId":"acct","notificationId":"2"},{"accountId":"acct","notificationId":"3"},{"accountId":"acct","notificationId":"4"}],"activeBatchKeys":[],"removedKeys":[],"hasRemainingUnread":true}"#,
    )
    .expect("cstr");
    // SAFETY: Valid C string.
    let (ok, cabi_plan_json, _) =
        cabi_take(unsafe { forgecue_plan_notification_delivery(req_c.as_ptr()) });
    assert!(ok);
    let cabi_plan: Value = serde_json::from_str(&cabi_plan_json.expect("plan")).expect("json");
    assert_eq!(
        ffi_plan.summary.as_ref().expect("summary").notification_id,
        cabi_plan["summary"]["notificationId"]
    );
    assert_eq!(
        ffi_plan.summary.as_ref().expect("summary").count,
        cabi_plan["summary"]["count"].as_u64().expect("u64")
    );
}

#[test]
fn parity_presentation_helpers_and_tones() {
    // Presentation helper parity (FFI <-> C-ABI)
    let filter_raw = r#"ORG:Acme, repo:"Release notes, v2" org:acme"#;
    let filter_c = CString::new(filter_raw).expect("cstr");
    let ffi_toks = ffi_parse_filter_token_list(filter_raw.to_string()).expect("ffi toks");
    // SAFETY: Valid C string.
    let (ok, cabi_toks_json, _) =
        cabi_take(unsafe { forgecue_parse_filter_token_list(filter_c.as_ptr()) });
    assert!(ok);
    let cabi_toks: Vec<String> =
        serde_json::from_str(&cabi_toks_json.expect("toks")).expect("json");
    assert_eq!(ffi_toks, cabi_toks);

    let ffi_relative_time = ffi_classify_relative_time(1_000_000, 1_300_000, None);
    let (ok, cabi_relative_json, _) =
        cabi_take(forgecue_classify_relative_time(1_000_000, 1_300_000, -1));
    assert!(ok);
    let cabi_relative_time: Value =
        serde_json::from_str(&cabi_relative_json.expect("rel")).expect("json");
    assert_eq!(ffi_relative_time.bucket, cabi_relative_time["bucket"]);
    assert_eq!(
        ffi_relative_time.count,
        cabi_relative_time["count"].as_u64().expect("u64")
    );

    let d1 = CString::new("2026-06-19").expect("cstr");
    let d_today = CString::new("2026-06-20").expect("cstr");
    let ffi_dg =
        ffi_classify_date_group("2026-06-19".to_string(), "2026-06-20".to_string()).expect("dg");
    // SAFETY: Valid C strings.
    let (ok, cabi_dg_json, _) =
        cabi_take(unsafe { forgecue_classify_date_group(d1.as_ptr(), d_today.as_ptr()) });
    assert!(ok);
    let cabi_dg: Value = serde_json::from_str(&cabi_dg_json.expect("dg")).expect("json");
    assert_eq!(ffi_dg.bucket, cabi_dg["bucket"]);

    let batch_items = vec![FfiBatchDoneItem {
        account_id: "gotify:1".to_string(),
        eligibility: FfiActionEligibility {
            can_mark_read: true,
            can_mark_done: true,
            is_destructive_done: true,
            is_safe_for_auto_done: false,
            done_semantics: "delete_remote".to_string(),
            can_resolve: false,
            can_unsubscribe: false,
        },
    }];
    let ffi_batch = ffi_classify_batch_done(batch_items.clone());
    let batch_c = CString::new(serde_json::to_string(&batch_items).expect("json")).expect("cstr");
    // SAFETY: Valid C string.
    let (ok, cabi_batch_json, _) =
        cabi_take(unsafe { forgecue_classify_batch_done(batch_c.as_ptr()) });
    assert!(ok);
    let cabi_batch: Value = serde_json::from_str(&cabi_batch_json.expect("batch")).expect("json");
    assert_eq!(
        ffi_batch.dominant_semantics,
        cabi_batch["dominantSemantics"]
    );
    assert_eq!(
        ffi_batch.requires_confirmation,
        cabi_batch["requiresConfirmation"]
    );

    let host_c = CString::new("127.0.0.1:8080").expect("cstr");
    let seed_c = CString::new("octocat").expect("cstr");
    let hex_c = CString::new("#112233").expect("cstr");
    // SAFETY: Valid C strings.
    unsafe {
        assert_eq!(
            i32::from(ffi_is_network_host_label("127.0.0.1:8080".to_string())),
            forgecue_is_network_host_label(host_c.as_ptr())
        );
        assert_eq!(
            ffi_avatar_palette_index("octocat".to_string(), 12),
            forgecue_avatar_palette_index(seed_c.as_ptr(), 12)
        );
        let ffi_rgb = ffi_wcag_adjusted_label_rgb("#112233".to_string(), true).expect("rgb");
        let (ok, cabi_rgb_json, _) = cabi_take(forgecue_wcag_adjusted_label_rgb(hex_c.as_ptr(), 1));
        assert!(ok);
        let cabi_rgb: Value = serde_json::from_str(&cabi_rgb_json.expect("rgb")).expect("json");
        assert_eq!(u64::from(ffi_rgb.r), cabi_rgb["r"].as_u64().expect("r"));
        assert_eq!(u64::from(ffi_rgb.g), cabi_rgb["g"].as_u64().expect("g"));
        assert_eq!(u64::from(ffi_rgb.b), cabi_rgb["b"].as_u64().expect("b"));

        let k_s = CString::new("subject_state").expect("cstr");
        let v_s = CString::new("merged").expect("cstr");
        let t_s = CString::new("PullRequest").expect("cstr");
        let (_, cs, _) = cabi_take(forgecue_semantic_tone(
            k_s.as_ptr(),
            v_s.as_ptr(),
            t_s.as_ptr(),
        ));
        assert_eq!(
            ffi_semantic_tone_for_subject_state("merged".to_string(), "PullRequest".to_string()),
            serde_json::from_str::<String>(&cs.expect("cs")).expect("json")
        );
        let k_u = CString::new("urgency").expect("cstr");
        let v_u = CString::new("high").expect("cstr");
        let (_, cu, _) = cabi_take(forgecue_semantic_tone(
            k_u.as_ptr(),
            v_u.as_ptr(),
            ptr::null(),
        ));
        assert_eq!(
            ffi_semantic_tone_for_urgency("high".to_string()),
            serde_json::from_str::<String>(&cu.expect("cu")).expect("json")
        );
        let k_c = CString::new("check_status").expect("cstr");
        let v_c = CString::new("pending").expect("cstr");
        let (_, cc, _) = cabi_take(forgecue_semantic_tone(
            k_c.as_ptr(),
            v_c.as_ptr(),
            ptr::null(),
        ));
        assert_eq!(
            ffi_semantic_tone_for_check_status("pending".to_string()),
            serde_json::from_str::<String>(&cc.expect("cc")).expect("json")
        );
        let k_r = CString::new("review_decision").expect("cstr");
        let v_r = CString::new("approved").expect("cstr");
        let (_, cr, _) = cabi_take(forgecue_semantic_tone(
            k_r.as_ptr(),
            v_r.as_ptr(),
            ptr::null(),
        ));
        assert_eq!(
            ffi_semantic_tone_for_review_decision("approved".to_string()),
            serde_json::from_str::<String>(&cr.expect("cr")).expect("json")
        );
    }

    verify_all_nine_state_event_variants_parity();
}

fn verify_all_nine_state_event_variants_parity() {
    let mut sample_notif = Notification {
        id: "n-1".to_string(),
        account_id: AccountId::from_raw("github:github.com:1:pat"),
        forge: ForgeKind::GitHub,
        unread: true,
        updated_at: Utc::now(),
        reason: NotificationReason::Mention,
        subject: Subject::base("Hello".to_string(), SubjectType::Issue, None, None),
        repository: Repository {
            name: "repo".to_string(),
            full_name: "org/repo".to_string(),
            html_url: Url::parse("https://github.com/org/repo").expect("url"),
            owner: RepositoryOwner {
                login: "org".to_string(),
                avatar_url: None,
                user_type: UserType::Organization,
            },
            kind: forgecue::ContainerKind::Repository,
        },
        order: 0,
        forge_metadata: None,
    };
    sample_notif.subject.reaction_groups.push(ReactionGroup {
        content: ReactionContent::Heart,
        count: 2,
    });

    let events = vec![
        (StateEvent::EngineStarted { revision: 1 }, "engineStarted"),
        (StateEvent::EngineStopped { revision: 2 }, "engineStopped"),
        (
            StateEvent::StatusChanged {
                revision: 3,
                status: InboxStatus::Error,
                is_online: true,
                is_paused: false,
                global_error: Some(
                    ErrorInfo::new(ErrorKind::RateLimited, "limit").with_status(429),
                ),
            },
            "statusChanged",
        ),
        (
            StateEvent::AccountsChanged {
                revision: 4,
                account_ids: vec![AccountId::from_raw("github:github.com:1:pat")],
            },
            "accountsChanged",
        ),
        (
            StateEvent::NotificationsUpdated {
                revision: 5,
                account_id: Some(AccountId::from_raw("github:github.com:1:pat")),
                total_count: 1,
                unread_count: 1,
            },
            "notificationsUpdated",
        ),
        (
            StateEvent::NewNotificationsArrived {
                revision: 6,
                notifications: vec![sample_notif],
            },
            "newNotificationsArrived",
        ),
        (
            StateEvent::NotificationsCleared {
                revision: 7,
                composite_keys: vec!["github:github.com:1:pat:n-1".to_string()],
            },
            "notificationsCleared",
        ),
        (
            StateEvent::ActionFailed {
                revision: 8,
                failure: ActionFailure::new(
                    "github:github.com:1:pat",
                    "n-1",
                    NotificationActionKind::MarkAsRead,
                    ErrorInfo::new(ErrorKind::ActionForbidden, "denied"),
                ),
            },
            "actionFailed",
        ),
        (
            StateEvent::ConfigChanged {
                revision: 9,
                status: ConfigStatus::ok(":memory:"),
            },
            "configChanged",
        ),
    ];

    assert_eq!(events.len(), 9);
    for (core_ev, expected_tag) in events {
        let bridge_ev = map_state_event(core_ev, None::<&HashMap<_, _>>).expect("mapped");
        let cabi_json: Value = serde_json::to_value(&bridge_ev).expect("serialize");
        assert_eq!(cabi_json["type"], expected_tag);

        let ffi_ev = FfiStateEvent::from(bridge_ev);
        if let FfiStateEvent::StatusChanged { global_error, .. } = &ffi_ev {
            let err = global_error.as_ref().expect("status changed global_error");
            assert_eq!(err.kind, cabi_json["globalError"]["kind"]);
            assert_eq!(err.http_status, Some(429));
        }
        if let FfiStateEvent::NewNotificationsArrived { notifications, .. } = &ffi_ev {
            assert_eq!(
                notifications[0].reactions[0].emoji,
                ReactionContent::Heart.emoji()
            );
            assert_eq!(
                notifications[0].reactions[0].emoji,
                cabi_json["notifications"][0]["reactions"][0]["emoji"]
            );
        }
    }
}

#[tokio::test]
async fn parity_live_engine_providers_capabilities_and_notifications() {
    let server = MockServer::start();

    let ffi = FfiEngine::new(FfiEngineConfig {
        storage_dir: None,
        config_path: None,
        in_memory_storage: true,
        in_memory_credentials: true,
        enable_background_scheduler: false,
        github_api_base_override: Some(server.base_url()),
    })
    .expect("ffi engine");
    ffi.start().await.expect("ffi start");
    let ffi_acct = ffi
        .add_account_pat(
            "github".to_string(),
            "github.com".to_string(),
            "ghp_1234567890abcdef1234567890abcdef1234".to_string(),
            None,
            None,
        )
        .await
        .expect("ffi pat");
    let ffi_snap = ffi.refresh(true, None).await.expect("ffi refresh");
    let ffi_notif = ffi
        .get_notification(&ffi_acct.id, "p-1")
        .expect("ffi notif");
    let ffi_providers = ffi.list_providers();

    let cabi_cfg = CString::new(format!(
        r#"{{"inMemoryStorage":true,"inMemoryCredentials":true,"enableBackgroundScheduler":false,"githubApiBaseOverride":"{}"}}"#,
        server.base_url()
    ))
    .expect("cstr");
    let mut err_ptr: *mut c_char = ptr::null_mut();
    // SAFETY: Valid C string and writable out pointer.
    let cabi = unsafe { forgecue_engine_new(cabi_cfg.as_ptr(), &raw mut err_ptr) };
    assert!(!cabi.is_null());
    assert!(
        cabi_async(|cb, ud| {
            // SAFETY: Valid engine and callback.
            unsafe { forgecue_engine_start(cabi, cb, ud) };
        })
        .0
    );

    let pat_c = CString::new(
        r#"{"forge":"github","hostname":"github.com","token":"ghp_1234567890abcdef1234567890abcdef1234"}"#,
    )
    .expect("cstr");
    let (ok, cabi_acct_json, _) = cabi_async(|cb, ud| {
        // SAFETY: Valid engine, request, and callback.
        unsafe { forgecue_engine_add_account_pat(cabi, pat_c.as_ptr(), ptr::null(), cb, ud) };
    });
    assert!(ok);
    let cabi_acct: Value = serde_json::from_str(&cabi_acct_json.expect("acct")).expect("json");
    assert!(
        cabi_async(|cb, ud| {
            // SAFETY: Valid engine and callback.
            unsafe { forgecue_engine_refresh(cabi, 1, ptr::null(), cb, ud) };
        })
        .0
    );

    // SAFETY: Valid engine handle.
    let (_, cabi_snap_json, _) = cabi_take(unsafe { forgecue_engine_snapshot(cabi) });
    let cabi_snap: Value = serde_json::from_str(&cabi_snap_json.expect("snap")).expect("json");

    // SAFETY: Valid engine handle.
    let (_, cabi_prov_json, _) = cabi_take(unsafe { forgecue_engine_list_providers(cabi) });
    let cabi_provs: Vec<Value> =
        serde_json::from_str(&cabi_prov_json.expect("provs")).expect("json");

    let acct_id_c = CString::new(ffi_acct.id.clone()).expect("cstr");
    let nid_c = CString::new("p-1").expect("cstr");
    // SAFETY: Valid engine and C strings.
    let (_, cabi_notif_json, _) = cabi_take(unsafe {
        forgecue_engine_get_notification(cabi, acct_id_c.as_ptr(), nid_c.as_ptr())
    });
    let cabi_notif: Value = serde_json::from_str(&cabi_notif_json.expect("notif")).expect("json");

    assert_eq!(ffi_providers.len(), cabi_provs.len());
    for (fp, cp) in ffi_providers.iter().zip(cabi_provs.iter()) {
        assert_eq!(fp.id, cp["id"]);
        assert_eq!(fp.done_semantics, cp["doneSemantics"]);
        assert_eq!(fp.is_destructive_done, cp["isDestructiveDone"]);
        assert_eq!(fp.is_safe_for_auto_done, cp["isSafeForAutoDone"]);
        assert_eq!(fp.read_state_ownership, cp["readStateOwnership"]);
    }

    assert_eq!(ffi_acct.id, cabi_acct["id"]);
    assert_eq!(ffi_acct.display_handle, cabi_acct["displayHandle"]);
    assert_eq!(ffi_acct.display_handle, "@parity-user");
    assert_eq!(
        ffi_acct.capabilities.is_destructive_done,
        cabi_acct["capabilities"]["isDestructiveDone"]
    );
    assert_eq!(
        ffi_acct.capabilities.is_safe_for_auto_done,
        cabi_acct["capabilities"]["isSafeForAutoDone"]
    );

    // Filtered facet counts parity
    let ffi_unread_facets = ffi.facet_counts_filtered(Some(true));
    // SAFETY: Valid engine handle.
    let (ok, cabi_unread_facets_json, _) =
        cabi_take(unsafe { forgecue_engine_facet_counts_filtered(cabi, 1) });
    assert!(ok);
    let cabi_unread_facets: Value =
        serde_json::from_str(&cabi_unread_facets_json.expect("facets")).expect("json");
    assert_eq!(
        ffi_unread_facets.reasons.len(),
        cabi_unread_facets["reasons"].as_array().expect("arr").len()
    );

    assert_eq!(
        ffi_snap.total_count,
        cabi_snap["totalCount"].as_u64().expect("u64")
    );
    assert_eq!(
        ffi_snap.unread_count,
        cabi_snap["unreadCount"].as_u64().expect("u64")
    );
    assert_eq!(
        ffi_snap.badge_count,
        cabi_snap["badgeCount"].as_u64().expect("u64")
    );
    assert_eq!(ffi_snap.status, cabi_snap["status"]);

    assert_eq!(ffi_notif.composite_key, cabi_notif["compositeKey"]);
    assert_eq!(
        ffi_notif.display_container_name,
        cabi_notif["displayContainerName"]
    );
    assert_eq!(ffi_notif.source_category, cabi_notif["sourceCategory"]);
    assert_eq!(ffi_notif.urgency, cabi_notif["urgency"]);
    assert_eq!(ffi_notif.state_tone, cabi_notif["stateTone"]);
    assert_eq!(ffi_notif.urgency_tone, cabi_notif["urgencyTone"]);
    assert_eq!(
        ffi_notif.eligibility.done_semantics,
        cabi_notif["eligibility"]["doneSemantics"]
    );
    assert_eq!(
        ffi_notif.eligibility.can_mark_done,
        cabi_notif["eligibility"]["canMarkDone"]
    );

    ffi.shutdown().await.expect("ffi shutdown");
    assert!(
        cabi_async(|cb, ud| {
            // SAFETY: Valid engine and callback.
            unsafe { forgecue_engine_shutdown(cabi, cb, ud) };
        })
        .0
    );
    assert!(matches!(
        ffi.refresh(false, None).await,
        Err(FfiError::NotRunning)
    ));
    let (ok, _, err) = cabi_async(|cb, ud| {
        // SAFETY: Valid engine and callback.
        unsafe { forgecue_engine_refresh(cabi, 0, ptr::null(), cb, ud) };
    });
    assert!(!ok);
    let err_v: Value = serde_json::from_str(&err.expect("err")).expect("json");
    assert_eq!(err_v["code"], "not_running");
    assert_eq!(err_v["kind"], "NOT_RUNNING");

    // SAFETY: Releases engine handle.
    unsafe { forgecue_engine_free(cabi) };
}
