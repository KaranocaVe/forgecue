//! Advanced preferences tab: Velopack updates, config diagnostics, async Gitify import,
//! and 3-level async configuration/full reset.

use std::cell::Cell;
use std::rc::Rc;

use forgecue::AutomaticUpdates;
use gtk4::gio;
use gtk4::glib;
use gtk4::prelude::*;
use libadwaita as adw;
use libadwaita::prelude::*;

use crate::i18n::{self, tr, tr_fmt, trc, trn};
use crate::runtime;
use crate::state::{AppController, plain_toast};
use crate::updater;

use super::{apply_config_side_effects, attach_config_status_banner, connect_config_switch};

pub(super) fn build_advanced_page(
    controller: AppController,
    dialog_weak: glib::WeakRef<adw::PreferencesDialog>,
    on_rebuild: Rc<dyn Fn()>,
) -> adw::PreferencesPage {
    let page = adw::PreferencesPage::builder()
        .name("advanced")
        .title(tr("Advanced"))
        .icon_name("fc-sliders-symbolic")
        .build();

    let snap = controller.snapshot();
    let read_only = attach_config_status_banner(&page, &snap.config_status);

    page.add(&build_updates_group(&controller, &dialog_weak, read_only));
    page.add(&build_config_group(
        controller.clone(),
        dialog_weak.clone(),
        Rc::clone(&on_rebuild),
        read_only,
    ));
    page.add(&build_reset_group(
        controller.clone(),
        dialog_weak.clone(),
        on_rebuild,
        read_only,
    ));
    page.add(&build_full_reset_group(controller, dialog_weak));
    page
}

fn build_config_group(
    controller: AppController,
    dialog_weak: glib::WeakRef<adw::PreferencesDialog>,
    on_rebuild: Rc<dyn Fn()>,
    read_only: bool,
) -> adw::PreferencesGroup {
    let cfg_group = adw::PreferencesGroup::builder()
        .title(glib::markup_escape_text(tr("Configuration")))
        .build();

    cfg_group.add(&build_config_path_row(&controller, &dialog_weak));
    cfg_group.add(&build_schema_status_row(&controller));

    let creds_row = adw::ActionRow::builder()
        .title(tr("Credential Backend"))
        .subtitle(controller.engine().credential_backend_name())
        .subtitle_selectable(true)
        .use_markup(false)
        .build();
    creds_row.add_css_class("property");
    cfg_group.add(&creds_row);

    cfg_group.add(&build_gitify_import_row(
        controller,
        dialog_weak,
        on_rebuild,
        read_only,
    ));
    cfg_group
}

fn build_config_path_row(
    controller: &AppController,
    dialog_weak: &glib::WeakRef<adw::PreferencesDialog>,
) -> adw::ActionRow {
    let cfg_path = controller.engine().config().path().display().to_string();
    let path_row = adw::ActionRow::builder()
        .title(tr("Config File"))
        .subtitle(&cfg_path)
        .subtitle_selectable(true)
        .use_markup(false)
        .build();
    path_row.add_css_class("property");
    path_row.add_css_class("fc-mono-value");

    let copy_path_btn = gtk4::Button::builder()
        .icon_name("fc-copy-symbolic")
        .tooltip_text(tr("Copy Path"))
        .valign(gtk4::Align::Center)
        .build();
    copy_path_btn.add_css_class("flat");
    let d_weak = dialog_weak.clone();
    copy_path_btn.connect_clicked(move |btn| {
        btn.clipboard().set_text(&cfg_path);
        if let Some(dlg) = d_weak.upgrade() {
            dlg.add_toast(plain_toast(tr("Config path copied")));
        }
    });
    path_row.add_suffix(&copy_path_btn);
    path_row
}

fn build_schema_status_row(controller: &AppController) -> adw::ActionRow {
    let check = controller.engine().config().check_strict();
    let health_row = adw::ActionRow::builder()
        .title(tr("Schema Status"))
        .subtitle(
            check
                .error
                .as_deref()
                .or(check.detail.as_deref())
                .unwrap_or(tr("Schema and keys validated cleanly")),
        )
        .subtitle_selectable(true)
        .use_markup(false)
        .build();
    health_row.add_css_class("property");

    let status_lbl = gtk4::Label::new(Some(if check.valid {
        tr("Valid")
    } else {
        tr("Invalid")
    }));
    status_lbl.add_css_class("caption-heading");
    status_lbl.add_css_class(if check.valid {
        "fc-icon-success"
    } else {
        "fc-icon-error"
    });
    status_lbl.set_valign(gtk4::Align::Center);
    health_row.add_suffix(&status_lbl);

    let recheck_btn = gtk4::Button::builder()
        .icon_name("fc-refresh-symbolic")
        .tooltip_text(tr("Run Strict Check"))
        .valign(gtk4::Align::Center)
        .build();
    recheck_btn.add_css_class("flat");
    let ctrl = controller.clone();
    let hrow_weak = health_row.downgrade();
    let status_weak = status_lbl.downgrade();
    recheck_btn.connect_clicked(move |_| {
        let report = ctrl.engine().config().check_strict();
        if let Some(hrow) = hrow_weak.upgrade() {
            hrow.set_subtitle(
                report
                    .error
                    .as_deref()
                    .or(report.detail.as_deref())
                    .unwrap_or(tr("Schema and keys validated cleanly")),
            );
        }
        if let Some(lbl) = status_weak.upgrade() {
            lbl.set_text(if report.valid {
                tr("Valid")
            } else {
                tr("Invalid")
            });
            lbl.remove_css_class("fc-icon-success");
            lbl.remove_css_class("fc-icon-error");
            lbl.add_css_class(if report.valid {
                "fc-icon-success"
            } else {
                "fc-icon-error"
            });
        }
    });
    health_row.add_suffix(&recheck_btn);
    health_row
}

fn build_gitify_import_row(
    controller: AppController,
    dialog_weak: glib::WeakRef<adw::PreferencesDialog>,
    on_rebuild: Rc<dyn Fn()>,
    read_only: bool,
) -> adw::ActionRow {
    let import_row = adw::ActionRow::builder()
        .title(tr("Import from Gitify…"))
        .subtitle(tr(
            "Imports preferences and filters from a Gitify config.json without reading tokens",
        ))
        .use_markup(false)
        .activatable(true)
        .sensitive(!read_only)
        .build();
    let import_chevron = gtk4::Image::from_icon_name("fc-arrow-right-symbolic");
    import_chevron.add_css_class("dimmed");
    import_row.add_suffix(&import_chevron);

    import_row.connect_activated(move |row| {
        let file_dialog = gtk4::FileDialog::builder()
            .title(tr("Select Gitify config.json"))
            .build();
        let filter = gtk4::FileFilter::new();
        filter.add_mime_type("application/json");
        filter.add_pattern("*.json");
        filter.set_name(Some("JSON"));
        let filters = gio::ListStore::new::<gtk4::FileFilter>();
        filters.append(&filter);
        file_dialog.set_filters(Some(&filters));

        let parent_win = row.root().and_downcast::<gtk4::Window>();
        let c2 = controller.clone();
        let d_weak = dialog_weak.clone();
        let rebuild2 = Rc::clone(&on_rebuild);
        file_dialog.open(parent_win.as_ref(), gio::Cancellable::NONE, move |res| {
            if let Ok(file) = res
                && let Some(path) = file.path()
            {
                let engine = c2.engine().clone();
                let c3 = c2.clone();
                let d_ref = d_weak.clone();
                let rebuild3 = Rc::clone(&rebuild2);
                runtime::run_on_tokio_then_glib(
                    async move { engine.config().import_gitify(&path).await },
                    move |import_res| match import_res {
                        Ok((imported_cfg, warnings)) => {
                            apply_config_side_effects(&c3, &imported_cfg);
                            c3.notify_listeners();
                            rebuild3();
                            let msg = format_gitify_import_toast(&warnings);
                            if let Some(dlg) = d_ref.upgrade() {
                                dlg.add_toast(plain_toast(&msg));
                            }
                        }
                        Err(err) => {
                            if let Some(dlg) = d_ref.upgrade() {
                                dlg.add_toast(plain_toast(i18n::error_description(err.kind())));
                            }
                        }
                    },
                );
            }
        });
    });

    import_row
}

fn format_gitify_import_toast(warnings: &[String]) -> String {
    if warnings.is_empty() {
        tr("Gitify configuration imported").to_string()
    } else {
        let count = warnings.len() as u64;
        let count_str = count.to_string();
        tr_fmt(
            trn(
                "Gitify configuration imported ({n} warning)",
                "Gitify configuration imported ({n} warnings)",
                count,
            ),
            &[("n", &count_str)],
        )
    }
}

fn build_reset_group(
    controller: AppController,
    dialog_weak: glib::WeakRef<adw::PreferencesDialog>,
    on_rebuild: Rc<dyn Fn()>,
    read_only: bool,
) -> adw::PreferencesGroup {
    let reset_group = adw::PreferencesGroup::builder()
        .title(glib::markup_escape_text(tr("Reset")))
        .description(glib::markup_escape_text(tr(
            "Three-level reset lets you restore defaults without losing connected accounts",
        )))
        .build();

    let reset_l1 = adw::ActionRow::builder()
        .title(tr("Reset Settings"))
        .subtitle(tr(
            "Restore default preferences while keeping language, filters, and accounts",
        ))
        .use_markup(false)
        .build();
    let l1_btn = gtk4::Button::builder()
        .label(trc("action", "Reset"))
        .valign(gtk4::Align::Center)
        .sensitive(!read_only)
        .build();
    {
        let ctrl = controller.clone();
        let dlg_weak = dialog_weak.clone();
        let rebuild = Rc::clone(&on_rebuild);
        l1_btn.connect_clicked(move |btn| {
            btn.set_sensitive(false);
            let btn_weak = btn.downgrade();
            let engine = ctrl.engine().clone();
            let c2 = ctrl.clone();
            let d_ref = dlg_weak.clone();
            let rebuild2 = Rc::clone(&rebuild);
            runtime::run_on_tokio_then_glib(
                async move { engine.config().reset_settings().await },
                move |res| {
                    if let Some(b) = btn_weak.upgrade() {
                        b.set_sensitive(true);
                    }
                    match res {
                        Ok(cfg) => {
                            apply_config_side_effects(&c2, &cfg);
                            c2.reset_sort_order();
                            c2.notify_listeners();
                            rebuild2();
                            if let Some(dlg) = d_ref.upgrade() {
                                dlg.add_toast(plain_toast(tr("Settings reset to defaults")));
                            }
                        }
                        Err(e) => {
                            if let Some(dlg) = d_ref.upgrade() {
                                dlg.add_toast(plain_toast(i18n::error_description(e.kind())));
                            }
                        }
                    }
                },
            );
        });
    }
    reset_l1.add_suffix(&l1_btn);
    reset_group.add(&reset_l1);

    let reset_l2 = adw::ActionRow::builder()
        .title(tr("Reset Filters & Configuration"))
        .subtitle(tr(
            "Reset config.json including filters and language while keeping connected accounts",
        ))
        .use_markup(false)
        .build();
    let l2_btn = gtk4::Button::builder()
        .label(tr("Reset File…"))
        .valign(gtk4::Align::Center)
        .build();
    {
        let ctrl = controller;
        let dlg_weak = dialog_weak;
        let rebuild = on_rebuild;
        l2_btn.connect_clicked(move |_| {
            let Some(dlg) = dlg_weak.upgrade() else {
                return;
            };
            let alert = adw::AlertDialog::new(
                Some(tr("Reset Filters & Configuration?")),
                Some(tr("This will reset config.json, including your filter tokens, theme, and language preferences. Connected accounts will be kept.")),
            );
            alert.add_responses(&[("cancel", tr("Cancel")), ("reset", tr("Reset File"))]);
            alert.set_response_appearance("reset", adw::ResponseAppearance::Destructive);
            alert.set_default_response(Some("cancel"));
            alert.set_close_response("cancel");

            let c2 = ctrl.clone();
            let d_weak = dlg_weak.clone();
            let rebuild2 = Rc::clone(&rebuild);
            alert.choose(Some(&dlg), gio::Cancellable::NONE, move |resp| {
                if resp == "reset" {
                    let engine = c2.engine().clone();
                    let c3 = c2.clone();
                    let d_ref = d_weak.clone();
                    let rebuild3 = Rc::clone(&rebuild2);
                    runtime::run_on_tokio_then_glib(
                        async move { engine.config().reset_file().await },
                        move |res| match res {
                            Ok(cfg) => {
                                apply_config_side_effects(&c3, &cfg);
                                c3.reset_sort_order();
                                c3.notify_listeners();
                                rebuild3();
                                if let Some(d) = d_ref.upgrade() {
                                    d.add_toast(plain_toast(tr("Configuration file reset")));
                                }
                            }
                            Err(e) => {
                                if let Some(d) = d_ref.upgrade() {
                                    d.add_toast(plain_toast(i18n::error_description(e.kind())));
                                }
                            }
                        },
                    );
                }
            });
        });
    }
    reset_l2.add_suffix(&l2_btn);
    reset_group.add(&reset_l2);
    reset_group
}

fn build_full_reset_group(
    controller: AppController,
    dialog_weak: glib::WeakRef<adw::PreferencesDialog>,
) -> adw::PreferencesGroup {
    let full_reset_group = adw::PreferencesGroup::new();
    let reset_l3 = adw::ButtonRow::builder()
        .title(tr("Reset Everything…"))
        .use_markup(false)
        .build();
    reset_l3.add_css_class("destructive-action");

    reset_l3.connect_activated(move |_| {
        let Some(dlg) = dialog_weak.upgrade() else {
            return;
        };
        let alert = adw::AlertDialog::new(
            Some(tr("Reset Everything?")),
            Some(tr("This will sign out all enrolled accounts, remove all stored tokens from your keyring, wipe the local notification database, and restore factory configuration. This cannot be undone.")),
        );
        alert.add_responses(&[("cancel", tr("Cancel")), ("reset", tr("Reset Everything"))]);
        alert.set_response_appearance("reset", adw::ResponseAppearance::Destructive);
        alert.set_default_response(Some("cancel"));
        alert.set_close_response("cancel");

        let c2 = controller.clone();
        let d2_weak = dialog_weak.clone();
        alert.choose(Some(&dlg), gio::Cancellable::NONE, move |resp| {
            if resp == "reset" {
                let engine = c2.engine().clone();
                let c3 = c2.clone();
                let d3_weak = d2_weak.clone();
                runtime::run_on_tokio_then_glib(
                    async move { engine.config().full_reset().await },
                    move |res| match res {
                        Ok(()) => {
                            let cfg = c3.engine().config().get();
                            apply_config_side_effects(&c3, &cfg);
                            c3.reset_ui_state();
                            if let Some(d3) = d3_weak.upgrade() {
                                d3.close();
                            }
                            c3.show_toast(tr("ForgeCue fully reset"));
                        }
                        Err(err) => {
                            if let Some(d3) = d3_weak.upgrade() {
                                d3.add_toast(plain_toast(i18n::error_description(err.kind())));
                            }
                        }
                    },
                );
            }
        });
    });

    full_reset_group.add(&reset_l3);
    full_reset_group
}

fn update_action_label(cached: Option<&updater::CachedUpdate>) -> &'static str {
    match cached {
        Some(upd) if upd.downloaded => tr("Restart to Apply"),
        Some(_) => tr("Download & Restart"),
        None => tr("Check for Updates"),
    }
}

fn build_updates_group(
    controller: &AppController,
    dialog_weak: &glib::WeakRef<adw::PreferencesDialog>,
    read_only: bool,
) -> adw::PreferencesGroup {
    let cfg = controller.engine().config().get();
    let install_source = updater::detect_install_source();
    let self_update_supported = install_source.supports_self_update();

    let updates_group = adw::PreferencesGroup::builder()
        .title(glib::markup_escape_text(tr("Updates")))
        .build();

    if self_update_supported && let Some(dlg) = dialog_weak.upgrade() {
        append_self_update_policy_rows(&updates_group, &cfg, controller.clone(), &dlg, read_only);
    }

    let cached = updater::cached_update();
    let has_pending_update = Rc::new(Cell::new(self_update_supported && cached.is_some()));

    let row_title = format!(
        "{} (v{})",
        install_source.label(),
        env!("CARGO_PKG_VERSION")
    );
    let initial_subtitle = if !self_update_supported {
        install_source.description().to_string()
    } else if let Some(ref upd) = cached {
        let tag = updater::format_version_tag(&upd.info.TargetFullRelease.Version);
        if upd.downloaded {
            tr_fmt(tr("Update ready to apply: {version}"), &[("version", &tag)])
        } else {
            tr_fmt(tr("Update available: {version}"), &[("version", &tag)])
        }
    } else {
        install_source.description().to_string()
    };

    let source_row = adw::ActionRow::builder()
        .title(&row_title)
        .subtitle(&initial_subtitle)
        .use_markup(false)
        .build();

    // Only present self-update action controls on Velopack AppImage installs.
    if self_update_supported {
        let action_btn = gtk4::Button::builder()
            .label(update_action_label(cached.as_ref()))
            .valign(gtk4::Align::Center)
            .build();
        if has_pending_update.get() {
            action_btn.add_css_class("suggested-action");
        }

        wire_update_action_button(
            &action_btn,
            controller.engine().clone(),
            source_row.downgrade(),
            dialog_weak.clone(),
            has_pending_update,
        );
        source_row.add_suffix(&action_btn);
    }

    updates_group.add(&source_row);
    updates_group
}

fn append_self_update_policy_rows(
    updates_group: &adw::PreferencesGroup,
    cfg: &forgecue::ForgeCueConfig,
    controller: AppController,
    dialog: &adw::PreferencesDialog,
    read_only: bool,
) {
    let policy_modes = [
        AutomaticUpdates::Default,
        AutomaticUpdates::Enabled,
        AutomaticUpdates::Disabled,
    ];
    let policy_items = gtk4::StringList::new(&[tr("Default"), tr("Automatically"), tr("Never")]);
    let initial_policy_idx = match cfg.platform.automatic_updates {
        AutomaticUpdates::Enabled => 1,
        AutomaticUpdates::Disabled => 2,
        _ => 0,
    };
    let policy_row = adw::ComboRow::builder()
        .title(tr("Automatic Updates"))
        .subtitle(tr("Choose how ForgeCue checks for AppImage updates"))
        .use_markup(false)
        .model(&policy_items)
        .selected(initial_policy_idx)
        .sensitive(!read_only)
        .build();
    {
        let ctrl = controller.clone();
        let dlg_weak = dialog.downgrade();
        let last_idx = Rc::new(Cell::new(initial_policy_idx));
        let syncing = Rc::new(Cell::new(false));
        policy_row.connect_selected_notify(move |row| {
            if syncing.get() {
                return;
            }
            let sel = row.selected();
            if sel == last_idx.get() {
                return;
            }
            if let Some(&mode) = policy_modes.get(sel as usize) {
                let row_weak = row.downgrade();
                let dlg_ref = dlg_weak.clone();
                let last_cb = Rc::clone(&last_idx);
                let sync_cb = Rc::clone(&syncing);
                ctrl.modify_config(
                    move |c| c.platform.automatic_updates = mode,
                    move |res| match res {
                        Ok(_) => last_cb.set(sel),
                        Err(err) => {
                            if let Some(dlg) = dlg_ref.upgrade() {
                                dlg.add_toast(plain_toast(i18n::error_description(err.kind())));
                            }
                            if let Some(r) = row_weak.upgrade() {
                                sync_cb.set(true);
                                r.set_selected(last_cb.get());
                                sync_cb.set(false);
                            }
                        }
                    },
                );
            }
        });
    }
    updates_group.add(&policy_row);

    let notif_row = adw::SwitchRow::builder()
        .title(tr("Show Update Notifications"))
        .subtitle(tr(
            "Notify when a new ForgeCue release is available or ready to apply",
        ))
        .use_markup(false)
        .active(cfg.platform.show_update_notifications)
        .sensitive(!read_only)
        .build();
    connect_config_switch(&notif_row, controller, dialog, false, |c, active| {
        c.platform.show_update_notifications = active;
    });
    updates_group.add(&notif_row);
}

fn wire_update_action_button(
    action_btn: &gtk4::Button,
    engine: forgecue::Engine,
    row_weak: glib::WeakRef<adw::ActionRow>,
    dlg_weak: glib::WeakRef<adw::PreferencesDialog>,
    pending_flag: Rc<Cell<bool>>,
) {
    let btn_weak = action_btn.downgrade();
    action_btn.connect_clicked(move |btn| {
        btn.set_sensitive(false);
        if pending_flag.get() {
            trigger_update_download_and_apply(
                btn,
                engine.clone(),
                row_weak.clone(),
                btn_weak.clone(),
                dlg_weak.clone(),
            );
        } else {
            trigger_manual_update_check(
                btn,
                row_weak.clone(),
                btn_weak.clone(),
                dlg_weak.clone(),
                Rc::clone(&pending_flag),
            );
        }
    });
}

fn trigger_update_download_and_apply(
    btn: &gtk4::Button,
    engine: forgecue::Engine,
    row_weak: glib::WeakRef<adw::ActionRow>,
    btn_weak: glib::WeakRef<gtk4::Button>,
    dlg_weak: glib::WeakRef<adw::PreferencesDialog>,
) {
    let already_downloaded = updater::cached_update().is_some_and(|c| c.downloaded);
    if already_downloaded {
        btn.set_label(tr("Restarting…"));
        if let Some(row) = row_weak.upgrade() {
            row.set_subtitle(tr("Restarting to apply update…"));
        }
    } else {
        btn.set_label(tr("Downloading…"));
        if let Some(row) = row_weak.upgrade() {
            row.set_subtitle(tr("Downloading update…"));
        }
    }

    let row_prog = row_weak.clone();
    let btn_prog = btn_weak.clone();
    updater::download_and_apply_update(
        engine,
        move |pct| {
            if let Some(row) = row_prog.upgrade() {
                if pct >= 100 {
                    row.set_subtitle(tr("Restarting to apply update…"));
                } else {
                    let pct_str = pct.to_string();
                    row.set_subtitle(&tr_fmt(
                        tr("Downloading update… {percent}%"),
                        &[("percent", &pct_str)],
                    ));
                }
            }
            if let Some(b) = btn_prog.upgrade() {
                if pct >= 100 {
                    b.set_label(tr("Restarting…"));
                } else {
                    b.set_label(&format!("{pct}%"));
                }
            }
        },
        move |err| {
            if let Some(row) = row_weak.upgrade() {
                row.set_subtitle(&err);
            }
            if let Some(b) = btn_weak.upgrade() {
                b.set_label(update_action_label(updater::cached_update().as_ref()));
                b.set_sensitive(true);
            }
            if let Some(dlg) = dlg_weak.upgrade() {
                dlg.add_toast(plain_toast(&err));
            }
        },
    );
}

fn trigger_manual_update_check(
    btn: &gtk4::Button,
    row_weak: glib::WeakRef<adw::ActionRow>,
    btn_weak: glib::WeakRef<gtk4::Button>,
    dlg_weak: glib::WeakRef<adw::PreferencesDialog>,
    pending_done: Rc<Cell<bool>>,
) {
    btn.set_label(tr("Checking…"));
    if let Some(row) = row_weak.upgrade() {
        row.set_subtitle(tr("Checking for updates…"));
    }

    updater::check_for_updates(move |res| match res {
        Ok(Some(version)) => {
            let tag = updater::format_version_tag(&version);
            pending_done.set(true);
            let cached = updater::cached_update();
            let msg = if cached.as_ref().is_some_and(|u| u.downloaded) {
                tr_fmt(tr("Update ready to apply: {version}"), &[("version", &tag)])
            } else {
                tr_fmt(tr("Update available: {version}"), &[("version", &tag)])
            };
            if let Some(row) = row_weak.upgrade() {
                row.set_subtitle(&msg);
            }
            if let Some(b) = btn_weak.upgrade() {
                b.set_label(update_action_label(cached.as_ref()));
                b.add_css_class("suggested-action");
                b.set_sensitive(true);
            }
            if let Some(dlg) = dlg_weak.upgrade() {
                dlg.add_toast(plain_toast(&msg));
            }
        }
        Ok(None) => {
            pending_done.set(false);
            let msg = tr("You are running the latest version");
            if let Some(row) = row_weak.upgrade() {
                row.set_subtitle(msg);
            }
            if let Some(b) = btn_weak.upgrade() {
                b.set_label(tr("Check for Updates"));
                b.remove_css_class("suggested-action");
                b.set_sensitive(true);
            }
            if let Some(dlg) = dlg_weak.upgrade() {
                dlg.add_toast(plain_toast(msg));
            }
        }
        Err(err) => {
            if let Some(row) = row_weak.upgrade() {
                row.set_subtitle(&err);
            }
            if let Some(b) = btn_weak.upgrade() {
                b.set_label(tr("Check for Updates"));
                b.set_sensitive(true);
            }
            if let Some(dlg) = dlg_weak.upgrade() {
                dlg.add_toast(plain_toast(&err));
            }
        }
    });
}
