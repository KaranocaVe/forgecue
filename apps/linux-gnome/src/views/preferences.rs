//! Canonical GNOME 48 `adw::PreferencesDialog` (`640×690`, `search-enabled = true`) with 4 short tabs:
//! 1. `General` (GNOME Settings 48 3-Card Visual Style Picker, Inbox, Desktop Notifications,
//!    Synchronization)
//! 2. `Filters` (Visibility, Include/Exclude search tokens in Libadwaita 1.7 `adw::WrapBox`)
//! 3. `Accounts` (Activatable rows with bespoke provider icons pushing native `AdwNavigationPage`
//!    subpages via `dialog.push_subpage(...)` + bottom `AdwButtonRow("Add Account…")`)
//! 4. `Advanced` (`.property` config diagnostics, Gitify import, 3-level reset with destructive
//!    `AdwButtonRow("Reset Everything…")` & `AdwAlertDialog`)

use std::cell::{Cell, RefCell};
use std::f64::consts::FRAC_PI_2;
use std::rc::{Rc, Weak};

use forgecue::{
    Account, AccountDeliveryPolicy, AuthMethod, AutomaticUpdates, ForgeCueConfig, GroupBy,
    Language, OpenPreference, SearchToken, SortOrder, Theme, Urgency,
};
use gtk4::cairo;
use gtk4::gio;
use gtk4::glib;
use gtk4::prelude::*;
use libadwaita as adw;
use libadwaita::prelude::*;

use crate::i18n::{self, tr};
use crate::icons;
use crate::runtime;
use crate::state::{AppController, plain_toast};
use crate::style;
use crate::updater;

struct BuiltPages {
    pages: Vec<adw::PreferencesPage>,
    _accounts_rebuilder: Rc<dyn Fn()>,
}

/// Construct a canonical `640×690` `adw::PreferencesDialog` ready to present on the main window.
pub fn build_preferences_dialog(
    controller: AppController,
    on_open_add_account: Rc<dyn Fn()>,
) -> adw::PreferencesDialog {
    let dialog = adw::PreferencesDialog::builder()
        .title(tr("Preferences", "偏好设置"))
        .content_width(640)
        .content_height(690)
        .search_enabled(true)
        .build();

    type RebuildCallback = Rc<dyn Fn()>;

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
        let dlg = dialog.clone();
        let pages_ref = Rc::clone(&pages);
        let open_add = on_open_add_account;
        let on_rebuild = Rc::clone(&trigger_rebuild);

        Rc::new(move || {
            let active_page_name = dlg.visible_page_name();
            dlg.set_title(tr("Preferences", "偏好设置"));

            let old_state = pages_ref.borrow_mut().take();
            if let Some(old) = old_state {
                for p in old.pages {
                    dlg.remove(&p);
                }
            }

            let (accounts_page, accounts_rebuilder) =
                build_accounts_page(ctrl.clone(), dlg.clone(), Rc::clone(&open_add));
            let new_pages = vec![
                build_general_page(ctrl.clone(), dlg.clone(), Rc::clone(&on_rebuild)),
                build_filters_page(ctrl.clone(), dlg.clone()),
                accounts_page,
                build_advanced_page(ctrl.clone(), dlg.clone(), Rc::clone(&on_rebuild)),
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
    dialog
}

/// Push an account's detail subpage onto a presented `adw::PreferencesDialog` (used by `--screenshot-demo`).
pub fn push_account_detail_for_demo(
    dialog: &adw::PreferencesDialog,
    controller: AppController,
    account: &Account,
) {
    let subpage = build_account_detail_subpage(account, controller, dialog.clone(), Rc::new(|| {}));
    dialog.push_subpage(&subpage);
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum StyleVariant {
    System,
    Light,
    Dark,
}

impl StyleVariant {
    fn from_theme(theme: Theme) -> Self {
        match theme {
            Theme::Light | Theme::LightColorblind | Theme::LightTritanopia => Self::Light,
            Theme::Dark | Theme::DarkColorblind | Theme::DarkTritanopia | Theme::DarkDimmed => {
                Self::Dark
            }
            _ => Self::System,
        }
    }

    fn to_theme(self) -> Theme {
        match self {
            Self::System => Theme::System,
            Self::Light => Theme::Light,
            Self::Dark => Theme::Dark,
        }
    }

    fn label(self) -> &'static str {
        i18n::theme_label(self.to_theme())
    }
}

fn connect_config_switch<F>(
    row: &adw::SwitchRow,
    controller: AppController,
    dialog: adw::PreferencesDialog,
    notify_ui: bool,
    mutator: F,
) where
    F: Fn(&mut ForgeCueConfig, bool) + 'static,
{
    let syncing = Rc::new(Cell::new(false));
    row.connect_active_notify(move |r| {
        if syncing.get() {
            return;
        }
        let active = r.is_active();
        match controller.engine().config().modify(|c| mutator(c, active)) {
            Ok(_) => {
                if notify_ui {
                    controller.notify_listeners();
                }
            }
            Err(err) => {
                dialog.add_toast(plain_toast(err.message()));
                syncing.set(true);
                r.set_active(!active);
                syncing.set(false);
            }
        }
    });
}

fn build_general_page(
    controller: AppController,
    dialog: adw::PreferencesDialog,
    on_rebuild: Rc<dyn Fn()>,
) -> adw::PreferencesPage {
    let page = adw::PreferencesPage::builder()
        .name("general")
        .title(tr("General", "常规"))
        .icon_name("fc-settings-symbolic")
        .build();

    let cfg = controller.engine().config().get();

    // ---- Appearance group (GNOME Settings 48 3-Card Visual Style Picker + Language) ----
    let appearance = adw::PreferencesGroup::builder()
        .title(tr("Appearance", "外观"))
        .build();

    appearance.add(&build_style_selector_row(
        controller.clone(),
        dialog.clone(),
        StyleVariant::from_theme(cfg.ui.theme),
    ));

    let lang_items =
        gtk4::StringList::new(&[tr("System Default", "跟随系统语言"), "English", "简体中文"]);
    let initial_lang_idx = match cfg.ui.language {
        None => 0,
        Some(Language::En) => 1,
        Some(Language::ZhHans) => 2,
        _ => 0,
    };
    let lang_row = adw::ComboRow::builder()
        .title(tr("Language", "语言"))
        .model(&lang_items)
        .selected(initial_lang_idx)
        .build();
    {
        let ctrl = controller.clone();
        let dlg = dialog.clone();
        let rebuild = on_rebuild;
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
            let next = match sel {
                1 => Some(Language::En),
                2 => Some(Language::ZhHans),
                _ => None,
            };
            match ctrl.engine().config().modify(|c| c.ui.language = next) {
                Ok(_) => {
                    last_idx.set(sel);
                    i18n::set_language(next);
                    ctrl.notify_listeners();
                    rebuild();
                }
                Err(err) => {
                    dlg.add_toast(plain_toast(err.message()));
                    syncing.set(true);
                    row.set_selected(last_idx.get());
                    syncing.set(false);
                }
            }
        });
    }
    appearance.add(&lang_row);
    page.add(&appearance);

    // ---- Inbox group (concise GNOME Settings 48 rhythm — zero filler subtitles) ----
    let inbox_group = adw::PreferencesGroup::builder()
        .title(tr("Inbox", "收件箱"))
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
    let group_model = gtk4::StringList::new(&group_labels);
    let group_selected = group_modes
        .iter()
        .position(|g| *g == cfg.ui.group_by)
        .unwrap_or(0) as u32;
    let group_row = adw::ComboRow::builder()
        .title(tr("Group By", "分组方式"))
        .model(&group_model)
        .selected(group_selected)
        .build();
    {
        let ctrl = controller.clone();
        let dlg = dialog.clone();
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
                match ctrl.engine().config().modify(|c| c.ui.group_by = mode) {
                    Ok(_) => {
                        last_idx.set(sel);
                        ctrl.notify_listeners();
                    }
                    Err(err) => {
                        dlg.add_toast(plain_toast(err.message()));
                        syncing.set(true);
                        row.set_selected(last_idx.get());
                        syncing.set(false);
                    }
                }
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
    let sort_model = gtk4::StringList::new(&sort_labels);
    let sort_selected = sort_modes
        .iter()
        .position(|s| *s == controller.ui_state().sort_order)
        .unwrap_or(0) as u32;
    let sort_row = adw::ComboRow::builder()
        .title(tr("Sort Order", "排序顺序"))
        .model(&sort_model)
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
        .title(tr("Mark as Done on Open", "打开时标为完成"))
        .active(cfg.settings.mark_as_done_on_open)
        .build();
    connect_config_switch(
        &done_on_open,
        controller.clone(),
        dialog.clone(),
        false,
        |c, active| c.settings.mark_as_done_on_open = active,
    );
    inbox_group.add(&done_on_open);

    let detailed_row = adw::SwitchRow::builder()
        .title(tr("Detailed Enrichment", "富信息详情抓取"))
        .subtitle(tr(
            "Fetch CI checks, reviews, and labels",
            "获取 CI 检查、评审与标签详情",
        ))
        .active(cfg.settings.detailed_notifications)
        .build();
    connect_config_switch(
        &detailed_row,
        controller.clone(),
        dialog.clone(),
        false,
        |c, active| c.settings.detailed_notifications = active,
    );
    inbox_group.add(&detailed_row);

    let participating_row = adw::SwitchRow::builder()
        .title(tr("Participating Only", "仅同步参与的会话"))
        .active(cfg.settings.participating)
        .build();
    connect_config_switch(
        &participating_row,
        controller.clone(),
        dialog.clone(),
        false,
        |c, active| c.settings.participating = active,
    );
    inbox_group.add(&participating_row);
    page.add(&inbox_group);

    // ---- Desktop Notifications group (honest GNOME UX: only controls backed by gio::Notification) ----
    let alerts_group = adw::PreferencesGroup::builder()
        .title(tr("Desktop Notifications", "桌面通知"))
        .description(tr(
            "Delivered through GNOME desktop notifications with quick actions",
            "通过 GNOME 系统通知发送，并支持快捷操作",
        ))
        .build();

    let os_alerts = adw::SwitchRow::builder()
        .title(tr("Show Desktop Notifications", "显示系统通知"))
        .active(cfg.platform.show_notifications)
        .build();
    connect_config_switch(
        &os_alerts,
        controller.clone(),
        dialog.clone(),
        false,
        |c, active| c.platform.show_notifications = active,
    );
    alerts_group.add(&os_alerts);
    page.add(&alerts_group);

    // ---- Synchronization group ----
    let sync_group = adw::PreferencesGroup::builder()
        .title(tr("Synchronization", "同步"))
        .build();

    let initial_mins = (cfg.settings.fetch_interval_ms / 60_000).clamp(1, 60);
    let interval_adj = gtk4::Adjustment::new(initial_mins as f64, 1.0, 60.0, 1.0, 5.0, 0.0);
    let interval_row = adw::SpinRow::builder()
        .title(tr("Fetch Interval (minutes)", "同步间隔（分钟）"))
        .subtitle(tr(
            "Background polling interval (1–60 minutes)",
            "后台轮询周期（1–60 分钟）",
        ))
        .adjustment(&interval_adj)
        .numeric(true)
        .build();
    {
        let ctrl = controller.clone();
        let dlg = dialog.clone();
        let last_mins = Rc::new(Cell::new(initial_mins));
        let syncing = Rc::new(Cell::new(false));
        interval_row.connect_value_notify(move |row| {
            if syncing.get() {
                return;
            }
            let mins = row.value().round().clamp(1.0, 60.0) as u64;
            if mins == last_mins.get() {
                return;
            }
            match ctrl
                .engine()
                .config()
                .modify(|c| c.settings.fetch_interval_ms = mins * 60_000)
            {
                Ok(_) => last_mins.set(mins),
                Err(err) => {
                    dlg.add_toast(plain_toast(err.message()));
                    syncing.set(true);
                    row.set_value(last_mins.get() as f64);
                    syncing.set(false);
                }
            }
        });
    }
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
        .title(tr("Open Links In", "链接打开方式"))
        .model(&open_items)
        .selected(initial_open_idx)
        .build();
    {
        let ctrl = controller;
        let dlg = dialog;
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
            match ctrl
                .engine()
                .config()
                .modify(|c| c.platform.open_links = pref)
            {
                Ok(_) => last_idx.set(sel),
                Err(err) => {
                    dlg.add_toast(plain_toast(err.message()));
                    syncing.set(true);
                    row.set_selected(last_idx.get());
                    syncing.set(false);
                }
            }
        });
    }
    sync_group.add(&open_row);

    page.add(&sync_group);
    page
}

/// Build GNOME Settings 48–style 3-Card Visual Style Picker (`Follow System` / `Light` / `Dark`).
fn build_style_selector_row(
    controller: AppController,
    dialog: adw::PreferencesDialog,
    active_variant: StyleVariant,
) -> adw::PreferencesRow {
    let row = adw::PreferencesRow::builder()
        .title(tr("Color Scheme", "配色方案"))
        .activatable(false)
        .selectable(false)
        .focusable(false)
        .build();

    let hbox = gtk4::Box::new(gtk4::Orientation::Horizontal, 16);
    hbox.set_homogeneous(true);
    hbox.add_css_class("fc-style-picker-box");

    let variants = [
        StyleVariant::System,
        StyleVariant::Light,
        StyleVariant::Dark,
    ];
    let last_variant = Rc::new(Cell::new(active_variant));
    let syncing = Rc::new(Cell::new(false));
    let entries: Rc<RefCell<Vec<(StyleVariant, gtk4::ToggleButton, gtk4::Label)>>> =
        Rc::new(RefCell::new(Vec::new()));
    let mut first_btn: Option<gtk4::ToggleButton> = None;

    for variant in variants {
        let is_selected = variant == active_variant;
        let card_col = gtk4::Box::new(gtk4::Orientation::Vertical, 8);
        card_col.set_halign(gtk4::Align::Center);

        let area = gtk4::DrawingArea::new();
        area.set_content_width(144);
        area.set_content_height(84);
        area.set_draw_func(move |_area, cr, width, height| {
            draw_style_preview(cr, f64::from(width), f64::from(height), variant);
        });

        let btn = gtk4::ToggleButton::new();
        btn.add_css_class("fc-style-preview-btn");
        btn.set_overflow(gtk4::Overflow::Hidden);
        btn.set_halign(gtk4::Align::Center);
        btn.set_child(Some(&area));
        btn.set_tooltip_text(Some(variant.label()));
        if let Some(ref leader) = first_btn {
            btn.set_group(Some(leader));
        } else {
            first_btn = Some(btn.clone());
        }
        btn.set_active(is_selected);

        let caption = gtk4::Label::new(Some(variant.label()));
        caption.set_halign(gtk4::Align::Center);
        if is_selected {
            caption.add_css_class("caption-heading");
        } else {
            caption.add_css_class("caption");
        }

        entries
            .borrow_mut()
            .push((variant, btn.clone(), caption.clone()));

        let ctrl = controller.clone();
        let dlg = dialog.clone();
        let last_var = Rc::clone(&last_variant);
        let sync_flag = Rc::clone(&syncing);
        let entries_ref = Rc::clone(&entries);
        btn.connect_toggled(move |toggle| {
            if sync_flag.get() || !toggle.is_active() {
                return;
            }
            if variant == last_var.get() {
                return;
            }
            let next = variant.to_theme();
            match ctrl.engine().config().modify(|c| c.ui.theme = next) {
                Ok(_) => {
                    last_var.set(variant);
                    let list = entries_ref.borrow().clone();
                    for (v, _, lbl) in list {
                        if v == variant {
                            lbl.remove_css_class("caption");
                            lbl.add_css_class("caption-heading");
                        } else {
                            lbl.remove_css_class("caption-heading");
                            lbl.add_css_class("caption");
                        }
                    }
                    style::apply_theme(next);
                    ctrl.notify_listeners();
                }
                Err(err) => {
                    dlg.add_toast(plain_toast(err.message()));
                    let prev = last_var.get();
                    sync_flag.set(true);
                    let list = entries_ref.borrow().clone();
                    for (v, b, lbl) in list {
                        let is_prev = v == prev;
                        if is_prev && !b.is_active() {
                            b.set_active(true);
                        }
                        if is_prev {
                            lbl.remove_css_class("caption");
                            lbl.add_css_class("caption-heading");
                        } else {
                            lbl.remove_css_class("caption-heading");
                            lbl.add_css_class("caption");
                        }
                    }
                    sync_flag.set(false);
                }
            }
        });

        card_col.append(&btn);
        card_col.append(&caption);
        hbox.append(&card_col);
    }

    row.set_child(Some(&hbox));
    row
}

fn draw_style_preview(cr: &cairo::Context, w: f64, h: f64, variant: StyleVariant) {
    // Clip cleanly to the button's inner rounded frame so corners stay razor-crisp inside the ring.
    let _ = cr.save();
    rounded_rect(cr, 0.0, 0.0, w, h, 9.0);
    cr.clip();

    match variant {
        StyleVariant::Light => draw_gnome_desktop_preview(cr, w, h, false),
        StyleVariant::Dark => draw_gnome_desktop_preview(cr, w, h, true),
        StyleVariant::System => {
            let mid = (w * 0.5).round();

            let _ = cr.save();
            cr.rectangle(0.0, 0.0, mid, h);
            cr.clip();
            draw_gnome_desktop_preview(cr, w, h, false);
            let _ = cr.restore();

            let _ = cr.save();
            cr.rectangle(mid, 0.0, w - mid, h);
            cr.clip();
            draw_gnome_desktop_preview(cr, w, h, true);
            let _ = cr.restore();

            // Crisp seam separating the Light and Dark halves
            cr.set_source_rgba(1.0, 1.0, 1.0, 0.24);
            cr.set_line_width(1.0);
            cr.move_to(mid + 0.5, 0.0);
            cr.line_to(mid + 0.5, h);
            let _ = cr.stroke();
        }
    }

    let _ = cr.restore();
}

fn draw_gnome_desktop_preview(cr: &cairo::Context, w: f64, h: f64, dark: bool) {
    // 1. Authentic GNOME 48 Adwaita wallpaper backdrop
    let bg_grad = cairo::LinearGradient::new(0.0, 0.0, w, h);
    if dark {
        bg_grad.add_color_stop_rgb(0.0, 0.145, 0.245, 0.395);
        bg_grad.add_color_stop_rgb(1.0, 0.075, 0.125, 0.220);
    } else {
        bg_grad.add_color_stop_rgb(0.0, 0.545, 0.765, 0.965);
        bg_grad.add_color_stop_rgb(1.0, 0.235, 0.530, 0.885);
    }
    let _ = cr.set_source(&bg_grad);
    cr.rectangle(0.0, 0.0, w, h);
    let _ = cr.fill();

    // Soft abstract Adwaita geometric ribbon across wallpaper
    let _ = cr.save();
    cr.arc(w * 0.85, h * 0.12, w * 0.52, 0.0, std::f64::consts::TAU);
    if dark {
        cr.set_source_rgba(0.32, 0.56, 0.86, 0.16);
    } else {
        cr.set_source_rgba(1.0, 1.0, 1.0, 0.18);
    }
    let _ = cr.fill();
    let _ = cr.restore();

    // 2. Miniature GNOME Shell top bar
    cr.set_source_rgba(0.07, 0.08, 0.10, if dark { 0.82 } else { 0.68 });
    cr.rectangle(0.0, 0.0, w, 9.0);
    let _ = cr.fill();

    // Center clock pill + workspace pill in top bar
    cr.set_source_rgba(1.0, 1.0, 1.0, 0.78);
    rounded_rect(cr, (w - 18.0) * 0.5, 3.0, 18.0, 3.0, 1.5);
    let _ = cr.fill();
    cr.set_source_rgba(1.0, 1.0, 1.0, 0.55);
    rounded_rect(cr, 6.0, 3.0, 8.0, 3.0, 1.5);
    let _ = cr.fill();

    // 3. Miniature 3-pane ForgeCue window centered on the wallpaper
    let wx = 12.0;
    let wy = 15.0;
    let ww = w - 24.0;
    let wh = h - 23.0;
    let radius = 5.5;

    // Soft window drop shadow
    cr.set_source_rgba(0.0, 0.0, 0.0, if dark { 0.42 } else { 0.22 });
    rounded_rect(cr, wx, wy + 2.0, ww, wh, radius);
    let _ = cr.fill();

    // Clip to miniature window rounded frame
    let _ = cr.save();
    rounded_rect(cr, wx, wy, ww, wh, radius);
    cr.clip();

    let pane1_w = (ww * 0.24).round();
    let pane2_w = (ww * 0.31).round();
    let pane3_x = wx + pane1_w + pane2_w;
    let pane3_w = ww - pane1_w - pane2_w;

    // 3-tone Adwaita surface gradation: --sidebar -> --secondary-sidebar -> --window
    let (p1, p2, p3) = if dark {
        (
            (0.180, 0.180, 0.196),
            (0.157, 0.157, 0.173),
            (0.133, 0.133, 0.149),
        )
    } else {
        (
            (0.922, 0.922, 0.929),
            (0.953, 0.953, 0.961),
            (0.980, 0.980, 0.984),
        )
    };
    let (ink_hi, ink_mid, ink_lo, accent, card_bg, sep_rgba) = if dark {
        (
            (0.92, 0.92, 0.94, 0.85),
            (0.84, 0.84, 0.88, 0.42),
            (0.78, 0.78, 0.84, 0.22),
            (0.471, 0.682, 0.929, 0.95),
            (0.205, 0.205, 0.224, 1.0),
            (1.0, 1.0, 1.0, 0.08),
        )
    } else {
        (
            (0.14, 0.14, 0.18, 0.72),
            (0.20, 0.20, 0.24, 0.34),
            (0.24, 0.24, 0.28, 0.18),
            (0.208, 0.518, 0.894, 0.95),
            (1.0, 1.0, 1.0, 1.0),
            (0.0, 0.0, 0.0, 0.08),
        )
    };

    // Pane 1: Sidebar
    cr.set_source_rgb(p1.0, p1.1, p1.2);
    cr.rectangle(wx, wy, pane1_w, wh);
    let _ = cr.fill();

    // Active nav row highlight in sidebar
    cr.set_source_rgba(ink_lo.0, ink_lo.1, ink_lo.2, if dark { 0.22 } else { 0.14 });
    rounded_rect(cr, wx + 3.0, wy + 13.0, pane1_w - 6.0, 8.0, 2.5);
    let _ = cr.fill();

    for i in 0..4 {
        let ry = wy + 13.5 + f64::from(i) * 9.5;
        let bar_w = if i == 0 {
            pane1_w - 11.0
        } else {
            pane1_w - 13.0
        };
        if i == 0 {
            cr.set_source_rgba(ink_hi.0, ink_hi.1, ink_hi.2, ink_hi.3 * 0.7);
        } else {
            cr.set_source_rgba(ink_mid.0, ink_mid.1, ink_mid.2, ink_mid.3);
        }
        rounded_rect(cr, wx + 5.5, ry, bar_w.max(6.0), 2.8, 1.4);
        let _ = cr.fill();
    }

    // Pane 2: Inbox List
    cr.set_source_rgb(p2.0, p2.1, p2.2);
    cr.rectangle(wx + pane1_w, wy, pane2_w, wh);
    let _ = cr.fill();

    // Selected notification row highlight
    cr.set_source_rgba(ink_lo.0, ink_lo.1, ink_lo.2, if dark { 0.24 } else { 0.14 });
    rounded_rect(cr, wx + pane1_w + 3.0, wy + 11.0, pane2_w - 6.0, 13.5, 3.0);
    let _ = cr.fill();

    for i in 0..3 {
        let ry = wy + 14.0 + f64::from(i) * 14.5;
        // Accent unread dot
        cr.set_source_rgba(accent.0, accent.1, accent.2, accent.3);
        cr.arc(
            wx + pane1_w + 6.5,
            ry + 1.5,
            1.5,
            0.0,
            std::f64::consts::TAU,
        );
        let _ = cr.fill();

        // Title & metadata miniature bars
        cr.set_source_rgba(ink_hi.0, ink_hi.1, ink_hi.2, ink_hi.3 * 0.72);
        rounded_rect(cr, wx + pane1_w + 10.0, ry, pane2_w - 15.0, 2.6, 1.2);
        let _ = cr.fill();

        cr.set_source_rgba(ink_mid.0, ink_mid.1, ink_mid.2, ink_mid.3);
        rounded_rect(
            cr,
            wx + pane1_w + 10.0,
            ry + 4.8,
            (pane2_w - 20.0).max(8.0),
            2.0,
            1.0,
        );
        let _ = cr.fill();
    }

    // Pane 3: Open Editorial Detail Reader
    cr.set_source_rgb(p3.0, p3.1, p3.2);
    cr.rectangle(pane3_x, wy, pane3_w, wh);
    let _ = cr.fill();

    // Subtle close circle button top-right
    cr.set_source_rgba(ink_mid.0, ink_mid.1, ink_mid.2, ink_mid.3);
    cr.arc(wx + ww - 6.5, wy + 5.5, 2.0, 0.0, std::f64::consts::TAU);
    let _ = cr.fill();

    // Open title bar + 2 prose lines directly on canvas
    let tx = pane3_x + 7.0;
    let tw = pane3_w - 14.0;
    cr.set_source_rgba(ink_hi.0, ink_hi.1, ink_hi.2, ink_hi.3);
    rounded_rect(cr, tx, wy + 12.5, tw * 0.82, 3.4, 1.5);
    let _ = cr.fill();

    cr.set_source_rgba(ink_mid.0, ink_mid.1, ink_mid.2, ink_mid.3);
    rounded_rect(cr, tx, wy + 19.5, tw, 2.1, 1.0);
    let _ = cr.fill();
    rounded_rect(cr, tx, wy + 23.8, tw * 0.74, 2.1, 1.0);
    let _ = cr.fill();

    // Miniature .pill CTA + circular copy icon
    cr.set_source_rgba(accent.0, accent.1, accent.2, accent.3);
    rounded_rect(cr, tx, wy + 29.8, 17.0, 5.2, 2.6);
    let _ = cr.fill();
    cr.set_source_rgba(ink_lo.0, ink_lo.1, ink_lo.2, ink_lo.3 * 1.4);
    cr.arc(tx + 22.5, wy + 32.4, 2.6, 0.0, std::f64::consts::TAU);
    let _ = cr.fill();

    // Miniature boxed-list card at bottom of detail reader
    cr.set_source_rgba(card_bg.0, card_bg.1, card_bg.2, card_bg.3);
    rounded_rect(cr, tx, wy + 39.5, tw, 16.5, 3.2);
    let _ = cr.fill();
    cr.set_source_rgba(ink_mid.0, ink_mid.1, ink_mid.2, ink_mid.3);
    rounded_rect(cr, tx + 4.0, wy + 44.0, tw * 0.56, 2.2, 1.0);
    let _ = cr.fill();
    rounded_rect(cr, tx + 4.0, wy + 49.5, tw * 0.42, 2.0, 1.0);
    let _ = cr.fill();

    // Vertical hairline dividers between the 3 panes
    cr.set_source_rgba(sep_rgba.0, sep_rgba.1, sep_rgba.2, sep_rgba.3);
    cr.set_line_width(1.0);
    cr.move_to(wx + pane1_w + 0.5, wy);
    cr.line_to(wx + pane1_w + 0.5, wy + wh);
    cr.move_to(pane3_x + 0.5, wy);
    cr.line_to(pane3_x + 0.5, wy + wh);
    let _ = cr.stroke();

    let _ = cr.restore();

    // Outer subtle miniature window frame border
    cr.set_source_rgba(
        if dark { 1.0 } else { 0.0 },
        if dark { 1.0 } else { 0.0 },
        if dark { 1.0 } else { 0.0 },
        if dark { 0.14 } else { 0.12 },
    );
    cr.set_line_width(0.8);
    rounded_rect(cr, wx + 0.4, wy + 0.4, ww - 0.8, wh - 0.8, radius);
    let _ = cr.stroke();
}

fn rounded_rect(cr: &cairo::Context, x: f64, y: f64, w: f64, h: f64, r: f64) {
    let r = r.min(w * 0.5).min(h * 0.5);
    cr.new_sub_path();
    cr.arc(x + w - r, y + r, r, -FRAC_PI_2, 0.0);
    cr.arc(x + w - r, y + h - r, r, 0.0, FRAC_PI_2);
    cr.arc(x + r, y + h - r, r, FRAC_PI_2, std::f64::consts::PI);
    cr.arc(x + r, y + r, r, std::f64::consts::PI, 3.0 * FRAC_PI_2);
    cr.close_path();
}

fn build_filters_page(
    controller: AppController,
    dialog: adw::PreferencesDialog,
) -> adw::PreferencesPage {
    let page = adw::PreferencesPage::builder()
        .name("filters")
        .title(tr("Filters", "筛选器"))
        .icon_name("fc-filter-symbolic")
        .build();

    let cfg = controller.engine().config().get();

    let quick_group = adw::PreferencesGroup::builder()
        .title(tr("Visibility", "可见性过滤"))
        .build();

    let hide_bots = adw::SwitchRow::builder()
        .title(tr("Hide Bot Notifications", "隐藏机器人通知"))
        .subtitle(tr(
            "Filter Dependabot, Renovate, and other bot-authored events without hiding alerts",
            "过滤 Dependabot、Renovate 等机器人通知，同时保留告警",
        ))
        .active(cfg.filters.hide_bots)
        .build();
    connect_config_switch(
        &hide_bots,
        controller.clone(),
        dialog.clone(),
        true,
        |c, active| c.filters.hide_bots = active,
    );
    quick_group.add(&hide_bots);

    let hide_read = adw::SwitchRow::builder()
        .title(tr("Hide Read Notifications", "隐藏已读通知"))
        .subtitle(tr(
            "Only show unread notifications in the inbox",
            "仅在收件箱中显示未读通知",
        ))
        .active(!controller.ui_state().show_read)
        .build();
    {
        let ctrl = controller.clone();
        let dlg = dialog.clone();
        let syncing = Rc::new(Cell::new(false));
        hide_read.connect_active_notify(move |row| {
            if syncing.get() {
                return;
            }
            let hide = row.is_active();
            if let Err(err) = ctrl.set_show_read(!hide) {
                dlg.add_toast(plain_toast(err.message()));
                syncing.set(true);
                row.set_active(!hide);
                syncing.set(false);
            }
        });
    }
    quick_group.add(&hide_read);
    page.add(&quick_group);

    page.add(&build_token_group(
        controller.clone(),
        dialog.clone(),
        true,
        tr("Include Tokens", "包含筛选词条"),
        tr(
            "Only show notifications matching tokens such as org:forgecue, repo:org/app, source:github, urgency:high",
            "仅显示匹配词条的通知，例如 org:forgecue、repo:org/app、source:github、urgency:high",
        ),
    ));

    page.add(&build_token_group(
        controller,
        dialog,
        false,
        tr("Exclude Tokens", "排除筛选词条"),
        tr(
            "Hide notifications matching tokens such as author:dependabot, title:chore, source:feed",
            "隐藏匹配词条的通知，例如 author:dependabot、title:chore、source:feed",
        ),
    ));

    page
}

fn build_token_group(
    controller: AppController,
    dialog: adw::PreferencesDialog,
    is_include: bool,
    title: &str,
    description: &str,
) -> adw::PreferencesGroup {
    let group = adw::PreferencesGroup::builder()
        .title(title)
        .description(description)
        .build();

    let entry = adw::EntryRow::builder()
        .title(tr(
            "Add token (org:, repo:, title:, author:, source:, urgency:)",
            "添加词条（支持 org:、repo:、title:、author:、source:、urgency:）",
        ))
        .show_apply_button(true)
        .build();

    let validation_lbl = gtk4::Label::new(None);
    validation_lbl.add_css_class("caption");
    validation_lbl.add_css_class("fc-icon-error");
    validation_lbl.set_xalign(0.0);
    validation_lbl.set_wrap(true);
    validation_lbl.set_margin_start(4);
    validation_lbl.set_margin_top(4);
    validation_lbl.set_visible(false);

    // Libadwaita 1.7 AdwWrapBox for natural inline-flowing token chips
    let tokens_box = adw::WrapBox::builder()
        .child_spacing(6)
        .line_spacing(6)
        .margin_top(8)
        .build();

    let rebuild_tokens: Rc<dyn Fn()> = {
        let ctrl = controller.clone();
        let wrap = tokens_box.clone();
        let dlg_rm = dialog.clone();
        Rc::new(move || {
            while let Some(child) = wrap.first_child() {
                wrap.remove(&child);
            }
            let cfg = ctrl.engine().config().get();
            let list = if is_include {
                cfg.filters.include_search_tokens
            } else {
                cfg.filters.exclude_search_tokens
            };
            wrap.set_visible(!list.is_empty());

            for tok in list {
                let canonical = tok.canonical();
                let chip = gtk4::Box::new(gtk4::Orientation::Horizontal, 6);
                chip.add_css_class("fc-filter-chip");
                chip.add_css_class(if is_include {
                    "fc-filter-chip-accent"
                } else {
                    "fc-filter-chip-warning"
                });
                chip.set_valign(gtk4::Align::Center);

                let dot = gtk4::Box::new(gtk4::Orientation::Horizontal, 0);
                dot.add_css_class("fc-filter-dot");
                dot.add_css_class(if is_include {
                    "fc-filter-dot-accent"
                } else {
                    "fc-filter-dot-warning"
                });
                dot.set_valign(gtk4::Align::Center);
                chip.append(&dot);

                let tok_lbl = gtk4::Label::new(Some(&canonical));
                tok_lbl.set_valign(gtk4::Align::Center);
                chip.append(&tok_lbl);

                let rm_icon = gtk4::Image::from_icon_name("fc-close-symbolic");
                rm_icon.set_pixel_size(12);
                rm_icon.add_css_class("dimmed");
                let rm_btn = gtk4::Button::builder()
                    .child(&rm_icon)
                    .tooltip_text(tr("Remove token", "移除词条"))
                    .valign(gtk4::Align::Center)
                    .build();
                rm_btn.add_css_class("flat");
                rm_btn.add_css_class("circular");
                rm_btn.add_css_class("fc-chip-remove-btn");

                let c2 = ctrl.clone();
                let d2 = dlg_rm.clone();
                let wrap_ref = wrap.clone();
                let chip_ref = chip.clone();
                let target_tok = tok.clone();
                rm_btn.connect_clicked(move |_| {
                    let res = c2.engine().config().modify(|c| {
                        let vec = if is_include {
                            &mut c.filters.include_search_tokens
                        } else {
                            &mut c.filters.exclude_search_tokens
                        };
                        vec.retain(|t| t != &target_tok);
                    });
                    match res {
                        Ok(_) => {
                            c2.notify_listeners();
                            wrap_ref.remove(&chip_ref);
                            if wrap_ref.first_child().is_none() {
                                wrap_ref.set_visible(false);
                            }
                        }
                        Err(err) => d2.add_toast(plain_toast(err.message())),
                    }
                });
                chip.append(&rm_btn);
                wrap.append(&chip);
            }
        })
    };

    rebuild_tokens();

    {
        let err_lbl = validation_lbl.clone();
        entry.connect_changed(move |e| {
            let txt = e.text();
            if txt.trim().is_empty() {
                err_lbl.set_visible(false);
                e.remove_css_class("error");
            } else {
                match SearchToken::parse(&txt) {
                    Ok(_) => {
                        err_lbl.set_visible(false);
                        e.remove_css_class("error");
                    }
                    Err(msg) => {
                        err_lbl.set_text(&msg);
                        err_lbl.set_visible(true);
                        e.add_css_class("error");
                    }
                }
            }
        });
    }

    {
        let ctrl = controller;
        let err_lbl = validation_lbl.clone();
        let rebuild = Rc::clone(&rebuild_tokens);
        let dlg = dialog;
        entry.connect_apply(move |e| {
            let raw = e.text();
            match SearchToken::parse(&raw) {
                Ok(token) => {
                    let res = ctrl.engine().config().modify(|c| {
                        if is_include {
                            c.filters.include_search_tokens.push(token);
                        } else {
                            c.filters.exclude_search_tokens.push(token);
                        }
                    });
                    match res {
                        Ok(_) => {
                            e.set_text("");
                            e.remove_css_class("error");
                            err_lbl.set_visible(false);
                            rebuild();
                            ctrl.notify_listeners();
                            dlg.add_toast(plain_toast(tr("Filter token saved", "筛选词条已保存")));
                        }
                        Err(err) => {
                            err_lbl.set_text(err.message());
                            err_lbl.set_visible(true);
                            dlg.add_toast(plain_toast(err.message()));
                        }
                    }
                }
                Err(msg) => {
                    err_lbl.set_text(&msg);
                    err_lbl.set_visible(true);
                    e.add_css_class("error");
                }
            }
        });
    }

    group.add(&entry);
    group.add(&validation_lbl);
    group.add(&tokens_box);
    group
}

fn build_accounts_page(
    controller: AppController,
    dialog: adw::PreferencesDialog,
    on_open_add_account: Rc<dyn Fn()>,
) -> (adw::PreferencesPage, Rc<dyn Fn()>) {
    let page = adw::PreferencesPage::builder()
        .name("accounts")
        .title(tr("Accounts", "账户"))
        .icon_name("fc-user-symbolic")
        .build();

    let accounts_group = adw::PreferencesGroup::builder()
        .title(tr("Connected Accounts", "已连接账户"))
        .description(tr(
            "Select an account to manage alert policy, OAuth scopes, and shortcuts",
            "选择任意账户以管理提醒策略、OAuth 权限与快捷入口",
        ))
        .build();

    let tracked_rows: Rc<RefCell<Vec<gtk4::Widget>>> = Rc::new(RefCell::new(Vec::new()));
    let self_weak: Rc<RefCell<Weak<dyn Fn()>>> = Rc::new(RefCell::new(Weak::<fn()>::new()));

    let rebuild_accounts: Rc<dyn Fn()> = {
        let ctrl = controller;
        let dlg = dialog;
        let group = accounts_group.clone();
        let rows_ref = Rc::clone(&tracked_rows);
        let open_add = on_open_add_account;
        let weak_slot = Rc::clone(&self_weak);

        Rc::new(move || {
            let old_rows = std::mem::take(&mut *rows_ref.borrow_mut());
            for w in old_rows {
                group.remove(&w);
            }

            let trigger_rebuild: Rc<dyn Fn()> = {
                let ws = Rc::clone(&weak_slot);
                Rc::new(move || {
                    let maybe_cb = ws.borrow().upgrade();
                    if let Some(cb) = maybe_cb {
                        cb();
                    }
                })
            };

            let mut new_widgets: Vec<gtk4::Widget> = Vec::new();
            let snap = ctrl.snapshot();
            let accounts = ctrl.engine().accounts().list();
            if accounts.is_empty() {
                let empty = adw::ActionRow::builder()
                    .title(tr("No accounts connected", "尚未连接任何账户"))
                    .subtitle(tr(
                        "Add GitHub, GitLab, Sentry, Gotify, or Atom/RSS feeds to begin",
                        "添加 GitHub、GitLab、Sentry、Gotify 或订阅源以开始使用",
                    ))
                    .use_markup(false)
                    .build();
                group.add(&empty);
                new_widgets.push(empty.upcast());
            } else {
                for account in accounts {
                    let has_error = snap
                        .account_notifications
                        .iter()
                        .find(|b| b.account_id == account.id)
                        .is_some_and(|b| b.error.is_some() || b.sso_required);

                    let subtitle = format!(
                        "{} · {}",
                        account.display_hostname(),
                        i18n::auth_method_label(account.method)
                    );
                    let row = adw::ActionRow::builder()
                        .title(account.display_handle())
                        .subtitle(&subtitle)
                        .use_markup(false)
                        .activatable(true)
                        .build();

                    let icon = gtk4::Image::from_icon_name(icons::forge_icon(&account.forge));
                    icon.set_pixel_size(18);
                    row.add_prefix(&icon);

                    if account.position == 0 {
                        let primary_lbl = gtk4::Label::new(Some(tr("Primary", "主账户")));
                        primary_lbl.add_css_class("caption-heading");
                        primary_lbl.add_css_class("fc-icon-accent");
                        primary_lbl.set_valign(gtk4::Align::Center);
                        row.add_suffix(&primary_lbl);
                    }
                    if has_error {
                        let err_icon = gtk4::Image::from_icon_name("fc-error-symbolic");
                        err_icon.set_pixel_size(14);
                        err_icon.add_css_class("fc-icon-error");
                        row.add_suffix(&err_icon);
                    }

                    let chevron = gtk4::Image::from_icon_name("fc-arrow-right-symbolic");
                    chevron.add_css_class("dimmed");
                    row.add_suffix(&chevron);

                    let c2 = ctrl.clone();
                    let d2 = dlg.clone();
                    let aid = account.id.clone();
                    let on_changed = Rc::clone(&trigger_rebuild);
                    row.connect_activated(move |_| {
                        // Look up fresh account state from Engine instead of reusing a stale clone.
                        let Some(fresh_acct) = c2.engine().accounts().get(&aid) else {
                            on_changed();
                            return;
                        };
                        let subpage = build_account_detail_subpage(
                            &fresh_acct,
                            c2.clone(),
                            d2.clone(),
                            Rc::clone(&on_changed),
                        );
                        d2.push_subpage(&subpage);
                    });

                    group.add(&row);
                    new_widgets.push(row.upcast());
                }
            }

            // Native GNOME Settings-style bottom AdwButtonRow ("Add Account…")
            let add_row = adw::ButtonRow::builder()
                .title(tr("Add Account…", "添加账户…"))
                .start_icon_name("fc-add-symbolic")
                .build();
            {
                let cb = Rc::clone(&open_add);
                let d2 = dlg.clone();
                add_row.connect_activated(move |_| {
                    d2.close();
                    cb();
                });
            }
            group.add(&add_row);
            new_widgets.push(add_row.upcast());

            *rows_ref.borrow_mut() = new_widgets;
        })
    };

    *self_weak.borrow_mut() = Rc::downgrade(&rebuild_accounts);
    rebuild_accounts();
    page.add(&accounts_group);
    (page, rebuild_accounts)
}

fn urgency_to_index(u: Option<Urgency>) -> u32 {
    match u {
        None => 0,
        Some(Urgency::Normal) => 1,
        Some(Urgency::High) => 2,
        Some(Urgency::Urgent) => 3,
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

/// Native `adw::NavigationPage` pushed via `dialog.push_subpage(...)` for per-account management.
fn build_account_detail_subpage(
    account: &Account,
    controller: AppController,
    dialog: adw::PreferencesDialog,
    on_accounts_changed: Rc<dyn Fn()>,
) -> adw::NavigationPage {
    let toolbar = adw::ToolbarView::new();
    let header = adw::HeaderBar::new();
    toolbar.add_top_bar(&header);

    let pref_page = adw::PreferencesPage::new();

    // ---- 1. Priority & Alerts ----
    let alerts_group = adw::PreferencesGroup::builder()
        .title(glib::markup_escape_text(tr(
            "Priority & Alerts",
            "优先级与提醒",
        )))
        .build();

    if account.position > 0 {
        let primary_row = adw::ActionRow::builder()
            .title(tr("Primary Account", "主账户"))
            .subtitle(tr(
                "Place this account first in the sidebar and default ordering",
                "将该账户置顶为默认主账户",
            ))
            .use_markup(false)
            .build();
        let promote_btn = gtk4::Button::builder()
            .label(tr("Make Primary", "设为主账户"))
            .valign(gtk4::Align::Center)
            .build();
        let ctrl = controller.clone();
        let aid = account.id.clone();
        let dlg = dialog.clone();
        let prow = primary_row.clone();
        let on_changed = Rc::clone(&on_accounts_changed);
        promote_btn.connect_clicked(move |btn| {
            btn.set_sensitive(false);
            let engine = ctrl.engine().clone();
            let c2 = ctrl.clone();
            let d2 = dlg.clone();
            let id = aid.clone();
            let btn2 = btn.clone();
            let prow2 = prow.clone();
            let refresh_accts = Rc::clone(&on_changed);
            runtime::run_on_tokio_then_glib(
                async move { engine.accounts().set_primary(&id).await },
                move |res| match res {
                    Ok(()) => {
                        prow2.set_visible(false);
                        refresh_accts();
                        c2.notify_listeners();
                        d2.add_toast(plain_toast(tr("Primary account updated", "已更新主账户")));
                    }
                    Err(e) => {
                        btn2.set_sensitive(true);
                        d2.add_toast(plain_toast(e.message()));
                    }
                },
            );
        });
        primary_row.add_suffix(&promote_btn);
        alerts_group.add(&primary_row);
    }

    let policy = Rc::new(RefCell::new(account.effective_delivery_policy()));
    let policy_syncing = Rc::new(Cell::new(false));

    let badge_switch = adw::SwitchRow::builder()
        .title(tr("Include in Unread Badge", "计入未读角标"))
        .active(policy.borrow().include_in_badge)
        .build();
    let os_switch = adw::SwitchRow::builder()
        .title(tr("Desktop Alert Popups", "发送系统弹窗提醒"))
        .active(policy.borrow().notify_os)
        .build();

    let urgency_opts = gtk4::StringList::new(&[
        tr("Any Urgency", "所有级别"),
        i18n::urgency_label(Urgency::Normal),
        i18n::urgency_label(Urgency::High),
        i18n::urgency_label(Urgency::Urgent),
    ]);
    let urgency_row = adw::ComboRow::builder()
        .title(tr("Minimum Alert Urgency", "最低提醒紧急度"))
        .model(&urgency_opts)
        .selected(urgency_to_index(policy.borrow().min_notify_urgency))
        .build();
    os_switch
        .bind_property("active", &urgency_row, "sensitive")
        .sync_create()
        .build();

    let policy_controls = DeliveryPolicyControls {
        policy: Rc::clone(&policy),
        syncing: Rc::clone(&policy_syncing),
        badge_switch: badge_switch.clone(),
        os_switch: os_switch.clone(),
        urgency_row: urgency_row.clone(),
    };

    {
        let ctrl = controller.clone();
        let dlg = dialog.clone();
        let aid = account.id.clone();
        let controls = policy_controls.clone();
        badge_switch.connect_active_notify(move |row| {
            if controls.syncing.get() {
                return;
            }
            let prev = controls.policy.borrow().clone();
            let mut next = prev.clone();
            next.include_in_badge = row.is_active();
            *controls.policy.borrow_mut() = next.clone();
            save_delivery_policy(
                ctrl.clone(),
                dlg.clone(),
                aid.clone(),
                next,
                prev,
                controls.clone(),
            );
        });
    }
    alerts_group.add(&badge_switch);

    {
        let ctrl = controller.clone();
        let dlg = dialog.clone();
        let aid = account.id.clone();
        let controls = policy_controls.clone();
        os_switch.connect_active_notify(move |row| {
            if controls.syncing.get() {
                return;
            }
            let prev = controls.policy.borrow().clone();
            let mut next = prev.clone();
            next.notify_os = row.is_active();
            *controls.policy.borrow_mut() = next.clone();
            save_delivery_policy(
                ctrl.clone(),
                dlg.clone(),
                aid.clone(),
                next,
                prev,
                controls.clone(),
            );
        });
    }
    alerts_group.add(&os_switch);

    {
        let ctrl = controller.clone();
        let dlg = dialog.clone();
        let aid = account.id.clone();
        let controls = policy_controls;
        urgency_row.connect_selected_notify(move |row| {
            if controls.syncing.get() {
                return;
            }
            let prev = controls.policy.borrow().clone();
            let mut next = prev.clone();
            next.min_notify_urgency = index_to_urgency(row.selected());
            *controls.policy.borrow_mut() = next.clone();
            save_delivery_policy(
                ctrl.clone(),
                dlg.clone(),
                aid.clone(),
                next,
                prev,
                controls.clone(),
            );
        });
    }
    alerts_group.add(&urgency_row);
    pref_page.add(&alerts_group);

    // ---- 2. Authentication & Scopes (.property rows) ----
    let auth_group = adw::PreferencesGroup::builder()
        .title(glib::markup_escape_text(tr(
            "Authentication & Scopes",
            "认证与权限范围",
        )))
        .build();

    let host_row = adw::ActionRow::builder()
        .title(tr("Host", "主机地址"))
        .subtitle(account.display_hostname())
        .subtitle_selectable(true)
        .use_markup(false)
        .build();
    host_row.add_css_class("property");
    auth_group.add(&host_row);

    let platform_row = adw::ActionRow::builder()
        .title(tr("Platform", "平台"))
        .subtitle(i18n::platform_label(&account.platform))
        .subtitle_selectable(true)
        .use_markup(false)
        .build();
    platform_row.add_css_class("property");
    auth_group.add(&platform_row);

    let method_row = adw::ActionRow::builder()
        .title(tr("Authentication Method", "认证方式"))
        .subtitle(i18n::auth_method_label(account.method))
        .subtitle_selectable(true)
        .use_markup(false)
        .build();
    method_row.add_css_class("property");
    auth_group.add(&method_row);

    if let Ok(scope_status) = controller.engine().capabilities().scope_status(&account.id)
        && scope_status.applicable
    {
        let (status_sub, status_txt, sem_cls, cli_cmd) = if !scope_status.has_required {
            let cmd =
                if scope_status.externally_managed_cli || account.method == AuthMethod::GitHubCli {
                    Some("gh auth refresh -s notifications,read:user,repo")
                } else {
                    None
                };
            (
                format!(
                    "{}: {}",
                    tr("Missing required scopes", "缺少必要权限"),
                    scope_status.missing_required.join(", ")
                ),
                tr("Missing Required", "缺少必要权限"),
                "fc-icon-error",
                cmd,
            )
        } else if !scope_status.has_recommended {
            let cmd =
                if scope_status.externally_managed_cli || account.method == AuthMethod::GitHubCli {
                    Some("gh auth refresh -s repo")
                } else {
                    None
                };
            (
                format!(
                    "{}: {}",
                    tr("Recommended scope missing", "建议补充权限"),
                    scope_status.missing_recommended.join(", ")
                ),
                tr("Partial Scopes", "部分权限"),
                "fc-icon-warning",
                cmd,
            )
        } else {
            let sub = if scope_status.granted.is_empty() {
                tr("All required scopes verified", "所需权限均已验证").to_string()
            } else {
                scope_status.granted.join(", ")
            };
            (sub, tr("Healthy", "正常"), "fc-icon-success", None)
        };

        let scope_row = adw::ActionRow::builder()
            .title(tr("OAuth Scopes", "OAuth 权限范围"))
            .subtitle(&status_sub)
            .subtitle_selectable(true)
            .use_markup(false)
            .build();
        scope_row.add_css_class("property");

        let scope_lbl = gtk4::Label::new(Some(status_txt));
        scope_lbl.add_css_class("caption-heading");
        scope_lbl.add_css_class(sem_cls);
        scope_lbl.set_valign(gtk4::Align::Center);
        scope_row.add_suffix(&scope_lbl);
        auth_group.add(&scope_row);

        if let Some(cmd) = cli_cmd {
            let cmd_row = adw::ActionRow::builder()
                .title(tr("Refresh CLI Scopes", "刷新 CLI 权限命令"))
                .subtitle(cmd)
                .subtitle_selectable(true)
                .use_markup(false)
                .build();
            cmd_row.add_css_class("property");
            cmd_row.add_css_class("fc-mono-value");
            let copy_btn = gtk4::Button::builder()
                .icon_name("fc-copy-symbolic")
                .tooltip_text(tr("Copy Command", "复制命令"))
                .valign(gtk4::Align::Center)
                .build();
            copy_btn.add_css_class("flat");
            let dlg = dialog.clone();
            copy_btn.connect_clicked(move |btn| {
                btn.clipboard().set_text(cmd);
                dlg.add_toast(plain_toast(tr("Command copied", "命令已复制")));
            });
            cmd_row.add_suffix(&copy_btn);
            auth_group.add(&cmd_row);
        }
    }
    pref_page.add(&auth_group);

    // ---- 3. Quick Links & Maintenance ----
    let links_group = adw::PreferencesGroup::builder()
        .title(glib::markup_escape_text(tr(
            "Quick Links & Maintenance",
            "快捷入口与维护",
        )))
        .build();

    let refresh_row = adw::ActionRow::builder()
        .title(tr("Refresh Account Metadata", "刷新账户资料"))
        .subtitle(tr(
            "Re-verify handle, scopes, and platform version",
            "重新验证用户名、权限与平台版本",
        ))
        .use_markup(false)
        .activatable(true)
        .build();
    let ref_icon = gtk4::Image::from_icon_name("fc-refresh-symbolic");
    ref_icon.add_css_class("dimmed");
    refresh_row.add_suffix(&ref_icon);
    {
        let ctrl = controller.clone();
        let aid = account.id.clone();
        let dlg = dialog.clone();
        let on_changed = Rc::clone(&on_accounts_changed);
        refresh_row.connect_activated(move |_| {
            let engine = ctrl.engine().clone();
            let c2 = ctrl.clone();
            let d2 = dlg.clone();
            let id = aid.clone();
            let refresh_accts = Rc::clone(&on_changed);
            runtime::run_on_tokio_then_glib(
                async move { engine.accounts().refresh_metadata(&id, None).await },
                move |res| match res {
                    Ok(_) => {
                        refresh_accts();
                        c2.notify_listeners();
                        d2.add_toast(plain_toast(tr(
                            "Account metadata refreshed",
                            "账户资料已更新",
                        )));
                    }
                    Err(e) => d2.add_toast(plain_toast(e.message())),
                },
            );
        });
    }
    links_group.add(&refresh_row);

    if let Ok(urls) = controller.engine().capabilities().web_urls(&account.id) {
        let mut shortcuts: Vec<(&str, String)> = Vec::new();
        if let Some(u) = urls.notifications {
            shortcuts.push((
                tr("Open Notifications Page", "打开网页通知页"),
                u.to_string(),
            ));
        }
        if let Some(u) = urls.profile {
            shortcuts.push((tr("Open Profile", "打开个人主页"), u.to_string()));
        }
        if let Some(u) = urls.pull_requests {
            shortcuts.push((tr("Open Pull Requests", "打开拉取请求"), u.to_string()));
        }
        if let Some(u) = urls.issues {
            shortcuts.push((tr("Open Issues", "打开议题列表"), u.to_string()));
        }
        if let Some(u) = urls.pat_settings {
            shortcuts.push((tr("Manage Access Tokens", "管理访问令牌"), u.to_string()));
        }

        for (label, url) in shortcuts {
            let row = adw::ActionRow::builder()
                .title(label)
                .use_markup(false)
                .activatable(true)
                .build();
            let ext = gtk4::Image::from_icon_name("fc-external-symbolic");
            ext.add_css_class("dimmed");
            row.add_suffix(&ext);
            row.connect_activated(move |r| {
                let launcher = gtk4::UriLauncher::new(&url);
                let parent_win = r.root().and_downcast::<gtk4::Window>();
                launcher.launch(parent_win.as_ref(), gio::Cancellable::NONE, |_| {});
            });
            links_group.add(&row);
        }
    }
    pref_page.add(&links_group);

    // ---- 4. Destructive Remove Account AdwButtonRow ----
    let danger_group = adw::PreferencesGroup::new();
    let remove_row = adw::ButtonRow::builder()
        .title(tr("Remove Account…", "移除账户…"))
        .build();
    remove_row.add_css_class("destructive-action");
    {
        let ctrl = controller;
        let aid = account.id.clone();
        let handle = account.display_handle();
        let dlg = dialog;
        let on_changed = on_accounts_changed;
        remove_row.connect_activated(move |_| {
            let body = match i18n::current_language() {
                Language::ZhHans => format!("将清除以下账户的凭证和本地通知缓存：{handle}。"),
                _ => format!(
                    "Stored credentials and cached notifications will be removed for {handle}."
                ),
            };
            let confirm =
                adw::AlertDialog::new(Some(tr("Remove Account?", "确认移除账户？")), Some(&body));
            confirm.add_responses(&[
                ("cancel", tr("Cancel", "取消")),
                ("remove", tr("Remove Account", "移除账户")),
            ]);
            confirm.set_response_appearance("remove", adw::ResponseAppearance::Destructive);
            confirm.set_default_response(Some("cancel"));
            confirm.set_close_response("cancel");

            let c2 = ctrl.clone();
            let id2 = aid.clone();
            let d2 = dlg.clone();
            let refresh_accts = Rc::clone(&on_changed);
            confirm.choose(Some(&dlg), gio::Cancellable::NONE, move |resp| {
                if resp == "remove" {
                    let engine = c2.engine().clone();
                    let c3 = c2.clone();
                    let d3 = d2.clone();
                    let id3 = id2.clone();
                    runtime::run_on_tokio_then_glib(
                        async move { engine.accounts().remove(&id3).await },
                        move |res| match res {
                            Ok(_) => {
                                d3.pop_subpage();
                                refresh_accts();
                                c3.notify_listeners();
                                d3.add_toast(plain_toast(tr("Account removed", "账户已移除")));
                            }
                            Err(err) => d3.add_toast(plain_toast(err.message())),
                        },
                    );
                }
            });
        });
    }
    danger_group.add(&remove_row);
    pref_page.add(&danger_group);

    toolbar.set_content(Some(&pref_page));

    adw::NavigationPage::builder()
        .title(account.display_handle())
        .child(&toolbar)
        .build()
}

#[derive(Clone)]
struct DeliveryPolicyControls {
    policy: Rc<RefCell<AccountDeliveryPolicy>>,
    syncing: Rc<Cell<bool>>,
    badge_switch: adw::SwitchRow,
    os_switch: adw::SwitchRow,
    urgency_row: adw::ComboRow,
}

impl DeliveryPolicyControls {
    fn apply(&self, policy: &AccountDeliveryPolicy) {
        self.syncing.set(true);
        self.badge_switch.set_active(policy.include_in_badge);
        self.os_switch.set_active(policy.notify_os);
        self.urgency_row
            .set_selected(urgency_to_index(policy.min_notify_urgency));
        self.syncing.set(false);
    }
}

fn save_delivery_policy(
    controller: AppController,
    dialog: adw::PreferencesDialog,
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
                dialog.add_toast(plain_toast(err.message()));
            }
        },
    );
}

fn build_advanced_page(
    controller: AppController,
    dialog: adw::PreferencesDialog,
    on_rebuild: Rc<dyn Fn()>,
) -> adw::PreferencesPage {
    let page = adw::PreferencesPage::builder()
        .name("advanced")
        .title(tr("Advanced", "高级"))
        .icon_name("fc-sliders-symbolic")
        .build();

    // ---- Updates (Velopack AppImage auto-update + honest install source) ----
    page.add(&build_updates_group(controller.clone(), dialog.clone()));

    // ---- Configuration (.property rows) ----
    let cfg_group = adw::PreferencesGroup::builder()
        .title(tr("Configuration", "配置"))
        .build();

    let cfg_path = controller.engine().config().path().display().to_string();
    let path_row = adw::ActionRow::builder()
        .title(tr("Config File", "配置文件路径"))
        .subtitle(&cfg_path)
        .subtitle_selectable(true)
        .use_markup(false)
        .build();
    path_row.add_css_class("property");
    path_row.add_css_class("fc-mono-value");
    let copy_path_btn = gtk4::Button::builder()
        .icon_name("fc-copy-symbolic")
        .tooltip_text(tr("Copy Path", "复制路径"))
        .valign(gtk4::Align::Center)
        .build();
    copy_path_btn.add_css_class("flat");
    {
        let p = cfg_path;
        let dlg = dialog.clone();
        copy_path_btn.connect_clicked(move |btn| {
            btn.clipboard().set_text(&p);
            dlg.add_toast(plain_toast(tr("Config path copied", "配置路径已复制")));
        });
    }
    path_row.add_suffix(&copy_path_btn);
    cfg_group.add(&path_row);

    let check = controller.engine().config().check_strict();
    let health_row = adw::ActionRow::builder()
        .title(tr("Schema Status", "配置结构校验"))
        .subtitle(
            check
                .error
                .as_deref()
                .or(check.detail.as_deref())
                .unwrap_or(tr(
                    "Schema and keys validated cleanly",
                    "配置结构与字段全部校验通过",
                )),
        )
        .subtitle_selectable(true)
        .use_markup(false)
        .build();
    health_row.add_css_class("property");

    let status_lbl = gtk4::Label::new(Some(if check.valid {
        tr("Valid", "正常")
    } else {
        tr("Invalid", "异常")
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
        .tooltip_text(tr("Run Strict Check", "重新校验"))
        .valign(gtk4::Align::Center)
        .build();
    recheck_btn.add_css_class("flat");
    {
        let ctrl = controller.clone();
        let hrow = health_row.clone();
        let lbl = status_lbl;
        recheck_btn.connect_clicked(move |_| {
            let report = ctrl.engine().config().check_strict();
            hrow.set_subtitle(
                report
                    .error
                    .as_deref()
                    .or(report.detail.as_deref())
                    .unwrap_or(tr(
                        "Schema and keys validated cleanly",
                        "配置结构与字段全部校验通过",
                    )),
            );
            lbl.set_text(if report.valid {
                tr("Valid", "正常")
            } else {
                tr("Invalid", "异常")
            });
            lbl.remove_css_class("fc-icon-success");
            lbl.remove_css_class("fc-icon-error");
            lbl.add_css_class(if report.valid {
                "fc-icon-success"
            } else {
                "fc-icon-error"
            });
        });
    }
    health_row.add_suffix(&recheck_btn);
    cfg_group.add(&health_row);

    let creds_row = adw::ActionRow::builder()
        .title(tr("Credential Backend", "凭证存储后端"))
        .subtitle(controller.engine().credential_backend_name())
        .subtitle_selectable(true)
        .use_markup(false)
        .build();
    creds_row.add_css_class("property");
    cfg_group.add(&creds_row);

    let import_row = adw::ActionRow::builder()
        .title(tr("Import from Gitify…", "从 Gitify 导入…"))
        .subtitle(tr(
            "Imports preferences and filters from a Gitify config.json without reading tokens",
            "导入 Gitify config.json 中的设置与筛选器（自动忽略凭据）",
        ))
        .use_markup(false)
        .activatable(true)
        .build();
    let import_chevron = gtk4::Image::from_icon_name("fc-arrow-right-symbolic");
    import_chevron.add_css_class("dimmed");
    import_row.add_suffix(&import_chevron);
    {
        let ctrl = controller.clone();
        let dlg = dialog.clone();
        let rebuild = Rc::clone(&on_rebuild);
        import_row.connect_activated(move |row| {
            let file_dialog = gtk4::FileDialog::builder()
                .title(tr("Select Gitify config.json", "选择 Gitify config.json"))
                .build();
            let filter = gtk4::FileFilter::new();
            filter.add_mime_type("application/json");
            filter.add_pattern("*.json");
            filter.set_name(Some("JSON"));
            let filters = gio::ListStore::new::<gtk4::FileFilter>();
            filters.append(&filter);
            file_dialog.set_filters(Some(&filters));

            let parent_win = row.root().and_downcast::<gtk4::Window>();
            let c2 = ctrl.clone();
            let d2 = dlg.clone();
            let rebuild2 = Rc::clone(&rebuild);
            file_dialog.open(parent_win.as_ref(), gio::Cancellable::NONE, move |res| {
                if let Ok(file) = res
                    && let Some(path) = file.path()
                {
                    match c2.engine().config().import_gitify(&path) {
                        Ok((imported_cfg, warnings)) => {
                            apply_config_side_effects(&c2, &imported_cfg);
                            c2.notify_listeners();
                            rebuild2();
                            let msg = if warnings.is_empty() {
                                tr("Gitify configuration imported", "Gitify 配置导入成功")
                                    .to_string()
                            } else {
                                format!(
                                    "{} ({} {})",
                                    tr("Gitify configuration imported", "Gitify 配置导入成功"),
                                    warnings.len(),
                                    tr("warnings", "条提示")
                                )
                            };
                            d2.add_toast(plain_toast(&msg));
                        }
                        Err(err) => d2.add_toast(plain_toast(err.message())),
                    }
                }
            });
        });
    }
    cfg_group.add(&import_row);
    page.add(&cfg_group);

    // ---- 3-Level Reset ----
    let reset_group = adw::PreferencesGroup::builder()
        .title(tr("Reset", "重置"))
        .description(tr(
            "Three-level reset lets you restore defaults without losing connected accounts",
            "三级重置支持在不丢失已连接账户的情况下恢复默认配置",
        ))
        .build();

    let reset_l1 = adw::ActionRow::builder()
        .title(tr("Reset Settings", "重置偏好设置"))
        .subtitle(tr(
            "Restore default preferences while keeping language, filters, and accounts",
            "恢复默认设置，保留语言、筛选器和已连接账户",
        ))
        .use_markup(false)
        .build();
    let l1_btn = gtk4::Button::builder()
        .label(tr("Reset", "重置"))
        .valign(gtk4::Align::Center)
        .build();
    {
        let ctrl = controller.clone();
        let dlg = dialog.clone();
        let rebuild = Rc::clone(&on_rebuild);
        l1_btn.connect_clicked(move |_| match ctrl.engine().config().reset_settings() {
            Ok(cfg) => {
                apply_config_side_effects(&ctrl, &cfg);
                ctrl.notify_listeners();
                rebuild();
                dlg.add_toast(plain_toast(tr(
                    "Settings reset to defaults",
                    "偏好设置已重置",
                )));
            }
            Err(e) => dlg.add_toast(plain_toast(e.message())),
        });
    }
    reset_l1.add_suffix(&l1_btn);
    reset_group.add(&reset_l1);

    let reset_l2 = adw::ActionRow::builder()
        .title(tr("Reset Filters & Configuration", "重置筛选器与配置文件"))
        .subtitle(tr(
            "Reset config.json including filters and language while keeping connected accounts",
            "重置 config.json（包含筛选器和语言），保留已连接账户",
        ))
        .use_markup(false)
        .build();
    let l2_btn = gtk4::Button::builder()
        .label(tr("Reset File…", "重置文件…"))
        .valign(gtk4::Align::Center)
        .build();
    {
        let ctrl = controller.clone();
        let dlg = dialog.clone();
        let rebuild = on_rebuild;
        l2_btn.connect_clicked(move |_| {
            let alert = adw::AlertDialog::new(
                Some(tr(
                    "Reset Filters & Configuration?",
                    "确认重置筛选器与配置文件？",
                )),
                Some(tr(
                    "This will reset config.json, including your filter tokens, theme, and language preferences. Connected accounts will be kept.",
                    "此操作将重置 config.json（包含筛选词条、外观与语言偏好），但会保留已连接账户。",
                )),
            );
            alert.add_responses(&[
                ("cancel", tr("Cancel", "取消")),
                ("reset", tr("Reset File", "重置文件")),
            ]);
            alert.set_response_appearance("reset", adw::ResponseAppearance::Destructive);
            alert.set_default_response(Some("cancel"));
            alert.set_close_response("cancel");

            let c2 = ctrl.clone();
            let d2 = dlg.clone();
            let rebuild2 = Rc::clone(&rebuild);
            alert.choose(Some(&dlg), gio::Cancellable::NONE, move |resp| {
                if resp == "reset" {
                    match c2.engine().config().reset_file() {
                        Ok(cfg) => {
                            apply_config_side_effects(&c2, &cfg);
                            c2.notify_listeners();
                            rebuild2();
                            d2.add_toast(plain_toast(tr(
                                "Configuration file reset",
                                "配置文件已重置",
                            )));
                        }
                        Err(e) => d2.add_toast(plain_toast(e.message())),
                    }
                }
            });
        });
    }
    reset_l2.add_suffix(&l2_btn);
    reset_group.add(&reset_l2);
    page.add(&reset_group);

    // Level 3: Destructive `adw::ButtonRow` ("Reset Everything…") opening confirmation `adw::AlertDialog`
    let full_reset_group = adw::PreferencesGroup::new();
    let reset_l3 = adw::ButtonRow::builder()
        .title(tr("Reset Everything…", "完全重置…"))
        .build();
    reset_l3.add_css_class("destructive-action");
    {
        let ctrl = controller;
        let dlg = dialog;
        reset_l3.connect_activated(move |_| {
            let alert = adw::AlertDialog::new(
                Some(tr("Reset Everything?", "确认完全重置？")),
                Some(tr(
                    "This will sign out all enrolled accounts, remove all stored tokens from your keyring, wipe the local notification database, and restore factory configuration. This cannot be undone.",
                    "此操作将注销所有已连接账户、删除密钥环中的令牌、清空本地通知数据库并恢复出厂配置，且无法撤销。",
                )),
            );
            alert.add_responses(&[
                ("cancel", tr("Cancel", "取消")),
                ("reset", tr("Reset Everything", "完全重置")),
            ]);
            alert.set_response_appearance("reset", adw::ResponseAppearance::Destructive);
            alert.set_default_response(Some("cancel"));
            alert.set_close_response("cancel");

            let c2 = ctrl.clone();
            let d2 = dlg.clone();
            alert.choose(Some(&dlg), gio::Cancellable::NONE, move |resp| {
                if resp == "reset" {
                    let engine = c2.engine().clone();
                    let c3 = c2.clone();
                    let d3 = d2.clone();
                    runtime::run_on_tokio_then_glib(
                        async move { engine.config().full_reset().await },
                        move |res| match res {
                            Ok(()) => {
                                let cfg = c3.engine().config().get();
                                apply_config_side_effects(&c3, &cfg);
                                c3.reset_ui_state();
                                d3.close();
                                c3.show_toast(tr("ForgeCue fully reset", "ForgeCue 已完全重置"));
                            }
                            Err(err) => d3.add_toast(plain_toast(err.message())),
                        },
                    );
                }
            });
        });
    }
    full_reset_group.add(&reset_l3);
    page.add(&full_reset_group);

    page
}

fn build_updates_group(
    controller: AppController,
    dialog: adw::PreferencesDialog,
) -> adw::PreferencesGroup {
    let cfg = controller.engine().config().get();
    let install_source = updater::detect_install_source();
    let self_update_supported = install_source.supports_self_update();

    let updates_group = adw::PreferencesGroup::builder()
        .title(tr("Updates", "软件更新"))
        .build();

    // 1. Update Policy ComboRow (`Default` / `Automatically` / `Never`)
    let policy_modes = [
        AutomaticUpdates::Default,
        AutomaticUpdates::Enabled,
        AutomaticUpdates::Disabled,
    ];
    let policy_items = gtk4::StringList::new(&[
        tr("Default", "默认"),
        tr("Automatically", "自动下载"),
        tr("Never", "从不"),
    ]);
    let initial_policy_idx = match cfg.platform.automatic_updates {
        AutomaticUpdates::Enabled => 1,
        AutomaticUpdates::Disabled => 2,
        _ => 0,
    };
    let policy_row = adw::ComboRow::builder()
        .title(tr("Automatic Updates", "自动更新策略"))
        .subtitle(tr(
            "Choose how ForgeCue checks for AppImage updates",
            "选择 ForgeCue 检查 AppImage 更新的方式",
        ))
        .model(&policy_items)
        .selected(initial_policy_idx)
        .build();
    {
        let ctrl = controller.clone();
        let dlg = dialog.clone();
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
                match ctrl
                    .engine()
                    .config()
                    .modify(|c| c.platform.automatic_updates = mode)
                {
                    Ok(_) => last_idx.set(sel),
                    Err(err) => {
                        dlg.add_toast(plain_toast(err.message()));
                        syncing.set(true);
                        row.set_selected(last_idx.get());
                        syncing.set(false);
                    }
                }
            }
        });
    }
    updates_group.add(&policy_row);

    // 2. Show Update Notifications SwitchRow
    let notif_row = adw::SwitchRow::builder()
        .title(tr("Show Update Notifications", "显示更新通知"))
        .subtitle(tr(
            "Notify when a new ForgeCue release is available or ready to apply",
            "当发现新版本或更新已下载就绪时发送提示",
        ))
        .active(cfg.platform.show_update_notifications)
        .build();
    connect_config_switch(
        &notif_row,
        controller,
        dialog.clone(),
        false,
        |c, active| c.platform.show_update_notifications = active,
    );
    updates_group.add(&notif_row);

    // 3. Install Source & Check / Download & Restart ActionRow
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
            format!("{} {tag}", tr("Update ready to apply:", "更新已下载就绪："))
        } else {
            format!("{} {tag}", tr("Update available:", "发现新版本："))
        }
    } else {
        install_source.description().to_string()
    };

    let source_row = adw::ActionRow::builder()
        .title(&row_title)
        .subtitle(&initial_subtitle)
        .use_markup(false)
        .build();

    let action_btn = gtk4::Button::builder()
        .label(if has_pending_update.get() {
            tr("Download & Restart", "下载并重启更新")
        } else {
            tr("Check for Updates", "检查更新")
        })
        .valign(gtk4::Align::Center)
        .sensitive(self_update_supported)
        .build();
    if has_pending_update.get() {
        action_btn.add_css_class("suggested-action");
    }

    {
        let row_weak = source_row.downgrade();
        let btn_weak = action_btn.downgrade();
        let dlg_weak = dialog.downgrade();
        let pending_flag = Rc::clone(&has_pending_update);

        action_btn.connect_clicked(move |btn| {
            btn.set_sensitive(false);

            if pending_flag.get() {
                btn.set_label(tr("Downloading…", "正在下载…"));
                if let Some(row) = row_weak.upgrade() {
                    row.set_subtitle(tr("Downloading update…", "正在下载更新…"));
                }

                let row_prog = row_weak.clone();
                let btn_prog = btn_weak.clone();
                let row_err = row_weak.clone();
                let btn_err = btn_weak.clone();
                let dlg_err = dlg_weak.clone();

                updater::download_and_apply_update(
                    move |pct| {
                        if let Some(row) = row_prog.upgrade() {
                            if pct >= 100 {
                                row.set_subtitle(tr(
                                    "Restarting to apply update…",
                                    "正在重启以应用更新…",
                                ));
                            } else {
                                row.set_subtitle(&format!(
                                    "{} {pct}%",
                                    tr("Downloading update…", "正在下载更新…")
                                ));
                            }
                        }
                        if let Some(b) = btn_prog.upgrade() {
                            if pct >= 100 {
                                b.set_label(tr("Restarting…", "正在重启…"));
                            } else {
                                b.set_label(&format!("{pct}%"));
                            }
                        }
                    },
                    move |err| {
                        if let Some(row) = row_err.upgrade() {
                            row.set_subtitle(&err);
                        }
                        if let Some(b) = btn_err.upgrade() {
                            b.set_label(tr("Download & Restart", "下载并重启更新"));
                            b.set_sensitive(true);
                        }
                        if let Some(dlg) = dlg_err.upgrade() {
                            dlg.add_toast(plain_toast(&err));
                        }
                    },
                );
            } else {
                btn.set_label(tr("Checking…", "正在检查…"));
                if let Some(row) = row_weak.upgrade() {
                    row.set_subtitle(tr("Checking for updates…", "正在检查更新…"));
                }

                let row_done = row_weak.clone();
                let btn_done = btn_weak.clone();
                let dlg_done = dlg_weak.clone();
                let pending_done = Rc::clone(&pending_flag);

                updater::check_for_updates(move |res| match res {
                    Ok(Some(version)) => {
                        let tag = updater::format_version_tag(&version);
                        pending_done.set(true);
                        let msg = format!("{} {tag}", tr("Update available:", "发现新版本："));
                        if let Some(row) = row_done.upgrade() {
                            row.set_subtitle(&msg);
                        }
                        if let Some(b) = btn_done.upgrade() {
                            b.set_label(tr("Download & Restart", "下载并重启更新"));
                            b.add_css_class("suggested-action");
                            b.set_sensitive(true);
                        }
                        if let Some(dlg) = dlg_done.upgrade() {
                            dlg.add_toast(plain_toast(&msg));
                        }
                    }
                    Ok(None) => {
                        pending_done.set(false);
                        let msg = tr("You are running the latest version", "当前已是最新版本");
                        if let Some(row) = row_done.upgrade() {
                            row.set_subtitle(msg);
                        }
                        if let Some(b) = btn_done.upgrade() {
                            b.set_label(tr("Check for Updates", "检查更新"));
                            b.remove_css_class("suggested-action");
                            b.set_sensitive(true);
                        }
                        if let Some(dlg) = dlg_done.upgrade() {
                            dlg.add_toast(plain_toast(msg));
                        }
                    }
                    Err(err) => {
                        if let Some(row) = row_done.upgrade() {
                            row.set_subtitle(&err);
                        }
                        if let Some(b) = btn_done.upgrade() {
                            b.set_label(tr("Check for Updates", "检查更新"));
                            b.set_sensitive(true);
                        }
                        if let Some(dlg) = dlg_done.upgrade() {
                            dlg.add_toast(plain_toast(&err));
                        }
                    }
                });
            }
        });
    }

    source_row.add_suffix(&action_btn);
    updates_group.add(&source_row);
    updates_group
}

fn apply_config_side_effects(ctrl: &AppController, cfg: &ForgeCueConfig) {
    i18n::set_language(cfg.ui.language);
    if !ctrl.is_demo_mode() {
        style::apply_theme(cfg.ui.theme);
    }
    ctrl.sync_ui_from_config(cfg);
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
