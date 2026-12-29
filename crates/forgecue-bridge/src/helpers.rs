//! Pure stateless bridge helpers shared identically across FFI and C-ABI frontends.

use std::collections::HashSet;

use forgecue::{BurstNotificationPlanner, Language, SearchToken, Shortcut};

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

/// Plan OS notification delivery and withdrawal via [`BurstNotificationPlanner`].
///
/// Reconstructs the planner from `active_batch_keys`, processes `removed_keys` and `new_items`,
/// and returns individual keys to post, an optional coalesced summary batch, exact OS notification
/// IDs to withdraw, and the deterministic `next_active_batch_keys` list for the caller's next cycle.
pub fn plan_notification_delivery(
    new_items: &[NotificationKey],
    active_batch_keys: &[String],
    removed_keys: &[String],
) -> BridgeDeliveryPlan {
    let incoming_keys: Vec<String> = new_items
        .iter()
        .map(NotificationKey::composite_key)
        .collect();
    let mut planner =
        BurstNotificationPlanner::new().with_active_batch_keys(active_batch_keys.iter().cloned());

    let (individual_keys, summary, withdraw_ids) =
        planner.plan_keys(&incoming_keys, removed_keys, true);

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
