//! Libadwaita 1.7 semantic styling and color-scheme management.
//!
//! Strictly uses Libadwaita CSS variables (`var(--accent-bg-color)`, `var(--window-bg-color)`,
//! `var(--error-color)`, etc.) and `color-mix()` with ZERO hardcoded hex colors.

use forgecue::Theme;
use gtk4::gdk;
use libadwaita as adw;

const APP_CSS: &str = r"
/* ---- Sidebar: Unified Manuals/Newsflash navigation tree ---- */
list.navigation-sidebar > row.fc-sidebar-section-row {
    min-height: 26px;
    margin: 10px 6px 2px 6px;
    padding: 0 2px;
    background-color: transparent;
}

list.navigation-sidebar > row.fc-sidebar-sep-row {
    min-height: 0;
    padding: 4px 10px;
    margin: 2px 0;
    background-color: transparent;
}

.fc-sidebar-section-header {
    padding: 0 2px 0 6px;
}

button.fc-sidebar-add-btn {
    min-width: 24px;
    min-height: 24px;
    padding: 0;
}

.fc-sidebar-row {
    padding: 5px 4px;
}

.fc-sidebar-child-row {
    padding: 4px 4px 4px 42px;
}

button.fc-sidebar-expander,
button.flat.fc-sidebar-expander,
button.flat.image-button.fc-sidebar-expander {
    min-width: 24px;
    min-height: 24px;
    padding: 0;
    margin: 0;
    border-radius: 6px;
}

.fc-sidebar-expander-spacer {
    min-width: 24px;
    min-height: 24px;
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

.fc-sidebar-count-urgent-text {
    font-size: 0.85em;
    font-weight: 700;
    color: var(--error-color);
    padding-left: 4px;
}

/* ---- Middle Inbox List: Newsflash / Geary typographic calm (zero row pills) ---- */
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
    padding: 14px 8px 6px 8px;
}

.fc-group-header-first {
    padding-top: 10px;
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

.fc-group-header:hover .fc-group-action {
    opacity: 1;
}

.fc-group-header.fc-group-has-action:hover .fc-group-count {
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

listview.fc-inbox-list > row:hover .fc-row-quick-action {
    opacity: 1;
}

listview.fc-inbox-list > row:hover .fc-notif-row.fc-row-has-quick-action .fc-row-time {
    opacity: 0;
}

.fc-unread-dot {
    min-width: 6px;
    min-height: 6px;
    border-radius: 9999px;
    background-color: var(--accent-bg-color);
}

.fc-unread-dot-spacer {
    min-width: 6px;
    min-height: 6px;
    opacity: 0;
}

.fc-title-unread {
    font-weight: 600;
}

.fc-title-read {
    font-weight: 400;
    opacity: 0.72;
}

/* Plain typographic critical signals on inbox rows (zero pill background) */
.fc-signal-error {
    font-weight: 600;
    color: var(--error-color);
}

.fc-signal-warning {
    font-weight: 600;
    color: var(--warning-color);
}

/* Semantic foreground accents */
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

/* ---- Detail Reader Pane: Open GNOME 48 editorial canvas ---- */
.fc-detail-scroll {
    background-color: var(--window-bg-color);
}

.fc-detail-header {
    padding-bottom: 0;
}

.fc-editorial-body {
    line-height: 1.46;
}

/* Crisp 28x28 circular badge for non-human actors (provider fallbacks & bots) */
.fc-actor-badge {
    min-width: 28px;
    min-height: 28px;
    border-radius: 9999px;
    color: var(--window-fg-color);
    background-color: color-mix(in srgb, currentColor 8%, transparent);
}

/* Target monospace strictly to property subtitles, keeping row titles in UI sans-serif */
.fc-mono-value .subtitle {
    font-family: monospace;
}

/* Matching-height HIG .pill + .circular primary actions in detail hero (exact 36px) */
button.pill.fc-detail-pill {
    padding: 0 20px;
    min-height: 36px;
}

button.circular.fc-detail-circular {
    min-width: 36px;
    min-height: 36px;
    padding: 0;
}

/* Semantic status dot + plain text kicker indicator (zero pill box) */
.fc-status-dot {
    min-width: 7px;
    min-height: 7px;
    border-radius: 9999px;
}

.fc-status-dot-success {
    background-color: var(--success-bg-color);
}

.fc-status-dot-error {
    background-color: var(--error-bg-color);
}

.fc-status-dot-warning {
    background-color: var(--warning-bg-color);
}

.fc-status-dot-accent {
    background-color: var(--accent-bg-color);
}

.fc-status-dot-muted {
    background-color: color-mix(in srgb, currentColor 42%, transparent);
}

/* Unboxed labels & reactions flowing natively in AdwWrapBox on --window-bg-color */
.fc-label-chip {
    padding: 3px 9px;
    border-radius: 9999px;
    font-size: 0.82em;
    font-weight: 500;
    background-color: color-mix(in srgb, currentColor 6%, transparent);
}

.fc-reaction-chip {
    padding: 3px 10px;
    border-radius: 9999px;
    font-size: 0.84em;
    background-color: color-mix(in srgb, currentColor 6%, transparent);
}

/* Compact 72×4px progress bar for CI checks & sub-issues */
.fc-ci-progress trough {
    min-width: 72px;
    min-height: 4px;
    border-radius: 9999px;
}

.fc-ci-progress progress {
    min-height: 4px;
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

/* ---- Preferences: GNOME 48 3-Card Visual Style Picker & Filter Tokens ---- */
.fc-style-picker-box {
    padding: 12px 12px 10px 12px;
}

button.fc-style-preview-btn {
    padding: 0;
    border-radius: 10px;
    background-color: transparent;
    background-image: none;
    box-shadow: none;
    border: 1px solid var(--border-color);
    transition: outline-color 150ms ease, border-color 150ms ease;
}

button.fc-style-preview-btn:hover {
    background-color: transparent;
    border-color: color-mix(in srgb, currentColor 28%, transparent);
}

button.fc-style-preview-btn:active,
button.fc-style-preview-btn:checked {
    background-color: transparent;
    background-image: none;
    box-shadow: none;
}

button.fc-style-preview-btn:checked {
    border-color: var(--accent-bg-color);
    box-shadow: 0 0 0 2px var(--accent-bg-color);
}

button.fc-style-preview-btn:focus-visible {
    outline: 2px solid color-mix(in srgb, var(--accent-color) 65%, transparent);
    outline-offset: 4px;
}

button.fc-style-preview-btn:checked:focus-visible {
    border-color: var(--accent-bg-color);
    box-shadow: 0 0 0 2px var(--accent-bg-color);
    outline: 2px solid var(--window-fg-color);
    outline-offset: 5px;
}

.fc-filter-chip {
    padding: 3px 4px 3px 10px;
    border-radius: 9999px;
    font-size: 0.84em;
    font-weight: 500;
    color: var(--window-fg-color);
    background-color: color-mix(in srgb, currentColor 8%, transparent);
}

.fc-filter-chip-accent {
    background-color: color-mix(in srgb, var(--accent-bg-color) 12%, transparent);
    color: var(--window-fg-color);
}

.fc-filter-chip-warning {
    background-color: color-mix(in srgb, var(--warning-bg-color) 14%, transparent);
    color: var(--window-fg-color);
}

.fc-filter-dot {
    min-width: 6px;
    min-height: 6px;
    border-radius: 9999px;
}

.fc-filter-dot-accent {
    background-color: var(--accent-bg-color);
}

.fc-filter-dot-warning {
    background-color: var(--warning-bg-color);
}

button.fc-chip-remove-btn {
    min-width: 20px;
    min-height: 20px;
    padding: 0;
}

/* ---- Auxiliary surfaces (popover actions & OAuth device verification card) ---- */
button.flat.fc-popover-action {
    font-weight: 400;
    padding: 6px 10px;
}

.fc-device-card {
    padding: 16px 18px;
}

button.pill.fc-device-pill {
    padding: 0 16px;
    min-height: 36px;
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

/* High contrast safeguard (toggled via AdwStyleManager::is_high_contrast) */
.fc-high-contrast listview.fc-inbox-list > row:selected,
.fc-high-contrast listview.fc-inbox-list > row.activatable:hover,
.fc-high-contrast .fc-actor-badge,
.fc-high-contrast .fc-label-chip,
.fc-high-contrast .fc-reaction-chip,
.fc-high-contrast .fc-filter-chip {
    box-shadow: inset 0 0 0 1px var(--border-color);
}

.fc-high-contrast button.fc-style-preview-btn:checked {
    box-shadow: 0 0 0 3px var(--accent-bg-color);
}

.fc-high-contrast .fc-title-read {
    opacity: 1;
}

.fc-high-contrast .fc-device-code {
    box-shadow: inset 0 0 0 1px var(--border-color);
    color: var(--window-fg-color);
}
";

/// Register the application semantic CSS provider on the default display.
pub(crate) fn load_css() {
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
pub(crate) fn apply_theme(theme: Theme) {
    let manager = adw::StyleManager::default();
    let scheme = match theme {
        Theme::Light | Theme::LightColorblind | Theme::LightTritanopia => {
            adw::ColorScheme::ForceLight
        }
        Theme::Dark | Theme::DarkColorblind | Theme::DarkTritanopia | Theme::DarkDimmed => {
            adw::ColorScheme::ForceDark
        }
        // `Theme::System` and any future variants follow the desktop color scheme.
        _ => adw::ColorScheme::Default,
    };
    manager.set_color_scheme(scheme);
}

/// Parse an upstream hex label color (e.g. `"1d76db"` or `"#d73a4a"`) into `(r, g, b)` floats in `0.0..=1.0`.
pub(crate) fn parse_label_hex_rgb(raw: &str) -> (f64, f64, f64) {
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
