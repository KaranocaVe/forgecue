//! Internal shared DTO, projection, query, helper, and lifecycle core unifying `forgecue-ffi`
//! and `forgecue-cabi`.
//!
//! Architectural invariants:
//! - Depends strictly on the public `forgecue` SDK crate (never internal `forgecue-core`,
//!   `forgecue-adapters`, `rusqlite`, or `reqwest`).
//! - `#![forbid(unsafe_code)]` and `#![deny(clippy::panic)]`.
//! - Single canonical contract version [`BRIDGE_CONTRACT_VERSION`] shared by both bindings.

#![forbid(unsafe_code)]
#![deny(clippy::panic)]

pub mod dto;
pub mod engine;
pub mod error;
pub mod helpers;

use std::ffi::CStr;

/// Canonical wire contract version shared by both `forgecue-ffi` and `forgecue-cabi`.
pub const BRIDGE_CONTRACT_VERSION: &str = "0.7.0";

/// Static NUL-terminated [`CStr`] matching [`BRIDGE_CONTRACT_VERSION`] byte-for-byte.
pub const BRIDGE_CONTRACT_VERSION_CSTR: &CStr = c"0.7.0";

const _: () = {
    let a = BRIDGE_CONTRACT_VERSION.as_bytes();
    let b = BRIDGE_CONTRACT_VERSION_CSTR.to_bytes();
    assert!(a.len() == b.len());
    let mut i = 0;
    while i < a.len() {
        assert!(a[i] == b[i]);
        i += 1;
    }
};

pub use dto::{
    BridgeAccount, BridgeAccountNotifications, BridgeAccountWebUrls, BridgeActionFailure,
    BridgeActionReport, BridgeCapabilities, BridgeCoalescedBatch, BridgeConfigStatus,
    BridgeContainerSummary, BridgeDeliveryPlan, BridgeDeviceFlowInfo, BridgeDeviceFlowPollResult,
    BridgeDiscoveredGhCliAccount, BridgeEngineConfig, BridgeFacetCounts, BridgeFacetEntry,
    BridgeIssueField, BridgeLabel, BridgeLanguageDescriptor, BridgeNotification,
    BridgeNotificationGroup, BridgeOAuthScopeStatus, BridgeProviderDescriptor, BridgeQueryParams,
    BridgeReactionGroup, BridgeRepositoryGroup, BridgeReviewer, BridgeShortcut, BridgeStateEvent,
    BridgeStateSnapshot, BridgeSyncProgress, NotificationKey, build_provider_map, map_account,
    map_account_notifications, map_notification, map_notification_group, map_repository_group,
    map_snapshot, map_state_event,
};
pub use engine::{
    BridgeDeviceFlowSession, BridgeEngine, BridgeEngineInner, BridgeObserver, BridgeSubscription,
    OBSERVER_SHUTDOWN_TIMEOUT, run_observer_loop,
};
pub use error::{BridgeError, BridgeErrorInfo, encode_json};
pub use helpers::{
    parse_and_normalize_shortcut, plan_notification_delivery, plural_category, resolve_language,
    supported_languages, validate_search_token,
};

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::sync::Arc;

    use forgecue::{
        Account, AccountId, AccountWebUrls, AuthVerifyRequest, AuthenticatedAccountInfo,
        BATCH_NOTIFICATION_ID, CancellationToken, ContainerKind, Engine, EngineConfig, ErrorInfo,
        ErrorKind, ForgeAdapter, ForgeCapabilities, ForgeCueError, ForgeKind, InboxStatus,
        ListNotificationsOptions, ListNotificationsOutcome, Notification, NotificationReason,
        ProviderDescriptor, ReactionContent, ReactionGroup, Repository, RepositoryOwner,
        ResolvedAuth, SourceCategory, StateEvent, Subject, SubjectType, Urgency, Url, UserType,
        Utc, async_trait,
    };

    use super::*;

    struct CustomFeedAdapter {
        desc: ProviderDescriptor,
    }

    #[async_trait]
    impl ForgeAdapter for CustomFeedAdapter {
        fn forge_kind(&self) -> ForgeKind {
            self.desc.forge.clone()
        }

        fn descriptor(&self) -> ProviderDescriptor {
            self.desc.clone()
        }

        fn capabilities(&self, _account: &Account) -> ForgeCapabilities {
            ForgeCapabilities::for_local_watermark()
        }

        fn validate_hostname(&self, hostname: &str) -> Result<String, ForgeCueError> {
            Ok(hostname.trim().to_string())
        }

        fn validate_token(&self, _token: &str) -> Result<(), ForgeCueError> {
            Ok(())
        }

        async fn fetch_authenticated_user(
            &self,
            _req: &AuthVerifyRequest,
            _cancel: &CancellationToken,
        ) -> Result<AuthenticatedAccountInfo, ForgeCueError> {
            Err(ForgeCueError::unsupported("test stub"))
        }

        async fn list_notifications(
            &self,
            _account: &Account,
            _auth: &ResolvedAuth,
            _options: &ListNotificationsOptions,
            _cancel: &CancellationToken,
        ) -> Result<ListNotificationsOutcome, ForgeCueError> {
            Ok(ListNotificationsOutcome::NotModified {
                etag: None,
                last_modified: None,
                poll_interval_secs: None,
                rate_limit_reset_at: None,
            })
        }

        fn account_web_urls(&self, _account: &Account) -> AccountWebUrls {
            AccountWebUrls::default()
        }
    }

    #[test]
    fn contract_version_matches_cstr() {
        assert_eq!(BRIDGE_CONTRACT_VERSION, "0.7.0");
        assert_eq!(
            BRIDGE_CONTRACT_VERSION_CSTR.to_str().expect("utf8"),
            BRIDGE_CONTRACT_VERSION
        );
    }

    #[test]
    fn custom_provider_category_urgency_presentation_and_reaction_emoji() {
        let custom_forge = ForgeKind::custom("acme_rss").expect("valid custom");
        let desc =
            ProviderDescriptor::custom(custom_forge.clone(), "Acme RSS", SourceCategory::Feed);
        let engine = Engine::builder()
            .config(EngineConfig::ephemeral())
            .without_default_adapters()
            .with_adapter(Arc::new(CustomFeedAdapter { desc: desc.clone() }))
            .build()
            .expect("build");

        let providers = build_provider_map(&engine);
        assert_eq!(providers.len(), 1);

        let mut notif = Notification {
            id: "entry-1".to_string(),
            account_id: AccountId::from_raw("acme_rss:example.org:u1:pat"),
            forge: custom_forge,
            unread: true,
            updated_at: Utc::now(),
            reason: NotificationReason::Subscribed,
            subject: Subject::base(
                "Release Notes".to_string(),
                SubjectType::Discussion,
                None,
                None,
            ),
            repository: Repository {
                name: "Prod Cluster".to_string(),
                full_name: "https://alerts.local/Prod Cluster".to_string(),
                html_url: Url::parse("https://example.org/feed").expect("url"),
                owner: RepositoryOwner {
                    login: "acme".to_string(),
                    avatar_url: None,
                    user_type: UserType::Organization,
                },
                kind: ContainerKind::Application,
            },
            order: 1,
            forge_metadata: None,
        };
        notif.subject.reaction_groups.push(ReactionGroup {
            content: ReactionContent::Rocket,
            count: 3,
        });
        notif.subject.author = Some(forgecue::NotificationUser {
            login: "octocat".to_string(),
            name: None,
            avatar_url: None,
            html_url: None,
            user_type: UserType::User,
        });

        let mapped = map_notification(&notif, Some(&providers));
        assert_eq!(mapped.source_category, "feed");
        assert_eq!(mapped.urgency, Urgency::Low.as_str());
        assert_eq!(mapped.display_container_name, "Prod Cluster");
        assert_eq!(mapped.display_actor_label.as_deref(), Some("@octocat"));
        assert_eq!(mapped.reactions.len(), 1);
        assert_eq!(mapped.reactions[0].content, "rocket");
        assert_eq!(mapped.reactions[0].emoji, ReactionContent::Rocket.emoji());
        assert_eq!(mapped.reactions[0].count, 3);
    }

    #[test]
    fn status_changed_event_preserves_global_error() {
        let ev = StateEvent::StatusChanged {
            revision: 42,
            status: InboxStatus::Error,
            is_online: true,
            is_paused: false,
            global_error: Some(
                ErrorInfo::new(ErrorKind::RateLimited, "slow down").with_status(429),
            ),
        };
        let mapped = map_state_event(ev, None::<&HashMap<_, _>>).expect("mapped");
        assert_eq!(
            mapped,
            BridgeStateEvent::StatusChanged {
                revision: 42,
                status: "error".to_string(),
                is_online: true,
                is_paused: false,
                global_error: Some(BridgeErrorInfo {
                    kind: "RATE_LIMITED".to_string(),
                    message: "slow down".to_string(),
                    http_status: Some(429),
                    retry_after_secs: None,
                    sso_required: false,
                }),
            }
        );
    }

    #[test]
    fn pure_helpers_plural_and_shortcut_validation() {
        assert_eq!(plural_category("en", 1), "one");
        assert_eq!(plural_category("en", 2), "other");
        assert_eq!(plural_category("fr", 0), "one");
        assert_eq!(plural_category("ru", 2), "few");
        assert_eq!(plural_category("ru", 5), "many");
        assert_eq!(plural_category("ru", 21), "one");
        assert_eq!(plural_category("pl", 21), "many");
        assert_eq!(plural_category("zh-Hans", 1), "other");

        let sc = parse_and_normalize_shortcut("Alt+shift+CommandOrControl+g").expect("valid");
        assert_eq!(sc.canonical, "CommandOrControl+Shift+Alt+G");
        assert!(sc.has_command_or_control);
        assert!(!sc.has_control);
        assert!(sc.has_shift);
        assert!(sc.has_alt);
        assert_eq!(sc.key, "G");

        let err = parse_and_normalize_shortcut("Shift+G").expect_err("missing primary");
        assert_eq!(err.kind, "VALIDATION");
    }

    #[test]
    fn pure_helper_delivery_plan_coalesces_and_withdraws_batch() {
        let small = vec![
            NotificationKey::new("a", "1"),
            NotificationKey::new("a", "2"),
        ];
        let plan_small = plan_notification_delivery(&small, &[], &[]);
        assert_eq!(plan_small.individual_keys, vec!["a:1", "a:2"]);
        assert!(plan_small.summary.is_none());
        assert_eq!(plan_small.withdraw_ids, Vec::<String>::new());
        assert_eq!(plan_small.next_active_batch_keys, Vec::<String>::new());

        let burst = vec![
            NotificationKey::new("a", "1"),
            NotificationKey::new("a", "2"),
            NotificationKey::new("a", "3"),
            NotificationKey::new("a", "4"),
        ];
        let plan_burst = plan_notification_delivery(&burst, &[], &[]);
        assert_eq!(plan_burst.individual_keys, Vec::<String>::new());
        let summary = plan_burst.summary.expect("summary batch");
        assert_eq!(summary.notification_id, BATCH_NOTIFICATION_ID);
        assert_eq!(summary.count, 4);
        assert_eq!(plan_burst.next_active_batch_keys, summary.composite_keys);

        let partial = plan_notification_delivery(
            &[],
            &plan_burst.next_active_batch_keys,
            &["a:1".to_string(), "a:2".to_string()],
        );
        assert_eq!(partial.withdraw_ids, vec!["a:1", "a:2"]);
        assert_eq!(partial.next_active_batch_keys, vec!["a:3", "a:4"]);

        let final_clear = plan_notification_delivery(
            &[],
            &partial.next_active_batch_keys,
            &["a:3".to_string(), "a:4".to_string()],
        );
        assert_eq!(
            final_clear.withdraw_ids,
            vec!["a:3", "a:4", BATCH_NOTIFICATION_ID]
        );
        assert_eq!(final_clear.next_active_batch_keys, Vec::<String>::new());
    }

    #[tokio::test]
    async fn engine_config_trims_whitespace_and_query_honors_offset() {
        let bridge = BridgeEngine::new_with_external_runtime(&BridgeEngineConfig {
            storage_dir: Some("   ".to_string()),
            config_path: Some("  \t ".to_string()),
            in_memory_storage: true,
            in_memory_credentials: true,
            enable_background_scheduler: false,
            github_api_base_override: Some("   ".to_string()),
        })
        .expect("empty strings treated as None");
        assert_eq!(bridge.inner().config_path(), ":memory:");

        let q = bridge
            .inner()
            .build_query(BridgeQueryParams {
                offset: Some(15),
                limit: Some(25),
                ..BridgeQueryParams::default()
            })
            .expect("query");
        assert_eq!(q.offset, 15);
        assert_eq!(q.limit, Some(25));

        let providers = bridge.inner().list_providers();
        let gotify = providers.iter().find(|p| p.id == "gotify").expect("gotify");
        assert!(gotify.is_destructive_done);
        assert!(!gotify.is_safe_for_auto_done);
        let sentry = providers.iter().find(|p| p.id == "sentry").expect("sentry");
        assert!(!sentry.is_destructive_done);
        assert!(sentry.is_safe_for_auto_done);

        // Verify schema JSON and merge patch work cleanly through BridgeEngineInner
        let schema = bridge.inner().config_schema_json().expect("schema");
        assert!(schema.contains("schemaVersion"));
        let patched = bridge
            .inner()
            .patch_config_json(r#"{"settings":{"participating":true}}"#)
            .await
            .expect("patch");
        assert!(patched.settings.participating);
        let _unused: HashMap<String, usize> = HashMap::new();
    }
}
