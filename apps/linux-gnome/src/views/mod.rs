//! Native GNOME / Libadwaita views for ForgeCue.

pub mod add_account;
pub mod detail_view;
pub mod inbox_list;
pub mod preferences;
pub mod sidebar;

use forgecue::{AccountId, CheckStatus, ContainerKind, SubjectState, SubjectType, Urgency};
use gtk4::gio;
use gtk4::prelude::*;
use libadwaita as adw;
use libadwaita::prelude::*;

use crate::i18n::tr;
use crate::state::AppController;
use crate::style;

/// Present a native Libadwaita destructive confirmation `adw::AlertDialog` before
/// permanently deleting a remote Gotify message. Cancel is strictly the default & close response.
pub fn confirm_destructive_delete(
    parent: &impl IsA<gtk4::Widget>,
    controller: AppController,
    account_id: AccountId,
    notification_id: String,
    title: &str,
) {
    let heading = tr("Delete Message on Server?", "永久删除服务器上的消息？");
    let body = format!(
        "{}\n\n“{}”",
        tr(
            "Gotify does not have a non-destructive archive. Deleting this notification permanently removes the message from your Gotify server.",
            "Gotify 不支持非破坏性归档。删除此通知将从 Gotify 服务器永久移除该消息。"
        ),
        title
    );

    let dialog = adw::AlertDialog::new(Some(heading), Some(&body));
    dialog.add_responses(&[
        ("cancel", tr("Cancel", "取消")),
        ("delete", tr("Delete Permanently", "永久删除")),
    ]);
    dialog.set_response_appearance("delete", adw::ResponseAppearance::Destructive);
    dialog.set_default_response(Some("cancel"));
    dialog.set_close_response("cancel");

    dialog.choose(Some(parent), gio::Cancellable::NONE, move |response| {
        if response == "delete" {
            controller.mark_as_done(
                account_id.clone(),
                vec![notification_id.clone()],
                tr("Deleted remote message", "已删除远端消息"),
            );
        }
    });
}

/// Build a pill-free typographic semantic status indicator (`● Open`, `● Urgent`).
pub fn make_status_indicator(text: &str, dot_class: &str, text_class: &str) -> gtk4::Box {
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
pub fn state_semantic_classes(state: SubjectState) -> (&'static str, &'static str) {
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

/// Build a forge label chip with a crisp 7×7 color dot drawn from the upstream label hex color,
/// keeping foreground/background text strictly Adwaita-semantic in both Light and Dark themes.
pub fn make_colored_label_chip(name: &str, hex_color: &str) -> gtk4::Box {
    let chip = gtk4::Box::new(gtk4::Orientation::Horizontal, 6);
    chip.add_css_class("fc-label-chip");
    chip.set_valign(gtk4::Align::Center);

    let (r, g, b) = style::parse_label_hex_rgb(hex_color);
    let dot = gtk4::DrawingArea::new();
    dot.set_content_width(7);
    dot.set_content_height(7);
    dot.set_valign(gtk4::Align::Center);
    dot.set_draw_func(move |_area, cr, width, height| {
        let cx = f64::from(width) / 2.0;
        let cy = f64::from(height) / 2.0;
        let radius = (f64::from(width.min(height)) / 2.0).max(2.0);
        cr.arc(cx, cy, radius, 0.0, std::f64::consts::TAU);
        cr.set_source_rgb(r, g, b);
        let _ = cr.fill();
    });

    let lbl = gtk4::Label::new(Some(name));
    lbl.set_valign(gtk4::Align::Center);
    chip.append(&dot);
    chip.append(&lbl);
    chip
}

/// Restrained semantic CSS icon class: keeps routine items monochrome while tinting
/// high-signal states (urgent/failure, open/merged PRs, pending checks).
pub fn subject_icon_class(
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

/// Clean a container display label by hiding loopback hosts (`127.0.0.1/`, `localhost/`, `[::1]/`)
/// and host prefixes on push applications (`ContainerKind::Application`, e.g. Gotify `Prod Cluster`).
pub fn clean_container_label(raw: &str, kind: Option<ContainerKind>) -> &str {
    let trimmed = raw.trim();
    if let Some((prefix, rest)) = trimmed.split_once('/')
        && !rest.is_empty()
    {
        let host = prefix.split(':').next().unwrap_or(prefix);
        let is_loopback = prefix.starts_with("[::1]")
            || host.eq_ignore_ascii_case("localhost")
            || host == "127.0.0.1";
        if is_loopback || kind == Some(ContainerKind::Application) {
            return rest;
        }
    }
    trimmed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clean_container_label_strips_loopback_and_push_app_hosts() {
        assert_eq!(
            clean_container_label("127.0.0.1/Prod Cluster", Some(ContainerKind::Application)),
            "Prod Cluster"
        );
        assert_eq!(
            clean_container_label("127.0.0.1:8080/Prod Cluster", None),
            "Prod Cluster"
        );
        assert_eq!(
            clean_container_label("localhost/Ops Alerts", None),
            "Ops Alerts"
        );
        assert_eq!(
            clean_container_label(
                "gotify.example.com/Prod Cluster",
                Some(ContainerKind::Application)
            ),
            "Prod Cluster"
        );
        assert_eq!(
            clean_container_label("forgecue/forgecue", Some(ContainerKind::Repository)),
            "forgecue/forgecue"
        );
        assert_eq!(
            clean_container_label("forgecue-cloud/sync-api", Some(ContainerKind::Project)),
            "forgecue-cloud/sync-api"
        );
    }
}
