//! Lifecycle, scheduler wake/cancel, drop safety, full_reset lock-hierarchy,
//! concurrent start/shutdown ordering, and lagged subscription tests.
#![allow(clippy::expect_used)]

mod common;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Duration;

use async_trait::async_trait;
use chrono::Utc;
use forgecue_adapters::{
    AccountWebUrls, ActionOutcome, AdapterRegistry, AuthVerifyRequest, AuthenticatedAccountInfo,
    ForgeAdapter, ListNotificationsOptions, ListNotificationsOutcome, ResolvedAuth,
    UrlResolveIntent,
};
use forgecue_core::{CoreEngine, CoreEngineOptions, Storage};
use forgecue_models::{
    Account, AccountId, AccountNotifications, AuthMethod, AuthenticatedUser, ContainerKind,
    CoreError, ErrorKind, EventStreamItem, ForgeKind, InboxStatus, Notification,
    NotificationReason, PlatformKind, Repository, RepositoryOwner, StateEvent, Subject,
    SubjectType, UserType,
};
use forgecue_platform::{
    AppPaths, AtomicNetworkMonitor, InMemoryCredentialStore, MockClock, NetworkMonitor,
};
use secrecy::SecretString;
use tempfile::TempDir;
use tokio::sync::Notify;
use tokio_util::sync::CancellationToken;
use url::Url;

use common::{wait_for_atomic, wait_until};

#[tokio::test]
async fn sleep_wake_offline_and_concurrent_account_removal_safety() {
    struct BlockingSyncAdapter {
        entered: Notify,
        release: Notify,
    }

    #[async_trait]
    impl ForgeAdapter for BlockingSyncAdapter {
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
                    id: "9".to_string(),
                    login: "dev".to_string(),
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
            self.entered.notify_one();
            self.release.notified().await;
            Ok(ListNotificationsOutcome::fetched(vec![Notification {
                id: "stale-1".to_string(),
                account_id: account.id.clone(),
                forge: ForgeKind::GitHub,
                unread: true,
                updated_at: Utc::now(),
                reason: NotificationReason::Mention,
                subject: Subject::base("Should not resurrect", SubjectType::Issue, None, None),
                repository: Repository {
                    name: "r".to_string(),
                    full_name: "o/r".to_string(),
                    html_url: Url::parse("https://github.com/o/r").expect("url"),
                    owner: RepositoryOwner {
                        login: "o".to_string(),
                        avatar_url: None,
                        user_type: UserType::Organization,
                    },
                    kind: ContainerKind::Repository,
                },
                order: 0,
                forge_metadata: None,
            }]))
        }
        fn account_web_urls(&self, _: &Account) -> AccountWebUrls {
            AccountWebUrls::default()
        }
    }

    let tmp = TempDir::new().expect("tmp");
    let creds = Arc::new(InMemoryCredentialStore::new());
    let net = Arc::new(AtomicNetworkMonitor::new(true));
    let clock = Arc::new(MockClock::new(Utc::now()));
    let adapter = Arc::new(BlockingSyncAdapter {
        entered: Notify::new(),
        release: Notify::new(),
    });

    let mut reg = AdapterRegistry::new();
    reg.register(adapter.clone());

    let mut opts = CoreEngineOptions::with_paths(AppPaths::in_directory(tmp.path()));
    opts.in_memory_storage = true;
    opts.credential_store = Some(creds);
    opts.registry = Some(reg);
    opts.clock = Some(clock);
    opts.network_monitor = Some(net);
    opts.enable_background_scheduler = false;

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

    let entered = adapter.entered.notified();
    let eng_sync = Arc::clone(&engine);
    let aid = acct.id.clone();
    let sync_handle = tokio::spawn(async move { eng_sync.sync_account(&aid, true, None).await });
    tokio::time::timeout(Duration::from_secs(2), entered)
        .await
        .expect("sync entered");

    assert!(engine.remove_account(&acct.id).await.expect("remove"));
    adapter.release.notify_one();
    let _ = sync_handle.await;

    assert_eq!(engine.list_accounts().len(), 0);
    assert_eq!(engine.snapshot().total_count, 0);

    engine.notify_network_change(false);
    assert_eq!(engine.snapshot().status, InboxStatus::Offline);

    engine.notify_network_change(true);
    engine.notify_system_sleep();
    assert!(engine.snapshot().is_paused);
    engine.notify_system_wake();
    assert!(!engine.snapshot().is_paused);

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
    drop(engine);

    wait_until(
        Duration::from_secs(2),
        "weak Arc<CoreEngine> drops cleanly",
        || weak.upgrade().is_none(),
    )
    .await;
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

    let first = tokio::time::timeout(Duration::from_secs(1), events.recv())
        .await
        .expect("timed out waiting for EngineStopped");
    assert!(
        matches!(
            first,
            Some(EventStreamItem::Event(StateEvent::EngineStopped { .. }))
        ),
        "expected EngineStopped before stream close, got {first:?}"
    );
    let second = tokio::time::timeout(Duration::from_secs(1), events.recv())
        .await
        .expect("timed out waiting for stream close");
    assert!(second.is_none(), "expected None after EngineStopped");

    let prog_next = tokio::time::timeout(Duration::from_secs(1), progress.changed())
        .await
        .expect("progress stream must not hang after shutdown");
    assert!(prog_next.is_none());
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

    drop(engine);

    let first = tokio::time::timeout(Duration::from_secs(1), events.recv())
        .await
        .expect("EventSubscription must not hang after Engine drop");
    assert!(matches!(
        first,
        Some(EventStreamItem::Event(StateEvent::EngineStopped { .. }))
    ));
    let second = tokio::time::timeout(Duration::from_secs(1), events.recv())
        .await
        .expect("EventSubscription must close after EngineStopped");
    assert!(second.is_none());

    let prog_next = tokio::time::timeout(Duration::from_secs(1), progress.changed())
        .await
        .expect("ProgressSubscription must close on Engine drop");
    assert!(prog_next.is_none());

    let raw = "HTTPS://alice:superpass@feed.example.com/private.xml?token=secret123#frag";
    let redacted = forgecue_models::redact_hostname_for_display(raw);
    assert!(!redacted.contains("superpass"));
    assert!(!redacted.contains("secret123"));
    assert!(!redacted.contains("frag"));
    let bucket =
        AccountNotifications::new(AccountId::from("feed:id"), ForgeKind::Feed, raw, "feed");
    let bucket_dbg = format!("{bucket:?}");
    assert!(!bucket_dbg.contains("superpass"));
    assert!(!bucket_dbg.contains("secret123"));

    let auth_req = AuthVerifyRequest {
        forge: ForgeKind::Feed,
        hostname: raw.to_string(),
        method: AuthMethod::None,
        auth: ResolvedAuth::None,
        client_id: None,
    };
    let auth_req_dbg = format!("{auth_req:?}");
    assert!(!auth_req_dbg.contains("superpass"));
    assert!(!auth_req_dbg.contains("secret123"));
}

#[tokio::test]
async fn regression_scheduler_wakes_immediately_after_offline_and_sleep_and_cancels_on_shutdown() {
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
    wait_for_atomic(&adapter.list_calls, 1, Duration::from_secs(2)).await;

    // 1. Offline -> online wakes immediately and clears `is_recovering`.
    engine.notify_network_change(false);
    wait_until(Duration::from_secs(1), "offline state", || {
        !engine.snapshot().is_online
    })
    .await;
    engine.notify_network_change(true);
    wait_for_atomic(&adapter.list_calls, 2, Duration::from_secs(2)).await;
    wait_until(
        Duration::from_secs(2),
        "recovery cleared after online",
        || !engine.snapshot().is_recovering,
    )
    .await;

    // 2. Sleep -> wake syncs immediately and clears `is_recovering`.
    engine.notify_system_sleep();
    wait_until(Duration::from_secs(1), "paused state", || {
        engine.snapshot().is_paused
    })
    .await;
    engine.notify_system_wake();
    wait_for_atomic(&adapter.list_calls, 3, Duration::from_secs(2)).await;
    wait_until(
        Duration::from_secs(2),
        "recovery cleared after wake",
        || !engine.snapshot().is_recovering,
    )
    .await;

    // 3. Direct NetworkMonitor transition offline -> online also wakes & syncs immediately.
    net.set_online(false);
    wait_until(Duration::from_secs(1), "net monitor offline", || {
        !engine.snapshot().is_online
    })
    .await;
    net.set_online(true);
    wait_for_atomic(&adapter.list_calls, 4, Duration::from_secs(2)).await;
    wait_until(
        Duration::from_secs(2),
        "recovery cleared after monitor online",
        || !engine.snapshot().is_recovering,
    )
    .await;

    // 4. In-flight scheduled sync cancels promptly on shutdown (does not block for 10s).
    adapter.block_next_sync.store(true, Ordering::SeqCst);
    let started = adapter.sync_started.notified();
    engine.notify_network_change(false);
    wait_until(Duration::from_secs(1), "offline before final wake", || {
        !engine.snapshot().is_online
    })
    .await;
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

/// P0-2 regression: `full_reset` acquires all per-account persistence locks in deterministic order,
/// bumps `reset_epoch`, never clears in-use lock handles, and rejects pre-reset sync commits even
/// if the same account is immediately re-enrolled (generation 1 again, but reset_epoch increased!).
#[tokio::test]
async fn full_reset_serializes_with_inflight_sync_and_rejects_pre_reset_commits_via_reset_epoch() {
    struct ResetRaceAdapter {
        pause_first_sync: AtomicBool,
        entered: Notify,
        release: Notify,
    }

    #[async_trait]
    impl ForgeAdapter for ResetRaceAdapter {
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
            let is_stale = self.pause_first_sync.swap(false, Ordering::SeqCst);
            if is_stale {
                self.entered.notify_one();
                self.release.notified().await;
            }
            let title = if is_stale {
                "PRE-RESET STALE ITEM"
            } else {
                "POST-RESET FRESH ITEM"
            };
            Ok(ListNotificationsOutcome::fetched(vec![Notification {
                id: if is_stale { "stale-0" } else { "fresh-1" }.to_string(),
                account_id: account.id.clone(),
                forge: ForgeKind::GitHub,
                unread: true,
                updated_at: Utc::now(),
                reason: NotificationReason::Mention,
                subject: Subject::base(title, SubjectType::Issue, None, None),
                repository: Repository {
                    name: "r".to_string(),
                    full_name: "o/r".to_string(),
                    html_url: Url::parse("https://github.com/o/r").expect("url"),
                    owner: RepositoryOwner {
                        login: "o".to_string(),
                        avatar_url: None,
                        user_type: UserType::Organization,
                    },
                    kind: ContainerKind::Repository,
                },
                order: 0,
                forge_metadata: None,
            }]))
        }
        fn account_web_urls(&self, _: &Account) -> AccountWebUrls {
            AccountWebUrls::default()
        }
    }

    let tmp = TempDir::new().expect("tmp");
    let paths = AppPaths::in_directory(tmp.path());
    let adapter = Arc::new(ResetRaceAdapter {
        pause_first_sync: AtomicBool::new(true),
        entered: Notify::new(),
        release: Notify::new(),
    });
    let mut reg = AdapterRegistry::new();
    reg.register(adapter.clone());

    let mut opts = CoreEngineOptions::with_paths(paths.clone());
    opts.credential_store = Some(Arc::new(InMemoryCredentialStore::new()));
    opts.registry = Some(reg);
    opts.enable_background_scheduler = false;
    let engine = CoreEngine::build(opts).expect("build");
    engine.start().await.expect("start");

    let a1 = engine
        .add_account_pat(
            ForgeKind::GitHub,
            "b.example.com",
            SecretString::from("tok-b"),
            None,
            None,
        )
        .await
        .expect("add b");
    let _a2 = engine
        .add_account_pat(
            ForgeKind::GitHub,
            "a.example.com",
            SecretString::from("tok-a"),
            None,
            None,
        )
        .await
        .expect("add a");

    // Start sync on a1 (reset_epoch = 0, gen = 1) and pause mid-flight
    let entered = adapter.entered.notified();
    let e_sync = Arc::clone(&engine);
    let aid = a1.id.clone();
    let stale_sync = tokio::spawn(async move { e_sync.sync_account(&aid, true, None).await });
    tokio::time::timeout(Duration::from_secs(2), entered)
        .await
        .expect("sync entered");

    // Execute full_reset (bumps reset_epoch -> 1, wipes accounts & SQLite)
    engine.full_reset().await.expect("full_reset");
    assert_eq!(engine.list_accounts().len(), 0);

    // Immediately re-enroll the SAME account (credential_generation == 1 again, but reset_epoch == 1!)
    let a1_new = engine
        .add_account_pat(
            ForgeKind::GitHub,
            "b.example.com",
            SecretString::from("tok-b-new"),
            None,
            None,
        )
        .await
        .expect("re-enroll after full_reset");
    assert_eq!(a1_new.id, a1.id);
    assert_eq!(a1_new.credential_generation, 1);

    // Release pre-reset sync (gen 1, epoch 0) -> MUST be rejected by `reset_epoch`!
    adapter.release.notify_one();
    let _ = stale_sync.await.expect("join");

    assert_eq!(
        engine.snapshot().total_count,
        0,
        "pre-reset sync must NOT resurrect stale data into post-reset gen-1 account"
    );
    let db_items = Storage::open(&paths.database_file)
        .expect("storage")
        .load_account_notifications(&a1_new.id)
        .expect("load db");
    assert!(
        db_items.is_empty(),
        "pre-reset sync must NOT write stale notifications into SQLite"
    );

    // Fresh post-reset sync (gen 1, epoch 1) succeeds cleanly!
    let snap = engine.sync_all(true, None).await.expect("fresh sync");
    assert_eq!(snap.total_count, 1);
    assert_eq!(snap.account_notifications[0].notifications[0].id, "fresh-1");

    engine.shutdown().await.expect("shutdown");
}

/// P0-2 regression: Concurrent `start()` vs `request_shutdown()` NEVER emits `EngineStarted`
/// after `EngineStopped` under any interleaving.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn concurrent_start_and_request_shutdown_never_emits_started_after_stopped() {
    for iter in 0..100 {
        let tmp = TempDir::new().expect("tmp");
        let mut opts = CoreEngineOptions::with_paths(AppPaths::in_directory(tmp.path()));
        opts.in_memory_storage = true;
        opts.in_memory_config = true;
        opts.credential_store = Some(Arc::new(InMemoryCredentialStore::new()));
        opts.enable_background_scheduler = false;
        let engine = CoreEngine::build(opts).expect("build");

        let (_snap, mut sub) = engine.subscribe_with_snapshot();
        let e1 = Arc::clone(&engine);
        let e2 = Arc::clone(&engine);

        let h1 = tokio::spawn(async move { e1.start().await });
        let h2 = tokio::spawn(async move { e2.request_shutdown() });
        let _ = tokio::join!(h1, h2);

        let mut started_rev: Option<u64> = None;
        let mut stopped_rev: Option<u64> = None;
        let mut stopped_count = 0usize;

        while let Ok(Some(item)) = tokio::time::timeout(Duration::from_secs(1), sub.recv()).await {
            if let EventStreamItem::Event(ev) = item {
                match ev {
                    StateEvent::EngineStarted { revision } => {
                        assert!(
                            stopped_rev.is_none(),
                            "iter {iter}: EngineStarted({revision}) arrived after EngineStopped({stopped_rev:?})"
                        );
                        started_rev = Some(revision);
                    }
                    StateEvent::EngineStopped { revision } => {
                        stopped_count += 1;
                        stopped_rev = Some(revision);
                    }
                    _ => {}
                }
            }
        }

        assert_eq!(
            stopped_count, 1,
            "iter {iter}: EngineStopped must be delivered exactly once"
        );
        if let (Some(sr), Some(er)) = (started_rev, stopped_rev) {
            assert!(
                sr < er,
                "iter {iter}: EngineStarted rev {sr} must be strictly less than EngineStopped rev {er}"
            );
        }
    }
}

/// P0-2 regression: A lagging `EventSubscription` that overflows its bounded channel MUST
/// still receive `StateEvent::EngineStopped` exactly once after `ResyncRequired` before `None`.
#[tokio::test]
async fn lagged_event_subscription_still_delivers_engine_stopped_exactly_once() {
    let tmp = TempDir::new().expect("tmp");
    let mut opts = CoreEngineOptions::with_paths(AppPaths::in_directory(tmp.path()));
    opts.in_memory_storage = true;
    opts.in_memory_config = true;
    opts.credential_store = Some(Arc::new(InMemoryCredentialStore::new()));
    opts.event_channel_capacity = 8;
    opts.enable_background_scheduler = false;
    let engine = CoreEngine::build(opts).expect("build");
    engine.start().await.expect("start");

    let (_snap, mut sub) = engine.subscribe_with_snapshot();

    // Generate >8 state events without reading so `sub` lags behind the broadcast buffer
    for i in 0..24 {
        engine.notify_network_change(i % 2 == 0);
    }

    // Shut down engine while consumer is lagged
    engine.shutdown().await.expect("shutdown");

    let mut saw_resync = false;
    let mut stopped_count = 0usize;
    while let Some(item) = tokio::time::timeout(Duration::from_secs(1), sub.recv())
        .await
        .expect("recv must not hang")
    {
        match item {
            EventStreamItem::ResyncRequired { .. } => saw_resync = true,
            EventStreamItem::Event(StateEvent::EngineStopped { .. }) => stopped_count += 1,
            _ => {}
        }
    }

    assert!(saw_resync, "lagged subscriber must observe ResyncRequired");
    assert_eq!(
        stopped_count, 1,
        "lagged subscriber must still receive EngineStopped exactly once before closing"
    );
}
