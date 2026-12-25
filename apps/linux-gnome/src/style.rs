//! Libadwaita 1.7 semantic styling and color-scheme management.
//!
//! Strictly uses Libadwaita CSS variables (`var(--accent-bg-color)`, `var(--window-bg-color)`,
//! `var(--error-color)`, etc.) and `color-mix()` with ZERO hardcoded hex colors.

use forgecue::Theme;
use gtk4::gdk;
use libadwaita as adw;

const APP_CSS: &str = r#"
/* ---- Sidebar: Calm navigation & collapsible section headers ---- */
list.navigation-sidebar > row.fc-sidebar-section-row {
    min-height: 26px;
    margin: 12px 6px 2px 6px;
    padding: 0 2px;
    background-color: transparent;
}

.fc-sidebar-section-header {
    padding: 0 2px;
}

button.fc-sidebar-section-toggle {
    min-height: 24px;
    padding: 2px 6px;
    border-radius: 6px;
}

button.fc-sidebar-add-btn {
    min-width: 24px;
    min-height: 24px;
    padding: 0;
}

.fc-sidebar-row {
    padding: 5px 4px;
}

.fc-sidebar-count {
    font-size: 0.85em;
    font-weight: 500;
    opacity: var(--dim-opacity);
    padding-left: 4px;
}

.fc-sidebar-count-active {
    font-size: 0.85em;
    font-weight: 600;
    opacity: 0.85;
    padding-left: 4px;
}

.fc-sidebar-count-urgent {
    min-width: 20px;
    min-height: 18px;
    padding: 1px 6px;
    border-radius: 9999px;
    font-size: 0.78em;
    font-weight: 700;
    background-color: color-mix(in srgb, var(--error-color) 16%, transparent);
    color: var(--error-color);
}

/* ---- Middle Inbox List: Native secondary-sidebar transparency & rounded selection ---- */
listview.fc-inbox-list {
    background-color: transparent;
    color: inherit;
    padding: 4px 0 12px 0;
}

listview.fc-inbox-list > row {
    min-height: 0;
    padding: 0;
    margin: 1px 6px;
    border-radius: 9px;
    background-color: transparent;
    transition: background-color 150ms ease;
}

listview.fc-inbox-list > row.activatable:hover {
    background-color: color-mix(in srgb, currentColor 5%, transparent);
}

listview.fc-inbox-list > row:selected {
    background-color: color-mix(in srgb, currentColor 9%, transparent);
}

listview.fc-inbox-list > row:selected:hover {
    background-color: color-mix(in srgb, currentColor 12%, transparent);
}

/* Quiet editorial group header (no heavy dividers, hover-only quick check) */
.fc-group-header {
    padding: 14px 8px 4px 8px;
}

.fc-group-header-first {
    padding-top: 6px;
}

.fc-group-count {
    transition: opacity 140ms ease;
}

.fc-group-action {
    min-width: 24px;
    min-height: 24px;
    padding: 0;
    opacity: 0;
    transition: opacity 140ms ease;
}

.fc-group-header:hover .fc-group-action,
.fc-group-header:focus-within .fc-group-action {
    opacity: 1;
}

.fc-group-header.fc-group-has-action:hover .fc-group-count,
.fc-group-header.fc-group-has-action:focus-within .fc-group-count {
    opacity: 0;
}

/* Editorial notification row */
.fc-notif-row {
    padding: 9px 10px 9px 8px;
}

.fc-row-time {
    transition: opacity 140ms ease;
}

.fc-row-quick-action {
    min-width: 24px;
    min-height: 24px;
    padding: 0;
    opacity: 0;
    transition: opacity 140ms ease;
}

listview.fc-inbox-list > row:hover .fc-row-quick-action,
listview.fc-inbox-list > row:focus-within .fc-row-quick-action {
    opacity: 1;
}

listview.fc-inbox-list > row:hover .fc-notif-row.fc-row-has-quick-action .fc-row-time,
listview.fc-inbox-list > row:focus-within .fc-notif-row.fc-row-has-quick-action .fc-row-time {
    opacity: 0;
}

.fc-unread-dot {
    min-width: 7px;
    min-height: 7px;
    border-radius: 9999px;
    background-color: var(--accent-bg-color);
}

.fc-unread-dot-spacer {
    min-width: 7px;
    min-height: 7px;
    opacity: 0;
}

.fc-title-unread {
    font-weight: 600;
}

.fc-title-read {
    font-weight: 400;
    opacity: 0.78;
}

/* Restrained single semantic tags (soft tint, never screaming solid fill) */
.fc-tag {
    padding: 1px 7px;
    border-radius: 9999px;
    font-size: 0.76em;
    font-weight: 600;
    background-color: color-mix(in srgb, currentColor 8%, transparent);
}

.fc-tag-accent {
    background-color: color-mix(in srgb, var(--accent-bg-color) 14%, transparent);
    color: var(--accent-color);
}

.fc-tag-success {
    background-color: color-mix(in srgb, var(--success-bg-color) 15%, transparent);
    color: var(--success-color);
}

.fc-tag-warning {
    background-color: color-mix(in srgb, var(--warning-bg-color) 18%, transparent);
    color: var(--warning-color);
}

.fc-tag-error {
    background-color: color-mix(in srgb, var(--error-bg-color) 15%, transparent);
    color: var(--error-color);
}

.fc-icon-accent {
    color: var(--accent-color);
}

.fc-icon-success {
    color: var(--success-color);
}

.fc-icon-warning {
    color: var(--warning-color);
}

.fc-icon-error {
    color: var(--error-color);
}

/* Detail reader pane (open canvas, restrained cards) */
.fc-detail-scroll {
    background-color: var(--window-bg-color);
}

.fc-detail-header {
    padding-bottom: 4px;
}

.fc-excerpt-card {
    padding: 16px 18px;
}

.fc-label-chip {
    padding: 3px 9px;
    border-radius: 9999px;
    font-size: 0.82em;
    font-weight: 500;
    background-color: color-mix(in srgb, currentColor 7%, transparent);
}

.fc-reaction-chip {
    padding: 3px 10px;
    border-radius: 9999px;
    font-size: 0.84em;
    background-color: color-mix(in srgb, currentColor 6%, transparent);
}

.fc-keycap {
    padding: 3px 8px;
    border-radius: 6px;
    font-size: 0.84em;
    font-weight: 600;
    background-color: color-mix(in srgb, currentColor 8%, transparent);
    border: 1px solid var(--border-color);
}

.fc-device-code {
    font-size: 1.55em;
    font-weight: 800;
    letter-spacing: 0.14em;
    padding: 12px 18px;
    border-radius: 10px;
    background-color: color-mix(in srgb, var(--accent-bg-color) 12%, transparent);
    color: var(--accent-color);
}

/* Progress bar semantic color overrides */
.fc-ci-progress trough,
.fc-ci-progress progress {
    min-height: 6px;
    border-radius: 9999px;
}

.fc-ci-progress-success progress {
    background-color: var(--success-bg-color);
}

.fc-ci-progress-error progress {
    background-color: var(--error-bg-color);
}

.fc-ci-progress-warning progress {
    background-color: var(--warning-bg-color);
}

/* High contrast safeguard (toggled via AdwStyleManager::is_high_contrast) */
.fc-high-contrast listview.fc-inbox-list > row:selected,
.fc-high-contrast listview.fc-inbox-list > row.activatable:hover,
.fc-high-contrast .fc-tag,
.fc-high-contrast .fc-sidebar-count-urgent {
    box-shadow: inset 0 0 0 1px var(--border-color);
}
"#;

/// Register the application semantic CSS provider on the default display.
pub fn load_css() {
    if let Some(display) = gdk::Display::default() {
        let provider = gtk4::CssProvider::new();
        provider.load_from_string(APP_CSS);
        gtk4::style_context_add_provider_for_display(
            &display,
            &provider,
            gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    }
}

/// Synchronize `adw::StyleManager` color scheme with `ForgeCueConfig::ui.theme`.
pub fn apply_theme(theme: Theme) {
    let manager = adw::StyleManager::default();
    let scheme = match theme {
        Theme::System => adw::ColorScheme::Default,
        Theme::Light | Theme::LightColorblind | Theme::LightTritanopia => {
            adw::ColorScheme::ForceLight
        }
        Theme::Dark | Theme::DarkColorblind | Theme::DarkTritanopia | Theme::DarkDimmed => {
            adw::ColorScheme::ForceDark
        }
        _ => adw::ColorScheme::Default,
    };
    manager.set_color_scheme(scheme);
}

/// Parse an upstream hex label color (e.g. `"1d76db"` or `"#d73a4a"`) into `(r, g, b)` floats in `0.0..=1.0`.
pub fn parse_label_hex_rgb(raw: &str) -> (f64, f64, f64) {
    let hex = raw.trim().trim_start_matches('#');
    if hex.len() == 6
        && let (Ok(r), Ok(g), Ok(b)) = (
            u8::from_str_radix(&hex[0..2], 16),
            u8::from_str_radix(&hex[2..4], 16),
            u8::from_str_radix(&hex[4..6], 16),
        )
    {
        return (
            f64::from(r) / 255.0,
            f64::from(g) / 255.0,
            f64::from(b) / 255.0,
        );
    }
    (0.45, 0.50, 0.56)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stylesheet_contains_no_hardcoded_hex_colors() {
        assert!(
            !APP_CSS.contains('#'),
            "CSS must use Libadwaita semantic tokens, never hardcoded hex colors"
        );
    }

    #[test]
    fn label_hex_parser_handles_valid_and_invalid_inputs() {
        let (r, g, b) = parse_label_hex_rgb("#ff8000");
        assert!((r - 1.0).abs() < 0.01);
        assert!((g - 0.502).abs() < 0.01);
        assert!(b.abs() < 0.01);

        let fallback = parse_label_hex_rgb("invalid");
        assert!(fallback.0 > 0.0 && fallback.2 > 0.0);
    }
}
