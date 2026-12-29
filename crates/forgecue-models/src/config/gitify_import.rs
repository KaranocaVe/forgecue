//! Safe non-sensitive configuration import from upstream Gitify `config.json`.

use serde::de::DeserializeOwned;
use serde_json::{Map, Value};

use super::{
    AutomaticUpdates, DesignLanguage, FETCH_INTERVAL_STEP_MS, ForgeCueConfig, Language,
    MAX_CONFIG_FILE_BYTES, MAX_FETCH_INTERVAL_MS, MIN_FETCH_INTERVAL_MS, OpenPreference, Shortcut,
    Theme, TrayIconAppearance,
};
use crate::error::{CoreError, ErrorKind};
use crate::filter::{
    IssueStatusFilter, PortableFilters, ReviewRequestFilter, SearchToken, StateFilter,
    UserTypeFilter,
};
use crate::notification::{NotificationReason, SubjectType};
use crate::query::GroupBy;

pub(super) fn import_from_gitify_json(
    raw_json: &str,
) -> Result<(ForgeCueConfig, Vec<String>), CoreError> {
    if raw_json.len() > MAX_CONFIG_FILE_BYTES {
        return Err(CoreError::new(
            ErrorKind::ConfigInvalid,
            "Gitify configuration exceeds 1 MiB limit",
        ));
    }
    let root: Value = serde_json::from_str(raw_json)
        .map_err(|e| CoreError::new(ErrorKind::ConfigInvalid, format!("invalid JSON: {e}")))?;
    let obj = root.as_object().ok_or_else(|| {
        CoreError::new(
            ErrorKind::ConfigInvalid,
            "Gitify config root must be an object",
        )
    })?;

    let mut cfg = ForgeCueConfig::default();
    let mut warnings = Vec::new();

    for forbidden in ["accounts", "tokens", "token", "credentials", "secrets"] {
        if obj.contains_key(forbidden) {
            warnings.push(format!(
                "skipped sensitive top-level key '{forbidden}' during import"
            ));
        }
    }

    if let Some(settings) = obj.get("settings").and_then(Value::as_object) {
        import_core_settings(settings, &mut cfg, &mut warnings);
        import_ui_settings(settings, &mut cfg, &mut warnings);
        import_platform_settings(settings, &mut cfg, &mut warnings);
    }
    if let Some(filters) = obj.get("filters").and_then(Value::as_object) {
        import_gitify_filters(filters, &mut cfg.filters, &mut warnings);
    }

    cfg.normalize();
    cfg.validate()?;
    Ok((cfg, warnings))
}

fn apply_bool(map: &Map<String, Value>, key: &str, target: &mut bool) {
    if let Some(v) = map.get(key).and_then(Value::as_bool) {
        *target = v;
    }
}

fn parse_enum_field<T: DeserializeOwned>(
    map: &Map<String, Value>,
    key: &str,
    warnings: &mut Vec<String>,
) -> Option<T> {
    let val = map.get(key)?;
    if let Ok(parsed) = serde_json::from_value::<T>(val.clone()) {
        Some(parsed)
    } else {
        warnings.push(format!("ignored unrecognized value for '{key}'"));
        None
    }
}

fn import_core_settings(
    map: &Map<String, Value>,
    cfg: &mut ForgeCueConfig,
    warnings: &mut Vec<String>,
) {
    if let Some(v) = map.get("fetchInterval").and_then(Value::as_u64) {
        if (MIN_FETCH_INTERVAL_MS..=MAX_FETCH_INTERVAL_MS).contains(&v)
            && v.is_multiple_of(FETCH_INTERVAL_STEP_MS)
        {
            cfg.settings.fetch_interval_ms = v;
        } else {
            warnings.push(format!("ignored out-of-range fetchInterval ({v})"));
        }
    }
    apply_bool(
        map,
        "fetchAllNotifications",
        &mut cfg.settings.fetch_all_notifications,
    );
    apply_bool(
        map,
        "detailedNotifications",
        &mut cfg.settings.detailed_notifications,
    );
    apply_bool(map, "participating", &mut cfg.settings.participating);
    apply_bool(
        map,
        "fetchReadNotifications",
        &mut cfg.settings.fetch_read_notifications,
    );
    apply_bool(
        map,
        "markAsDoneOnOpen",
        &mut cfg.settings.mark_as_done_on_open,
    );
    apply_bool(
        map,
        "markAsDoneOnUnsubscribe",
        &mut cfg.settings.mark_as_done_on_unsubscribe,
    );
    apply_bool(
        map,
        "delayNotificationState",
        &mut cfg.settings.delay_notification_state,
    );
}

fn import_ui_settings(
    map: &Map<String, Value>,
    cfg: &mut ForgeCueConfig,
    warnings: &mut Vec<String>,
) {
    if let Some(parsed) = parse_enum_field::<Language>(map, "language", warnings) {
        cfg.ui.language = Some(parsed);
    }
    if let Some(parsed) = parse_enum_field::<DesignLanguage>(map, "designLanguage", warnings) {
        cfg.ui.design_language = parsed;
    }
    if let Some(parsed) = parse_enum_field::<Theme>(map, "theme", warnings) {
        cfg.ui.theme = parsed;
    }
    if let Some(parsed) = parse_enum_field::<GroupBy>(map, "groupBy", warnings) {
        cfg.ui.group_by = parsed;
    }
    if let Some(v) = map.get("zoomPercentage").and_then(Value::as_u64) {
        if let Ok(pct) = u8::try_from(v)
            && pct <= 120
        {
            cfg.ui.zoom_percentage = pct;
        } else {
            warnings.push(format!("ignored out-of-range zoomPercentage ({v})"));
        }
    }
    apply_bool(map, "increaseContrast", &mut cfg.ui.increase_contrast);
    apply_bool(
        map,
        "showStatusIconColors",
        &mut cfg.ui.show_status_icon_colors,
    );
    apply_bool(map, "showAccountHeader", &mut cfg.ui.show_account_header);
    apply_bool(
        map,
        "wrapNotificationTitle",
        &mut cfg.ui.wrap_notification_title,
    );
    apply_bool(
        map,
        "stickyRepositoryHeaders",
        &mut cfg.ui.sticky_repository_headers,
    );
    apply_bool(map, "showPills", &mut cfg.ui.show_pills);
    apply_bool(map, "showNumber", &mut cfg.ui.show_number);
}

fn import_platform_settings(
    map: &Map<String, Value>,
    cfg: &mut ForgeCueConfig,
    warnings: &mut Vec<String>,
) {
    apply_bool(
        map,
        "showNotifications",
        &mut cfg.platform.show_notifications,
    );
    apply_bool(map, "playSound", &mut cfg.platform.play_sound);
    if let Some(v) = map.get("notificationVolume").and_then(Value::as_u64) {
        if let Ok(vol) = u8::try_from(v)
            && vol <= 100
        {
            cfg.platform.notification_volume = vol;
        } else {
            warnings.push(format!("ignored out-of-range notificationVolume ({v})"));
        }
    }
    apply_bool(
        map,
        "showNotificationsCountInTray",
        &mut cfg.platform.show_notifications_count_in_tray,
    );
    apply_bool(
        map,
        "useUnreadActiveIcon",
        &mut cfg.platform.use_unread_active_icon,
    );
    if let Some(parsed) =
        parse_enum_field::<TrayIconAppearance>(map, "trayIconAppearance", warnings)
    {
        cfg.platform.tray_icon_appearance = parsed;
    } else if map.get("useAlternateIdleIcon").and_then(Value::as_bool) == Some(true) {
        // Legacy Gitify v0 migration
        cfg.platform.tray_icon_appearance = TrayIconAppearance::Light;
    }
    if let Some(parsed) = parse_enum_field::<OpenPreference>(map, "openLinks", warnings) {
        cfg.platform.open_links = parsed;
    }
    apply_bool(map, "keyboardShortcut", &mut cfg.platform.keyboard_shortcut);
    if let Some(s) = map.get("openGitifyShortcut").and_then(Value::as_str) {
        if let Ok(parsed) = Shortcut::parse(s) {
            cfg.platform.open_shortcut = parsed.canonical();
        } else {
            warnings.push(format!("ignored invalid openGitifyShortcut '{s}'"));
        }
    }
    apply_bool(
        map,
        "keepWindowOnBlur",
        &mut cfg.platform.keep_window_on_blur,
    );
    if let Some(parsed) = parse_enum_field::<AutomaticUpdates>(map, "automaticUpdates", warnings) {
        cfg.platform.automatic_updates = parsed;
    }
    apply_bool(
        map,
        "showUpdateNotifications",
        &mut cfg.platform.show_update_notifications,
    );
    if map.contains_key("useX11Backend") {
        warnings.push("skipped Linux Electron-specific key 'useX11Backend'".to_string());
    }
}

fn import_enum_array<T: DeserializeOwned>(
    map: &Map<String, Value>,
    key: &str,
    out: &mut Vec<T>,
    warnings: &mut Vec<String>,
) {
    let Some(arr) = map.get(key).and_then(Value::as_array) else {
        return;
    };
    for v in arr {
        if let Ok(parsed) = serde_json::from_value::<T>(v.clone()) {
            out.push(parsed);
        } else {
            warnings.push(format!("ignored unrecognized entry in '{key}'"));
        }
    }
}

fn import_gitify_filters(
    map: &Map<String, Value>,
    out: &mut PortableFilters,
    warnings: &mut Vec<String>,
) {
    for (key, target) in [
        ("includeSearchTokens", &mut out.include_search_tokens),
        ("excludeSearchTokens", &mut out.exclude_search_tokens),
    ] {
        if let Some(arr) = map.get(key).and_then(Value::as_array) {
            for item in arr.iter().filter_map(Value::as_str) {
                match SearchToken::parse(item) {
                    Ok(tok) => target.push(tok),
                    Err(_) => warnings.push(format!("ignored invalid {key} entry '{item}'")),
                }
            }
        }
    }
    import_enum_array::<UserTypeFilter>(map, "userTypes", &mut out.user_types, warnings);
    import_enum_array::<SubjectType>(map, "subjectTypes", &mut out.subject_types, warnings);
    import_enum_array::<StateFilter>(map, "states", &mut out.states, warnings);
    import_enum_array::<IssueStatusFilter>(map, "issueStatuses", &mut out.issue_statuses, warnings);
    import_enum_array::<NotificationReason>(map, "reasons", &mut out.reasons, warnings);
    import_enum_array::<ReviewRequestFilter>(
        map,
        "reviewRequestTypes",
        &mut out.review_request_types,
        warnings,
    );
}
