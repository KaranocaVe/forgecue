//! Libadwaita semantic styling and color-scheme management.
//!
//! Strictly uses Adwaita named semantic color tokens (`@accent_bg_color`, `@accent_color`,
//! `@view_bg_color`, `@card_bg_color`, `@window_bg_color`, `@success_color`, `@warning_color`,
//! `@error_color`) with ZERO hardcoded background/foreground hex colors.

use forgecue::Theme;
use gtk4::gdk;
use libadwaita as adw;

const APP_CSS: &str = r#"
/* Sidebar & navigation badges */
.fc-sidebar-section-label {
    margin-top: 14px;
    margin-bottom: 4px;
    margin-left: 14px;
    margin-right: 12px;
    font-size: 0.78em;
    font-weight: 700;
    letter-spacing: 0.04em;
    text-transform: uppercase;
    opacity: 0.62;
}

.fc-sidebar-row {
    padding: 7px 10px;
}

.fc-count-pill {
    min-width: 22px;
    min-height: 20px;
    padding: 1px 7px;
    border-radius: 9999px;
    font-size: 0.78em;
    font-weight: 700;
    background-color: alpha(currentColor, 0.10);
}

.fc-count-pill-accent {
    background-color: @accent_bg_color;
    color: @accent_fg_color;
}

.fc-count-pill-error {
    background-color: @error_bg_color;
    color: @error_fg_color;
}

/* Inbox list virtualized rows */
.fc-inbox-list {
    background-color: @view_bg_color;
}

.fc-inbox-list > row {
    padding: 0;
    background-color: transparent;
}

.fc-inbox-list > row:selected {
    background-color: alpha(@accent_bg_color, 0.14);
}

.fc-group-header {
    padding: 12px 14px 6px 14px;
    border-top: 1px solid alpha(currentColor, 0.07);
}

.fc-group-header-first {
    border-top: none;
    padding-top: 10px;
}

.fc-notif-row {
    padding: 10px 14px 10px 12px;
    border-bottom: 1px solid alpha(currentColor, 0.05);
}

.fc-unread-dot {
    min-width: 8px;
    min-height: 8px;
    border-radius: 9999px;
    background-color: @accent_bg_color;
}

.fc-unread-dot-spacer {
    min-width: 8px;
    min-height: 8px;
    opacity: 0;
}

.fc-status-dot-ok {
    min-width: 8px;
    min-height: 8px;
    border-radius: 9999px;
    background-color: @success_color;
}

.fc-status-dot-error {
    min-width: 8px;
    min-height: 8px;
    border-radius: 9999px;
    background-color: @error_color;
}

.fc-title-unread {
    font-weight: 700;
}

.fc-title-read {
    font-weight: 400;
    opacity: 0.82;
}

/* Semantic pills & chips */
.fc-pill {
    padding: 2px 8px;
    border-radius: 9999px;
    font-size: 0.78em;
    font-weight: 600;
    background-color: alpha(currentColor, 0.08);
}

.fc-pill-accent {
    background-color: alpha(@accent_bg_color, 0.15);
    color: @accent_color;
}

.fc-pill-success {
    background-color: alpha(@success_color, 0.16);
    color: @success_color;
}

.fc-pill-warning {
    background-color: alpha(@warning_color, 0.18);
    color: @warning_color;
}

.fc-pill-error {
    background-color: alpha(@error_color, 0.16);
    color: @error_color;
}

.fc-icon-accent {
    color: @accent_color;
}

.fc-icon-success {
    color: @success_color;
}

.fc-icon-warning {
    color: @warning_color;
}

.fc-icon-error {
    color: @error_color;
}

/* Detail reader pane */
.fc-detail-scroll {
    background-color: @window_bg_color;
}

.fc-detail-card {
    padding: 18px 20px;
}

.fc-excerpt-card {
    padding: 14px 18px;
}

.fc-label-chip {
    padding: 3px 9px;
    border-radius: 9999px;
    font-size: 0.82em;
    font-weight: 600;
    background-color: alpha(currentColor, 0.08);
}

.fc-reaction-chip {
    padding: 3px 10px;
    border-radius: 9999px;
    font-size: 0.84em;
    background-color: alpha(currentColor, 0.07);
}

.fc-keycap {
    padding: 3px 8px;
    border-radius: 6px;
    font-size: 0.84em;
    font-weight: 600;
    background-color: alpha(currentColor, 0.09);
    border: 1px solid alpha(currentColor, 0.16);
}

.fc-device-code {
    font-size: 1.55em;
    font-weight: 800;
    letter-spacing: 0.14em;
    padding: 12px 18px;
    border-radius: 10px;
    background-color: alpha(@accent_bg_color, 0.12);
    color: @accent_color;
}

.fc-ci-progress trough {
    min-height: 7px;
    border-radius: 9999px;
}

.fc-ci-progress progress {
    min-height: 7px;
    border-radius: 9999px;
}

.fc-ci-progress-success progress {
    background-color: @success_color;
}

.fc-ci-progress-error progress {
    background-color: @error_color;
}

.fc-ci-progress-warning progress {
    background-color: @warning_color;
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
            "CSS must use Adwaita semantic tokens, never hardcoded hex colors"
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
