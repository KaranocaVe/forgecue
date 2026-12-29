//! Native GNOME / Libadwaita views for ForgeCue.

pub(crate) mod add_account;
pub(crate) mod detail_view;
pub(crate) mod inbox_list;
pub(crate) mod preferences;
pub(crate) mod sidebar;

use forgecue::{
    AccountId, CheckStatus, ContainerKind, Notification, SubjectState, SubjectType, Urgency,
};
use gtk4::gio;
use gtk4::prelude::*;
use libadwaita as adw;
use libadwaita::prelude::*;

use crate::i18n::{tr, tr_fmt};
use crate::state::AppController;
use crate::style;

/// Present a native Libadwaita destructive confirmation `adw::AlertDialog` before
/// permanently deleting a remote Gotify message. Cancel is strictly the default & close response.
pub(crate) fn confirm_destructive_delete(
    parent: &impl IsA<gtk4::Widget>,
    controller: AppController,
    account_id: AccountId,
    notification_id: String,
    title: &str,
) {
    let heading = tr("Delete Message on Server?");
    let body = tr_fmt(
        tr(
            "Gotify does not have a non-destructive archive. Deleting this notification permanently removes the message from your Gotify server.\n\n“{title}”",
        ),
        &[("title", title)],
    );

    let dialog = adw::AlertDialog::new(Some(heading), Some(&body));
    dialog.add_responses(&[
        ("cancel", tr("Cancel")),
        ("delete", tr("Delete Permanently")),
    ]);
    dialog.set_response_appearance("delete", adw::ResponseAppearance::Destructive);
    dialog.set_default_response(Some("cancel"));
    dialog.set_close_response("cancel");

    dialog.choose(Some(parent), gio::Cancellable::NONE, move |response| {
        if response == "delete" {
            controller.mark_as_done(
                account_id.clone(),
                vec![notification_id.clone()],
                tr("Deleted remote message"),
            );
        }
    });
}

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

/// Semantic `(dot_css_class, text_css_class)` pair for a `SubjectState` (zero pill box).
pub(crate) fn state_semantic_classes(state: SubjectState) -> (&'static str, &'static str) {
    match state {
        SubjectState::Open | SubjectState::Reopened | SubjectState::Success => {
            ("fc-status-dot-success", "fc-icon-success")
        }
        SubjectState::Merged
        | SubjectState::Completed
        | SubjectState::Resolved
        | SubjectState::Answered
        | SubjectState::MergeQueue => ("fc-status-dot-accent", "fc-icon-accent"),
        SubjectState::Failure
        | SubjectState::TimedOut
        | SubjectState::ActionRequired
        | SubjectState::Closed => ("fc-status-dot-error", "fc-icon-error"),
        SubjectState::Draft
        | SubjectState::Pending
        | SubjectState::InProgress
        | SubjectState::Queued
        | SubjectState::Waiting => ("fc-status-dot-warning", "fc-icon-warning"),
        _ => ("fc-status-dot-muted", "dimmed"),
    }
}

/// Guard extreme label dot luminance so `#000000` in Dark Mode and `#ffffff` in Light Mode
/// stay visibly distinct alongside their adaptive stroke border.
pub(crate) fn guard_label_dot_luminance(rgb: (f64, f64, f64), is_dark: bool) -> (f64, f64, f64) {
    let (r, g, b) = rgb;
    let luma = 0.2126 * r + 0.7152 * g + 0.0722 * b;
    if is_dark && luma < 0.14 {
        let lift = 0.14 - luma;
        (
            (r + lift).min(1.0),
            (g + lift).min(1.0),
            (b + lift).min(1.0),
        )
    } else if !is_dark && luma > 0.90 {
        let drop = luma - 0.90;
        (
            (r - drop).max(0.0),
            (g - drop).max(0.0),
            (b - drop).max(0.0),
        )
    } else {
        (r, g, b)
    }
}

/// Build a forge label chip with a crisp 8×8 color dot drawn from the upstream label hex color,
/// keeping foreground/background text strictly Adwaita-semantic in both Light and Dark themes.
pub(crate) fn make_colored_label_chip(name: &str, hex_color: &str) -> gtk4::Box {
    let chip = gtk4::Box::new(gtk4::Orientation::Horizontal, 6);
    chip.add_css_class("fc-label-chip");
    chip.set_valign(gtk4::Align::Center);

    let rgb = style::parse_label_hex_rgb(hex_color);
    let dot = gtk4::DrawingArea::new();
    dot.set_content_width(8);
    dot.set_content_height(8);
    dot.set_valign(gtk4::Align::Center);
    dot.set_draw_func(move |_area, cr, width, height| {
        let cx = f64::from(width) / 2.0;
        let cy = f64::from(height) / 2.0;
        let radius = (f64::from(width.min(height)) / 2.0 - 0.5).max(2.0);
        let is_dark = adw::StyleManager::default().is_dark();
        let (r, g, b) = guard_label_dot_luminance(rgb, is_dark);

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

/// Restrained semantic CSS icon class: keeps routine items monochrome while tinting
/// high-signal states (urgent/failure, open/merged PRs, pending checks).
pub(crate) fn subject_icon_class(
    subject_type: SubjectType,
    state: Option<SubjectState>,
    checks: Option<CheckStatus>,
    urgency: Urgency,
) -> Option<&'static str> {
    if urgency == Urgency::Urgent
        || matches!(
            state,
            Some(SubjectState::Failure | SubjectState::TimedOut | SubjectState::ActionRequired)
        )
        || checks == Some(CheckStatus::Failure)
    {
        return Some("fc-icon-error");
    }

    if subject_type == SubjectType::PullRequest {
        return match state {
            Some(SubjectState::Open | SubjectState::Reopened) => Some("fc-icon-success"),
            Some(SubjectState::Merged) => Some("fc-icon-accent"),
            Some(SubjectState::Closed) => Some("fc-icon-error"),
            Some(SubjectState::Draft) => Some("fc-icon-warning"),
            _ => None,
        };
    }

    if matches!(
        state,
        Some(SubjectState::Pending | SubjectState::InProgress | SubjectState::Queued)
    ) || checks == Some(CheckStatus::Pending)
        || urgency == Urgency::High
    {
        return Some("fc-icon-warning");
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

/// Apply demo-only loopback hostname cleanup (`127.0.0.1/`, `localhost/`, `[::1]/`) strictly when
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
    {
        let host = prefix.split(':').next().unwrap_or(prefix);
        let is_loopback = prefix.starts_with("[::1]")
            || host.eq_ignore_ascii_case("localhost")
            || host == "127.0.0.1";
        if is_loopback {
            return rest;
        }
    }
    trimmed
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used)]

    use chrono::Utc;
    use forgecue::{
        AuthMethod, ForgeKind, NotificationReason, Repository, RepositoryOwner, Subject, Url,
        UserType,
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
    fn label_dot_luminance_guard_protects_extremes_and_preserves_midtones() {
        let dark_black = guard_label_dot_luminance((0.0, 0.0, 0.0), true);
        assert!(dark_black.0 >= 0.13 && dark_black.1 >= 0.13 && dark_black.2 >= 0.13);

        let light_white = guard_label_dot_luminance((1.0, 1.0, 1.0), false);
        assert!(light_white.0 <= 0.91 && light_white.1 <= 0.91 && light_white.2 <= 0.91);

        let mid_blue = (0.21, 0.52, 0.89);
        assert_eq!(guard_label_dot_luminance(mid_blue, true), mid_blue);
        assert_eq!(guard_label_dot_luminance(mid_blue, false), mid_blue);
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
    }
}
