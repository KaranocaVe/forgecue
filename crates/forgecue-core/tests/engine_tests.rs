//! End-to-end CoreEngine integration, concurrency, recovery, and lifecycle tests.
#![allow(clippy::expect_used)]

use std::sync::Arc;
use std::time::Duration;

use chrono::Utc;
use forgecue_adapters::{
    AdapterRegistry, ForgeHttpClient, GitHubAdapter, GitLabAdapter, RetryPolicy,
};
use forgecue_core::{CoreEngine, CoreEngineOptions};
use forgecue_models::{
    ErrorKind, EventStreamItem, ForgeKind, InboxStatus, NotificationQuery, SortOrder, StateEvent,
};
use forgecue_platform::{
    AppPaths, AtomicNetworkMonitor, InMemoryCredentialStore, MockClock, RecordingUrlOpener,
};
use secrecy::SecretString;
use serde_json::json;
use tempfile::TempDir;
use tokio_util::sync::CancellationToken;
use url::Url;
use wiremock::matchers::{header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

fn fast_http() -> ForgeHttpClient {
    ForgeHttpClient::new(RetryPolicy {
        max_retries: 1,
        base_delay: Duration::from_millis(5),
        max_delay: Duration::from_millis(20),
    })
    .expect("http")
}

#[tokio::test]
async fn multi_account_sync_etag_304_actions_and_persistence_across_restart() {
    let github_server = MockServer::start().await;
    let gitlab_server = MockServer::start().await;
    let tmp = TempDir::new().expect("tmp");
    let creds = Arc::new(InMemoryCredentialStore::new());
    let url_opener = Arc::new(RecordingUrlOpener::new());

    // Seed GitHub mock
    Mock::given(method("GET"))
        .and(path("/user"))
        .respond_with(
            ResponseTemplate::new(200)
                .insert_header("x-oauth-scopes", "notifications, read:user, repo")
                .set_body_json(json!({ "id": 1, "login": "alice" })),
        )
        .mount(&github_server)
        .await;
    Mock::given(method("GET"))
        .and(path("/notifications"))
        .respond_with(
            ResponseTemplate::new(200)
                .insert_header("etag", "\"gh-v1\"")
                .insert_header("x-poll-interval", "60")
                .set_body_json(json!([
                    {
                        "id": "gh-10",
                        "unread": true,
                        "updated_at": "2026-12-24T11:00:00Z",
                        "reason": "mention",
                        "subject": {
                            "title": "Core concurrency check",
                            "type": "Issue",
                            "url": format!("{}/repos/org/repo/issues/10", github_server.uri()),
                            "latest_comment_url": null
                        },
                        "repository": {
                            "name": "repo",
                            "full_name": "org/repo",
                            "html_url": "https://github.com/org/repo",
                            "owner": { "login": "org", "type": "Organization" }
                        }
                    }
                ])),
        )
        .up_to_n_times(1)
        .mount(&github_server)
        .await;
    Mock::given(method("GET"))
        .and(path("/notifications"))
        .and(header("if-none-match", "\"gh-v1\""))
        .respond_with(ResponseTemplate::new(304))
        .mount(&github_server)
        .await;
    Mock::given(method("POST"))
        .and(path("/graphql"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "data": {
                "node0": {
                    "issue": {
                        "__typename": "Issue",
                        "number": 10,
                        "title": "Core concurrency check",
                        "url": "https://github.com/org/repo/issues/10",
                        "state": "OPEN",
                        "author": { "login": "bob", "type": "User" },
                        "comments": { "totalCount": 1, "nodes": [] },
                        "labels": { "totalCount": 0, "nodes": [] },
                        "reactions": { "totalCount": 0 },
                        "reactionGroups": []
                    }
                }
            }
        })))
        .mount(&github_server)
        .await;
    Mock::given(method("PATCH"))
        .and(path("/notifications/threads/gh-10"))
        .respond_with(ResponseTemplate::new(205))
        .mount(&github_server)
        .await;

    // Seed GitLab mock
    Mock::given(method("GET"))
        .and(path("/api/v4/user"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "id": 2,
            "username": "alice_gl"
        })))
        .mount(&gitlab_server)
        .await;
    Mock::given(method("GET"))
        .and(path("/api/v4/version"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "version": "17.0.0" })))
        .mount(&gitlab_server)
        .await;
    Mock::given(method("GET"))
        .and(path("/api/v4/personal_access_tokens/self"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "scopes": ["api"] })))
        .mount(&gitlab_server)
        .await;
    Mock::given(method("GET"))
        .and(path("/api/v4/todos"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!([
            {
                "id": 88,
                "state": "pending",
                "action_name": "assigned",
                "target_type": "Issue",
                "target_url": "https://gitlab.com/team/app/-/issues/5",
                "updated_at": "2026-12-24T12:00:00Z",
                "author": { "username": "carol" },
                "project": { "path": "app", "path_with_namespace": "team/app" },
                "target": { "iid": 5, "title": "Deploy pipeline", "state": "opened" }
            }
        ])))
        .mount(&gitlab_server)
        .await;

    let build_engine = |enable_sched: bool| {
        let http = fast_http();
        let mut reg = AdapterRegistry::new();
        reg.register(Arc::new(GitHubAdapter::with_base_url_override(
            http.clone(),
            Url::parse(&format!("{}/", github_server.uri())).expect("url"),
        )));
        reg.register(Arc::new(GitLabAdapter::with_base_url_override(
            http.clone(),
            Url::parse(&format!("{}/api/v4/", gitlab_server.uri())).expect("url"),
        )));
        let mut opts = CoreEngineOptions::with_paths(AppPaths::in_directory(tmp.path()));
        opts.credential_store = Some(creds.clone());
        opts.registry = Some(reg);
        opts.http_client = Some(http);
        opts.url_opener = Some(url_opener.clone());
        opts.enable_background_scheduler = enable_sched;
        CoreEngine::build(opts).expect("engine")
    };

    let engine = build_engine(false);
    let (init_snap, mut sub) = engine.subscribe_with_snapshot();
    assert_eq!(init_snap.total_count, 0);

    engine.start().await.expect("start");
    let gh_acct = engine
        .add_account_pat(
            ForgeKind::GitHub,
            "github.com",
            SecretString::from("ghp_123456789012345678901234567890123456"),
            None,
            None,
        )
        .await
        .expect("add gh");
    let _gl_acct = engine
        .add_account_pat(
            ForgeKind::GitLab,
            "gitlab.com",
            SecretString::from("glpat-test"),
            None,
            None,
        )
        .await
        .expect("add gl");

    // Sync #1 fetches both accounts + GraphQL enrichment for GitHub
    let snap1 = engine.sync_all(false, None).await.expect("sync 1");
    assert_eq!(snap1.total_count, 2);
    assert_eq!(snap1.unread_count, 2);

    // Sync #2 hits HTTP 304 for GitHub -> preserves enriched notification
    let snap2 = engine.sync_all(false, None).await.expect("sync 2");
    assert_eq!(snap2.total_count, 2);

    // Verify query ordering (UpdatedDesc puts GitLab 12:00 before GitHub 11:00)
    let ordered = engine.query_notifications(&NotificationQuery {
        sort_order: SortOrder::UpdatedDesc,
        ..NotificationQuery::default()
    });
    assert_eq!(ordered[0].id, "88");
    assert_eq!(ordered[1].id, "gh-10");
    assert!(ordered[1].subject.enriched);

    // Open GitHub notification -> opens URL with referrer ID and marks as read
    let opened_url = engine
        .open_notification(&gh_acct.id, "gh-10", None)
        .await
        .expect("open");
    assert!(opened_url.as_str().contains("notification_referrer_id="));
    assert_eq!(url_opener.opened().len(), 1);
    assert_eq!(engine.snapshot().total_count, 1);

    // Drain at least one event from subscription
    let ev = tokio::time::timeout(Duration::from_secs(1), sub.recv())
        .await
        .expect("recv timeout")
        .expect("event");
    assert!(matches!(
        ev,
        EventStreamItem::Event(StateEvent::EngineStarted { .. })
    ));

    engine.shutdown().await.expect("shutdown");

    // Restart engine on same SQLite directory -> accounts & remaining notification persisted!
    let engine2 = build_engine(false);
    let snap_restarted = engine2.snapshot();
    assert_eq!(snap_restarted.accounts.len(), 2);
    assert_eq!(snap_restarted.total_count, 1);
    assert_eq!(
        snap_restarted.account_notifications[1].notifications[0].id,
        "88"
    );
    engine2.shutdown().await.expect("shutdown 2");
}

#[tokio::test]
async fn sleep_wake_offline_and_concurrent_account_removal_safety() {
    let github_server = MockServer::start().await;
    let tmp = TempDir::new().expect("tmp");
    let creds = Arc::new(InMemoryCredentialStore::new());
    let net = Arc::new(AtomicNetworkMonitor::new(true));
    let clock = Arc::new(MockClock::new(Utc::now()));

    Mock::given(method("GET"))
        .and(path("/user"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "id": 9, "login": "dev" })))
        .mount(&github_server)
        .await;
    // Slow notification endpoint so we can remove the account mid-flight!
    Mock::given(method("GET"))
        .and(path("/notifications"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_delay(Duration::from_millis(120))
                .set_body_json(json!([])),
        )
        .mount(&github_server)
        .await;

    let http = fast_http();
    let mut reg = AdapterRegistry::new();
    reg.register(Arc::new(GitHubAdapter::with_base_url_override(
        http.clone(),
        Url::parse(&format!("{}/", github_server.uri())).expect("url"),
    )));

    let mut opts = CoreEngineOptions::with_paths(AppPaths::in_directory(tmp.path()));
    opts.in_memory_storage = true;
    opts.credential_store = Some(creds);
    opts.registry = Some(reg);
    opts.http_client = Some(http);
    opts.clock = Some(clock);
    opts.network_monitor = Some(net.clone());
    opts.enable_background_scheduler = true;

    let engine = CoreEngine::build(opts).expect("engine");
    engine.start().await.expect("start");

    let acct = engine
        .add_account_pat(
            ForgeKind::GitHub,
            "github.com",
            SecretString::from("ghp_123456789012345678901234567890123456"),
            None,
            None,
        )
        .await
        .expect("add");

    // Start an in-flight sync, then immediately delete the account while it's running
    let eng_sync = Arc::clone(&engine);
    let aid = acct.id.clone();
    let sync_handle = tokio::spawn(async move { eng_sync.sync_account(&aid, true, None).await });
    tokio::time::sleep(Duration::from_millis(20)).await;
    assert!(engine.remove_account(&acct.id).await.expect("remove"));
    let _ = sync_handle.await;

    // Account must remain gone with zero resurrected notifications
    assert_eq!(engine.list_accounts().len(), 0);
    assert_eq!(engine.snapshot().total_count, 0);

    // Offline transition -> Offline status
    engine.notify_network_change(false);
    assert_eq!(engine.snapshot().status, InboxStatus::Offline);

    // Sleep -> paused; Wake -> resumed
    engine.notify_network_change(true);
    engine.notify_system_sleep();
    assert!(engine.snapshot().is_paused);
    engine.notify_system_wake();
    assert!(!engine.snapshot().is_paused);

    // Cooperative cancellation during sync
    let cancel = CancellationToken::new();
    cancel.cancel();
    let res = engine.sync_account(&acct.id, true, Some(&cancel)).await;
    assert!(res.is_ok() || res.is_err_and(|e| e.kind == ErrorKind::Cancelled));

    engine.shutdown().await.expect("shutdown");
    assert!(
        engine
            .sync_all(false, None)
            .await
            .is_err_and(|e| e.kind == ErrorKind::NotRunning)
    );
}

#[tokio::test]
async fn live_discovered_regressions_rate_limit_304_recovery_detailed_toggle_and_cancel() {
    let github_server = MockServer::start().await;
    let tmp = TempDir::new().expect("tmp");
    let creds = Arc::new(InMemoryCredentialStore::new());
    let net = Arc::new(AtomicNetworkMonitor::new(true));

    Mock::given(method("GET"))
        .and(path("/user"))
        .respond_with(
            ResponseTemplate::new(200)
                .insert_header("x-oauth-scopes", "notifications, read:user, repo")
                .set_body_json(json!({ "id": 77, "login": "tester" })),
        )
        .mount(&github_server)
        .await;

    // 1. First poll returns 200 OK with healthy remaining quota (4999) + future x-ratelimit-reset
    let future_reset = (Utc::now() + chrono::Duration::hours(1))
        .timestamp()
        .to_string();
    Mock::given(method("GET"))
        .and(path("/notifications"))
        .respond_with(
            ResponseTemplate::new(200)
                .insert_header("etag", "\"etag-1\"")
                .insert_header("x-ratelimit-remaining", "4999")
                .insert_header("x-ratelimit-reset", future_reset.as_str())
                .set_body_json(json!([
                    {
                        "id": "n-1",
                        "unread": true,
                        "updated_at": "2026-12-24T12:00:00Z",
                        "reason": "mention",
                        "subject": {
                            "title": "Regression test issue",
                            "type": "Issue",
                            "url": format!("{}/repos/org/repo/issues/1", github_server.uri()),
                            "latest_comment_url": null
                        },
                        "repository": {
                            "name": "repo",
                            "full_name": "org/repo",
                            "html_url": "https://github.com/org/repo",
                            "owner": { "login": "org", "type": "Organization" }
                        }
                    }
                ])),
        )
        .up_to_n_times(1)
        .mount(&github_server)
        .await;

    // 2. Second poll fails transiently with HTTP 500 (on non-forced conditional request)
    Mock::given(method("GET"))
        .and(path("/notifications"))
        .and(header("if-none-match", "\"etag-1\""))
        .respond_with(ResponseTemplate::new(500))
        .up_to_n_times(1)
        .mount(&github_server)
        .await;

    // 3. Third poll succeeds with 304 Not Modified -> MUST clear error & restore persisted notifications!
    Mock::given(method("GET"))
        .and(path("/notifications"))
        .and(header("if-none-match", "\"etag-1\""))
        .respond_with(
            ResponseTemplate::new(304)
                .insert_header("x-ratelimit-remaining", "4998")
                .insert_header("x-ratelimit-reset", future_reset.as_str()),
        )
        .up_to_n_times(1)
        .mount(&github_server)
        .await;

    // 4. After toggling detailed_notifications=true, checkpoint fingerprint changes so NO if-none-match is sent
    Mock::given(method("GET"))
        .and(path("/notifications"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!([
            {
                "id": "n-1",
                "unread": true,
                "updated_at": "2026-12-24T12:00:00Z",
                "reason": "mention",
                "subject": {
                    "title": "Regression test issue",
                    "type": "Issue",
                    "url": format!("{}/repos/org/repo/issues/1", github_server.uri()),
                    "latest_comment_url": null
                },
                "repository": {
                    "name": "repo",
                    "full_name": "org/repo",
                    "html_url": "https://github.com/org/repo",
                    "owner": { "login": "org", "type": "Organization" }
                }
            }
        ])))
        .mount(&github_server)
        .await;

    Mock::given(method("POST"))
        .and(path("/graphql"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "data": {
                "node0": {
                    "issue": {
                        "__typename": "Issue",
                        "number": 1,
                        "title": "Regression test issue",
                        "url": "https://github.com/org/repo/issues/1",
                        "state": "OPEN",
                        "author": { "login": "bob", "type": "User" },
                        "comments": { "totalCount": 2, "nodes": [] },
                        "labels": { "totalCount": 0, "nodes": [] },
                        "reactions": { "totalCount": 0 },
                        "reactionGroups": []
                    }
                }
            }
        })))
        .mount(&github_server)
        .await;

    let http = fast_http();
    let mut reg = AdapterRegistry::new();
    reg.register(Arc::new(GitHubAdapter::with_base_url_override(
        http.clone(),
        Url::parse(&format!("{}/", github_server.uri())).expect("url"),
    )));
    let mut opts = CoreEngineOptions::with_paths(AppPaths::in_directory(tmp.path()));
    opts.credential_store = Some(creds);
    opts.registry = Some(reg);
    opts.http_client = Some(http);
    opts.network_monitor = Some(net);
    opts.enable_background_scheduler = false;

    let engine = CoreEngine::build(opts).expect("engine");
    engine.start().await.expect("start");

    // Calling notify_network_change(true) when already online must NOT enter recovery mode
    engine.notify_network_change(true);
    assert!(!engine.snapshot().is_recovering);

    // Disable detailed notifications first to test toggle false -> true later
    let mut cfg = engine.config();
    cfg.settings.detailed_notifications = false;
    engine.update_config(&cfg).expect("update config");

    engine
        .add_account_pat(
            ForgeKind::GitHub,
            "github.com",
            SecretString::from("ghp_123456789012345678901234567890123456"),
            None,
            None,
        )
        .await
        .expect("add");

    // Sync #1: 200 OK with x-ratelimit-remaining=4999 + future reset
    let s1 = engine.sync_all(false, None).await.expect("sync 1");
    assert_eq!(s1.total_count, 1);
    assert!(
        !s1.account_notifications[0].notifications[0]
            .subject
            .enriched
    );

    // Sync #2 (non-forced!): MUST NOT be skipped by healthy x-ratelimit-reset -> hits 500 error
    let s2 = engine.sync_all(false, None).await.expect("sync 2");
    assert_eq!(s2.status, InboxStatus::Error);
    assert!(s2.account_notifications[0].error.is_some());

    // Sync #3 (non-forced!): hits 304 Not Modified -> MUST clear error and restore persisted notification
    let s3 = engine.sync_all(false, None).await.expect("sync 3");
    assert_eq!(s3.status, InboxStatus::Success);
    assert!(s3.account_notifications[0].error.is_none());
    assert_eq!(s3.total_count, 1);

    // Toggle detailed_notifications=true -> fresh fingerprint bypasses old 304 ETag and enriches!
    let mut cfg2 = engine.config();
    cfg2.settings.detailed_notifications = true;
    engine.update_config(&cfg2).expect("enable detailed");
    let s4 = engine.sync_all(false, None).await.expect("sync 4");
    assert_eq!(s4.total_count, 1);
    assert!(
        s4.account_notifications[0].notifications[0]
            .subject
            .enriched
    );

    // Cancelled sync_all MUST propagate ErrorKind::Cancelled
    let cancel = CancellationToken::new();
    cancel.cancel();
    let cancel_res = engine.sync_all(true, Some(&cancel)).await;
    assert!(cancel_res.is_err_and(|e| e.kind == ErrorKind::Cancelled));
    assert_ne!(engine.snapshot().status, InboxStatus::Loading);

    engine.shutdown().await.expect("shutdown");
}

#[tokio::test]
async fn dropping_engine_without_shutdown_releases_strong_refs_and_stops_schedulers() {
    let tmp = TempDir::new().expect("tmp");
    let mut opts = CoreEngineOptions::with_paths(AppPaths::in_directory(tmp.path()));
    opts.in_memory_storage = true;
    opts.in_memory_config = true;
    opts.credential_store = Some(Arc::new(InMemoryCredentialStore::new()));
    opts.enable_background_scheduler = true;

    let engine = CoreEngine::build(opts).expect("engine");
    engine.start().await.expect("start");
    let weak = Arc::downgrade(&engine);
    // Drop WITHOUT calling engine.shutdown().await
    drop(engine);

    // Yield to let aborted/weak-exiting background tasks settle
    tokio::time::sleep(Duration::from_millis(30)).await;
    assert!(
        weak.upgrade().is_none(),
        "background scheduler tasks must not retain strong Arc<CoreEngine> cycles"
    );
}

#[tokio::test]
async fn in_memory_ephemeral_engines_do_not_collide_on_config() {
    let tmp = TempDir::new().expect("tmp");
    let mk = || {
        let mut opts = CoreEngineOptions::with_paths(AppPaths::in_directory(tmp.path()));
        opts.in_memory_storage = true;
        opts.in_memory_config = true;
        opts.credential_store = Some(Arc::new(InMemoryCredentialStore::new()));
        opts.enable_background_scheduler = false;
        CoreEngine::build(opts).expect("engine")
    };
    let e1 = mk();
    let e2 = mk();

    let mut cfg = e1.config();
    cfg.settings.participating = true;
    e1.update_config(&cfg).expect("update e1");

    assert!(e1.config().settings.participating);
    assert!(!e2.config().settings.participating);
}

#[tokio::test]
async fn local_watermark_read_resurfacing_hybrid_done_and_public_enrollment() {
    use std::sync::Mutex as StdMutex;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use async_trait::async_trait;
    use forgecue_adapters::{
        AccountWebUrls, ActionOutcome, AuthVerifyRequest, AuthenticatedAccountInfo, ForgeAdapter,
        ListNotificationsOptions, ListNotificationsOutcome, ResolvedAuth, UrlResolveIntent,
    };
    use forgecue_models::{
        AccountDeliveryPolicy, AuthMethod, AuthenticatedUser, ContainerKind, GroupBy,
        InboxCategory, Notification, NotificationQuery, NotificationReason, PlatformKind,
        Repository, RepositoryOwner, SortOrder, SourceCategory, Subject, SubjectType, Urgency,
        UserType,
    };

    struct WatermarkTestAdapter {
        forge: ForgeKind,
        platform: PlatformKind,
        items: StdMutex<Vec<(String, chrono::DateTime<Utc>)>>,
        fail_sync: StdMutex<bool>,
        remote_read_calls: AtomicUsize,
        remote_done_calls: AtomicUsize,
        remote_resolve_calls: AtomicUsize,
    }

    #[async_trait]
    impl ForgeAdapter for WatermarkTestAdapter {
        fn forge_kind(&self) -> ForgeKind {
            self.forge.clone()
        }
        fn validate_hostname(&self, hostname: &str) -> Result<String, forgecue_models::CoreError> {
            Ok(hostname.trim().to_string())
        }
        fn validate_token(&self, _token: &str) -> Result<(), forgecue_models::CoreError> {
            Ok(())
        }
        async fn fetch_authenticated_user(
            &self,
            _req: &AuthVerifyRequest,
            _cancel: &CancellationToken,
        ) -> Result<AuthenticatedAccountInfo, forgecue_models::CoreError> {
            Ok(AuthenticatedAccountInfo {
                user: AuthenticatedUser {
                    id: "u1".to_string(),
                    login: "tester".to_string(),
                    name: Some("Tester".to_string()),
                    avatar_url: None,
                },
                platform: self.platform.clone(),
                version: None,
                scopes: vec![],
                resolved_cli_identity: None,
            })
        }
        async fn list_notifications(
            &self,
            account: &forgecue_models::Account,
            _auth: &ResolvedAuth,
            _options: &ListNotificationsOptions,
            _cancel: &CancellationToken,
        ) -> Result<ListNotificationsOutcome, forgecue_models::CoreError> {
            if *self.fail_sync.lock().expect("lock") {
                return Err(forgecue_models::CoreError::new(
                    ErrorKind::BadCredentials,
                    "expired token",
                ));
            }
            let items = self.items.lock().expect("lock").clone();
            let notifications = items
                .into_iter()
                .map(|(id, updated_at)| {
                    let mut subject = match self.forge {
                        ForgeKind::Feed => {
                            let mut s =
                                Subject::base("Release v1.0", SubjectType::Release, None, None);
                            s.urgency = Some(Urgency::Low);
                            s.html_url = Some(
                                Url::parse("https://example.com/shared/release/1").expect("url"),
                            );
                            s
                        }
                        ForgeKind::Gotify => {
                            let mut s =
                                Subject::base("Backup warning", SubjectType::Message, None, None);
                            s.urgency = Some(Urgency::High);
                            s
                        }
                        _ => {
                            let mut s =
                                Subject::base("Fatal crash", SubjectType::Alert, None, None);
                            s.urgency = Some(Urgency::Urgent);
                            s.html_url = Some(
                                Url::parse("https://example.com/shared/release/1?utm_source=test")
                                    .expect("url"),
                            );
                            s
                        }
                    };
                    subject.enriched = true;
                    let (reason, kind) = match self.forge {
                        ForgeKind::Feed => (NotificationReason::Broadcast, ContainerKind::Feed),
                        ForgeKind::Gotify => {
                            (NotificationReason::Alert, ContainerKind::Application)
                        }
                        _ => (NotificationReason::Alert, ContainerKind::Project),
                    };
                    Notification {
                        id,
                        account_id: account.id.clone(),
                        forge: self.forge.clone(),
                        unread: true,
                        updated_at,
                        reason,
                        subject,
                        repository: Repository {
                            name: "svc".to_string(),
                            full_name: "org/svc".to_string(),
                            html_url: Url::parse("https://example.com/org/svc").expect("url"),
                            owner: RepositoryOwner {
                                login: "org".to_string(),
                                avatar_url: None,
                                user_type: UserType::Organization,
                            },
                            kind,
                        },
                        order: 0,
                        forge_metadata: None,
                    }
                })
                .collect();
            Ok(ListNotificationsOutcome::Fetched {
                notifications,
                etag: None,
                last_modified: None,
                poll_interval_secs: None,
                rate_limit_reset_at: None,
                sso_required: false,
            })
        }
        async fn mark_as_read(
            &self,
            _account: &forgecue_models::Account,
            _auth: &ResolvedAuth,
            ids: &[String],
            _cancel: &CancellationToken,
        ) -> Vec<ActionOutcome> {
            self.remote_read_calls.fetch_add(1, Ordering::SeqCst);
            ActionOutcome::all_ok(ids)
        }
        async fn mark_as_done(
            &self,
            _account: &forgecue_models::Account,
            _auth: &ResolvedAuth,
            ids: &[String],
            _cancel: &CancellationToken,
        ) -> Vec<ActionOutcome> {
            self.remote_done_calls.fetch_add(1, Ordering::SeqCst);
            ActionOutcome::all_ok(ids)
        }
        async fn resolve_notifications(
            &self,
            _account: &forgecue_models::Account,
            _auth: &ResolvedAuth,
            notifications: &[Notification],
            _cancel: &CancellationToken,
        ) -> Vec<ActionOutcome> {
            self.remote_resolve_calls.fetch_add(1, Ordering::SeqCst);
            let ids: Vec<String> = notifications.iter().map(|n| n.id.clone()).collect();
            ActionOutcome::all_ok(&ids)
        }
        async fn unsubscribe(
            &self,
            _account: &forgecue_models::Account,
            _auth: &ResolvedAuth,
            _id: &str,
            _cancel: &CancellationToken,
        ) -> Result<(), forgecue_models::CoreError> {
            Err(forgecue_models::CoreError::unsupported("unsupported"))
        }
        async fn resolve_notification_url(
            &self,
            _account: &forgecue_models::Account,
            _auth: &ResolvedAuth,
            notification: &Notification,
            _intent: UrlResolveIntent,
            _cancel: &CancellationToken,
        ) -> Result<Url, forgecue_models::CoreError> {
            Ok(notification.default_web_url())
        }
        fn account_web_urls(&self, _account: &forgecue_models::Account) -> AccountWebUrls {
            AccountWebUrls::default()
        }
    }

    let tmp = TempDir::new().expect("tmp");
    let creds = Arc::new(InMemoryCredentialStore::new());
    let t1 = Utc::now();
    let t2 = t1 + chrono::Duration::seconds(120);

    let feed_adapter = Arc::new(WatermarkTestAdapter {
        forge: ForgeKind::Feed,
        platform: PlatformKind::Feed,
        items: StdMutex::new(vec![("entry-1".to_string(), t1)]),
        fail_sync: StdMutex::new(false),
        remote_read_calls: AtomicUsize::new(0),
        remote_done_calls: AtomicUsize::new(0),
        remote_resolve_calls: AtomicUsize::new(0),
    });
    let sentry_adapter = Arc::new(WatermarkTestAdapter {
        forge: ForgeKind::Sentry,
        platform: PlatformKind::SentryCloud,
        items: StdMutex::new(vec![("err-1".to_string(), t1)]),
        fail_sync: StdMutex::new(false),
        remote_read_calls: AtomicUsize::new(0),
        remote_done_calls: AtomicUsize::new(0),
        remote_resolve_calls: AtomicUsize::new(0),
    });
    let gotify_adapter = Arc::new(WatermarkTestAdapter {
        forge: ForgeKind::Gotify,
        platform: PlatformKind::Gotify,
        items: StdMutex::new(vec![("msg-1".to_string(), t1)]),
        fail_sync: StdMutex::new(false),
        remote_read_calls: AtomicUsize::new(0),
        remote_done_calls: AtomicUsize::new(0),
        remote_resolve_calls: AtomicUsize::new(0),
    });

    let mut reg = AdapterRegistry::new();
    reg.register(Arc::clone(&feed_adapter) as Arc<dyn ForgeAdapter>);
    reg.register(Arc::clone(&sentry_adapter) as Arc<dyn ForgeAdapter>);
    reg.register(Arc::clone(&gotify_adapter) as Arc<dyn ForgeAdapter>);

    let mut opts = CoreEngineOptions::with_paths(AppPaths::in_directory(tmp.path()));
    opts.credential_store = Some(Arc::clone(&creds) as Arc<dyn forgecue_platform::CredentialStore>);
    opts.registry = Some(reg);
    opts.enable_background_scheduler = false;
    let engine = CoreEngine::build(opts).expect("engine");
    engine.start().await.expect("start");

    // 1. Public Feed enrollment stores ZERO credentials and defaults to quiet OS alerts (notify_os = false)!
    let feed_acct = engine
        .add_account_public(ForgeKind::Feed, "https://example.com/releases.atom", None)
        .await
        .expect("add public feed");
    assert_eq!(feed_acct.method, AuthMethod::None);
    assert!(feed_acct.credential_key().is_none());
    assert!(!feed_acct.effective_delivery_policy().notify_os);

    // 2. Sentry (LocalDismiss Done + explicit remote Resolve) and Gotify (LocalWatermark Read + DeleteRemote Done)
    let sentry_acct = engine
        .add_account_pat(
            ForgeKind::Sentry,
            "sentry.io",
            SecretString::from("sntryu_token"),
            None,
            None,
        )
        .await
        .expect("add sentry");
    let gotify_acct = engine
        .add_account_pat(
            ForgeKind::Gotify,
            "https://push.example.com",
            SecretString::from("C_gotify_token"),
            None,
            None,
        )
        .await
        .expect("add gotify");

    // Initial sync brings all 3 items across Feed, Sentry, and Gotify
    let snap1 = engine.sync_all(true, None).await.expect("sync1");
    assert_eq!(snap1.total_count, 3);
    assert_eq!(snap1.unread_count, 3);
    assert_eq!(snap1.badge_count, 3);
    assert_eq!(snap1.urgent_unread_count, 2); // Sentry Urgent + Gotify High
    assert_eq!(snap1.failed_account_count, 0);

    // Facets expose authoritative categories, forges, source_categories, urgencies
    let facets = engine.facet_counts();
    assert_eq!(facets.categories.get(&InboxCategory::Alerts), Some(&2));
    assert_eq!(facets.categories.get(&InboxCategory::Feeds), Some(&1));
    assert_eq!(facets.forges.get(&ForgeKind::Sentry), Some(&1));
    assert_eq!(
        facets.source_categories.get(&SourceCategory::Observability),
        Some(&1)
    );
    assert_eq!(facets.urgencies.get(&Urgency::Urgent), Some(&1));

    // Generalized grouping by Urgency & cross-source canonical URL deduplication
    let mut u_query = NotificationQuery {
        group_by: GroupBy::Urgency,
        sort_order: SortOrder::UrgencyThenUpdated,
        ..NotificationQuery::default()
    };
    let u_groups = engine.query_groups(&u_query);
    assert_eq!(u_groups[0].key, "urgency:urgent");
    assert_eq!(u_groups[0].notifications[0].forge, ForgeKind::Sentry);

    u_query.deduplicate_by_url = true;
    let deduped = engine.query_notifications(&u_query);
    // Feed and Sentry share canonical URL (ignoring utm_source); Sentry's higher urgency wins!
    assert_eq!(deduped.len(), 2);
    assert!(deduped.iter().any(|n| n.forge == ForgeKind::Sentry));
    assert!(!deduped.iter().any(|n| n.forge == ForgeKind::Feed));

    // Account-scoped container summaries keep 3 accounts distinct even with identical "org/svc" name!
    let containers = engine.container_summaries();
    assert_eq!(containers.len(), 3);

    // Excluding Feed from badge updates badge_count without hiding it from unread_count
    engine
        .set_account_delivery_policy(
            &feed_acct.id,
            Some(AccountDeliveryPolicy {
                include_in_badge: false,
                notify_os: false,
                min_notify_urgency: None,
            }),
        )
        .await
        .expect("set policy");
    let snap_policy = engine.snapshot();
    assert_eq!(snap_policy.unread_count, 3);
    assert_eq!(snap_policy.badge_count, 2);

    // Mark feed item as read -> NO remote call, hidden on re-sync at same timestamp t1
    engine
        .mark_as_read(&feed_acct.id, &["entry-1".to_string()], None)
        .await
        .expect("read feed");
    assert_eq!(feed_adapter.remote_read_calls.load(Ordering::SeqCst), 0);
    let snap2 = engine.sync_all(true, None).await.expect("sync2");
    assert_eq!(snap2.total_count, 2);

    // Subscribe to events, then advance Feed item to t2 -> resurfaces in inbox WITHOUT firing OS alert!
    let (_s, mut sub) = engine.subscribe_with_snapshot();
    feed_adapter.items.lock().expect("lock")[0].1 = t2;
    let snap3 = engine.sync_all(true, None).await.expect("sync3");
    assert_eq!(snap3.total_count, 3);
    let mut saw_os_alert = false;
    while let Ok(Some(forgecue_models::EventStreamItem::Event(ev))) =
        tokio::time::timeout(std::time::Duration::from_millis(30), sub.recv()).await
    {
        if matches!(
            ev,
            forgecue_models::StateEvent::NewNotificationsArrived { .. }
        ) {
            saw_os_alert = true;
        }
    }
    assert!(
        !saw_os_alert,
        "Feed account must not fire OS popup when notify_os=false"
    );

    // Global mark_all(done=true) MUST NOT call destructive remote resolve on Sentry OR remote DELETE on Gotify!
    engine.mark_all(true, None).await.expect("mark all done");
    assert_eq!(sentry_adapter.remote_done_calls.load(Ordering::SeqCst), 0);
    assert_eq!(
        sentry_adapter.remote_resolve_calls.load(Ordering::SeqCst),
        0
    );
    assert_eq!(gotify_adapter.remote_done_calls.load(Ordering::SeqCst), 0);
    assert_eq!(gotify_adapter.remote_read_calls.load(Ordering::SeqCst), 0);

    // Advance Sentry & Gotify to t2 to resurface them, then verify EXPLICIT resolve_notifications on Sentry
    // and EXPLICIT mark_as_done on Gotify DO invoke remote endpoints!
    let t3 = t2 + chrono::Duration::seconds(120);
    sentry_adapter.items.lock().expect("lock")[0].1 = t3;
    gotify_adapter.items.lock().expect("lock")[0].1 = t3;
    engine.sync_all(true, None).await.expect("sync4");

    engine
        .resolve_notifications(&sentry_acct.id, &["err-1".to_string()], None)
        .await
        .expect("explicit sentry resolve");
    assert_eq!(
        sentry_adapter.remote_resolve_calls.load(Ordering::SeqCst),
        1
    );

    // Explicit resolve on unsupported provider (Feed) returns UnsupportedCapability
    let unsub_resolve = engine
        .resolve_notifications(&feed_acct.id, &["entry-1".to_string()], None)
        .await
        .expect_err("feed cannot remote resolve");
    assert_eq!(unsub_resolve.kind, ErrorKind::UnsupportedCapability);

    // Explicit mark_as_done on Gotify calls DELETE /message/{id}
    engine
        .mark_as_done(&gotify_acct.id, &["msg-1".to_string()], None)
        .await
        .expect("explicit gotify delete");
    assert_eq!(gotify_adapter.remote_done_calls.load(Ordering::SeqCst), 1);

    // Partial failure visibility: when Sentry fails while Feed succeeds, failed_account_count == 1!
    *sentry_adapter.fail_sync.lock().expect("lock") = true;
    let snap_partial = engine.sync_all(true, None).await.expect("sync partial");
    assert_eq!(snap_partial.failed_account_count, 1);

    engine.shutdown().await.expect("shutdown");
}

#[tokio::test]
async fn p0_local_account_filters_preserve_watermarks_and_filter_containers() {
    use forgecue_adapters::{
        AccountWebUrls, ActionOutcome, AdapterRegistry, AuthVerifyRequest,
        AuthenticatedAccountInfo, ForgeAdapter, ListNotificationsOptions, ListNotificationsOutcome,
        ResolvedAuth, UrlResolveIntent,
    };
    use forgecue_models::{
        AuthenticatedUser, ContainerKind, Notification, NotificationQuery, NotificationReason,
        PlatformKind, Repository, RepositoryOwner, Subject, SubjectType, UserType,
    };

    struct FeedStub {
        t: chrono::DateTime<Utc>,
    }
    #[async_trait::async_trait]
    impl ForgeAdapter for FeedStub {
        fn forge_kind(&self) -> ForgeKind {
            ForgeKind::Feed
        }
        fn validate_hostname(&self, h: &str) -> Result<String, forgecue_models::CoreError> {
            Ok(h.trim().to_string())
        }
        fn validate_token(&self, _: &str) -> Result<(), forgecue_models::CoreError> {
            Ok(())
        }
        async fn fetch_authenticated_user(
            &self,
            req: &AuthVerifyRequest,
            _: &CancellationToken,
        ) -> Result<AuthenticatedAccountInfo, forgecue_models::CoreError> {
            Ok(AuthenticatedAccountInfo {
                user: AuthenticatedUser {
                    id: req.hostname.clone(),
                    login: req.hostname.clone(),
                    name: None,
                    avatar_url: None,
                },
                platform: PlatformKind::Feed,
                version: None,
                scopes: vec![],
                resolved_cli_identity: None,
            })
        }
        async fn list_notifications(
            &self,
            account: &forgecue_models::Account,
            _: &ResolvedAuth,
            _: &ListNotificationsOptions,
            _: &CancellationToken,
        ) -> Result<ListNotificationsOutcome, forgecue_models::CoreError> {
            let repo_name = format!("feed/{}", account.user.id);
            Ok(ListNotificationsOutcome::Fetched {
                notifications: vec![Notification {
                    id: format!("entry-{}", account.user.id),
                    account_id: account.id.clone(),
                    forge: ForgeKind::Feed,
                    unread: true,
                    updated_at: self.t,
                    reason: NotificationReason::Broadcast,
                    subject: Subject::base("Release", SubjectType::Release, None, None),
                    repository: Repository {
                        name: account.user.id.clone(),
                        full_name: repo_name,
                        html_url: Url::parse("https://example.com/feed").expect("url"),
                        owner: RepositoryOwner {
                            login: "feed".to_string(),
                            avatar_url: None,
                            user_type: UserType::User,
                        },
                        kind: ContainerKind::Feed,
                    },
                    order: 0,
                    forge_metadata: None,
                }],
                etag: None,
                last_modified: None,
                poll_interval_secs: None,
                rate_limit_reset_at: None,
                sso_required: false,
            })
        }
        async fn mark_as_read(
            &self,
            _: &forgecue_models::Account,
            _: &ResolvedAuth,
            ids: &[String],
            _: &CancellationToken,
        ) -> Vec<ActionOutcome> {
            ActionOutcome::all_ok(ids)
        }
        async fn mark_as_done(
            &self,
            _: &forgecue_models::Account,
            _: &ResolvedAuth,
            ids: &[String],
            _: &CancellationToken,
        ) -> Vec<ActionOutcome> {
            ActionOutcome::all_ok(ids)
        }
        async fn unsubscribe(
            &self,
            _: &forgecue_models::Account,
            _: &ResolvedAuth,
            _: &str,
            _: &CancellationToken,
        ) -> Result<(), forgecue_models::CoreError> {
            Err(forgecue_models::CoreError::unsupported("unsupported"))
        }
        async fn resolve_notification_url(
            &self,
            _: &forgecue_models::Account,
            _: &ResolvedAuth,
            n: &Notification,
            _: UrlResolveIntent,
            _: &CancellationToken,
        ) -> Result<Url, forgecue_models::CoreError> {
            Ok(n.default_web_url())
        }
        fn account_web_urls(&self, _: &forgecue_models::Account) -> AccountWebUrls {
            AccountWebUrls::default()
        }
    }

    let tmp = TempDir::new().expect("tmp");
    let mut reg = AdapterRegistry::new();
    let t = Utc::now();
    reg.register(Arc::new(FeedStub { t }));

    let mut opts = CoreEngineOptions::with_paths(AppPaths::in_directory(tmp.path()));
    opts.credential_store = Some(Arc::new(InMemoryCredentialStore::new()));
    opts.registry = Some(reg);
    opts.enable_background_scheduler = false;
    let engine = CoreEngine::build(opts).expect("engine");
    engine.start().await.expect("start");

    let a1 = engine
        .add_account_public(ForgeKind::Feed, "https://example.com/a.xml", None)
        .await
        .expect("a1");
    let a2 = engine
        .add_account_public(ForgeKind::Feed, "https://example.com/b.xml", None)
        .await
        .expect("a2");
    engine.sync_all(true, None).await.expect("sync1");

    // Mark a1's feed entry as read -> writes SQLite local_watermarks
    engine
        .mark_as_read(&a1.id, &[format!("entry-{}", a1.user.id)], None)
        .await
        .expect("mark read");

    // P0-1 regression: setting local account filters MUST NOT delete local_watermarks!
    engine
        .set_local_account_filters(vec![a2.id.clone()])
        .await
        .expect("set filters");

    // Container summaries must respect local_account_filters
    let summaries = engine.container_summaries();
    assert_eq!(summaries.len(), 1);
    assert_eq!(summaries[0].account_id, a2.id);

    // P0-3 regression: NotificationQuery::default() honors filters.accounts!
    let mut q = NotificationQuery::default();
    assert!(q.apply_account_filter);
    q.filters.accounts = vec![a2.id.clone()];
    let filtered = engine.query_notifications(&q);
    assert_eq!(filtered.len(), 1);
    assert_eq!(filtered[0].account_id, a2.id);

    // Clear filter and re-sync: a1's read watermark must still be intact!
    engine
        .set_local_account_filters(vec![])
        .await
        .expect("clear filters");
    let snap = engine.sync_all(true, None).await.expect("sync2");
    assert_eq!(
        snap.total_count, 1,
        "a1 watermark must survive set_local_account_filters"
    );
    assert_eq!(snap.account_notifications[0].notifications.len(), 0);

    engine.shutdown().await.expect("shutdown");
}

#[tokio::test]
async fn p0_token_required_provider_rejects_username_and_cancelled_actions_stay_clean() {
    use forgecue_platform::RecordingUrlOpener;

    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/user"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "id": 99,
            "login": "alice",
            "name": "Alice"
        })))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/notifications"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(serde_json::json!([{
                "id": "t-1",
                "unread": true,
                "reason": "mention",
                "updated_at": "2026-01-01T00:00:00Z",
                "subject": {
                    "title": "Cancel safety test",
                    "type": "Issue",
                    "url": null,
                    "latest_comment_url": null
                },
                "repository": {
                    "name": "repo",
                    "full_name": "org/repo",
                    "html_url": "https://github.com/org/repo",
                    "owner": { "login": "org", "type": "Organization" }
                }
            }])),
        )
        .mount(&server)
        .await;

    let tmp = TempDir::new().expect("tmp");
    let opener = Arc::new(RecordingUrlOpener::new());
    let http = forgecue_adapters::ForgeHttpClient::new(forgecue_adapters::RetryPolicy::default())
        .expect("http");
    let mut reg = forgecue_adapters::AdapterRegistry::new();
    reg.register(Arc::new(
        forgecue_adapters::GitHubAdapter::with_base_url_override(
            http,
            Url::parse(&server.uri()).expect("uri"),
        ),
    ));
    let mut opts = CoreEngineOptions::with_paths(AppPaths::in_directory(tmp.path()));
    opts.credential_store = Some(Arc::new(InMemoryCredentialStore::new()));
    opts.registry = Some(reg);
    opts.url_opener = Some(Arc::clone(&opener) as Arc<dyn forgecue_platform::UrlOpener>);
    opts.enable_background_scheduler = false;
    let engine = CoreEngine::build(opts).expect("engine");
    engine.start().await.expect("start");

    // P0-2: TokenRequired provider (GitHub) rejects username on enrollment
    let err = engine
        .add_account_pat(
            ForgeKind::GitHub,
            "github.com",
            SecretString::from("ghp_1234567890abcdef1234567890abcdef1234"),
            Some("alice".to_string()),
            None,
        )
        .await
        .expect_err("username must be rejected for TokenRequired provider");
    assert_eq!(err.kind, ErrorKind::Validation);
    assert_eq!(engine.list_accounts().len(), 0);

    // Valid enrollment without username succeeds
    let acct = engine
        .add_account_pat(
            ForgeKind::GitHub,
            "github.com",
            SecretString::from("ghp_1234567890abcdef1234567890abcdef1234"),
            None,
            None,
        )
        .await
        .expect("enroll");
    engine.sync_all(true, None).await.expect("sync");
    assert!(engine.get_notification(&acct.id, "t-1").is_some());

    // P0-4 / P1-3: Pre-cancelled token on mark_as_read, mark_all, and open_notification
    let cancelled = CancellationToken::new();
    cancelled.cancel();

    let err_read = engine
        .mark_as_read(&acct.id, &["t-1".to_string()], Some(&cancelled))
        .await
        .expect_err("cancelled mark_as_read");
    assert_eq!(err_read.kind, ErrorKind::Cancelled);

    let err_all = engine
        .mark_all(false, Some(&cancelled))
        .await
        .expect_err("cancelled mark_all");
    assert_eq!(err_all.kind, ErrorKind::Cancelled);

    let err_open = engine
        .open_notification(&acct.id, "t-1", Some(&cancelled))
        .await
        .expect_err("cancelled open_notification");
    assert_eq!(err_open.kind, ErrorKind::Cancelled);
    assert!(
        opener.opened().is_empty(),
        "cancelled open_notification must not launch browser"
    );
    assert!(
        engine.snapshot().action_failures.is_empty(),
        "cancelled operations must never pollute action_failures"
    );

    // Unknown account sync returns NotFound
    let missing_err = engine
        .sync_account(
            &forgecue_models::AccountId::from("missing-account"),
            true,
            None,
        )
        .await
        .expect_err("missing account");
    assert_eq!(missing_err.kind, ErrorKind::NotFound);

    engine.shutdown().await.expect("shutdown");
}

#[tokio::test]
async fn p1_shutdown_delivers_engine_stopped_and_closes_progress_stream() {
    let tmp = TempDir::new().expect("tmp");
    let mut opts = CoreEngineOptions::with_paths(AppPaths::in_directory(tmp.path()));
    opts.credential_store = Some(Arc::new(InMemoryCredentialStore::new()));
    opts.enable_background_scheduler = false;
    let engine = CoreEngine::build(opts).expect("engine");
    engine.start().await.expect("start");

    let (_snap, mut events) = engine.subscribe_with_snapshot();
    let mut progress = engine.subscribe_progress();

    engine.shutdown().await.expect("shutdown");

    let first = tokio::time::timeout(std::time::Duration::from_secs(1), events.recv())
        .await
        .expect("timed out waiting for EngineStopped");
    assert!(
        matches!(
            first,
            Some(forgecue_models::EventStreamItem::Event(
                forgecue_models::StateEvent::EngineStopped { .. }
            ))
        ),
        "expected EngineStopped before stream close, got {first:?}"
    );
    let second = tokio::time::timeout(std::time::Duration::from_secs(1), events.recv())
        .await
        .expect("timed out waiting for stream close");
    assert!(second.is_none(), "expected None after EngineStopped");

    let prog_next = tokio::time::timeout(std::time::Duration::from_secs(1), progress.changed())
        .await
        .expect("progress stream must not hang after shutdown");
    assert!(prog_next.is_none());
}

#[tokio::test]
async fn p1_coalesced_forced_sync_waits_for_rerun_and_concurrent_config_modify_is_atomic() {
    use forgecue_adapters::{
        AccountWebUrls, ActionOutcome, AdapterRegistry, AuthVerifyRequest,
        AuthenticatedAccountInfo, ForgeAdapter, ListNotificationsOptions, ListNotificationsOutcome,
        ResolvedAuth, UrlResolveIntent,
    };
    use forgecue_models::{
        AuthenticatedUser, ContainerKind, Notification, NotificationReason, PlatformKind,
        Repository, RepositoryOwner, Subject, SubjectType, UserType,
    };
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct SlowCountingAdapter {
        calls: AtomicUsize,
        first_entered: tokio::sync::Notify,
        release_first: tokio::sync::Notify,
    }

    #[async_trait::async_trait]
    impl ForgeAdapter for SlowCountingAdapter {
        fn forge_kind(&self) -> ForgeKind {
            ForgeKind::Feed
        }
        fn validate_hostname(&self, h: &str) -> Result<String, forgecue_models::CoreError> {
            Ok(h.trim().to_string())
        }
        fn validate_token(&self, _: &str) -> Result<(), forgecue_models::CoreError> {
            Ok(())
        }
        async fn fetch_authenticated_user(
            &self,
            _: &AuthVerifyRequest,
            _: &CancellationToken,
        ) -> Result<AuthenticatedAccountInfo, forgecue_models::CoreError> {
            Ok(AuthenticatedAccountInfo {
                user: AuthenticatedUser {
                    id: "slow".to_string(),
                    login: "slow".to_string(),
                    name: None,
                    avatar_url: None,
                },
                platform: PlatformKind::Feed,
                version: None,
                scopes: vec![],
                resolved_cli_identity: None,
            })
        }
        async fn list_notifications(
            &self,
            account: &forgecue_models::Account,
            _: &ResolvedAuth,
            _: &ListNotificationsOptions,
            _: &CancellationToken,
        ) -> Result<ListNotificationsOutcome, forgecue_models::CoreError> {
            let n = self.calls.fetch_add(1, Ordering::SeqCst) + 1;
            if n == 1 {
                self.first_entered.notify_one();
                self.release_first.notified().await;
            }
            Ok(ListNotificationsOutcome::Fetched {
                notifications: vec![Notification {
                    id: format!("sync-{n}"),
                    account_id: account.id.clone(),
                    forge: ForgeKind::Feed,
                    unread: true,
                    updated_at: Utc::now(),
                    reason: NotificationReason::Broadcast,
                    subject: Subject::base(format!("Sync #{n}"), SubjectType::Release, None, None),
                    repository: Repository {
                        name: "feed".to_string(),
                        full_name: "org/feed".to_string(),
                        html_url: Url::parse("https://example.com/feed").expect("url"),
                        owner: RepositoryOwner {
                            login: "org".to_string(),
                            avatar_url: None,
                            user_type: UserType::Organization,
                        },
                        kind: ContainerKind::Feed,
                    },
                    order: 0,
                    forge_metadata: None,
                }],
                etag: None,
                last_modified: None,
                poll_interval_secs: None,
                rate_limit_reset_at: None,
                sso_required: false,
            })
        }
        async fn mark_as_read(
            &self,
            _: &forgecue_models::Account,
            _: &ResolvedAuth,
            ids: &[String],
            _: &CancellationToken,
        ) -> Vec<ActionOutcome> {
            ActionOutcome::all_ok(ids)
        }
        async fn mark_as_done(
            &self,
            _: &forgecue_models::Account,
            _: &ResolvedAuth,
            ids: &[String],
            _: &CancellationToken,
        ) -> Vec<ActionOutcome> {
            ActionOutcome::all_ok(ids)
        }
        async fn unsubscribe(
            &self,
            _: &forgecue_models::Account,
            _: &ResolvedAuth,
            _: &str,
            _: &CancellationToken,
        ) -> Result<(), forgecue_models::CoreError> {
            Err(forgecue_models::CoreError::unsupported("unsupported"))
        }
        async fn resolve_notification_url(
            &self,
            _: &forgecue_models::Account,
            _: &ResolvedAuth,
            n: &Notification,
            _: UrlResolveIntent,
            _: &CancellationToken,
        ) -> Result<Url, forgecue_models::CoreError> {
            Ok(n.default_web_url())
        }
        fn account_web_urls(&self, _: &forgecue_models::Account) -> AccountWebUrls {
            AccountWebUrls::default()
        }
    }

    let tmp = TempDir::new().expect("tmp");
    let adapter = Arc::new(SlowCountingAdapter {
        calls: AtomicUsize::new(0),
        first_entered: tokio::sync::Notify::new(),
        release_first: tokio::sync::Notify::new(),
    });
    let mut reg = AdapterRegistry::new();
    reg.register(Arc::clone(&adapter) as Arc<dyn ForgeAdapter>);

    let mut opts = CoreEngineOptions::with_paths(AppPaths::in_directory(tmp.path()));
    opts.credential_store = Some(Arc::new(InMemoryCredentialStore::new()));
    opts.registry = Some(reg);
    opts.enable_background_scheduler = false;
    let engine = CoreEngine::build(opts).expect("engine");
    engine.start().await.expect("start");

    let acct = engine
        .add_account_public(ForgeKind::Feed, "https://example.com/slow.xml", None)
        .await
        .expect("add");

    let e1 = Arc::clone(&engine);
    let id1 = acct.id.clone();
    let t1 = tokio::spawn(async move { e1.sync_account(&id1, false, None).await });
    adapter.first_entered.notified().await;

    // Issue a forced refresh while sync #1 is in flight
    let e2 = Arc::clone(&engine);
    let id2 = acct.id.clone();
    let t2 = tokio::spawn(async move { e2.sync_account(&id2, true, None).await });
    tokio::task::yield_now().await;

    // Release sync #1 -> forced sync #2 MUST execute before t2 returns!
    adapter.release_first.notify_one();
    t1.await.expect("join1").expect("sync1");
    t2.await.expect("join2").expect("sync2");

    assert_eq!(adapter.calls.load(Ordering::SeqCst), 2);
    assert!(
        engine.get_notification(&acct.id, "sync-2").is_some(),
        "coalesced forced refresh must wait for rerun and observe fresh state"
    );

    // P1-1: 8 concurrent modify_config calls preserve every added search token!
    let mut handles = Vec::new();
    for idx in 0..8 {
        let e = Arc::clone(&engine);
        handles.push(tokio::task::spawn_blocking(move || {
            e.modify_config(|cfg| {
                cfg.filters.exclude_search_tokens.push(
                    forgecue_models::SearchToken::parse(&format!("repo:org/r{idx}"))
                        .expect("search token"),
                );
            })
        }));
    }
    for h in handles {
        h.await.expect("join").expect("modify");
    }
    let final_cfg = engine.config();
    assert_eq!(final_cfg.filters.exclude_search_tokens.len(), 8);

    // P1-5: Concurrent Storage::open on a fresh SQLite DB succeeds without migration races
    let db_dir = TempDir::new().expect("db tmp");
    let db_path = db_dir.path().join("concurrent.sqlite");
    let mut open_handles = Vec::new();
    for _ in 0..4 {
        let p = db_path.clone();
        open_handles.push(std::thread::spawn(move || {
            forgecue_core::Storage::open(&p).expect("concurrent Storage::open must succeed")
        }));
    }
    for h in open_handles {
        h.join().expect("thread join");
    }

    engine.shutdown().await.expect("shutdown");
}

#[tokio::test]
async fn phase_c_custom_forge_adapter_dynamic_capabilities_enrichment_and_resolve() {
    use forgecue_adapters::{
        AccountWebUrls, ActionOutcome, AdapterRegistry, AuthVerifyRequest,
        AuthenticatedAccountInfo, ForgeAdapter, ListNotificationsOptions, ListNotificationsOutcome,
        ResolvedAuth, UrlResolveIntent,
    };
    use forgecue_models::{
        AccountDeliveryPolicy, AuthenticatedUser, ContainerKind, CredentialRequirement,
        DoneSemantics, ForgeCapabilities, Notification, NotificationReason, PlatformKind,
        ProviderDescriptor, ReadStateOwnership, Repository, RepositoryOwner, SourceCategory,
        Subject, SubjectType, Urgency, UserType,
    };
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct JiraCustomAdapter {
        kind: ForgeKind,
        enrich_calls: AtomicUsize,
        resolve_calls: AtomicUsize,
    }

    #[async_trait::async_trait]
    impl ForgeAdapter for JiraCustomAdapter {
        fn forge_kind(&self) -> ForgeKind {
            self.kind.clone()
        }
        fn descriptor(&self) -> ProviderDescriptor {
            ProviderDescriptor::custom(self.kind.clone(), "Jira", SourceCategory::IssueTracker)
                .with_credential_requirement(CredentialRequirement::TokenRequired)
                .with_read_state_ownership(ReadStateOwnership::LocalWatermark)
                .with_default_hostname("jira.example.com", true)
                .with_done_semantics(DoneSemantics::LocalDismiss)
                .with_remote_resolve(true)
        }
        fn capabilities(&self, _account: &forgecue_models::Account) -> ForgeCapabilities {
            ForgeCapabilities::for_local_watermark()
                .with_done_semantics(DoneSemantics::LocalDismiss)
                .with_remote_resolve(true)
                .with_detailed_enrichment(true)
        }
        fn default_delivery_policy(&self) -> AccountDeliveryPolicy {
            AccountDeliveryPolicy::default().with_min_notify_urgency(Some(Urgency::High))
        }
        fn validate_hostname(&self, hostname: &str) -> Result<String, forgecue_models::CoreError> {
            Ok(hostname.trim().to_ascii_lowercase())
        }
        fn validate_token(&self, token: &str) -> Result<(), forgecue_models::CoreError> {
            if token.trim().is_empty() {
                return Err(forgecue_models::CoreError::validation("empty jira token"));
            }
            Ok(())
        }
        async fn fetch_authenticated_user(
            &self,
            _: &AuthVerifyRequest,
            _: &CancellationToken,
        ) -> Result<AuthenticatedAccountInfo, forgecue_models::CoreError> {
            Ok(AuthenticatedAccountInfo {
                user: AuthenticatedUser {
                    id: "jira-42".to_string(),
                    login: "jdoe".to_string(),
                    name: Some("Jane Doe".to_string()),
                    avatar_url: None,
                },
                platform: PlatformKind::custom("jira-cloud").expect("custom platform"),
                version: Some("9.12".to_string()),
                scopes: vec![],
                resolved_cli_identity: None,
            })
        }
        async fn list_notifications(
            &self,
            account: &forgecue_models::Account,
            _: &ResolvedAuth,
            _: &ListNotificationsOptions,
            _: &CancellationToken,
        ) -> Result<ListNotificationsOutcome, forgecue_models::CoreError> {
            let mut subj = Subject::base("Fix checkout race", SubjectType::Issue, None, None);
            subj.key = Some("PLAT-101".to_string());
            subj.urgency = Some(Urgency::High);
            Ok(ListNotificationsOutcome::Fetched {
                notifications: vec![Notification {
                    id: "PLAT-101".to_string(),
                    account_id: account.id.clone(),
                    forge: self.kind.clone(),
                    unread: true,
                    updated_at: Utc::now(),
                    reason: NotificationReason::Assign,
                    subject: subj,
                    repository: Repository {
                        name: "PLAT".to_string(),
                        full_name: "Platform".to_string(),
                        html_url: Url::parse("https://jira.example.com/browse/PLAT").expect("url"),
                        owner: RepositoryOwner {
                            login: "acme".to_string(),
                            avatar_url: None,
                            user_type: UserType::Organization,
                        },
                        kind: ContainerKind::Project,
                    },
                    order: 0,
                    forge_metadata: None,
                }],
                etag: None,
                last_modified: None,
                poll_interval_secs: None,
                rate_limit_reset_at: None,
                sso_required: false,
            })
        }
        async fn enrich_notifications(
            &self,
            _: &forgecue_models::Account,
            _: &ResolvedAuth,
            mut notifications: Vec<Notification>,
            _: &CancellationToken,
        ) -> Result<Vec<Notification>, forgecue_models::CoreError> {
            self.enrich_calls.fetch_add(1, Ordering::SeqCst);
            for n in &mut notifications {
                n.subject.excerpt = Some("Enriched by Jira custom adapter".to_string());
                n.subject.enriched = true;
            }
            Ok(notifications)
        }
        async fn mark_as_read(
            &self,
            _: &forgecue_models::Account,
            _: &ResolvedAuth,
            ids: &[String],
            _: &CancellationToken,
        ) -> Vec<ActionOutcome> {
            ActionOutcome::all_ok(ids)
        }
        async fn mark_as_done(
            &self,
            _: &forgecue_models::Account,
            _: &ResolvedAuth,
            ids: &[String],
            _: &CancellationToken,
        ) -> Vec<ActionOutcome> {
            ActionOutcome::all_ok(ids)
        }
        async fn resolve_notifications(
            &self,
            _: &forgecue_models::Account,
            _: &ResolvedAuth,
            notifications: &[Notification],
            _: &CancellationToken,
        ) -> Vec<ActionOutcome> {
            self.resolve_calls.fetch_add(1, Ordering::SeqCst);
            let ids: Vec<String> = notifications.iter().map(|n| n.id.clone()).collect();
            ActionOutcome::all_ok(&ids)
        }
        async fn unsubscribe(
            &self,
            _: &forgecue_models::Account,
            _: &ResolvedAuth,
            _: &str,
            _: &CancellationToken,
        ) -> Result<(), forgecue_models::CoreError> {
            Err(forgecue_models::CoreError::unsupported("unsupported"))
        }
        async fn resolve_notification_url(
            &self,
            _: &forgecue_models::Account,
            _: &ResolvedAuth,
            n: &Notification,
            _: UrlResolveIntent,
            _: &CancellationToken,
        ) -> Result<Url, forgecue_models::CoreError> {
            Ok(Url::parse(&format!("https://jira.example.com/browse/{}", n.id)).expect("url"))
        }
        fn account_web_urls(&self, _: &forgecue_models::Account) -> AccountWebUrls {
            AccountWebUrls::default()
        }
    }

    let jira_kind = ForgeKind::custom("jira").expect("valid custom slug");
    let adapter = Arc::new(JiraCustomAdapter {
        kind: jira_kind.clone(),
        enrich_calls: AtomicUsize::new(0),
        resolve_calls: AtomicUsize::new(0),
    });

    let mut reg = AdapterRegistry::new();
    reg.register(Arc::clone(&adapter) as Arc<dyn ForgeAdapter>);

    let tmp = TempDir::new().expect("tmp");
    let mut opts = CoreEngineOptions::with_paths(AppPaths::in_directory(tmp.path()));
    opts.credential_store = Some(Arc::new(InMemoryCredentialStore::new()));
    opts.registry = Some(reg);
    opts.enable_background_scheduler = false;
    let engine = CoreEngine::build(opts).expect("engine");
    engine.start().await.expect("start");

    // Provider discovery surfaces our custom Jira adapter dynamically!
    let desc = engine
        .provider(&jira_kind)
        .expect("custom jira descriptor registered");
    assert_eq!(desc.display_name, "Jira");
    assert!(desc.supports_remote_resolve);

    // Enrollment + dynamic default_delivery_policy + dynamic capabilities!
    let acct = engine
        .add_account_pat(
            jira_kind.clone(),
            "jira.example.com",
            SecretString::from("jira-secret-token"),
            None,
            None,
        )
        .await
        .expect("enroll custom jira");
    assert_eq!(
        acct.effective_delivery_policy().min_notify_urgency,
        Some(Urgency::High)
    );
    let caps = engine.account_capabilities(&acct.id).expect("caps");
    assert!(caps.detailed_enrichment);
    assert!(caps.remote_resolve);

    // Sync runs custom adapter's enrich_notifications automatically!
    engine.sync_all(true, None).await.expect("sync");
    assert_eq!(adapter.enrich_calls.load(Ordering::SeqCst), 1);
    let item = engine
        .get_notification(&acct.id, "PLAT-101")
        .expect("synced item");
    assert_eq!(
        item.subject.excerpt.as_deref(),
        Some("Enriched by Jira custom adapter")
    );

    // P1-2 regressions: `source:jira`, `source_categories`, grouping, facets, and `set_delivery_policy(None)`!
    let by_source = engine
        .query_notifications(&forgecue_models::NotificationQuery::new().with_search("source:jira"));
    assert_eq!(by_source.len(), 1);
    let by_cat = engine.query_notifications(
        &forgecue_models::NotificationQuery::new()
            .with_source_category(SourceCategory::IssueTracker),
    );
    assert_eq!(by_cat.len(), 1);
    let cat_groups = engine.query_groups(
        &forgecue_models::NotificationQuery::new()
            .with_group_by(forgecue_models::GroupBy::SourceCategory),
    );
    assert_eq!(cat_groups.len(), 1);
    assert_eq!(cat_groups[0].title, "Issue Trackers");
    let repo_groups = engine.query_groups(
        &forgecue_models::NotificationQuery::new()
            .with_group_by(forgecue_models::GroupBy::Repository),
    );
    assert_eq!(repo_groups[0].subtitle.as_deref(), Some("Jira"));
    let facets = engine.facet_counts();
    assert_eq!(
        facets.source_categories.get(&SourceCategory::IssueTracker),
        Some(&1)
    );
    let restored = engine
        .set_account_delivery_policy(&acct.id, None)
        .await
        .expect("restore custom default delivery policy");
    assert_eq!(
        restored.effective_delivery_policy().min_notify_urgency,
        Some(Urgency::High)
    );
    let scope_status = engine
        .account_scope_status(&acct.id)
        .expect("dynamic scope status");
    assert!(!scope_status.applicable);

    // Explicit resolve routes to custom adapter's resolve_notifications!
    engine
        .resolve_notifications(&acct.id, &["PLAT-101".to_string()], None)
        .await
        .expect("resolve");
    assert_eq!(adapter.resolve_calls.load(Ordering::SeqCst), 1);

    engine.shutdown().await.expect("shutdown");
}

#[tokio::test]
async fn p0_drop_without_shutdown_closes_subscriptions_and_redacts_url_secrets() {
    let tmp = TempDir::new().expect("tmp");
    let mut opts = CoreEngineOptions::with_paths(AppPaths::in_directory(tmp.path()));
    opts.credential_store = Some(Arc::new(InMemoryCredentialStore::new()));
    opts.enable_background_scheduler = false;
    let engine = CoreEngine::build(opts).expect("engine");
    engine.start().await.expect("start");

    let (_snap, mut events) = engine.subscribe_with_snapshot();
    let mut progress = engine.subscribe_progress();

    // Drop engine WITHOUT calling shutdown().await -> subscriptions MUST NOT hang!
    drop(engine);

    let first = tokio::time::timeout(std::time::Duration::from_secs(1), events.recv())
        .await
        .expect("EventSubscription must not hang after Engine drop");
    assert!(matches!(
        first,
        Some(forgecue_models::EventStreamItem::Event(
            forgecue_models::StateEvent::EngineStopped { .. }
        ))
    ));
    let second = tokio::time::timeout(std::time::Duration::from_secs(1), events.recv())
        .await
        .expect("EventSubscription must close after EngineStopped");
    assert!(second.is_none());

    let prog_next = tokio::time::timeout(std::time::Duration::from_secs(1), progress.changed())
        .await
        .expect("ProgressSubscription must close on Engine drop");
    assert!(prog_next.is_none());

    // P0-4 / P2-4 URL secret redaction checks (uppercase scheme + user:pass + ?token= + #frag)
    let raw = "HTTPS://alice:superpass@feed.example.com/private.xml?token=secret123#frag";
    let redacted = forgecue_models::redact_hostname_for_display(raw);
    assert!(!redacted.contains("superpass"));
    assert!(!redacted.contains("secret123"));
    assert!(!redacted.contains("frag"));
    let bucket = forgecue_models::AccountNotifications::new(
        forgecue_models::AccountId::from("feed:id"),
        ForgeKind::Feed,
        raw,
        "feed",
    );
    let bucket_dbg = format!("{bucket:?}");
    assert!(!bucket_dbg.contains("superpass"));
    assert!(!bucket_dbg.contains("secret123"));

    // AuthVerifyRequest Debug must also redact private URL query tokens
    let auth_req = forgecue_adapters::AuthVerifyRequest {
        forge: ForgeKind::Feed,
        hostname: raw.to_string(),
        method: forgecue_models::AuthMethod::None,
        auth: forgecue_adapters::ResolvedAuth::None,
        client_id: None,
    };
    let auth_req_dbg = format!("{auth_req:?}");
    assert!(!auth_req_dbg.contains("superpass"));
    assert!(!auth_req_dbg.contains("secret123"));
}

#[tokio::test]
async fn consistency_done_semantics_custom_metrics_304_watermarks_and_reauth_preservation() {
    use chrono::Utc;
    use forgecue_adapters::{
        AccountWebUrls, ActionOutcome, AdapterRegistry, AuthVerifyRequest,
        AuthenticatedAccountInfo, ForgeAdapter, ListNotificationsOptions, ListNotificationsOutcome,
        ResolvedAuth, UrlResolveIntent,
    };
    use forgecue_models::{
        Account, AccountDeliveryPolicy, AuthenticatedUser, ContainerKind, CoreError,
        CredentialRequirement, DoneSemantics, ForgeCapabilities, Notification, NotificationReason,
        PlatformKind, ProviderDescriptor, ReadStateOwnership, Repository, RepositoryOwner,
        SourceCategory, Subject, SubjectType, Urgency, UserType,
    };
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

    struct CustomConsistencyAdapter {
        kind: ForgeKind,
        category: SourceCategory,
        done_semantics: DoneSemantics,
        read_ownership: ReadStateOwnership,
        return_304: AtomicBool,
        remote_read_calls: AtomicUsize,
        remote_done_calls: AtomicUsize,
        enrich_calls: AtomicUsize,
    }

    #[async_trait::async_trait]
    impl ForgeAdapter for CustomConsistencyAdapter {
        fn forge_kind(&self) -> ForgeKind {
            self.kind.clone()
        }

        fn descriptor(&self) -> ProviderDescriptor {
            ProviderDescriptor::custom(self.kind.clone(), "CustomSrc", self.category)
                .with_credential_requirement(CredentialRequirement::TokenRequired)
                .with_read_state_ownership(self.read_ownership)
                .with_done_semantics(self.done_semantics)
        }

        fn capabilities(&self, _account: &Account) -> ForgeCapabilities {
            let mut caps = if self.read_ownership == ReadStateOwnership::LocalWatermark {
                ForgeCapabilities::for_local_watermark()
            } else {
                ForgeCapabilities::for_server()
            };
            caps.mark_as_done = self.done_semantics != DoneSemantics::None;
            caps.done_semantics = self.done_semantics;
            caps.unsubscribe_thread = true;
            caps.detailed_enrichment = true;
            caps
        }

        fn validate_hostname(&self, hostname: &str) -> Result<String, CoreError> {
            Ok(hostname.to_string())
        }

        fn validate_token(&self, _token: &str) -> Result<(), CoreError> {
            Ok(())
        }

        async fn fetch_authenticated_user(
            &self,
            _req: &AuthVerifyRequest,
            _cancel: &CancellationToken,
        ) -> Result<AuthenticatedAccountInfo, CoreError> {
            Ok(AuthenticatedAccountInfo {
                user: AuthenticatedUser {
                    id: "u1".to_string(),
                    login: "alice".to_string(),
                    name: None,
                    avatar_url: None,
                },
                platform: PlatformKind::custom("custom-cloud").expect("platform"),
                version: Some("1.0".to_string()),
                scopes: vec![],
                resolved_cli_identity: None,
            })
        }

        async fn list_notifications(
            &self,
            account: &Account,
            _auth: &ResolvedAuth,
            _options: &ListNotificationsOptions,
            _cancel: &CancellationToken,
        ) -> Result<ListNotificationsOutcome, CoreError> {
            if self.return_304.load(Ordering::SeqCst) {
                return Ok(ListNotificationsOutcome::NotModified {
                    etag: Some("\"v1\"".to_string()),
                    last_modified: None,
                    poll_interval_secs: None,
                    rate_limit_reset_at: None,
                });
            }
            let url = url::Url::parse("https://custom.example.com/p/1").expect("url");
            let mut subject = Subject::base(
                "Custom ticket".to_string(),
                SubjectType::Task,
                Some(url.clone()),
                None,
            );
            subject.urgency = Some(Urgency::High);
            Ok(ListNotificationsOutcome::Fetched {
                notifications: vec![Notification {
                    id: "item-1".to_string(),
                    account_id: account.id.clone(),
                    forge: self.kind.clone(),
                    unread: true,
                    updated_at: Utc::now(),
                    reason: NotificationReason::Assign,
                    subject,
                    repository: Repository {
                        name: "proj".to_string(),
                        full_name: "org/proj".to_string(),
                        html_url: url,
                        owner: RepositoryOwner {
                            login: "org".to_string(),
                            avatar_url: None,
                            user_type: UserType::Organization,
                        },
                        kind: ContainerKind::Project,
                    },
                    order: 0,
                    forge_metadata: None,
                }],
                etag: Some("\"v1\"".to_string()),
                last_modified: None,
                poll_interval_secs: None,
                rate_limit_reset_at: None,
                sso_required: false,
            })
        }

        async fn enrich_notifications(
            &self,
            _account: &Account,
            _auth: &ResolvedAuth,
            mut notifications: Vec<Notification>,
            _cancel: &CancellationToken,
        ) -> Result<Vec<Notification>, CoreError> {
            self.enrich_calls.fetch_add(1, Ordering::SeqCst);
            for n in &mut notifications {
                n.subject.enriched = true;
            }
            Ok(notifications)
        }

        async fn mark_as_read(
            &self,
            _account: &Account,
            _auth: &ResolvedAuth,
            ids: &[String],
            _cancel: &CancellationToken,
        ) -> Vec<ActionOutcome> {
            self.remote_read_calls
                .fetch_add(ids.len(), Ordering::SeqCst);
            ids.iter()
                .map(|id| ActionOutcome {
                    notification_id: id.clone(),
                    result: Ok(()),
                })
                .collect()
        }

        async fn mark_as_done(
            &self,
            _account: &Account,
            _auth: &ResolvedAuth,
            ids: &[String],
            _cancel: &CancellationToken,
        ) -> Vec<ActionOutcome> {
            self.remote_done_calls
                .fetch_add(ids.len(), Ordering::SeqCst);
            ids.iter()
                .map(|id| ActionOutcome {
                    notification_id: id.clone(),
                    result: Ok(()),
                })
                .collect()
        }

        async fn unsubscribe(
            &self,
            _account: &Account,
            _auth: &ResolvedAuth,
            _notification_id: &str,
            _cancel: &CancellationToken,
        ) -> Result<(), CoreError> {
            Ok(())
        }

        async fn resolve_notification_url(
            &self,
            _account: &Account,
            _auth: &ResolvedAuth,
            n: &Notification,
            _intent: UrlResolveIntent,
            _cancel: &CancellationToken,
        ) -> Result<url::Url, CoreError> {
            Ok(n.repository.html_url.clone())
        }

        fn account_web_urls(&self, _account: &Account) -> AccountWebUrls {
            AccountWebUrls::default()
        }
    }

    // 1. Custom provider snapshot metrics + enrichment respect custom SourceCategory::IssueTracker,
    //    AND DeleteRemote safely degrades on mark_repository(done=true) and unsubscribe,
    //    AND re-authentication preserves delivery_policy and created_at!
    let tmp = TempDir::new().expect("tmp");
    let custom_kind = ForgeKind::custom("custom-gotify-tracker").expect("custom kind");
    let adapter = Arc::new(CustomConsistencyAdapter {
        kind: custom_kind.clone(),
        category: SourceCategory::IssueTracker,
        done_semantics: DoneSemantics::DeleteRemote,
        read_ownership: ReadStateOwnership::LocalWatermark,
        return_304: AtomicBool::new(false),
        remote_read_calls: AtomicUsize::new(0),
        remote_done_calls: AtomicUsize::new(0),
        enrich_calls: AtomicUsize::new(0),
    });

    let mut reg = AdapterRegistry::new();
    reg.register(adapter.clone());
    let mut opts = CoreEngineOptions::with_paths(AppPaths::in_directory(tmp.path()));
    opts.credential_store = Some(Arc::new(InMemoryCredentialStore::new()));
    opts.enable_background_scheduler = false;
    opts.registry = Some(reg);
    let engine = CoreEngine::build(opts).expect("engine");
    engine.start().await.expect("start");

    let mut cfg = engine.config();
    cfg.filters.source_categories = vec![SourceCategory::IssueTracker];
    cfg.settings.mark_as_done_on_unsubscribe = true;
    cfg.settings.delay_notification_state = true;
    engine.update_config(&cfg).expect("update cfg");

    let acct = engine
        .add_account_pat(
            custom_kind.clone(),
            "https://custom.example.com",
            SecretString::from("tok-1".to_string()),
            None,
            None,
        )
        .await
        .expect("add custom");
    let orig_created_at = acct.created_at;

    // Set custom delivery policy then re-authenticate -> both delivery_policy and created_at MUST survive!
    engine
        .set_account_delivery_policy(
            &acct.id,
            Some(AccountDeliveryPolicy {
                include_in_badge: false,
                notify_os: false,
                min_notify_urgency: Some(Urgency::Urgent),
            }),
        )
        .await
        .expect("set policy");
    let reauthed = engine
        .add_account_pat(
            custom_kind.clone(),
            "https://custom.example.com",
            SecretString::from("tok-2".to_string()),
            None,
            None,
        )
        .await
        .expect("reauth");
    assert_eq!(reauthed.created_at, orig_created_at);
    assert!(!reauthed.effective_delivery_policy().include_in_badge);
    assert_eq!(
        reauthed.effective_delivery_policy().min_notify_urgency,
        Some(Urgency::Urgent)
    );

    // Sync -> snapshot.total_count & enrich_calls MUST recognize custom SourceCategory::IssueTracker!
    let snap = engine.sync_all(true, None).await.expect("sync");
    assert_eq!(snap.total_count, 1);
    assert_eq!(snap.unread_count, 1);
    assert_eq!(
        snap.badge_count, 0,
        "include_in_badge=false must be respected"
    );
    assert_eq!(adapter.enrich_calls.load(Ordering::SeqCst), 1);

    // DeleteRemote: mark_repository(done=true) and unsubscribe MUST NOT invoke remote_done_calls!
    engine
        .mark_repository(&acct.id, "org/proj", true, None)
        .await
        .expect("mark_repository");
    engine
        .unsubscribe(&acct.id, "item-1", None)
        .await
        .expect("unsubscribe");
    assert_eq!(
        adapter.remote_done_calls.load(Ordering::SeqCst),
        0,
        "DeleteRemote must never fire from bulk repository done or unsubscribe"
    );

    // Because delay_notification_state == true, item-1 is still in cache right after local read;
    // on the next HTTP 304 poll, local_watermarks MUST settle & prune item-1 instead of sticking!
    assert_eq!(engine.snapshot().total_count, 1);
    assert_eq!(engine.snapshot().unread_count, 0);
    adapter.return_304.store(true, Ordering::SeqCst);
    let snap_304 = engine.sync_all(false, None).await.expect("304 sync");
    assert_eq!(
        snap_304.total_count, 0,
        "304 Not Modified must re-apply local watermarks so delayed LocalWatermark items settle"
    );

    engine.shutdown().await.expect("shutdown");

    // 2. DoneSemantics::None + fetch_read_notifications = true keeps marked item as read (no ghost prune)
    let tmp2 = TempDir::new().expect("tmp2");
    let none_kind = ForgeKind::custom("custom-read-only-done").expect("kind");
    let none_adapter = Arc::new(CustomConsistencyAdapter {
        kind: none_kind.clone(),
        category: SourceCategory::GitForge,
        done_semantics: DoneSemantics::None,
        read_ownership: ReadStateOwnership::Server,
        return_304: AtomicBool::new(false),
        remote_read_calls: AtomicUsize::new(0),
        remote_done_calls: AtomicUsize::new(0),
        enrich_calls: AtomicUsize::new(0),
    });
    let mut reg2 = AdapterRegistry::new();
    reg2.register(none_adapter.clone());
    let mut opts2 = CoreEngineOptions::with_paths(AppPaths::in_directory(tmp2.path()));
    opts2.credential_store = Some(Arc::new(InMemoryCredentialStore::new()));
    opts2.enable_background_scheduler = false;
    opts2.registry = Some(reg2);
    let engine2 = CoreEngine::build(opts2).expect("engine2");
    engine2.start().await.expect("start2");
    let mut cfg2 = engine2.config();
    cfg2.settings.fetch_read_notifications = true;
    engine2.update_config(&cfg2).expect("cfg2");

    let acct2 = engine2
        .add_account_pat(
            none_kind,
            "https://custom.example.com",
            SecretString::from("tok".to_string()),
            None,
            None,
        )
        .await
        .expect("add");
    engine2.sync_all(true, None).await.expect("sync");
    engine2
        .mark_as_done(&acct2.id, &["item-1".to_string()], None)
        .await
        .expect("done fallback");
    let snap_after = engine2.snapshot();
    assert_eq!(
        snap_after.total_count, 1,
        "DoneSemantics::None must reconcile as MarkAsRead when fetch_read_notifications=true"
    );
    assert_eq!(snap_after.unread_count, 0);
    engine2.shutdown().await.expect("shutdown2");
}

#[tokio::test]
async fn mark_as_done_reconciles_remote_deletion_despite_late_cancellation() {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use forgecue_adapters::{
        AccountWebUrls, ActionOutcome, AdapterRegistry, AuthVerifyRequest,
        AuthenticatedAccountInfo, ForgeAdapter, ListNotificationsOptions, ListNotificationsOutcome,
        ResolvedAuth, UrlResolveIntent,
    };
    use forgecue_models::{
        Account, AuthenticatedUser, ContainerKind, CoreError, DoneSemantics, Notification,
        NotificationReason, PlatformKind, ReadStateOwnership, Repository, RepositoryOwner, Subject,
        SubjectType, UserType,
    };

    struct LateCancelGotifyStub {
        t: chrono::DateTime<Utc>,
        remote_deletes: AtomicUsize,
    }

    #[async_trait::async_trait]
    impl ForgeAdapter for LateCancelGotifyStub {
        fn forge_kind(&self) -> ForgeKind {
            ForgeKind::Gotify
        }
        fn validate_hostname(&self, h: &str) -> Result<String, CoreError> {
            Ok(h.trim().to_string())
        }
        fn validate_token(&self, _: &str) -> Result<(), CoreError> {
            Ok(())
        }
        async fn fetch_authenticated_user(
            &self,
            _: &AuthVerifyRequest,
            _: &CancellationToken,
        ) -> Result<AuthenticatedAccountInfo, CoreError> {
            Ok(AuthenticatedAccountInfo {
                user: AuthenticatedUser {
                    id: "u1".to_string(),
                    login: "gotify".to_string(),
                    name: None,
                    avatar_url: None,
                },
                platform: PlatformKind::Gotify,
                version: None,
                scopes: Vec::new(),
                resolved_cli_identity: None,
            })
        }
        async fn list_notifications(
            &self,
            account: &Account,
            _: &ResolvedAuth,
            _: &ListNotificationsOptions,
            _: &CancellationToken,
        ) -> Result<ListNotificationsOutcome, CoreError> {
            Ok(ListNotificationsOutcome::Fetched {
                notifications: vec![Notification {
                    id: "msg-42".to_string(),
                    account_id: account.id.clone(),
                    forge: ForgeKind::Gotify,
                    unread: true,
                    updated_at: self.t,
                    reason: NotificationReason::Alert,
                    subject: Subject::base("Deploy alert", SubjectType::Message, None, None),
                    repository: Repository {
                        name: "ci".to_string(),
                        full_name: "ci".to_string(),
                        html_url: Url::parse("https://gotify.example.com").expect("url"),
                        owner: RepositoryOwner {
                            login: "ci".to_string(),
                            avatar_url: None,
                            user_type: UserType::Organization,
                        },
                        kind: ContainerKind::Application,
                    },
                    order: 0,
                    forge_metadata: None,
                }],
                etag: None,
                last_modified: None,
                poll_interval_secs: None,
                rate_limit_reset_at: None,
                sso_required: false,
            })
        }
        async fn mark_as_read(
            &self,
            _: &Account,
            _: &ResolvedAuth,
            ids: &[String],
            _: &CancellationToken,
        ) -> Vec<ActionOutcome> {
            ActionOutcome::all_ok(ids)
        }
        async fn mark_as_done(
            &self,
            _: &Account,
            _: &ResolvedAuth,
            ids: &[String],
            cancel: &CancellationToken,
        ) -> Vec<ActionOutcome> {
            // Remote deletion succeeds, then cancellation arrives immediately before Core reconciles.
            self.remote_deletes.fetch_add(ids.len(), Ordering::SeqCst);
            cancel.cancel();
            ActionOutcome::all_ok(ids)
        }
        async fn unsubscribe(
            &self,
            _: &Account,
            _: &ResolvedAuth,
            _: &str,
            _: &CancellationToken,
        ) -> Result<(), CoreError> {
            Err(CoreError::unsupported("unsupported"))
        }
        async fn resolve_notification_url(
            &self,
            _: &Account,
            _: &ResolvedAuth,
            n: &Notification,
            _: UrlResolveIntent,
            _: &CancellationToken,
        ) -> Result<Url, CoreError> {
            Ok(n.default_web_url())
        }
        fn account_web_urls(&self, _: &Account) -> AccountWebUrls {
            AccountWebUrls::default()
        }
    }

    let tmp = TempDir::new().expect("tmp");
    let stub = Arc::new(LateCancelGotifyStub {
        t: Utc::now(),
        remote_deletes: AtomicUsize::new(0),
    });
    let mut reg = AdapterRegistry::new();
    reg.register(stub.clone());

    let mut opts = CoreEngineOptions::with_paths(AppPaths::in_directory(tmp.path()));
    opts.credential_store = Some(Arc::new(InMemoryCredentialStore::new()));
    opts.enable_background_scheduler = false;
    opts.registry = Some(reg);
    let engine = CoreEngine::build(opts).expect("build");
    engine.start().await.expect("start");

    let acct = engine
        .add_account_pat(
            ForgeKind::Gotify,
            "https://gotify.example.com",
            SecretString::from("tok".to_string()),
            None,
            None,
        )
        .await
        .expect("add");
    assert_eq!(
        acct.capabilities().read_state_ownership,
        ReadStateOwnership::LocalWatermark
    );
    assert_eq!(
        acct.capabilities().done_semantics,
        DoneSemantics::DeleteRemote
    );
    assert_eq!(
        engine.sync_all(true, None).await.expect("sync").total_count,
        1
    );

    let cancel = CancellationToken::new();
    let err = engine
        .mark_as_done(&acct.id, &["msg-42".to_string()], Some(&cancel))
        .await
        .expect_err("late cancellation reports Cancelled");
    assert!(err.is_cancelled());
    assert_eq!(stub.remote_deletes.load(Ordering::SeqCst), 1);

    // Local state AND SQLite watermark MUST both be reconciled despite late cancellation.
    assert_eq!(
        engine.snapshot().total_count,
        0,
        "remote deletion must reconcile local state even on late cancellation"
    );
    assert_eq!(
        engine
            .sync_all(true, None)
            .await
            .expect("resync")
            .total_count,
        0,
        "persisted local watermark must suppress deleted item on resync"
    );
    engine.shutdown().await.expect("shutdown");
}

#[tokio::test]
async fn regression_scheduler_wakes_immediately_after_offline_and_sleep_and_cancels_on_shutdown() {
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

    use async_trait::async_trait;
    use forgecue_adapters::{
        AccountWebUrls, ActionOutcome, AuthVerifyRequest, AuthenticatedAccountInfo, ForgeAdapter,
        ListNotificationsOptions, ListNotificationsOutcome, ResolvedAuth, UrlResolveIntent,
    };
    use forgecue_models::{
        Account, AuthenticatedUser, ContainerKind, CoreError, Notification, NotificationReason,
        PlatformKind, Repository, RepositoryOwner, Subject, SubjectType, UserType,
    };
    use forgecue_platform::NetworkMonitor;
    use tokio::sync::Notify;

    struct SchedulerProbeAdapter {
        list_calls: AtomicUsize,
        block_next_sync: AtomicBool,
        sync_started: Notify,
        sync_done: Notify,
    }

    #[async_trait]
    impl ForgeAdapter for SchedulerProbeAdapter {
        fn forge_kind(&self) -> ForgeKind {
            ForgeKind::GitHub
        }
        fn validate_hostname(&self, h: &str) -> Result<String, CoreError> {
            Ok(h.trim().to_string())
        }
        fn validate_token(&self, _: &str) -> Result<(), CoreError> {
            Ok(())
        }
        async fn fetch_authenticated_user(
            &self,
            _: &AuthVerifyRequest,
            _: &CancellationToken,
        ) -> Result<AuthenticatedAccountInfo, CoreError> {
            Ok(AuthenticatedAccountInfo {
                user: AuthenticatedUser {
                    id: "u-sched".to_string(),
                    login: "sched".to_string(),
                    name: None,
                    avatar_url: None,
                },
                platform: PlatformKind::GitHubCloud,
                version: None,
                scopes: vec!["notifications".to_string()],
                resolved_cli_identity: None,
            })
        }
        async fn list_notifications(
            &self,
            account: &Account,
            _: &ResolvedAuth,
            _: &ListNotificationsOptions,
            cancel: &CancellationToken,
        ) -> Result<ListNotificationsOutcome, CoreError> {
            self.list_calls.fetch_add(1, Ordering::SeqCst);
            self.sync_started.notify_waiters();
            if self.block_next_sync.load(Ordering::SeqCst) {
                tokio::select! {
                    () = cancel.cancelled() => return Err(CoreError::cancelled()),
                    () = tokio::time::sleep(Duration::from_secs(10)) => {}
                }
            }
            self.sync_done.notify_waiters();
            Ok(ListNotificationsOutcome::Fetched {
                notifications: vec![Notification {
                    id: "n-1".to_string(),
                    account_id: account.id.clone(),
                    forge: ForgeKind::GitHub,
                    unread: true,
                    updated_at: Utc::now(),
                    reason: NotificationReason::Mention,
                    subject: Subject::base("Ping", SubjectType::Issue, None, None),
                    repository: Repository {
                        name: "repo".to_string(),
                        full_name: "org/repo".to_string(),
                        html_url: Url::parse("https://github.com/org/repo").expect("url"),
                        owner: RepositoryOwner {
                            login: "org".to_string(),
                            avatar_url: None,
                            user_type: UserType::Organization,
                        },
                        kind: ContainerKind::Repository,
                    },
                    order: 0,
                    forge_metadata: None,
                }],
                etag: Some("\"e-sched\"".to_string()),
                last_modified: None,
                poll_interval_secs: None,
                rate_limit_reset_at: None,
                sso_required: false,
            })
        }
        async fn mark_as_read(
            &self,
            _: &Account,
            _: &ResolvedAuth,
            ids: &[String],
            _: &CancellationToken,
        ) -> Vec<ActionOutcome> {
            ActionOutcome::all_ok(ids)
        }
        async fn mark_as_done(
            &self,
            _: &Account,
            _: &ResolvedAuth,
            ids: &[String],
            _: &CancellationToken,
        ) -> Vec<ActionOutcome> {
            ActionOutcome::all_ok(ids)
        }
        async fn unsubscribe(
            &self,
            _: &Account,
            _: &ResolvedAuth,
            _: &str,
            _: &CancellationToken,
        ) -> Result<(), CoreError> {
            Ok(())
        }
        async fn resolve_notification_url(
            &self,
            _: &Account,
            _: &ResolvedAuth,
            n: &Notification,
            _: UrlResolveIntent,
            _: &CancellationToken,
        ) -> Result<Url, CoreError> {
            Ok(n.default_web_url())
        }
        fn account_web_urls(&self, _: &Account) -> AccountWebUrls {
            AccountWebUrls::default()
        }
    }

    async fn wait_for_calls(adapter: &SchedulerProbeAdapter, expected: usize) {
        let deadline = tokio::time::Instant::now() + Duration::from_secs(2);
        while adapter.list_calls.load(Ordering::SeqCst) < expected {
            assert!(
                tokio::time::Instant::now() < deadline,
                "timed out waiting for {expected} sync calls (got {})",
                adapter.list_calls.load(Ordering::SeqCst)
            );
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    }

    async fn wait_until_recovered(engine: &CoreEngine) {
        let deadline = tokio::time::Instant::now() + Duration::from_secs(2);
        while engine.snapshot().is_recovering {
            assert!(
                tokio::time::Instant::now() < deadline,
                "is_recovering stayed stuck true after reconnect/wake"
            );
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    }

    let tmp = TempDir::new().expect("tmp");
    let net = Arc::new(AtomicNetworkMonitor::new(true));
    let adapter = Arc::new(SchedulerProbeAdapter {
        list_calls: AtomicUsize::new(0),
        block_next_sync: AtomicBool::new(false),
        sync_started: Notify::new(),
        sync_done: Notify::new(),
    });
    let mut reg = AdapterRegistry::new();
    reg.register(adapter.clone());

    let mut opts = CoreEngineOptions::with_paths(AppPaths::in_directory(tmp.path()));
    opts.in_memory_storage = true;
    opts.in_memory_config = true;
    opts.credential_store = Some(Arc::new(InMemoryCredentialStore::new()));
    opts.network_monitor = Some(net.clone());
    opts.registry = Some(reg);
    opts.enable_background_scheduler = true;

    let engine = CoreEngine::build(opts).expect("build");
    engine.start().await.expect("start");

    engine
        .add_account_pat(
            ForgeKind::GitHub,
            "github.com",
            SecretString::from("tok".to_string()),
            None,
            None,
        )
        .await
        .expect("add");
    wait_for_calls(&adapter, 1).await;

    // 1. Offline -> scheduler parks in offline branch -> online MUST sync immediately (not wait 60s)
    //    and clear `is_recovering`.
    engine.notify_network_change(false);
    tokio::time::sleep(Duration::from_millis(30)).await;
    engine.notify_network_change(true);
    wait_for_calls(&adapter, 2).await;
    wait_until_recovered(&engine).await;

    // 2. Sleep -> scheduler parks in paused branch -> wake MUST sync immediately and clear `is_recovering`.
    engine.notify_system_sleep();
    tokio::time::sleep(Duration::from_millis(30)).await;
    engine.notify_system_wake();
    wait_for_calls(&adapter, 3).await;
    wait_until_recovered(&engine).await;

    // 3. Direct network monitor watcher transition offline -> online MUST also wake & sync immediately.
    net.set_online(false);
    tokio::time::sleep(Duration::from_millis(30)).await;
    net.set_online(true);
    wait_for_calls(&adapter, 4).await;
    wait_until_recovered(&engine).await;

    // 4. In-flight scheduled sync cancels promptly on shutdown (does not block for 10s).
    adapter.block_next_sync.store(true, Ordering::SeqCst);
    let started = adapter.sync_started.notified();
    engine.notify_network_change(false);
    tokio::time::sleep(Duration::from_millis(20)).await;
    engine.notify_network_change(true);
    tokio::time::timeout(Duration::from_secs(2), started)
        .await
        .expect("scheduled sync started");

    let start_shutdown = tokio::time::Instant::now();
    engine.shutdown().await.expect("shutdown");
    assert!(
        start_shutdown.elapsed() < Duration::from_secs(2),
        "shutdown must cancel in-flight scheduled sync promptly, took {:?}",
        start_shutdown.elapsed()
    );
}

#[tokio::test]
async fn regression_config_changes_avoid_spurious_syncs_and_focus_forces_reenrichment() {
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

    use async_trait::async_trait;
    use forgecue_adapters::{
        AccountWebUrls, ActionOutcome, AuthVerifyRequest, AuthenticatedAccountInfo, ForgeAdapter,
        ListNotificationsOptions, ListNotificationsOutcome, ResolvedAuth, UrlResolveIntent,
    };
    use forgecue_models::{
        Account, AuthenticatedUser, ContainerKind, CoreError, Language, Notification,
        NotificationReason, PlatformKind, Repository, RepositoryOwner, Subject, SubjectType, Theme,
        UserType,
    };

    struct EtagEnrichAdapter {
        list_calls: AtomicUsize,
        forced_list_calls: AtomicUsize,
        enrich_calls: AtomicUsize,
        return_304_when_etag: AtomicBool,
    }

    #[async_trait]
    impl ForgeAdapter for EtagEnrichAdapter {
        fn forge_kind(&self) -> ForgeKind {
            ForgeKind::GitHub
        }
        fn validate_hostname(&self, h: &str) -> Result<String, CoreError> {
            Ok(h.trim().to_string())
        }
        fn validate_token(&self, _: &str) -> Result<(), CoreError> {
            Ok(())
        }
        async fn fetch_authenticated_user(
            &self,
            _: &AuthVerifyRequest,
            _: &CancellationToken,
        ) -> Result<AuthenticatedAccountInfo, CoreError> {
            Ok(AuthenticatedAccountInfo {
                user: AuthenticatedUser {
                    id: "u-cfg".to_string(),
                    login: "cfguser".to_string(),
                    name: None,
                    avatar_url: None,
                },
                platform: PlatformKind::GitHubCloud,
                version: None,
                scopes: vec!["notifications".to_string()],
                resolved_cli_identity: None,
            })
        }
        async fn list_notifications(
            &self,
            account: &Account,
            _: &ResolvedAuth,
            opts: &ListNotificationsOptions,
            _: &CancellationToken,
        ) -> Result<ListNotificationsOutcome, CoreError> {
            self.list_calls.fetch_add(1, Ordering::SeqCst);
            if opts.if_none_match.is_none() {
                self.forced_list_calls.fetch_add(1, Ordering::SeqCst);
            }
            if self.return_304_when_etag.load(Ordering::SeqCst) && opts.if_none_match.is_some() {
                return Ok(ListNotificationsOutcome::NotModified {
                    etag: opts.if_none_match.clone(),
                    last_modified: None,
                    poll_interval_secs: None,
                    rate_limit_reset_at: None,
                });
            }
            Ok(ListNotificationsOutcome::Fetched {
                notifications: vec![Notification {
                    id: "n-1".to_string(),
                    account_id: account.id.clone(),
                    forge: ForgeKind::GitHub,
                    unread: true,
                    updated_at: chrono::DateTime::parse_from_rfc3339("2026-12-25T10:00:00Z")
                        .expect("ts")
                        .with_timezone(&Utc),
                    reason: NotificationReason::Mention,
                    subject: Subject::base("Hello", SubjectType::Issue, None, None),
                    repository: Repository {
                        name: "repo".to_string(),
                        full_name: "org/repo".to_string(),
                        html_url: Url::parse("https://github.com/org/repo").expect("url"),
                        owner: RepositoryOwner {
                            login: "org".to_string(),
                            avatar_url: None,
                            user_type: UserType::Organization,
                        },
                        kind: ContainerKind::Repository,
                    },
                    order: 0,
                    forge_metadata: None,
                }],
                etag: Some("\"etag-v1\"".to_string()),
                last_modified: None,
                poll_interval_secs: None,
                rate_limit_reset_at: None,
                sso_required: false,
            })
        }
        async fn enrich_notifications(
            &self,
            _: &Account,
            _: &ResolvedAuth,
            mut notifications: Vec<Notification>,
            _: &CancellationToken,
        ) -> Result<Vec<Notification>, CoreError> {
            self.enrich_calls.fetch_add(1, Ordering::SeqCst);
            for n in &mut notifications {
                n.subject.enriched = true;
                n.subject.number = Some(42);
            }
            Ok(notifications)
        }
        async fn mark_as_read(
            &self,
            _: &Account,
            _: &ResolvedAuth,
            ids: &[String],
            _: &CancellationToken,
        ) -> Vec<ActionOutcome> {
            ActionOutcome::all_ok(ids)
        }
        async fn mark_as_done(
            &self,
            _: &Account,
            _: &ResolvedAuth,
            ids: &[String],
            _: &CancellationToken,
        ) -> Vec<ActionOutcome> {
            ActionOutcome::all_ok(ids)
        }
        async fn unsubscribe(
            &self,
            _: &Account,
            _: &ResolvedAuth,
            _: &str,
            _: &CancellationToken,
        ) -> Result<(), CoreError> {
            Ok(())
        }
        async fn resolve_notification_url(
            &self,
            _: &Account,
            _: &ResolvedAuth,
            n: &Notification,
            _: UrlResolveIntent,
            _: &CancellationToken,
        ) -> Result<Url, CoreError> {
            Ok(n.default_web_url())
        }
        fn account_web_urls(&self, _: &Account) -> AccountWebUrls {
            AccountWebUrls::default()
        }
    }

    async fn wait_for(counter: &AtomicUsize, expected: usize) {
        let deadline = tokio::time::Instant::now() + Duration::from_secs(2);
        while counter.load(Ordering::SeqCst) < expected {
            assert!(
                tokio::time::Instant::now() < deadline,
                "timed out waiting for {expected} (got {})",
                counter.load(Ordering::SeqCst)
            );
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    }

    let tmp = TempDir::new().expect("tmp");
    let clock = Arc::new(MockClock::new(
        chrono::DateTime::parse_from_rfc3339("2026-12-25T12:00:00Z")
            .expect("ts")
            .with_timezone(&Utc),
    ));
    let adapter = Arc::new(EtagEnrichAdapter {
        list_calls: AtomicUsize::new(0),
        forced_list_calls: AtomicUsize::new(0),
        enrich_calls: AtomicUsize::new(0),
        return_304_when_etag: AtomicBool::new(true),
    });
    let mut reg = AdapterRegistry::new();
    reg.register(adapter.clone());

    let mut opts = CoreEngineOptions::with_paths(AppPaths::in_directory(tmp.path()));
    opts.in_memory_storage = true;
    opts.in_memory_config = true;
    opts.credential_store = Some(Arc::new(InMemoryCredentialStore::new()));
    opts.clock = Some(clock.clone());
    opts.registry = Some(reg);
    opts.enable_background_scheduler = true;

    let engine = CoreEngine::build(opts).expect("build");
    engine.start().await.expect("start");
    engine
        .add_account_pat(
            ForgeKind::GitHub,
            "github.com",
            SecretString::from("tok".to_string()),
            None,
            None,
        )
        .await
        .expect("add");
    wait_for(&adapter.list_calls, 1).await;
    wait_for(&adapter.enrich_calls, 1).await;

    // Bug 2: UI, platform, filter, and interval-only changes MUST NOT trigger any immediate HTTP sync!
    engine
        .modify_config(|c| {
            c.ui.language = Some(Language::ZhHans);
            c.ui.theme = Theme::Dark;
            c.ui.wrap_notification_title = true;
            c.platform.notification_volume = 75;
            c.platform.show_notifications_count_in_tray = false;
            c.filters.hide_bots = true;
        })
        .expect("ui/platform update");
    engine
        .modify_config(|c| {
            c.settings.fetch_interval_ms = 120_000;
        })
        .expect("interval update");
    tokio::time::sleep(Duration::from_millis(80)).await;
    assert_eq!(
        adapter.list_calls.load(Ordering::SeqCst),
        1,
        "UI/platform/filter/interval config updates must not trigger HTTP sync"
    );

    // Bug 4a: First window focus immediately after launch MUST NOT nuke fresh enrichment cache!
    assert!(
        !engine.notify_window_focused().await.expect("focus 1"),
        "initial focus within fetch_interval_ms must be throttled"
    );
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert_eq!(adapter.list_calls.load(Ordering::SeqCst), 1);
    assert_eq!(adapter.enrich_calls.load(Ordering::SeqCst), 1);

    // Bug 4b: After advancing past fetch_interval_ms (120s), focus with detailed_notifications=true
    // clears enrichment cache AND triggers SyncForceOnce so ETag 304 is bypassed and enrichment reruns!
    clock.advance_std(Duration::from_secs(120));
    assert!(
        engine.notify_window_focused().await.expect("focus 2"),
        "focus after interval must invalidate enrichment cache"
    );
    wait_for(&adapter.list_calls, 2).await;
    wait_for(&adapter.enrich_calls, 2).await;
    assert_eq!(
        adapter.forced_list_calls.load(Ordering::SeqCst),
        2,
        "window focus refresh must bypass ETag 304 once to actually re-enrich"
    );

    // Bug 4c: With detailed_notifications=false, window focus is a no-op even after interval elapses.
    engine
        .modify_config(|c| {
            c.settings.detailed_notifications = false;
        })
        .expect("disable detailed");
    wait_for(&adapter.list_calls, 3).await;
    clock.advance_std(Duration::from_secs(120));
    assert!(
        !engine
            .notify_window_focused()
            .await
            .expect("focus detailed off"),
        "window focus must skip invalidation when detailed_notifications=false"
    );
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert_eq!(adapter.list_calls.load(Ordering::SeqCst), 3);

    // Bug 2b: Re-enabling detailed_notifications (false -> true) triggers SyncForceOnce bypassing 304.
    engine
        .modify_config(|c| {
            c.settings.detailed_notifications = true;
        })
        .expect("re-enable detailed");
    wait_for(&adapter.list_calls, 4).await;
    assert!(
        adapter.forced_list_calls.load(Ordering::SeqCst) >= 3,
        "toggling detailed_notifications false->true must force-bypass stale 304 checkpoint"
    );

    engine.shutdown().await.expect("shutdown");
}

#[tokio::test]
async fn regression_server_owned_delayed_rows_settle_on_304_with_inflight_mutation_guard() {
    use std::sync::atomic::{AtomicBool, Ordering};

    use async_trait::async_trait;
    use forgecue_adapters::{
        AccountWebUrls, ActionOutcome, AuthVerifyRequest, AuthenticatedAccountInfo, ForgeAdapter,
        ListNotificationsOptions, ListNotificationsOutcome, ResolvedAuth, UrlResolveIntent,
    };
    use forgecue_models::{
        Account, AuthenticatedUser, ContainerKind, CoreError, Notification, NotificationReason,
        PlatformKind, ReadStateOwnership, Repository, RepositoryOwner, Subject, SubjectType,
        UserType,
    };
    use tokio::sync::Notify;

    struct ServerDelayed304Adapter {
        not_modified: AtomicBool,
        pause_next: AtomicBool,
        entered: Notify,
        release: Notify,
    }

    #[async_trait]
    impl ForgeAdapter for ServerDelayed304Adapter {
        fn forge_kind(&self) -> ForgeKind {
            ForgeKind::GitHub
        }
        fn validate_hostname(&self, h: &str) -> Result<String, CoreError> {
            Ok(h.trim().to_string())
        }
        fn validate_token(&self, _: &str) -> Result<(), CoreError> {
            Ok(())
        }
        async fn fetch_authenticated_user(
            &self,
            _: &AuthVerifyRequest,
            _: &CancellationToken,
        ) -> Result<AuthenticatedAccountInfo, CoreError> {
            Ok(AuthenticatedAccountInfo {
                user: AuthenticatedUser {
                    id: "u-304".to_string(),
                    login: "srv".to_string(),
                    name: None,
                    avatar_url: None,
                },
                platform: PlatformKind::GitHubCloud,
                version: None,
                scopes: vec!["notifications".to_string()],
                resolved_cli_identity: None,
            })
        }
        async fn list_notifications(
            &self,
            account: &Account,
            _: &ResolvedAuth,
            opts: &ListNotificationsOptions,
            _: &CancellationToken,
        ) -> Result<ListNotificationsOutcome, CoreError> {
            if self.not_modified.load(Ordering::SeqCst) {
                if self.pause_next.swap(false, Ordering::SeqCst) {
                    self.entered.notify_one();
                    self.release.notified().await;
                }
                return Ok(ListNotificationsOutcome::NotModified {
                    etag: opts.if_none_match.clone(),
                    last_modified: None,
                    poll_interval_secs: None,
                    rate_limit_reset_at: None,
                });
            }
            let mk = |id: &str| Notification {
                id: id.to_string(),
                account_id: account.id.clone(),
                forge: ForgeKind::GitHub,
                unread: true,
                updated_at: Utc::now(),
                reason: NotificationReason::Mention,
                subject: Subject::base(format!("Item {id}"), SubjectType::Issue, None, None),
                repository: Repository {
                    name: "repo".to_string(),
                    full_name: "org/repo".to_string(),
                    html_url: Url::parse("https://github.com/org/repo").expect("url"),
                    owner: RepositoryOwner {
                        login: "org".to_string(),
                        avatar_url: None,
                        user_type: UserType::Organization,
                    },
                    kind: ContainerKind::Repository,
                },
                order: 0,
                forge_metadata: None,
            };
            Ok(ListNotificationsOutcome::Fetched {
                notifications: vec![mk("n1"), mk("n2")],
                etag: Some("\"etag-srv\"".to_string()),
                last_modified: None,
                poll_interval_secs: None,
                rate_limit_reset_at: None,
                sso_required: false,
            })
        }
        async fn mark_as_read(
            &self,
            _: &Account,
            _: &ResolvedAuth,
            ids: &[String],
            _: &CancellationToken,
        ) -> Vec<ActionOutcome> {
            ActionOutcome::all_ok(ids)
        }
        async fn mark_as_done(
            &self,
            _: &Account,
            _: &ResolvedAuth,
            ids: &[String],
            _: &CancellationToken,
        ) -> Vec<ActionOutcome> {
            ActionOutcome::all_ok(ids)
        }
        async fn unsubscribe(
            &self,
            _: &Account,
            _: &ResolvedAuth,
            _: &str,
            _: &CancellationToken,
        ) -> Result<(), CoreError> {
            Ok(())
        }
        async fn resolve_notification_url(
            &self,
            _: &Account,
            _: &ResolvedAuth,
            n: &Notification,
            _: UrlResolveIntent,
            _: &CancellationToken,
        ) -> Result<Url, CoreError> {
            Ok(n.default_web_url())
        }
        fn account_web_urls(&self, _: &Account) -> AccountWebUrls {
            AccountWebUrls::default()
        }
    }

    let tmp = TempDir::new().expect("tmp");
    let creds = Arc::new(InMemoryCredentialStore::new());
    let adapter = Arc::new(ServerDelayed304Adapter {
        not_modified: AtomicBool::new(false),
        pause_next: AtomicBool::new(false),
        entered: Notify::new(),
        release: Notify::new(),
    });
    let mut reg = AdapterRegistry::new();
    reg.register(adapter.clone());

    let mut opts = CoreEngineOptions::with_paths(AppPaths::in_directory(tmp.path()));
    opts.credential_store = Some(creds.clone());
    opts.registry = Some(reg);
    opts.enable_background_scheduler = false;
    let engine = CoreEngine::build(opts).expect("build");
    engine.start().await.expect("start");
    engine
        .modify_config(|c| {
            c.settings.delay_notification_state = true;
            c.settings.fetch_read_notifications = false;
            c.settings.detailed_notifications = false;
        })
        .expect("cfg");

    let acct = engine
        .add_account_pat(
            ForgeKind::GitHub,
            "github.com",
            SecretString::from("tok".to_string()),
            None,
            None,
        )
        .await
        .expect("add");
    assert_eq!(
        acct.capabilities().read_state_ownership,
        ReadStateOwnership::Server
    );

    let snap1 = engine.sync_all(false, None).await.expect("sync 1");
    assert_eq!(snap1.total_count, 2);

    // Mark n1 read before 304 -> stays visible with unread=false while delayed.
    engine
        .mark_as_read(&acct.id, &["n1".to_string()], None)
        .await
        .expect("read n1");
    assert_eq!(engine.snapshot().total_count, 2);
    assert_eq!(engine.snapshot().unread_count, 1);

    // Next sync returns 304; pause mid-flight so we mark n2 read WHILE 304 is in flight!
    adapter.not_modified.store(true, Ordering::SeqCst);
    adapter.pause_next.store(true, Ordering::SeqCst);
    let entered = adapter.entered.notified();
    let eng_clone = Arc::clone(&engine);
    let sync_task = tokio::spawn(async move { eng_clone.sync_all(false, None).await });
    tokio::time::timeout(Duration::from_secs(2), entered)
        .await
        .expect("304 entered");

    engine
        .mark_as_read(&acct.id, &["n2".to_string()], None)
        .await
        .expect("read n2 mid-304");
    adapter.release.notify_one();

    let snap_304_a = sync_task.await.expect("join").expect("304 a");
    // n1 settled & pruned; n2 (actioned during in-flight 304) preserved!
    assert_eq!(snap_304_a.total_count, 1);
    assert_eq!(snap_304_a.unread_count, 0);
    assert_eq!(
        snap_304_a.account_notifications[0].notifications[0].id,
        "n2"
    );

    // Next 304 sync settles n2 too and persists pruning to SQLite.
    let snap_304_b = engine.sync_all(false, None).await.expect("304 b");
    assert_eq!(snap_304_b.total_count, 0);
    assert_eq!(snap_304_b.unread_count, 0);
    engine.shutdown().await.expect("shutdown");

    // Verify SQLite persistence survived restart.
    let mut opts2 = CoreEngineOptions::with_paths(AppPaths::in_directory(tmp.path()));
    opts2.credential_store = Some(creds);
    opts2.enable_background_scheduler = false;
    let engine2 = CoreEngine::build(opts2).expect("restart");
    assert_eq!(
        engine2.snapshot().total_count,
        0,
        "pruned delayed rows must be persisted in SQLite across restart"
    );
    engine2.shutdown().await.expect("shutdown2");
}

#[tokio::test]
async fn regression_widening_scope_and_sidebar_category_counts_end_to_end() {
    use std::sync::atomic::{AtomicBool, Ordering};

    use async_trait::async_trait;
    use forgecue_adapters::{
        AccountWebUrls, ActionOutcome, AuthVerifyRequest, AuthenticatedAccountInfo, ForgeAdapter,
        ListNotificationsOptions, ListNotificationsOutcome, ResolvedAuth, UrlResolveIntent,
    };
    use forgecue_models::{
        Account, AuthenticatedUser, ContainerKind, CoreError, InboxCategory, Notification,
        NotificationReason, NotificationUser, PlatformKind, Repository, RepositoryOwner, Subject,
        SubjectType, UserType, UserTypeFilter,
    };

    struct ScopeAndFilterAdapter {
        include_historical: AtomicBool,
    }

    #[async_trait]
    impl ForgeAdapter for ScopeAndFilterAdapter {
        fn forge_kind(&self) -> ForgeKind {
            ForgeKind::GitHub
        }
        fn validate_hostname(&self, h: &str) -> Result<String, CoreError> {
            Ok(h.trim().to_string())
        }
        fn validate_token(&self, _: &str) -> Result<(), CoreError> {
            Ok(())
        }
        async fn fetch_authenticated_user(
            &self,
            req: &AuthVerifyRequest,
            _: &CancellationToken,
        ) -> Result<AuthenticatedAccountInfo, CoreError> {
            Ok(AuthenticatedAccountInfo {
                user: AuthenticatedUser {
                    id: req.hostname.clone(),
                    login: req.hostname.clone(),
                    name: None,
                    avatar_url: None,
                },
                platform: PlatformKind::GitHubCloud,
                version: None,
                scopes: vec!["notifications".to_string()],
                resolved_cli_identity: None,
            })
        }
        async fn list_notifications(
            &self,
            account: &Account,
            _: &ResolvedAuth,
            opts: &ListNotificationsOptions,
            _: &CancellationToken,
        ) -> Result<ListNotificationsOutcome, CoreError> {
            let mk = |id: &str, reason: NotificationReason, is_bot: bool| {
                let mut subject =
                    Subject::base(format!("Item {id}"), SubjectType::PullRequest, None, None);
                subject.author = Some(NotificationUser {
                    login: if is_bot {
                        "bot[bot]".to_string()
                    } else {
                        "alice".to_string()
                    },
                    name: None,
                    avatar_url: None,
                    html_url: None,
                    user_type: if is_bot {
                        UserType::Bot
                    } else {
                        UserType::User
                    },
                });
                Notification {
                    id: format!("{}-{id}", account.hostname),
                    account_id: account.id.clone(),
                    forge: ForgeKind::GitHub,
                    unread: true,
                    updated_at: Utc::now(),
                    reason,
                    subject,
                    repository: Repository {
                        name: "repo".to_string(),
                        full_name: "org/repo".to_string(),
                        html_url: Url::parse("https://github.com/org/repo").expect("url"),
                        owner: RepositoryOwner {
                            login: "org".to_string(),
                            avatar_url: None,
                            user_type: UserType::Organization,
                        },
                        kind: ContainerKind::Repository,
                    },
                    order: 0,
                    forge_metadata: None,
                }
            };
            let mut items = vec![mk(
                "human-review",
                NotificationReason::ReviewRequested,
                false,
            )];
            if !opts.participating || self.include_historical.load(Ordering::SeqCst) {
                items.push(mk("bot-review", NotificationReason::ReviewRequested, true));
                items.push(mk("mention", NotificationReason::Mention, false));
            }
            Ok(ListNotificationsOutcome::Fetched {
                notifications: items,
                etag: None,
                last_modified: None,
                poll_interval_secs: None,
                rate_limit_reset_at: None,
                sso_required: false,
            })
        }
        async fn mark_as_read(
            &self,
            _: &Account,
            _: &ResolvedAuth,
            ids: &[String],
            _: &CancellationToken,
        ) -> Vec<ActionOutcome> {
            ActionOutcome::all_ok(ids)
        }
        async fn mark_as_done(
            &self,
            _: &Account,
            _: &ResolvedAuth,
            ids: &[String],
            _: &CancellationToken,
        ) -> Vec<ActionOutcome> {
            ActionOutcome::all_ok(ids)
        }
        async fn unsubscribe(
            &self,
            _: &Account,
            _: &ResolvedAuth,
            _: &str,
            _: &CancellationToken,
        ) -> Result<(), CoreError> {
            Ok(())
        }
        async fn resolve_notification_url(
            &self,
            _: &Account,
            _: &ResolvedAuth,
            n: &Notification,
            _: UrlResolveIntent,
            _: &CancellationToken,
        ) -> Result<Url, CoreError> {
            Ok(n.default_web_url())
        }
        fn account_web_urls(&self, _: &Account) -> AccountWebUrls {
            AccountWebUrls::default()
        }
    }

    let tmp = TempDir::new().expect("tmp");
    let adapter = Arc::new(ScopeAndFilterAdapter {
        include_historical: AtomicBool::new(false),
    });
    let mut reg = AdapterRegistry::new();
    reg.register(adapter);

    let mut opts = CoreEngineOptions::with_paths(AppPaths::in_directory(tmp.path()));
    opts.in_memory_storage = true;
    opts.in_memory_config = true;
    opts.credential_store = Some(Arc::new(InMemoryCredentialStore::new()));
    opts.registry = Some(reg);
    opts.enable_background_scheduler = false;
    let engine = CoreEngine::build(opts).expect("build");
    engine.start().await.expect("start");

    engine
        .modify_config(|c| {
            c.settings.participating = true;
            c.settings.detailed_notifications = false;
        })
        .expect("narrow");

    let a1 = engine
        .add_account_pat(
            ForgeKind::GitHub,
            "a1.example.com",
            SecretString::from("tok1".to_string()),
            None,
            None,
        )
        .await
        .expect("a1");
    let a2 = engine
        .add_account_pat(
            ForgeKind::GitHub,
            "a2.example.com",
            SecretString::from("tok2".to_string()),
            None,
            None,
        )
        .await
        .expect("a2");
    engine.sync_all(true, None).await.expect("initial");

    // Bug 3: Widening participating true -> false must NOT emit NewNotificationsArrived storm!
    let (_s, mut sub) = engine.subscribe_with_snapshot();
    engine
        .modify_config(|c| {
            c.settings.participating = false;
            c.filters.hide_bots = true;
        })
        .expect("widen + hide_bots");
    engine.sync_all(true, None).await.expect("widened sync");

    while let Ok(Some(EventStreamItem::Event(ev))) =
        tokio::time::timeout(Duration::from_millis(30), sub.recv()).await
    {
        assert!(
            !matches!(ev, StateEvent::NewNotificationsArrived { .. }),
            "widening participating=true->false must not fire OS notification storm"
        );
    }

    // Bug 6: Restrict local_account_filters to a1 with hide_bots=true.
    engine
        .set_local_account_filters(vec![a1.id.clone()])
        .await
        .expect("local account filter");

    let snap = engine.snapshot();
    let facets = engine.facet_counts();
    // a1 has 2 visible items (human-review + mention; bot-review hidden by hide_bots)
    assert_eq!(snap.total_count, 2);
    assert_eq!(snap.unread_count, 2);
    assert_eq!(snap.badge_count, 2);
    // Sidebar account rows still receive unread counts for BOTH a1 and a2!
    assert_eq!(snap.per_account_unread.get(&a1.id), Some(&2));
    assert_eq!(snap.per_account_unread.get(&a2.id), Some(&2));
    // Sidebar categories never exceed snap.total_count!
    assert_eq!(facets.categories.get(&InboxCategory::All), Some(&2));
    assert_eq!(facets.categories.get(&InboxCategory::Unread), Some(&2));
    assert_eq!(facets.categories.get(&InboxCategory::Reviews), Some(&1));
    assert_eq!(facets.categories.get(&InboxCategory::Mentions), Some(&1));
    for &cat in InboxCategory::ALL {
        assert!(facets.categories.get(&cat).copied().unwrap_or(0) <= snap.total_count);
    }
    // Filter-picker facets remain unfiltered so Settings -> Filters checkboxes stay populated!
    assert_eq!(facets.user_types.get(&UserTypeFilter::Bot), Some(&2));
    assert_eq!(facets.accounts.get(&a1.id), Some(&3));
    assert_eq!(facets.accounts.get(&a2.id), Some(&3));

    engine.shutdown().await.expect("shutdown");
}
