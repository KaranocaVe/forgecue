//! Pure stateless localization, shortcut, search token, delivery planner, and presentation helpers.

use std::ffi::c_char;

use forgecue_bridge::{
    BridgeBatchDoneItem, avatar_palette_index, classify_batch_done, classify_date_group,
    classify_relative_time, is_network_host_label, parse_and_normalize_shortcut,
    parse_filter_token_list, plan_notification_delivery, plural_category, resolve_language,
    semantic_tone_for_check_status, semantic_tone_for_review_decision,
    semantic_tone_for_subject_state, semantic_tone_for_urgency, supported_languages,
    validate_search_token, wcag_adjusted_label_rgb,
};

use crate::engine::{ForgeCueEngine, PlanDeliveryRequest};
use crate::engine_ref;
use crate::error::{
    CabiError, ForgeCueJsonResult, guard_json, guard_value, read_optional_str, read_required_str,
};

/* ---- Localization, Shortcuts, Search & Delivery Helpers (6) ---- */

#[unsafe(no_mangle)]
pub extern "C" fn forgecue_supported_languages() -> ForgeCueJsonResult {
    guard_json(|| ForgeCueJsonResult::from_result(Ok(supported_languages())))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn forgecue_resolve_language(
    preference: *const c_char,
    system_locales_json: *const c_char,
) -> ForgeCueJsonResult {
    guard_json(|| {
        let res = (|| -> Result<String, CabiError> {
            // SAFETY: Valid C string or NULL per header contract.
            let pref = unsafe { read_optional_str(preference, "preference") }?;
            // SAFETY: Valid C string or NULL per header contract.
            let locales_raw =
                unsafe { read_optional_str(system_locales_json, "system_locales_json") }?;
            let locales: Vec<String> = match locales_raw.map(str::trim) {
                None | Some("") => Vec::new(),
                Some(raw) => serde_json::from_str(raw).map_err(|err| {
                    CabiError::invalid_input(format!("invalid system_locales_json: {err}"))
                })?,
            };
            Ok(resolve_language(pref, &locales))
        })();
        ForgeCueJsonResult::from_result(res)
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn forgecue_plural_category(
    language_code: *const c_char,
    count: u64,
) -> ForgeCueJsonResult {
    guard_json(|| {
        let res = (|| -> Result<&'static str, CabiError> {
            // SAFETY: Valid C string or NULL per header contract.
            let code = unsafe { read_required_str(language_code, "language_code") }?;
            Ok(plural_category(code, count))
        })();
        ForgeCueJsonResult::from_result(res)
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn forgecue_validate_shortcut(
    raw_shortcut: *const c_char,
) -> ForgeCueJsonResult {
    guard_json(|| {
        let res = (|| {
            // SAFETY: Valid C string or NULL per header contract.
            let raw = unsafe { read_required_str(raw_shortcut, "raw_shortcut") }?;
            parse_and_normalize_shortcut(raw).map_err(|info| CabiError::invalid_input(info.message))
        })();
        ForgeCueJsonResult::from_result(res)
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn forgecue_engine_validate_search_token(
    engine: *const ForgeCueEngine,
    raw_token: *const c_char,
) -> ForgeCueJsonResult {
    guard_json(|| {
        let res = (|| {
            // SAFETY: Valid pointers per header contract.
            let _ = unsafe { engine_ref(engine) }?;
            // SAFETY: Valid C string or NULL.
            let raw = unsafe { read_required_str(raw_token, "raw_token") }?;
            validate_search_token(raw).map_err(CabiError::from)
        })();
        ForgeCueJsonResult::from_result(res)
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn forgecue_plan_notification_delivery(
    request_json: *const c_char,
) -> ForgeCueJsonResult {
    guard_json(|| {
        let res = (|| {
            // SAFETY: Valid C string or NULL per header contract.
            let raw = unsafe { read_optional_str(request_json, "request_json") }?;
            let req: PlanDeliveryRequest = match raw.map(str::trim) {
                None | Some("") => PlanDeliveryRequest::default(),
                Some(s) => serde_json::from_str(s).map_err(|err| {
                    CabiError::invalid_input(format!("invalid delivery plan request JSON: {err}"))
                })?,
            };
            Ok(plan_notification_delivery(
                &req.new_items,
                &req.active_batch_keys,
                &req.removed_keys,
                req.has_remaining_unread,
            ))
        })();
        ForgeCueJsonResult::from_result(res)
    })
}

/* ---- Pure Presentation Helpers (8) ---- */

#[unsafe(no_mangle)]
pub unsafe extern "C" fn forgecue_parse_filter_token_list(
    input: *const c_char,
) -> ForgeCueJsonResult {
    guard_json(|| {
        let res = (|| {
            // SAFETY: Valid C string or NULL per header contract.
            let raw = unsafe { read_required_str(input, "input") }?;
            parse_filter_token_list(raw).map_err(|info| CabiError::invalid_input(info.message))
        })();
        ForgeCueJsonResult::from_result(res)
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn forgecue_classify_relative_time(
    updated_at_epoch_ms: i64,
    now_epoch_ms: i64,
    use_calendar_after_days: i64,
) -> ForgeCueJsonResult {
    guard_json(|| {
        let cutoff = u64::try_from(use_calendar_after_days).ok();
        let res = classify_relative_time(updated_at_epoch_ms, now_epoch_ms, cutoff);
        ForgeCueJsonResult::from_result(Ok(res))
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn forgecue_classify_date_group(
    iso_date: *const c_char,
    local_today_iso: *const c_char,
) -> ForgeCueJsonResult {
    guard_json(|| {
        let res = (|| {
            // SAFETY: Valid C string or NULL per header contract.
            let date = unsafe { read_required_str(iso_date, "iso_date") }?;
            // SAFETY: Valid C string or NULL per header contract.
            let today = unsafe { read_required_str(local_today_iso, "local_today_iso") }?;
            Ok(classify_date_group(date, today))
        })();
        ForgeCueJsonResult::from_result(res)
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn forgecue_classify_batch_done(
    items_json: *const c_char,
) -> ForgeCueJsonResult {
    guard_json(|| {
        let res = (|| {
            // SAFETY: Valid C string or NULL per header contract.
            let raw = unsafe { read_optional_str(items_json, "items_json") }?;
            let items: Vec<BridgeBatchDoneItem> = match raw.map(str::trim) {
                None | Some("") => Vec::new(),
                Some(s) => serde_json::from_str(s).map_err(|err| {
                    CabiError::invalid_input(format!("invalid batch done items JSON: {err}"))
                })?,
            };
            Ok(classify_batch_done(&items))
        })();
        ForgeCueJsonResult::from_result(res)
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn forgecue_is_network_host_label(label: *const c_char) -> i32 {
    guard_value(0, || {
        // SAFETY: Valid C string or NULL per header contract.
        match unsafe { read_optional_str(label, "label") } {
            Ok(Some(s)) => i32::from(is_network_host_label(s)),
            _ => 0,
        }
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn forgecue_avatar_palette_index(
    seed: *const c_char,
    palette_len: u32,
) -> u32 {
    guard_value(0, || {
        // SAFETY: Valid C string or NULL per header contract.
        match unsafe { read_optional_str(seed, "seed") } {
            Ok(Some(s)) => avatar_palette_index(s, palette_len),
            _ => 0,
        }
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn forgecue_wcag_adjusted_label_rgb(
    hex: *const c_char,
    is_dark: i32,
) -> ForgeCueJsonResult {
    guard_json(|| {
        let res = (|| {
            // SAFETY: Valid C string or NULL per header contract.
            let raw = unsafe { read_required_str(hex, "hex") }?;
            Ok(wcag_adjusted_label_rgb(raw, is_dark != 0))
        })();
        ForgeCueJsonResult::from_result(res)
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn forgecue_semantic_tone(
    kind: *const c_char,
    value: *const c_char,
    subject_type_or_null: *const c_char,
) -> ForgeCueJsonResult {
    guard_json(|| {
        let res = (|| -> Result<String, CabiError> {
            // SAFETY: Valid C strings or NULL per header contract.
            let kind_str = unsafe { read_required_str(kind, "kind") }?;
            // SAFETY: Valid C string or NULL per header contract.
            let val_str = unsafe { read_required_str(value, "value") }?;
            // SAFETY: Valid C string or NULL per header contract.
            let subject_type =
                unsafe { read_optional_str(subject_type_or_null, "subject_type_or_null") }?
                    .unwrap_or("");
            match kind_str.trim().to_ascii_lowercase().as_str() {
                "subject_state" => Ok(semantic_tone_for_subject_state(val_str, subject_type)),
                "urgency" => Ok(semantic_tone_for_urgency(val_str)),
                "check_status" => Ok(semantic_tone_for_check_status(val_str)),
                "review_decision" => Ok(semantic_tone_for_review_decision(val_str)),
                other => Err(CabiError::invalid_input(format!(
                    "unknown semantic tone kind '{other}' (expected 'subject_state', 'urgency', 'check_status', or 'review_decision')"
                ))),
            }
        })();
        ForgeCueJsonResult::from_result(res)
    })
}
