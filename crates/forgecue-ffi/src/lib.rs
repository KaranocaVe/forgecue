//! Thin UniFFI 0.33 adapter layer exposing the public `forgecue` Rust SDK (via shared
//! `forgecue-bridge`) to native Swift/C#/Kotlin frontends.
//!
//! Strict architectural rules:
//! - Depends ONLY on `forgecue` + `forgecue-bridge` (zero duplicated business or projection logic).
//! - Zero DTO duplication: all shared `Bridge*` records & [`FfiStateEvent`] are bound directly via
//!   UniFFI 0.33 `#[uniffi::remote]`.
//! - Zero panics across FFI (`#![deny(clippy::panic)]`); every fallible op maps to [`FfiError`].
//! - Never blocks Swift `MainActor`; async methods execute on Tokio and foreign callbacks run on
//!   Tokio's blocking pool so slow observers cannot starve workers or deadlock shutdown.

#![deny(clippy::panic)]

mod engine;
mod error;
mod events;
mod types;

pub use engine::{FfiEngine, active_ffi_engine_count};
pub use error::{FfiError, FfiErrorInfo};
pub use events::{FfiCancelToken, FfiEventObserver, FfiStateEvent, FfiSubscription};
pub use types::{
    FfiAccount, FfiAccountNotifications, FfiAccountWebUrls, FfiActionEligibility, FfiActionFailure,
    FfiBatchDoneItem, FfiBatchDoneSummary, FfiBulkActionReport, FfiCapabilities, FfiCoalescedBatch,
    FfiConfigStatus, FfiContainerSummary, FfiDateGroup, FfiDeliveryPlan, FfiDeviceFlowPollResult,
    FfiDeviceFlowSession, FfiEngineConfig, FfiFacetCounts, FfiFacetEntry, FfiGhCliAccount,
    FfiIssueField, FfiLabel, FfiLanguageDescriptor, FfiNotification, FfiNotificationGroup,
    FfiNotificationKey, FfiProviderDescriptor, FfiQueryParams, FfiReaction, FfiRelativeTime,
    FfiRepositoryGroup, FfiReviewer, FfiRgb, FfiScopeStatus, FfiShortcut, FfiStateSnapshot,
    FfiSyncProgress,
};

uniffi::setup_scaffolding!();

/// Binary FFI contract version (shared canonically with `forgecue-cabi` via `forgecue-bridge`).
#[uniffi::export]
pub fn ffi_contract_version() -> String {
    forgecue_bridge::BRIDGE_CONTRACT_VERSION.to_string()
}

/// Canonical list of all UI localization languages supported across ForgeCue frontends.
#[uniffi::export]
pub fn supported_languages() -> Vec<FfiLanguageDescriptor> {
    forgecue_bridge::supported_languages()
}

/// Resolve an optional UI language preference against ordered OS locale tags.
#[uniffi::export]
#[allow(clippy::needless_pass_by_value)]
pub fn resolve_language(preference: Option<String>, system_locales: Vec<String>) -> String {
    forgecue_bridge::resolve_language(preference.as_deref(), &system_locales)
}

/// Evaluate the CLDR cardinal plural category (`"one"`, `"few"`, `"many"`, `"other"`) for `count`
/// in `language_code` (BCP-47 or POSIX tag; falls back to English if unrecognized).
#[uniffi::export]
#[allow(clippy::needless_pass_by_value)]
pub fn ffi_plural_category(language_code: String, count: u64) -> String {
    forgecue_bridge::plural_category(&language_code, count).to_string()
}

/// Parse, validate, and normalize a global keyboard shortcut accelerator string.
#[uniffi::export]
#[allow(clippy::needless_pass_by_value)]
pub fn ffi_validate_shortcut(raw: String) -> Result<FfiShortcut, FfiError> {
    forgecue_bridge::parse_and_normalize_shortcut(&raw).map_err(|info| FfiError::InvalidInput {
        message: info.message,
    })
}

/// Plan OS notification delivery and withdrawal via Core's `BurstNotificationPlanner`.
#[uniffi::export]
#[allow(clippy::needless_pass_by_value)]
pub fn ffi_plan_notification_delivery(
    new_items: Vec<FfiNotificationKey>,
    active_batch_keys: Vec<String>,
    removed_keys: Vec<String>,
    has_remaining_unread: bool,
) -> FfiDeliveryPlan {
    forgecue_bridge::plan_notification_delivery(
        &new_items,
        &active_batch_keys,
        &removed_keys,
        has_remaining_unread,
    )
}

/// Classify a heterogeneous selection for batch "Mark as Done / Dismiss / Delete" confirmation gating.
#[uniffi::export]
#[allow(clippy::needless_pass_by_value)]
pub fn ffi_classify_batch_done(items: Vec<FfiBatchDoneItem>) -> FfiBatchDoneSummary {
    forgecue_bridge::classify_batch_done(&items)
}

/// Classify elapsed time between `updated_at_epoch_ms` and `now_epoch_ms` into a locale-independent bucket.
#[uniffi::export]
pub fn ffi_classify_relative_time(
    updated_at_epoch_ms: i64,
    now_epoch_ms: i64,
    use_calendar_after_days: Option<u64>,
) -> FfiRelativeTime {
    forgecue_bridge::classify_relative_time(
        updated_at_epoch_ms,
        now_epoch_ms,
        use_calendar_after_days,
    )
}

/// Classify a `YYYY-MM-DD` date group header against the caller's local `YYYY-MM-DD` today string.
#[uniffi::export]
#[allow(clippy::needless_pass_by_value)]
pub fn ffi_classify_date_group(iso_date: String, local_today_iso: String) -> Option<FfiDateGroup> {
    forgecue_bridge::classify_date_group(&iso_date, &local_today_iso)
}

/// Parse a quote-aware whitespace- and/or comma-separated list of search filter tokens into canonical strings.
#[uniffi::export]
#[allow(clippy::needless_pass_by_value)]
pub fn ffi_parse_filter_token_list(input: String) -> Result<Vec<String>, FfiError> {
    forgecue_bridge::parse_filter_token_list(&input).map_err(|info| FfiError::InvalidInput {
        message: info.message,
    })
}

/// Returns `true` when `label` represents a network host literal (`localhost`, IPv4, IPv6, or `host:port`).
#[uniffi::export]
#[allow(clippy::needless_pass_by_value)]
pub fn ffi_is_network_host_label(label: String) -> bool {
    forgecue_bridge::is_network_host_label(&label)
}

/// Deterministic avatar palette index derived from `seed` via canonical 64-bit DJB2 hashing.
#[uniffi::export]
#[allow(clippy::needless_pass_by_value)]
pub fn ffi_avatar_palette_index(seed: String, palette_len: u32) -> u32 {
    forgecue_bridge::avatar_palette_index(&seed, palette_len)
}

/// Adjust a 6-character RGB hex label color minimally to achieve >= 4.5:1 WCAG AA contrast.
#[uniffi::export]
#[allow(clippy::needless_pass_by_value)]
pub fn ffi_wcag_adjusted_label_rgb(hex: String, is_dark: bool) -> Option<FfiRgb> {
    forgecue_bridge::wcag_adjusted_label_rgb(&hex, is_dark)
}

/// Map a `(state, subject_type)` wire string pair to its canonical semantic tone.
#[uniffi::export]
#[allow(clippy::needless_pass_by_value)]
pub fn ffi_semantic_tone_for_subject_state(state: String, subject_type: String) -> String {
    forgecue_bridge::semantic_tone_for_subject_state(&state, &subject_type)
}

/// Map an urgency wire string (`"urgent"`, `"high"`, `"normal"`, `"low"`) to its semantic tone.
#[uniffi::export]
#[allow(clippy::needless_pass_by_value)]
pub fn ffi_semantic_tone_for_urgency(urgency: String) -> String {
    forgecue_bridge::semantic_tone_for_urgency(&urgency)
}

/// Map a CI check status wire string (`"success"`, `"failure"`, `"pending"`) to its semantic tone.
#[uniffi::export]
#[allow(clippy::needless_pass_by_value)]
pub fn ffi_semantic_tone_for_check_status(status: String) -> String {
    forgecue_bridge::semantic_tone_for_check_status(&status)
}

/// Map a PR review decision wire string (`"approved"`, `"changes_requested"`, `"review_required"`) to its tone.
#[uniffi::export]
#[allow(clippy::needless_pass_by_value)]
pub fn ffi_semantic_tone_for_review_decision(decision: String) -> String {
    forgecue_bridge::semantic_tone_for_review_decision(&decision)
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Duration;

    use super::*;

    struct CountingObserver {
        events: AtomicUsize,
        delay: Duration,
    }

    impl FfiEventObserver for CountingObserver {
        fn on_event(&self, _event: FfiStateEvent) {
            if !self.delay.is_zero() {
                std::thread::sleep(self.delay);
            }
            self.events.fetch_add(1, Ordering::SeqCst);
        }

        fn on_progress(&self, _progress: FfiSyncProgress) {}

        fn on_resync_required(&self, _latest_revision: u64) {}
    }

    fn ephemeral_cfg() -> FfiEngineConfig {
        FfiEngineConfig {
            storage_dir: None,
            config_path: None,
            in_memory_storage: true,
            in_memory_credentials: true,
            enable_background_scheduler: false,
            github_api_base_override: None,
        }
    }

    #[tokio::test]
    async fn ffi_engine_ephemeral_lifecycle_and_config_roundtrip() {
        assert_eq!(ffi_contract_version(), "0.8.0");
        let engine = FfiEngine::new(ephemeral_cfg()).expect("new ffi engine");

        engine.start().await.expect("start");
        assert!(engine.is_running());

        let snap = engine.snapshot();
        assert_eq!(snap.total_count, 0);
        assert_eq!(snap.accounts.len(), 0);

        let token = engine
            .validate_search_token("ORG:ForgeCue")
            .expect("valid token");
        assert_eq!(token, "org:ForgeCue");

        let cfg = engine.get_config_json().expect("config json");
        assert!(cfg.contains("\"schemaVersion\""));

        let schema = engine.config_schema_json().expect("schema json");
        assert!(schema.contains("\"schemaVersion\""));

        let patched = engine
            .patch_config_json(r#"{"settings": {"participating": true}}"#)
            .await
            .expect("patch config");
        assert!(patched.contains("\"participating\": true"));

        let facets = engine.facet_counts();
        assert_eq!(facets.reasons, Vec::new());
        assert_eq!(facets.accounts, Vec::new());
        let unread_facets = engine.facet_counts_filtered(Some(true));
        assert_eq!(unread_facets.reasons, Vec::new());
        assert_eq!(snap.per_account_unread, Vec::new());

        let bad_query = FfiQueryParams {
            search_query: None,
            account_ids: vec![],
            unread_only: None,
            reasons: vec![],
            forges: vec!["not_a_real_forge".to_string()],
            source_categories: vec![],
            urgencies: vec![],
            repository: None,
            category: None,
            group_by: None,
            sort_order: "stabilized".to_string(),
            apply_account_filter: true,
            deduplicate_by_url: false,
            limit: None,
            offset: None,
        };
        assert!(matches!(
            engine.query_notifications(bad_query),
            Err(FfiError::InvalidInput { .. })
        ));

        let providers = engine.list_providers();
        assert_eq!(providers.len(), 15);
        assert!(
            providers
                .iter()
                .any(|p| p.id == "gitee" && p.read_state_ownership == "server")
        );
        assert!(providers.iter().any(|p| p.id == "sentry"
            && p.read_state_ownership == "local_watermark"
            && p.done_semantics == "local_dismiss"
            && !p.is_destructive_done
            && p.is_safe_for_auto_done
            && p.supports_remote_resolve));
        assert!(providers.iter().any(|p| p.id == "gotify"
            && p.read_state_ownership == "local_watermark"
            && p.done_semantics == "delete_remote"
            && p.is_destructive_done
            && !p.is_safe_for_auto_done));
        assert!(
            providers
                .iter()
                .any(|p| p.id == "feed" && p.credential_requirement == "optional")
        );

        engine.shutdown().await.expect("shutdown");
        assert!(!engine.is_running());
    }

    #[test]
    fn ffi_language_plural_shortcut_delivery_and_presentation_helpers() {
        let langs = supported_languages();
        assert_eq!(langs.len(), 12);
        assert_eq!(langs[0].code, "en");
        assert!(
            langs
                .iter()
                .any(|l| l.code == "zh-Hant" && l.native_name == "繁體中文")
        );
        assert!(
            langs
                .iter()
                .any(|l| l.code == "ja" && l.native_name == "日本語")
        );
        assert_eq!(
            resolve_language(None, vec!["zh-TW".to_string(), "en-US".to_string()]),
            "zh-Hant"
        );
        assert_eq!(
            resolve_language(Some("pt-PT".to_string()), vec!["en-US".to_string()]),
            "pt-BR"
        );
        assert_eq!(
            resolve_language(Some("system".to_string()), vec!["ru_RU.UTF-8".to_string()]),
            "ru"
        );

        assert_eq!(ffi_plural_category("ru".to_string(), 2), "few");
        assert_eq!(ffi_plural_category("pl".to_string(), 21), "many");
        assert_eq!(ffi_plural_category("fr".to_string(), 0), "one");

        let sc = ffi_validate_shortcut("Shift+CommandOrControl+k".to_string()).expect("shortcut");
        assert_eq!(sc.canonical, "CommandOrControl+Shift+K");
        assert!(matches!(
            ffi_validate_shortcut("InvalidMod+K".to_string()),
            Err(FfiError::InvalidInput { .. })
        ));

        let plan = ffi_plan_notification_delivery(
            vec![
                FfiNotificationKey {
                    account_id: "acct".to_string(),
                    notification_id: "1".to_string(),
                },
                FfiNotificationKey {
                    account_id: "acct".to_string(),
                    notification_id: "2".to_string(),
                },
                FfiNotificationKey {
                    account_id: "acct".to_string(),
                    notification_id: "3".to_string(),
                },
                FfiNotificationKey {
                    account_id: "acct".to_string(),
                    notification_id: "4".to_string(),
                },
            ],
            vec![],
            vec![],
            true,
        );
        assert_eq!(plan.individual_keys, Vec::<String>::new());
        let summary = plan.summary.expect("coalesced batch");
        assert_eq!(summary.notification_id, forgecue::BATCH_NOTIFICATION_ID);
        assert_eq!(summary.count, 4);

        let cleared =
            ffi_plan_notification_delivery(vec![], plan.next_active_batch_keys, vec![], false);
        assert!(
            cleared
                .withdraw_ids
                .contains(&forgecue::BATCH_NOTIFICATION_ID.to_string())
        );
        assert_eq!(cleared.next_active_batch_keys, Vec::<String>::new());
    }

    #[test]
    fn ffi_presentation_and_batch_done_helpers() {
        let batch = ffi_classify_batch_done(vec![
            FfiBatchDoneItem {
                account_id: "gh:1".to_string(),
                eligibility: FfiActionEligibility {
                    can_mark_read: true,
                    can_mark_done: true,
                    is_destructive_done: false,
                    is_safe_for_auto_done: true,
                    done_semantics: "archive_inbox".to_string(),
                    can_resolve: false,
                    can_unsubscribe: true,
                },
            },
            FfiBatchDoneItem {
                account_id: "gotify:1".to_string(),
                eligibility: FfiActionEligibility {
                    can_mark_read: true,
                    can_mark_done: true,
                    is_destructive_done: true,
                    is_safe_for_auto_done: false,
                    done_semantics: "delete_remote".to_string(),
                    can_resolve: false,
                    can_unsubscribe: false,
                },
            },
        ]);
        assert_eq!(batch.eligible_count, 2);
        assert!(batch.is_mixed_destructive);
        assert!(batch.requires_confirmation);
        assert_eq!(batch.distinct_destructive_accounts, 1);

        let rel = ffi_classify_relative_time(1_000_000, 1_300_000, None);
        assert_eq!(rel.bucket, "minutes");
        assert_eq!(rel.count, 5);
        assert_eq!(
            ffi_classify_date_group("2026-06-19".to_string(), "2026-06-20".to_string())
                .expect("yesterday")
                .bucket,
            "yesterday"
        );
        assert_eq!(
            ffi_parse_filter_token_list(r#"ORG:Acme, repo:"my repo""#.to_string()).expect("tokens"),
            vec!["org:Acme", r#"repo:"my repo""#]
        );
        assert!(ffi_is_network_host_label("127.0.0.1:8080".to_string()));
        assert!(!ffi_is_network_host_label("octocat".to_string()));
        assert!(ffi_avatar_palette_index("octocat".to_string(), 8) < 8);
        assert!(ffi_wcag_adjusted_label_rgb("#000000".to_string(), true).is_some());
        assert_eq!(
            ffi_semantic_tone_for_subject_state("merged".to_string(), "PullRequest".to_string()),
            "merged"
        );
        assert_eq!(
            ffi_semantic_tone_for_urgency("urgent".to_string()),
            "critical"
        );
        assert_eq!(
            ffi_semantic_tone_for_check_status("failure".to_string()),
            "critical"
        );
        assert_eq!(
            ffi_semantic_tone_for_review_decision("approved".to_string()),
            "positive"
        );
    }

    #[tokio::test]
    async fn post_shutdown_subscribe_returns_not_running() {
        let engine = FfiEngine::new(ephemeral_cfg()).expect("new ffi engine");
        engine.start().await.expect("start");
        engine.shutdown().await.expect("shutdown");

        let observer = Arc::new(CountingObserver {
            events: AtomicUsize::new(0),
            delay: Duration::ZERO,
        });
        assert!(matches!(
            engine.subscribe(observer).await,
            Err(FfiError::NotRunning)
        ));
    }

    #[tokio::test]
    async fn slow_observer_does_not_deadlock_shutdown() {
        let engine = FfiEngine::new(ephemeral_cfg()).expect("new ffi engine");
        let observer = Arc::new(CountingObserver {
            events: AtomicUsize::new(0),
            delay: Duration::from_millis(50),
        });
        let _sub = engine
            .subscribe(Arc::clone(&observer) as Arc<dyn FfiEventObserver>)
            .await
            .expect("subscribe");
        engine.start().await.expect("start");
        engine.notify_network_change(false);

        tokio::time::timeout(Duration::from_secs(2), engine.shutdown())
            .await
            .expect("shutdown must not deadlock")
            .expect("shutdown ok");
    }

    #[tokio::test]
    async fn drop_without_shutdown_stops_engine_and_releases_arc() {
        let engine = FfiEngine::new(FfiEngineConfig {
            enable_background_scheduler: true,
            ..ephemeral_cfg()
        })
        .expect("new");
        engine.start().await.expect("start");
        let weak = Arc::downgrade(&engine);
        assert!(active_ffi_engine_count() >= 1);
        drop(engine);

        assert!(weak.upgrade().is_none());
    }

    #[tokio::test]
    async fn shutdown_delivers_engine_stopped_to_ffi_observer() {
        struct StoppedRecorder {
            saw_stopped: std::sync::atomic::AtomicBool,
        }
        impl FfiEventObserver for StoppedRecorder {
            fn on_event(&self, event: FfiStateEvent) {
                if matches!(event, FfiStateEvent::EngineStopped { .. }) {
                    self.saw_stopped.store(true, Ordering::SeqCst);
                }
            }
            fn on_progress(&self, _progress: FfiSyncProgress) {}
            fn on_resync_required(&self, _latest_revision: u64) {}
        }

        let engine = FfiEngine::new(ephemeral_cfg()).expect("new");
        let obs = Arc::new(StoppedRecorder {
            saw_stopped: std::sync::atomic::AtomicBool::new(false),
        });
        let _sub = engine
            .subscribe(Arc::clone(&obs) as Arc<dyn FfiEventObserver>)
            .await
            .expect("subscribe");
        engine.start().await.expect("start");
        engine.shutdown().await.expect("shutdown");
        assert!(
            obs.saw_stopped.load(Ordering::SeqCst),
            "FFI observer must receive EngineStopped during graceful shutdown"
        );
    }

    #[tokio::test]
    async fn add_account_github_cli_rejects_unknown_identity_kind() {
        let engine = FfiEngine::new(ephemeral_cfg()).expect("new");
        engine.start().await.expect("start");
        let err = engine
            .add_account_github_cli(
                "github.com".to_string(),
                Some("bogus".to_string()),
                None,
                None,
            )
            .await
            .expect_err("unknown identity_kind must fail");
        assert!(matches!(err, FfiError::InvalidInput { .. }));
        engine.shutdown().await.expect("shutdown");
    }
}
