//! Left navigation sidebar (`adw::ToolbarView` + `adw::HeaderBar` + `.navigation-sidebar`).
//!
//! GNOME 48 Circle Award standard (Manuals / Newsflash / Papers grammar):
//! - Calm `adw::HeaderBar` with plain `adw::WindowTitle("ForgeCue", "")` and primary menu button.
//! - Primary Smart Views (`All`, `Unread`) separated by a quiet hairline `GtkSeparator` from
//!   secondary Smart Views (`Reviews`, `Mentions`, `Alerts`, `Tasks`, `Feeds`, hidden when empty
//!   unless active). Bold `--error-color` numeric text for urgent Alerts (ZERO pink pill capsule!).
//! - Unified hierarchical `Accounts` tree consuming the pre-fetched `UiRefreshBundle` with zero
//!   redundant main-thread Core queries.

use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::rc::{Rc, Weak};

use forgecue::{
    Account, AccountId, ContainerKind, ContainerSummary, EngineStateSnapshot, InboxCategory,
    Language,
};
use gtk4::gio;
use gtk4::glib;
use gtk4::prelude::*;
use libadwaita as adw;

use crate::i18n::{self, tr, tr_fmt, trn};
use crate::icons;
use crate::state::{AppController, NavSelection, UiRefreshBundle};
use crate::views::{container_display_label, notification_container_label};

const PRIMARY_SMART_VIEWS: &[InboxCategory] = &[InboxCategory::All, InboxCategory::Unread];
const SECONDARY_SMART_VIEWS: &[InboxCategory] = &[
    InboxCategory::Reviews,
    InboxCategory::Mentions,
    InboxCategory::Alerts,
    InboxCategory::Tasks,
    InboxCategory::Feeds,
];
const DEFAULT_VISIBLE_CONTAINERS: usize = 6;

#[derive(Clone, PartialEq, Eq)]
enum SidebarRowTarget {
    Nav(NavSelection),
    ExpandMore(AccountId),
}

#[derive(Clone, PartialEq, Eq)]
struct SidebarFingerprint {
    revision: u64,
    lang: Language,
    unread_only: bool,
    expanded_accounts: Vec<AccountId>,
    expanded_more_accounts: Vec<AccountId>,
    active_zero_secondary: Option<InboxCategory>,
    active_overflow_container: Option<(AccountId, String)>,
}

type SidebarRefreshCb = dyn Fn(&UiRefreshBundle);

#[derive(Default)]
struct SidebarExpansionState {
    expanded_accounts: HashSet<AccountId>,
    expanded_more_accounts: HashSet<AccountId>,
    pending_focus_expander: Option<AccountId>,
    initialized_default: bool,
}

struct SidebarWidgets {
    lb: gtk4::ListBox,
    row_selected_handler_id: glib::SignalHandlerId,
    menu_btn: gtk4::MenuButton,
    targets: Rc<RefCell<Vec<Option<SidebarRowTarget>>>>,
    size_group: RefCell<Option<gtk4::SizeGroup>>,
}

impl SidebarWidgets {
    fn with_blocked_selection(&self, f: impl FnOnce()) {
        self.lb.block_signal(&self.row_selected_handler_id);
        f();
        self.lb.unblock_signal(&self.row_selected_handler_id);
    }
}

struct SidebarRefreshContext {
    ctrl: AppController,
    widgets: SidebarWidgets,
    expansion: Rc<RefCell<SidebarExpansionState>>,
    add_cb: Rc<dyn Fn()>,
    self_ref: Rc<RefCell<Weak<SidebarRefreshCb>>>,
    lang_cell: Cell<Language>,
    fp_slot: RefCell<Option<SidebarFingerprint>>,
}

/// Sidebar view handle returned to the main window shell.
pub(crate) struct SidebarView {
    pub(crate) root: adw::ToolbarView,
    refresh_fn: Rc<SidebarRefreshCb>,
}

impl SidebarView {
    pub(crate) fn build(
        controller: AppController,
        outer_split: &adw::OverlaySplitView,
        on_add_account: Rc<dyn Fn()>,
    ) -> Self {
        let toolbar = adw::ToolbarView::new();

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

        let list_box = gtk4::ListBox::new();
        list_box.add_css_class("navigation-sidebar");
        list_box.set_selection_mode(gtk4::SelectionMode::Single);

        let scrolled = gtk4::ScrolledWindow::builder()
            .hscrollbar_policy(gtk4::PolicyType::Never)
            .vexpand(true)
            .child(&list_box)
            .build();
        toolbar.set_content(Some(&scrolled));

        let expansion = Rc::new(RefCell::new(SidebarExpansionState::default()));
        let row_targets: Rc<RefCell<Vec<Option<SidebarRowTarget>>>> =
            Rc::new(RefCell::new(Vec::new()));
        let self_refresh: Rc<RefCell<Weak<SidebarRefreshCb>>> =
            Rc::new(RefCell::new(Weak::<fn(&UiRefreshBundle)>::new()));

        let row_selected_handler_id = wire_row_selection(
            &list_box,
            controller.clone(),
            Rc::clone(&row_targets),
            outer_split,
        );
        wire_expand_more_activation(
            &list_box,
            controller.clone(),
            Rc::clone(&row_targets),
            Rc::clone(&expansion),
            Rc::clone(&self_refresh),
        );

        let ctx = SidebarRefreshContext {
            ctrl: controller,
            widgets: SidebarWidgets {
                lb: list_box,
                row_selected_handler_id,
                menu_btn,
                targets: row_targets,
                size_group: RefCell::new(None),
            },
            expansion,
            add_cb: on_add_account,
            self_ref: Rc::clone(&self_refresh),
            lang_cell: Cell::new(i18n::current_language()),
            fp_slot: RefCell::new(None),
        };

        let refresh_fn: Rc<SidebarRefreshCb> = Rc::new(move |bundle| {
            render_sidebar(&ctx, bundle);
        });

        *self_refresh.borrow_mut() = Rc::downgrade(&refresh_fn);

        Self {
            root: toolbar,
            refresh_fn,
        }
    }

    pub(crate) fn refresh(&self, bundle: &UiRefreshBundle) {
        (self.refresh_fn)(bundle);
    }
}

fn wire_row_selection(
    list_box: &gtk4::ListBox,
    ctrl: AppController,
    targets: Rc<RefCell<Vec<Option<SidebarRowTarget>>>>,
    outer_split: &adw::OverlaySplitView,
) -> glib::SignalHandlerId {
    let split_weak = outer_split.downgrade();
    list_box.connect_row_selected(move |_lb, maybe_row| {
        if let Some(row) = maybe_row {
            let idx = row.index();
            // Drop RefCell borrow BEFORE calling `ctrl.set_nav(...)`, which synchronously
            // notifies listeners and may read/mutate `targets`.
            let maybe_nav = usize::try_from(idx)
                .ok()
                .and_then(|i| targets.borrow().get(i).and_then(Clone::clone))
                .and_then(|target| match target {
                    SidebarRowTarget::Nav(nav) => Some(nav),
                    SidebarRowTarget::ExpandMore(_) => None,
                });
            if let Some(nav) = maybe_nav {
                ctrl.set_nav(nav);
                if let Some(split) = split_weak.upgrade()
                    && split.is_collapsed()
                {
                    split.set_show_sidebar(false);
                }
            }
        }
    })
}

fn wire_expand_more_activation(
    list_box: &gtk4::ListBox,
    ctrl: AppController,
    targets: Rc<RefCell<Vec<Option<SidebarRowTarget>>>>,
    expansion: Rc<RefCell<SidebarExpansionState>>,
    self_ref: Rc<RefCell<Weak<SidebarRefreshCb>>>,
) {
    list_box.connect_row_activated(move |_lb, row| {
        let idx = row.index();
        let maybe_aid = usize::try_from(idx)
            .ok()
            .and_then(|i| targets.borrow().get(i).and_then(Clone::clone))
            .and_then(|target| match target {
                SidebarRowTarget::ExpandMore(aid) => Some(aid),
                SidebarRowTarget::Nav(_) => None,
            });
        if let Some(aid) = maybe_aid {
            expansion.borrow_mut().expanded_more_accounts.insert(aid);
            if let (Some(cb), Some(bundle)) = (self_ref.borrow().upgrade(), ctrl.latest_bundle()) {
                cb(&bundle);
            }
        }
    });
}

fn render_sidebar(ctx: &SidebarRefreshContext, bundle: &UiRefreshBundle) {
    let cur_lang = i18n::current_language();
    if cur_lang != ctx.lang_cell.get() {
        ctx.lang_cell.set(cur_lang);
        ctx.widgets
            .menu_btn
            .set_menu_model(Some(&build_primary_menu()));
        ctx.widgets.menu_btn.set_tooltip_text(Some(tr("Main Menu")));
    }

    let snap = &bundle.snapshot;
    let active_nav = &bundle.ui.nav;
    let unread_only = !bundle.ui.show_read && !bundle.config.settings.delay_notification_state;

    ensure_default_expansion(ctx, snap, active_nav);

    let next_fp = compute_sidebar_fingerprint(ctx, bundle, cur_lang, unread_only);
    if ctx.fp_slot.borrow().as_ref() == Some(&next_fp) {
        sync_sidebar_selection(ctx, active_nav);
        return;
    }
    *ctx.fp_slot.borrow_mut() = Some(next_fp);

    let focus_target_aid = ctx.expansion.borrow_mut().pending_focus_expander.take();
    let mut expander_to_focus: Option<gtk4::Button> = None;

    ctx.widgets.with_blocked_selection(|| {
        while let Some(child) = ctx.widgets.lb.first_child() {
            ctx.widgets.lb.remove(&child);
        }
        ctx.widgets.targets.borrow_mut().clear();

        let mut row_to_select = append_smart_views(ctx, bundle, unread_only);
        let account_selected = append_accounts_tree(
            ctx,
            bundle,
            focus_target_aid.as_ref(),
            &mut expander_to_focus,
        );
        if row_to_select.is_none() {
            row_to_select = account_selected;
        }

        if let Some(row) = row_to_select {
            ctx.widgets.lb.select_row(Some(&row));
        }
    });

    if let Some(btn) = expander_to_focus {
        let btn_weak = btn.downgrade();
        glib::idle_add_local_once(move || {
            if let Some(b) = btn_weak.upgrade() {
                b.grab_focus();
            }
        });
    }
}

fn sync_sidebar_selection(ctx: &SidebarRefreshContext, active_nav: &NavSelection) {
    let target_idx = ctx
        .widgets
        .targets
        .borrow()
        .iter()
        .position(|slot| matches!(slot, Some(SidebarRowTarget::Nav(n)) if n == active_nav));
    let target_row = target_idx
        .and_then(|i| i32::try_from(i).ok())
        .and_then(|i| ctx.widgets.lb.row_at_index(i));
    if ctx.widgets.lb.selected_row() != target_row {
        ctx.widgets.with_blocked_selection(|| {
            ctx.widgets.lb.select_row(target_row.as_ref());
        });
    }
}

fn compute_sidebar_fingerprint(
    ctx: &SidebarRefreshContext,
    bundle: &UiRefreshBundle,
    lang: Language,
    unread_only: bool,
) -> SidebarFingerprint {
    let active_nav = &bundle.ui.nav;
    let exp = ctx.expansion.borrow();
    let mut expanded_sorted: Vec<AccountId> = exp.expanded_accounts.iter().cloned().collect();
    expanded_sorted.sort();
    let mut expanded_more_sorted: Vec<AccountId> =
        exp.expanded_more_accounts.iter().cloned().collect();
    expanded_more_sorted.sort();

    let active_zero_secondary = match active_nav {
        NavSelection::SmartView(cat)
            if SECONDARY_SMART_VIEWS.contains(cat)
                && bundle
                    .sidebar_category_counts
                    .get(cat)
                    .copied()
                    .unwrap_or(0)
                    == 0 =>
        {
            Some(*cat)
        }
        _ => None,
    };

    let active_overflow_container = match active_nav {
        NavSelection::Container {
            account_id,
            full_name,
        } if !exp.expanded_more_accounts.contains(account_id) => {
            let pos = bundle
                .containers
                .iter()
                .filter(|c| &c.account_id == account_id)
                .position(|c| &c.full_name == full_name);
            pos.and_then(|idx| {
                (idx >= DEFAULT_VISIBLE_CONTAINERS).then(|| (account_id.clone(), full_name.clone()))
            })
        }
        _ => None,
    };

    SidebarFingerprint {
        revision: bundle.snapshot.revision,
        lang,
        unread_only,
        expanded_accounts: expanded_sorted,
        expanded_more_accounts: expanded_more_sorted,
        active_zero_secondary,
        active_overflow_container,
    }
}

fn ensure_default_expansion(
    ctx: &SidebarRefreshContext,
    snap: &EngineStateSnapshot,
    active_nav: &NavSelection,
) {
    let mut exp = ctx.expansion.borrow_mut();
    if !exp.initialized_default && !snap.accounts.is_empty() {
        if let Some(primary) = snap
            .accounts
            .iter()
            .find(|a| a.position == 0)
            .or_else(|| snap.accounts.first())
        {
            exp.expanded_accounts.insert(primary.id.clone());
        }
        exp.initialized_default = true;
    }

    if let NavSelection::Container { account_id, .. } = active_nav {
        exp.expanded_accounts.insert(account_id.clone());
    }
}

fn append_smart_views(
    ctx: &SidebarRefreshContext,
    bundle: &UiRefreshBundle,
    unread_only: bool,
) -> Option<gtk4::ListBoxRow> {
    let snap = &bundle.snapshot;
    let active_nav = &bundle.ui.nav;
    let mut selected: Option<gtk4::ListBoxRow> = None;

    for &cat in PRIMARY_SMART_VIEWS {
        let count = match cat {
            InboxCategory::All => {
                if unread_only {
                    snap.unread_count
                } else {
                    snap.total_count
                }
            }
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
        if *active_nav == nav {
            selected = Some(row.clone());
        }
        ctx.widgets.lb.append(&row);
        ctx.widgets
            .targets
            .borrow_mut()
            .push(Some(SidebarRowTarget::Nav(nav)));
    }

    let visible_secondary: Vec<(InboxCategory, usize)> = SECONDARY_SMART_VIEWS
        .iter()
        .filter_map(|&cat| {
            let count = *bundle.sidebar_category_counts.get(&cat).unwrap_or(&0);
            let is_active = *active_nav == NavSelection::SmartView(cat);
            (count > 0 || is_active).then_some((cat, count))
        })
        .collect();

    if !visible_secondary.is_empty() {
        ctx.widgets.lb.append(&build_separator_row());
        ctx.widgets.targets.borrow_mut().push(None);

        for (cat, count) in visible_secondary {
            let count_style = if cat == InboxCategory::Alerts && snap.urgent_unread_count > 0 {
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
            if *active_nav == nav {
                selected = Some(row.clone());
            }
            ctx.widgets.lb.append(&row);
            ctx.widgets
                .targets
                .borrow_mut()
                .push(Some(SidebarRowTarget::Nav(nav)));
        }
    }

    selected
}

fn append_accounts_tree(
    ctx: &SidebarRefreshContext,
    bundle: &UiRefreshBundle,
    focus_target_aid: Option<&AccountId>,
    expander_to_focus: &mut Option<gtk4::Button>,
) -> Option<gtk4::ListBoxRow> {
    let snap = &bundle.snapshot;
    let active_nav = &bundle.ui.nav;
    let demo_mode = ctx.ctrl.is_demo_mode();
    let mut selected: Option<gtk4::ListBoxRow> = None;

    ctx.widgets.lb.append(&build_accounts_section_header(
        tr("Accounts"),
        Rc::clone(&ctx.add_cb),
    ));
    ctx.widgets.targets.borrow_mut().push(None);

    let account_children: Vec<Vec<&ContainerSummary>> = snap
        .accounts
        .iter()
        .map(|account| {
            let handle = account.display_handle();
            let matched: Vec<&ContainerSummary> = bundle
                .containers
                .iter()
                .filter(|c| c.account_id == account.id)
                .collect();
            if has_distinct_containers(&handle, &matched, snap, demo_mode) {
                matched
            } else {
                Vec::new()
            }
        })
        .collect();

    let any_expandable = account_children.iter().any(|c| !c.is_empty());
    let expander_size_group = gtk4::SizeGroup::new(gtk4::SizeGroupMode::Horizontal);

    for (account, children) in snap.accounts.iter().zip(account_children.iter()) {
        let is_expanded = !children.is_empty()
            && ctx
                .expansion
                .borrow()
                .expanded_accounts
                .contains(&account.id);
        let (row, exp_btn) = build_account_row_for(
            ctx,
            account,
            snap,
            !children.is_empty(),
            any_expandable,
            &expander_size_group,
            is_expanded,
        );
        if focus_target_aid == Some(&account.id)
            && let Some(btn) = exp_btn
        {
            *expander_to_focus = Some(btn);
        }
        let nav = NavSelection::Account(account.id.clone());
        if *active_nav == nav {
            selected = Some(row.clone());
        }
        ctx.widgets.lb.append(&row);
        ctx.widgets
            .targets
            .borrow_mut()
            .push(Some(SidebarRowTarget::Nav(nav)));

        if is_expanded {
            let child_sel =
                append_account_children(ctx, &account.id, children, snap, active_nav, demo_mode);
            if selected.is_none() {
                selected = child_sel;
            }
        }
    }

    *ctx.widgets.size_group.borrow_mut() = Some(expander_size_group);
    selected
}

fn build_account_row_for(
    ctx: &SidebarRefreshContext,
    account: &Account,
    snap: &EngineStateSnapshot,
    has_children: bool,
    any_expandable: bool,
    expander_size_group: &gtk4::SizeGroup,
    is_expanded: bool,
) -> (gtk4::ListBoxRow, Option<gtk4::Button>) {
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
            b.error
                .as_ref()
                .map(|e| i18n::error_description(e.kind).to_string())
        }
    });

    let on_toggle_expand: Option<Rc<dyn Fn()>> = if has_children {
        let aid = account.id.clone();
        let exp_ref = Rc::clone(&ctx.expansion);
        let weak_ref = Rc::clone(&ctx.self_ref);
        let ctrl = ctx.ctrl.clone();
        Some(Rc::new(move || {
            {
                let mut exp = exp_ref.borrow_mut();
                if exp.expanded_accounts.remove(&aid) {
                    exp.expanded_more_accounts.remove(&aid);
                } else {
                    exp.expanded_accounts.insert(aid.clone());
                }
                exp.pending_focus_expander = Some(aid.clone());
            }
            if let (Some(cb), Some(bundle)) = (weak_ref.borrow().upgrade(), ctrl.latest_bundle()) {
                cb(&bundle);
            }
        }))
    } else {
        None
    };

    build_account_tree_row(
        icons::forge_icon(&account.forge),
        &account.display_handle(),
        i18n::forge_label(&account.forge),
        unread,
        (has_error, error_tip),
        any_expandable,
        expander_size_group,
        is_expanded,
        on_toggle_expand,
    )
}

fn append_account_children(
    ctx: &SidebarRefreshContext,
    account_id: &AccountId,
    children: &[&ContainerSummary],
    snap: &EngineStateSnapshot,
    active_nav: &NavSelection,
    demo_mode: bool,
) -> Option<gtk4::ListBoxRow> {
    let mut selected: Option<gtk4::ListBoxRow> = None;
    let show_all = ctx
        .expansion
        .borrow()
        .expanded_more_accounts
        .contains(account_id);

    let mut visible_children: Vec<&ContainerSummary> = if show_all {
        children.to_vec()
    } else {
        children
            .iter()
            .take(DEFAULT_VISIBLE_CONTAINERS)
            .copied()
            .collect()
    };

    // Always keep the active container visible in the sidebar even when it lies beyond the
    // initial 6-item fold.
    if !show_all
        && let NavSelection::Container {
            account_id: active_aid,
            full_name: active_fn,
        } = active_nav
        && active_aid == account_id
        && !visible_children.iter().any(|c| &c.full_name == active_fn)
        && let Some(&active_summary) = children.iter().find(|c| &c.full_name == active_fn)
    {
        visible_children.push(active_summary);
    }

    for summary in &visible_children {
        let child_nav = NavSelection::Container {
            account_id: summary.account_id.clone(),
            full_name: summary.full_name.clone(),
        };
        let child_icon = match summary.container_kind {
            ContainerKind::Repository => "fc-repo-symbolic",
            _ => icons::forge_icon(&summary.forge),
        };
        let display_title = resolve_container_label(summary, snap, demo_mode);
        let child_row = build_container_child_row(child_icon, &display_title, summary.unread_count);
        child_row.set_tooltip_text(Some(&display_title));
        if *active_nav == child_nav {
            selected = Some(child_row.clone());
        }
        ctx.widgets.lb.append(&child_row);
        ctx.widgets
            .targets
            .borrow_mut()
            .push(Some(SidebarRowTarget::Nav(child_nav)));
    }

    let remaining = children.len().saturating_sub(visible_children.len());
    if remaining > 0 {
        let extra = remaining as u64;
        let extra_str = extra.to_string();
        let more_text = tr_fmt(trn("+{n} more", "+{n} more", extra), &[("n", &extra_str)]);
        ctx.widgets.lb.append(&build_more_children_row(&more_text));
        ctx.widgets
            .targets
            .borrow_mut()
            .push(Some(SidebarRowTarget::ExpandMore(account_id.clone())));
    }

    selected
}

fn resolve_container_label(
    summary: &ContainerSummary,
    snap: &EngineStateSnapshot,
    demo_mode: bool,
) -> String {
    if let Some(notif) = snap
        .account_notifications
        .iter()
        .find(|b| b.account_id == summary.account_id)
        .and_then(|b| {
            b.notifications
                .iter()
                .find(|n| n.repository.full_name == summary.full_name)
        })
    {
        return notification_container_label(notif, demo_mode);
    }
    container_display_label(
        &summary.display_name,
        Some(summary.container_kind),
        demo_mode,
    )
    .to_string()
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

fn has_distinct_containers(
    account_handle: &str,
    containers: &[&ContainerSummary],
    snap: &EngineStateSnapshot,
    demo_mode: bool,
) -> bool {
    if containers.len() >= 2 {
        return true;
    }
    if let Some(only) = containers.first() {
        let label = resolve_container_label(only, snap, demo_mode);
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
) -> (gtk4::ListBoxRow, Option<gtk4::Button>) {
    let row = gtk4::ListBoxRow::new();
    row.set_tooltip_text(Some(title));
    let hbox = gtk4::Box::new(gtk4::Orientation::Horizontal, 4);
    hbox.add_css_class("fc-sidebar-row");
    hbox.set_valign(gtk4::Align::Center);

    let mut exp_button: Option<gtk4::Button> = None;
    if let Some(toggle_cb) = on_toggle_expand {
        let exp_icon = gtk4::Image::from_icon_name(if is_expanded {
            "fc-chevron-down-symbolic"
        } else {
            "fc-chevron-right-symbolic"
        });
        exp_icon.set_pixel_size(12);
        exp_icon.add_css_class("dimmed");

        let exp_btn = gtk4::Button::builder()
            .child(&exp_icon)
            .halign(gtk4::Align::Center)
            .valign(gtk4::Align::Center)
            .tooltip_text(if is_expanded {
                tr("Collapse Sources")
            } else {
                tr("Expand Sources")
            })
            .build();
        exp_btn.add_css_class("flat");
        exp_btn.add_css_class("image-button");
        exp_btn.add_css_class("fc-sidebar-expander");
        exp_btn.set_size_request(24, 24);
        exp_btn.connect_clicked(move |_| toggle_cb());
        expander_size_group.add_widget(&exp_btn);
        hbox.append(&exp_btn);
        exp_button = Some(exp_btn);
    } else if reserve_expander_slot {
        let spacer = gtk4::Box::new(gtk4::Orientation::Horizontal, 0);
        spacer.add_css_class("fc-sidebar-expander-spacer");
        spacer.set_size_request(24, 24);
        spacer.set_halign(gtk4::Align::Center);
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
    (row, exp_button)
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
    row.set_activatable(true);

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
