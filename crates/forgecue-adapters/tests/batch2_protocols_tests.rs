//! Contract tests for Protocol / Push-Relay / Feed adapters (`GotifyAdapter`, `NtfyAdapter`, `FeedAdapter`)
//! backed by local `wiremock` HTTP servers.
#![allow(clippy::expect_used)]

mod common;

use base64::Engine as _;
use common::{default_list_opts, fast_http, make_account};
use forgecue_adapters::{
    AuthVerifyRequest, FeedAdapter, ForgeAdapter, GotifyAdapter, ListNotificationsOutcome,
    NtfyAdapter, ResolvedAuth, UrlResolveIntent, default_registry, parse_ntfy_topic_url,
};
use forgecue_models::{
    AuthMethod, AuthenticatedUser, ContainerKind, ErrorKind, ForgeKind, NotificationReason,
    PlatformKind, SubjectType, Urgency,
};
use secrecy::SecretString;
use serde_json::json;
use tokio_util::sync::CancellationToken;
use url::Url;
use wiremock::matchers::{
    header, header_exists, header_regex, method, path, query_param, query_param_is_missing,
};
use wiremock::{Mock, MockServer, ResponseTemplate};

#[test]
fn default_registry_includes_gotify_ntfy_and_feed() {
    let reg = default_registry(&fast_http());
    for kind in [ForgeKind::Gotify, ForgeKind::Ntfy, ForgeKind::Feed] {
        let adapter = reg.get(&kind).expect("registered adapter");
        assert_eq!(adapter.forge_kind(), kind);
    }
}

// ============================================================================
// Gotify Adapter Contract Tests
// ============================================================================

#[tokio::test]
async fn gotify_adapter_full_contract_subpath_pagination_apps_click_url_and_delete() {
    let server = MockServer::start().await;
    let base = Url::parse(&format!("{}/gotify", server.uri())).expect("base url");
    let adapter = GotifyAdapter::with_base_url_override(fast_http(), base);
    let cancel = CancellationToken::new();
    let token = "C_gotify_client_secret_123";
    let auth = ResolvedAuth::Token(SecretString::from(token));

    // 1. /current/user + /version with X-Gotify-Key header and NO ?token= query param
    Mock::given(method("GET"))
        .and(path("/gotify/current/user"))
        .and(header("x-gotify-key", token))
        .and(header("accept", "application/json"))
        .and(query_param_is_missing("token"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "id": 7,
            "name": "ops-admin",
            "admin": true
        })))
        .mount(&server)
        .await;

    Mock::given(method("GET"))
        .and(path("/gotify/version"))
        .and(header("x-gotify-key", token))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "version": "2.6.1",
            "commit": "abc1234"
        })))
        .mount(&server)
        .await;

    let info = adapter
        .fetch_authenticated_user(
            &AuthVerifyRequest {
                forge: ForgeKind::Gotify,
                hostname: "https://push.example.com/gotify".to_string(),
                method: AuthMethod::PersonalAccessToken,
                auth: auth.clone(),
                client_id: None,
            },
            &cancel,
        )
        .await
        .expect("fetch user");
    assert_eq!(info.user.id, "7");
    assert_eq!(info.user.login, "ops-admin");
    assert_eq!(info.version.as_deref(), Some("2.6.1"));
    assert_eq!(info.platform, PlatformKind::Gotify);

    let account = make_account(
        ForgeKind::Gotify,
        "https://push.example.com/gotify",
        AuthMethod::PersonalAccessToken,
        info.platform,
        info.user,
    );

    // 2. /application map (app 10 has name + relative image; app 99 missing -> fallback app-99)
    Mock::given(method("GET"))
        .and(path("/gotify/application"))
        .and(header("x-gotify-key", token))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!([
            {
                "id": 10,
                "name": "Prometheus Alertmanager",
                "image": "image/prom.png"
            }
        ])))
        .mount(&server)
        .await;

    // 3. Page 1 of /message?limit=100 (id DESC, returns paging.next with since=100)
    let page2_next = format!("{}/gotify/message?limit=100&since=100", server.uri());
    Mock::given(method("GET"))
        .and(path("/gotify/message"))
        .and(header("x-gotify-key", token))
        .and(query_param("limit", "100"))
        .and(query_param_is_missing("since"))
        .and(query_param_is_missing("token"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "messages": [
                {
                    "id": 105,
                    "appid": 10,
                    "title": "High CPU on prod-1",
                    "message": "CPU utilization reached 96% for 5m.",
                    "priority": 8,
                    "date": "2026-12-24T12:00:00Z",
                    "extras": {
                        "client::notification": {
                            "click": {
                                "url": "https://grafana.example.com/d/cpu"
                            }
                        }
                    }
                },
                {
                    "id": 100,
                    "appid": 99,
                    "title": "",
                    "message": "Nightly backup finished\nAll 42 shards verified.",
                    "priority": 3,
                    "date": "2026-12-24T11:30:00Z",
                    "extras": {
                        "client::notification": {
                            "click": {
                                "url": "javascript:alert(1)"
                            }
                        }
                    }
                }
            ],
            "paging": {
                "size": 2,
                "since": 100,
                "limit": 100,
                "next": page2_next
            }
        })))
        .mount(&server)
        .await;

    // 4. Page 2 of /message?limit=100&since=100 (older message id=88, final page since=0)
    Mock::given(method("GET"))
        .and(path("/gotify/message"))
        .and(header("x-gotify-key", token))
        .and(query_param("limit", "100"))
        .and(query_param("since", "100"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "messages": [
                {
                    "id": 88,
                    "appid": 10,
                    "title": "Recovered",
                    "message": "Recovered",
                    "priority": 2,
                    "date": "2026-12-24T10:00:00Z"
                }
            ],
            "paging": {
                "size": 1,
                "since": 0,
                "limit": 100
            }
        })))
        .mount(&server)
        .await;

    let outcome = adapter
        .list_notifications(&account, &auth, &default_list_opts(), &cancel)
        .await
        .expect("list notifications");

    let notifications = match outcome {
        ListNotificationsOutcome::Fetched { notifications, .. } => notifications,
        ListNotificationsOutcome::NotModified { .. } => panic!("expected Fetched"),
        _ => panic!("unexpected ListNotificationsOutcome"),
    };
    assert_eq!(notifications.len(), 3);

    // Message 105: high priority alert, app mapped, safe click URL, body + priority in issue_fields
    let n0 = &notifications[0];
    assert_eq!(n0.id, "105");
    assert!(n0.unread);
    assert_eq!(n0.reason, NotificationReason::Alert);
    assert_eq!(n0.subject.subject_type, SubjectType::Message);
    assert_eq!(n0.subject.title, "High CPU on prod-1");
    assert_eq!(
        n0.subject.html_url.as_ref().map(Url::as_str),
        Some("https://grafana.example.com/d/cpu")
    );
    assert_eq!(n0.repository.name, "Prometheus Alertmanager");
    assert_eq!(
        n0.repository.full_name,
        "push.example.com/Prometheus Alertmanager"
    );
    assert_eq!(n0.repository.kind, ContainerKind::Application);
    assert_eq!(n0.subject.urgency, Some(Urgency::Urgent));
    assert!(
        n0.subject
            .excerpt
            .as_deref()
            .is_some_and(|e| e.contains("CPU utilization reached 96%"))
    );
    assert!(
        n0.repository
            .owner
            .avatar_url
            .as_ref()
            .is_some_and(|u| u.as_str().ends_with("/gotify/image/prom.png"))
    );
    // Body is carried in `subject.excerpt` and must NOT be duplicated as a "Message" issue_field
    assert!(!n0.subject.issue_fields.iter().any(|f| f.name == "Message"));
    assert!(
        n0.subject
            .issue_fields
            .iter()
            .any(|f| f.name == "Priority" && f.value == "8")
    );

    // Message 100: empty title falls back to first line, unknown app -> app-99, javascript: click rejected
    let n1 = &notifications[1];
    assert_eq!(n1.id, "100");
    assert_eq!(n1.reason, NotificationReason::Broadcast);
    assert_eq!(n1.subject.title, "Nightly backup finished");
    assert_eq!(n1.repository.name, "app-99");
    assert_eq!(
        n1.subject.html_url.as_ref().map(Url::as_str),
        Some("https://push.example.com/gotify")
    );
    assert!(
        n1.subject
            .excerpt
            .as_deref()
            .is_some_and(|e| e.contains("All 42 shards verified."))
    );
    assert!(!n1.subject.issue_fields.iter().any(|f| f.name == "Message"));

    // Message 88 from page 2: message identical to title -> excerpt omitted and NOT in issue_fields
    let n2 = &notifications[2];
    assert_eq!(n2.id, "88");
    assert!(n2.subject.excerpt.is_none());
    assert!(!n2.subject.issue_fields.iter().any(|f| f.name == "Message"));

    // 5. Explicit mark_as_done calls DELETE /gotify/message/{id} (path traversal rejected);
    //    mark_as_read is non-destructive LocalWatermark and never deletes server messages.
    Mock::given(method("DELETE"))
        .and(path("/gotify/message/105"))
        .and(header("x-gotify-key", token))
        .respond_with(ResponseTemplate::new(200))
        .expect(1)
        .mount(&server)
        .await;

    let done_res = adapter
        .mark_as_done(
            &account,
            &auth,
            &[
                "105".to_string(),
                "../application".to_string(),
                "100?token=evil".to_string(),
            ],
            &cancel,
        )
        .await;
    assert_eq!(done_res.len(), 3);
    assert!(done_res[0].result.is_ok());
    assert_eq!(
        done_res[1].result.as_ref().unwrap_err().kind,
        ErrorKind::Validation
    );
    assert_eq!(
        done_res[2].result.as_ref().unwrap_err().kind,
        ErrorKind::Validation
    );

    let read_res = adapter
        .mark_as_read(&account, &auth, &["100".to_string()], &cancel)
        .await;
    assert_eq!(read_res.len(), 1);
    assert!(read_res[0].result.is_ok());

    // 6. Unsubscribe unsupported + account_web_urls + resolve_notification_url
    let unsub_err = adapter
        .unsubscribe(&account, &auth, "105", &cancel)
        .await
        .unwrap_err();
    assert_eq!(unsub_err.kind, ErrorKind::UnsupportedCapability);

    let web_urls = adapter.account_web_urls(&account);
    assert!(web_urls.profile.is_none());
    assert!(web_urls.issues.is_none());
    assert!(web_urls.pull_requests.is_none());
    assert_eq!(
        web_urls.notifications.as_ref().map(Url::as_str),
        Some("https://push.example.com/gotify")
    );
    assert_eq!(
        web_urls.settings.as_ref().map(Url::as_str),
        Some("https://push.example.com/gotify")
    );
    assert_eq!(
        web_urls.pat_settings.as_ref().map(Url::as_str),
        Some("https://push.example.com/gotify")
    );

    let resolved = adapter
        .resolve_notification_url(&account, &auth, n0, UrlResolveIntent::Open, &cancel)
        .await
        .expect("resolve url");
    assert_eq!(resolved.as_str(), "https://grafana.example.com/d/cpu");
}

#[tokio::test]
async fn gotify_rejects_cross_origin_paging_next_and_handles_failed_application_lookup() {
    let server = MockServer::start().await;
    let base = Url::parse(&format!("{}/", server.uri())).expect("base");
    let adapter = GotifyAdapter::with_base_url_override(fast_http(), base);
    let cancel = CancellationToken::new();
    let auth = ResolvedAuth::Token(SecretString::from("C_test_token"));

    let account = make_account(
        ForgeKind::Gotify,
        "https://gotify.example.com",
        AuthMethod::PersonalAccessToken,
        PlatformKind::Gotify,
        AuthenticatedUser {
            id: "1".to_string(),
            login: "admin".to_string(),
            name: None,
            avatar_url: None,
        },
    );

    // /application returns 500 -> must NOT fail sync!
    Mock::given(method("GET"))
        .and(path("/application"))
        .respond_with(ResponseTemplate::new(500))
        .mount(&server)
        .await;

    // Page 1 returns a cross-origin paging.next -> page 2 must be blocked with Validation + page error
    Mock::given(method("GET"))
        .and(path("/message"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "messages": [
                {
                    "id": 50,
                    "appid": 4,
                    "title": "Test",
                    "message": "Body",
                    "priority": 5,
                    "date": "2026-12-24T12:00:00Z"
                }
            ],
            "paging": {
                "since": 50,
                "next": "https://evil.example.com/message?limit=100&since=50"
            }
        })))
        .mount(&server)
        .await;

    let err = adapter
        .list_notifications(&account, &auth, &default_list_opts(), &cancel)
        .await
        .unwrap_err();
    assert_eq!(err.kind, ErrorKind::Validation);
    assert!(err.is_page_error);

    // With fetch_all_pages = false, single page succeeds gracefully even though /application returned 500
    let mut single_page = default_list_opts();
    single_page.fetch_all_pages = false;
    let outcome = adapter
        .list_notifications(&account, &auth, &single_page, &cancel)
        .await
        .expect("single page succeeds despite /application 500");
    match outcome {
        ListNotificationsOutcome::Fetched { notifications, .. } => {
            assert_eq!(notifications.len(), 1);
            assert_eq!(notifications[0].repository.name, "app-4");
        }
        ListNotificationsOutcome::NotModified { .. } => panic!("expected Fetched"),
        _ => panic!("unexpected ListNotificationsOutcome"),
    }
}

#[tokio::test]
async fn gotify_since_fallback_loop_guard_stops_on_repeated_cursor() {
    let server = MockServer::start().await;
    let base = Url::parse(&format!("{}/", server.uri())).expect("base");
    let adapter = GotifyAdapter::with_base_url_override(fast_http(), base);
    let cancel = CancellationToken::new();
    let auth = ResolvedAuth::Token(SecretString::from("C_loop_token"));
    let account = make_account(
        ForgeKind::Gotify,
        "https://gotify.example.com",
        AuthMethod::PersonalAccessToken,
        PlatformKind::Gotify,
        AuthenticatedUser {
            id: "1".to_string(),
            login: "admin".to_string(),
            name: None,
            avatar_url: None,
        },
    );

    Mock::given(method("GET"))
        .and(path("/application"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!([])))
        .mount(&server)
        .await;

    // Page 1 returns paging.since = 42 (no `next` field)
    Mock::given(method("GET"))
        .and(path("/message"))
        .and(query_param_is_missing("since"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "messages": [{"id": 42, "appid": 1, "title": "First", "message": "First", "date": "2026-12-24T12:00:00Z"}],
            "paging": {"since": 42}
        })))
        .expect(1)
        .mount(&server)
        .await;

    // Page 2 mistakenly repeats paging.since = 42 -> loop guard MUST stop after 1 request!
    Mock::given(method("GET"))
        .and(path("/message"))
        .and(query_param("since", "42"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "messages": [{"id": 41, "appid": 1, "title": "Older", "message": "Older", "date": "2026-12-24T11:00:00Z"}],
            "paging": {"since": 42}
        })))
        .expect(1)
        .mount(&server)
        .await;

    let outcome = adapter
        .list_notifications(&account, &auth, &default_list_opts(), &cancel)
        .await
        .expect("list notifications");
    match outcome {
        ListNotificationsOutcome::Fetched { notifications, .. } => {
            assert_eq!(notifications.len(), 2);
            assert_eq!(notifications[0].id, "42");
            assert_eq!(notifications[1].id, "41");
        }
        ListNotificationsOutcome::NotModified { .. } => panic!("expected Fetched"),
        _ => panic!("unexpected ListNotificationsOutcome"),
    }
}

// ============================================================================
// ntfy Adapter Contract Tests
// ============================================================================

#[tokio::test]
async fn ntfy_public_multi_topic_ndjson_parsing_tags_priority_and_click_urls() {
    let server = MockServer::start().await;
    let base = Url::parse(&format!("{}/", server.uri())).expect("base");
    let adapter = NtfyAdapter::with_base_url_override(fast_http(), base);
    let cancel = CancellationToken::new();

    // 1. Public topic verification: GET /topic1,topic2/auth with NO Authorization header
    Mock::given(method("GET"))
        .and(path("/topic1,topic2/auth"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "success": true
        })))
        .mount(&server)
        .await;

    let info = adapter
        .fetch_authenticated_user(
            &AuthVerifyRequest {
                forge: ForgeKind::Ntfy,
                hostname: "ntfy.sh/topic1,topic2".to_string(),
                method: AuthMethod::None,
                auth: ResolvedAuth::None,
                client_id: None,
            },
            &cancel,
        )
        .await
        .expect("public topic auth");
    assert_eq!(info.user.id, "topic1,topic2");
    assert_eq!(info.user.login, "topic1,topic2");
    assert_eq!(info.platform, PlatformKind::NtfyCloud);

    // Ensure no Authorization header was sent on the public call
    let recorded = server.received_requests().await.expect("requests");
    assert_eq!(recorded.len(), 1);
    assert!(!recorded[0].headers.contains_key("authorization"));

    let account = make_account(
        ForgeKind::Ntfy,
        "https://ntfy.sh/topic1,topic2",
        AuthMethod::None,
        info.platform,
        info.user,
    );

    // 2. NDJSON stream with open, keepalive, message (high priority + click + tags), message (unsafe click)
    let ndjson = [
        json!({"id":"open1","time":1_735_000_000,"event":"open","topic":"topic1,topic2"})
            .to_string(),
        String::new(),
        json!({"id":"ka1","time":1_735_000_005,"event":"keepalive","topic":"topic1,topic2"})
            .to_string(),
        json!({
            "id": "abc123def456",
            "time": 1_735_000_010,
            "event": "message",
            "topic": "topic1",
            "title": "Deploy Failed",
            "message": "Pod api-7f9 crashed with OOMKilled",
            "priority": 5,
            "tags": ["rotating_light", "prod"],
            "click": "https://ci.example.com/runs/42"
        })
        .to_string(),
        json!({
            "id": "xyz789uvw012",
            "time": 1_735_000_020,
            "event": "message",
            "topic": "topic2",
            "message": "Cron heartbeat OK",
            "priority": 3,
            "click": "javascript:alert(1)"
        })
        .to_string(),
    ]
    .join("\n");

    Mock::given(method("GET"))
        .and(path("/topic1,topic2/json"))
        .and(query_param("poll", "1"))
        .and(query_param("since", "all"))
        .respond_with(
            ResponseTemplate::new(200)
                .insert_header("content-type", "application/x-ndjson")
                .set_body_string(ndjson),
        )
        .mount(&server)
        .await;

    let outcome = adapter
        .list_notifications(&account, &ResolvedAuth::None, &default_list_opts(), &cancel)
        .await
        .expect("list ntfy notifications");

    let notifications = match outcome {
        ListNotificationsOutcome::Fetched { notifications, .. } => notifications,
        ListNotificationsOutcome::NotModified { .. } => panic!("expected Fetched"),
        _ => panic!("unexpected ListNotificationsOutcome"),
    };
    assert_eq!(notifications.len(), 2);

    // First message: high priority -> Alert, tags mapped to labels, click URL preserved
    let m0 = &notifications[0];
    assert_eq!(m0.id, "abc123def456");
    assert!(m0.unread);
    assert_eq!(m0.updated_at.timestamp(), 1_735_000_010);
    assert_eq!(m0.reason, NotificationReason::Alert);
    assert_eq!(m0.subject.subject_type, SubjectType::Message);
    assert_eq!(m0.subject.title, "Deploy Failed");
    assert_eq!(
        m0.subject.html_url.as_ref().map(Url::as_str),
        Some("https://ci.example.com/runs/42")
    );
    assert_eq!(m0.repository.name, "topic1");
    assert_eq!(m0.repository.full_name, "ntfy.sh/topic1");
    assert_eq!(m0.repository.html_url.as_str(), "https://ntfy.sh/topic1");
    let tag_names: Vec<&str> = m0.subject.labels.iter().map(|l| l.name.as_str()).collect();
    assert_eq!(tag_names, vec!["rotating_light", "prod"]);
    assert!(
        m0.subject
            .excerpt
            .as_deref()
            .is_some_and(|e| e.contains("OOMKilled"))
    );
    assert!(!m0.subject.issue_fields.iter().any(|f| f.name == "Message"));
    assert!(
        m0.subject
            .issue_fields
            .iter()
            .any(|f| f.name == "Priority" && f.value.contains('5'))
    );

    // Second message: default priority -> Broadcast, missing title uses message, unsafe click falls back to topic URL
    let m1 = &notifications[1];
    assert_eq!(m1.id, "xyz789uvw012");
    assert_eq!(m1.reason, NotificationReason::Broadcast);
    assert_eq!(m1.subject.title, "Cron heartbeat OK");
    assert_eq!(
        m1.subject.html_url.as_ref().map(Url::as_str),
        Some("https://ntfy.sh/topic2")
    );
    assert_eq!(m1.repository.name, "topic2");

    // LocalWatermark mark_as_read & mark_as_done succeed locally; unsubscribe unsupported
    let read_out = adapter
        .mark_as_read(
            &account,
            &ResolvedAuth::None,
            &["abc123def456".to_string()],
            &cancel,
        )
        .await;
    assert_eq!(read_out.len(), 1);
    assert!(read_out[0].result.is_ok());

    let done_out = adapter
        .mark_as_done(
            &account,
            &ResolvedAuth::None,
            &["abc123def456".to_string()],
            &cancel,
        )
        .await;
    assert_eq!(done_out.len(), 1);
    assert!(done_out[0].result.is_ok());

    assert_eq!(
        adapter
            .unsubscribe(&account, &ResolvedAuth::None, "abc123def456", &cancel)
            .await
            .unwrap_err()
            .kind,
        ErrorKind::UnsupportedCapability
    );

    let urls = adapter.account_web_urls(&account);
    assert_eq!(
        urls.settings.as_ref().map(Url::as_str),
        Some("https://ntfy.sh/app")
    );
    assert_eq!(
        urls.notifications.as_ref().map(Url::as_str),
        Some("https://ntfy.sh/topic1,topic2")
    );
    assert!(urls.profile.is_none());
    assert!(urls.pat_settings.is_none());
}

#[tokio::test]
async fn ntfy_bearer_token_and_basic_auth_headers_and_account_lookup() {
    let server = MockServer::start().await;
    let base = Url::parse(&format!("{}/", server.uri())).expect("base");
    let adapter = NtfyAdapter::with_base_url_override(fast_http(), base);
    let cancel = CancellationToken::new();

    // 1. Bearer token — MUST send exact capital `Bearer ` prefix!
    let bearer_token = "tk_ntfy_secret_token_999";
    Mock::given(method("GET"))
        .and(path("/private-alerts/auth"))
        .and(header("authorization", format!("Bearer {bearer_token}")))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"success": true})))
        .mount(&server)
        .await;

    Mock::given(method("GET"))
        .and(path("/v1/account"))
        .and(header("authorization", format!("Bearer {bearer_token}")))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "username": "alice"
        })))
        .mount(&server)
        .await;

    let bearer_info = adapter
        .fetch_authenticated_user(
            &AuthVerifyRequest {
                forge: ForgeKind::Ntfy,
                hostname: "https://ntfy.example.com/private-alerts".to_string(),
                method: AuthMethod::PersonalAccessToken,
                auth: ResolvedAuth::Token(SecretString::from(bearer_token)),
                client_id: None,
            },
            &cancel,
        )
        .await
        .expect("bearer auth");
    assert_eq!(bearer_info.user.id, "alice@private-alerts");
    assert_eq!(bearer_info.user.login, "alice");
    assert_eq!(bearer_info.platform, PlatformKind::NtfySelfHosted);

    // 2. Basic Auth — sends `Basic <base64(bob:s3cr3t)>`
    let expected_basic = format!(
        "Basic {}",
        base64::engine::general_purpose::STANDARD.encode("bob:s3cr3t")
    );
    Mock::given(method("GET"))
        .and(path("/ops-feed/auth"))
        .and(header("authorization", expected_basic.as_str()))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"success": true})))
        .mount(&server)
        .await;

    Mock::given(method("GET"))
        .and(path("/v1/account"))
        .and(header("authorization", expected_basic.as_str()))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "username": "bob"
        })))
        .mount(&server)
        .await;

    let basic_info = adapter
        .fetch_authenticated_user(
            &AuthVerifyRequest {
                forge: ForgeKind::Ntfy,
                hostname: "https://ntfy.example.com/ops-feed".to_string(),
                method: AuthMethod::PersonalAccessToken,
                auth: ResolvedAuth::Basic {
                    username: "bob".to_string(),
                    token: SecretString::from("s3cr3t"),
                },
                client_id: None,
            },
            &cancel,
        )
        .await
        .expect("basic auth");
    assert_eq!(basic_info.user.id, "bob@ops-feed");
    assert_eq!(basic_info.user.login, "bob");

    // 3. Invalid credentials on /v1/account -> 401 -> BadCredentials
    Mock::given(method("GET"))
        .and(path("/public-but-bad-token/auth"))
        .and(header("authorization", "Bearer bad_tok"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"success": true})))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/v1/account"))
        .and(header("authorization", "Bearer bad_tok"))
        .respond_with(ResponseTemplate::new(401))
        .mount(&server)
        .await;

    let err = adapter
        .fetch_authenticated_user(
            &AuthVerifyRequest {
                forge: ForgeKind::Ntfy,
                hostname: "https://ntfy.example.com/public-but-bad-token".to_string(),
                method: AuthMethod::PersonalAccessToken,
                auth: ResolvedAuth::Token(SecretString::from("bad_tok")),
                client_id: None,
            },
            &cancel,
        )
        .await
        .unwrap_err();
    assert_eq!(err.kind, ErrorKind::BadCredentials);
}

#[test]
fn ntfy_topic_url_validation_rejects_malformed_topics() {
    assert!(parse_ntfy_topic_url("https://ntfy.sh/").is_err());
    assert!(parse_ntfy_topic_url("https://ntfy.sh/nested/path").is_err());
    assert!(parse_ntfy_topic_url("https://ntfy.sh/my-topic?since=0").is_err());
    assert!(parse_ntfy_topic_url("https://ntfy.sh/my-topic#anchor").is_err());
    assert!(parse_ntfy_topic_url("https://ntfy.sh/invalid!topic").is_err());
    assert!(parse_ntfy_topic_url("https://ntfy.sh/a,,b").is_err());
}

// ============================================================================
// Feed Adapter Contract Tests (Atom 1.0, RSS 2.0, JSON Feed 1.1)
// ============================================================================

#[tokio::test]
async fn feed_atom_releases_etag_304_and_last_modified_304() {
    let server = MockServer::start().await;
    let feed_url =
        Url::parse(&format!("{}/rust-lang/rust/releases.atom", server.uri())).expect("feed url");
    let adapter = FeedAdapter::with_feed_url_override(fast_http(), feed_url);
    let cancel = CancellationToken::new();

    let atom_xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<feed xmlns="http://www.w3.org/2005/Atom">
  <id>tag:github.com,2008:https://github.com/rust-lang/rust/releases</id>
  <link type="text/html" rel="alternate" href="https://github.com/rust-lang/rust/releases"/>
  <link type="application/atom+xml" rel="self" href="https://github.com/rust-lang/rust/releases.atom"/>
  <title>Release notes from rust</title>
  <updated>2026-12-24T10:00:00Z</updated>
  <icon>https://github.com/favicon.ico</icon>
  <entry>
    <id>tag:github.com,2008:Repository/724712/1.90.0</id>
    <updated>2026-12-24T09:30:00Z</updated>
    <link rel="alternate" type="text/html" href="https://github.com/rust-lang/rust/releases/tag/1.90.0"/>
    <title>1.90.0</title>
    <summary type="html">&lt;p&gt;Stabilizes &lt;b&gt;async closures&lt;/b&gt;.&lt;/p&gt;</summary>
    <author>
      <name>rust-release-bot</name>
      <uri>https://github.com/rust-release-bot</uri>
    </author>
    <category term="release"/>
    <category term="compiler"/>
  </entry>
</feed>"#;

    // 1. Initial fetch (both enrollment and first list_notifications)
    Mock::given(method("GET"))
        .and(path("/rust-lang/rust/releases.atom"))
        .and(header_exists("accept"))
        .respond_with(
            ResponseTemplate::new(200)
                .insert_header("etag", "\"atom-v1\"")
                .insert_header("last-modified", "Thu, 24 Dec 2026 10:00:00 GMT")
                .set_body_string(atom_xml),
        )
        .up_to_n_times(2)
        .mount(&server)
        .await;

    let info = adapter
        .fetch_authenticated_user(
            &AuthVerifyRequest {
                forge: ForgeKind::Feed,
                hostname: "https://github.com/rust-lang/rust/releases.atom".to_string(),
                method: AuthMethod::None,
                auth: ResolvedAuth::None,
                client_id: None,
            },
            &cancel,
        )
        .await
        .expect("fetch atom user");
    assert_eq!(
        info.user.id,
        "https://github.com/rust-lang/rust/releases.atom"
    );
    assert_eq!(info.user.login, "Release notes from rust");
    assert_eq!(
        info.user.avatar_url.as_ref().map(Url::as_str),
        Some("https://github.com/favicon.ico")
    );
    assert_eq!(info.platform, PlatformKind::Feed);

    let account = make_account(
        ForgeKind::Feed,
        "https://github.com/rust-lang/rust/releases.atom",
        AuthMethod::None,
        info.platform,
        info.user,
    );

    let fetched = adapter
        .list_notifications(&account, &ResolvedAuth::None, &default_list_opts(), &cancel)
        .await
        .expect("list atom");

    let (notifications, etag, last_modified) = match fetched {
        ListNotificationsOutcome::Fetched {
            notifications,
            etag,
            last_modified,
            ..
        } => (notifications, etag, last_modified),
        ListNotificationsOutcome::NotModified { .. } => panic!("expected Fetched"),
        _ => panic!("unexpected ListNotificationsOutcome"),
    };
    assert_eq!(etag.as_deref(), Some("\"atom-v1\""));
    assert_eq!(
        last_modified.as_deref(),
        Some("Thu, 24 Dec 2026 10:00:00 GMT")
    );
    assert_eq!(notifications.len(), 1);

    let item = &notifications[0];
    assert_eq!(item.id, "tag:github.com,2008:Repository/724712/1.90.0");
    assert!(item.unread);
    assert_eq!(item.reason, NotificationReason::Broadcast);
    assert_eq!(item.subject.subject_type, SubjectType::Release);
    assert_eq!(item.subject.tag_name.as_deref(), Some("1.90.0"));
    assert_eq!(item.subject.title, "1.90.0");
    assert_eq!(
        item.subject.html_url.as_ref().map(Url::as_str),
        Some("https://github.com/rust-lang/rust/releases/tag/1.90.0")
    );
    assert_eq!(
        item.subject.author.as_ref().map(|a| a.login.as_str()),
        Some("rust-release-bot")
    );
    assert_eq!(item.subject.labels.len(), 2);
    assert_eq!(item.repository.name, "Release notes from rust");
    assert_eq!(
        item.repository.html_url.as_str(),
        "https://github.com/rust-lang/rust/releases"
    );
    assert_eq!(item.repository.owner.login, "github.com");

    // 2. Conditional poll with If-None-Match -> 304 Not Modified
    Mock::given(method("GET"))
        .and(path("/rust-lang/rust/releases.atom"))
        .and(header("if-none-match", "\"atom-v1\""))
        .respond_with(ResponseTemplate::new(304).insert_header("etag", "\"atom-v1\""))
        .up_to_n_times(1)
        .mount(&server)
        .await;

    let mut etag_opts = default_list_opts();
    etag_opts.if_none_match = etag;
    let res_304 = adapter
        .list_notifications(&account, &ResolvedAuth::None, &etag_opts, &cancel)
        .await
        .expect("etag 304");
    assert!(matches!(
        res_304,
        ListNotificationsOutcome::NotModified {
            etag: Some(ref e),
            ..
        } if e == "\"atom-v1\""
    ));

    // 3. Conditional poll with If-Modified-Since -> 304 Not Modified
    Mock::given(method("GET"))
        .and(path("/rust-lang/rust/releases.atom"))
        .and(header_regex(
            "if-modified-since",
            "^Thu, 24 Dec 2026 10:00:00 GMT$",
        ))
        .respond_with(ResponseTemplate::new(304))
        .up_to_n_times(1)
        .mount(&server)
        .await;

    let mut lm_opts = default_list_opts();
    lm_opts.if_modified_since = last_modified;
    let res_lm_304 = adapter
        .list_notifications(&account, &ResolvedAuth::None, &lm_opts, &cancel)
        .await
        .expect("last-modified 304");
    assert!(matches!(
        res_lm_304,
        ListNotificationsOutcome::NotModified {
            last_modified: Some(ref lm),
            ..
        } if lm == "Thu, 24 Dec 2026 10:00:00 GMT"
    ));

    // 4. LocalWatermark mark_as_read/mark_as_done + unsupported unsubscribe + web URLs
    assert!(
        adapter
            .mark_as_read(
                &account,
                &ResolvedAuth::None,
                std::slice::from_ref(&item.id),
                &cancel,
            )
            .await[0]
            .result
            .is_ok()
    );
    assert!(
        adapter
            .mark_as_done(
                &account,
                &ResolvedAuth::None,
                std::slice::from_ref(&item.id),
                &cancel,
            )
            .await[0]
            .result
            .is_ok()
    );
    assert_eq!(
        adapter
            .unsubscribe(&account, &ResolvedAuth::None, &item.id, &cancel)
            .await
            .unwrap_err()
            .kind,
        ErrorKind::UnsupportedCapability
    );
    let urls = adapter.account_web_urls(&account);
    assert_eq!(
        urls.notifications.as_ref().map(Url::as_str),
        Some("https://github.com/rust-lang/rust/releases.atom")
    );
    assert!(urls.profile.is_none());
    assert!(urls.settings.is_none());
}

#[tokio::test]
async fn feed_rss2_json_feed_auth_410_gone_and_javascript_link_sanitization() {
    let server = MockServer::start().await;
    let cancel = CancellationToken::new();

    // 1. RSS 2.0 with Bearer Auth AND malicious `javascript:` link sanitization
    let rss_url = Url::parse(&format!("{}/rss.xml", server.uri())).expect("rss url");
    let rss_adapter = FeedAdapter::with_feed_url_override(fast_http(), rss_url);
    let bearer = ResolvedAuth::Token(SecretString::from("feed_secret_bearer"));

    let rss_xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<rss version="2.0">
  <channel>
    <title>Security Advisories</title>
    <link>https://sec.example.com/</link>
    <description>Advisories feed</description>
    <item>
      <guid>adv-001</guid>
      <title>XSS Prevention Patch</title>
      <link>javascript:alert(document.cookie)</link>
      <pubDate>Wed, 24 Dec 2026 08:00:00 +0000</pubDate>
      <category>security</category>
      <category>cve</category>
      <category>cat3</category>
      <category>cat4</category>
      <category>cat5</category>
      <category>cat6-truncated</category>
    </item>
    <item>
      <guid>adv-002</guid>
      <title>Safe Advisory</title>
      <link>https://sec.example.com/advisories/2</link>
      <pubDate>Wed, 24 Dec 2026 09:00:00 +0000</pubDate>
    </item>
  </channel>
</rss>"#;

    Mock::given(method("GET"))
        .and(path("/rss.xml"))
        .and(header("authorization", "Bearer feed_secret_bearer"))
        .respond_with(ResponseTemplate::new(200).set_body_string(rss_xml))
        .mount(&server)
        .await;

    let rss_account = make_account(
        ForgeKind::Feed,
        "https://sec.example.com/rss.xml",
        AuthMethod::PersonalAccessToken,
        PlatformKind::Feed,
        AuthenticatedUser {
            id: "https://sec.example.com/rss.xml".to_string(),
            login: "Security Advisories".to_string(),
            name: None,
            avatar_url: None,
        },
    );

    let rss_outcome = rss_adapter
        .list_notifications(&rss_account, &bearer, &default_list_opts(), &cancel)
        .await
        .expect("rss list");
    let rss_items = match rss_outcome {
        ListNotificationsOutcome::Fetched { notifications, .. } => notifications,
        ListNotificationsOutcome::NotModified { .. } => panic!("expected Fetched"),
        _ => panic!("unexpected ListNotificationsOutcome"),
    };
    assert_eq!(rss_items.len(), 2);
    // Malicious `javascript:` link MUST be rejected (`html_url == None`, safe fallback to channel site)
    assert!(rss_items[0].subject.html_url.is_none());
    assert_eq!(
        rss_items[0].default_web_url().as_str(),
        "https://sec.example.com/"
    );
    assert_eq!(rss_items[0].subject.subject_type, SubjectType::FeedEntry);
    // Categories capped at 5
    assert_eq!(rss_items[0].subject.labels.len(), 5);
    assert_eq!(
        rss_items[1].subject.html_url.as_ref().map(Url::as_str),
        Some("https://sec.example.com/advisories/2")
    );

    // 2. JSON Feed 1.1 with Basic Auth
    let json_feed_url = Url::parse(&format!("{}/feed.json", server.uri())).expect("json feed url");
    let json_adapter = FeedAdapter::with_feed_url_override(fast_http(), json_feed_url);
    let expected_basic = format!(
        "Basic {}",
        base64::engine::general_purpose::STANDARD.encode("reader:pass123")
    );
    let basic_auth = ResolvedAuth::Basic {
        username: "reader".to_string(),
        token: SecretString::from("pass123"),
    };

    let json_feed_body = json!({
        "version": "https://jsonfeed.org/version/1.1",
        "title": "Engineering Blog",
        "home_page_url": "https://eng.example.com",
        "feed_url": "https://eng.example.com/feed.json",
        "icon": "https://eng.example.com/icon.png",
        "items": [
            {
                "id": "post-42",
                "url": "https://eng.example.com/posts/42",
                "title": "Zero-Copy Parsers in Rust",
                "summary": "How we cut allocations by 90%.",
                "date_published": "2026-12-23T15:00:00Z",
                "authors": [{"name": "Ada Lovelace", "url": "https://eng.example.com/ada"}],
                "tags": ["rust", "performance"]
            }
        ]
    });

    Mock::given(method("GET"))
        .and(path("/feed.json"))
        .and(header("authorization", expected_basic.as_str()))
        .respond_with(ResponseTemplate::new(200).set_body_json(json_feed_body))
        .mount(&server)
        .await;

    let json_account = make_account(
        ForgeKind::Feed,
        "https://eng.example.com/feed.json",
        AuthMethod::PersonalAccessToken,
        PlatformKind::Feed,
        AuthenticatedUser {
            id: "https://eng.example.com/feed.json".to_string(),
            login: "Engineering Blog".to_string(),
            name: None,
            avatar_url: None,
        },
    );

    let json_outcome = json_adapter
        .list_notifications(&json_account, &basic_auth, &default_list_opts(), &cancel)
        .await
        .expect("json feed list");
    let json_items = match json_outcome {
        ListNotificationsOutcome::Fetched { notifications, .. } => notifications,
        ListNotificationsOutcome::NotModified { .. } => panic!("expected Fetched"),
        _ => panic!("unexpected ListNotificationsOutcome"),
    };
    assert_eq!(json_items.len(), 1);
    assert_eq!(json_items[0].id, "post-42");
    assert_eq!(json_items[0].subject.title, "Zero-Copy Parsers in Rust");
    assert_eq!(
        json_items[0]
            .subject
            .author
            .as_ref()
            .map(|a| a.login.as_str()),
        Some("Ada Lovelace")
    );
    assert_eq!(
        json_items[0].subject.html_url.as_ref().map(Url::as_str),
        Some("https://eng.example.com/posts/42")
    );
    assert_eq!(json_items[0].subject.labels.len(), 2);

    // 3. HTTP 410 Gone -> ErrorKind::NotFound with status 410
    let gone_url = Url::parse(&format!("{}/gone.xml", server.uri())).expect("gone url");
    let gone_adapter = FeedAdapter::with_feed_url_override(fast_http(), gone_url);
    Mock::given(method("GET"))
        .and(path("/gone.xml"))
        .respond_with(ResponseTemplate::new(410))
        .mount(&server)
        .await;

    let gone_err = gone_adapter
        .list_notifications(
            &json_account,
            &ResolvedAuth::None,
            &default_list_opts(),
            &cancel,
        )
        .await
        .unwrap_err();
    assert_eq!(gone_err.kind, ErrorKind::NotFound);
    assert_eq!(gone_err.http_status, Some(410));
    assert!(gone_err.message.contains("410"));

    // 4. RSS 1.0 (RDF) support
    let rdf_url = Url::parse(&format!("{}/rdf.xml", server.uri())).expect("rdf url");
    let rdf_adapter = FeedAdapter::with_feed_url_override(fast_http(), rdf_url);
    let rdf_xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"
         xmlns="http://purl.org/rss/1.0/"
         xmlns:dc="http://purl.org/dc/elements/1.1/">
  <channel rdf:about="https://rdf.example.com/">
    <title>RDF News</title>
    <link>https://rdf.example.com/</link>
    <description>Classic RDF feed</description>
  </channel>
  <item rdf:about="https://rdf.example.com/item-1">
    <title>RDF Item One</title>
    <link>https://rdf.example.com/item-1</link>
    <dc:date>2026-12-22T12:00:00Z</dc:date>
  </item>
</rdf:RDF>"#;
    Mock::given(method("GET"))
        .and(path("/rdf.xml"))
        .respond_with(ResponseTemplate::new(200).set_body_string(rdf_xml))
        .mount(&server)
        .await;

    let rdf_account = make_account(
        ForgeKind::Feed,
        "https://rdf.example.com/rdf.xml",
        AuthMethod::None,
        PlatformKind::Feed,
        AuthenticatedUser {
            id: "https://rdf.example.com/rdf.xml".to_string(),
            login: "RDF News".to_string(),
            name: None,
            avatar_url: None,
        },
    );
    let rdf_outcome = rdf_adapter
        .list_notifications(
            &rdf_account,
            &ResolvedAuth::None,
            &default_list_opts(),
            &cancel,
        )
        .await
        .expect("rdf list");
    match rdf_outcome {
        ListNotificationsOutcome::Fetched { notifications, .. } => {
            assert_eq!(notifications.len(), 1);
            assert_eq!(notifications[0].subject.title, "RDF Item One");
            assert_eq!(
                notifications[0].subject.html_url.as_ref().map(Url::as_str),
                Some("https://rdf.example.com/item-1")
            );
        }
        ListNotificationsOutcome::NotModified { .. } => panic!("expected Fetched"),
        _ => panic!("unexpected ListNotificationsOutcome"),
    }
}

#[tokio::test]
async fn public_feed_follows_cross_origin_redirect_while_authenticated_feed_blocks_it() {
    let origin_server = MockServer::start().await;
    let cdn_server = MockServer::start().await;
    let cancel = CancellationToken::new();

    let cdn_feed_url = format!("{}/cdn/releases.atom", cdn_server.uri());
    let origin_feed_url = format!("{}/feed.atom", origin_server.uri());

    let atom_xml = r#"<?xml version="1.0" encoding="utf-8"?>
<feed xmlns="http://www.w3.org/2005/Atom">
  <id>tag:cdn.example.org,2026:releases</id>
  <title>Redirected Feed</title>
  <updated>2026-12-26T10:00:00Z</updated>
  <entry>
    <id>tag:cdn.example.org,2026:v1</id>
    <title>Cross-origin redirect works</title>
    <updated>2026-12-26T10:00:00Z</updated>
    <link href="https://example.org/releases/v1"/>
    <summary>Clean summary</summary>
  </entry>
</feed>"#;

    Mock::given(method("GET"))
        .and(path("/feed.atom"))
        .respond_with(ResponseTemplate::new(301).insert_header("location", cdn_feed_url.as_str()))
        .mount(&origin_server)
        .await;

    Mock::given(method("GET"))
        .and(path("/cdn/releases.atom"))
        .respond_with(ResponseTemplate::new(200).set_body_string(atom_xml))
        .mount(&cdn_server)
        .await;

    let adapter = FeedAdapter::new(fast_http());

    // 1. Public (unauthenticated) enrollment and listing succeed across origins!
    let info = adapter
        .fetch_authenticated_user(
            &AuthVerifyRequest {
                forge: ForgeKind::Feed,
                hostname: origin_feed_url.clone(),
                method: AuthMethod::None,
                auth: ResolvedAuth::None,
                client_id: None,
            },
            &cancel,
        )
        .await
        .expect("public feed redirect enrollment should succeed");
    assert_eq!(info.user.login, "Redirected Feed");

    let account = make_account(
        ForgeKind::Feed,
        &origin_feed_url,
        AuthMethod::None,
        PlatformKind::Feed,
        info.user,
    );
    let fetched = adapter
        .list_notifications(&account, &ResolvedAuth::None, &default_list_opts(), &cancel)
        .await
        .expect("public feed cross-origin redirect listing should succeed");
    match fetched {
        ListNotificationsOutcome::Fetched { notifications, .. } => {
            assert_eq!(notifications.len(), 1);
            assert_eq!(
                notifications[0].subject.title,
                "Cross-origin redirect works"
            );
            assert_eq!(
                notifications[0].subject.excerpt.as_deref(),
                Some("Clean summary")
            );
            // Summary must not be duplicated in issue_fields
            assert!(
                !notifications[0]
                    .subject
                    .issue_fields
                    .iter()
                    .any(|f| f.name == "Summary")
            );
        }
        _ => panic!("expected Fetched"),
    }

    // 2. Authenticated feed MUST still block cross-origin redirects so Bearer tokens never leak!
    let auth = ResolvedAuth::Token(SecretString::from("super-secret-bearer"));
    let err = adapter
        .list_notifications(&account, &auth, &default_list_opts(), &cancel)
        .await
        .expect_err("authenticated cross-origin redirect must be blocked");
    assert_eq!(err.kind, ErrorKind::Network);
}

#[tokio::test]
async fn feed_and_ntfy_resolve_tokenized_urls_from_resolved_auth_without_persisting_secrets() {
    let server = MockServer::start().await;
    let cancel = CancellationToken::new();

    // 1. FeedAdapter uses ResolvedAuth::WithResourceUrl so Account.hostname holds no `?token=`
    let clean_feed_url = format!("{}/private.atom", server.uri());
    let tokenized_feed_url = format!("{clean_feed_url}?token=feed_secret_xyz");

    Mock::given(method("GET"))
        .and(path("/private.atom"))
        .and(query_param("token", "feed_secret_xyz"))
        .respond_with(ResponseTemplate::new(200).set_body_string(
            r#"<?xml version="1.0" encoding="utf-8"?>
<feed xmlns="http://www.w3.org/2005/Atom">
  <id>tag:private,2026:1</id>
  <title>Private Feed</title>
  <updated>2026-12-26T10:00:00Z</updated>
  <entry>
    <id>e1</id>
    <title>Secret item</title>
    <updated>2026-12-26T10:00:00Z</updated>
  </entry>
</feed>"#,
        ))
        .mount(&server)
        .await;

    let feed_adapter = FeedAdapter::new(fast_http());
    let feed_auth = ResolvedAuth::WithResourceUrl {
        url: SecretString::from(tokenized_feed_url),
        auth: Box::new(ResolvedAuth::None),
    };
    assert!(!format!("{feed_auth:?}").contains("feed_secret_xyz"));

    let feed_account = make_account(
        ForgeKind::Feed,
        &clean_feed_url,
        AuthMethod::None,
        PlatformKind::Feed,
        AuthenticatedUser {
            id: "private-feed".to_string(),
            login: "Private Feed".to_string(),
            name: None,
            avatar_url: None,
        },
    );
    let feed_res = feed_adapter
        .list_notifications(&feed_account, &feed_auth, &default_list_opts(), &cancel)
        .await
        .expect("feed list via WithResourceUrl");
    match feed_res {
        ListNotificationsOutcome::Fetched { notifications, .. } => {
            assert_eq!(notifications.len(), 1);
            assert_eq!(notifications[0].subject.title, "Secret item");
            assert!(
                !notifications[0]
                    .repository
                    .html_url
                    .as_str()
                    .contains("feed_secret_xyz")
            );
        }
        _ => panic!("expected Fetched"),
    }

    // 2. NtfyAdapter resolves topic URL from ResolvedAuth::WithResourceUrl with Bearer inner auth
    let ntfy_topic_url = format!("{}/ops_secret_topic", server.uri());
    Mock::given(method("GET"))
        .and(path("/ops_secret_topic/json"))
        .and(query_param("poll", "1"))
        .and(query_param("since", "all"))
        .and(header("authorization", "Bearer tk_ntfy_inner"))
        .respond_with(ResponseTemplate::new(200).set_body_string(
            r#"{"id":"m1","time":1735000010,"event":"message","topic":"ops_secret_topic","title":"Ping"}"#,
        ))
        .mount(&server)
        .await;

    let ntfy_adapter = NtfyAdapter::new(fast_http());
    let ntfy_auth = ResolvedAuth::WithResourceUrl {
        url: SecretString::from(ntfy_topic_url),
        auth: Box::new(ResolvedAuth::Token(SecretString::from("tk_ntfy_inner"))),
    };
    let ntfy_account = make_account(
        ForgeKind::Ntfy,
        &format!("{}/redacted_placeholder", server.uri()),
        AuthMethod::PersonalAccessToken,
        PlatformKind::NtfySelfHosted,
        AuthenticatedUser {
            id: "ops".to_string(),
            login: "ops".to_string(),
            name: None,
            avatar_url: None,
        },
    );
    let ntfy_res = ntfy_adapter
        .list_notifications(&ntfy_account, &ntfy_auth, &default_list_opts(), &cancel)
        .await
        .expect("ntfy list via WithResourceUrl");
    match ntfy_res {
        ListNotificationsOutcome::Fetched { notifications, .. } => {
            assert_eq!(notifications.len(), 1);
            assert_eq!(notifications[0].subject.title, "Ping");
        }
        _ => panic!("expected Fetched"),
    }
}
