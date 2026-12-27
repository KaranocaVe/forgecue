//! Left navigation sidebar (`adw::ToolbarView` + `adw::HeaderBar` + `.navigation-sidebar`).
//!
//! GNOME 48 Circle Award standard (Manuals / Newsflash / Papers grammar):
//! - Calm `adw::HeaderBar` with plain `adw::WindowTitle("ForgeCue", "")` and primary menu button.
//! - Primary Smart Views (`All`, `Unread`) separated by a quiet hairline `GtkSeparator` from
//!   secondary Smart Views (`Reviews`, `Mentions`, `Alerts`, `Tasks`, `Feeds`, hidden when empty
//!   unless active). Bold `--error-color` numeric text for urgent Alerts (ZERO pink pill capsule!).
//! - Unified hierarchical `Accounts` tree (ZERO redundant `Sources` section): accounts with
//!   distinct containers expose a subtle flat `▸`/`▾` disclosure toggle revealing
//!   38px-indented child rows; primary account (`position == 0`) auto-expands by default;
//!   single self-named feeds omit both disclosure toggle and duplicate child row while reserving
//!   a matching invisible chevron spacer so all parent provider icons align in one vertical column.

use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::rc::{Rc, Weak};

use forgecue::{AccountId, ContainerKind, ContainerSummary, InboxCategory, Language};
use gtk4::gio;
use gtk4::prelude::*;
use libadwaita as adw;

use crate::i18n::{self, tr, tr_fmt, trn};
use crate::icons;
use crate::state::{AppController, NavSelection};
use crate::views::clean_container_label;

const PRIMARY_SMART_VIEWS: &[InboxCategory] = &[InboxCategory::All, InboxCategory::Unread];
const SECONDARY_SMART_VIEWS: &[InboxCategory] = &[
    InboxCategory::Reviews,
    InboxCategory::Mentions,
    InboxCategory::Alerts,
    InboxCategory::Tasks,
    InboxCategory::Feeds,
];

#[derive(Clone, PartialEq, Eq)]
struct SidebarFingerprint {
    revision: u64,
    nav: NavSelection,
    lang: Language,
    expanded_accounts: Vec<AccountId>,
}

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

        // Calm HeaderBar: plain window title + primary menu button.
        let header = adw::HeaderBar::new();
        header.set_show_end_title_buttons(false);
        let win_title = adw::WindowTitle::new("ForgeCue", "");
        header.set_title_widget(Some(&win_title));

        let menu = build_primary_menu();
        let menu_btn = gtk4::MenuButton::builder()
            .icon_name("fc-menu-symbolic")
            .tooltip_text(tr("Main Menu"))
            .menu_model(&menu)
            .primary(true)
            .build();
        header.pack_end(&menu_btn);
        toolbar.add_top_bar(&header);

        // Scrollable `.navigation-sidebar` ListBox (zero bottom footer bar).
        let list_box = gtk4::ListBox::new();
        list_box.add_css_class("navigation-sidebar");
        list_box.set_selection_mode(gtk4::SelectionMode::Single);

        let scrolled = gtk4::ScrolledWindow::builder()
            .hscrollbar_policy(gtk4::PolicyType::Never)
            .vexpand(true)
            .child(&list_box)
            .build();
        toolbar.set_content(Some(&scrolled));

        // Per-account disclosure state for nested container rows.
        let expanded_accounts: Rc<RefCell<HashSet<AccountId>>> =
            Rc::new(RefCell::new(HashSet::new()));
        let initialized_default_expansion = Rc::new(Cell::new(false));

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
                    // Extract nav and drop the RefCell borrow BEFORE calling `ctrl.set_nav(...)`,
                    // which synchronously notifies listeners and calls `targets.borrow_mut()`.
                    let maybe_nav = usize::try_from(idx)
                        .ok()
                        .and_then(|i| targets.borrow().get(i).and_then(Clone::clone));
                    if let Some(nav) = maybe_nav {
                        ctrl.set_nav(nav);
                        if split.is_collapsed() {
                            split.set_show_sidebar(false);
                        }
                    }
                }
            });
        }

        let last_lang = Rc::new(Cell::new(i18n::current_language()));
        let last_fingerprint: Rc<RefCell<Option<SidebarFingerprint>>> = Rc::new(RefCell::new(None));
        let expander_size_group_slot: Rc<RefCell<Option<gtk4::SizeGroup>>> =
            Rc::new(RefCell::new(None));

        let refresh_fn: Rc<dyn Fn()> = {
            let ctrl = controller;
            let lb = list_box;
            let targets = row_targets;
            let updating_flag = updating;
            let exp_accounts = Rc::clone(&expanded_accounts);
            let init_exp = Rc::clone(&initialized_default_expansion);
            let add_cb = on_add_account;
            let self_ref = Rc::clone(&self_refresh);
            let m_btn = menu_btn;
            let lang_cell = last_lang;
            let fp_slot = last_fingerprint;
            let sg_slot = expander_size_group_slot;

            Rc::new(move || {
                let cur_lang = i18n::current_language();
                if cur_lang != lang_cell.get() {
                    lang_cell.set(cur_lang);
                    m_btn.set_menu_model(Some(&build_primary_menu()));
                    m_btn.set_tooltip_text(Some(tr("Main Menu")));
                }

                let snap = ctrl.snapshot();
                let active_nav = ctrl.ui_state().nav;

                // Auto-expand the primary account (position == 0) once accounts are available.
                if !init_exp.get() && !snap.accounts.is_empty() {
                    if let Some(primary) = snap
                        .accounts
                        .iter()
                        .find(|a| a.position == 0)
                        .or_else(|| snap.accounts.first())
                    {
                        exp_accounts.borrow_mut().insert(primary.id.clone());
                    }
                    init_exp.set(true);
                }

                // Ensure active container's parent account stays expanded so selection is visible.
                if let NavSelection::Container { ref account_id, .. } = active_nav {
                    exp_accounts.borrow_mut().insert(account_id.clone());
                }

                let mut expanded_sorted: Vec<AccountId> =
                    exp_accounts.borrow().iter().cloned().collect();
                expanded_sorted.sort();
                let next_fp = SidebarFingerprint {
                    revision: snap.revision,
                    nav: active_nav.clone(),
                    lang: cur_lang,
                    expanded_accounts: expanded_sorted,
                };
                if fp_slot.borrow().as_ref() == Some(&next_fp) {
                    return;
                }
                *fp_slot.borrow_mut() = Some(next_fp);

                updating_flag.set(true);

                while let Some(child) = lb.first_child() {
                    lb.remove(&child);
                }
                targets.borrow_mut().clear();

                let facets = ctrl.facet_counts();
                let containers = ctrl.container_summaries();

                let mut row_to_select: Option<gtk4::ListBoxRow> = None;

                // 1. Primary Smart Views (All, Unread — always visible)
                for &cat in PRIMARY_SMART_VIEWS {
                    let count = match cat {
                        InboxCategory::All => snap.total_count,
                        InboxCategory::Unread => snap.unread_count,
                        _ => 0,
                    };
                    let count_style = if cat == InboxCategory::Unread && count > 0 {
                        CountStyle::Active
                    } else {
                        CountStyle::Muted
                    };
                    let nav = NavSelection::SmartView(cat);
                    let row = build_smart_view_row(
                        icons::smart_view_icon(cat),
                        i18n::smart_view_label(cat),
                        count,
                        count_style,
                    );
                    if active_nav == nav {
                        row_to_select = Some(row.clone());
                    }
                    lb.append(&row);
                    targets.borrow_mut().push(Some(nav));
                }

                // 2. Quiet hairline separator + filtered Secondary Smart Views (hide empty unless active)
                let visible_secondary: Vec<(InboxCategory, usize)> = SECONDARY_SMART_VIEWS
                    .iter()
                    .filter_map(|&cat| {
                        let count = *facets.categories.get(&cat).unwrap_or(&0);
                        let is_active = active_nav == NavSelection::SmartView(cat);
                        (count > 0 || is_active).then_some((cat, count))
                    })
                    .collect();

                if !visible_secondary.is_empty() {
                    lb.append(&build_separator_row());
                    targets.borrow_mut().push(None);

                    for (cat, count) in visible_secondary {
                        let count_style =
                            if cat == InboxCategory::Alerts && snap.urgent_unread_count > 0 {
                                CountStyle::UrgentText
                            } else {
                                CountStyle::Muted
                            };
                        let nav = NavSelection::SmartView(cat);
                        let row = build_smart_view_row(
                            icons::smart_view_icon(cat),
                            i18n::smart_view_label(cat),
                            count,
                            count_style,
                        );
                        if active_nav == nav {
                            row_to_select = Some(row.clone());
                        }
                        lb.append(&row);
                        targets.borrow_mut().push(Some(nav));
                    }
                }

                // 3. Unified Accounts Header (no section collapse chevron; trailing flat circular `+`)
                lb.append(&build_accounts_section_header(
                    tr("Accounts"),
                    Rc::clone(&add_cb),
                ));
                targets.borrow_mut().push(None);

                // Precompute distinct child containers per account so icon column alignment stays razor-crisp.
                let account_children: Vec<Vec<&ContainerSummary>> = snap
                    .accounts
                    .iter()
                    .map(|account| {
                        let handle = account.display_handle();
                        let matched: Vec<&ContainerSummary> = containers
                            .iter()
                            .filter(|c| c.account_id == account.id)
                            .collect();
                        if has_distinct_containers(&handle, &matched) {
                            matched
                        } else {
                            Vec::new()
                        }
                    })
                    .collect();

                let any_expandable = account_children.iter().any(|c| !c.is_empty());
                let expander_size_group = gtk4::SizeGroup::new(gtk4::SizeGroupMode::Horizontal);

                for (account, children) in snap.accounts.iter().zip(account_children.iter()) {
                    let unread = *snap.per_account_unread.get(&account.id).unwrap_or(&0);
                    let bucket = snap
                        .account_notifications
                        .iter()
                        .find(|b| b.account_id == account.id);
                    let has_error = bucket.is_some_and(|b| b.error.is_some() || b.sso_required);
                    let error_tip = bucket.and_then(|b| {
                        if b.sso_required {
                            Some(tr("SSO authorization required").to_string())
                        } else {
                            b.error.as_ref().map(|e| e.message.clone())
                        }
                    });

                    let has_children = !children.is_empty();
                    let is_expanded = has_children && exp_accounts.borrow().contains(&account.id);

                    let on_toggle_expand: Option<Rc<dyn Fn()>> = if has_children {
                        let aid = account.id.clone();
                        let exp_ref = Rc::clone(&exp_accounts);
                        let weak_ref = Rc::clone(&self_ref);
                        Some(Rc::new(move || {
                            {
                                let mut set = exp_ref.borrow_mut();
                                if !set.remove(&aid) {
                                    set.insert(aid.clone());
                                }
                            }
                            let maybe_cb = weak_ref.borrow().upgrade();
                            if let Some(cb) = maybe_cb {
                                cb();
                            }
                        }))
                    } else {
                        None
                    };

                    let nav = NavSelection::Account(account.id.clone());
                    let row = build_account_tree_row(
                        icons::forge_icon(&account.forge),
                        &account.display_handle(),
                        i18n::forge_label(&account.forge),
                        unread,
                        (has_error, error_tip),
                        any_expandable,
                        &expander_size_group,
                        is_expanded,
                        on_toggle_expand,
                    );
                    if active_nav == nav {
                        row_to_select = Some(row.clone());
                    }
                    lb.append(&row);
                    targets.borrow_mut().push(Some(nav));

                    if is_expanded {
                        for summary in children.iter().take(6) {
                            let child_nav = NavSelection::Container {
                                account_id: summary.account_id.clone(),
                                full_name: summary.full_name.clone(),
                            };
                            let child_icon = match summary.container_kind {
                                ContainerKind::Repository => "fc-repo-symbolic",
                                _ => icons::forge_icon(&summary.forge),
                            };
                            let display_title = clean_container_label(
                                &summary.display_name,
                                Some(summary.container_kind),
                            );
                            let child_row = build_container_child_row(
                                child_icon,
                                display_title,
                                summary.unread_count,
                            );
                            child_row.set_tooltip_text(Some(clean_container_label(
                                &summary.full_name,
                                Some(summary.container_kind),
                            )));
                            if active_nav == child_nav {
                                row_to_select = Some(child_row.clone());
                            }
                            lb.append(&child_row);
                            targets.borrow_mut().push(Some(child_nav));
                        }

                        if children.len() > 6 {
                            let extra = (children.len() - 6) as u64;
                            let extra_str = extra.to_string();
                            let more_text =
                                tr_fmt(trn("+{n} more", "+{n} more", extra), &[("n", &extra_str)]);
                            lb.append(&build_more_children_row(&more_text));
                            targets.borrow_mut().push(None);
                        }
                    }
                }

                *sg_slot.borrow_mut() = Some(expander_size_group);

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
    UrgentText,
}

fn build_primary_menu() -> gio::Menu {
    let menu = gio::Menu::new();
    let section_sync = gio::Menu::new();
    section_sync.append(Some(tr("Refresh")), Some("win.refresh"));
    section_sync.append(Some(tr("Mark All Read")), Some("win.mark-all-read"));
    menu.append_section(None, &section_sync);

    let section_app = gio::Menu::new();
    section_app.append(Some(tr("Preferences")), Some("win.preferences"));
    section_app.append(Some(tr("Keyboard Shortcuts")), Some("win.shortcuts"));
    section_app.append(Some(tr("About ForgeCue")), Some("win.about"));
    menu.append_section(None, &section_app);

    let section_quit = gio::Menu::new();
    section_quit.append(Some(tr("Quit")), Some("app.quit"));
    menu.append_section(None, &section_quit);
    menu
}

fn has_distinct_containers(account_handle: &str, containers: &[&ContainerSummary]) -> bool {
    if containers.len() >= 2 {
        return true;
    }
    if let Some(only) = containers.first() {
        let label = clean_container_label(&only.display_name, Some(only.container_kind));
        return !label.eq_ignore_ascii_case(account_handle.trim());
    }
    false
}

fn build_separator_row() -> gtk4::ListBoxRow {
    let row = gtk4::ListBoxRow::new();
    row.set_selectable(false);
    row.set_activatable(false);
    row.add_css_class("fc-sidebar-sep-row");
    row.set_child(Some(&gtk4::Separator::new(gtk4::Orientation::Horizontal)));
    row
}

fn build_accounts_section_header(title: &str, on_add: Rc<dyn Fn()>) -> gtk4::ListBoxRow {
    let row = gtk4::ListBoxRow::new();
    row.set_selectable(false);
    row.set_activatable(false);
    row.add_css_class("fc-sidebar-section-row");

    let hbox = gtk4::Box::new(gtk4::Orientation::Horizontal, 4);
    hbox.add_css_class("fc-sidebar-section-header");
    hbox.set_valign(gtk4::Align::Center);

    let lbl = gtk4::Label::new(Some(title));
    lbl.set_xalign(0.0);
    lbl.set_hexpand(true);
    lbl.add_css_class("caption-heading");
    lbl.add_css_class("dimmed");
    hbox.append(&lbl);

    let add_btn = gtk4::Button::builder()
        .icon_name("fc-add-symbolic")
        .tooltip_text(tr("Add Notification Source"))
        .valign(gtk4::Align::Center)
        .build();
    add_btn.add_css_class("flat");
    add_btn.add_css_class("circular");
    add_btn.add_css_class("fc-sidebar-add-btn");
    add_btn.connect_clicked(move |_| on_add());
    hbox.append(&add_btn);

    row.set_child(Some(&hbox));
    row
}

fn build_smart_view_row(
    icon_name: &str,
    title: &str,
    count: usize,
    count_style: CountStyle,
) -> gtk4::ListBoxRow {
    let row = gtk4::ListBoxRow::new();
    let hbox = gtk4::Box::new(gtk4::Orientation::Horizontal, 10);
    hbox.add_css_class("fc-sidebar-row");
    hbox.set_valign(gtk4::Align::Center);

    let icon = gtk4::Image::from_icon_name(icon_name);
    icon.set_pixel_size(16);
    hbox.append(&icon);

    let title_lbl = gtk4::Label::new(Some(title));
    title_lbl.set_xalign(0.0);
    title_lbl.set_hexpand(true);
    title_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
    hbox.append(&title_lbl);

    append_count_label(&hbox, count, count_style);

    row.set_child(Some(&hbox));
    row
}

#[allow(clippy::too_many_arguments)]
fn build_account_tree_row(
    icon_name: &str,
    title: &str,
    subtitle: &str,
    count: usize,
    status_error: (bool, Option<String>),
    reserve_expander_slot: bool,
    expander_size_group: &gtk4::SizeGroup,
    is_expanded: bool,
    on_toggle_expand: Option<Rc<dyn Fn()>>,
) -> gtk4::ListBoxRow {
    let row = gtk4::ListBoxRow::new();
    row.set_tooltip_text(Some(title));
    let hbox = gtk4::Box::new(gtk4::Orientation::Horizontal, 4);
    hbox.add_css_class("fc-sidebar-row");
    hbox.set_valign(gtk4::Align::Center);

    if let Some(toggle_cb) = on_toggle_expand {
        let exp_icon = gtk4::Image::from_icon_name(if is_expanded {
            "fc-chevron-down-symbolic"
        } else {
            "fc-chevron-right-symbolic"
        });
        exp_icon.set_pixel_size(11);
        exp_icon.add_css_class("dimmed");

        let exp_btn = gtk4::Button::builder()
            .child(&exp_icon)
            .valign(gtk4::Align::Center)
            .tooltip_text(if is_expanded {
                tr("Collapse Sources")
            } else {
                tr("Expand Sources")
            })
            .build();
        exp_btn.add_css_class("flat");
        exp_btn.add_css_class("fc-sidebar-expander");
        exp_btn.set_width_request(14);
        exp_btn.connect_clicked(move |_| toggle_cb());
        expander_size_group.add_widget(&exp_btn);
        hbox.append(&exp_btn);
    } else if reserve_expander_slot {
        let spacer = gtk4::Box::new(gtk4::Orientation::Horizontal, 0);
        spacer.add_css_class("fc-sidebar-expander-spacer");
        spacer.set_width_request(14);
        spacer.set_height_request(16);
        spacer.set_valign(gtk4::Align::Center);
        expander_size_group.add_widget(&spacer);
        hbox.append(&spacer);
    }

    let icon = gtk4::Image::from_icon_name(icon_name);
    icon.set_pixel_size(16);
    icon.set_margin_end(4);
    hbox.append(&icon);

    let text_box = gtk4::Box::new(gtk4::Orientation::Vertical, 1);
    text_box.set_hexpand(true);

    let title_lbl = gtk4::Label::new(Some(title));
    title_lbl.set_xalign(0.0);
    title_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
    text_box.append(&title_lbl);

    let sub_lbl = gtk4::Label::new(Some(subtitle));
    sub_lbl.set_xalign(0.0);
    sub_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
    sub_lbl.add_css_class("dimmed");
    sub_lbl.add_css_class("caption");
    text_box.append(&sub_lbl);
    hbox.append(&text_box);

    if status_error.0 {
        let err_icon = gtk4::Image::from_icon_name("fc-error-symbolic");
        err_icon.set_pixel_size(14);
        err_icon.add_css_class("fc-icon-error");
        if let Some(tip) = status_error.1 {
            err_icon.set_tooltip_text(Some(&tip));
        }
        hbox.append(&err_icon);
    }

    append_count_label(&hbox, count, CountStyle::Muted);

    row.set_child(Some(&hbox));
    row
}

fn build_container_child_row(icon_name: &str, title: &str, count: usize) -> gtk4::ListBoxRow {
    let row = gtk4::ListBoxRow::new();
    let hbox = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
    hbox.add_css_class("fc-sidebar-child-row");
    hbox.set_valign(gtk4::Align::Center);

    let icon = gtk4::Image::from_icon_name(icon_name);
    icon.set_pixel_size(14);
    icon.add_css_class("dimmed");
    hbox.append(&icon);

    let title_lbl = gtk4::Label::new(Some(title));
    title_lbl.set_xalign(0.0);
    title_lbl.set_hexpand(true);
    title_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
    hbox.append(&title_lbl);

    append_count_label(&hbox, count, CountStyle::Muted);

    row.set_child(Some(&hbox));
    row
}

fn build_more_children_row(text: &str) -> gtk4::ListBoxRow {
    let row = gtk4::ListBoxRow::new();
    row.set_selectable(false);
    row.set_activatable(false);

    let hbox = gtk4::Box::new(gtk4::Orientation::Horizontal, 0);
    hbox.add_css_class("fc-sidebar-child-row");
    hbox.set_valign(gtk4::Align::Center);

    let lbl = gtk4::Label::new(Some(text));
    lbl.set_xalign(0.0);
    lbl.add_css_class("caption");
    lbl.add_css_class("dimmed");
    hbox.append(&lbl);

    row.set_child(Some(&hbox));
    row
}

fn append_count_label(hbox: &gtk4::Box, count: usize, count_style: CountStyle) {
    if count == 0 {
        return;
    }
    let badge = gtk4::Label::new(Some(&count.to_string()));
    badge.add_css_class("numeric");
    match count_style {
        CountStyle::Muted => badge.add_css_class("fc-sidebar-count"),
        CountStyle::Active => badge.add_css_class("fc-sidebar-count-active"),
        CountStyle::UrgentText => badge.add_css_class("fc-sidebar-count-urgent-text"),
    }
    badge.set_valign(gtk4::Align::Center);
    hbox.append(&badge);
}
