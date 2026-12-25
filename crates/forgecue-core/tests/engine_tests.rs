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
            self.forge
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
                platform: self.platform,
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
                        forge: self.forge,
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
