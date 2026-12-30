//! Desktop notification preferences and per-account delivery/alert policy controls.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use forgecue::{Account, AccountDeliveryPolicy, ForgeCueConfig, Urgency};
use gtk4::glib;
use gtk4::prelude::*;
use libadwaita as adw;
use libadwaita::prelude::*;

use crate::i18n::{self, tr};
use crate::runtime;
use crate::state::{AppController, plain_toast};

use super::connect_config_switch;

/// Build the global Desktop Notifications group displayed on the General preferences tab.
pub(super) fn build_desktop_notifications_group(
    cfg: &ForgeCueConfig,
    controller: AppController,
    dialog: &adw::PreferencesDialog,
    read_only: bool,
) -> adw::PreferencesGroup {
    let alerts_group = adw::PreferencesGroup::builder()
        .title(glib::markup_escape_text(tr("Desktop Notifications")))
        .description(glib::markup_escape_text(tr(
            "Delivered through GNOME desktop notifications with quick actions",
        )))
        .build();

    let os_alerts = adw::SwitchRow::builder()
        .title(tr("Show Desktop Notifications"))
        .use_markup(false)
        .active(cfg.platform.show_notifications)
        .sensitive(!read_only)
        .build();
    connect_config_switch(&os_alerts, controller, dialog, false, |c, active| {
        c.platform.show_notifications = active;
    });
    alerts_group.add(&os_alerts);
    alerts_group
}

/// Build the per-account Priority & Alerts group displayed on the Account Detail subpage.
pub(super) fn build_account_alerts_group(
    account: &Account,
    controller: &AppController,
    dialog_weak: &glib::WeakRef<adw::PreferencesDialog>,
    on_accounts_changed: Rc<dyn Fn()>,
) -> adw::PreferencesGroup {
    let alerts_group = adw::PreferencesGroup::builder()
        .title(glib::markup_escape_text(tr("Priority & Alerts")))
        .build();

    if account.position > 0 {
        alerts_group.add(&build_promote_primary_row(
            account,
            controller.clone(),
            dialog_weak.clone(),
            on_accounts_changed,
        ));
    }

    let policy = Rc::new(RefCell::new(account.effective_delivery_policy()));
    let policy_syncing = Rc::new(Cell::new(false));

    let badge_switch = adw::SwitchRow::builder()
        .title(tr("Include in Unread Badge"))
        .use_markup(false)
        .active(policy.borrow().include_in_badge)
        .build();
    let os_switch = adw::SwitchRow::builder()
        .title(tr("Desktop Alert Popups"))
        .use_markup(false)
        .active(policy.borrow().notify_os)
        .build();

    let urgency_opts = gtk4::StringList::new(&[
        tr("Any Urgency"),
        i18n::urgency_label(Urgency::Normal),
        i18n::urgency_label(Urgency::High),
        i18n::urgency_label(Urgency::Urgent),
    ]);
    let urgency_row = adw::ComboRow::builder()
        .title(tr("Minimum Alert Urgency"))
        .use_markup(false)
        .model(&urgency_opts)
        .selected(urgency_to_index(policy.borrow().min_notify_urgency))
        .build();
    os_switch
        .bind_property("active", &urgency_row, "sensitive")
        .sync_create()
        .build();

    let controls = DeliveryPolicyControls {
        policy,
        syncing: policy_syncing,
        badge_switch: badge_switch.downgrade(),
        os_switch: os_switch.downgrade(),
        urgency_row: urgency_row.downgrade(),
    };

    wire_policy_controls(
        &badge_switch,
        &os_switch,
        &urgency_row,
        &controls,
        account,
        controller,
        dialog_weak,
    );
    alerts_group.add(&badge_switch);
    alerts_group.add(&os_switch);
    alerts_group.add(&urgency_row);
    alerts_group
}

fn build_promote_primary_row(
    account: &Account,
    controller: AppController,
    dialog_weak: glib::WeakRef<adw::PreferencesDialog>,
    on_accounts_changed: Rc<dyn Fn()>,
) -> adw::ActionRow {
    let primary_row = adw::ActionRow::builder()
        .title(tr("Primary Account"))
        .subtitle(tr(
            "Place this account first in the sidebar and default ordering",
        ))
        .use_markup(false)
        .build();
    let promote_btn = gtk4::Button::builder()
        .label(tr("Make Primary"))
        .valign(gtk4::Align::Center)
        .build();

    let aid = account.id.clone();
    let prow_weak = primary_row.downgrade();
    promote_btn.connect_clicked(move |btn| {
        btn.set_sensitive(false);
        let engine = controller.engine().clone();
        let c2 = controller.clone();
        let d_weak = dialog_weak.clone();
        let id = aid.clone();
        let btn_weak = btn.downgrade();
        let prow2 = prow_weak.clone();
        let refresh_accts = Rc::clone(&on_accounts_changed);
        runtime::run_on_tokio_then_glib(
            async move { engine.accounts().set_primary(&id).await },
            move |res| match res {
                Ok(()) => {
                    c2.notify_listeners();
                    if let Some(prow) = prow2.upgrade() {
                        prow.set_visible(false);
                    }
                    if let Some(dlg) = d_weak.upgrade() {
                        refresh_accts();
                        dlg.add_toast(plain_toast(tr("Primary account updated")));
                    }
                }
                Err(e) => {
                    if let Some(b) = btn_weak.upgrade() {
                        b.set_sensitive(true);
                    }
                    if let Some(dlg) = d_weak.upgrade() {
                        dlg.add_toast(plain_toast(i18n::error_description(e.kind())));
                    }
                }
            },
        );
    });
    primary_row.add_suffix(&promote_btn);
    primary_row
}

fn wire_policy_controls(
    badge_switch: &adw::SwitchRow,
    os_switch: &adw::SwitchRow,
    urgency_row: &adw::ComboRow,
    controls: &DeliveryPolicyControls,
    account: &Account,
    controller: &AppController,
    dialog_weak: &glib::WeakRef<adw::PreferencesDialog>,
) {
    {
        let ctrl = controller.clone();
        let d_weak = dialog_weak.clone();
        let aid = account.id.clone();
        let c = controls.clone();
        badge_switch.connect_active_notify(move |row| {
            if c.syncing.get() {
                return;
            }
            let prev = c.policy.borrow().clone();
            let mut next = prev.clone();
            next.include_in_badge = row.is_active();
            *c.policy.borrow_mut() = next.clone();
            save_delivery_policy(
                ctrl.clone(),
                d_weak.clone(),
                aid.clone(),
                next,
                prev,
                c.clone(),
            );
        });
    }

    {
        let ctrl = controller.clone();
        let d_weak = dialog_weak.clone();
        let aid = account.id.clone();
        let c = controls.clone();
        os_switch.connect_active_notify(move |row| {
            if c.syncing.get() {
                return;
            }
            let prev = c.policy.borrow().clone();
            let mut next = prev.clone();
            next.notify_os = row.is_active();
            *c.policy.borrow_mut() = next.clone();
            save_delivery_policy(
                ctrl.clone(),
                d_weak.clone(),
                aid.clone(),
                next,
                prev,
                c.clone(),
            );
        });
    }

    {
        let ctrl = controller.clone();
        let d_weak = dialog_weak.clone();
        let aid = account.id.clone();
        let c = controls.clone();
        urgency_row.connect_selected_notify(move |row| {
            if c.syncing.get() {
                return;
            }
            let prev = c.policy.borrow().clone();
            let mut next = prev.clone();
            next.min_notify_urgency = index_to_urgency(row.selected());
            *c.policy.borrow_mut() = next.clone();
            save_delivery_policy(
                ctrl.clone(),
                d_weak.clone(),
                aid.clone(),
                next,
                prev,
                c.clone(),
            );
        });
    }
}

#[derive(Clone)]
struct DeliveryPolicyControls {
    policy: Rc<RefCell<AccountDeliveryPolicy>>,
    syncing: Rc<Cell<bool>>,
    badge_switch: glib::WeakRef<adw::SwitchRow>,
    os_switch: glib::WeakRef<adw::SwitchRow>,
    urgency_row: glib::WeakRef<adw::ComboRow>,
}

impl DeliveryPolicyControls {
    fn apply(&self, policy: &AccountDeliveryPolicy) {
        self.syncing.set(true);
        if let Some(badge) = self.badge_switch.upgrade() {
            badge.set_active(policy.include_in_badge);
        }
        if let Some(os) = self.os_switch.upgrade() {
            os.set_active(policy.notify_os);
        }
        if let Some(urg) = self.urgency_row.upgrade() {
            urg.set_selected(urgency_to_index(policy.min_notify_urgency));
        }
        self.syncing.set(false);
    }
}

fn save_delivery_policy(
    controller: AppController,
    dialog_weak: glib::WeakRef<adw::PreferencesDialog>,
    account_id: forgecue::AccountId,
    next_policy: AccountDeliveryPolicy,
    fallback_policy: AccountDeliveryPolicy,
    controls: DeliveryPolicyControls,
) {
    let engine = controller.engine().clone();
    let aid_check = account_id.clone();
    runtime::run_on_tokio_then_glib(
        async move {
            engine
                .accounts()
                .set_delivery_policy(&account_id, Some(next_policy))
                .await
        },
        move |res| match res {
            Ok(_) => controller.notify_listeners(),
            Err(err) => {
                let restored = controller
                    .engine()
                    .accounts()
                    .get(&aid_check)
                    .map_or(fallback_policy, |a| a.effective_delivery_policy());
                *controls.policy.borrow_mut() = restored.clone();
                controls.apply(&restored);
                if let Some(dlg) = dialog_weak.upgrade() {
                    dlg.add_toast(plain_toast(i18n::error_description(err.kind())));
                }
            }
        },
    );
}

fn urgency_to_index(u: Option<Urgency>) -> u32 {
    match u {
        Some(Urgency::Normal) => 1,
        Some(Urgency::High) => 2,
        Some(Urgency::Urgent) => 3,
        // `None` (Any Urgency) and `Low`/fallback map to index 0.
        _ => 0,
    }
}

fn index_to_urgency(idx: u32) -> Option<Urgency> {
    match idx {
        1 => Some(Urgency::Normal),
        2 => Some(Urgency::High),
        3 => Some(Urgency::Urgent),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn urgency_index_roundtrip_is_consistent() {
        assert_eq!(urgency_to_index(None), 0);
        assert_eq!(index_to_urgency(0), None);
        for (urgency, idx) in [
            (Urgency::Normal, 1),
            (Urgency::High, 2),
            (Urgency::Urgent, 3),
        ] {
            assert_eq!(urgency_to_index(Some(urgency)), idx);
            assert_eq!(index_to_urgency(idx), Some(urgency));
        }
    }
}
