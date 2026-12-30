//! Unified notification triage dispatcher, canonical `ActionEligibility` gating, destructive
//! delete confirmation dialog, and shared popover action button constructors.
//!
//! All triage surfaces (`inbox_list`, `detail_view`, and `window` keyboard shortcuts) delegate
//! here so eligibility rules, in-flight deduplication, confirmation prompts, and success/error
//! feedback never diverge.

use forgecue::{AccountId, ActionEligibility, DoneSemantics, ForgeCapabilities, Notification};
use gtk4::gio;
use gtk4::prelude::*;
use libadwaita as adw;
use libadwaita::prelude::*;

use crate::i18n::{self, tr, tr_fmt};
use crate::state::AppController;

/// Stateless coordinator enforcing canonical `forgecue::ActionEligibility` and `AppController`
/// in-flight deduplication across every GNOME triage entry point.
pub(crate) struct NotificationActionDispatcher;

impl NotificationActionDispatcher {
    /// Resolve account capabilities and canonical [`ActionEligibility`] for `notif`.
    pub(crate) fn eligibility(
        controller: &AppController,
        notif: &Notification,
    ) -> (ForgeCapabilities, ActionEligibility) {
        let caps = controller.capabilities_for(&notif.account_id);
        let elig = ActionEligibility::for_notification(notif, &caps);
        (caps, elig)
    }

    /// Return `true` when a triage mutation is currently in flight for `notif`.
    pub(crate) fn is_in_flight(controller: &AppController, notif: &Notification) -> bool {
        controller.is_in_flight(&notif.composite_key())
    }

    /// Return `true` when a notification exposes a safe 1-click hover quick action on inbox rows.
    pub(crate) const fn can_row_quick_action(elig: ActionEligibility) -> bool {
        elig.can_mark_read || (elig.can_mark_done && elig.is_safe_for_auto_done)
    }

    /// Localized toast message emitted after a non-destructive Done/Dismiss mutation succeeds.
    pub(crate) fn done_success_toast(semantics: DoneSemantics) -> &'static str {
        if semantics == DoneSemantics::LocalDismiss {
            tr("Notification dismissed")
        } else {
            tr("Marked as done")
        }
    }

    /// Icon name, localized menu label, and destructive styling flag for the Done/Dismiss/Delete
    /// action when eligible.
    pub(crate) fn done_menu_presentation(
        elig: ActionEligibility,
    ) -> Option<(&'static str, &'static str, bool)> {
        if !elig.can_mark_done {
            return None;
        }
        let done_label = i18n::done_action_label(elig.done_semantics)?;
        if elig.is_destructive_done {
            Some(("fc-trash-symbolic", tr("Delete Message…"), true))
        } else {
            Some(("fc-done-symbolic", done_label, false))
        }
    }

    /// Mark a notification as read when eligible and not already in flight.
    pub(crate) fn mark_read(controller: &AppController, notif: &Notification) {
        let (_, elig) = Self::eligibility(controller, notif);
        if !elig.can_mark_read || Self::is_in_flight(controller, notif) {
            return;
        }
        controller.mark_as_read(notif.account_id.clone(), vec![notif.id.clone()]);
    }

    /// Archive, dismiss, or confirm-and-delete a notification according to its `ActionEligibility`.
    pub(crate) fn mark_done(
        controller: &AppController,
        notif: &Notification,
        parent: Option<&gtk4::Widget>,
    ) {
        let (_, elig) = Self::eligibility(controller, notif);
        if !elig.can_mark_done || Self::is_in_flight(controller, notif) {
            return;
        }
        if elig.is_destructive_done {
            if let Some(parent_widget) = parent {
                confirm_destructive_delete(
                    parent_widget,
                    controller.clone(),
                    notif.account_id.clone(),
                    notif.id.clone(),
                    &notif.subject.title,
                );
            }
            return;
        }
        let ok_msg = Self::done_success_toast(elig.done_semantics);
        controller.mark_as_done(notif.account_id.clone(), vec![notif.id.clone()], ok_msg);
    }

    /// Execute the 1-click hover quick action on an inbox row (Mark Read if unread, else safe Done).
    pub(crate) fn row_quick_action(controller: &AppController, notif: &Notification) {
        let (_, elig) = Self::eligibility(controller, notif);
        if Self::is_in_flight(controller, notif) {
            return;
        }
        if elig.can_mark_read {
            controller.mark_as_read(notif.account_id.clone(), vec![notif.id.clone()]);
        } else if elig.can_mark_done && elig.is_safe_for_auto_done {
            let ok_msg = Self::done_success_toast(elig.done_semantics);
            controller.mark_as_done(notif.account_id.clone(), vec![notif.id.clone()], ok_msg);
        }
    }

    /// Resolve a remote issue/alert (e.g., Sentry) when eligible and not already in flight.
    pub(crate) fn resolve(controller: &AppController, notif: &Notification) {
        let (_, elig) = Self::eligibility(controller, notif);
        if !elig.can_resolve || Self::is_in_flight(controller, notif) {
            return;
        }
        controller.resolve_notifications(notif.account_id.clone(), vec![notif.id.clone()]);
    }

    /// Unsubscribe from a thread when eligible and not already in flight.
    pub(crate) fn unsubscribe(controller: &AppController, notif: &Notification) {
        let (_, elig) = Self::eligibility(controller, notif);
        if !elig.can_unsubscribe || Self::is_in_flight(controller, notif) {
            return;
        }
        controller.unsubscribe(notif.account_id.clone(), notif.id.clone());
    }

    /// Open a notification in the system browser when not already in flight.
    pub(crate) fn open_in_browser(controller: &AppController, notif: &Notification) {
        if Self::is_in_flight(controller, notif) {
            return;
        }
        controller.open_notification(notif.account_id.clone(), notif.id.clone());
    }

    /// Resolve and copy a notification's clean web URL to the clipboard.
    pub(crate) fn copy_link(
        controller: &AppController,
        notif: &Notification,
        widget: &impl IsA<gtk4::Widget>,
    ) {
        controller.copy_link(
            notif.account_id.clone(),
            notif.id.clone(),
            widget.clone().upcast(),
        );
    }
}

/// Present a native Libadwaita destructive confirmation `adw::AlertDialog` before
/// permanently deleting a remote Gotify message. Cancel is strictly the default & close response.
fn confirm_destructive_delete(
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

/// Build a flat popover menu action button with a leading 15px symbolic icon.
pub(crate) fn make_popover_action_button(icon_name: &str, label: &str) -> gtk4::Button {
    make_popover_action_button_styled(icon_name, label, false)
}

/// Build a flat popover menu action button, optionally styled with destructive error classes.
pub(crate) fn make_popover_action_button_styled(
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

/// Build a flat popover menu action button returning both the button and its label for live i18n updates.
pub(crate) fn make_popover_action_button_with_label(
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
