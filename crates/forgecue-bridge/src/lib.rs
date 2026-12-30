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
pub const BRIDGE_CONTRACT_VERSION: &str = "0.8.0";

/// Static NUL-terminated [`CStr`] matching [`BRIDGE_CONTRACT_VERSION`] byte-for-byte.
pub const BRIDGE_CONTRACT_VERSION_CSTR: &CStr = c"0.8.0";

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
    BridgeAccount, BridgeAccountNotifications, BridgeAccountWebUrls, BridgeActionEligibility,
    BridgeActionFailure, BridgeActionReport, BridgeBatchDoneItem, BridgeBatchDoneSummary,
    BridgeCapabilities, BridgeCoalescedBatch, BridgeConfigStatus, BridgeContainerSummary,
    BridgeDateGroup, BridgeDeliveryPlan, BridgeDeviceFlowInfo, BridgeDeviceFlowPollResult,
    BridgeDiscoveredGhCliAccount, BridgeEngineConfig, BridgeFacetCounts, BridgeFacetEntry,
    BridgeIssueField, BridgeLabel, BridgeLanguageDescriptor, BridgeNotification,
    BridgeNotificationGroup, BridgeOAuthScopeStatus, BridgeProviderDescriptor, BridgeQueryParams,
    BridgeReactionGroup, BridgeRelativeTime, BridgeRepositoryGroup, BridgeReviewer, BridgeRgb,
    BridgeShortcut, BridgeStateEvent, BridgeStateSnapshot, BridgeSyncProgress, NotificationKey,
    build_provider_map, map_account, map_account_notifications, map_notification,
    map_notification_group, map_notification_with_caps, map_repository_group, map_snapshot,
    map_state_event,
};
pub use engine::{
    BridgeDeviceFlowSession, BridgeEngine, BridgeEngineInner, BridgeObserver, BridgeSubscription,
    OBSERVER_SHUTDOWN_TIMEOUT, run_observer_loop,
};
pub use error::{BridgeError, BridgeErrorInfo, encode_json};
pub use helpers::{
    avatar_palette_index, classify_batch_done, classify_date_group, classify_relative_time,
    is_network_host_label, parse_and_normalize_shortcut, parse_filter_token_list,
    plan_notification_delivery, plural_category, resolve_language, semantic_tone_for_check_status,
    semantic_tone_for_review_decision, semantic_tone_for_subject_state, semantic_tone_for_urgency,
    supported_languages, validate_search_token, wcag_adjusted_label_rgb,
};

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::sync::Arc;

    use forgecue::{
        Account, AccountId, AccountWebUrls, ActionEligibility, AuthVerifyRequest,
        AuthenticatedAccountInfo, BATCH_NOTIFICATION_ID, CancellationToken, CheckStatus,
        CheckSummary, ContainerKind, Engine, EngineConfig, ErrorInfo, ErrorKind, ForgeAdapter,
        ForgeCapabilities, ForgeCueError, ForgeKind, InboxStatus, ListNotificationsOptions,
        ListNotificationsOutcome, Notification, NotificationReason, ProviderDescriptor,
        ReactionContent, ReactionGroup, Repository, RepositoryOwner, ResolvedAuth, ReviewDecision,
        ReviewRequestType, ReviewState, SourceCategory, StateEvent, Subject, SubjectState,
        SubjectType, Urgency, Url, UserType, Utc, async_trait, wcag_contrast_ratio,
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

    fn mk_notif(account: &str, id: &str, forge: ForgeKind, unread: bool) -> Notification {
        Notification {
            id: id.to_string(),
            account_id: AccountId::from_raw(account),
            forge,
            unread,
            updated_at: Utc::now(),
            reason: NotificationReason::Mention,
            subject: Subject::base(format!("Item {id}"), SubjectType::Issue, None, None),
            repository: Repository {
                name: "repo".to_string(),
                full_name: "org/repo".to_string(),
                html_url: Url::parse("https://example.com/org/repo").expect("url"),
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
    }

    #[test]
    fn contract_version_matches_cstr() {
        assert_eq!(BRIDGE_CONTRACT_VERSION, "0.8.0");
        assert_eq!(
            BRIDGE_CONTRACT_VERSION_CSTR.to_str().expect("utf8"),
            BRIDGE_CONTRACT_VERSION
        );
    }

    #[test]
    fn custom_provider_category_urgency_eligibility_tones_and_reaction_emoji() {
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

        let mapped_feed = map_notification(&notif, Some(&providers));
        assert_eq!(mapped_feed.source_category, "feed");
        assert_eq!(mapped_feed.urgency, Urgency::Low.as_str());
        assert_eq!(mapped_feed.urgency_tone, "neutral");
        assert_eq!(mapped_feed.state_tone, "neutral");
        assert!(mapped_feed.eligibility.can_mark_read);
        assert_eq!(mapped_feed.display_container_name, "Prod Cluster");
        assert_eq!(mapped_feed.display_actor_label.as_deref(), Some("@octocat"));
        assert_eq!(mapped_feed.reactions.len(), 1);
        assert_eq!(mapped_feed.reactions[0].content, "rocket");
        assert_eq!(
            mapped_feed.reactions[0].emoji,
            ReactionContent::Rocket.emoji()
        );
        assert_eq!(mapped_feed.reactions[0].count, 3);

        // Verify enriched state/checks/review fields use canonical as_slug()/as_str() & semantic tones
        notif.subject.state = Some(SubjectState::Open);
        notif.subject.checks = Some(CheckSummary {
            status: CheckStatus::Failure,
            passed: 1,
            failed: 2,
            pending: 0,
            total: 3,
        });
        notif.subject.review_decision = Some(ReviewDecision::ChangesRequested);
        notif.subject.review_requested.push(ReviewRequestType::Team);
        notif.subject.reviewers.push(forgecue::PullRequestReviewer {
            user: "reviewer".to_string(),
            state: Some(ReviewState::Approved),
            resolved_threads: 1,
            total_threads: 2,
        });

        let mapped = map_notification(&notif, Some(&providers));
        assert_eq!(mapped.urgency, Urgency::High.as_str());
        assert_eq!(mapped.urgency_tone, "warning");
        assert_eq!(mapped.state.as_deref(), Some("open"));
        assert_eq!(mapped.state_tone, "accent");
        assert_eq!(mapped.checks_status.as_deref(), Some("failure"));
        assert_eq!(mapped.review_decision.as_deref(), Some("changes_requested"));
        assert_eq!(mapped.review_requested, vec!["team"]);
        assert_eq!(mapped.reviewers[0].state.as_deref(), Some("approved"));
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
    fn pure_helpers_plural_shortcut_and_filter_tokens() {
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

        // Filter token list parsing (quote-aware + dedup)
        let tokens = parse_filter_token_list(r#"ORG:Acme, repo:"Release notes, v2" org:acme"#)
            .expect("valid tokens");
        assert_eq!(tokens, vec!["org:Acme", r#"repo:"Release notes, v2""#]);
        let bad_tokens = parse_filter_token_list(r#"org:"unterminated"#).expect_err("bad quote");
        assert_eq!(bad_tokens.kind, "VALIDATION");
    }

    #[test]
    fn pure_helpers_relative_time_and_date_groups() {
        // Relative time & calendar cutoff
        let now = 1_781_956_800_000_i64;
        let just_now = classify_relative_time(now - 20_000, now, None);
        assert_eq!(just_now.bucket, "just_now");
        let mins = classify_relative_time(now - 5 * 60_000, now, None);
        assert_eq!(mins.bucket, "minutes");
        assert_eq!(mins.count, 5);
        let cal = classify_relative_time(now - 10 * 86_400_000, now, Some(7));
        assert_eq!(cal.bucket, "calendar_date");
        assert!(cal.year >= 2026);

        // Date group bucketing
        assert_eq!(
            classify_date_group("2026-06-20", "2026-06-20")
                .expect("today")
                .bucket,
            "today"
        );
        assert_eq!(
            classify_date_group("2026-06-19", "2026-06-20")
                .expect("yesterday")
                .bucket,
            "yesterday"
        );
        let same_yr = classify_date_group("2026-03-14", "2026-06-20").expect("same year");
        assert_eq!(same_yr.bucket, "same_year");
        assert_eq!((same_yr.month, same_yr.day), (3, 14));
        let other_yr = classify_date_group("2025-12-31", "2026-06-20").expect("other year");
        assert_eq!(other_yr.bucket, "other_year");
        assert_eq!(
            (other_yr.year, other_yr.month, other_yr.day),
            (2025, 12, 31)
        );
        assert!(classify_date_group("not-a-date", "2026-06-20").is_none());
    }

    #[test]
    fn pure_helpers_host_avatar_contrast_and_tones() {
        // Network host label detection
        assert!(is_network_host_label("localhost"));
        assert!(is_network_host_label("127.0.0.1:8080"));
        assert!(is_network_host_label("[::1]:8443"));
        assert!(!is_network_host_label("octocat"));

        // Deterministic avatar palette index
        assert_eq!(avatar_palette_index("octocat", 0), 0);
        let idx = avatar_palette_index("octocat", 12);
        assert!(idx < 12);
        assert_eq!(idx, avatar_palette_index("octocat", 12));

        // WCAG contrast adjustment
        let dark_rgb = wcag_adjusted_label_rgb("#112233", true).expect("valid hex");
        assert!(
            wcag_contrast_ratio((dark_rgb.r, dark_rgb.g, dark_rgb.b), (0x1e, 0x1e, 0x1e)) >= 4.5
        );
        let light_rgb = wcag_adjusted_label_rgb("ffffaa", false).expect("valid hex");
        assert!(
            wcag_contrast_ratio((light_rgb.r, light_rgb.g, light_rgb.b), (0xff, 0xff, 0xff)) >= 4.5
        );
        assert!(wcag_adjusted_label_rgb("zzzzzz", true).is_none());

        // Semantic tones
        assert_eq!(semantic_tone_for_subject_state("open", "Alert"), "critical");
        assert_eq!(
            semantic_tone_for_subject_state("merged", "PullRequest"),
            "merged"
        );
        assert_eq!(semantic_tone_for_urgency("urgent"), "critical");
        assert_eq!(semantic_tone_for_urgency("high"), "warning");
        assert_eq!(semantic_tone_for_check_status("success"), "positive");
        assert_eq!(
            semantic_tone_for_review_decision("changes_requested"),
            "critical"
        );
    }

    #[test]
    fn classify_batch_done_matches_domain_primitive_exactly() {
        let github_caps = ForgeKind::GitHub.descriptor().default_capabilities();
        let gitlab_caps = ForgeKind::GitLab.descriptor().default_capabilities();
        let sentry_caps = ForgeKind::Sentry.descriptor().default_capabilities();
        let gotify_caps = ForgeKind::Gotify.descriptor().default_capabilities();

        let github_item = mk_notif("gh:1", "1", ForgeKind::GitHub, true);
        let gitlab_item = mk_notif("gl:1", "2", ForgeKind::GitLab, true);
        let sentry_item = mk_notif("sentry:1", "3", ForgeKind::Sentry, true);
        let gotify_first = mk_notif("gotify:1", "4", ForgeKind::Gotify, true);
        let gotify_second = mk_notif("gotify:2", "5", ForgeKind::Gotify, false);

        let pairs = [
            (&github_item, &github_caps),
            (&gitlab_item, &gitlab_caps),
            (&sentry_item, &sentry_caps),
            (&gotify_first, &gotify_caps),
            (&gotify_second, &gotify_caps),
        ];
        let core_sum = forgecue::classify_batch_done(pairs);
        let bridge_items: Vec<BridgeBatchDoneItem> = pairs
            .iter()
            .map(|(n, c)| BridgeBatchDoneItem {
                account_id: n.account_id.as_str().to_string(),
                eligibility: BridgeActionEligibility::from(ActionEligibility::for_notification(
                    n, c,
                )),
            })
            .collect();
        let bridge_sum = classify_batch_done(&bridge_items);

        assert_eq!(bridge_sum.eligible_count, core_sum.eligible_count as u64);
        assert_eq!(
            bridge_sum.destructive_count,
            core_sum.destructive_count as u64
        );
        assert_eq!(bridge_sum.safe_count, core_sum.safe_count as u64);
        assert_eq!(
            bridge_sum.distinct_destructive_accounts,
            core_sum.distinct_destructive_accounts as u64
        );
        assert_eq!(
            bridge_sum.dominant_semantics,
            core_sum.dominant_semantics.as_str()
        );
        assert_eq!(
            bridge_sum.is_mixed_destructive,
            core_sum.is_mixed_destructive
        );
        assert_eq!(
            bridge_sum.requires_confirmation,
            core_sum.requires_confirmation
        );
    }

    #[test]
    fn pure_helper_delivery_plan_coalesces_and_honors_has_remaining_unread() {
        let small = vec![
            NotificationKey::new("a", "1"),
            NotificationKey::new("a", "2"),
        ];
        let plan_small = plan_notification_delivery(&small, &[], &[], true);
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
        let plan_burst = plan_notification_delivery(&burst, &[], &[], true);
        assert_eq!(plan_burst.individual_keys, Vec::<String>::new());
        let summary = plan_burst.summary.expect("summary batch");
        assert_eq!(summary.notification_id, BATCH_NOTIFICATION_ID);
        assert_eq!(summary.count, 4);
        assert_eq!(plan_burst.next_active_batch_keys, summary.composite_keys);

        let partial = plan_notification_delivery(
            &[],
            &plan_burst.next_active_batch_keys,
            &["a:1".to_string(), "a:2".to_string()],
            true,
        );
        assert_eq!(partial.withdraw_ids, vec!["a:1", "a:2"]);
        assert_eq!(partial.next_active_batch_keys, vec!["a:3", "a:4"]);

        // P0-6 fix: when `has_remaining_unread` is false, the active summary batch is withdrawn
        // even if `removed_keys` does not enumerate every remaining batch key.
        let cleared_all_unread =
            plan_notification_delivery(&[], &partial.next_active_batch_keys, &[], false);
        assert_eq!(cleared_all_unread.withdraw_ids, vec![BATCH_NOTIFICATION_ID]);
        assert_eq!(
            cleared_all_unread.next_active_batch_keys,
            Vec::<String>::new()
        );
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

        let facets_unread = bridge.inner().facet_counts_filtered(Some(true));
        assert_eq!(facets_unread.reasons, Vec::new());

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
