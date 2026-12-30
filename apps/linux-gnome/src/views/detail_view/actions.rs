//! HeaderBar action buttons & overflow popover menu for the Detail reader pane.

use forgecue::{DoneSemantics, ForgeCapabilities, Notification};
use gtk4::prelude::*;

use crate::i18n::{self, tr};
use crate::state::AppController;
use crate::views::confirm_destructive_delete;

/// Populate at most 3 calm flat monochrome icon-only buttons in the Detail `adw::HeaderBar`.
pub(super) fn populate_header_actions(
    act_box: &gtk4::Box,
    notif: &Notification,
    caps: &ForgeCapabilities,
    controller: &AppController,
) {
    if notif.unread {
        append_mark_read_button(act_box, notif, caps, controller);
    }

    if caps.is_safe_for_auto_done()
        && let Some(done_label) = i18n::done_action_label(caps.done_semantics)
    {
        append_safe_done_button(act_box, notif, caps.done_semantics, done_label, controller);
    }

    append_overflow_menu_button(act_box, notif, caps, controller);
}

fn append_mark_read_button(
    act_box: &gtk4::Box,
    notif: &Notification,
    caps: &ForgeCapabilities,
    controller: &AppController,
) {
    let read_btn = gtk4::Button::builder()
        .icon_name("fc-check-symbolic")
        .tooltip_text(i18n::mark_read_tooltip(caps.read_state_ownership))
        .build();
    read_btn.add_css_class("flat");
    let ctrl = controller.clone();
    let aid = notif.account_id.clone();
    let nid = notif.id.clone();
    read_btn.connect_clicked(move |_| {
        ctrl.mark_as_read(aid.clone(), vec![nid.clone()]);
    });
    act_box.append(&read_btn);
}

fn append_safe_done_button(
    act_box: &gtk4::Box,
    notif: &Notification,
    semantics: DoneSemantics,
    done_label: &str,
    controller: &AppController,
) {
    let done_btn = gtk4::Button::builder()
        .icon_name("fc-done-symbolic")
        .tooltip_text(done_label)
        .build();
    done_btn.add_css_class("flat");
    let ctrl = controller.clone();
    let aid = notif.account_id.clone();
    let nid = notif.id.clone();
    done_btn.connect_clicked(move |_| {
        let ok_msg = if semantics == DoneSemantics::LocalDismiss {
            tr("Notification dismissed")
        } else {
            tr("Marked as done")
        };
        ctrl.mark_as_done(aid.clone(), vec![nid.clone()], ok_msg);
    });
    act_box.append(&done_btn);
}

fn append_overflow_menu_button(
    act_box: &gtk4::Box,
    notif: &Notification,
    caps: &ForgeCapabilities,
    controller: &AppController,
) {
    let overflow_btn = gtk4::MenuButton::builder()
        .icon_name("fc-more-symbolic")
        .tooltip_text(tr("More Actions"))
        .build();
    overflow_btn.add_css_class("flat");

    let popover = gtk4::Popover::new();
    let pbox = gtk4::Box::new(gtk4::Orientation::Vertical, 2);
    pbox.set_margin_top(6);
    pbox.set_margin_bottom(6);
    pbox.set_margin_start(6);
    pbox.set_margin_end(6);

    let open_item = make_menu_button("fc-external-symbolic", tr("Open in Browser"));
    {
        let ctrl = controller.clone();
        let aid = notif.account_id.clone();
        let nid = notif.id.clone();
        let pop_weak = popover.downgrade();
        open_item.connect_clicked(move |_| {
            if let Some(pop) = pop_weak.upgrade() {
                pop.popdown();
            }
            ctrl.open_notification(aid.clone(), nid.clone());
        });
    }
    pbox.append(&open_item);

    let copy_item = make_menu_button("fc-copy-symbolic", tr("Copy Link"));
    {
        let ctrl = controller.clone();
        let aid = notif.account_id.clone();
        let nid = notif.id.clone();
        let pop_weak = popover.downgrade();
        let anchor_weak = overflow_btn.downgrade();
        copy_item.connect_clicked(move |_| {
            if let Some(pop) = pop_weak.upgrade() {
                pop.popdown();
            }
            if let Some(anchor) = anchor_weak.upgrade() {
                ctrl.copy_link(aid.clone(), nid.clone(), anchor.upcast());
            }
        });
    }
    pbox.append(&copy_item);

    if caps.remote_resolve {
        let resolve_item = make_menu_button("fc-resolve-symbolic", tr("Resolve"));
        let ctrl = controller.clone();
        let aid = notif.account_id.clone();
        let nid = notif.id.clone();
        let pop_weak = popover.downgrade();
        resolve_item.connect_clicked(move |_| {
            if let Some(pop) = pop_weak.upgrade() {
                pop.popdown();
            }
            ctrl.resolve_notifications(aid.clone(), vec![nid.clone()]);
        });
        pbox.append(&resolve_item);
    }

    if caps.unsubscribe_thread {
        let unsub_item = make_menu_button("fc-mute-symbolic", tr("Unsubscribe"));
        let ctrl = controller.clone();
        let aid = notif.account_id.clone();
        let nid = notif.id.clone();
        let pop_weak = popover.downgrade();
        unsub_item.connect_clicked(move |_| {
            if let Some(pop) = pop_weak.upgrade() {
                pop.popdown();
            }
            ctrl.unsubscribe(aid.clone(), nid.clone());
        });
        pbox.append(&unsub_item);
    }

    if caps.is_destructive_done() {
        pbox.append(&gtk4::Separator::new(gtk4::Orientation::Horizontal));
        let del_item = make_menu_button_styled("fc-trash-symbolic", tr("Delete Message…"), true);
        let ctrl = controller.clone();
        let aid = notif.account_id.clone();
        let nid = notif.id.clone();
        let title = notif.subject.title.clone();
        let pop_weak = popover.downgrade();
        let anchor_weak = overflow_btn.downgrade();
        del_item.connect_clicked(move |_| {
            if let Some(pop) = pop_weak.upgrade() {
                pop.popdown();
            }
            if let Some(anchor) = anchor_weak.upgrade() {
                confirm_destructive_delete(&anchor, ctrl.clone(), aid.clone(), nid.clone(), &title);
            }
        });
        pbox.append(&del_item);
    }

    popover.set_child(Some(&pbox));
    overflow_btn.set_popover(Some(&popover));
    act_box.append(&overflow_btn);
}

fn make_menu_button(icon_name: &str, label: &str) -> gtk4::Button {
    make_menu_button_styled(icon_name, label, false)
}

fn make_menu_button_styled(icon_name: &str, label: &str, destructive: bool) -> gtk4::Button {
    let btn = gtk4::Button::new();
    btn.add_css_class("flat");
    btn.add_css_class("fc-popover-action");
    let hbox = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
    hbox.set_halign(gtk4::Align::Start);
    let icon = gtk4::Image::from_icon_name(icon_name);
    icon.set_pixel_size(15);
    if destructive {
        icon.add_css_class("fc-icon-error");
    }
    hbox.append(&icon);
    let lbl = gtk4::Label::new(Some(label));
    lbl.set_xalign(0.0);
    if destructive {
        lbl.add_css_class("error");
        lbl.add_css_class("fc-icon-error");
    }
    hbox.append(&lbl);
    btn.set_child(Some(&hbox));
    btn
}
