//! Async configuration, RFC 7396 merge patch, strict validation, and scheduler wake tests.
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
use forgecue_core::{CoreEngine, CoreEngineOptions};
use forgecue_models::{
    Account, AuthenticatedUser, ContainerKind, CoreError, ErrorKind, ForgeKind, InboxStatus,
    Language, Notification, NotificationReason, PlatformKind, Repository, RepositoryOwner, Subject,
    SubjectType, Theme, UserType,
};
use forgecue_platform::{AppPaths, InMemoryCredentialStore, MockClock};
use secrecy::SecretString;
use serde_json::Value;
use tempfile::TempDir;
use tokio_util::sync::CancellationToken;
use url::Url;

use common::{wait_for_atomic, wait_until};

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
    e1.update_config(&cfg).await.expect("update e1");

    assert!(e1.config().settings.participating);
    assert!(!e2.config().settings.participating);
}

#[tokio::test]
async fn async_patch_config_json_preserves_unknown_keys_and_strict_check_rejects_deep_unknowns() {
    let tmp = TempDir::new().expect("tmp");
    let paths = AppPaths::in_directory(tmp.path());
    std::fs::write(
        &paths.config_file,
        r#"{
  "$schema": "https://forgecue.dev/schema.json",
  "schemaVersion": 1,
  "futureTopLevel": "keep-root",
  "settings": {
    "participating": false,
    "futureSetting": { "enabled": true }
  },
  "ui": {
    "language": "ja",
    "zoomPercentage": 100
  }
}"#,
    )
    .expect("seed config");

    let mut opts = CoreEngineOptions::with_paths(paths.clone());
    opts.in_memory_storage = true;
    opts.credential_store = Some(Arc::new(InMemoryCredentialStore::new()));
    opts.enable_background_scheduler = false;
    let engine = CoreEngine::build(opts).expect("engine");
    engine.start().await.expect("start");

    // 1. Tolerant load succeeded with `language = Some(Ja)` while strict check rejects unknown keys
    assert!(engine.config_status().valid);
    assert_eq!(engine.config().ui.language, Some(Language::Ja));
    let strict_before = engine.config_check_strict();
    assert!(!strict_before.valid);
    assert!(
        strict_before
            .detail
            .as_deref()
            .is_some_and(|d| d.contains("futureTopLevel"))
    );

    // 2. Async RFC 7396 merge patch updates known fields, deletes `ui.language` via `null`,
    //    AND preserves unknown forward-compatible keys on disk!
    let patched = engine
        .patch_config_json(
            r#"{
                "settings": { "participating": true },
                "ui": { "language": null, "zoomPercentage": 115 }
            }"#,
        )
        .await
        .expect("patch_config_json");
    assert!(patched.settings.participating);
    assert_eq!(patched.ui.language, None);
    assert_eq!(patched.ui.zoom_percentage, 115);

    let on_disk: Value =
        serde_json::from_str(&std::fs::read_to_string(&paths.config_file).expect("read"))
            .expect("json");
    assert_eq!(on_disk["$schema"], "https://forgecue.dev/schema.json");
    assert_eq!(on_disk["futureTopLevel"], "keep-root");
    assert_eq!(on_disk["settings"]["futureSetting"]["enabled"], true);
    assert_eq!(on_disk["settings"]["participating"], true);
    assert!(on_disk["ui"].get("language").is_none());
    assert_eq!(on_disk["ui"]["zoomPercentage"], 115);

    // 3. Invalid patch is rejected BEFORE touching disk
    let err = engine
        .patch_config_json(r#"{"settings": {"fetchIntervalMs": 12345}}"#)
        .await
        .expect_err("invalid interval must fail");
    assert_eq!(err.kind, ErrorKind::ConfigInvalid);
    assert_eq!(engine.config().settings.fetch_interval_ms, 60_000);

    // 4. Async reload_config reads disk cleanly and surfaces errors on broken files
    let (reloaded, status) = engine.reload_config().await;
    assert!(status.valid);
    assert!(reloaded.settings.participating);

    // 5. Explicit reset_config_file writes a clean schema passing strict check even with `$schema` & `ui.language`
    engine.reset_config_file().await.expect("reset file");
    engine
        .modify_config(|c| {
            c.schema = Some("https://forgecue.dev/schema.json".to_string());
            c.ui.language = Some(Language::De);
        })
        .await
        .expect("set schema & language");
    let strict_clean = engine.config_check_strict();
    assert!(
        strict_clean.valid,
        "clean config must pass strict check: {strict_clean:?}"
    );

    // 6. Deep unknown key inside `filters` is caught by `#[serde(deny_unknown_fields)]`
    std::fs::write(
        &paths.config_file,
        r#"{"schemaVersion": 1, "filters": {"unknownNested": true}}"#,
    )
    .expect("write deep unknown");
    let strict_deep = engine.config_check_strict();
    assert!(!strict_deep.valid);
    assert!(
        strict_deep
            .detail
            .as_deref()
            .is_some_and(|d| d.contains("unknownNested"))
    );

    engine.shutdown().await.expect("shutdown");
}

#[tokio::test]
async fn regression_config_changes_avoid_spurious_syncs_and_focus_forces_reenrichment() {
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
    wait_for_atomic(&adapter.list_calls, 1, Duration::from_secs(2)).await;
    wait_for_atomic(&adapter.enrich_calls, 1, Duration::from_secs(2)).await;
    wait_until(Duration::from_secs(2), "initial sync settles", || {
        engine.snapshot().status != InboxStatus::Loading
    })
    .await;

    // UI, platform, filter, and interval-only changes MUST NOT trigger any immediate HTTP sync!
    engine
        .modify_config(|c| {
            c.ui.language = Some(Language::ZhHans);
            c.ui.theme = Theme::Dark;
            c.ui.wrap_notification_title = true;
            c.platform.notification_volume = 75;
            c.platform.show_notifications_count_in_tray = false;
            c.filters.hide_bots = true;
        })
        .await
        .expect("ui/platform update");
    engine
        .modify_config(|c| {
            c.settings.fetch_interval_ms = 120_000;
        })
        .await
        .expect("interval update");
    for _ in 0..16 {
        tokio::task::yield_now().await;
    }
    assert_eq!(
        adapter.list_calls.load(Ordering::SeqCst),
        1,
        "UI/platform/filter/interval config updates must not trigger HTTP sync"
    );

    // First window focus immediately after launch MUST NOT nuke fresh enrichment cache!
    assert!(
        !engine.notify_window_focused().await.expect("focus 1"),
        "initial focus within fetch_interval_ms must be throttled"
    );
    for _ in 0..16 {
        tokio::task::yield_now().await;
    }
    assert_eq!(adapter.list_calls.load(Ordering::SeqCst), 1);
    assert_eq!(adapter.enrich_calls.load(Ordering::SeqCst), 1);

    // After advancing past fetch_interval_ms (120s), focus with detailed_notifications=true
    // clears enrichment cache AND triggers SyncForceOnce so ETag 304 is bypassed and enrichment reruns!
    clock.advance_std(Duration::from_secs(120));
    assert!(
        engine.notify_window_focused().await.expect("focus 2"),
        "focus after interval must invalidate enrichment cache"
    );
    wait_for_atomic(&adapter.list_calls, 2, Duration::from_secs(2)).await;
    wait_for_atomic(&adapter.enrich_calls, 2, Duration::from_secs(2)).await;
    wait_until(Duration::from_secs(2), "focus sync settles", || {
        engine.snapshot().status != InboxStatus::Loading
    })
    .await;
    assert_eq!(
        adapter.forced_list_calls.load(Ordering::SeqCst),
        2,
        "window focus refresh must bypass ETag 304 once to actually re-enrich"
    );

    // With detailed_notifications=false, window focus is a no-op even after interval elapses.
    engine
        .modify_config(|c| {
            c.settings.detailed_notifications = false;
        })
        .await
        .expect("disable detailed");
    wait_for_atomic(&adapter.list_calls, 3, Duration::from_secs(2)).await;
    wait_until(Duration::from_secs(2), "detailed-off sync settles", || {
        engine.snapshot().status != InboxStatus::Loading
    })
    .await;
    // Allow the scheduler task to finish computing `next_scheduler_wait()` and enter its
    // 120s sleep before advancing the injected `FakeClock`.
    for _ in 0..16 {
        tokio::task::yield_now().await;
    }
    clock.advance_std(Duration::from_secs(120));
    assert!(
        !engine
            .notify_window_focused()
            .await
            .expect("focus detailed off"),
        "window focus must skip invalidation when detailed_notifications=false"
    );
    for _ in 0..16 {
        tokio::task::yield_now().await;
    }
    assert_eq!(adapter.list_calls.load(Ordering::SeqCst), 3);

    // Re-enabling detailed_notifications (false -> true) triggers SyncForceOnce bypassing 304.
    engine
        .modify_config(|c| {
            c.settings.detailed_notifications = true;
        })
        .await
        .expect("re-enable detailed");
    wait_for_atomic(&adapter.list_calls, 4, Duration::from_secs(2)).await;
    assert!(
        adapter.forced_list_calls.load(Ordering::SeqCst) >= 3,
        "toggling detailed_notifications false->true must force-bypass stale 304 checkpoint"
    );

    engine.shutdown().await.expect("shutdown");
}
