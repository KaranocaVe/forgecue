//! Notification actions, local watermarks, mixed-batch reconciliation, generation guards,
//! and local account filter parity tests.
#![allow(clippy::expect_used)]

mod common;

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex as StdMutex};
use std::time::Duration;

use async_trait::async_trait;
use chrono::Utc;
use forgecue_adapters::{
    AccountWebUrls, ActionOutcome, AdapterRegistry, AuthVerifyRequest, AuthenticatedAccountInfo,
    ForgeAdapter, GitHubAdapter, ListNotificationsOptions, ListNotificationsOutcome, ResolvedAuth,
    UrlResolveIntent,
};
use forgecue_core::{CoreEngine, CoreEngineOptions, Storage};
use forgecue_models::{
    Account, AccountDeliveryPolicy, AccountId, AuthMethod, AuthenticatedUser, ContainerKind,
    CoreError, CredentialRequirement, DoneSemantics, ErrorKind, EventStreamItem, ForgeCapabilities,
    ForgeKind, GroupBy, InboxCategory, Notification, NotificationQuery, NotificationReason,
    PlatformKind, ProviderDescriptor, ReadStateOwnership, Repository, RepositoryOwner, SortOrder,
    SourceCategory, StateEvent, Subject, SubjectType, Urgency, UserType,
};
use forgecue_platform::{
    AppPaths, CredentialStore, InMemoryCredentialStore, RecordingUrlOpener, UrlOpener,
};
use secrecy::SecretString;
use serde_json::json;
use tempfile::TempDir;
use tokio::sync::Notify;
use tokio_util::sync::CancellationToken;
use url::Url;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

#[tokio::test]
async fn local_watermark_read_resurfacing_hybrid_done_and_public_enrollment() {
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
        fn validate_hostname(&self, hostname: &str) -> Result<String, CoreError> {
            Ok(hostname.trim().to_string())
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
            account: &Account,
            _auth: &ResolvedAuth,
            _options: &ListNotificationsOptions,
            _cancel: &CancellationToken,
        ) -> Result<ListNotificationsOutcome, CoreError> {
            if *self.fail_sync.lock().expect("lock") {
                return Err(CoreError::new(ErrorKind::BadCredentials, "expired token"));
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
            _account: &Account,
            _auth: &ResolvedAuth,
            ids: &[String],
            _cancel: &CancellationToken,
        ) -> Vec<ActionOutcome> {
            self.remote_read_calls.fetch_add(1, Ordering::SeqCst);
            ActionOutcome::all_ok(ids)
        }
        async fn mark_as_done(
            &self,
            _account: &Account,
            _auth: &ResolvedAuth,
            ids: &[String],
            _cancel: &CancellationToken,
        ) -> Vec<ActionOutcome> {
            self.remote_done_calls.fetch_add(1, Ordering::SeqCst);
            ActionOutcome::all_ok(ids)
        }
        async fn resolve_notifications(
            &self,
            _account: &Account,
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
            _account: &Account,
            _auth: &ResolvedAuth,
            _id: &str,
            _cancel: &CancellationToken,
        ) -> Result<(), CoreError> {
            Err(CoreError::unsupported("unsupported"))
        }
        async fn resolve_notification_url(
            &self,
            _account: &Account,
            _auth: &ResolvedAuth,
            notification: &Notification,
            _intent: UrlResolveIntent,
            _cancel: &CancellationToken,
        ) -> Result<Url, CoreError> {
            Ok(notification.default_web_url())
        }
        fn account_web_urls(&self, _account: &Account) -> AccountWebUrls {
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
    opts.credential_store = Some(Arc::clone(&creds) as Arc<dyn CredentialStore>);
    opts.registry = Some(reg);
    opts.enable_background_scheduler = false;
    let engine = CoreEngine::build(opts).expect("engine");
    engine.start().await.expect("start");

    let feed_acct = engine
        .add_account_public(ForgeKind::Feed, "https://example.com/releases.atom", None)
        .await
        .expect("add public feed");
    assert_eq!(feed_acct.method, AuthMethod::None);
    assert!(feed_acct.credential_key().is_none());
    assert!(!feed_acct.effective_delivery_policy().notify_os);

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

    let snap1 = engine.sync_all(true, None).await.expect("sync1");
    assert_eq!(snap1.total_count, 3);
    assert_eq!(snap1.unread_count, 3);
    assert_eq!(snap1.badge_count, 3);
    assert_eq!(snap1.urgent_unread_count, 2);
    assert_eq!(snap1.failed_account_count, 0);

    let facets = engine.facet_counts();
    assert_eq!(facets.categories.get(&InboxCategory::Alerts), Some(&2));
    assert_eq!(facets.categories.get(&InboxCategory::Feeds), Some(&1));
    assert_eq!(facets.forges.get(&ForgeKind::Sentry), Some(&1));
    assert_eq!(
        facets.source_categories.get(&SourceCategory::Observability),
        Some(&1)
    );
    assert_eq!(facets.urgencies.get(&Urgency::Urgent), Some(&1));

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
    assert_eq!(deduped.len(), 2);
    assert!(deduped.iter().any(|n| n.forge == ForgeKind::Sentry));
    assert!(!deduped.iter().any(|n| n.forge == ForgeKind::Feed));

    let containers = engine.container_summaries();
    assert_eq!(containers.len(), 3);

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

    engine
        .mark_as_read(&feed_acct.id, &["entry-1".to_string()], None)
        .await
        .expect("read feed");
    assert_eq!(feed_adapter.remote_read_calls.load(Ordering::SeqCst), 0);
    let snap2 = engine.sync_all(true, None).await.expect("sync2");
    assert_eq!(snap2.total_count, 2);

    let (_s, mut sub) = engine.subscribe_with_snapshot();
    feed_adapter.items.lock().expect("lock")[0].1 = t2;
    let snap3 = engine.sync_all(true, None).await.expect("sync3");
    assert_eq!(snap3.total_count, 3);
    let mut saw_os_alert = false;
    while let Ok(Some(EventStreamItem::Event(ev))) =
        tokio::time::timeout(Duration::from_millis(20), sub.recv()).await
    {
        if matches!(ev, StateEvent::NewNotificationsArrived { .. }) {
            saw_os_alert = true;
        }
    }
    assert!(
        !saw_os_alert,
        "Feed account must not fire OS popup when notify_os=false"
    );

    engine.mark_all(true, None).await.expect("mark all done");
    assert_eq!(sentry_adapter.remote_done_calls.load(Ordering::SeqCst), 0);
    assert_eq!(
        sentry_adapter.remote_resolve_calls.load(Ordering::SeqCst),
        0
    );
    assert_eq!(gotify_adapter.remote_done_calls.load(Ordering::SeqCst), 0);
    assert_eq!(gotify_adapter.remote_read_calls.load(Ordering::SeqCst), 0);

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

    let unsub_resolve = engine
        .resolve_notifications(&feed_acct.id, &["entry-1".to_string()], None)
        .await
        .expect_err("feed cannot remote resolve");
    assert_eq!(unsub_resolve.kind, ErrorKind::UnsupportedCapability);

    engine
        .mark_as_done(&gotify_acct.id, &["msg-1".to_string()], None)
        .await
        .expect("explicit gotify delete");
    assert_eq!(gotify_adapter.remote_done_calls.load(Ordering::SeqCst), 1);

    *sentry_adapter.fail_sync.lock().expect("lock") = true;
    let snap_partial = engine.sync_all(true, None).await.expect("sync partial");
    assert_eq!(snap_partial.failed_account_count, 1);

    engine.shutdown().await.expect("shutdown");
}

#[tokio::test]
async fn p0_local_account_filters_preserve_watermarks_and_filter_containers() {
    struct FeedStub {
        t: chrono::DateTime<Utc>,
    }
    #[async_trait]
    impl ForgeAdapter for FeedStub {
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
        fn account_web_urls(&self, _: &Account) -> AccountWebUrls {
            AccountWebUrls::default()
        }
    }

    let tmp = TempDir::new().expect("tmp");
    let paths = AppPaths::in_directory(tmp.path());
    let mut reg = AdapterRegistry::new();
    let t = Utc::now();
    reg.register(Arc::new(FeedStub { t }));

    let mut opts = CoreEngineOptions::with_paths(paths.clone());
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

    engine
        .mark_as_read(&a1.id, &[format!("entry-{}", a1.user.id)], None)
        .await
        .expect("mark read");

    // P1-3 regression: passing stale/non-enrolled IDs + duplicates filters against enrolled accounts
    // and deduplicates preserving order BEFORE writing SQLite and StateStore (zero divergence!).
    engine
        .set_local_account_filters(vec![
            AccountId::from("stale-deleted-account"),
            a2.id.clone(),
            a2.id.clone(),
            AccountId::from("another-unknown"),
        ])
        .await
        .expect("set filters");

    assert_eq!(engine.local_account_filters(), vec![a2.id.clone()]);
    let persisted = Storage::open(&paths.database_file)
        .expect("open storage")
        .load_local_account_filters()
        .expect("load filters");
    assert_eq!(persisted, vec![a2.id.clone()]);

    let summaries = engine.container_summaries();
    assert_eq!(summaries.len(), 1);
    assert_eq!(summaries[0].account_id, a2.id);

    let mut q = NotificationQuery::default();
    assert!(q.apply_account_filter);
    q.filters.accounts = vec![a2.id.clone()];
    let filtered = engine.query_notifications(&q);
    assert_eq!(filtered.len(), 1);
    assert_eq!(filtered[0].account_id, a2.id);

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
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/user"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "id": 99,
            "login": "alice",
            "name": "Alice"
        })))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/notifications"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!([{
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
        }])))
        .mount(&server)
        .await;

    let tmp = TempDir::new().expect("tmp");
    let opener = Arc::new(RecordingUrlOpener::new());
    let http = common::fast_http();
    let mut reg = AdapterRegistry::new();
    reg.register(Arc::new(GitHubAdapter::with_base_url_override(
        http,
        Url::parse(&server.uri()).expect("uri"),
    )));
    let mut opts = CoreEngineOptions::with_paths(AppPaths::in_directory(tmp.path()));
    opts.credential_store = Some(Arc::new(InMemoryCredentialStore::new()));
    opts.registry = Some(reg);
    opts.url_opener = Some(Arc::clone(&opener) as Arc<dyn UrlOpener>);
    opts.enable_background_scheduler = false;
    let engine = CoreEngine::build(opts).expect("engine");
    engine.start().await.expect("start");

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

    let missing_err = engine
        .sync_account(&AccountId::from("missing-account"), true, None)
        .await
        .expect_err("missing account");
    assert_eq!(missing_err.kind, ErrorKind::NotFound);

    engine.shutdown().await.expect("shutdown");
}

#[tokio::test]
async fn mark_as_done_reconciles_remote_deletion_despite_late_cancellation() {
    struct LateCancelGotifyStub {
        t: chrono::DateTime<Utc>,
        remote_deletes: AtomicUsize,
    }

    #[async_trait]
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
        async fn mark_as_done(
            &self,
            _: &Account,
            _: &ResolvedAuth,
            ids: &[String],
            cancel: &CancellationToken,
        ) -> Vec<ActionOutcome> {
            self.remote_deletes.fetch_add(ids.len(), Ordering::SeqCst);
            cancel.cancel();
            ActionOutcome::all_ok(ids)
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

/// P0-2 regression: A stale in-flight action started under generation 1 MUST NOT corrupt
/// generation 2 notifications or action_failures after the account is removed and re-enrolled!
#[tokio::test]
async fn stale_action_after_account_remove_and_reenroll_cannot_corrupt_gen2() {
    struct BlockingActionAdapter {
        fail_action: AtomicBool,
        action_entered: Notify,
        action_release: Notify,
    }

    #[async_trait]
    impl ForgeAdapter for BlockingActionAdapter {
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
                    id: "u-race".to_string(),
                    login: "racer".to_string(),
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
            Ok(ListNotificationsOutcome::fetched(vec![Notification {
                id: "n-1".to_string(),
                account_id: account.id.clone(),
                forge: ForgeKind::GitHub,
                unread: true,
                updated_at: Utc::now(),
                reason: NotificationReason::Mention,
                subject: Subject::base("Gen item", SubjectType::Issue, None, None),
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
            }]))
        }
        async fn mark_as_read(
            &self,
            _: &Account,
            _: &ResolvedAuth,
            ids: &[String],
            _: &CancellationToken,
        ) -> Vec<ActionOutcome> {
            self.action_entered.notify_one();
            self.action_release.notified().await;
            if self.fail_action.load(Ordering::SeqCst) {
                ActionOutcome::all_failed(ids, &CoreError::new(ErrorKind::Network, "stale net err"))
            } else {
                ActionOutcome::all_ok(ids)
            }
        }
        fn account_web_urls(&self, _: &Account) -> AccountWebUrls {
            AccountWebUrls::default()
        }
    }

    let tmp = TempDir::new().expect("tmp");
    let paths = AppPaths::in_directory(tmp.path());
    let adapter = Arc::new(BlockingActionAdapter {
        fail_action: AtomicBool::new(false),
        action_entered: Notify::new(),
        action_release: Notify::new(),
    });
    let mut reg = AdapterRegistry::new();
    reg.register(adapter.clone());

    let mut opts = CoreEngineOptions::with_paths(paths.clone());
    opts.credential_store = Some(Arc::new(InMemoryCredentialStore::new()));
    opts.registry = Some(reg);
    opts.enable_background_scheduler = false;
    let engine = CoreEngine::build(opts).expect("build");
    engine.start().await.expect("start");

    // 1. Enroll gen-1 and sync n-1
    let acct1 = engine
        .add_account_pat(
            ForgeKind::GitHub,
            "github.com",
            SecretString::from("tok-1"),
            None,
            None,
        )
        .await
        .expect("enroll gen1");
    assert_eq!(acct1.credential_generation, 1);
    engine.sync_all(true, None).await.expect("sync gen1");

    // 2. Launch mark_as_read under gen-1 and pause inside adapter
    let entered = adapter.action_entered.notified();
    let e_act = Arc::clone(&engine);
    let aid = acct1.id.clone();
    let act_task =
        tokio::spawn(async move { e_act.mark_as_read(&aid, &["n-1".to_string()], None).await });
    tokio::time::timeout(Duration::from_secs(2), entered)
        .await
        .expect("action entered");

    // 3. Remove account and immediately re-enroll the SAME AccountId -> advances to gen-2!
    assert!(engine.remove_account(&acct1.id).await.expect("remove"));
    let acct2 = engine
        .add_account_pat(
            ForgeKind::GitHub,
            "github.com",
            SecretString::from("tok-2"),
            None,
            None,
        )
        .await
        .expect("enroll gen2");
    assert_eq!(acct2.id, acct1.id);
    assert_eq!(acct2.credential_generation, 2);
    engine.sync_all(true, None).await.expect("sync gen2");
    assert_eq!(engine.snapshot().unread_count, 1);

    // 4. Release stale gen-1 success -> MUST NOT delete/mark read gen-2's n-1 in memory OR SQLite!
    adapter.action_release.notify_one();
    act_task.await.expect("join").expect("action returned");
    assert_eq!(
        engine.snapshot().unread_count,
        1,
        "stale gen-1 action must never corrupt gen-2 state"
    );
    let db_items = Storage::open(&paths.database_file)
        .expect("storage")
        .load_account_notifications(&acct2.id)
        .expect("load");
    assert_eq!(db_items.len(), 1);
    assert!(db_items[0].unread);

    // 5. Repeat with a stale gen-2 FAILED action after remove -> re-enroll gen-3 -> zero stale failures!
    adapter.fail_action.store(true, Ordering::SeqCst);
    let entered2 = adapter.action_entered.notified();
    let e_act2 = Arc::clone(&engine);
    let aid2 = acct2.id.clone();
    let act_task2 =
        tokio::spawn(async move { e_act2.mark_as_read(&aid2, &["n-1".to_string()], None).await });
    tokio::time::timeout(Duration::from_secs(2), entered2)
        .await
        .expect("action 2 entered");

    assert!(engine.remove_account(&acct2.id).await.expect("remove 2"));
    let acct3 = engine
        .add_account_pat(
            ForgeKind::GitHub,
            "github.com",
            SecretString::from("tok-3"),
            None,
            None,
        )
        .await
        .expect("enroll gen3");
    assert_eq!(acct3.credential_generation, 3);

    adapter.action_release.notify_one();
    act_task2.await.expect("join2").expect("action2 returned");
    assert!(
        engine.snapshot().action_failures.is_empty(),
        "stale gen-2 failure must not pollute gen-3 action_failures"
    );

    engine.shutdown().await.expect("shutdown");
}

/// P1-3 regression: Mixed batch `mark_as_done` on a `DoneSemantics::None` provider with
/// `fetch_read_notifications = true` reconciles `local_read_only` items as `MarkAsDone`
/// (dismissed/removed) separately from remote fallback items (`MarkAsRead`, kept read).
#[tokio::test]
async fn mixed_batch_mark_as_done_reconciles_local_dismiss_separately_from_done_none_remote() {
    struct HybridDoneNoneAdapter {
        kind: ForgeKind,
        t: chrono::DateTime<Utc>,
        remote_read_ids: StdMutex<Vec<String>>,
    }

    #[async_trait]
    impl ForgeAdapter for HybridDoneNoneAdapter {
        fn forge_kind(&self) -> ForgeKind {
            self.kind.clone()
        }
        fn descriptor(&self) -> ProviderDescriptor {
            ProviderDescriptor::custom(self.kind.clone(), "HybridForge", SourceCategory::GitForge)
                .with_credential_requirement(CredentialRequirement::TokenRequired)
                .with_read_state_ownership(ReadStateOwnership::Server)
                .with_done_semantics(DoneSemantics::None)
        }
        fn capabilities(&self, _: &Account) -> ForgeCapabilities {
            ForgeCapabilities::for_server().with_done_semantics(DoneSemantics::None)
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
                    id: "u-hyb".to_string(),
                    login: "hybrid".to_string(),
                    name: None,
                    avatar_url: None,
                },
                platform: PlatformKind::custom("hybrid").expect("platform"),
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
            let mk = |id: &str, unread: bool, local_only: bool| Notification {
                id: id.to_string(),
                account_id: account.id.clone(),
                forge: self.kind.clone(),
                unread,
                updated_at: self.t,
                reason: NotificationReason::Mention,
                subject: Subject::base(format!("Item {id}"), SubjectType::Issue, None, None),
                repository: Repository {
                    name: "repo".to_string(),
                    full_name: "org/repo".to_string(),
                    html_url: Url::parse("https://hybrid.example.com/org/repo").expect("url"),
                    owner: RepositoryOwner {
                        login: "org".to_string(),
                        avatar_url: None,
                        user_type: UserType::Organization,
                    },
                    kind: ContainerKind::Repository,
                },
                order: 0,
                forge_metadata: local_only.then(|| json!({ "local_read_only": true })),
            };
            let remote_is_read = self
                .remote_read_ids
                .lock()
                .expect("lock")
                .iter()
                .any(|id| id == "remote-1");
            Ok(ListNotificationsOutcome::fetched(vec![
                mk("local-1", true, true),
                mk("remote-1", !remote_is_read, false),
            ]))
        }
        async fn mark_as_read(
            &self,
            _: &Account,
            _: &ResolvedAuth,
            ids: &[String],
            _: &CancellationToken,
        ) -> Vec<ActionOutcome> {
            self.remote_read_ids
                .lock()
                .expect("lock")
                .extend(ids.iter().cloned());
            ActionOutcome::all_ok(ids)
        }
        fn account_web_urls(&self, _: &Account) -> AccountWebUrls {
            AccountWebUrls::default()
        }
    }

    let tmp = TempDir::new().expect("tmp");
    let paths = AppPaths::in_directory(tmp.path());
    let kind = ForgeKind::custom("hybrid-done-none").expect("kind");
    let adapter = Arc::new(HybridDoneNoneAdapter {
        kind: kind.clone(),
        t: Utc::now(),
        remote_read_ids: StdMutex::new(Vec::new()),
    });
    let mut reg = AdapterRegistry::new();
    reg.register(adapter.clone());

    let mut opts = CoreEngineOptions::with_paths(paths.clone());
    opts.credential_store = Some(Arc::new(InMemoryCredentialStore::new()));
    opts.registry = Some(reg);
    opts.enable_background_scheduler = false;
    let engine = CoreEngine::build(opts).expect("build");
    engine.start().await.expect("start");
    engine
        .modify_config(|c| c.settings.fetch_read_notifications = true)
        .await
        .expect("enable fetch_read");

    let acct = engine
        .add_account_pat(
            kind,
            "https://hybrid.example.com",
            SecretString::from("tok"),
            None,
            None,
        )
        .await
        .expect("enroll");
    engine.sync_all(true, None).await.expect("sync");
    assert_eq!(engine.snapshot().total_count, 2);

    // Mixed batch mark_as_done: `local-1` (local_read_only) + `remote-1` (server DoneSemantics::None)
    let report = engine
        .mark_as_done(
            &acct.id,
            &["local-1".to_string(), "remote-1".to_string()],
            None,
        )
        .await
        .expect("mixed mark_as_done");
    assert_eq!(report.succeeded_ids.len(), 2);
    assert_eq!(report.failed.len(), 0);

    // `local-1` MUST be dismissed/removed; `remote-1` MUST remain visible as read (unread = false)!
    assert!(
        engine.get_notification(&acct.id, "local-1").is_none(),
        "local_read_only item must be dismissed as MarkAsDone even with fetch_read_notifications=true"
    );
    let remote = engine
        .get_notification(&acct.id, "remote-1")
        .expect("remote DoneSemantics::None item must stay visible as read");
    assert!(!remote.unread);

    // Targeted SQLite persistence must match StateStore 1:1!
    let db_items = Storage::open(&paths.database_file)
        .expect("storage")
        .load_account_notifications(&acct.id)
        .expect("load db");
    assert_eq!(db_items.len(), 1);
    assert_eq!(db_items[0].id, "remote-1");
    assert!(!db_items[0].unread);

    // Re-syncing confirms `local-1` stays dismissed via local_watermarks and `remote-1` stays read!
    let resync = engine.sync_all(true, None).await.expect("resync");
    assert_eq!(resync.total_count, 1);
    assert_eq!(resync.unread_count, 0);
    assert_eq!(
        resync.account_notifications[0].notifications[0].id,
        "remote-1"
    );

    engine.shutdown().await.expect("shutdown");
}
