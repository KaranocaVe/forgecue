//! Adaptive 3-pane GNOME window shell (`adw::ApplicationWindow`, App ID `io.forgecue.Gnome`).
//!
//! Layout hierarchy (100% authentic GNOME HIG / Libadwaita 1.5+):
//! - Root `adw::ToastOverlay`
//! - Outer `adw::OverlaySplitView` (sidebar 230..290px, collapses < 1000sp via `adw::Breakpoint`)
//!   - Sidebar (`SidebarView`)
//!   - Inner `adw::NavigationSplitView` (list pane min 320px, collapses < 680sp via 2nd `adw::Breakpoint`)
//!     - Sidebar page: `InboxListView`
//!     - Content page: `DetailView`

use std::rc::Rc;

use gtk4::gio;
use gtk4::prelude::*;
use libadwaita as adw;
use libadwaita::prelude::*;

use crate::i18n::tr;
use crate::runtime;
use crate::state::AppController;
use crate::views::add_account::build_add_account_dialog;
use crate::views::detail_view::DetailView;
use crate::views::inbox_list::InboxListView;
use crate::views::preferences::build_preferences_dialog;
use crate::views::sidebar::SidebarView;

/// Primary ForgeCue GNOME application window handle.
pub struct ForgeCueWindow {
    pub window: adw::ApplicationWindow,
    pub outer_split: adw::OverlaySplitView,
    pub inner_split: adw::NavigationSplitView,
    controller: AppController,
}

impl ForgeCueWindow {
    pub fn build(controller: AppController, width: i32, height: i32) -> Self {
        let window = adw::ApplicationWindow::builder()
            .application(controller.app())
            .title("ForgeCue")
            .default_width(width)
            .default_height(height)
            .width_request(360)
            .height_request(520)
            .build();

        let toast_overlay = adw::ToastOverlay::new();
        controller.set_toast_overlay(toast_overlay.clone());

        // Outer OverlaySplitView (Sidebar + Master/Detail area)
        let outer_split = adw::OverlaySplitView::builder()
            .sidebar_width_fraction(0.22)
            .min_sidebar_width(230.0)
            .max_sidebar_width(290.0)
            .pin_sidebar(true)
            .build();

        // Inner NavigationSplitView (Inbox List + Detail Reader)
        let inner_split = adw::NavigationSplitView::builder()
            .sidebar_width_fraction(0.44)
            .min_sidebar_width(320.0)
            .max_sidebar_width(480.0)
            .build();

        // Dialog openers shared with child views
        let on_add_account: Rc<dyn Fn()> = {
            let ctrl = controller.clone();
            let win = window.clone();
            Rc::new(move || {
                let dlg = build_add_account_dialog(ctrl.clone());
                dlg.present(Some(&win));
            })
        };

        let on_open_preferences: Rc<dyn Fn()> = {
            let ctrl = controller.clone();
            let win = window.clone();
            let open_add = Rc::clone(&on_add_account);
            Rc::new(move || {
                let dlg = build_preferences_dialog(ctrl.clone(), Rc::clone(&open_add));
                dlg.present(Some(&win));
            })
        };

        // Construct the 3 panes
        let sidebar = Rc::new(SidebarView::build(
            controller.clone(),
            outer_split.clone(),
            Rc::clone(&on_add_account),
        ));
        let inbox_list = Rc::new(InboxListView::build(
            controller.clone(),
            outer_split.clone(),
            inner_split.clone(),
            Rc::clone(&on_add_account),
            Rc::clone(&on_open_preferences),
        ));
        let detail_view = Rc::new(DetailView::build(controller.clone()));

        outer_split.set_sidebar(Some(&sidebar.root));
        inner_split.set_sidebar(Some(&inbox_list.page));
        inner_split.set_content(Some(&detail_view.page));
        outer_split.set_content(Some(&inner_split));

        toast_overlay.set_child(Some(&outer_split));
        window.set_content(Some(&toast_overlay));

        // ---- Adaptive AdwBreakpoints ----
        // 1. Below 1000sp: collapse outer navigation sidebar into overlay drawer.
        let bp_outer = adw::Breakpoint::new(adw::BreakpointCondition::new_length(
            adw::BreakpointConditionLengthType::MaxWidth,
            1000.0,
            adw::LengthUnit::Sp,
        ));
        bp_outer.add_setter(&outer_split, "collapsed", Some(&true.to_value()));
        window.add_breakpoint(bp_outer);

        // 2. Below 680sp: collapse BOTH outer sidebar AND inner list/detail split into single-column stack
        // (Libadwaita activates only the single most-restrictive matching breakpoint at a time).
        let bp_inner = adw::Breakpoint::new(adw::BreakpointCondition::new_length(
            adw::BreakpointConditionLengthType::MaxWidth,
            680.0,
            adw::LengthUnit::Sp,
        ));
        bp_inner.add_setter(&outer_split, "collapsed", Some(&true.to_value()));
        bp_inner.add_setter(&inner_split, "collapsed", Some(&true.to_value()));
        window.add_breakpoint(bp_inner);

        // ---- Window GActions (wired to primary popover menu & keyboard shortcuts) ----
        install_window_actions(
            &window,
            controller.clone(),
            Rc::clone(&inbox_list),
            Rc::clone(&on_open_preferences),
        );

        // ---- Window focus refresh (throttled inside Engine) ----
        if !controller.is_demo_mode() {
            let engine = controller.engine().clone();
            window.connect_is_active_notify(move |win| {
                if win.is_active() {
                    let eng = engine.clone();
                    runtime::spawn(async move {
                        let _ = eng.notify_window_focused().await;
                    });
                }
            });
        }

        // ---- Reactive listener wiring ----
        let refresh_all_fn: Rc<dyn Fn()> = {
            let sb = Rc::clone(&sidebar);
            let il = Rc::clone(&inbox_list);
            let dv = Rc::clone(&detail_view);
            let inner = inner_split.clone();
            let ctrl = controller.clone();
            Rc::new(move || {
                sb.refresh();
                il.refresh();
                dv.refresh();

                let ui = ctrl.ui_state();
                if inner.is_collapsed() && ui.detail_requested && ui.selected_key.is_some() {
                    inner.set_show_content(true);
                    ctrl.clear_detail_request();
                }
            })
        };

        controller.on_change({
            let refresh_cb = Rc::clone(&refresh_all_fn);
            move || refresh_cb()
        });

        // Initial render
        refresh_all_fn();

        Self {
            window,
            outer_split,
            inner_split,
            controller,
        }
    }

    pub fn present_preferences(&self) -> adw::PreferencesDialog {
        let ctrl = self.controller.clone();
        let win = self.window.clone();
        let open_add: Rc<dyn Fn()> = Rc::new(move || {
            let dlg = build_add_account_dialog(ctrl.clone());
            dlg.present(Some(&win));
        });
        let dlg = build_preferences_dialog(self.controller.clone(), open_add);
        dlg.present(Some(&self.window));
        dlg
    }

    pub fn present_add_account(&self) -> adw::Dialog {
        let dlg = build_add_account_dialog(self.controller.clone());
        dlg.present(Some(&self.window));
        dlg
    }
}

fn install_window_actions(
    window: &adw::ApplicationWindow,
    controller: AppController,
    inbox_list: Rc<InboxListView>,
    on_open_preferences: Rc<dyn Fn()>,
) {
    // Refresh (Ctrl+R)
    let act_refresh = gio::SimpleAction::new("refresh", None);
    {
        let ctrl = controller.clone();
        act_refresh.connect_activate(move |_, _| ctrl.refresh(true));
    }
    window.add_action(&act_refresh);

    // Search (Ctrl+F)
    let act_search = gio::SimpleAction::new("search", None);
    {
        let il = Rc::clone(&inbox_list);
        act_search.connect_activate(move |_, _| il.activate_search());
    }
    window.add_action(&act_search);

    // Preferences (Ctrl+,)
    let act_prefs = gio::SimpleAction::new("preferences", None);
    {
        let cb = Rc::clone(&on_open_preferences);
        act_prefs.connect_activate(move |_, _| cb());
    }
    window.add_action(&act_prefs);

    // Keyboard Shortcuts (Ctrl+?)
    let act_shortcuts = gio::SimpleAction::new("shortcuts", None);
    {
        let win = window.clone();
        act_shortcuts.connect_activate(move |_, _| {
            let dlg = build_shortcuts_dialog();
            dlg.present(Some(&win));
        });
    }
    window.add_action(&act_shortcuts);

    // About ForgeCue
    let act_about = gio::SimpleAction::new("about", None);
    {
        let win = window.clone();
        act_about.connect_activate(move |_, _| {
            let about = adw::AboutDialog::builder()
                .application_name("ForgeCue")
                .application_icon("io.forgecue.Gnome")
                .version(env!("CARGO_PKG_VERSION"))
                .developer_name("ForgeCue Contributors")
                .license_type(gtk4::License::MitX11)
                .website("https://github.com/KaranocaVe/forgecue")
                .issue_url("https://github.com/KaranocaVe/forgecue/issues")
                .comments(tr(
                    "Native GNOME notification inbox powered by ForgeCue Rust Core.",
                    "由 ForgeCue Rust 核心驱动的原生 GNOME 开发者通知收件箱。",
                ))
                .build();
            about.present(Some(&win));
        });
    }
    window.add_action(&act_about);
}

/// Native Libadwaita Keyboard Shortcuts `adw::Dialog` (avoids deprecated `gtk4::ShortcutsWindow`).
fn build_shortcuts_dialog() -> adw::Dialog {
    let dialog = adw::Dialog::builder()
        .title(tr("Keyboard Shortcuts", "快捷键"))
        .content_width(440)
        .content_height(400)
        .build();

    let toolbar = adw::ToolbarView::new();
    let header = adw::HeaderBar::new();
    toolbar.add_top_bar(&header);

    let page = adw::PreferencesPage::new();

    let nav_group = adw::PreferencesGroup::builder()
        .title(tr("General", "通用"))
        .build();
    add_shortcut_row(&nav_group, tr("Refresh Inbox", "刷新收件箱"), "Ctrl + R");
    add_shortcut_row(
        &nav_group,
        tr("Search Notifications", "搜索通知"),
        "Ctrl + F",
    );
    add_shortcut_row(&nav_group, tr("Preferences", "偏好设置"), "Ctrl + ,");
    add_shortcut_row(&nav_group, tr("Keyboard Shortcuts", "快捷键"), "Ctrl + ?");
    add_shortcut_row(&nav_group, tr("Quit ForgeCue", "退出 ForgeCue"), "Ctrl + Q");
    page.add(&nav_group);

    toolbar.set_content(Some(&page));
    dialog.set_child(Some(&toolbar));
    dialog
}

fn add_shortcut_row(group: &adw::PreferencesGroup, title: &str, accel: &str) {
    let row = adw::ActionRow::builder().title(title).build();
    let badge = gtk4::Label::new(Some(accel));
    badge.add_css_class("fc-keycap");
    badge.set_valign(gtk4::Align::Center);
    row.add_suffix(&badge);
    group.add(&row);
}
