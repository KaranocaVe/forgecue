//! General preferences tab: GNOME Settings 48 3-Card Visual Style Picker, Language,
//! Inbox behavior, Desktop Notifications, and Synchronization settings.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use forgecue::{ForgeCueConfig, GroupBy, Language, OpenPreference, SortOrder};
use gtk4::glib;
use gtk4::prelude::*;
use libadwaita as adw;
use libadwaita::prelude::*;

use crate::i18n::{self, tr, trc};
use crate::state::{AppController, plain_toast};

use super::theme_preview::{StyleVariant, build_style_selector_row};
use super::{attach_config_status_banner, connect_config_switch, notifications};

pub(super) fn build_general_page(
    controller: AppController,
    dialog: &adw::PreferencesDialog,
    on_rebuild: Rc<dyn Fn()>,
) -> adw::PreferencesPage {
    let page = adw::PreferencesPage::builder()
        .name("general")
        .title(tr("General"))
        .icon_name("fc-settings-symbolic")
        .build();

    let snap = controller.snapshot();
    let read_only = attach_config_status_banner(&page, &snap.config_status);

    let cfg = controller.engine().config().get();
    page.add(&build_appearance_group(
        &cfg,
        controller.clone(),
        dialog,
        on_rebuild,
        read_only,
    ));
    page.add(&build_inbox_group(
        &cfg,
        controller.clone(),
        dialog,
        read_only,
    ));
    page.add(&notifications::build_desktop_notifications_group(
        &cfg,
        controller.clone(),
        dialog,
        read_only,
    ));
    page.add(&build_sync_group(&cfg, controller, dialog, read_only));
    page
}

fn build_appearance_group(
    cfg: &ForgeCueConfig,
    controller: AppController,
    dialog: &adw::PreferencesDialog,
    on_rebuild: Rc<dyn Fn()>,
    read_only: bool,
) -> adw::PreferencesGroup {
    let appearance = adw::PreferencesGroup::builder()
        .title(glib::markup_escape_text(tr("Appearance")))
        .build();

    appearance.add(&build_style_selector_row(
        &controller,
        dialog,
        StyleVariant::from_theme(cfg.ui.theme),
        read_only,
    ));

    let mut lang_labels: Vec<&str> = Vec::with_capacity(Language::ALL.len() + 1);
    lang_labels.push(tr("System Default"));
    for &lang in Language::ALL {
        lang_labels.push(lang.native_name());
    }
    let lang_items = gtk4::StringList::new(&lang_labels);
    let initial_lang_idx = language_to_combo_index(cfg.ui.language);
    let lang_row = adw::ComboRow::builder()
        .title(tr("Language"))
        .use_markup(false)
        .model(&lang_items)
        .selected(initial_lang_idx)
        .sensitive(!read_only)
        .build();
    {
        let ctrl = controller;
        let dlg_weak = dialog.downgrade();
        let last_idx = Rc::new(Cell::new(initial_lang_idx));
        let syncing = Rc::new(Cell::new(false));
        lang_row.connect_selected_notify(move |row| {
            if syncing.get() {
                return;
            }
            let sel = row.selected();
            if sel == last_idx.get() {
                return;
            }
            let next = combo_index_to_language(sel);
            let row_weak = row.downgrade();
            let dlg_ref = dlg_weak.clone();
            let ctrl_cb = ctrl.clone();
            let last_cb = Rc::clone(&last_idx);
            let sync_cb = Rc::clone(&syncing);
            let rebuild_cb = Rc::clone(&on_rebuild);
            ctrl.modify_config(
                move |c| c.ui.language = next,
                move |res| match res {
                    Ok(_) => {
                        last_cb.set(sel);
                        i18n::set_language(next);
                        ctrl_cb.notify_listeners();
                        rebuild_cb();
                    }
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
        });
    }
    appearance.add(&lang_row);
    appearance
}

fn build_inbox_group(
    cfg: &ForgeCueConfig,
    controller: AppController,
    dialog: &adw::PreferencesDialog,
    read_only: bool,
) -> adw::PreferencesGroup {
    let inbox_group = adw::PreferencesGroup::builder()
        .title(glib::markup_escape_text(tr("Inbox")))
        .build();

    let group_modes = [
        GroupBy::Repository,
        GroupBy::Date,
        GroupBy::Account,
        GroupBy::SourceCategory,
        GroupBy::Urgency,
    ];
    let group_labels: Vec<&str> = group_modes
        .iter()
        .map(|g| i18n::group_by_label(*g))
        .collect();
    let group_items = gtk4::StringList::new(&group_labels);
    let group_selected = group_modes
        .iter()
        .position(|g| *g == cfg.ui.group_by)
        .unwrap_or(0) as u32;
    let group_row = adw::ComboRow::builder()
        .title(tr("Group By"))
        .use_markup(false)
        .model(&group_items)
        .selected(group_selected)
        .sensitive(!read_only)
        .build();
    {
        let ctrl = controller.clone();
        let dlg_weak = dialog.downgrade();
        let last_idx = Rc::new(Cell::new(group_selected));
        let syncing = Rc::new(Cell::new(false));
        group_row.connect_selected_notify(move |row| {
            if syncing.get() {
                return;
            }
            let sel = row.selected();
            if sel == last_idx.get() {
                return;
            }
            if let Some(&mode) = group_modes.get(sel as usize) {
                let row_weak = row.downgrade();
                let dlg_ref = dlg_weak.clone();
                let ctrl_cb = ctrl.clone();
                let last_cb = Rc::clone(&last_idx);
                let sync_cb = Rc::clone(&syncing);
                ctrl.modify_config(
                    move |c| c.ui.group_by = mode,
                    move |res| match res {
                        Ok(_) => {
                            last_cb.set(sel);
                            ctrl_cb.notify_listeners();
                        }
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
    inbox_group.add(&group_row);

    let sort_modes = [
        SortOrder::Stabilized,
        SortOrder::UpdatedDesc,
        SortOrder::UpdatedAsc,
        SortOrder::UrgencyThenUpdated,
    ];
    let sort_labels: Vec<&str> = sort_modes
        .iter()
        .map(|s| i18n::sort_order_label(*s))
        .collect();
    let sort_items = gtk4::StringList::new(&sort_labels);
    let sort_selected = sort_modes
        .iter()
        .position(|s| *s == controller.ui_state().sort_order)
        .unwrap_or(0) as u32;
    let sort_row = adw::ComboRow::builder()
        .title(trc("preferences", "Sort Order"))
        .use_markup(false)
        .model(&sort_items)
        .selected(sort_selected)
        .build();
    {
        let ctrl = controller.clone();
        sort_row.connect_selected_notify(move |row| {
            if let Some(&order) = sort_modes.get(row.selected() as usize) {
                ctrl.set_sort_order(order);
            }
        });
    }
    inbox_group.add(&sort_row);

    let done_on_open = adw::SwitchRow::builder()
        .title(tr("Mark as Done on Open"))
        .use_markup(false)
        .active(cfg.settings.mark_as_done_on_open)
        .sensitive(!read_only)
        .build();
    connect_config_switch(
        &done_on_open,
        controller.clone(),
        dialog,
        false,
        |c, active| c.settings.mark_as_done_on_open = active,
    );
    inbox_group.add(&done_on_open);

    let detailed_row = adw::SwitchRow::builder()
        .title(tr("Detailed Enrichment"))
        .subtitle(tr("Fetch CI checks, reviews, and labels"))
        .use_markup(false)
        .active(cfg.settings.detailed_notifications)
        .sensitive(!read_only)
        .build();
    connect_config_switch(
        &detailed_row,
        controller.clone(),
        dialog,
        false,
        |c, active| c.settings.detailed_notifications = active,
    );
    inbox_group.add(&detailed_row);

    let participating_row = adw::SwitchRow::builder()
        .title(tr("Participating Only"))
        .use_markup(false)
        .active(cfg.settings.participating)
        .sensitive(!read_only)
        .build();
    connect_config_switch(
        &participating_row,
        controller,
        dialog,
        false,
        |c, active| {
            c.settings.participating = active;
        },
    );
    inbox_group.add(&participating_row);

    inbox_group
}

fn build_sync_group(
    cfg: &ForgeCueConfig,
    controller: AppController,
    dialog: &adw::PreferencesDialog,
    read_only: bool,
) -> adw::PreferencesGroup {
    let sync_group = adw::PreferencesGroup::builder()
        .title(glib::markup_escape_text(tr("Synchronization")))
        .build();

    let initial_mins = (cfg.settings.fetch_interval_ms / 60_000).clamp(1, 60);
    let interval_adj = gtk4::Adjustment::new(initial_mins as f64, 1.0, 60.0, 1.0, 5.0, 0.0);
    let interval_row = adw::SpinRow::builder()
        .title(tr("Fetch Interval (minutes)"))
        .subtitle(tr("Background polling interval (1–60 minutes)"))
        .use_markup(false)
        .adjustment(&interval_adj)
        .numeric(true)
        .sensitive(!read_only)
        .build();
    wire_interval_spin_row(&interval_row, initial_mins, controller.clone(), dialog);
    sync_group.add(&interval_row);

    let open_items = gtk4::StringList::new(&[
        i18n::open_preference_label(OpenPreference::Foreground),
        i18n::open_preference_label(OpenPreference::Background),
    ]);
    let initial_open_idx = match cfg.platform.open_links {
        OpenPreference::Background => 1,
        _ => 0,
    };
    let open_row = adw::ComboRow::builder()
        .title(tr("Open Links In"))
        .use_markup(false)
        .model(&open_items)
        .selected(initial_open_idx)
        .sensitive(!read_only)
        .build();
    {
        let ctrl = controller;
        let dlg_weak = dialog.downgrade();
        let last_idx = Rc::new(Cell::new(initial_open_idx));
        let syncing = Rc::new(Cell::new(false));
        open_row.connect_selected_notify(move |row| {
            if syncing.get() {
                return;
            }
            let sel = row.selected();
            if sel == last_idx.get() {
                return;
            }
            let pref = if sel == 1 {
                OpenPreference::Background
            } else {
                OpenPreference::Foreground
            };
            let row_weak = row.downgrade();
            let dlg_ref = dlg_weak.clone();
            let last_cb = Rc::clone(&last_idx);
            let sync_cb = Rc::clone(&syncing);
            ctrl.modify_config(
                move |c| c.platform.open_links = pref,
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
        });
    }
    sync_group.add(&open_row);

    sync_group
}

fn wire_interval_spin_row(
    interval_row: &adw::SpinRow,
    initial_mins: u64,
    ctrl: AppController,
    dialog: &adw::PreferencesDialog,
) {
    let dlg_weak = dialog.downgrade();
    let last_mins = Rc::new(Cell::new(initial_mins));
    let syncing = Rc::new(Cell::new(false));
    let generation = Rc::new(Cell::new(0_u64));
    let pending_source: Rc<RefCell<Option<glib::SourceId>>> = Rc::new(RefCell::new(None));

    let pending_destroy = Rc::clone(&pending_source);
    interval_row.connect_destroy(move |_| {
        if let Some(src) = pending_destroy.borrow_mut().take() {
            src.remove();
        }
    });

    interval_row.connect_value_notify(move |row| {
        if syncing.get() {
            return;
        }
        if let Some(src) = pending_source.borrow_mut().take() {
            src.remove();
        }
        let mins = row.value().round().clamp(1.0, 60.0) as u64;
        let next_gen = generation.get().wrapping_add(1);
        generation.set(next_gen);

        let row_weak = row.downgrade();
        let dlg_ref = dlg_weak.clone();
        let ctrl_cb = ctrl.clone();
        let last_cb = Rc::clone(&last_mins);
        let sync_cb = Rc::clone(&syncing);
        let gen_cb = Rc::clone(&generation);
        let pending_cb = Rc::clone(&pending_source);

        let source_id = glib::timeout_add_local_once(Duration::from_millis(250), move || {
            let _ = pending_cb.borrow_mut().take();
            if gen_cb.get() != next_gen || mins == last_cb.get() {
                return;
            }
            let gen_done = Rc::clone(&gen_cb);
            ctrl_cb.modify_config(
                move |c| c.settings.fetch_interval_ms = mins * 60_000,
                move |res| match res {
                    Ok(_) => {
                        if gen_done.get() == next_gen {
                            last_cb.set(mins);
                        }
                    }
                    Err(err) => {
                        if let Some(dlg) = dlg_ref.upgrade() {
                            dlg.add_toast(plain_toast(i18n::error_description(err.kind())));
                        }
                        if gen_done.get() == next_gen
                            && let Some(r) = row_weak.upgrade()
                        {
                            sync_cb.set(true);
                            r.set_value(last_cb.get() as f64);
                            sync_cb.set(false);
                        }
                    }
                },
            );
        });
        *pending_source.borrow_mut() = Some(source_id);
    });
}

fn language_to_combo_index(lang: Option<Language>) -> u32 {
    lang.and_then(|target| Language::ALL.iter().position(|&l| l == target))
        .map_or(0, |idx| (idx + 1) as u32)
}

fn combo_index_to_language(idx: u32) -> Option<Language> {
    if idx == 0 {
        None
    } else {
        Language::ALL.get((idx - 1) as usize).copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn language_combo_index_roundtrip_covers_all_twelve_languages() {
        assert_eq!(language_to_combo_index(None), 0);
        assert_eq!(combo_index_to_language(0), None);
        assert_eq!(Language::ALL.len(), 12);

        for (pos, &lang) in Language::ALL.iter().enumerate() {
            let expected_idx = (pos + 1) as u32;
            assert_eq!(language_to_combo_index(Some(lang)), expected_idx);
            assert_eq!(combo_index_to_language(expected_idx), Some(lang));
        }
        assert_eq!(combo_index_to_language(999), None);
    }
}
