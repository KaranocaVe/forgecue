//! Native GNOME / Libadwaita views for ForgeCue.

pub(crate) mod action_dispatcher;
pub(crate) mod add_account;
pub(crate) mod detail_view;
pub(crate) mod inbox_list;
pub(crate) mod preferences;
pub(crate) mod sidebar;

#[cfg(feature = "screenshot-demo")]
use forgecue::is_network_host_label;
use forgecue::{
    CheckStatus, ContainerKind, Notification, SemanticTone, SubjectState, SubjectType, Urgency,
    semantic_tone_for_check_status, semantic_tone_for_subject_state, semantic_tone_for_urgency,
    wcag_adjusted_label_rgb,
};
use gtk4::prelude::*;
use libadwaita as adw;

const FALLBACK_LABEL_LIGHT_RGB: (f64, f64, f64) = (0.45, 0.50, 0.56);
const FALLBACK_LABEL_DARK_RGB: (f64, f64, f64) = (0.62, 0.67, 0.73);

/// Build a pill-free typographic semantic status indicator (`● Open`, `● Urgent`).
pub(crate) fn make_status_indicator(text: &str, dot_class: &str, text_class: &str) -> gtk4::Box {
    let hbox = gtk4::Box::new(gtk4::Orientation::Horizontal, 5);
    hbox.set_valign(gtk4::Align::Center);

    let dot = gtk4::Box::new(gtk4::Orientation::Horizontal, 0);
    dot.add_css_class("fc-status-dot");
    dot.add_css_class(dot_class);
    dot.set_valign(gtk4::Align::Center);
    hbox.append(&dot);

    let label = gtk4::Label::new(Some(text));
    label.add_css_class("caption-heading");
    if !text_class.is_empty() {
        label.add_css_class(text_class);
    }
    label.set_valign(gtk4::Align::Center);
    hbox.append(&label);

    hbox
}

/// Map a canonical Core [`SemanticTone`] to an Adwaita semantic foreground icon CSS class.
pub(crate) const fn tone_icon_class(tone: SemanticTone) -> Option<&'static str> {
    match tone {
        SemanticTone::Positive => Some("fc-icon-success"),
        SemanticTone::Critical => Some("fc-icon-error"),
        SemanticTone::Warning => Some("fc-icon-warning"),
        SemanticTone::Accent | SemanticTone::Merged => Some("fc-icon-accent"),
        _ => None,
    }
}

/// Map a canonical Core [`SemanticTone`] to a `(dot_css_class, text_css_class)` pair.
pub(crate) const fn tone_status_classes(tone: SemanticTone) -> (&'static str, &'static str) {
    match tone {
        SemanticTone::Positive => ("fc-status-dot-success", "fc-icon-success"),
        SemanticTone::Critical => ("fc-status-dot-error", "fc-icon-error"),
        SemanticTone::Warning => ("fc-status-dot-warning", "fc-icon-warning"),
        SemanticTone::Accent | SemanticTone::Merged => ("fc-status-dot-accent", "fc-icon-accent"),
        _ => ("fc-status-dot-muted", "dimmed"),
    }
}

/// Semantic `(dot_css_class, text_css_class)` pair for a `(SubjectState, SubjectType)`.
pub(crate) const fn state_semantic_classes(
    state: SubjectState,
    subject_type: SubjectType,
) -> (&'static str, &'static str) {
    tone_status_classes(semantic_tone_for_subject_state(state, subject_type))
}

/// Semantic `(dot_css_class, text_css_class)` pair for a normalized [`Urgency`] tier.
pub(crate) const fn urgency_semantic_classes(urgency: Urgency) -> (&'static str, &'static str) {
    tone_status_classes(semantic_tone_for_urgency(urgency))
}

/// Resolve a WCAG 2.1 AA contrast-adjusted `(r, g, b)` float triple (`0.0..=1.0`) for a forge
/// label hex color via Core's [`wcag_adjusted_label_rgb`].
pub(crate) fn label_dot_rgb(hex_color: &str, is_dark: bool) -> (f64, f64, f64) {
    wcag_adjusted_label_rgb(hex_color, is_dark).map_or(
        if is_dark {
            FALLBACK_LABEL_DARK_RGB
        } else {
            FALLBACK_LABEL_LIGHT_RGB
        },
        |(r, g, b)| {
            (
                f64::from(r) / 255.0,
                f64::from(g) / 255.0,
                f64::from(b) / 255.0,
            )
        },
    )
}

/// Build a forge label chip with a crisp 8×8 color dot drawn from the upstream label hex color,
/// keeping foreground/background text strictly Adwaita-semantic in both Light and Dark themes.
pub(crate) fn make_colored_label_chip(name: &str, hex_color: &str) -> gtk4::Box {
    let chip = gtk4::Box::new(gtk4::Orientation::Horizontal, 6);
    chip.add_css_class("fc-label-chip");
    chip.set_valign(gtk4::Align::Center);

    let light_rgb = label_dot_rgb(hex_color, false);
    let dark_rgb = label_dot_rgb(hex_color, true);
    let dot = gtk4::DrawingArea::new();
    dot.set_content_width(8);
    dot.set_content_height(8);
    dot.set_valign(gtk4::Align::Center);
    dot.set_draw_func(move |_area, cr, width, height| {
        let cx = f64::from(width) / 2.0;
        let cy = f64::from(height) / 2.0;
        let radius = (f64::from(width.min(height)) / 2.0 - 0.5).max(2.0);
        let is_dark = adw::StyleManager::default().is_dark();
        let (r, g, b) = if is_dark { dark_rgb } else { light_rgb };

        cr.arc(cx, cy, radius, 0.0, std::f64::consts::TAU);
        cr.set_source_rgb(r, g, b);
        let _ = cr.fill_preserve();

        if is_dark {
            cr.set_source_rgba(1.0, 1.0, 1.0, 0.28);
        } else {
            cr.set_source_rgba(0.0, 0.0, 0.0, 0.22);
        }
        cr.set_line_width(1.0);
        let _ = cr.stroke();
    });

    let lbl = gtk4::Label::new(Some(name));
    lbl.set_valign(gtk4::Align::Center);
    chip.append(&dot);
    chip.append(&lbl);
    chip
}

/// Restrained semantic CSS icon class driven by Core's canonical `semantic_tone_for_*` helpers:
/// keeps routine items monochrome while tinting high-signal states (urgent/failure, PR lifecycle,
/// pending checks).
pub(crate) fn subject_icon_class(
    subject_type: SubjectType,
    state: Option<SubjectState>,
    checks: Option<CheckStatus>,
    urgency: Urgency,
) -> Option<&'static str> {
    let urgency_tone = semantic_tone_for_urgency(urgency);
    let check_tone = checks.map(semantic_tone_for_check_status);

    if urgency_tone == SemanticTone::Critical
        || check_tone == Some(SemanticTone::Critical)
        || matches!(
            state,
            Some(SubjectState::Failure | SubjectState::TimedOut | SubjectState::ActionRequired)
        )
    {
        return tone_icon_class(SemanticTone::Critical);
    }

    if subject_type == SubjectType::PullRequest {
        return state
            .and_then(|s| tone_icon_class(semantic_tone_for_subject_state(s, subject_type)));
    }

    if urgency_tone == SemanticTone::Warning
        || check_tone == Some(SemanticTone::Warning)
        || state.map(|s| semantic_tone_for_subject_state(s, subject_type))
            == Some(SemanticTone::Warning)
    {
        return tone_icon_class(SemanticTone::Warning);
    }

    None
}

/// Format a notification's container name via Core's [`Notification::display_container_name`].
///
/// Loopback host prefixes are NEVER stripped in production builds; demo-only cleanup runs
/// strictly when compiled with `feature = "screenshot-demo"` AND `demo_mode` is active.
pub(crate) fn notification_container_label(notif: &Notification, demo_mode: bool) -> String {
    let base = notif.display_container_name();
    apply_demo_loopback_cleanup(&base, demo_mode).to_string()
}

/// Fallback container display formatter when only a raw container name and optional
/// [`ContainerKind`] are available (e.g., sidebar `ContainerSummary` without a notification).
///
/// Matches Core's [`Notification::display_container_name`] semantics: strips scheme + host
/// prefixes only for [`ContainerKind::Application`], and applies loopback stripping strictly
/// under `feature = "screenshot-demo"` when `demo_mode` is active.
pub(crate) fn container_display_label(
    raw: &str,
    kind: Option<ContainerKind>,
    demo_mode: bool,
) -> &str {
    let trimmed = raw.trim();
    if kind == Some(ContainerKind::Application) {
        let without_scheme = strip_http_scheme(trimmed);
        if let Some((_, rest)) = without_scheme.split_once('/') {
            let app_name = rest.trim();
            if !app_name.is_empty() {
                return app_name;
            }
        }
        return without_scheme;
    }
    apply_demo_loopback_cleanup(trimmed, demo_mode)
}

/// Apply demo-only network host cleanup (`127.0.0.1/`, `localhost/`, `[::1]/`) strictly when
/// compiled with `screenshot-demo` and running in demo mode.
pub(crate) fn apply_demo_loopback_cleanup(raw: &str, demo_mode: bool) -> &str {
    #[cfg(feature = "screenshot-demo")]
    if demo_mode {
        return strip_demo_loopback_prefix(raw);
    }
    let _ = demo_mode;
    raw.trim()
}

fn strip_http_scheme(raw: &str) -> &str {
    if raw.len() >= 8 && raw[..8].eq_ignore_ascii_case("https://") {
        &raw[8..]
    } else if raw.len() >= 7 && raw[..7].eq_ignore_ascii_case("http://") {
        &raw[7..]
    } else {
        raw
    }
}

#[cfg(feature = "screenshot-demo")]
fn strip_demo_loopback_prefix(raw: &str) -> &str {
    let trimmed = raw.trim();
    if let Some((prefix, rest)) = trimmed.split_once('/')
        && !rest.is_empty()
        && is_network_host_label(prefix)
    {
        return rest;
    }
    trimmed
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used)]

    use chrono::Utc;
    use forgecue::{
        AccountId, AuthMethod, ForgeKind, NotificationReason, Repository, RepositoryOwner, Subject,
        Url, UserType,
    };

    use super::*;

    fn sample_notification(full_name: &str, kind: ContainerKind) -> Notification {
        Notification {
            id: "1".to_string(),
            account_id: AccountId::generate(
                &ForgeKind::GitHub,
                "github.com",
                "1",
                AuthMethod::PersonalAccessToken,
            ),
            forge: ForgeKind::GitHub,
            unread: true,
            updated_at: Utc::now(),
            reason: NotificationReason::Mention,
            subject: Subject::base("Test", SubjectType::Issue, None, None),
            repository: Repository {
                name: "repo".to_string(),
                full_name: full_name.to_string(),
                html_url: Url::parse("https://example.com/repo").expect("url"),
                owner: RepositoryOwner {
                    login: "org".to_string(),
                    avatar_url: None,
                    user_type: UserType::Organization,
                },
                kind,
            },
            order: 0,
            forge_metadata: None,
        }
    }

    #[test]
    fn label_dot_rgb_delegates_to_core_wcag_adjustment_and_handles_invalid_hex() {
        let dark_black = label_dot_rgb("#000000", true);
        assert!(dark_black.0 > 0.35 && dark_black.1 > 0.35 && dark_black.2 > 0.35);

        let light_white = label_dot_rgb("#ffffff", false);
        assert!(light_white.0 < 0.60 && light_white.1 < 0.60 && light_white.2 < 0.60);

        let fallback = label_dot_rgb("not-a-color", false);
        assert_eq!(fallback, FALLBACK_LABEL_LIGHT_RGB);
    }

    #[test]
    fn production_container_label_preserves_loopback_and_strips_application_hosts() {
        let gotify = sample_notification("127.0.0.1/Prod Cluster", ContainerKind::Application);
        assert_eq!(notification_container_label(&gotify, false), "Prod Cluster");

        let gotify_remote = sample_notification(
            "gotify.example.com/Prod Cluster",
            ContainerKind::Application,
        );
        assert_eq!(
            notification_container_label(&gotify_remote, false),
            "Prod Cluster"
        );

        // Production mode MUST NOT strip loopback hostnames on non-Application containers!
        let local_repo = sample_notification("localhost/Ops Alerts", ContainerKind::Repository);
        assert_eq!(
            notification_container_label(&local_repo, false),
            "localhost/Ops Alerts"
        );
        assert_eq!(
            container_display_label("127.0.0.1:8080/org", Some(ContainerKind::Project), false),
            "127.0.0.1:8080/org"
        );
        assert_eq!(
            container_display_label("forgecue/forgecue", Some(ContainerKind::Repository), false),
            "forgecue/forgecue"
        );
    }

    #[cfg(feature = "screenshot-demo")]
    #[test]
    fn demo_mode_strips_loopback_prefix_only_when_active() {
        let local_repo = sample_notification("localhost/Ops Alerts", ContainerKind::Repository);
        assert_eq!(
            notification_container_label(&local_repo, true),
            "Ops Alerts"
        );
        assert_eq!(
            notification_container_label(&local_repo, false),
            "localhost/Ops Alerts"
        );
        assert_eq!(
            container_display_label("127.0.0.1:8080/org", Some(ContainerKind::Project), true),
            "org"
        );
    }
}
