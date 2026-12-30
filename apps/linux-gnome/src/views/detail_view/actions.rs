//! HeaderBar action buttons & overflow popover menu for the Detail reader pane.

use forgecue::{ActionEligibility, ForgeCapabilities, Notification};
use gtk4::prelude::*;

use crate::i18n::{self, tr};
use crate::state::AppController;
use crate::views::action_dispatcher::{
    NotificationActionDispatcher, make_popover_action_button, make_popover_action_button_styled,
};

/// Populate at most 3 calm flat monochrome icon-only buttons in the Detail `adw::HeaderBar`.
pub(super) fn populate_header_actions(
    act_box: &gtk4::Box,
    notif: &Notification,
    caps: &ForgeCapabilities,
    controller: &AppController,
) {
    let elig = ActionEligibility::for_notification(notif, caps);
    let in_flight = NotificationActionDispatcher::is_in_flight(controller, notif);

    if elig.can_mark_read {
        append_mark_read_button(act_box, notif, caps, controller, in_flight);
    }

    if elig.can_mark_done
        && elig.is_safe_for_auto_done
        && let Some(done_label) = i18n::done_action_label(elig.done_semantics)
    {
        append_safe_done_button(act_box, notif, done_label, controller, in_flight);
    }

    append_overflow_menu_button(act_box, notif, elig, controller, in_flight);
}

fn append_mark_read_button(
    act_box: &gtk4::Box,
    notif: &Notification,
    caps: &ForgeCapabilities,
    controller: &AppController,
    in_flight: bool,
) {
    let read_btn = gtk4::Button::builder()
        .icon_name("fc-check-symbolic")
        .tooltip_text(i18n::mark_read_tooltip(caps.read_state_ownership))
        .sensitive(!in_flight)
        .build();
    read_btn.add_css_class("flat");
    let ctrl = controller.clone();
    let notif_owned = notif.clone();
    read_btn.connect_clicked(move |_| {
        NotificationActionDispatcher::mark_read(&ctrl, &notif_owned);
    });
    act_box.append(&read_btn);
}

fn append_safe_done_button(
    act_box: &gtk4::Box,
    notif: &Notification,
    done_label: &str,
    controller: &AppController,
    in_flight: bool,
) {
    let done_btn = gtk4::Button::builder()
        .icon_name("fc-done-symbolic")
        .tooltip_text(done_label)
        .sensitive(!in_flight)
        .build();
    done_btn.add_css_class("flat");
    let ctrl = controller.clone();
    let notif_owned = notif.clone();
    done_btn.connect_clicked(move |btn| {
        NotificationActionDispatcher::mark_done(&ctrl, &notif_owned, Some(btn.upcast_ref()));
    });
    act_box.append(&done_btn);
}

fn append_overflow_menu_button(
    act_box: &gtk4::Box,
    notif: &Notification,
    elig: ActionEligibility,
    controller: &AppController,
    in_flight: bool,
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

    append_open_and_copy_items(&pbox, &popover, &overflow_btn, notif, controller, in_flight);
    append_secondary_triage_items(
        &pbox,
        &popover,
        &overflow_btn,
        notif,
        elig,
        controller,
        in_flight,
    );

    popover.set_child(Some(&pbox));
    overflow_btn.set_popover(Some(&popover));
    act_box.append(&overflow_btn);
}

fn append_open_and_copy_items(
    pbox: &gtk4::Box,
    popover: &gtk4::Popover,
    overflow_btn: &gtk4::MenuButton,
    notif: &Notification,
    controller: &AppController,
    in_flight: bool,
) {
    let open_item = make_popover_action_button("fc-external-symbolic", tr("Open in Browser"));
    open_item.set_sensitive(!in_flight);
    {
        let ctrl = controller.clone();
        let notif_owned = notif.clone();
        let pop_weak = popover.downgrade();
        open_item.connect_clicked(move |_| {
            if let Some(pop) = pop_weak.upgrade() {
                pop.popdown();
            }
            NotificationActionDispatcher::open_in_browser(&ctrl, &notif_owned);
        });
    }
    pbox.append(&open_item);

    let copy_item = make_popover_action_button("fc-copy-symbolic", tr("Copy Link"));
    {
        let ctrl = controller.clone();
        let notif_owned = notif.clone();
        let pop_weak = popover.downgrade();
        let anchor_weak = overflow_btn.downgrade();
        copy_item.connect_clicked(move |_| {
            if let Some(pop) = pop_weak.upgrade() {
                pop.popdown();
            }
            if let Some(anchor) = anchor_weak.upgrade() {
                NotificationActionDispatcher::copy_link(&ctrl, &notif_owned, &anchor);
            }
        });
    }
    pbox.append(&copy_item);
}

fn append_secondary_triage_items(
    pbox: &gtk4::Box,
    popover: &gtk4::Popover,
    overflow_btn: &gtk4::MenuButton,
    notif: &Notification,
    elig: ActionEligibility,
    controller: &AppController,
    in_flight: bool,
) {
    if elig.can_resolve {
        let resolve_item = make_popover_action_button("fc-resolve-symbolic", tr("Resolve"));
        resolve_item.set_sensitive(!in_flight);
        let ctrl = controller.clone();
        let notif_owned = notif.clone();
        let pop_weak = popover.downgrade();
        resolve_item.connect_clicked(move |_| {
            if let Some(pop) = pop_weak.upgrade() {
                pop.popdown();
            }
            NotificationActionDispatcher::resolve(&ctrl, &notif_owned);
        });
        pbox.append(&resolve_item);
    }

    if elig.can_unsubscribe {
        let unsub_item = make_popover_action_button("fc-mute-symbolic", tr("Unsubscribe"));
        unsub_item.set_sensitive(!in_flight);
        let ctrl = controller.clone();
        let notif_owned = notif.clone();
        let pop_weak = popover.downgrade();
        unsub_item.connect_clicked(move |_| {
            if let Some(pop) = pop_weak.upgrade() {
                pop.popdown();
            }
            NotificationActionDispatcher::unsubscribe(&ctrl, &notif_owned);
        });
        pbox.append(&unsub_item);
    }

    if elig.can_mark_done && elig.is_destructive_done {
        pbox.append(&gtk4::Separator::new(gtk4::Orientation::Horizontal));
        let del_item =
            make_popover_action_button_styled("fc-trash-symbolic", tr("Delete Message…"), true);
        del_item.set_sensitive(!in_flight);
        let ctrl = controller.clone();
        let notif_owned = notif.clone();
        let pop_weak = popover.downgrade();
        let anchor_weak = overflow_btn.downgrade();
        del_item.connect_clicked(move |_| {
            if let Some(pop) = pop_weak.upgrade() {
                pop.popdown();
            }
            if let Some(anchor) = anchor_weak.upgrade() {
                NotificationActionDispatcher::mark_done(
                    &ctrl,
                    &notif_owned,
                    Some(anchor.upcast_ref()),
                );
            }
        });
        pbox.append(&del_item);
    }
}
