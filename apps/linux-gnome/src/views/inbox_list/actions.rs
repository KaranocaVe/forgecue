//! Context popover menus and styled popover action buttons for the Inbox list pane.

use forgecue::{AccountId, DoneSemantics, Notification};
use gtk4::gdk;
use gtk4::prelude::*;

use crate::i18n::{self, tr};
use crate::state::AppController;
use crate::views::confirm_destructive_delete;

pub(super) fn present_context_popover(
    anchor: &impl IsA<gtk4::Widget>,
    popover: &gtk4::Popover,
    x: f64,
    y: f64,
) {
    popover.set_parent(anchor);
    popover.set_has_arrow(false);
    popover.set_halign(gtk4::Align::Start);
    popover.set_pointing_to(Some(&gdk::Rectangle::new(x as i32, y as i32, 1, 1)));
    popover.connect_closed(gtk4::Popover::unparent);
    popover.popup();
}

pub(super) fn build_group_context_popover(
    unread_batches: Vec<(AccountId, Vec<String>)>,
    safe_done_batches: Vec<(AccountId, Vec<String>)>,
    controller: AppController,
) -> gtk4::Popover {
    let popover = gtk4::Popover::new();
    let vbox = gtk4::Box::new(gtk4::Orientation::Vertical, 2);
    vbox.set_margin_top(6);
    vbox.set_margin_bottom(6);
    vbox.set_margin_start(6);
    vbox.set_margin_end(6);

    if !unread_batches.is_empty() {
        let btn = make_popover_action_button("fc-check-symbolic", tr("Mark Group as Read"));
        let ctrl = controller.clone();
        let pop_weak = popover.downgrade();
        btn.connect_clicked(move |_| {
            if let Some(pop) = pop_weak.upgrade() {
                pop.popdown();
            }
            ctrl.mark_batch(unread_batches.clone(), false);
        });
        vbox.append(&btn);
    }

    if !safe_done_batches.is_empty() {
        let btn = make_popover_action_button("fc-done-symbolic", tr("Mark Group as Done"));
        let ctrl = controller;
        let pop_weak = popover.downgrade();
        btn.connect_clicked(move |_| {
            if let Some(pop) = pop_weak.upgrade() {
                pop.popdown();
            }
            ctrl.mark_batch(safe_done_batches.clone(), true);
        });
        vbox.append(&btn);
    }

    popover.set_child(Some(&vbox));
    popover
}

pub(super) fn build_row_context_popover(
    notif: &Notification,
    controller: &AppController,
    anchor_widget: &gtk4::Widget,
) -> gtk4::Popover {
    let popover = gtk4::Popover::new();
    let vbox = gtk4::Box::new(gtk4::Orientation::Vertical, 2);
    vbox.set_margin_top(6);
    vbox.set_margin_bottom(6);
    vbox.set_margin_start(6);
    vbox.set_margin_end(6);

    let caps = controller.capabilities_for(&notif.account_id);
    let mut has_triage_actions = false;

    if notif.unread {
        let btn = make_popover_action_button("fc-check-symbolic", tr("Mark as Read"));
        btn.set_tooltip_text(Some(i18n::mark_read_tooltip(caps.read_state_ownership)));
        let ctrl = controller.clone();
        let aid = notif.account_id.clone();
        let nid = notif.id.clone();
        let pop_weak = popover.downgrade();
        btn.connect_clicked(move |_| {
            if let Some(pop) = pop_weak.upgrade() {
                pop.popdown();
            }
            ctrl.mark_as_read(aid.clone(), vec![nid.clone()]);
        });
        vbox.append(&btn);
        has_triage_actions = true;
    }

    if let Some(done_label) = i18n::done_action_label(caps.done_semantics) {
        let is_destructive = caps.is_destructive_done();
        let icon = if is_destructive {
            "fc-trash-symbolic"
        } else {
            "fc-done-symbolic"
        };
        let label = if is_destructive {
            tr("Delete Message…")
        } else {
            done_label
        };
        let btn = make_popover_action_button_styled(icon, label, is_destructive);
        let ctrl = controller.clone();
        let aid = notif.account_id.clone();
        let nid = notif.id.clone();
        let title = notif.subject.title.clone();
        let semantics = caps.done_semantics;
        let pop_weak = popover.downgrade();
        let anchor_weak = anchor_widget.downgrade();
        btn.connect_clicked(move |_| {
            if let Some(pop) = pop_weak.upgrade() {
                pop.popdown();
            }
            if is_destructive {
                if let Some(anchor) = anchor_weak.upgrade() {
                    confirm_destructive_delete(
                        &anchor,
                        ctrl.clone(),
                        aid.clone(),
                        nid.clone(),
                        &title,
                    );
                }
            } else {
                let ok_msg = if semantics == DoneSemantics::LocalDismiss {
                    tr("Notification dismissed")
                } else {
                    tr("Marked as done")
                };
                ctrl.mark_as_done(aid.clone(), vec![nid.clone()], ok_msg);
            }
        });
        vbox.append(&btn);
        has_triage_actions = true;
    }

    if caps.remote_resolve {
        let btn = make_popover_action_button("fc-resolve-symbolic", tr("Resolve"));
        let ctrl = controller.clone();
        let aid = notif.account_id.clone();
        let nid = notif.id.clone();
        let pop_weak = popover.downgrade();
        btn.connect_clicked(move |_| {
            if let Some(pop) = pop_weak.upgrade() {
                pop.popdown();
            }
            ctrl.resolve_notifications(aid.clone(), vec![nid.clone()]);
        });
        vbox.append(&btn);
        has_triage_actions = true;
    }

    if has_triage_actions {
        vbox.append(&gtk4::Separator::new(gtk4::Orientation::Horizontal));
    }

    let open_btn = make_popover_action_button("fc-external-symbolic", tr("Open in Browser"));
    {
        let ctrl = controller.clone();
        let aid = notif.account_id.clone();
        let nid = notif.id.clone();
        let pop_weak = popover.downgrade();
        open_btn.connect_clicked(move |_| {
            if let Some(pop) = pop_weak.upgrade() {
                pop.popdown();
            }
            ctrl.open_notification(aid.clone(), nid.clone());
        });
    }
    vbox.append(&open_btn);

    let copy_btn = make_popover_action_button("fc-copy-symbolic", tr("Copy Link"));
    {
        let ctrl = controller.clone();
        let aid = notif.account_id.clone();
        let nid = notif.id.clone();
        let pop_weak = popover.downgrade();
        let anchor_weak = anchor_widget.downgrade();
        copy_btn.connect_clicked(move |_| {
            if let Some(pop) = pop_weak.upgrade() {
                pop.popdown();
            }
            if let Some(anchor) = anchor_weak.upgrade() {
                ctrl.copy_link(aid.clone(), nid.clone(), anchor);
            }
        });
    }
    vbox.append(&copy_btn);

    if caps.unsubscribe_thread {
        let unsub_btn = make_popover_action_button("fc-mute-symbolic", tr("Unsubscribe"));
        let ctrl = controller.clone();
        let aid = notif.account_id.clone();
        let nid = notif.id.clone();
        let pop_weak = popover.downgrade();
        unsub_btn.connect_clicked(move |_| {
            if let Some(pop) = pop_weak.upgrade() {
                pop.popdown();
            }
            ctrl.unsubscribe(aid.clone(), nid.clone());
        });
        vbox.append(&unsub_btn);
    }

    popover.set_child(Some(&vbox));
    popover
}

pub(super) fn make_popover_action_button(icon_name: &str, label: &str) -> gtk4::Button {
    make_popover_action_button_styled(icon_name, label, false)
}

pub(super) fn make_popover_action_button_styled(
    icon_name: &str,
    label: &str,
    destructive: bool,
) -> gtk4::Button {
    let (btn, lbl, icon) = make_popover_action_button_parts(icon_name, label);
    if destructive {
        icon.add_css_class("fc-icon-error");
        lbl.add_css_class("error");
        lbl.add_css_class("fc-icon-error");
    }
    btn
}

pub(super) fn make_popover_action_button_with_label(
    icon_name: &str,
    label: &str,
) -> (gtk4::Button, gtk4::Label) {
    let (btn, lbl, _icon) = make_popover_action_button_parts(icon_name, label);
    (btn, lbl)
}

fn make_popover_action_button_parts(
    icon_name: &str,
    label: &str,
) -> (gtk4::Button, gtk4::Label, gtk4::Image) {
    let btn = gtk4::Button::new();
    btn.add_css_class("flat");
    btn.add_css_class("fc-popover-action");
    let hbox = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
    hbox.set_halign(gtk4::Align::Start);
    let icon = gtk4::Image::from_icon_name(icon_name);
    icon.set_pixel_size(15);
    hbox.append(&icon);
    let lbl = gtk4::Label::new(Some(label));
    lbl.set_xalign(0.0);
    hbox.append(&lbl);
    btn.set_child(Some(&hbox));
    (btn, lbl, icon)
}
