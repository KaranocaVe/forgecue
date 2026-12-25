//! Left navigation sidebar (`adw::ToolbarView` + `adw::HeaderBar` + `.navigation-sidebar`).
//!
//! Renders Smart Views (`All`, `Unread`, `Reviews`, `Mentions`, `Alerts`, `Tasks`, `Feeds`),
//! enrolled `Accounts` (with error dot & unread count), top `Sources` (containers), a bottom
//! `Add Account` button, and the primary `GtkPopoverMenu`.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use forgecue::InboxCategory;
use gtk4::gio;
use gtk4::prelude::*;
use libadwaita as adw;

use crate::i18n::{self, tr};
use crate::icons;
use crate::state::{AppController, NavSelection};

/// Sidebar view handle returned to the main window shell.
pub struct SidebarView {
    pub root: adw::ToolbarView,
    refresh_fn: Rc<dyn Fn()>,
}

impl SidebarView {
    pub fn build(
        controller: AppController,
        outer_split: adw::OverlaySplitView,
        on_add_account: Rc<dyn Fn()>,
    ) -> Self {
        let toolbar = adw::ToolbarView::new();

        // Top HeaderBar with brand title and primary popover menu.
        let header = adw::HeaderBar::new();
        header.set_show_end_title_buttons(false);

        let title_box = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
        title_box.set_valign(gtk4::Align::Center);
        let logo = gtk4::Image::from_icon_name("io.forgecue.Gnome");
        logo.set_pixel_size(20);
        let title_lbl = gtk4::Label::new(Some("ForgeCue"));
        title_lbl.add_css_class("heading");
        title_box.append(&logo);
        title_box.append(&title_lbl);
        header.set_title_widget(Some(&title_box));

        let menu = gio::Menu::new();
        let section_sync = gio::Menu::new();
        section_sync.append(Some(tr("Refresh", "立即刷新")), Some("win.refresh"));
        menu.append_section(None, &section_sync);

        let section_app = gio::Menu::new();
        section_app.append(Some(tr("Preferences", "偏好设置")), Some("win.preferences"));
        section_app.append(
            Some(tr("Keyboard Shortcuts", "快捷键")),
            Some("win.shortcuts"),
        );
        section_app.append(
            Some(tr("About ForgeCue", "关于 ForgeCue")),
            Some("win.about"),
        );
        menu.append_section(None, &section_app);

        let section_quit = gio::Menu::new();
        section_quit.append(Some(tr("Quit", "退出")), Some("app.quit"));
        menu.append_section(None, &section_quit);

        let menu_btn = gtk4::MenuButton::builder()
            .icon_name("fc-menu-symbolic")
            .tooltip_text(tr("Main Menu", "主菜单"))
            .menu_model(&menu)
            .primary(true)
            .build();
        header.pack_end(&menu_btn);
        toolbar.add_top_bar(&header);

        // Scrollable `.navigation-sidebar` ListBox.
        let list_box = gtk4::ListBox::new();
        list_box.add_css_class("navigation-sidebar");
        list_box.set_selection_mode(gtk4::SelectionMode::Single);

        let scrolled = gtk4::ScrolledWindow::builder()
            .hscrollbar_policy(gtk4::PolicyType::Never)
            .vexpand(true)
            .child(&list_box)
            .build();
        toolbar.set_content(Some(&scrolled));

        // Bottom Add Account bar.
        let bottom_bar = gtk4::Box::new(gtk4::Orientation::Horizontal, 6);
        bottom_bar.set_margin_top(6);
        bottom_bar.set_margin_bottom(8);
        bottom_bar.set_margin_start(10);
        bottom_bar.set_margin_end(10);

        let add_btn = gtk4::Button::new();
        add_btn.add_css_class("flat");
        add_btn.set_hexpand(true);
        let add_inner = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
        add_inner.set_halign(gtk4::Align::Center);
        add_inner.append(&gtk4::Image::from_icon_name("fc-add-symbolic"));
        let add_lbl = gtk4::Label::new(Some(tr("Add Account", "添加账户")));
        add_lbl.add_css_class("heading");
        add_inner.append(&add_lbl);
        add_btn.set_child(Some(&add_inner));
        {
            let cb = Rc::clone(&on_add_account);
            add_btn.connect_clicked(move |_| cb());
        }
        bottom_bar.append(&add_btn);
        toolbar.add_bottom_bar(&bottom_bar);

        // Mapping from ListBoxRow index -> NavSelection (rebuilt when snapshot/facets change).
        let row_targets: Rc<RefCell<Vec<Option<NavSelection>>>> = Rc::new(RefCell::new(Vec::new()));
        let updating = Rc::new(Cell::new(false));

        {
            let ctrl = controller.clone();
            let targets = Rc::clone(&row_targets);
            let updating_flag = Rc::clone(&updating);
            let split = outer_split.clone();
            list_box.connect_row_selected(move |_lb, maybe_row| {
                if updating_flag.get() {
                    return;
                }
                if let Some(row) = maybe_row {
                    let idx = row.index();
                    if idx >= 0
                        && let Some(Some(nav)) = targets.borrow().get(idx as usize)
                    {
                        ctrl.set_nav(nav.clone());
                        if split.is_collapsed() {
                            split.set_show_sidebar(false);
                        }
                    }
                }
            });
        }

        let refresh_fn: Rc<dyn Fn()> = {
            let ctrl = controller.clone();
            let lb = list_box.clone();
            let targets = Rc::clone(&row_targets);
            let updating_flag = Rc::clone(&updating);
            Rc::new(move || {
                updating_flag.set(true);

                while let Some(child) = lb.first_child() {
                    lb.remove(&child);
                }
                targets.borrow_mut().clear();

                let snap = ctrl.snapshot();
                let facets = ctrl.facet_counts();
                let containers = ctrl.container_summaries();
                let active_nav = ctrl.ui_state().nav;

                let mut row_to_select: Option<gtk4::ListBoxRow> = None;

                // 1. Smart Views
                for &cat in InboxCategory::ALL {
                    let count = match cat {
                        InboxCategory::All => snap.total_count,
                        InboxCategory::Unread => snap.unread_count,
                        _ => *facets.categories.get(&cat).unwrap_or(&0),
                    };
                    let pill_class = if cat == InboxCategory::Unread && count > 0 {
                        Some("fc-count-pill-accent")
                    } else if cat == InboxCategory::Alerts && snap.urgent_unread_count > 0 {
                        Some("fc-count-pill-error")
                    } else {
                        None
                    };
                    let nav = NavSelection::SmartView(cat);
                    let row = build_nav_row(
                        icons::smart_view_icon(cat),
                        i18n::smart_view_label(cat),
                        None,
                        count,
                        pill_class,
                        None,
                    );
                    if active_nav == nav {
                        row_to_select = Some(row.clone());
                    }
                    lb.append(&row);
                    targets.borrow_mut().push(Some(nav));
                }

                // 2. Accounts section
                if !snap.accounts.is_empty() {
                    lb.append(&build_section_header(tr("Accounts", "账户")));
                    targets.borrow_mut().push(None);

                    for account in &snap.accounts {
                        let unread = *snap.per_account_unread.get(&account.id).unwrap_or(&0);
                        let bucket = snap
                            .account_notifications
                            .iter()
                            .find(|b| b.account_id == account.id);
                        let has_error = bucket.is_some_and(|b| b.error.is_some() || b.sso_required);
                        let error_tip = bucket.and_then(|b| {
                            if b.sso_required {
                                Some(tr("SSO authorization required", "需要 SSO 授权").to_string())
                            } else {
                                b.error.as_ref().map(|e| e.message.clone())
                            }
                        });

                        let nav = NavSelection::Account(account.id.clone());
                        let subtitle = account.forge.display_name();
                        let row = build_nav_row(
                            icons::forge_icon(&account.forge),
                            &account.display_handle(),
                            Some(subtitle),
                            unread,
                            if has_error {
                                Some("fc-count-pill-error")
                            } else {
                                None
                            },
                            Some((has_error, error_tip)),
                        );
                        if active_nav == nav {
                            row_to_select = Some(row.clone());
                        }
                        lb.append(&row);
                        targets.borrow_mut().push(Some(nav));
                    }
                }

                // 3. Sources (top containers) section
                if !containers.is_empty() {
                    lb.append(&build_section_header(tr("Sources", "仓库与来源")));
                    targets.borrow_mut().push(None);

                    for summary in containers.iter().take(7) {
                        let nav = NavSelection::Container {
                            account_id: summary.account_id.clone(),
                            full_name: summary.full_name.clone(),
                        };
                        let row = build_nav_row(
                            "fc-repo-symbolic",
                            &summary.display_name,
                            None,
                            summary.unread_count,
                            None,
                            None,
                        );
                        row.set_tooltip_text(Some(&summary.full_name));
                        if active_nav == nav {
                            row_to_select = Some(row.clone());
                        }
                        lb.append(&row);
                        targets.borrow_mut().push(Some(nav));
                    }
                }

                if let Some(row) = row_to_select {
                    lb.select_row(Some(&row));
                }

                updating_flag.set(false);
            })
        };

        Self {
            root: toolbar,
            refresh_fn,
        }
    }

    pub fn refresh(&self) {
        (self.refresh_fn)();
    }
}

fn build_section_header(title: &str) -> gtk4::ListBoxRow {
    let row = gtk4::ListBoxRow::new();
    row.set_selectable(false);
    row.set_activatable(false);

    let lbl = gtk4::Label::new(Some(title));
    lbl.set_xalign(0.0);
    lbl.add_css_class("fc-sidebar-section-label");
    row.set_child(Some(&lbl));
    row
}

fn build_nav_row(
    icon_name: &str,
    title: &str,
    subtitle: Option<&str>,
    count: usize,
    pill_class: Option<&str>,
    status_dot: Option<(bool, Option<String>)>,
) -> gtk4::ListBoxRow {
    let row = gtk4::ListBoxRow::new();
    let hbox = gtk4::Box::new(gtk4::Orientation::Horizontal, 10);
    hbox.add_css_class("fc-sidebar-row");
    hbox.set_valign(gtk4::Align::Center);

    let icon = gtk4::Image::from_icon_name(icon_name);
    icon.set_pixel_size(16);
    hbox.append(&icon);

    let text_box = gtk4::Box::new(gtk4::Orientation::Vertical, 1);
    text_box.set_hexpand(true);
    let title_lbl = gtk4::Label::new(Some(title));
    title_lbl.set_xalign(0.0);
    title_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
    text_box.append(&title_lbl);

    if let Some(sub) = subtitle {
        let sub_lbl = gtk4::Label::new(Some(sub));
        sub_lbl.set_xalign(0.0);
        sub_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        sub_lbl.add_css_class("dim-label");
        sub_lbl.add_css_class("caption");
        text_box.append(&sub_lbl);
    }
    hbox.append(&text_box);

    if let Some((has_error, tooltip)) = status_dot
        && has_error
    {
        let err_icon = gtk4::Image::from_icon_name("fc-error-symbolic");
        err_icon.set_pixel_size(14);
        err_icon.add_css_class("fc-icon-error");
        if let Some(tip) = tooltip {
            err_icon.set_tooltip_text(Some(&tip));
        }
        hbox.append(&err_icon);
    }

    if count > 0 {
        let badge = gtk4::Label::new(Some(&count.to_string()));
        badge.add_css_class("numeric");
        badge.add_css_class("fc-count-pill");
        if let Some(cls) = pill_class {
            badge.add_css_class(cls);
        }
        badge.set_valign(gtk4::Align::Center);
        hbox.append(&badge);
    }

    row.set_child(Some(&hbox));
    row
}
