//! Context popover menus for the Inbox list pane.

use forgecue::{AccountId, Notification};
use gtk4::gdk;
use gtk4::prelude::*;

use crate::i18n::{self, tr};
use crate::state::AppController;
use crate::views::action_dispatcher::{
    NotificationActionDispatcher, make_popover_action_button, make_popover_action_button_styled,
};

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

    let (caps, elig) = NotificationActionDispatcher::eligibility(controller, notif);
    let in_flight = NotificationActionDispatcher::is_in_flight(controller, notif);

    let has_triage_actions = append_row_triage_items(
        &vbox,
        &popover,
        anchor_widget,
        notif,
        &caps,
        elig,
        controller,
        in_flight,
    );

    if has_triage_actions {
        vbox.append(&gtk4::Separator::new(gtk4::Orientation::Horizontal));
    }

    append_row_link_and_sub_items(
        &vbox,
        &popover,
        anchor_widget,
        notif,
        elig,
        controller,
        in_flight,
    );

    popover.set_child(Some(&vbox));
    popover
}

#[allow(clippy::too_many_arguments)]
fn append_row_triage_items(
    vbox: &gtk4::Box,
    popover: &gtk4::Popover,
    anchor_widget: &gtk4::Widget,
    notif: &Notification,
    caps: &forgecue::ForgeCapabilities,
    elig: forgecue::ActionEligibility,
    controller: &AppController,
    in_flight: bool,
) -> bool {
    let mut has_triage_actions = false;

    if elig.can_mark_read {
        let btn = make_popover_action_button("fc-check-symbolic", tr("Mark as Read"));
        btn.set_tooltip_text(Some(i18n::mark_read_tooltip(caps.read_state_ownership)));
        btn.set_sensitive(!in_flight);
        let ctrl = controller.clone();
        let notif_owned = notif.clone();
        let pop_weak = popover.downgrade();
        btn.connect_clicked(move |_| {
            if let Some(pop) = pop_weak.upgrade() {
                pop.popdown();
            }
            NotificationActionDispatcher::mark_read(&ctrl, &notif_owned);
        });
        vbox.append(&btn);
        has_triage_actions = true;
    }

    if let Some((icon, label, is_destructive)) =
        NotificationActionDispatcher::done_menu_presentation(elig)
    {
        let btn = make_popover_action_button_styled(icon, label, is_destructive);
        btn.set_sensitive(!in_flight);
        let ctrl = controller.clone();
        let notif_owned = notif.clone();
        let pop_weak = popover.downgrade();
        let anchor_weak = anchor_widget.downgrade();
        btn.connect_clicked(move |_| {
            if let Some(pop) = pop_weak.upgrade() {
                pop.popdown();
            }
            let anchor = anchor_weak.upgrade();
            NotificationActionDispatcher::mark_done(&ctrl, &notif_owned, anchor.as_ref());
        });
        vbox.append(&btn);
        has_triage_actions = true;
    }

    if elig.can_resolve {
        let btn = make_popover_action_button("fc-resolve-symbolic", tr("Resolve"));
        btn.set_sensitive(!in_flight);
        let ctrl = controller.clone();
        let notif_owned = notif.clone();
        let pop_weak = popover.downgrade();
        btn.connect_clicked(move |_| {
            if let Some(pop) = pop_weak.upgrade() {
                pop.popdown();
            }
            NotificationActionDispatcher::resolve(&ctrl, &notif_owned);
        });
        vbox.append(&btn);
        has_triage_actions = true;
    }

    has_triage_actions
}

fn append_row_link_and_sub_items(
    vbox: &gtk4::Box,
    popover: &gtk4::Popover,
    anchor_widget: &gtk4::Widget,
    notif: &Notification,
    elig: forgecue::ActionEligibility,
    controller: &AppController,
    in_flight: bool,
) {
    let open_btn = make_popover_action_button("fc-external-symbolic", tr("Open in Browser"));
    open_btn.set_sensitive(!in_flight);
    {
        let ctrl = controller.clone();
        let notif_owned = notif.clone();
        let pop_weak = popover.downgrade();
        open_btn.connect_clicked(move |_| {
            if let Some(pop) = pop_weak.upgrade() {
                pop.popdown();
            }
            NotificationActionDispatcher::open_in_browser(&ctrl, &notif_owned);
        });
    }
    vbox.append(&open_btn);

    let copy_btn = make_popover_action_button("fc-copy-symbolic", tr("Copy Link"));
    {
        let ctrl = controller.clone();
        let notif_owned = notif.clone();
        let pop_weak = popover.downgrade();
        let anchor_weak = anchor_widget.downgrade();
        copy_btn.connect_clicked(move |_| {
            if let Some(pop) = pop_weak.upgrade() {
                pop.popdown();
            }
            if let Some(anchor) = anchor_weak.upgrade() {
                NotificationActionDispatcher::copy_link(&ctrl, &notif_owned, &anchor);
            }
        });
    }
    vbox.append(&copy_btn);

    if elig.can_unsubscribe {
        let unsub_btn = make_popover_action_button("fc-mute-symbolic", tr("Unsubscribe"));
        unsub_btn.set_sensitive(!in_flight);
        let ctrl = controller.clone();
        let notif_owned = notif.clone();
        let pop_weak = popover.downgrade();
        unsub_btn.connect_clicked(move |_| {
            if let Some(pop) = pop_weak.upgrade() {
                pop.popdown();
            }
            NotificationActionDispatcher::unsubscribe(&ctrl, &notif_owned);
        });
        vbox.append(&unsub_btn);
    }
}
