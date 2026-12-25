//! Left navigation sidebar (`adw::ToolbarView` + `adw::HeaderBar` + `.navigation-sidebar`).
//!
//! GNOME 48 editorial design:
//! - Calm `adw::HeaderBar` with plain `adw::WindowTitle("ForgeCue", "")` (no full-color logo)
//!   and primary `GtkMenuButton`.
//! - Smart Views (`All`, `Unread`, `Reviews`, `Mentions`, `Alerts`, `Tasks`, `Feeds`) with
//!   muted `.numeric` counts (soft translucent rose tint ONLY for urgent Alerts).
//! - Collapsible sentence-case `Accounts` section (with trailing flat circular `+` button and
//!   distinct per-provider 16×16 symbolic SVGs) and collapsible `Sources` section.
//! - Zero bottom footer bar so the sidebar breathes cleanly from top to bottom.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use forgecue::{ContainerKind, InboxCategory};
use gtk4::gio;
use gtk4::prelude::*;
use libadwaita as adw;

use crate::i18n::{self, tr};
use crate::icons;
use crate::state::{AppController, NavSelection};
use crate::views::clean_container_label;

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

        // Calm HeaderBar: plain window title (no colored logo) + primary menu button.
        let header = adw::HeaderBar::new();
        header.set_show_end_title_buttons(false);
        let win_title = adw::WindowTitle::new("ForgeCue", "");
        header.set_title_widget(Some(&win_title));

        let menu = gio::Menu::new();
        let section_sync = gio::Menu::new();
        section_sync.append(Some(tr("Refresh", "立即刷新")), Some("win.refresh"));
        section_sync.append(
            Some(tr("Mark All Read", "全部标为已读")),
            Some("win.mark-all-read"),
        );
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

        // Scrollable `.navigation-sidebar` ListBox (no bottom footer bar).
        let list_box = gtk4::ListBox::new();
        list_box.add_css_class("navigation-sidebar");
        list_box.set_selection_mode(gtk4::SelectionMode::Single);

        let scrolled = gtk4::ScrolledWindow::builder()
            .hscrollbar_policy(gtk4::PolicyType::Never)
            .vexpand(true)
            .child(&list_box)
            .build();
        toolbar.set_content(Some(&scrolled));

        // Collapsible section state.
        let accounts_expanded = Rc::new(Cell::new(true));
        let sources_expanded = Rc::new(Cell::new(true));

        // Mapping from ListBoxRow index -> NavSelection (rebuilt when snapshot/facets change).
        let row_targets: Rc<RefCell<Vec<Option<NavSelection>>>> = Rc::new(RefCell::new(Vec::new()));
        let updating = Rc::new(Cell::new(false));
        let self_refresh: Rc<RefCell<Weak<dyn Fn()>>> = Rc::new(RefCell::new(Weak::<fn()>::new()));

        {
            let ctrl = controller.clone();
            let targets = Rc::clone(&row_targets);
            let updating_flag = Rc::clone(&updating);
            let split = outer_split;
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
            let ctrl = controller;
            let lb = list_box;
            let targets = row_targets;
            let updating_flag = updating;
            let acc_exp = Rc::clone(&accounts_expanded);
            let src_exp = Rc::clone(&sources_expanded);
            let add_cb = on_add_account;
            let self_ref = Rc::clone(&self_refresh);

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
                    let count_style =
                        if cat == InboxCategory::Alerts && snap.urgent_unread_count > 0 {
                            CountStyle::Urgent
                        } else if cat == InboxCategory::Unread && count > 0 {
                            CountStyle::Active
                        } else {
                            CountStyle::Muted
                        };
                    let nav = NavSelection::SmartView(cat);
                    let row = build_nav_row(
                        icons::smart_view_icon(cat),
                        i18n::smart_view_label(cat),
                        None,
                        count,
                        count_style,
                        None,
                    );
                    if active_nav == nav {
                        row_to_select = Some(row.clone());
                    }
                    lb.append(&row);
                    targets.borrow_mut().push(Some(nav));
                }

                // 2. Collapsible Accounts section (always shown so trailing `+` is 1 click away)
                let toggle_accounts: Rc<dyn Fn()> = {
                    let exp = Rc::clone(&acc_exp);
                    let weak_ref = Rc::clone(&self_ref);
                    Rc::new(move || {
                        exp.set(!exp.get());
                        if let Some(cb) = weak_ref.borrow().upgrade() {
                            cb();
                        }
                    })
                };
                lb.append(&build_section_header(
                    tr("Accounts", "账户"),
                    acc_exp.get(),
                    toggle_accounts,
                    Some(Rc::clone(&add_cb)),
                ));
                targets.borrow_mut().push(None);

                if acc_exp.get() {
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
                            CountStyle::Muted,
                            Some((has_error, error_tip)),
                        );
                        if active_nav == nav {
                            row_to_select = Some(row.clone());
                        }
                        lb.append(&row);
                        targets.borrow_mut().push(Some(nav));
                    }
                }

                // 3. Collapsible Sources (top containers) section
                if !containers.is_empty() {
                    let toggle_sources: Rc<dyn Fn()> = {
                        let exp = Rc::clone(&src_exp);
                        let weak_ref = Rc::clone(&self_ref);
                        Rc::new(move || {
                            exp.set(!exp.get());
                            if let Some(cb) = weak_ref.borrow().upgrade() {
                                cb();
                            }
                        })
                    };
                    lb.append(&build_section_header(
                        tr("Sources", "仓库与来源"),
                        src_exp.get(),
                        toggle_sources,
                        None,
                    ));
                    targets.borrow_mut().push(None);

                    if src_exp.get() {
                        for summary in containers.iter().take(7) {
                            let nav = NavSelection::Container {
                                account_id: summary.account_id.clone(),
                                full_name: summary.full_name.clone(),
                            };
                            let icon_name = match summary.container_kind {
                                ContainerKind::Repository => "fc-repo-symbolic",
                                _ => icons::forge_icon(&summary.forge),
                            };
                            let display_title = clean_container_label(
                                &summary.display_name,
                                Some(summary.container_kind),
                            );
                            let row = build_nav_row(
                                icon_name,
                                display_title,
                                None,
                                summary.unread_count,
                                CountStyle::Muted,
                                None,
                            );
                            row.set_tooltip_text(Some(clean_container_label(
                                &summary.full_name,
                                Some(summary.container_kind),
                            )));
                            if active_nav == nav {
                                row_to_select = Some(row.clone());
                            }
                            lb.append(&row);
                            targets.borrow_mut().push(Some(nav));
                        }
                    }
                }

                if let Some(row) = row_to_select {
                    lb.select_row(Some(&row));
                }

                updating_flag.set(false);
            })
        };

        *self_refresh.borrow_mut() = Rc::downgrade(&refresh_fn);

        Self {
            root: toolbar,
            refresh_fn,
        }
    }

    pub fn refresh(&self) {
        (self.refresh_fn)();
    }
}

#[derive(Clone, Copy)]
enum CountStyle {
    Muted,
    Active,
    Urgent,
}

fn build_section_header(
    title: &str,
    expanded: bool,
    on_toggle: Rc<dyn Fn()>,
    on_add: Option<Rc<dyn Fn()>>,
) -> gtk4::ListBoxRow {
    let row = gtk4::ListBoxRow::new();
    row.set_selectable(false);
    row.set_activatable(false);
    row.add_css_class("fc-sidebar-section-row");

    let hbox = gtk4::Box::new(gtk4::Orientation::Horizontal, 4);
    hbox.add_css_class("fc-sidebar-section-header");
    hbox.set_valign(gtk4::Align::Center);

    let toggle_btn = gtk4::Button::new();
    toggle_btn.add_css_class("flat");
    toggle_btn.add_css_class("fc-sidebar-section-toggle");
    toggle_btn.set_hexpand(true);
    toggle_btn.set_halign(gtk4::Align::Start);

    let toggle_inner = gtk4::Box::new(gtk4::Orientation::Horizontal, 5);
    toggle_inner.set_valign(gtk4::Align::Center);

    let chevron = gtk4::Image::from_icon_name(if expanded {
        "fc-chevron-down-symbolic"
    } else {
        "fc-chevron-right-symbolic"
    });
    chevron.set_pixel_size(12);
    chevron.add_css_class("dimmed");
    toggle_inner.append(&chevron);

    let lbl = gtk4::Label::new(Some(title));
    lbl.set_xalign(0.0);
    lbl.add_css_class("caption-heading");
    lbl.add_css_class("dimmed");
    toggle_inner.append(&lbl);

    toggle_btn.set_child(Some(&toggle_inner));
    toggle_btn.connect_clicked(move |_| on_toggle());
    hbox.append(&toggle_btn);

    if let Some(add_cb) = on_add {
        let add_btn = gtk4::Button::builder()
            .icon_name("fc-add-symbolic")
            .tooltip_text(tr("Add Notification Source", "添加通知来源"))
            .valign(gtk4::Align::Center)
            .build();
        add_btn.add_css_class("flat");
        add_btn.add_css_class("circular");
        add_btn.add_css_class("fc-sidebar-add-btn");
        add_btn.connect_clicked(move |_| add_cb());
        hbox.append(&add_btn);
    }

    row.set_child(Some(&hbox));
    row
}

fn build_nav_row(
    icon_name: &str,
    title: &str,
    subtitle: Option<&str>,
    count: usize,
    count_style: CountStyle,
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
        sub_lbl.add_css_class("dimmed");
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
        match count_style {
            CountStyle::Muted => badge.add_css_class("fc-sidebar-count"),
            CountStyle::Active => badge.add_css_class("fc-sidebar-count-active"),
            CountStyle::Urgent => badge.add_css_class("fc-sidebar-count-urgent"),
        }
        badge.set_valign(gtk4::Align::Center);
        hbox.append(&badge);
    }

    row.set_child(Some(&hbox));
    row
}
