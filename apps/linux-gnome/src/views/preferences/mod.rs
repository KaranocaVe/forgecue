//! Canonical GNOME 48 `adw::PreferencesDialog` (`640×690`, `search-enabled = true`) with 4 short tabs:
//! 1. `General` (`general.rs` + `notifications.rs`)
//! 2. `Filters` (`filters.rs`)
//! 3. `Accounts` (`accounts.rs` + `notifications.rs`)
//! 4. `Advanced` (`advanced.rs`)

mod accounts;
mod advanced;
mod filters;
mod general;
mod notifications;
mod theme_preview;

use std::cell::{Cell, RefCell};
use std::rc::Rc;

#[cfg(feature = "screenshot-demo")]
use forgecue::Account;
use forgecue::{ConfigStatus, ForgeCueConfig};
use gtk4::glib;
use gtk4::prelude::*;
use libadwaita as adw;
use libadwaita::prelude::*;

use crate::i18n::{self, tr};
use crate::state::{AppController, plain_toast};
use crate::style;

struct BuiltPages {
    pages: Vec<adw::PreferencesPage>,
    _accounts_rebuilder: Rc<dyn Fn()>,
}

type RebuildCallback = Rc<dyn Fn()>;

/// Construct a canonical `640×690` `adw::PreferencesDialog` ready to present on the main window.
pub(crate) fn build_preferences_dialog(
    controller: AppController,
    on_open_add_account: Rc<dyn Fn()>,
    initial_page: Option<&str>,
) -> adw::PreferencesDialog {
    let dialog = adw::PreferencesDialog::builder()
        .title(tr("Preferences"))
        .content_width(640)
        .content_height(690)
        .search_enabled(true)
        .build();

    let pages: Rc<RefCell<Option<BuiltPages>>> = Rc::new(RefCell::new(None));
    let rebuild_slot: Rc<RefCell<Option<RebuildCallback>>> = Rc::new(RefCell::new(None));

    // Defer page rebuilds to the next idle turn so the widget emitting a signal (e.g., Language
    // ComboRow or Reset Button) finishes cleanly before its parent PreferencesPage is removed.
    let trigger_rebuild: Rc<dyn Fn()> = {
        let slot = Rc::clone(&rebuild_slot);
        Rc::new(move || {
            let slot_idle = Rc::clone(&slot);
            glib::idle_add_local_once(move || {
                let maybe_fn = slot_idle.borrow().clone();
                if let Some(f) = maybe_fn {
                    f();
                }
            });
        })
    };

    let rebuild_fn: Rc<dyn Fn()> = {
        let ctrl = controller;
        let dlg_weak = dialog.downgrade();
        let pages_ref = Rc::clone(&pages);
        let open_add = on_open_add_account;
        let on_rebuild = Rc::clone(&trigger_rebuild);

        Rc::new(move || {
            let Some(dlg) = dlg_weak.upgrade() else {
                return;
            };
            let active_page_name = dlg.visible_page_name();
            dlg.set_title(tr("Preferences"));

            let old_state = pages_ref.borrow_mut().take();
            if let Some(old) = old_state {
                for p in old.pages {
                    dlg.remove(&p);
                }
            }

            let (accounts_page, accounts_rebuilder) =
                accounts::build_accounts_page(ctrl.clone(), dlg_weak.clone(), Rc::clone(&open_add));
            let new_pages = vec![
                general::build_general_page(ctrl.clone(), &dlg, Rc::clone(&on_rebuild)),
                filters::build_filters_page(ctrl.clone(), &dlg),
                accounts_page,
                advanced::build_advanced_page(
                    ctrl.clone(),
                    dlg_weak.clone(),
                    Rc::clone(&on_rebuild),
                ),
            ];
            for p in &new_pages {
                dlg.add(p);
            }
            *pages_ref.borrow_mut() = Some(BuiltPages {
                pages: new_pages,
                _accounts_rebuilder: accounts_rebuilder,
            });

            if let Some(name) = active_page_name {
                dlg.set_visible_page_name(name.as_str());
            }
        })
    };

    *rebuild_slot.borrow_mut() = Some(Rc::clone(&rebuild_fn));
    {
        let slot = Rc::clone(&rebuild_slot);
        let pages_ref = Rc::clone(&pages);
        dialog.connect_closed(move |_| {
            let _ = slot.borrow_mut().take();
            let _ = pages_ref.borrow_mut().take();
        });
    }

    rebuild_fn();
    if let Some(page_name) = initial_page {
        dialog.set_visible_page_name(page_name);
    }
    dialog
}

/// Attach a visible read-only / invalid-config `adw::Banner` to a `PreferencesPage` when the
/// active configuration file cannot be safely written. Returns `true` when config writes should
/// be disabled.
pub(super) fn attach_config_status_banner(
    page: &adw::PreferencesPage,
    status: &ConfigStatus,
) -> bool {
    let read_only = !status.valid || status.newer_schema || status.read_only;
    if !read_only {
        return false;
    }
    let title = if status.newer_schema {
        tr("Configuration file uses a newer schema — settings are read-only")
    } else if status.valid {
        tr("Configuration file is read-only — changes cannot be saved")
    } else {
        status
            .error
            .as_deref()
            .unwrap_or(tr("Configuration file is invalid — settings are read-only"))
    };
    let banner = adw::Banner::new(title);
    banner.set_use_markup(false);
    banner.set_revealed(true);
    page.set_banner(Some(&banner));
    true
}

/// Push an account's detail subpage onto a presented `adw::PreferencesDialog` (used by `--screenshot-demo`).
#[cfg(feature = "screenshot-demo")]
pub(crate) fn push_account_detail_for_demo(
    dialog: &adw::PreferencesDialog,
    controller: AppController,
    account: &Account,
) {
    let subpage = accounts::build_account_detail_subpage(
        account,
        controller,
        dialog.downgrade(),
        Rc::new(|| {}),
    );
    dialog.push_subpage(&subpage);
}

/// Wire an `adw::SwitchRow` to an asynchronous `ConfigApi::modify` mutation on Tokio,
/// reverting the toggle cleanly if persistence fails.
pub(super) fn connect_config_switch<F>(
    row: &adw::SwitchRow,
    controller: AppController,
    dialog: &adw::PreferencesDialog,
    notify_ui: bool,
    mutator: F,
) where
    F: Fn(&mut ForgeCueConfig, bool) + Copy + Send + 'static,
{
    let syncing = Rc::new(Cell::new(false));
    let dlg_weak = dialog.downgrade();
    row.connect_active_notify(move |r| {
        if syncing.get() {
            return;
        }
        let active = r.is_active();
        let row_weak = r.downgrade();
        let dlg_ref = dlg_weak.clone();
        let ctrl_cb = controller.clone();
        let sync_cb = Rc::clone(&syncing);
        controller.modify_config(
            move |c| mutator(c, active),
            move |res| match res {
                Ok(_) => {
                    if notify_ui {
                        ctrl_cb.notify_listeners();
                    }
                }
                Err(err) => {
                    if let Some(dlg) = dlg_ref.upgrade() {
                        dlg.add_toast(plain_toast(i18n::error_description(err.kind())));
                    }
                    if let Some(row) = row_weak.upgrade() {
                        sync_cb.set(true);
                        row.set_active(!active);
                        sync_cb.set(false);
                    }
                }
            },
        );
    });
}

pub(super) fn apply_config_side_effects(ctrl: &AppController, cfg: &ForgeCueConfig) {
    i18n::set_language(cfg.ui.language);
    if !ctrl.is_demo_mode() {
        style::apply_theme(cfg.ui.theme);
    }
    ctrl.sync_ui_from_config(cfg);
}
