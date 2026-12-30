//! Adaptive 3-pane GNOME window shell (`adw::ApplicationWindow`, App ID `io.forgecue.Gnome`).
//!
//! Layout hierarchy (GNOME 48 / Libadwaita 1.7):
//! - Root `adw::ToastOverlay`
//! - Outer `adw::OverlaySplitView` (sidebar 216..264px, collapses < 980sp via `adw::Breakpoint`)
//!   - Sidebar (`SidebarView` — native `--sidebar-bg-color`)
//!   - Inner `adw::NavigationSplitView` (list pane 320..440px, collapses < 680sp via 2nd `adw::Breakpoint`)
//!     - Sidebar page: `InboxListView` (native `--secondary-sidebar-bg-color`)
//!     - Content page: `DetailView` (native `--window-bg-color`)
//!
//! All window-scoped listeners, toast overlay weak references, and `StyleManager` signal
//! handlers are unregistered on `window.connect_destroy(...)` so closing the window releases
//! the entire GTK widget tree cleanly without leaks.

use std::cell::Cell;
use std::rc::Rc;

#[cfg(feature = "screenshot-demo")]
use forgecue::ForgeKind;
use gtk4::gdk;
use gtk4::gio;
use gtk4::glib;
use gtk4::prelude::*;
use libadwaita as adw;
use libadwaita::prelude::*;

use crate::i18n::tr;
use crate::runtime;
use crate::state::{AppController, UiRefreshBundle};
use crate::views::action_dispatcher::NotificationActionDispatcher;
use crate::views::add_account::build_add_account_dialog;
#[cfg(feature = "screenshot-demo")]
use crate::views::add_account::build_add_account_dialog_for_demo;
use crate::views::detail_view::DetailView;
use crate::views::inbox_list::InboxListView;
use crate::views::preferences::build_preferences_dialog;
use crate::views::sidebar::SidebarView;

/// Primary ForgeCue GNOME application window handle.
pub(crate) struct ForgeCueWindow {
    pub(crate) window: adw::ApplicationWindow,
    #[cfg(feature = "screenshot-demo")]
    pub(crate) outer_split: adw::OverlaySplitView,
    #[cfg(feature = "screenshot-demo")]
    pub(crate) inner_split: adw::NavigationSplitView,
    #[cfg(feature = "screenshot-demo")]
    inbox_list: Rc<InboxListView>,
    #[cfg(feature = "screenshot-demo")]
    controller: AppController,
}

impl ForgeCueWindow {
    pub(crate) fn build(controller: &AppController, width: i32, height: i32) -> Self {
        let window = adw::ApplicationWindow::builder()
            .application(controller.app())
            .title("ForgeCue")
            .default_width(width)
            .default_height(height)
            .width_request(360)
            .height_request(520)
            .build();

        let hc_handler_id = attach_high_contrast_sync(&window);

        let toast_overlay = adw::ToastOverlay::new();
        controller.set_toast_overlay(&toast_overlay);

        let outer_split = adw::OverlaySplitView::builder()
            .sidebar_width_fraction(0.20)
            .min_sidebar_width(216.0)
            .max_sidebar_width(264.0)
            .build();

        let inner_split = adw::NavigationSplitView::builder()
            .sidebar_width_fraction(0.42)
            .min_sidebar_width(320.0)
            .max_sidebar_width(440.0)
            .build();

        // Dialog openers capture a weak window reference so they never create a reference cycle.
        let on_add_account: Rc<dyn Fn()> = {
            let ctrl = controller.clone();
            let win_weak = window.downgrade();
            Rc::new(move || {
                if let Some(win) = win_weak.upgrade() {
                    let dlg = build_add_account_dialog(&ctrl);
                    dlg.present(Some(&win));
                }
            })
        };

        let on_open_preferences: crate::views::inbox_list::OpenPreferencesFn = {
            let ctrl = controller.clone();
            let win_weak = window.downgrade();
            let open_add = Rc::clone(&on_add_account);
            Rc::new(move |initial_page| {
                if let Some(win) = win_weak.upgrade() {
                    let dlg =
                        build_preferences_dialog(ctrl.clone(), Rc::clone(&open_add), initial_page);
                    dlg.present(Some(&win));
                }
            })
        };

        let sidebar = Rc::new(SidebarView::build(
            controller.clone(),
            &outer_split,
            Rc::clone(&on_add_account),
        ));
        let inbox_list = Rc::new(InboxListView::build(
            controller.clone(),
            &outer_split,
            &inner_split,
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

        install_breakpoints(&window, &outer_split, &inner_split);
        let (act_refresh, act_mark_all_read) = install_window_actions(
            &window,
            controller.clone(),
            &outer_split,
            &inbox_list,
            on_open_preferences,
        );
        install_triage_key_controller(&window, controller.clone());
        attach_focus_refresh(&window, controller);

        // Clear selection when navigating Back in collapsed narrow mode so single-clicking the
        // same notification again cleanly re-opens the detail pane.
        {
            let ctrl_back = controller.clone();
            let was_showing = Cell::new(inner_split.shows_content());
            inner_split.connect_show_content_notify(move |split| {
                let now_showing = split.shows_content();
                let prev = was_showing.replace(now_showing);
                if prev
                    && !now_showing
                    && split.is_collapsed()
                    && ctrl_back.ui_state().selected_key.is_some()
                {
                    ctrl_back.select_notification(None, false);
                }
            });
        }

        // ---- Reactive listener wiring sharing a single pre-fetched UiRefreshBundle ----
        let refresh_all_fn: Rc<dyn Fn(&UiRefreshBundle)> = {
            let sb = Rc::clone(&sidebar);
            let il = Rc::clone(&inbox_list);
            let dv = Rc::clone(&detail_view);
            let inner = inner_split.clone();
            let ctrl = controller.clone();
            let refresh_action = act_refresh.clone();
            let mark_read_action = act_mark_all_read;
            Rc::new(move |bundle| {
                sb.refresh(bundle);
                il.refresh(bundle);
                dv.refresh(bundle);

                let has_accounts = !bundle.snapshot.accounts.is_empty();
                let syncing = ctrl.progress().in_progress;
                refresh_action.set_enabled(has_accounts && !syncing);
                mark_read_action.set_enabled(has_accounts && bundle.snapshot.unread_count > 0);

                if inner.is_collapsed() {
                    if bundle.ui.selected_key.is_none() {
                        inner.set_show_content(false);
                        ctrl.clear_detail_request();
                    } else if bundle.ui.detail_requested {
                        inner.set_show_content(true);
                        ctrl.clear_detail_request();
                    }
                } else if bundle.ui.detail_requested {
                    ctrl.clear_detail_request();
                }
            })
        };

        let change_listener_id = controller.on_change({
            let refresh_cb = Rc::clone(&refresh_all_fn);
            move |bundle| refresh_cb(bundle)
        });

        let progress_listener_id = controller.on_progress_change({
            let il = Rc::clone(&inbox_list);
            let ctrl = controller.clone();
            move || {
                il.refresh_progress();
                let has_accounts = !ctrl.snapshot().accounts.is_empty();
                act_refresh.set_enabled(has_accounts && !ctrl.progress().in_progress);
            }
        });

        let clock_slot = attach_relative_time_clock(&window, controller);

        // Release all controller-owned strong widget closures, timers, and StyleManager handlers on destroy.
        {
            let ctrl_destroy = controller.clone();
            let overlay_weak = toast_overlay.downgrade();
            let mgr_weak = adw::StyleManager::default().downgrade();
            let hc_slot = Cell::new(Some(hc_handler_id));
            let change_slot = Cell::new(Some(change_listener_id));
            let progress_slot = Cell::new(Some(progress_listener_id));
            window.connect_destroy(move |_| {
                if let Some(source_id) = clock_slot.take() {
                    source_id.remove();
                }
                if let (Some(mgr), Some(id)) = (mgr_weak.upgrade(), hc_slot.take()) {
                    mgr.disconnect(id);
                }
                if let Some(id) = change_slot.take() {
                    ctrl_destroy.remove_change_listener(id);
                }
                if let Some(id) = progress_slot.take() {
                    ctrl_destroy.remove_progress_listener(id);
                }
                if let Some(overlay) = overlay_weak.upgrade() {
                    ctrl_destroy.clear_toast_overlay(&overlay);
                }
            });
        }

        // Initial render from a single coherent bundle.
        let initial_bundle = controller.build_refresh_bundle();
        refresh_all_fn(&initial_bundle);

        Self {
            window,
            #[cfg(feature = "screenshot-demo")]
            outer_split,
            #[cfg(feature = "screenshot-demo")]
            inner_split,
            #[cfg(feature = "screenshot-demo")]
            inbox_list,
            #[cfg(feature = "screenshot-demo")]
            controller: controller.clone(),
        }
    }

    #[cfg(feature = "screenshot-demo")]
    pub(crate) fn present_preferences(&self) -> adw::PreferencesDialog {
        let ctrl = self.controller.clone();
        let win_weak = self.window.downgrade();
        let open_add: Rc<dyn Fn()> = Rc::new(move || {
            if let Some(win) = win_weak.upgrade() {
                let dlg = build_add_account_dialog(&ctrl);
                dlg.present(Some(&win));
            }
        });
        let dlg = build_preferences_dialog(self.controller.clone(), open_add, None);
        dlg.present(Some(&self.window));
        dlg
    }

    #[cfg(feature = "screenshot-demo")]
    pub(crate) fn present_add_account(&self) -> adw::Dialog {
        let dlg = build_add_account_dialog(&self.controller);
        dlg.present(Some(&self.window));
        dlg
    }

    #[cfg(feature = "screenshot-demo")]
    pub(crate) fn present_add_account_for_demo(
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

    #[cfg(feature = "screenshot-demo")]
    pub(crate) fn present_shortcuts(&self) -> adw::Dialog {
        let dlg = build_shortcuts_dialog();
        dlg.present(Some(&self.window));
        dlg
    }

    #[cfg(feature = "screenshot-demo")]
    pub(crate) fn show_view_options(&self) {
        self.inbox_list.options_btn.popup();
    }

    #[cfg(feature = "screenshot-demo")]
    pub(crate) fn hide_view_options(&self) {
        self.inbox_list.options_btn.popdown();
    }

    #[cfg(feature = "screenshot-demo")]
    pub(crate) fn view_options_button(&self) -> &gtk4::MenuButton {
        &self.inbox_list.options_btn
    }

    #[cfg(feature = "screenshot-demo")]
    pub(crate) fn view_options_popover(&self) -> &gtk4::Popover {
        &self.inbox_list.options_popover
    }
}

fn attach_high_contrast_sync(window: &adw::ApplicationWindow) -> glib::SignalHandlerId {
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
    style_mgr.connect_high_contrast_notify(sync_hc)
}

fn install_breakpoints(
    window: &adw::ApplicationWindow,
    outer_split: &adw::OverlaySplitView,
    inner_split: &adw::NavigationSplitView,
) {
    // 1. Below 980sp: collapse outer navigation sidebar into overlay drawer.
    let bp_outer = adw::Breakpoint::new(adw::BreakpointCondition::new_length(
        adw::BreakpointConditionLengthType::MaxWidth,
        980.0,
        adw::LengthUnit::Sp,
    ));
    bp_outer.add_setter(outer_split, "collapsed", Some(&true.to_value()));
    window.add_breakpoint(bp_outer);

    // 2. Below 680sp: collapse BOTH outer sidebar AND inner list/detail split into single-column stack.
    let bp_inner = adw::Breakpoint::new(adw::BreakpointCondition::new_length(
        adw::BreakpointConditionLengthType::MaxWidth,
        680.0,
        adw::LengthUnit::Sp,
    ));
    bp_inner.add_setter(outer_split, "collapsed", Some(&true.to_value()));
    bp_inner.add_setter(inner_split, "collapsed", Some(&true.to_value()));
    window.add_breakpoint(bp_inner);
}

fn attach_relative_time_clock(
    window: &adw::ApplicationWindow,
    controller: &AppController,
) -> Rc<Cell<Option<glib::SourceId>>> {
    let slot: Rc<Cell<Option<glib::SourceId>>> = Rc::new(Cell::new(None));
    if controller.is_demo_mode() {
        return slot;
    }
    let win_weak = window.downgrade();
    let ctrl_clock = controller.clone();
    let slot_cb = Rc::clone(&slot);
    let source_id = glib::timeout_add_seconds_local(60, move || {
        if win_weak.upgrade().is_none() {
            slot_cb.set(None);
            return glib::ControlFlow::Break;
        }
        ctrl_clock.refresh_relative_times();
        glib::ControlFlow::Continue
    });
    slot.set(Some(source_id));
    slot
}

fn attach_focus_refresh(window: &adw::ApplicationWindow, controller: &AppController) {
    if controller.is_demo_mode() {
        return;
    }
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

fn install_window_actions(
    window: &adw::ApplicationWindow,
    controller: AppController,
    outer_split: &adw::OverlaySplitView,
    inbox_list: &Rc<InboxListView>,
    on_open_preferences: crate::views::inbox_list::OpenPreferencesFn,
) -> (gio::SimpleAction, gio::SimpleAction) {
    let act_refresh = gio::SimpleAction::new("refresh", None);
    {
        let ctrl = controller.clone();
        let win_weak = window.downgrade();
        act_refresh.connect_activate(move |_, _| {
            if let Some(win) = win_weak.upgrade()
                && win.visible_dialog().is_none()
                && !ctrl.snapshot().accounts.is_empty()
                && !ctrl.progress().in_progress
            {
                ctrl.refresh(true);
            }
        });
    }
    window.add_action(&act_refresh);

    let act_mark_all_read = gio::SimpleAction::new("mark-all-read", None);
    {
        let ctrl = controller;
        let win_weak = window.downgrade();
        act_mark_all_read.connect_activate(move |_, _| {
            if let Some(win) = win_weak.upgrade()
                && win.visible_dialog().is_none()
            {
                let snap = ctrl.snapshot();
                if !snap.accounts.is_empty() && snap.unread_count > 0 {
                    ctrl.mark_all(false);
                }
            }
        });
    }
    window.add_action(&act_mark_all_read);

    let act_toggle_sidebar = gio::SimpleAction::new("toggle-sidebar", None);
    {
        let split_weak = outer_split.downgrade();
        let win_weak = window.downgrade();
        act_toggle_sidebar.connect_activate(move |_, _| {
            if let Some(win) = win_weak.upgrade()
                && win.visible_dialog().is_none()
                && let Some(split) = split_weak.upgrade()
            {
                split.set_show_sidebar(!split.shows_sidebar());
            }
        });
    }
    window.add_action(&act_toggle_sidebar);

    let act_search = gio::SimpleAction::new("search", None);
    {
        let il_weak = Rc::downgrade(inbox_list);
        let win_weak = window.downgrade();
        act_search.connect_activate(move |_, _| {
            if let Some(win) = win_weak.upgrade()
                && win.visible_dialog().is_none()
                && let Some(il) = il_weak.upgrade()
            {
                il.activate_search();
            }
        });
    }
    window.add_action(&act_search);

    let act_prefs = gio::SimpleAction::new("preferences", None);
    {
        let win_weak = window.downgrade();
        act_prefs.connect_activate(move |_, _| {
            if let Some(win) = win_weak.upgrade()
                && win.visible_dialog().is_none()
            {
                on_open_preferences(None);
            }
        });
    }
    window.add_action(&act_prefs);

    let act_shortcuts = gio::SimpleAction::new("shortcuts", None);
    {
        let win_weak = window.downgrade();
        act_shortcuts.connect_activate(move |_, _| {
            if let Some(win) = win_weak.upgrade()
                && win.visible_dialog().is_none()
            {
                let dlg = build_shortcuts_dialog();
                dlg.present(Some(&win));
            }
        });
    }
    window.add_action(&act_shortcuts);

    let act_about = gio::SimpleAction::new("about", None);
    {
        let win_weak = window.downgrade();
        act_about.connect_activate(move |_, _| {
            if let Some(win) = win_weak.upgrade()
                && win.visible_dialog().is_none()
            {
                present_about_dialog(&win);
            }
        });
    }
    window.add_action(&act_about);

    (act_refresh, act_mark_all_read)
}

fn present_about_dialog(win: &adw::ApplicationWindow) {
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
    about.present(Some(win));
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
    let win_weak = window.downgrade();
    key_ctrl.connect_key_pressed(move |_ctrl, keyval, _keycode, state| {
        let Some(win_ref) = win_weak.upgrade() else {
            return glib::Propagation::Proceed;
        };
        handle_triage_key_press(&win_ref, &controller, keyval, state)
    });
    window.add_controller(key_ctrl);
}

fn handle_triage_key_press(
    win_ref: &adw::ApplicationWindow,
    controller: &AppController,
    keyval: gdk::Key,
    state: gdk::ModifierType,
) -> glib::Propagation {
    if !matches!(
        keyval,
        gdk::Key::m | gdk::Key::M | gdk::Key::e | gdk::Key::E | gdk::Key::o | gdk::Key::O
    ) {
        return glib::Propagation::Proceed;
    }

    if is_triage_shortcut_blocked(win_ref, state) {
        return glib::Propagation::Proceed;
    }

    let Some(notif) = controller.selected_notification() else {
        return glib::Propagation::Proceed;
    };

    match keyval {
        gdk::Key::m | gdk::Key::M => {
            NotificationActionDispatcher::mark_read(controller, &notif);
            glib::Propagation::Stop
        }
        gdk::Key::e | gdk::Key::E => {
            NotificationActionDispatcher::mark_done(controller, &notif, Some(win_ref.upcast_ref()));
            glib::Propagation::Stop
        }
        gdk::Key::o | gdk::Key::O => {
            NotificationActionDispatcher::open_in_browser(controller, &notif);
            glib::Propagation::Stop
        }
        _ => glib::Propagation::Proceed,
    }
}

fn is_triage_shortcut_blocked(win_ref: &adw::ApplicationWindow, state: gdk::ModifierType) -> bool {
    if win_ref.visible_dialog().is_some()
        || has_visible_popover(win_ref.upcast_ref::<gtk4::Widget>())
    {
        return true;
    }
    let mods = state
        & (gdk::ModifierType::CONTROL_MASK
            | gdk::ModifierType::ALT_MASK
            | gdk::ModifierType::SUPER_MASK
            | gdk::ModifierType::META_MASK);
    if !mods.is_empty() {
        return true;
    }
    if let Some(focus) = gtk4::prelude::GtkWindowExt::focus(win_ref)
        && (focus.is::<gtk4::Editable>()
            || focus.is::<gtk4::TextView>()
            || focus.ancestor(gtk4::Popover::static_type()).is_some())
    {
        return true;
    }
    false
}

/// Native Libadwaita Keyboard Shortcuts `adw::Dialog` (avoids deprecated `gtk4::ShortcutsWindow`).
fn build_shortcuts_dialog() -> adw::Dialog {
    let dialog = adw::Dialog::builder()
        .title(tr("Keyboard Shortcuts"))
        .content_width(440)
        .content_height(560)
        .build();

    let toolbar = adw::ToolbarView::new();
    let header = adw::HeaderBar::new();
    toolbar.add_top_bar(&header);

    let page = adw::PreferencesPage::new();

    let nav_group = adw::PreferencesGroup::builder()
        .title(glib::markup_escape_text(tr("Navigation")))
        .build();
    add_shortcut_row(&nav_group, tr("Toggle Sidebar"), "F9");
    add_shortcut_row(&nav_group, tr("Search Notifications"), "<Primary>f");
    add_shortcut_row(&nav_group, tr("Refresh Inbox"), "<Primary>r");
    page.add(&nav_group);

    let triage_group = adw::PreferencesGroup::builder()
        .title(glib::markup_escape_text(tr("Triage")))
        .build();
    add_shortcut_row(&triage_group, tr("Mark as Read"), "m");
    add_shortcut_row(&triage_group, tr("Mark as Done"), "e");
    add_shortcut_row(&triage_group, tr("Open in Browser"), "o");
    page.add(&triage_group);

    let app_group = adw::PreferencesGroup::builder()
        .title(glib::markup_escape_text(tr("Application")))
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
