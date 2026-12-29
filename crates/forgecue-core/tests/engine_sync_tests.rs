//! Synchronization, ETag 304, enrichment, tokenized URL isolation, and per-account scheduling tests.
#![allow(clippy::expect_used)]

mod common;

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex as StdMutex};
use std::time::Duration;

use async_trait::async_trait;
use chrono::Utc;
use forgecue_adapters::{
    AccountWebUrls, ActionOutcome, AdapterRegistry, AuthVerifyRequest, AuthenticatedAccountInfo,
    FeedAdapter, ForgeAdapter, GitHubAdapter, GitLabAdapter, ListNotificationsOptions,
    ListNotificationsOutcome, ResolvedAuth, UrlResolveIntent,
};
use forgecue_core::{CoreEngine, CoreEngineOptions, Storage};
use forgecue_models::{
    Account, AccountId, AuthMethod, AuthenticatedUser, ContainerKind, CoreError, ErrorKind,
    EventStreamItem, ForgeKind, InboxCategory, InboxStatus, Notification, NotificationQuery,
    NotificationReason, NotificationUser, PlatformKind, ReadStateOwnership, Repository,
    RepositoryOwner, SearchToken, SortOrder, StateEvent, Subject, SubjectType, UserType,
    UserTypeFilter,
};
use forgecue_platform::{
    AppPaths, AtomicNetworkMonitor, CredentialStore, InMemoryCredentialStore, MockClock,
    RecordingUrlOpener,
};
use secrecy::{ExposeSecret, SecretString};
use serde_json::json;
use tempfile::TempDir;
use tokio::sync::Notify;
use tokio_util::sync::CancellationToken;
use url::Url;
use wiremock::matchers::{header, method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

use common::{fast_http, wait_until};

#[tokio::test]
async fn multi_account_sync_etag_304_actions_and_persistence_across_restart() {
    let github_server = MockServer::start().await;
    let gitlab_server = MockServer::start().await;
    let tmp = TempDir::new().expect("tmp");
    let creds = Arc::new(InMemoryCredentialStore::new());
    let url_opener = Arc::new(RecordingUrlOpener::new());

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

    let snap1 = engine.sync_all(false, None).await.expect("sync 1");
    assert_eq!(snap1.total_count, 2);
    assert_eq!(snap1.unread_count, 2);

    let snap2 = engine.sync_all(false, None).await.expect("sync 2");
    assert_eq!(snap2.total_count, 2);

    let ordered = engine.query_notifications(&NotificationQuery {
        sort_order: SortOrder::UpdatedDesc,
        ..NotificationQuery::default()
    });
    assert_eq!(ordered[0].id, "88");
    assert_eq!(ordered[1].id, "gh-10");
    assert!(ordered[1].subject.enriched);

    let opened_url = engine
        .open_notification(&gh_acct.id, "gh-10", None)
        .await
        .expect("open");
    assert!(opened_url.as_str().contains("notification_referrer_id="));
    assert_eq!(url_opener.opened().len(), 1);
    assert_eq!(engine.snapshot().total_count, 1);

    let ev = tokio::time::timeout(Duration::from_secs(1), sub.recv())
        .await
        .expect("recv timeout")
        .expect("event");
    assert!(matches!(
        ev,
        EventStreamItem::Event(StateEvent::EngineStarted { .. })
    ));

    engine.shutdown().await.expect("shutdown");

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

    Mock::given(method("GET"))
        .and(path("/notifications"))
        .and(header("if-none-match", "\"etag-1\""))
        .respond_with(ResponseTemplate::new(500))
        .up_to_n_times(1)
        .mount(&github_server)
        .await;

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

    engine.notify_network_change(true);
    assert!(!engine.snapshot().is_recovering);

    let mut cfg = engine.config();
    cfg.settings.detailed_notifications = false;
    engine.update_config(&cfg).await.expect("update config");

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

    let s1 = engine.sync_all(false, None).await.expect("sync 1");
    assert_eq!(s1.total_count, 1);
    assert!(
        !s1.account_notifications[0].notifications[0]
            .subject
            .enriched
    );

    let s2 = engine.sync_all(false, None).await.expect("sync 2");
    assert_eq!(s2.status, InboxStatus::Error);
    assert!(s2.account_notifications[0].error.is_some());

    let s3 = engine.sync_all(false, None).await.expect("sync 3");
    assert_eq!(s3.status, InboxStatus::Success);
    assert!(s3.account_notifications[0].error.is_none());
    assert_eq!(s3.total_count, 1);

    let mut cfg2 = engine.config();
    cfg2.settings.detailed_notifications = true;
    engine.update_config(&cfg2).await.expect("enable detailed");
    let s4 = engine.sync_all(false, None).await.expect("sync 4");
    assert_eq!(s4.total_count, 1);
    assert!(
        s4.account_notifications[0].notifications[0]
            .subject
            .enriched
    );

    let cancel = CancellationToken::new();
    cancel.cancel();
    let cancel_res = engine.sync_all(true, Some(&cancel)).await;
    assert!(cancel_res.is_err_and(|e| e.kind == ErrorKind::Cancelled));
    assert_ne!(engine.snapshot().status, InboxStatus::Loading);

    engine.shutdown().await.expect("shutdown");
}

#[tokio::test]
async fn p1_coalesced_forced_sync_waits_for_rerun_and_concurrent_config_modify_is_atomic() {
    struct SlowCountingAdapter {
        calls: AtomicUsize,
        first_entered: Notify,
        release_first: Notify,
    }

    #[async_trait]
    impl ForgeAdapter for SlowCountingAdapter {
        fn forge_kind(&self) -> ForgeKind {
            ForgeKind::Feed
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
            account: &Account,
            _: &ResolvedAuth,
            _: &ListNotificationsOptions,
            _: &CancellationToken,
        ) -> Result<ListNotificationsOutcome, CoreError> {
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
    let adapter = Arc::new(SlowCountingAdapter {
        calls: AtomicUsize::new(0),
        first_entered: Notify::new(),
        release_first: Notify::new(),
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

    let e2 = Arc::clone(&engine);
    let id2 = acct.id.clone();
    let t2 = tokio::spawn(async move { e2.sync_account(&id2, true, None).await });
    tokio::task::yield_now().await;

    adapter.release_first.notify_one();
    t1.await.expect("join1").expect("sync1");
    t2.await.expect("join2").expect("sync2");

    assert_eq!(adapter.calls.load(Ordering::SeqCst), 2);
    assert!(
        engine.get_notification(&acct.id, "sync-2").is_some(),
        "coalesced forced refresh must wait for rerun and observe fresh state"
    );

    // 8 concurrent async `modify_config` calls preserve every added search token!
    let mut handles = Vec::new();
    for idx in 0..8 {
        let e = Arc::clone(&engine);
        handles.push(tokio::spawn(async move {
            e.modify_config(move |cfg| {
                cfg.filters
                    .exclude_search_tokens
                    .push(SearchToken::parse(&format!("repo:org/r{idx}")).expect("search token"));
            })
            .await
        }));
    }
    for h in handles {
        h.await.expect("join").expect("modify");
    }
    let final_cfg = engine.config();
    assert_eq!(final_cfg.filters.exclude_search_tokens.len(), 8);

    // Concurrent Storage::open on a fresh SQLite DB succeeds without migration races
    let db_dir = TempDir::new().expect("db tmp");
    let db_path = db_dir.path().join("concurrent.sqlite");
    let mut open_handles = Vec::new();
    for _ in 0..4 {
        let p = db_path.clone();
        open_handles.push(std::thread::spawn(move || {
            Storage::open(&p).expect("concurrent Storage::open must succeed")
        }));
    }
    for h in open_handles {
        h.join().expect("thread join");
    }

    engine.shutdown().await.expect("shutdown");
}

#[tokio::test]
async fn regression_server_owned_delayed_rows_settle_on_304_with_inflight_mutation_guard() {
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
        .await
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

    engine
        .mark_as_read(&acct.id, &["n1".to_string()], None)
        .await
        .expect("read n1");
    assert_eq!(engine.snapshot().total_count, 2);
    assert_eq!(engine.snapshot().unread_count, 1);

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
    assert_eq!(snap_304_a.total_count, 1);
    assert_eq!(snap_304_a.unread_count, 0);
    assert_eq!(
        snap_304_a.account_notifications[0].notifications[0].id,
        "n2"
    );

    let snap_304_b = engine.sync_all(false, None).await.expect("304 b");
    assert_eq!(snap_304_b.total_count, 0);
    assert_eq!(snap_304_b.unread_count, 0);
    engine.shutdown().await.expect("shutdown");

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
        .await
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

    let (_s, mut sub) = engine.subscribe_with_snapshot();
    engine
        .modify_config(|c| {
            c.settings.participating = false;
            c.filters.hide_bots = true;
        })
        .await
        .expect("widen + hide_bots");
    engine.sync_all(true, None).await.expect("widened sync");

    while let Ok(Some(EventStreamItem::Event(ev))) =
        tokio::time::timeout(Duration::from_millis(20), sub.recv()).await
    {
        assert!(
            !matches!(ev, StateEvent::NewNotificationsArrived { .. }),
            "widening participating=true->false must not fire OS notification storm"
        );
    }

    engine
        .set_local_account_filters(vec![a1.id.clone()])
        .await
        .expect("local account filter");

    let snap = engine.snapshot();
    let facets = engine.facet_counts();
    assert_eq!(snap.total_count, 2);
    assert_eq!(snap.unread_count, 2);
    assert_eq!(snap.badge_count, 2);
    assert_eq!(snap.per_account_unread.get(&a1.id), Some(&2));
    assert_eq!(snap.per_account_unread.get(&a2.id), Some(&2));
    assert_eq!(facets.categories.get(&InboxCategory::All), Some(&2));
    assert_eq!(facets.categories.get(&InboxCategory::Unread), Some(&2));
    assert_eq!(facets.categories.get(&InboxCategory::Reviews), Some(&1));
    assert_eq!(facets.categories.get(&InboxCategory::Mentions), Some(&1));
    for &cat in InboxCategory::ALL {
        assert!(facets.categories.get(&cat).copied().unwrap_or(0) <= snap.total_count);
    }
    assert_eq!(facets.user_types.get(&UserTypeFilter::Bot), Some(&2));
    assert_eq!(facets.accounts.get(&a1.id), Some(&3));
    assert_eq!(facets.accounts.get(&a2.id), Some(&3));

    engine.shutdown().await.expect("shutdown");
}

/// P0-3 regression: End-to-end tokenized URL secret isolation across enrollment, SQLite,
/// serialized snapshots, live sync via `ResolvedAuth::WithResourceUrl`, metadata refresh,
/// account removal, AND automatic legacy SQLite migration on `CoreEngine::build`.
#[tokio::test]
async fn tokenized_url_secret_is_isolated_from_sqlite_and_snapshots_and_migrated_on_startup() {
    let server = MockServer::start().await;
    let atom_body = r#"<?xml version="1.0" encoding="utf-8"?>
<feed xmlns="http://www.w3.org/2005/Atom">
  <id>tag:feeds.example.com,2026:private</id>
  <title>Private Security Feed</title>
  <updated>2026-12-25T10:00:00Z</updated>
  <link href="https://feeds.example.com/private" rel="alternate"/>
  <entry>
    <id>tag:feeds.example.com,2026:alert-1</id>
    <title>Advisory #1</title>
    <updated>2026-12-25T10:00:00Z</updated>
    <link href="https://feeds.example.com/private/1"/>
  </entry>
</feed>"#;

    // Only accept requests carrying `?token=supersecret` or `?token=legacysecret`!
    Mock::given(method("GET"))
        .and(path("/private.atom"))
        .and(query_param("token", "supersecret"))
        .respond_with(
            ResponseTemplate::new(200)
                .insert_header("content-type", "application/atom+xml")
                .set_body_string(atom_body),
        )
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/private.atom"))
        .and(query_param("token", "legacysecret"))
        .respond_with(
            ResponseTemplate::new(200)
                .insert_header("content-type", "application/atom+xml")
                .set_body_string(atom_body),
        )
        .mount(&server)
        .await;

    let tmp = TempDir::new().expect("tmp");
    let paths = AppPaths::in_directory(tmp.path());
    let creds = Arc::new(InMemoryCredentialStore::new());

    let build_engine = || {
        let http = fast_http();
        let mut reg = AdapterRegistry::new();
        reg.register(Arc::new(FeedAdapter::new(http.clone())));
        let mut opts = CoreEngineOptions::with_paths(paths.clone());
        opts.credential_store = Some(creds.clone());
        opts.registry = Some(reg);
        opts.http_client = Some(http);
        opts.enable_background_scheduler = false;
        CoreEngine::build(opts).expect("engine")
    };

    let engine = build_engine();
    engine.start().await.expect("start");

    let tokenized_url = format!("{}/private.atom?token=supersecret", server.uri());
    let acct = engine
        .add_account_public(ForgeKind::Feed, &tokenized_url, None)
        .await
        .expect("enroll tokenized feed");

    // 1. Persisted Account, EngineStateSnapshot, and raw SQLite MUST contain ZERO occurrences of `supersecret`!
    assert!(!acct.hostname.contains("supersecret"));
    assert!(!acct.id.as_str().contains("supersecret"));
    assert_eq!(acct.hostname, format!("{}/private.atom", server.uri()));

    let acct_json = serde_json::to_string(&acct).expect("serialize account");
    assert!(
        !acct_json.contains("supersecret"),
        "serialized Account leaked secret: {acct_json}"
    );
    let snap_json = serde_json::to_string(&engine.snapshot()).expect("serialize snapshot");
    assert!(
        !snap_json.contains("supersecret"),
        "serialized EngineStateSnapshot leaked secret: {snap_json}"
    );

    let check_sqlite_no_secret = |secret: &str| {
        let conn = rusqlite::Connection::open(&paths.database_file).expect("open raw sqlite");
        let mut stmt = conn
            .prepare("SELECT id, hostname, payload_json FROM accounts")
            .expect("prepare");
        let rows: Vec<(String, String, String)> = stmt
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .expect("query")
            .collect::<Result<Vec<_>, _>>()
            .expect("rows");
        assert_eq!(rows.len(), 1);
        for (id, host, payload) in rows {
            assert!(!id.contains(secret), "accounts.id leaked URL query secret");
            assert!(
                !host.contains(secret),
                "accounts.hostname leaked URL query secret"
            );
            assert!(
                !payload.contains(secret),
                "accounts.payload_json leaked URL query secret"
            );
        }
    };
    check_sqlite_no_secret("supersecret");

    // 2. CredentialStore holds the real tokenized URL under `url_credential_key()`
    let stored_url = creds
        .get_secret(&acct.url_credential_key())
        .await
        .expect("get url secret")
        .expect("url secret present");
    assert_eq!(stored_url.expose_secret(), tokenized_url);

    // 3. Sync and metadata refresh BOTH fetch the real tokenized URL via `ResolvedAuth::WithResourceUrl`!
    let snap = engine.sync_all(true, None).await.expect("sync tokenized");
    assert_eq!(snap.total_count, 1);
    assert_eq!(
        snap.account_notifications[0].notifications[0].subject.title,
        "Advisory #1"
    );
    let refreshed = engine
        .refresh_account_metadata(&acct.id, None)
        .await
        .expect("refresh tokenized");
    assert!(!refreshed.hostname.contains("supersecret"));
    check_sqlite_no_secret("supersecret");

    // 4. Removing the account deletes `url_credential_key()` from `CredentialStore`!
    assert!(engine.remove_account(&acct.id).await.expect("remove"));
    assert!(
        creds
            .get_secret(&acct.url_credential_key())
            .await
            .expect("check deleted")
            .is_none(),
        "remove_account must delete url_credential_key from CredentialStore"
    );
    engine.shutdown().await.expect("shutdown");

    // 5. Startup migration: seed a LEGACY SQLite account row whose `hostname` still contains `?token=legacysecret`
    let legacy_url = format!("{}/private.atom?token=legacysecret", server.uri());
    let legacy_acct = Account {
        id: AccountId::generate(&ForgeKind::Feed, &legacy_url, &legacy_url, AuthMethod::None),
        forge: ForgeKind::Feed,
        method: AuthMethod::None,
        platform: PlatformKind::Feed,
        hostname: legacy_url.clone(),
        version: Some("Atom".to_string()),
        client_id: None,
        username: None,
        cli_identity: None,
        user: AuthenticatedUser {
            id: forgecue_models::redacted_url_identity(&legacy_url),
            login: "Private Security Feed".to_string(),
            name: Some("Private Security Feed".to_string()),
            avatar_url: None,
        },
        scopes: Vec::new(),
        credential_generation: 1,
        position: 0,
        created_at: Utc::now(),
        last_refreshed_at: None,
        delivery_policy: None,
    };
    {
        let storage = Storage::open(&paths.database_file).expect("open storage");
        storage
            .upsert_account(&legacy_acct)
            .expect("seed legacy row");
    }

    // Rebuilding CoreEngine MUST automatically migrate legacy row into CredentialStore & sanitize SQLite!
    let engine2 = build_engine();
    engine2.start().await.expect("start2");

    check_sqlite_no_secret("legacysecret");
    let migrated_snap_json =
        serde_json::to_string(&engine2.snapshot()).expect("serialize migrated snapshot");
    assert!(!migrated_snap_json.contains("legacysecret"));

    let migrated_url = creds
        .get_secret(&legacy_acct.url_credential_key())
        .await
        .expect("get migrated url")
        .expect("migrated url must be stored in CredentialStore");
    assert_eq!(migrated_url.expose_secret(), legacy_url);

    let snap2 = engine2
        .sync_all(true, None)
        .await
        .expect("sync migrated legacy feed");
    assert_eq!(snap2.total_count, 1);

    // Full reset must also delete `url_credential_key()` from `CredentialStore`!
    engine2.full_reset().await.expect("full_reset");
    assert!(
        creds
            .get_secret(&legacy_acct.url_credential_key())
            .await
            .expect("check deleted after reset")
            .is_none(),
        "full_reset must delete url_credential_key from CredentialStore"
    );

    engine2.shutdown().await.expect("shutdown2");
}

/// P1-4 regression: One account returning `X-Poll-Interval: 300` MUST NOT starve another
/// account polling at the user's 60s `fetch_interval_ms`.
#[tokio::test(start_paused = true)]
async fn per_account_scheduler_deadlines_prevent_slow_poll_interval_starvation() {
    struct MultiIntervalAdapter {
        calls_by_host: StdMutex<HashMap<String, usize>>,
        notify: Notify,
    }

    #[async_trait]
    impl ForgeAdapter for MultiIntervalAdapter {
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
            _: &ListNotificationsOptions,
            _: &CancellationToken,
        ) -> Result<ListNotificationsOutcome, CoreError> {
            {
                let mut counts = self.calls_by_host.lock().expect("lock");
                *counts.entry(account.hostname.clone()).or_insert(0) += 1;
            }
            self.notify.notify_waiters();
            let poll_interval_secs = if account.hostname == "slow.example.com" {
                Some(300)
            } else {
                None
            };
            Ok(ListNotificationsOutcome::Fetched {
                notifications: Vec::new(),
                etag: None,
                last_modified: None,
                poll_interval_secs,
                rate_limit_reset_at: None,
                sso_required: false,
            })
        }
        fn account_web_urls(&self, _: &Account) -> AccountWebUrls {
            AccountWebUrls::default()
        }
    }

    let tmp = TempDir::new().expect("tmp");
    let clock = Arc::new(MockClock::new(Utc::now()));
    let adapter = Arc::new(MultiIntervalAdapter {
        calls_by_host: StdMutex::new(HashMap::new()),
        notify: Notify::new(),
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

    let count_for = |host: &str| {
        adapter
            .calls_by_host
            .lock()
            .expect("lock")
            .get(host)
            .copied()
            .unwrap_or(0)
    };

    // Enroll both accounts BEFORE starting the scheduler so the initial sync runs both once
    // deterministically with zero enrollment-vs-scheduler interleaving.
    engine
        .add_account_pat(
            ForgeKind::GitHub,
            "slow.example.com",
            SecretString::from("tok-slow"),
            None,
            None,
        )
        .await
        .expect("add slow");
    engine
        .add_account_pat(
            ForgeKind::GitHub,
            "fast.example.com",
            SecretString::from("tok-fast"),
            None,
            None,
        )
        .await
        .expect("add fast");

    engine.start().await.expect("start");

    wait_until(
        Duration::from_secs(5),
        "initial sync of both accounts settles",
        || {
            count_for("slow.example.com") == 1
                && count_for("fast.example.com") == 1
                && engine.snapshot().status != InboxStatus::Loading
        },
    )
    .await;
    for _ in 0..8 {
        tokio::task::yield_now().await;
    }
    assert_eq!(count_for("slow.example.com"), 1);
    assert_eq!(count_for("fast.example.com"), 1);

    // Advance 60s four times (+60s, +120s, +180s, +240s): fast account MUST poll every minute
    // while slow account (X-Poll-Interval: 300s) stays untouched at 1 poll!
    for expected_fast in 2..=5 {
        clock.advance_std(Duration::from_secs(60));
        tokio::time::advance(Duration::from_secs(60)).await;
        wait_until(
            Duration::from_secs(5),
            &format!("fast account poll #{expected_fast} settles"),
            || {
                count_for("fast.example.com") == expected_fast
                    && engine.snapshot().status != InboxStatus::Loading
            },
        )
        .await;
        for _ in 0..8 {
            tokio::task::yield_now().await;
        }
        assert_eq!(
            count_for("slow.example.com"),
            1,
            "slow account (X-Poll-Interval=300s) must not be polled early at t={}s",
            (expected_fast - 1) * 60
        );
    }

    // Advance one more 60s tick (+300s): BOTH slow account (300s) and fast account (60s) are due!
    clock.advance_std(Duration::from_secs(60));
    tokio::time::advance(Duration::from_secs(60)).await;
    wait_until(
        Duration::from_secs(5),
        "slow account poll #2 and fast account poll #6 at 300s",
        || {
            count_for("slow.example.com") == 2
                && count_for("fast.example.com") == 6
                && engine.snapshot().status != InboxStatus::Loading
        },
    )
    .await;

    engine.shutdown().await.expect("shutdown");
}
