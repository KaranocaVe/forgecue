//! Editorial 2-line notification row widget for the virtualized `gtk4::ListView`.

use chrono::Utc;
use forgecue::{DoneSemantics, GroupBy, Notification, NotificationReason, Urgency};
use gtk4::prelude::*;

use crate::i18n::{self, tr};
use crate::icons;
use crate::state::AppController;
use crate::views::{notification_container_label, subject_icon_class};

use super::actions::{build_row_context_popover, present_context_popover};

/// Pill-free editorial 2-line notification row with deduplicated metadata, plain typographic
/// emergency signals (`Urgent`, `CI 5/6`), hover-reveal quick check, and right-click context popover.
pub(super) fn build_notification_row_widget(
    notif: &Notification,
    group_by: GroupBy,
    controller: AppController,
) -> gtk4::Box {
    let now = Utc::now();
    let urgency = notif.effective_urgency();
    let caps = controller.capabilities_for(&notif.account_id);
    let can_quick_action = notif.unread || caps.is_safe_for_auto_done();

    let row_box = gtk4::Box::new(gtk4::Orientation::Horizontal, 10);
    row_box.add_css_class("fc-notif-row");
    if can_quick_action {
        row_box.add_css_class("fc-row-has-quick-action");
    }
    row_box.set_valign(gtk4::Align::Center);

    row_box.append(&build_leading_gutter(notif, urgency));

    let center_col = gtk4::Box::new(gtk4::Orientation::Vertical, 3);
    center_col.set_hexpand(true);
    let (top_line, quick_btn) = build_top_line(notif, &caps, can_quick_action, now, &controller);
    center_col.append(&top_line);
    center_col.append(&build_meta_line(
        notif,
        group_by,
        urgency,
        controller.is_demo_mode(),
    ));
    row_box.append(&center_col);

    if let Some(btn) = quick_btn {
        let motion = gtk4::EventControllerMotion::new();
        let btn_enter = btn.downgrade();
        motion.connect_enter(move |_, _, _| {
            if let Some(b) = btn_enter.upgrade() {
                b.set_can_target(true);
            }
        });
        let btn_leave = btn.downgrade();
        motion.connect_leave(move |_| {
            if let Some(b) = btn_leave.upgrade() {
                b.set_can_target(false);
            }
        });
        row_box.add_controller(motion);
    }

    // Native right-click context popover on the notification row.
    let gesture = gtk4::GestureClick::new();
    gesture.set_button(3);
    let box_weak = row_box.downgrade();
    let notif_owned = notif.clone();
    gesture.connect_released(move |g, _n, x, y| {
        g.set_state(gtk4::EventSequenceState::Claimed);
        let Some(box_ref) = box_weak.upgrade() else {
            return;
        };
        let anchor = box_ref.clone().upcast::<gtk4::Widget>();
        let pop = build_row_context_popover(&notif_owned, &controller, &anchor);
        present_context_popover(&box_ref, &pop, x, y);
    });
    row_box.add_controller(gesture);

    row_box
}

fn build_leading_gutter(notif: &Notification, urgency: Urgency) -> gtk4::Box {
    let left_col = gtk4::Box::new(gtk4::Orientation::Horizontal, 6);
    left_col.set_valign(gtk4::Align::Start);
    left_col.set_margin_top(3);

    let dot = gtk4::Box::new(gtk4::Orientation::Horizontal, 0);
    dot.set_valign(gtk4::Align::Center);
    if notif.unread {
        dot.add_css_class("fc-unread-dot");
    } else {
        dot.add_css_class("fc-unread-dot-spacer");
    }
    left_col.append(&dot);

    let subj_icon = gtk4::Image::from_icon_name(icons::subject_icon(
        notif.subject.subject_type,
        notif.subject.state,
    ));
    subj_icon.set_pixel_size(16);
    if let Some(cls) = subject_icon_class(
        notif.subject.subject_type,
        notif.subject.state,
        notif.subject.checks.map(|c| c.status),
        urgency,
    ) {
        subj_icon.add_css_class(cls);
    } else {
        subj_icon.add_css_class("dimmed");
    }
    left_col.append(&subj_icon);
    left_col
}

fn build_top_line(
    notif: &Notification,
    caps: &forgecue::ForgeCapabilities,
    can_quick_action: bool,
    now: chrono::DateTime<Utc>,
    controller: &AppController,
) -> (gtk4::Box, Option<gtk4::Button>) {
    let top_row = gtk4::Box::new(gtk4::Orientation::Horizontal, 12);
    let title_lbl = gtk4::Label::new(Some(&notif.subject.title));
    title_lbl.set_xalign(0.0);
    title_lbl.set_hexpand(true);
    title_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
    title_lbl.set_lines(2);
    title_lbl.set_wrap(true);
    title_lbl.set_wrap_mode(gtk4::pango::WrapMode::WordChar);
    title_lbl.add_css_class(if notif.unread {
        "fc-title-unread"
    } else {
        "fc-title-read"
    });
    top_row.append(&title_lbl);

    let time_overlay = gtk4::Overlay::new();
    time_overlay.set_valign(gtk4::Align::Start);

    let time_lbl = gtk4::Label::new(Some(&i18n::format_compact_relative_time(
        notif.updated_at,
        now,
    )));
    time_lbl.add_css_class("dimmed");
    time_lbl.add_css_class("caption");
    time_lbl.add_css_class("numeric");
    time_lbl.add_css_class("fc-row-time");
    time_lbl.set_halign(gtk4::Align::End);
    time_lbl.set_valign(gtk4::Align::Center);
    time_lbl.set_width_chars(3);
    time_lbl.set_xalign(1.0);
    time_overlay.set_child(Some(&time_lbl));

    let quick_btn = if can_quick_action {
        let is_mark_read = notif.unread;
        let quick_btn = gtk4::Button::builder()
            .icon_name(if is_mark_read {
                "fc-check-symbolic"
            } else {
                "fc-done-symbolic"
            })
            .tooltip_text(if is_mark_read {
                i18n::mark_read_tooltip(caps.read_state_ownership)
            } else {
                i18n::done_action_label(caps.done_semantics).unwrap_or(tr("Mark as Done"))
            })
            .focusable(false)
            .can_target(false)
            .halign(gtk4::Align::End)
            .valign(gtk4::Align::Center)
            .build();
        quick_btn.add_css_class("flat");
        quick_btn.add_css_class("circular");
        quick_btn.add_css_class("fc-row-quick-action");

        let ctrl = controller.clone();
        let aid = notif.account_id.clone();
        let nid = notif.id.clone();
        let semantics = caps.done_semantics;
        quick_btn.connect_clicked(move |_| {
            if is_mark_read {
                ctrl.mark_as_read(aid.clone(), vec![nid.clone()]);
            } else {
                let ok_msg = if semantics == DoneSemantics::LocalDismiss {
                    tr("Notification dismissed")
                } else {
                    tr("Marked as done")
                };
                ctrl.mark_as_done(aid.clone(), vec![nid.clone()], ok_msg);
            }
        });
        time_overlay.add_overlay(&quick_btn);
        time_overlay.set_measure_overlay(&quick_btn, true);
        Some(quick_btn)
    } else {
        None
    };

    top_row.append(&time_overlay);
    (top_row, quick_btn)
}

fn build_meta_line(
    notif: &Notification,
    group_by: GroupBy,
    urgency: Urgency,
    demo_mode: bool,
) -> gtk4::Box {
    let meta_row = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
    meta_row.set_valign(gtk4::Align::Center);

    let meta_text = format_row_metadata(notif, group_by, demo_mode);
    let meta_lbl = gtk4::Label::new(Some(&meta_text));
    meta_lbl.add_css_class("dimmed");
    meta_lbl.add_css_class("caption");
    meta_lbl.set_xalign(0.0);
    meta_lbl.set_hexpand(true);
    meta_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
    meta_row.append(&meta_lbl);

    if let Some(signal_text) = pick_critical_signal(notif, urgency) {
        let sig_lbl = gtk4::Label::new(Some(&signal_text));
        sig_lbl.add_css_class("caption");
        sig_lbl.add_css_class("numeric");
        sig_lbl.add_css_class("fc-signal-error");
        sig_lbl.set_valign(gtk4::Align::Center);
        meta_row.append(&sig_lbl);
    }

    meta_row
}

/// Format Line-2 subtitle metadata using Core's `Notification::display_actor_label()` and
/// `Notification::display_container_name()`.
fn format_row_metadata(notif: &Notification, group_by: GroupBy, demo_mode: bool) -> String {
    let ident = notif.subject.identifier(&notif.forge);
    let routine_reason = match notif.reason {
        NotificationReason::ReviewRequested
        | NotificationReason::ApprovalRequested
        | NotificationReason::AttentionRequested
        | NotificationReason::Mention
        | NotificationReason::TeamMention
        | NotificationReason::Assign => Some(i18n::reason_label(notif.reason)),
        _ => None,
    };

    if group_by == GroupBy::Repository {
        let mut parts: Vec<String> = Vec::with_capacity(3);
        if let Some(id) = ident {
            parts.push(id);
        }
        if let Some(actor_label) = notif.display_actor_label() {
            parts.push(actor_label);
        }
        if let Some(reason) = routine_reason {
            parts.push(reason.to_string());
        }
        if !parts.is_empty() {
            return parts.join(" · ");
        }
        return i18n::forge_label(&notif.forge).to_string();
    }

    let container = notification_container_label(notif, demo_mode);
    let mut parts: Vec<String> = Vec::with_capacity(3);
    parts.push(container);
    if let Some(id) = ident {
        parts.push(id);
    }
    if let Some(reason) = routine_reason {
        parts.push(reason.to_string());
    }
    parts.join(" · ")
}

/// Emit a plain `--error-color` trailing text signal ONLY for genuine emergencies (`Urgent` or
/// failing CI checks). Zero pill capsules on inbox rows.
fn pick_critical_signal(notif: &Notification, urgency: Urgency) -> Option<String> {
    if urgency == Urgency::Urgent {
        return Some(i18n::urgency_label(Urgency::Urgent).to_string());
    }
    if let Some(checks) = notif.subject.checks
        && checks.failed > 0
    {
        return Some(format!("CI {}/{}", checks.passed, checks.total));
    }
    None
}
