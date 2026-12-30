//! Reusable editorial 2-line notification row template for the virtualized `gtk4::ListView`.
//!
//! Built once inside `SignalListItemFactory::connect_setup` (with `EventControllerMotion` and
//! `GestureClick` wired once against a shared bound-item slot) and rebound strictly in-place
//! during `connect_bind` / live relative-time ticks.

use std::cell::RefCell;
use std::rc::Rc;

use chrono::{DateTime, Utc};
use forgecue::{GroupBy, Notification, NotificationReason, Urgency};
use gtk4::prelude::*;

use crate::i18n::{self, tr};
use crate::icons;
use crate::model::{InboxItemObject, InboxRow};
use crate::state::AppController;
use crate::views::action_dispatcher::NotificationActionDispatcher;
use crate::views::{notification_container_label, subject_icon_class};

use super::actions::{build_row_context_popover, present_context_popover};

/// Recycled widget tree for a single notification row inside `GtkListView`.
pub(super) struct NotificationRowTemplate {
    pub(super) root: gtk4::Box,
    unread_dot: gtk4::Box,
    subj_icon: gtk4::Image,
    title_lbl: gtk4::Label,
    time_lbl: gtk4::Label,
    quick_btn: gtk4::Button,
    meta_lbl: gtk4::Label,
    sig_lbl: gtk4::Label,
}

impl NotificationRowTemplate {
    /// Construct the row widget tree and wire hover, click, and context-menu controllers once.
    pub(super) fn new(
        controller: AppController,
        bound_item: Rc<RefCell<Option<InboxItemObject>>>,
    ) -> Self {
        let root = gtk4::Box::new(gtk4::Orientation::Horizontal, 10);
        root.add_css_class("fc-notif-row");
        root.set_valign(gtk4::Align::Center);

        let (left_col, unread_dot, subj_icon) = build_leading_gutter_template();
        root.append(&left_col);

        let center_col = gtk4::Box::new(gtk4::Orientation::Vertical, 3);
        center_col.set_hexpand(true);
        let (top_row, title_lbl, time_lbl, quick_btn) = build_top_line_template();
        let (meta_row, meta_lbl, sig_lbl) = build_meta_line_template();
        center_col.append(&top_row);
        center_col.append(&meta_row);
        root.append(&center_col);

        wire_row_controllers(&root, &quick_btn, controller, bound_item);

        Self {
            root,
            unread_dot,
            subj_icon,
            title_lbl,
            time_lbl,
            quick_btn,
            meta_lbl,
            sig_lbl,
        }
    }

    /// Rebind labels, icons, CSS classes, tooltips, and sensitivity in place for `notif`.
    pub(super) fn bind(
        &self,
        notif: &Notification,
        group_by: GroupBy,
        now: DateTime<Utc>,
        controller: &AppController,
    ) {
        let urgency = notif.effective_urgency_with_providers(controller.providers_map());
        let (caps, elig) = NotificationActionDispatcher::eligibility(controller, notif);
        let in_flight = NotificationActionDispatcher::is_in_flight(controller, notif);
        let can_quick_action = NotificationActionDispatcher::can_row_quick_action(elig);

        update_row_root_state(&self.root, can_quick_action, in_flight);

        self.unread_dot.set_css_classes(if notif.unread {
            &["fc-unread-dot"]
        } else {
            &["fc-unread-dot-spacer"]
        });

        self.subj_icon.set_icon_name(Some(icons::subject_icon(
            notif.subject.subject_type,
            notif.subject.state,
        )));
        let icon_cls = subject_icon_class(
            notif.subject.subject_type,
            notif.subject.state,
            notif.subject.checks.map(|c| c.status),
            urgency,
        )
        .unwrap_or("dimmed");
        self.subj_icon.set_css_classes(&[icon_cls]);

        self.title_lbl.set_text(&notif.subject.title);
        self.title_lbl.set_css_classes(if notif.unread {
            &["fc-title-unread"]
        } else {
            &["fc-title-read"]
        });

        self.time_lbl
            .set_text(&i18n::format_compact_relative_time(notif.updated_at, now));

        update_quick_action_button(
            &self.root,
            &self.quick_btn,
            can_quick_action,
            elig,
            &caps,
            in_flight,
        );

        let meta_text = format_row_metadata(notif, group_by, controller.is_demo_mode());
        self.meta_lbl.set_text(&meta_text);

        if let Some(signal_text) = pick_critical_signal(notif, urgency) {
            self.sig_lbl.set_text(&signal_text);
            self.sig_lbl.set_visible(true);
        } else {
            self.sig_lbl.set_text("");
            self.sig_lbl.set_visible(false);
        }
    }

    /// Clear transient hover targetability when recycled out of the viewport.
    pub(super) fn unbind(&self) {
        self.quick_btn.set_can_target(false);
    }
}

fn build_leading_gutter_template() -> (gtk4::Box, gtk4::Box, gtk4::Image) {
    let left_col = gtk4::Box::new(gtk4::Orientation::Horizontal, 6);
    left_col.set_valign(gtk4::Align::Start);
    left_col.set_margin_top(3);

    let unread_dot = gtk4::Box::new(gtk4::Orientation::Horizontal, 0);
    unread_dot.set_valign(gtk4::Align::Center);
    unread_dot.add_css_class("fc-unread-dot-spacer");
    left_col.append(&unread_dot);

    let subj_icon = gtk4::Image::new();
    subj_icon.set_pixel_size(16);
    subj_icon.add_css_class("dimmed");
    left_col.append(&subj_icon);

    (left_col, unread_dot, subj_icon)
}

fn build_top_line_template() -> (gtk4::Box, gtk4::Label, gtk4::Label, gtk4::Button) {
    let top_row = gtk4::Box::new(gtk4::Orientation::Horizontal, 12);

    let title_lbl = gtk4::Label::new(None);
    title_lbl.set_xalign(0.0);
    title_lbl.set_hexpand(true);
    title_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
    title_lbl.set_lines(2);
    title_lbl.set_wrap(true);
    title_lbl.set_wrap_mode(gtk4::pango::WrapMode::WordChar);
    top_row.append(&title_lbl);

    let time_overlay = gtk4::Overlay::new();
    time_overlay.set_valign(gtk4::Align::Start);

    let time_lbl = gtk4::Label::new(None);
    time_lbl.add_css_class("dimmed");
    time_lbl.add_css_class("caption");
    time_lbl.add_css_class("numeric");
    time_lbl.add_css_class("fc-row-time");
    time_lbl.set_halign(gtk4::Align::End);
    time_lbl.set_valign(gtk4::Align::Center);
    time_lbl.set_width_chars(3);
    time_lbl.set_xalign(1.0);
    time_overlay.set_child(Some(&time_lbl));

    let quick_btn = gtk4::Button::builder()
        .icon_name("fc-check-symbolic")
        .focusable(false)
        .can_target(false)
        .visible(false)
        .halign(gtk4::Align::End)
        .valign(gtk4::Align::Center)
        .build();
    quick_btn.add_css_class("flat");
    quick_btn.add_css_class("circular");
    quick_btn.add_css_class("fc-row-quick-action");
    time_overlay.add_overlay(&quick_btn);
    time_overlay.set_measure_overlay(&quick_btn, true);

    top_row.append(&time_overlay);
    (top_row, title_lbl, time_lbl, quick_btn)
}

fn build_meta_line_template() -> (gtk4::Box, gtk4::Label, gtk4::Label) {
    let meta_row = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
    meta_row.set_valign(gtk4::Align::Center);

    let meta_lbl = gtk4::Label::new(None);
    meta_lbl.add_css_class("dimmed");
    meta_lbl.add_css_class("caption");
    meta_lbl.set_xalign(0.0);
    meta_lbl.set_hexpand(true);
    meta_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
    meta_row.append(&meta_lbl);

    let sig_lbl = gtk4::Label::new(None);
    sig_lbl.add_css_class("caption");
    sig_lbl.add_css_class("numeric");
    sig_lbl.add_css_class("fc-signal-error");
    sig_lbl.set_valign(gtk4::Align::Center);
    sig_lbl.set_visible(false);
    meta_row.append(&sig_lbl);

    (meta_row, meta_lbl, sig_lbl)
}

fn wire_row_controllers(
    root: &gtk4::Box,
    quick_btn: &gtk4::Button,
    controller: AppController,
    bound_item: Rc<RefCell<Option<InboxItemObject>>>,
) {
    {
        let ctrl = controller.clone();
        let bound_click = Rc::clone(&bound_item);
        quick_btn.connect_clicked(move |_| {
            let maybe_notif = extract_bound_notification(&bound_click);
            if let Some(notif) = maybe_notif {
                NotificationActionDispatcher::row_quick_action(&ctrl, &notif);
            }
        });
    }

    let motion = gtk4::EventControllerMotion::new();
    {
        let btn_enter = quick_btn.downgrade();
        motion.connect_enter(move |_, _, _| {
            if let Some(btn) = btn_enter.upgrade()
                && btn.is_visible()
                && btn.is_sensitive()
            {
                btn.set_can_target(true);
            }
        });
        let btn_leave = quick_btn.downgrade();
        motion.connect_leave(move |_| {
            if let Some(btn) = btn_leave.upgrade() {
                btn.set_can_target(false);
            }
        });
    }
    root.add_controller(motion);

    let gesture = gtk4::GestureClick::new();
    gesture.set_button(3);
    let box_weak = root.downgrade();
    gesture.connect_released(move |g, _n, x, y| {
        let Some(notif) = extract_bound_notification(&bound_item) else {
            return;
        };
        g.set_state(gtk4::EventSequenceState::Claimed);
        let Some(box_ref) = box_weak.upgrade() else {
            return;
        };
        let anchor = box_ref.clone().upcast::<gtk4::Widget>();
        let pop = build_row_context_popover(&notif, &controller, &anchor);
        present_context_popover(&box_ref, &pop, x, y);
    });
    root.add_controller(gesture);
}

fn extract_bound_notification(
    bound_item: &RefCell<Option<InboxItemObject>>,
) -> Option<Notification> {
    let item = bound_item.borrow().clone()?;
    item.with_row(|row| match row {
        InboxRow::Item(notif) => Some((**notif).clone()),
        InboxRow::GroupHeader(_) => None,
    })
    .flatten()
}

fn update_row_root_state(root: &gtk4::Box, can_quick_action: bool, in_flight: bool) {
    if can_quick_action && !in_flight {
        root.add_css_class("fc-row-has-quick-action");
    } else {
        root.remove_css_class("fc-row-has-quick-action");
    }
    if in_flight {
        root.add_css_class("fc-row-in-flight");
    } else {
        root.remove_css_class("fc-row-in-flight");
    }
    root.set_sensitive(!in_flight);
}

fn update_quick_action_button(
    root: &gtk4::Box,
    quick_btn: &gtk4::Button,
    can_quick_action: bool,
    elig: forgecue::ActionEligibility,
    caps: &forgecue::ForgeCapabilities,
    in_flight: bool,
) {
    if !can_quick_action {
        quick_btn.set_visible(false);
        quick_btn.set_can_target(false);
        return;
    }

    if elig.can_mark_read {
        quick_btn.set_icon_name("fc-check-symbolic");
        quick_btn.set_tooltip_text(Some(i18n::mark_read_tooltip(caps.read_state_ownership)));
    } else {
        quick_btn.set_icon_name("fc-done-symbolic");
        quick_btn.set_tooltip_text(Some(
            i18n::done_action_label(elig.done_semantics).unwrap_or(tr("Mark as Done")),
        ));
    }
    quick_btn.set_visible(true);
    quick_btn.set_sensitive(!in_flight);
    let hovering = !in_flight && root.state_flags().contains(gtk4::StateFlags::PRELIGHT);
    quick_btn.set_can_target(hovering);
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
