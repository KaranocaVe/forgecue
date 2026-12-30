//! Custom third-party `ForgeAdapter` dynamic capability, enrichment, consistency, and urgency tests.
#![allow(clippy::expect_used)]

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Duration;

use chrono::Utc;
use forgecue_adapters::{
    AccountWebUrls, ActionOutcome, AdapterRegistry, AuthVerifyRequest, AuthenticatedAccountInfo,
    ForgeAdapter, ListNotificationsOptions, ListNotificationsOutcome, ResolvedAuth,
    UrlResolveIntent,
};
use forgecue_core::{CoreEngine, CoreEngineOptions, Storage};
use forgecue_models::{
    Account, AccountDeliveryPolicy, AccountId, AuthMethod, AuthenticatedUser, ContainerKind,
    CoreError, CredentialRequirement, DoneSemantics, ErrorKind, ForgeCapabilities, ForgeKind,
    GroupBy, Notification, NotificationQuery, NotificationReason, PlatformKind, ProviderDescriptor,
    ReadStateOwnership, Repository, RepositoryOwner, SourceCategory, Subject, SubjectType, Urgency,
    UserType,
};
use forgecue_platform::{AppPaths, CredentialStore, InMemoryCredentialStore, MockClock};
use secrecy::{ExposeSecret, SecretString};
use tempfile::TempDir;
use tokio_util::sync::CancellationToken;
use url::Url;

#[tokio::test]
async fn phase_c_custom_forge_adapter_dynamic_capabilities_enrichment_and_resolve() {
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
        fn capabilities(&self, _account: &Account) -> ForgeCapabilities {
            ForgeCapabilities::for_local_watermark()
                .with_done_semantics(DoneSemantics::LocalDismiss)
                .with_remote_resolve(true)
                .with_detailed_enrichment(true)
        }
        fn default_delivery_policy(&self) -> AccountDeliveryPolicy {
            AccountDeliveryPolicy::default().with_min_notify_urgency(Some(Urgency::High))
        }
        fn validate_hostname(&self, hostname: &str) -> Result<String, CoreError> {
            Ok(hostname.trim().to_ascii_lowercase())
        }
        fn validate_token(&self, token: &str) -> Result<(), CoreError> {
            if token.trim().is_empty() {
                return Err(CoreError::validation("empty jira token"));
            }
            Ok(())
        }
        async fn fetch_authenticated_user(
            &self,
            _: &AuthVerifyRequest,
            _: &CancellationToken,
        ) -> Result<AuthenticatedAccountInfo, CoreError> {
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
            account: &Account,
            _: &ResolvedAuth,
            _: &ListNotificationsOptions,
            _: &CancellationToken,
        ) -> Result<ListNotificationsOutcome, CoreError> {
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
            _: &Account,
            _: &ResolvedAuth,
            mut notifications: Vec<Notification>,
            _: &CancellationToken,
        ) -> Result<Vec<Notification>, CoreError> {
            self.enrich_calls.fetch_add(1, Ordering::SeqCst);
            for n in &mut notifications {
                n.subject.excerpt = Some("Enriched by Jira custom adapter".to_string());
                n.subject.enriched = true;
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
        async fn resolve_notifications(
            &self,
            _: &Account,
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
            Ok(Url::parse(&format!("https://jira.example.com/browse/{}", n.id)).expect("url"))
        }
        fn account_web_urls(&self, _: &Account) -> AccountWebUrls {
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

    let desc = engine
        .provider(&jira_kind)
        .expect("custom jira descriptor registered");
    assert_eq!(desc.display_name, "Jira");
    assert!(desc.supports_remote_resolve);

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

    engine.sync_all(true, None).await.expect("sync");
    assert_eq!(adapter.enrich_calls.load(Ordering::SeqCst), 1);
    let item = engine
        .get_notification(&acct.id, "PLAT-101")
        .expect("synced item");
    assert_eq!(
        item.subject.excerpt.as_deref(),
        Some("Enriched by Jira custom adapter")
    );

    let by_source =
        engine.query_notifications(&NotificationQuery::new().with_search("source:jira"));
    assert_eq!(by_source.len(), 1);
    let by_cat = engine.query_notifications(
        &NotificationQuery::new().with_source_category(SourceCategory::IssueTracker),
    );
    assert_eq!(by_cat.len(), 1);
    let cat_groups =
        engine.query_groups(&NotificationQuery::new().with_group_by(GroupBy::SourceCategory));
    assert_eq!(cat_groups.len(), 1);
    assert_eq!(cat_groups[0].title, "Issue Trackers");
    let repo_groups =
        engine.query_groups(&NotificationQuery::new().with_group_by(GroupBy::Repository));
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

    engine
        .resolve_notifications(&acct.id, &["PLAT-101".to_string()], None)
        .await
        .expect("resolve");
    assert_eq!(adapter.resolve_calls.load(Ordering::SeqCst), 1);

    engine.shutdown().await.expect("shutdown");
}

#[tokio::test]
async fn consistency_done_semantics_custom_metrics_304_watermarks_and_reauth_preservation() {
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
            let url = Url::parse("https://custom.example.com/p/1").expect("url");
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
            ActionOutcome::all_ok(ids)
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
            ActionOutcome::all_ok(ids)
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
        ) -> Result<Url, CoreError> {
            Ok(n.repository.html_url.clone())
        }

        fn account_web_urls(&self, _account: &Account) -> AccountWebUrls {
            AccountWebUrls::default()
        }
    }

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
    engine.update_config(&cfg).await.expect("update cfg");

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

    let snap = engine.sync_all(true, None).await.expect("sync");
    assert_eq!(snap.total_count, 1);
    assert_eq!(snap.unread_count, 1);
    assert_eq!(
        snap.badge_count, 0,
        "include_in_badge=false must be respected"
    );
    assert_eq!(adapter.enrich_calls.load(Ordering::SeqCst), 1);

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

    assert_eq!(engine.snapshot().total_count, 1);
    assert_eq!(engine.snapshot().unread_count, 0);
    adapter.return_304.store(true, Ordering::SeqCst);
    let snap_304 = engine.sync_all(false, None).await.expect("304 sync");
    assert_eq!(
        snap_304.total_count, 0,
        "304 Not Modified must re-apply local watermarks so delayed LocalWatermark items settle"
    );

    engine.shutdown().await.expect("shutdown");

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
    engine2.update_config(&cfg2).await.expect("cfg2");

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

/// P0.2 regression: an enrolled account whose adapter is NOT registered (e.g., compiled without
/// its feature or a removed custom adapter) MUST record the registry error (`ErrorKind::NotFound`)
/// on the account bucket AND advance `next_scheduler_wait()` to a non-zero poll interval after
/// one sync cycle, never spinning at `Duration::ZERO`.
#[tokio::test]
async fn unregistered_adapter_records_sync_error_and_advances_scheduler_backoff() {
    let tmp = TempDir::new().expect("tmp");
    let paths = AppPaths::in_directory(tmp.path());
    let missing_kind = ForgeKind::custom("removed-provider").expect("custom kind");
    let acct = Account {
        id: AccountId::generate(
            &missing_kind,
            "removed.example.com",
            "user-42",
            AuthMethod::PersonalAccessToken,
        ),
        forge: missing_kind,
        method: AuthMethod::PersonalAccessToken,
        platform: PlatformKind::custom("removed-provider").expect("platform"),
        hostname: "removed.example.com".to_string(),
        version: None,
        client_id: None,
        username: None,
        cli_identity: None,
        user: AuthenticatedUser {
            id: "user-42".to_string(),
            login: "alice".to_string(),
            name: None,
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
        let storage = Storage::open(&paths.database_file).expect("open sqlite");
        storage.upsert_account(&acct).expect("seed account");
    }

    let clock = Arc::new(MockClock::new(Utc::now()));
    let mut opts = CoreEngineOptions::with_paths(paths);
    opts.in_memory_config = true;
    opts.credential_store = Some(Arc::new(InMemoryCredentialStore::new()));
    opts.registry = Some(AdapterRegistry::new());
    opts.clock = Some(clock);
    opts.enable_background_scheduler = false;

    let engine = CoreEngine::build(opts).expect("build");
    engine.start().await.expect("start");

    // Before the first sync cycle, the unpolled account is immediately due (Duration::ZERO).
    assert_eq!(engine.next_scheduler_wait(), Duration::ZERO);

    // One sync cycle fails cleanly, records the error on the account bucket,
    // AND schedules a strictly future poll deadline instead of spinning at 0ms.
    let snap = engine.sync_all(false, None).await.expect("sync_all");
    assert_eq!(snap.failed_account_count, 1);
    assert_eq!(
        snap.account_notifications[0].error.as_ref().map(|e| e.kind),
        Some(ErrorKind::NotFound)
    );

    let wait = engine.next_scheduler_wait();
    let expected = Duration::from_millis(engine.config().settings.fetch_interval_ms);
    assert!(
        wait > Duration::ZERO && wait <= expected,
        "scheduler must back off to a non-zero deadline after unregistered-adapter error, got {wait:?}"
    );

    engine.shutdown().await.expect("shutdown");
}

/// P0.1 regression: legacy URL secret migration runs asynchronously inside `CoreEngine::start()`
/// directly on the caller's full Tokio runtime (zero OS threads / nested `.enable_time()`-only
/// runtimes) and executes at most once across repeated `start()` calls.
#[tokio::test]
async fn legacy_url_secret_migration_runs_once_on_caller_tokio_runtime_in_start() {
    struct RuntimeCheckingCredentialStore {
        expected_rt_id: tokio::runtime::Id,
        set_calls: AtomicUsize,
        inner: InMemoryCredentialStore,
    }

    #[async_trait::async_trait]
    impl CredentialStore for RuntimeCheckingCredentialStore {
        async fn set_secret(&self, key: &str, secret: SecretString) -> Result<(), CoreError> {
            assert_eq!(
                tokio::runtime::Handle::current().id(),
                self.expected_rt_id,
                "legacy URL secret migration must run on the caller's active Tokio runtime"
            );
            self.set_calls.fetch_add(1, Ordering::SeqCst);
            self.inner.set_secret(key, secret).await
        }

        async fn get_secret(&self, key: &str) -> Result<Option<SecretString>, CoreError> {
            self.inner.get_secret(key).await
        }

        async fn delete_secret(&self, key: &str) -> Result<(), CoreError> {
            self.inner.delete_secret(key).await
        }

        fn backend_name(&self) -> &'static str {
            "runtime-checking-in-memory"
        }
    }

    let tmp = TempDir::new().expect("tmp");
    let paths = AppPaths::in_directory(tmp.path());
    let legacy_url = "https://feeds.example.com/private.atom?token=topsecret123";
    let legacy_acct = Account {
        id: AccountId::generate(&ForgeKind::Feed, legacy_url, legacy_url, AuthMethod::None),
        forge: ForgeKind::Feed,
        method: AuthMethod::None,
        platform: PlatformKind::Feed,
        hostname: legacy_url.to_string(),
        version: Some("Atom".to_string()),
        client_id: None,
        username: None,
        cli_identity: None,
        user: AuthenticatedUser {
            id: forgecue_models::redacted_url_identity(legacy_url),
            login: "Private Feed".to_string(),
            name: None,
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
        let storage = Storage::open(&paths.database_file).expect("open sqlite");
        storage.upsert_account(&legacy_acct).expect("seed legacy");
    }

    let creds = Arc::new(RuntimeCheckingCredentialStore {
        expected_rt_id: tokio::runtime::Handle::current().id(),
        set_calls: AtomicUsize::new(0),
        inner: InMemoryCredentialStore::new(),
    });

    let mut opts = CoreEngineOptions::with_paths(paths.clone());
    opts.in_memory_config = true;
    opts.credential_store = Some(creds.clone());
    opts.registry = Some(AdapterRegistry::new());
    opts.enable_background_scheduler = false;

    let engine = CoreEngine::build(opts).expect("build");
    // Synchronous build must NOT spawn a nested runtime or invoke credential store I/O.
    assert_eq!(creds.set_calls.load(Ordering::SeqCst), 0);

    engine.start().await.expect("start #1");
    assert_eq!(creds.set_calls.load(Ordering::SeqCst), 1);

    // Repeated start() while running must NOT re-run migration.
    engine.start().await.expect("start #2");
    assert_eq!(creds.set_calls.load(Ordering::SeqCst), 1);

    // Snapshot, StateStore, and SQLite must be stripped of `?token=topsecret123`,
    // while CredentialStore holds the full legacy URL under `url_credential_key()`.
    let migrated_snap = serde_json::to_string(&engine.snapshot()).expect("serialize");
    assert!(!migrated_snap.contains("topsecret123"));
    let stored_secret = creds
        .get_secret(&legacy_acct.url_credential_key())
        .await
        .expect("get secret")
        .expect("secret present");
    assert_eq!(stored_secret.expose_secret(), legacy_url);

    let reloaded_storage = Storage::open(&paths.database_file).expect("reopen");
    let persisted = reloaded_storage.list_accounts().expect("list");
    assert_eq!(persisted.len(), 1);
    assert_eq!(
        persisted[0].hostname,
        "https://feeds.example.com/private.atom"
    );

    engine.shutdown().await.expect("shutdown");
}
