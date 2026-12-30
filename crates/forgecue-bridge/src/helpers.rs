//! Pure stateless bridge helpers shared identically across FFI and C-ABI frontends.

use std::collections::HashSet;
use std::str::FromStr;

use forgecue::{
    BurstNotificationPlanner, CheckStatus, DateGroupBucket, DoneSemantics, Language,
    RelativeTimeBucket, ReviewDecision, SearchToken, SemanticTone, Shortcut, SubjectState,
    SubjectType, Urgency,
};

pub use crate::dto::{
    BridgeBatchDoneItem, BridgeBatchDoneSummary, BridgeDateGroup, BridgeRelativeTime, BridgeRgb,
};
use crate::dto::{
    BridgeCoalescedBatch, BridgeDeliveryPlan, BridgeLanguageDescriptor, BridgeShortcut,
    NotificationKey,
};
use crate::error::{BridgeError, BridgeErrorInfo};

/// Canonical list of all UI localization languages supported across ForgeCue frontends.
pub fn supported_languages() -> Vec<BridgeLanguageDescriptor> {
    Language::descriptors()
        .into_iter()
        .map(BridgeLanguageDescriptor::from)
        .collect()
}

/// Resolve an optional UI language preference against ordered OS locale tags.
pub fn resolve_language(preference: Option<&str>, system_locales: &[String]) -> String {
    Language::resolve_tag(preference, system_locales)
        .code()
        .to_string()
}

/// Evaluate the exact CLDR cardinal plural category (`"one"`, `"few"`, `"many"`, `"other"`)
/// for `count` in `language_code` (BCP-47 or POSIX tag; falls back to English if unrecognized).
pub fn plural_category(language_code: &str, count: u64) -> &'static str {
    Language::match_locale_tag(language_code)
        .unwrap_or(Language::En)
        .plural_category(count)
        .as_str()
}

/// Parse, validate, and normalize a global keyboard shortcut accelerator string.
pub fn parse_and_normalize_shortcut(raw: &str) -> Result<BridgeShortcut, BridgeErrorInfo> {
    let parsed = Shortcut::parse(raw).map_err(|e| BridgeErrorInfo::from(&e))?;
    Ok(BridgeShortcut {
        canonical: parsed.canonical(),
        has_command_or_control: parsed.has_command_or_control(),
        has_control: parsed.has_control(),
        has_shift: parsed.has_shift(),
        has_alt: parsed.has_alt(),
        key: parsed.key().to_string(),
    })
}

/// Validate and canonicalize a search filter token (e.g. `"ORG:ForgeCue"` → `"org:ForgeCue"`).
pub fn validate_search_token(raw: &str) -> Result<String, BridgeError> {
    SearchToken::parse(raw)
        .map(|t| t.canonical())
        .map_err(BridgeError::invalid_input)
}

/// Parse a quote-aware whitespace- and/or comma-separated list of search filter tokens into
/// deduplicated canonical strings while preserving first-seen order.
pub fn parse_filter_token_list(input: &str) -> Result<Vec<String>, BridgeErrorInfo> {
    forgecue::parse_filter_token_list(input)
        .map(|tokens| tokens.into_iter().map(|t| t.canonical()).collect())
        .map_err(|msg| BridgeError::invalid_input(msg).to_error_info())
}

/// Plan OS notification delivery and withdrawal via [`BurstNotificationPlanner`].
///
/// Reconstructs the planner from `active_batch_keys`, processes `removed_keys` and `new_items`
/// with the caller's exact `has_remaining_unread` state, and returns individual keys to post,
/// an optional coalesced summary batch, exact OS notification IDs to withdraw, and the
/// deterministic `next_active_batch_keys` list for the caller's next cycle.
pub fn plan_notification_delivery(
    new_items: &[NotificationKey],
    active_batch_keys: &[String],
    removed_keys: &[String],
    has_remaining_unread: bool,
) -> BridgeDeliveryPlan {
    let incoming_keys: Vec<String> = new_items
        .iter()
        .map(NotificationKey::composite_key)
        .collect();
    let mut planner =
        BurstNotificationPlanner::new().with_active_batch_keys(active_batch_keys.iter().cloned());

    let (individual_keys, summary, withdraw_ids) =
        planner.plan_keys(&incoming_keys, removed_keys, has_remaining_unread);

    let bridge_summary = summary.map(|b| BridgeCoalescedBatch {
        notification_id: b.notification_id,
        count: b.count as u64,
        composite_keys: b.composite_keys,
    });

    let next_active_batch_keys = if let Some(batch) = &bridge_summary {
        batch.composite_keys.clone()
    } else {
        let active_set = planner.active_batch_keys();
        let mut seen = HashSet::with_capacity(active_set.len());
        active_batch_keys
            .iter()
            .filter(|k| active_set.contains(*k) && seen.insert((*k).clone()))
            .cloned()
            .collect()
    };

    BridgeDeliveryPlan {
        individual_keys,
        summary: bridge_summary,
        withdraw_ids,
        next_active_batch_keys,
    }
}

/// Classify a heterogeneous batch of notification eligibilities for batch
/// "Mark as Done / Dismiss / Delete" presentation and confirmation gating.
///
/// Matches [`forgecue::classify_batch_done`] semantics exactly.
pub fn classify_batch_done(items: &[BridgeBatchDoneItem]) -> BridgeBatchDoneSummary {
    let mut eligible_count: u64 = 0;
    let mut destructive_count: u64 = 0;
    let mut safe_count: u64 = 0;
    let mut dismiss_count: u64 = 0;
    let mut destructive_accounts: HashSet<&str> = HashSet::new();

    for item in items {
        let elig = &item.eligibility;
        if !elig.can_mark_done {
            continue;
        }
        eligible_count += 1;
        if elig.is_destructive_done {
            destructive_count += 1;
            destructive_accounts.insert(item.account_id.as_str());
        } else {
            safe_count += 1;
            if elig.done_semantics == DoneSemantics::LocalDismiss.as_str() {
                dismiss_count += 1;
            }
        }
    }

    let dominant_semantics = if eligible_count == 0 {
        DoneSemantics::None
    } else if destructive_count == eligible_count {
        DoneSemantics::DeleteRemote
    } else if dismiss_count == eligible_count {
        DoneSemantics::LocalDismiss
    } else {
        DoneSemantics::ArchiveInbox
    };

    BridgeBatchDoneSummary {
        eligible_count,
        destructive_count,
        safe_count,
        distinct_destructive_accounts: destructive_accounts.len() as u64,
        dominant_semantics: dominant_semantics.as_str().to_string(),
        is_mixed_destructive: destructive_count > 0 && safe_count > 0,
        requires_confirmation: destructive_count > 0,
    }
}

/// Classify elapsed time between `updated_at_epoch_ms` and `now_epoch_ms` into a
/// flat locale-independent [`BridgeRelativeTime`].
pub fn classify_relative_time(
    updated_at_epoch_ms: i64,
    now_epoch_ms: i64,
    use_calendar_after_days: Option<u64>,
) -> BridgeRelativeTime {
    match forgecue::classify_relative_time(
        updated_at_epoch_ms,
        now_epoch_ms,
        use_calendar_after_days,
    ) {
        RelativeTimeBucket::JustNow => BridgeRelativeTime {
            bucket: "just_now".to_string(),
            count: 0,
            year: 0,
            month: 0,
            day: 0,
        },
        RelativeTimeBucket::Minutes(count) => BridgeRelativeTime {
            bucket: "minutes".to_string(),
            count,
            year: 0,
            month: 0,
            day: 0,
        },
        RelativeTimeBucket::Hours(count) => BridgeRelativeTime {
            bucket: "hours".to_string(),
            count,
            year: 0,
            month: 0,
            day: 0,
        },
        RelativeTimeBucket::Days(count) => BridgeRelativeTime {
            bucket: "days".to_string(),
            count,
            year: 0,
            month: 0,
            day: 0,
        },
        RelativeTimeBucket::Weeks(count) => BridgeRelativeTime {
            bucket: "weeks".to_string(),
            count,
            year: 0,
            month: 0,
            day: 0,
        },
        RelativeTimeBucket::Months(count) => BridgeRelativeTime {
            bucket: "months".to_string(),
            count,
            year: 0,
            month: 0,
            day: 0,
        },
        RelativeTimeBucket::Years(count) => BridgeRelativeTime {
            bucket: "years".to_string(),
            count,
            year: 0,
            month: 0,
            day: 0,
        },
        RelativeTimeBucket::CalendarDate { year, month, day } => BridgeRelativeTime {
            bucket: "calendar_date".to_string(),
            count: 0,
            year,
            month,
            day,
        },
    }
}

/// Classify a `YYYY-MM-DD` date group header against the caller's local `YYYY-MM-DD` today string.
pub fn classify_date_group(iso_date: &str, local_today_iso: &str) -> Option<BridgeDateGroup> {
    forgecue::classify_date_group(iso_date, local_today_iso).map(|b| match b {
        DateGroupBucket::Today => BridgeDateGroup {
            bucket: "today".to_string(),
            year: 0,
            month: 0,
            day: 0,
        },
        DateGroupBucket::Yesterday => BridgeDateGroup {
            bucket: "yesterday".to_string(),
            year: 0,
            month: 0,
            day: 0,
        },
        DateGroupBucket::SameYear { month, day } => BridgeDateGroup {
            bucket: "same_year".to_string(),
            year: 0,
            month,
            day,
        },
        DateGroupBucket::OtherYear { year, month, day } => BridgeDateGroup {
            bucket: "other_year".to_string(),
            year,
            month,
            day,
        },
    })
}

/// Returns `true` when `label` represents a network host literal (`localhost`, IPv4, IPv6,
/// bracketed IPv6, or any of them with `:port`) rather than a human or organization name.
pub fn is_network_host_label(label: &str) -> bool {
    forgecue::is_network_host_label(label)
}

/// Deterministic avatar palette index derived from `seed` via canonical 64-bit DJB2 hashing.
///
/// Returns `0` safely when `palette_len == 0`.
pub fn avatar_palette_index(seed: &str, palette_len: u32) -> u32 {
    forgecue::avatar_palette_index(seed, palette_len as usize) as u32
}

/// Parse a 6-character RGB hex string and adjust lightness minimally when needed to achieve at
/// least `4.5:1` WCAG AA contrast against the target light/dark surface.
pub fn wcag_adjusted_label_rgb(hex: &str, is_dark: bool) -> Option<BridgeRgb> {
    forgecue::wcag_adjusted_label_rgb(hex, is_dark).map(|(r, g, b)| BridgeRgb { r, g, b })
}

/// Map a `(state, subject_type)` wire string pair to its canonical semantic tone string.
pub fn semantic_tone_for_subject_state(state: &str, subject_type: &str) -> String {
    let tone = SubjectState::from_forge_str(state).map_or(SemanticTone::Neutral, |st| {
        forgecue::semantic_tone_for_subject_state(st, SubjectType::from_forge_str(subject_type))
    });
    tone.as_str().to_string()
}

/// Map an urgency wire string (`"urgent"`, `"high"`, `"normal"`, `"low"`) to its semantic tone.
pub fn semantic_tone_for_urgency(urgency: &str) -> String {
    let tone = Urgency::from_str(urgency)
        .map_or(SemanticTone::Neutral, forgecue::semantic_tone_for_urgency);
    tone.as_str().to_string()
}

/// Map a CI check status wire string (`"success"`, `"failure"`, `"pending"`) to its semantic tone.
pub fn semantic_tone_for_check_status(status: &str) -> String {
    let parsed = match status.trim().to_ascii_lowercase().as_str() {
        "success" => Some(CheckStatus::Success),
        "failure" => Some(CheckStatus::Failure),
        "pending" => Some(CheckStatus::Pending),
        _ => None,
    };
    let tone = parsed.map_or(
        SemanticTone::Neutral,
        forgecue::semantic_tone_for_check_status,
    );
    tone.as_str().to_string()
}

/// Map a PR review decision wire string (`"approved"`, `"changes_requested"`, `"review_required"`)
/// to its semantic tone.
pub fn semantic_tone_for_review_decision(decision: &str) -> String {
    let parsed = match decision.trim().to_ascii_lowercase().as_str() {
        "approved" => Some(ReviewDecision::Approved),
        "changes_requested" => Some(ReviewDecision::ChangesRequested),
        "review_required" => Some(ReviewDecision::ReviewRequired),
        _ => None,
    };
    let tone = parsed.map_or(
        SemanticTone::Neutral,
        forgecue::semantic_tone_for_review_decision,
    );
    tone.as_str().to_string()
}
