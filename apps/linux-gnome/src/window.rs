//! Adaptive 3-pane GNOME window shell (`adw::ApplicationWindow`, App ID `io.forgecue.Gnome`).
//!
//! Layout hierarchy (GNOME 48 / Libadwaita 1.7):
//! - Root `adw::ToastOverlay`
//! - Outer `adw::OverlaySplitView` (sidebar 216..264px, collapses < 980sp via `adw::Breakpoint`)
//!   - Sidebar (`SidebarView` — native `--sidebar-bg-color`)
//!   - Inner `adw::NavigationSplitView` (list pane 320..440px, collapses < 680sp via 2nd `adw::Breakpoint`)
//!     - Sidebar page: `InboxListView` (native `--secondary-sidebar-bg-color`)
//!     - Content page: `DetailView` (native `--window-bg-color`)

use std::rc::Rc;

use forgecue::{DoneSemantics, ForgeKind};
use gtk4::gdk;
use gtk4::gio;
use gtk4::prelude::*;
use libadwaita as adw;
use libadwaita::prelude::*;

use crate::i18n::tr;
use crate::runtime;
use crate::state::AppController;
use crate::views::add_account::{build_add_account_dialog, build_add_account_dialog_for_demo};
use crate::views::confirm_destructive_delete;
use crate::views::detail_view::DetailView;
use crate::views::inbox_list::InboxListView;
use crate::views::preferences::build_preferences_dialog;
use crate::views::sidebar::SidebarView;

/// Primary ForgeCue GNOME application window handle.
pub struct ForgeCueWindow {
    pub window: adw::ApplicationWindow,
    pub outer_split: adw::OverlaySplitView,
    pub inner_split: adw::NavigationSplitView,
    inbox_list: Rc<InboxListView>,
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

        // Sync `.fc-high-contrast` CSS class with AdwStyleManager high-contrast setting
        // using a weak window reference so ApplicationWindow is never leaked on close.
        {
            let style_mgr = adw::StyleManager::default();
            let sync_hc = {
                let win_weak = window.downgrade();
                move |mgr: &adw::StyleManager| {
                    let Some(win) = win_weak.upgrade() else {
                        return;
                    };
                    if mgr.is_high_contrast() {
                        win.add_css_class("fc-high-contrast");
                    } else {
                        win.remove_css_class("fc-high-contrast");
                    }
                }
            };
            sync_hc(&style_mgr);
            let handler_id = style_mgr.connect_high_contrast_notify(sync_hc);
            let mgr_weak = style_mgr.downgrade();
            let handler_slot = std::cell::Cell::new(Some(handler_id));
            window.connect_destroy(move |_| {
                if let (Some(mgr), Some(id)) = (mgr_weak.upgrade(), handler_slot.take()) {
                    mgr.disconnect(id);
                }
            });
        }

        let toast_overlay = adw::ToastOverlay::new();
        controller.set_toast_overlay(toast_overlay.clone());

        // Outer OverlaySplitView (Sidebar + Master/Detail area)
        let outer_split = adw::OverlaySplitView::builder()
            .sidebar_width_fraction(0.20)
            .min_sidebar_width(216.0)
            .max_sidebar_width(264.0)
            .pin_sidebar(true)
            .build();

        // Inner NavigationSplitView (Inbox List + Detail Reader)
        let inner_split = adw::NavigationSplitView::builder()
            .sidebar_width_fraction(0.42)
            .min_sidebar_width(320.0)
            .max_sidebar_width(440.0)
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
        // 1. Below 980sp: collapse outer navigation sidebar into overlay drawer.
        let bp_outer = adw::Breakpoint::new(adw::BreakpointCondition::new_length(
            adw::BreakpointConditionLengthType::MaxWidth,
            980.0,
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
            outer_split.clone(),
            Rc::clone(&inbox_list),
            Rc::clone(&on_open_preferences),
        );

        // ---- Single-key inbox triage shortcuts (m = Mark Read, e = Done/Dismiss, o = Open) ----
        install_triage_key_controller(&window, controller.clone());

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
                if inner.is_collapsed() {
                    if ui.selected_key.is_none() {
                        inner.set_show_content(false);
                        ctrl.clear_detail_request();
                    } else if ui.detail_requested {
                        inner.set_show_content(true);
                        ctrl.clear_detail_request();
                    }
                } else if ui.detail_requested {
                    ctrl.clear_detail_request();
                }
            })
        };

        controller.on_change({
            let refresh_cb = Rc::clone(&refresh_all_fn);
            move || refresh_cb()
        });

        controller.on_progress_change({
            let il = Rc::clone(&inbox_list);
            move || il.refresh_progress()
        });

        // Initial render
        refresh_all_fn();

        Self {
            window,
            outer_split,
            inner_split,
            inbox_list,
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

    pub fn present_add_account_for_demo(
        &self,
        initial_forge: Option<ForgeKind>,
        initial_auth_tab: Option<&str>,
        preview_device_code: Option<&str>,
    ) -> adw::Dialog {
        let dlg = build_add_account_dialog_for_demo(
            self.controller.clone(),
            initial_forge,
            initial_auth_tab,
            preview_device_code,
        );
        dlg.present(Some(&self.window));
        dlg
    }

    pub fn present_shortcuts(&self) -> adw::Dialog {
        let dlg = build_shortcuts_dialog();
        dlg.present(Some(&self.window));
        dlg
    }

    pub fn show_view_options(&self) {
        self.inbox_list.options_btn.popup();
    }

    pub fn hide_view_options(&self) {
        self.inbox_list.options_btn.popdown();
    }

    pub fn view_options_button(&self) -> &gtk4::MenuButton {
        &self.inbox_list.options_btn
    }

    pub fn view_options_popover(&self) -> &gtk4::Popover {
        &self.inbox_list.options_popover
    }
}

fn install_window_actions(
    window: &adw::ApplicationWindow,
    controller: AppController,
    outer_split: adw::OverlaySplitView,
    inbox_list: Rc<InboxListView>,
    on_open_preferences: Rc<dyn Fn()>,
) {
    // Refresh (Ctrl+R)
    let act_refresh = gio::SimpleAction::new("refresh", None);
    {
        let ctrl = controller.clone();
        act_refresh.connect_activate(move |_, _| {
            if !ctrl.snapshot().accounts.is_empty() {
                ctrl.refresh(true);
            }
        });
    }
    window.add_action(&act_refresh);

    // Mark All Read
    let act_mark_all_read = gio::SimpleAction::new("mark-all-read", None);
    {
        let ctrl = controller;
        act_mark_all_read.connect_activate(move |_, _| {
            if !ctrl.snapshot().accounts.is_empty() {
                ctrl.mark_all(false);
            }
        });
    }
    window.add_action(&act_mark_all_read);

    // Toggle Sidebar (F9)
    let act_toggle_sidebar = gio::SimpleAction::new("toggle-sidebar", None);
    {
        let split = outer_split;
        act_toggle_sidebar.connect_activate(move |_, _| {
            split.set_show_sidebar(!split.shows_sidebar());
        });
    }
    window.add_action(&act_toggle_sidebar);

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
                .developer_name(tr("ForgeCue Contributors"))
                .license_type(gtk4::License::MitX11)
                .website("https://github.com/KaranocaVe/forgecue")
                .issue_url("https://github.com/KaranocaVe/forgecue/issues")
                .comments(tr(
                    "Native GNOME notification inbox powered by ForgeCue Rust Core",
                ))
                .build();
            about.present(Some(&win));
        });
    }
    window.add_action(&act_about);
}

fn has_visible_popover(widget: &gtk4::Widget) -> bool {
    if widget.is::<gtk4::Popover>() && widget.is_visible() {
        return true;
    }
    if let Some(mb) = widget.downcast_ref::<gtk4::MenuButton>()
        && mb.popover().is_some_and(|p| p.is_visible())
    {
        return true;
    }
    let mut child = widget.first_child();
    while let Some(c) = child {
        if has_visible_popover(&c) {
            return true;
        }
        child = c.next_sibling();
    }
    false
}

fn install_triage_key_controller(window: &adw::ApplicationWindow, controller: AppController) {
    let key_ctrl = gtk4::EventControllerKey::new();
    let win_ref = window.clone();
    key_ctrl.connect_key_pressed(move |_ctrl, keyval, _keycode, state| {
        if !matches!(
            keyval,
            gdk::Key::m | gdk::Key::M | gdk::Key::e | gdk::Key::E | gdk::Key::o | gdk::Key::O
        ) {
            return gtk4::glib::Propagation::Proceed;
        }

        // Never fire inbox triage shortcuts while a modal AdwDialog (Preferences, Add Account,
        // Shortcuts, About, or destructive AlertDialog) or any GtkPopover is presented.
        if win_ref.visible_dialog().is_some()
            || has_visible_popover(win_ref.upcast_ref::<gtk4::Widget>())
        {
            return gtk4::glib::Propagation::Proceed;
        }
        // Ignore modified shortcuts (Ctrl/Alt/Super) and ignore when focus is in an editable input
        // or inside a popover.
        let mods = state
            & (gdk::ModifierType::CONTROL_MASK
                | gdk::ModifierType::ALT_MASK
                | gdk::ModifierType::SUPER_MASK
                | gdk::ModifierType::META_MASK);
        if !mods.is_empty() {
            return gtk4::glib::Propagation::Proceed;
        }
        if let Some(focus) = gtk4::prelude::GtkWindowExt::focus(&win_ref)
            && (focus.is::<gtk4::Editable>()
                || focus.is::<gtk4::TextView>()
                || focus.ancestor(gtk4::Popover::static_type()).is_some())
        {
            return gtk4::glib::Propagation::Proceed;
        }

        let Some(notif) = controller.selected_notification() else {
            return gtk4::glib::Propagation::Proceed;
        };
        let caps = controller.capabilities_for(&notif.account_id);

        match keyval {
            gdk::Key::m | gdk::Key::M => {
                if notif.unread {
                    controller.mark_as_read(notif.account_id, vec![notif.id]);
                }
                gtk4::glib::Propagation::Stop
            }
            gdk::Key::e | gdk::Key::E => {
                match caps.done_semantics {
                    DoneSemantics::ArchiveInbox => {
                        controller.mark_as_done(
                            notif.account_id,
                            vec![notif.id],
                            tr("Marked as done"),
                        );
                    }
                    DoneSemantics::LocalDismiss => {
                        controller.mark_as_done(
                            notif.account_id,
                            vec![notif.id],
                            tr("Notification dismissed"),
                        );
                    }
                    DoneSemantics::DeleteRemote => {
                        confirm_destructive_delete(
                            &win_ref,
                            controller.clone(),
                            notif.account_id,
                            notif.id,
                            &notif.subject.title,
                        );
                    }
                    _ => {}
                }
                gtk4::glib::Propagation::Stop
            }
            gdk::Key::o | gdk::Key::O => {
                controller.open_notification(notif.account_id, notif.id);
                gtk4::glib::Propagation::Stop
            }
            _ => gtk4::glib::Propagation::Proceed,
        }
    });
    window.add_controller(key_ctrl);
}

/// Native Libadwaita Keyboard Shortcuts `adw::Dialog` (avoids deprecated `gtk4::ShortcutsWindow`).
fn build_shortcuts_dialog() -> adw::Dialog {
    let dialog = adw::Dialog::builder()
        .title(tr("Keyboard Shortcuts"))
        .content_width(440)
        .content_height(740)
        .build();

    let toolbar = adw::ToolbarView::new();
    let header = adw::HeaderBar::new();
    toolbar.add_top_bar(&header);

    let page = adw::PreferencesPage::new();

    let nav_group = adw::PreferencesGroup::builder()
        .title(tr("Navigation"))
        .build();
    add_shortcut_row(&nav_group, tr("Toggle Sidebar"), "F9");
    add_shortcut_row(&nav_group, tr("Search Notifications"), "<Primary>f");
    add_shortcut_row(&nav_group, tr("Refresh Inbox"), "<Primary>r");
    page.add(&nav_group);

    let triage_group = adw::PreferencesGroup::builder().title(tr("Triage")).build();
    add_shortcut_row(&triage_group, tr("Mark as Read"), "m");
    add_shortcut_row(&triage_group, tr("Mark as Done"), "e");
    add_shortcut_row(&triage_group, tr("Open in Browser"), "o");
    page.add(&triage_group);

    let app_group = adw::PreferencesGroup::builder()
        .title(tr("Application"))
        .build();
    add_shortcut_row(&app_group, tr("Preferences"), "<Primary>comma");
    add_shortcut_row(&app_group, tr("Keyboard Shortcuts"), "<Primary>question");
    add_shortcut_row(&app_group, tr("Quit ForgeCue"), "<Primary>q");
    page.add(&app_group);

    toolbar.set_content(Some(&page));
    dialog.set_child(Some(&toolbar));
    dialog
}

fn add_shortcut_row(group: &adw::PreferencesGroup, title: &str, accel: &str) {
    let row = adw::ActionRow::builder()
        .title(title)
        .use_markup(false)
        .build();
    let badge = gtk4::ShortcutLabel::new(accel);
    badge.set_valign(gtk4::Align::Center);
    row.add_suffix(&badge);
    group.add(&row);
}
