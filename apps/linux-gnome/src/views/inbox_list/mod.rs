//! Inbox list pane (`adw::NavigationPage` + `adw::ToolbarView` + virtualized `gtk4::ListView`).
//!
//! Consumes the pre-fetched `UiRefreshBundle` directly so re-renders perform zero redundant
//! main-thread Core queries.

mod actions;
mod header;
mod row;

use std::cell::{Cell, RefCell};
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::rc::Rc;

use chrono::Utc;
use forgecue::{Account, GroupBy, InboxStatus, Language};
use gtk4::prelude::*;
use libadwaita as adw;
use libadwaita::prelude::*;

use crate::i18n::{self, tr};
use crate::model::{InboxRow, flatten_groups};
use crate::state::{AppController, UiRefreshBundle};

use self::header::{
    build_group_header_widget, build_view_options_popover,
    format_account_group_title_from_accounts, format_inbox_subtitle, update_banner_state,
};
use self::row::build_notification_row_widget;

struct InboxRefreshContext {
    ctrl: AppController,
    wtitle: adw::WindowTitle,
    banner: adw::Banner,
    banner_opens_prefs: Rc<Cell<bool>>,
    stack: gtk4::Stack,
    empty_page: adw::StatusPage,
    clear_btn: gtk4::Button,
    rows_store: Rc<RefCell<Vec<InboxRow>>>,
    active_group_by: Rc<Cell<GroupBy>>,
    active_accounts: Rc<RefCell<Vec<Account>>>,
    str_model: gtk4::StringList,
    selection: gtk4::SingleSelection,
    sync_flag: Rc<Cell<bool>>,
    ref_btn: gtk4::Button,
    ref_stk: gtk4::Stack,
    nav_page: adw::NavigationPage,
    sb_btn: gtk4::ToggleButton,
    srch_btn: gtk4::ToggleButton,
    srch_bar: gtk4::SearchBar,
    opt_btn: gtk4::MenuButton,
    srch_entry: gtk4::SearchEntry,
    load_lbl: gtk4::Label,
    onboard_p: adw::StatusPage,
    onboard_b: gtk4::Button,
    lang_cell: Cell<Language>,
    vis_counts: Rc<Cell<(usize, usize)>>,
    fps_ref: RefCell<Vec<u64>>,
}

/// Inbox list view handle returned to the main window shell.
pub(crate) struct InboxListView {
    pub(crate) page: adw::NavigationPage,
    search_bar: gtk4::SearchBar,
    search_entry: gtk4::SearchEntry,
    #[cfg(feature = "screenshot-demo")]
    pub(crate) options_btn: gtk4::MenuButton,
    #[cfg(feature = "screenshot-demo")]
    pub(crate) options_popover: gtk4::Popover,
    search_btn: gtk4::ToggleButton,
    refresh_fn: Rc<dyn Fn(&UiRefreshBundle)>,
    refresh_progress_fn: Rc<dyn Fn()>,
}

impl InboxListView {
    pub(crate) fn build(
        controller: AppController,
        outer_split: &adw::OverlaySplitView,
        inner_split: &adw::NavigationSplitView,
        on_add_account: Rc<dyn Fn()>,
        on_open_preferences: Rc<dyn Fn()>,
    ) -> Self {
        let toolbar = adw::ToolbarView::new();

        // ---- HeaderBar ----
        let header = adw::HeaderBar::new();
        let window_title = adw::WindowTitle::new(tr("All"), "");
        header.set_title_widget(Some(&window_title));

        let sidebar_btn = build_sidebar_toggle(outer_split);
        header.pack_start(&sidebar_btn);

        let search_btn = gtk4::ToggleButton::builder()
            .icon_name("fc-search-symbolic")
            .tooltip_text(tr("Search (Ctrl+F)"))
            .build();
        header.pack_start(&search_btn);

        let options_popover = build_view_options_popover(controller.clone(), inner_split);
        let options_btn = gtk4::MenuButton::builder()
            .icon_name("fc-sliders-symbolic")
            .tooltip_text(tr("View Options"))
            .popover(&options_popover)
            .build();
        header.pack_end(&options_btn);

        let (refresh_btn, refresh_stack) = build_refresh_button(controller.clone(), inner_split);
        header.pack_end(&refresh_btn);

        toolbar.add_top_bar(&header);

        // ---- Inline Collapsible SearchBar ----
        let (search_bar, search_entry) = build_search_bar(controller.clone(), &search_btn);
        toolbar.add_top_bar(&search_bar);

        // ---- AdwBanner ----
        let banner_opens_prefs = Rc::new(Cell::new(false));
        let banner = build_status_banner(
            controller.clone(),
            Rc::clone(&banner_opens_prefs),
            on_open_preferences,
        );
        toolbar.add_top_bar(&banner);

        // ---- Content Stack ----
        let stack = gtk4::Stack::new();
        stack.set_vexpand(true);
        stack.set_transition_type(gtk4::StackTransitionType::Crossfade);
        stack.set_transition_duration(120);

        let (loading_box, loading_lbl) = build_loading_page();
        stack.add_named(&loading_box, Some("loading"));

        let (onboarding, onboard_btn) = build_onboarding_page(on_add_account);
        stack.add_named(&onboarding, Some("onboarding"));

        let (empty_page, clear_search_btn) = build_empty_page(&search_entry, &search_bar);
        stack.add_named(&empty_page, Some("empty"));

        // 4. Virtualized GtkListView
        let rows_store: Rc<RefCell<Vec<InboxRow>>> = Rc::new(RefCell::new(Vec::new()));
        let active_group_by = Rc::new(Cell::new(controller.engine().config().get().ui.group_by));
        let active_accounts: Rc<RefCell<Vec<Account>>> =
            Rc::new(RefCell::new(controller.snapshot().accounts));
        let string_model = gtk4::StringList::new(&[]);
        let selection = gtk4::SingleSelection::new(Some(string_model.clone()));
        selection.set_autoselect(false);
        selection.set_can_unselect(true);

        let factory = build_row_factory(
            controller.clone(),
            Rc::clone(&rows_store),
            Rc::clone(&active_group_by),
            Rc::clone(&active_accounts),
        );
        let list_view = gtk4::ListView::new(Some(selection.clone()), Some(factory));
        list_view.add_css_class("navigation-sidebar");
        list_view.add_css_class("fc-inbox-list");
        list_view.set_single_click_activate(false);

        let syncing_selection = Rc::new(Cell::new(false));
        wire_list_selection(
            &selection,
            &list_view,
            controller.clone(),
            Rc::clone(&rows_store),
            &syncing_selection,
            inner_split,
        );

        let scrolled = gtk4::ScrolledWindow::builder()
            .hscrollbar_policy(gtk4::PolicyType::Never)
            .vexpand(true)
            .child(&list_view)
            .build();
        stack.add_named(&scrolled, Some("list"));

        toolbar.set_content(Some(&stack));

        let page = adw::NavigationPage::builder()
            .title(tr("Inbox"))
            .tag("inbox")
            .child(&toolbar)
            .build();

        let last_visible_counts: Rc<Cell<(usize, usize)>> = Rc::new(Cell::new((0, 0)));

        let refresh_progress_fn = build_progress_refresher(
            controller.clone(),
            window_title.clone(),
            refresh_btn.clone(),
            refresh_stack.clone(),
            stack.clone(),
            Rc::clone(&last_visible_counts),
        );

        let ctx = InboxRefreshContext {
            ctrl: controller,
            wtitle: window_title,
            banner,
            banner_opens_prefs,
            stack,
            empty_page,
            clear_btn: clear_search_btn,
            rows_store,
            active_group_by,
            active_accounts,
            str_model: string_model,
            selection,
            sync_flag: syncing_selection,
            ref_btn: refresh_btn,
            ref_stk: refresh_stack,
            nav_page: page.clone(),
            sb_btn: sidebar_btn,
            srch_btn: search_btn.clone(),
            srch_bar: search_bar.clone(),
            opt_btn: options_btn.clone(),
            srch_entry: search_entry.clone(),
            load_lbl: loading_lbl,
            onboard_p: onboarding,
            onboard_b: onboard_btn,
            lang_cell: Cell::new(i18n::current_language()),
            vis_counts: last_visible_counts,
            fps_ref: RefCell::new(Vec::new()),
        };

        let refresh_fn: Rc<dyn Fn(&UiRefreshBundle)> = Rc::new(move |bundle| {
            render_inbox_list(&ctx, bundle);
        });

        Self {
            page,
            search_bar,
            search_entry,
            #[cfg(feature = "screenshot-demo")]
            options_btn,
            #[cfg(feature = "screenshot-demo")]
            options_popover,
            search_btn,
            refresh_fn,
            refresh_progress_fn,
        }
    }

    pub(crate) fn refresh(&self, bundle: &UiRefreshBundle) {
        (self.refresh_fn)(bundle);
    }

    pub(crate) fn refresh_progress(&self) {
        (self.refresh_progress_fn)();
    }

    pub(crate) fn activate_search(&self) {
        if !self.search_btn.is_sensitive() {
            return;
        }
        self.search_bar.set_search_mode(true);
        self.search_entry.grab_focus();
    }
}

fn build_sidebar_toggle(outer_split: &adw::OverlaySplitView) -> gtk4::ToggleButton {
    let sidebar_btn = gtk4::ToggleButton::builder()
        .icon_name("fc-sidebar-symbolic")
        .tooltip_text(tr("Toggle Sidebar (F9)"))
        .visible(outer_split.is_collapsed())
        .build();
    outer_split
        .bind_property("collapsed", &sidebar_btn, "visible")
        .sync_create()
        .build();
    outer_split
        .bind_property("show-sidebar", &sidebar_btn, "active")
        .bidirectional()
        .sync_create()
        .build();
    sidebar_btn
}

fn build_refresh_button(
    controller: AppController,
    inner_split: &adw::NavigationSplitView,
) -> (gtk4::Button, gtk4::Stack) {
    let refresh_stack = gtk4::Stack::new();
    let refresh_icon = gtk4::Image::from_icon_name("fc-refresh-symbolic");
    let refresh_spinner = adw::Spinner::new();
    refresh_stack.add_named(&refresh_icon, Some("idle"));
    refresh_stack.add_named(&refresh_spinner, Some("syncing"));
    refresh_stack.set_visible_child_name("idle");

    let refresh_btn = gtk4::Button::builder()
        .child(&refresh_stack)
        .tooltip_text(tr("Refresh (Ctrl+R)"))
        .visible(!inner_split.is_collapsed())
        .build();
    refresh_btn.add_css_class("flat");
    refresh_btn.add_css_class("image-button");
    {
        let rbtn_weak = refresh_btn.downgrade();
        inner_split.connect_collapsed_notify(move |split| {
            if let Some(rbtn) = rbtn_weak.upgrade() {
                rbtn.set_visible(!split.is_collapsed());
            }
        });
    }
    refresh_btn.connect_clicked(move |_| controller.refresh(true));
    (refresh_btn, refresh_stack)
}

fn build_search_bar(
    controller: AppController,
    search_btn: &gtk4::ToggleButton,
) -> (gtk4::SearchBar, gtk4::SearchEntry) {
    let search_entry = gtk4::SearchEntry::builder()
        .hexpand(true)
        .placeholder_text(tr("Search notifications, org:, repo:, source:"))
        .build();
    let search_clamp = adw::Clamp::builder()
        .maximum_size(460)
        .child(&search_entry)
        .build();
    let search_bar = gtk4::SearchBar::builder()
        .child(&search_clamp)
        .show_close_button(true)
        .build();
    search_bar.add_css_class("inline");
    search_bar.connect_entry(&search_entry);
    search_btn
        .bind_property("active", &search_bar, "search-mode-enabled")
        .bidirectional()
        .sync_create()
        .build();
    search_entry.connect_search_changed(move |entry| {
        controller.set_search_query(entry.text().to_string());
    });
    (search_bar, search_entry)
}

fn build_status_banner(
    controller: AppController,
    banner_opens_prefs: Rc<Cell<bool>>,
    on_open_preferences: Rc<dyn Fn()>,
) -> adw::Banner {
    let banner = adw::Banner::new("");
    banner.set_use_markup(false);
    banner.set_revealed(false);
    banner.connect_button_clicked(move |_| {
        if banner_opens_prefs.get() {
            on_open_preferences();
        } else {
            controller.refresh(true);
        }
    });
    banner
}

fn build_loading_page() -> (gtk4::Box, gtk4::Label) {
    let loading_box = gtk4::Box::new(gtk4::Orientation::Vertical, 12);
    loading_box.set_valign(gtk4::Align::Center);
    loading_box.set_halign(gtk4::Align::Center);
    let spinner = adw::Spinner::new();
    spinner.set_size_request(32, 32);
    let loading_lbl = gtk4::Label::new(Some(tr("Syncing notifications…")));
    loading_lbl.add_css_class("dimmed");
    loading_box.append(&spinner);
    loading_box.append(&loading_lbl);
    (loading_box, loading_lbl)
}

fn build_onboarding_page(on_add_account: Rc<dyn Fn()>) -> (adw::StatusPage, gtk4::Button) {
    let onboarding = adw::StatusPage::builder()
        .icon_name("io.forgecue.Gnome")
        .title(tr("Welcome to ForgeCue"))
        .description(tr("Connect GitHub, GitLab, Gitea, Linear, Sentry, Gotify, or Atom/RSS feeds to unify your developer inbox"))
        .build();
    let onboard_btn = gtk4::Button::builder()
        .label(tr("Add Account"))
        .halign(gtk4::Align::Center)
        .build();
    onboard_btn.add_css_class("pill");
    onboard_btn.add_css_class("suggested-action");
    onboard_btn.connect_clicked(move |_| on_add_account());
    onboarding.set_child(Some(&onboard_btn));
    (onboarding, onboard_btn)
}

fn build_empty_page(
    search_entry: &gtk4::SearchEntry,
    search_bar: &gtk4::SearchBar,
) -> (adw::StatusPage, gtk4::Button) {
    let empty_page = adw::StatusPage::builder()
        .icon_name("fc-inbox-symbolic")
        .title(tr("All Caught Up"))
        .description(tr("No notifications match the current view"))
        .build();
    let clear_search_btn = gtk4::Button::builder()
        .label(tr("Clear Search"))
        .halign(gtk4::Align::Center)
        .visible(false)
        .build();
    clear_search_btn.add_css_class("pill");
    {
        let entry = search_entry.clone();
        let sbar = search_bar.clone();
        clear_search_btn.connect_clicked(move |_| {
            entry.set_text("");
            sbar.set_search_mode(false);
        });
    }
    empty_page.set_child(Some(&clear_search_btn));
    (empty_page, clear_search_btn)
}

fn wire_list_selection(
    selection: &gtk4::SingleSelection,
    list_view: &gtk4::ListView,
    controller: AppController,
    rows_store: Rc<RefCell<Vec<InboxRow>>>,
    syncing_selection: &Rc<Cell<bool>>,
    inner_split: &adw::NavigationSplitView,
) {
    {
        let ctrl = controller.clone();
        let rows_ref = Rc::clone(&rows_store);
        let sync_flag = Rc::clone(syncing_selection);
        let inner_weak = inner_split.downgrade();
        selection.connect_selected_notify(move |sel| {
            if sync_flag.get() {
                return;
            }
            let pos = sel.selected();
            if pos == gtk4::INVALID_LIST_POSITION {
                return;
            }
            // Drop RefCell borrow BEFORE calling `ctrl.select_notification(...)`.
            let maybe_key = match rows_ref.borrow().get(pos as usize) {
                Some(InboxRow::Item(notif)) => Some(notif.composite_key()),
                _ => None,
            };
            if let Some(key) = maybe_key {
                let navigate = inner_weak.upgrade().is_some_and(|s| s.is_collapsed());
                ctrl.select_notification(Some(key), navigate);
                if navigate && let Some(inner) = inner_weak.upgrade() {
                    inner.set_show_content(true);
                }
            }
        });
    }

    {
        let inner_weak = inner_split.downgrade();
        list_view.connect_activate(move |_lv, pos| {
            let maybe_key = match rows_store.borrow().get(pos as usize) {
                Some(InboxRow::Item(notif)) => Some(notif.composite_key()),
                _ => None,
            };
            if let Some(key) = maybe_key {
                controller.select_notification(Some(key), true);
                if let Some(inner) = inner_weak.upgrade()
                    && inner.is_collapsed()
                {
                    inner.set_show_content(true);
                }
            }
        });
    }
}

fn build_progress_refresher(
    ctrl: AppController,
    wtitle: adw::WindowTitle,
    ref_btn: gtk4::Button,
    ref_stk: gtk4::Stack,
    stk: gtk4::Stack,
    vis_counts: Rc<Cell<(usize, usize)>>,
) -> Rc<dyn Fn()> {
    Rc::new(move || {
        let snap = ctrl.snapshot();
        let prog = ctrl.progress();
        let has_accounts = !snap.accounts.is_empty();
        let (visible_total, visible_unread) = vis_counts.get();

        wtitle.set_subtitle(&format_inbox_subtitle(&snap, &prog, visible_unread));
        ref_btn.set_sensitive(has_accounts && !prog.in_progress);
        ref_stk.set_visible_child_name(if prog.in_progress { "syncing" } else { "idle" });

        if has_accounts && visible_total == 0 {
            if snap.status == InboxStatus::Loading || prog.in_progress {
                stk.set_visible_child_name("loading");
            } else {
                stk.set_visible_child_name("empty");
            }
        }
    })
}

fn sync_localized_chrome(ctx: &InboxRefreshContext, cur_lang: Language) {
    if cur_lang == ctx.lang_cell.get() {
        return;
    }
    ctx.lang_cell.set(cur_lang);
    ctx.sb_btn.set_tooltip_text(Some(tr("Toggle Sidebar (F9)")));
    ctx.srch_btn.set_tooltip_text(Some(tr("Search (Ctrl+F)")));
    ctx.opt_btn.set_tooltip_text(Some(tr("View Options")));
    ctx.ref_btn.set_tooltip_text(Some(tr("Refresh (Ctrl+R)")));
    ctx.srch_entry
        .set_placeholder_text(Some(tr("Search notifications, org:, repo:, source:")));
    ctx.load_lbl.set_text(tr("Syncing notifications…"));
    ctx.onboard_p.set_title(tr("Welcome to ForgeCue"));
    ctx.onboard_p.set_description(Some(tr(
        "Connect GitHub, GitLab, Gitea, Linear, Sentry, Gotify, or Atom/RSS feeds to unify your developer inbox",
    )));
    ctx.onboard_b.set_label(tr("Add Account"));
    ctx.clear_btn.set_label(tr("Clear Search"));
}

fn clear_list_model(ctx: &InboxRefreshContext) {
    if ctx.str_model.n_items() > 0 || !ctx.rows_store.borrow().is_empty() {
        ctx.sync_flag.set(true);
        ctx.rows_store.borrow_mut().clear();
        ctx.fps_ref.borrow_mut().clear();
        ctx.str_model.splice(0, ctx.str_model.n_items(), &[]);
        ctx.selection.set_selected(gtk4::INVALID_LIST_POSITION);
        ctx.sync_flag.set(false);
    }
}

fn render_inbox_list(ctx: &InboxRefreshContext, bundle: &UiRefreshBundle) {
    let cur_lang = i18n::current_language();
    sync_localized_chrome(ctx, cur_lang);

    let snap = &bundle.snapshot;
    let prog = ctx.ctrl.progress();
    let ui = &bundle.ui;
    let has_accounts = !snap.accounts.is_empty();
    if ui.search_query.is_empty() && !ctx.srch_entry.text().is_empty() {
        ctx.srch_entry.set_text("");
    }

    ctx.srch_btn.set_sensitive(has_accounts);
    ctx.opt_btn.set_sensitive(has_accounts);
    ctx.ref_btn.set_sensitive(has_accounts && !prog.in_progress);
    ctx.ref_stk
        .set_visible_child_name(if prog.in_progress { "syncing" } else { "idle" });
    if !has_accounts && ctx.srch_bar.is_search_mode() {
        ctx.srch_bar.set_search_mode(false);
    }

    let rows = flatten_groups(&bundle.groups);
    let (visible_total, visible_unread) = count_visible_rows(&rows);
    ctx.vis_counts.set((visible_total, visible_unread));

    ctx.wtitle.set_title(&bundle.active_view_title);
    ctx.nav_page.set_title(&bundle.active_view_title);
    ctx.wtitle
        .set_subtitle(&format_inbox_subtitle(snap, &prog, visible_unread));
    update_banner_state(&ctx.banner, &ctx.banner_opens_prefs, snap);

    if !has_accounts {
        ctx.stack.set_visible_child_name("onboarding");
        clear_list_model(ctx);
        return;
    }

    if visible_total == 0 {
        show_empty_or_loading_state(
            ctx,
            snap.status == InboxStatus::Loading || prog.in_progress,
            ui,
        );
        clear_list_model(ctx);
        return;
    }

    ctx.stack.set_visible_child_name("list");

    let group_by = bundle.config.ui.group_by;
    ctx.active_group_by.set(group_by);
    ctx.active_accounts.borrow_mut().clone_from(&snap.accounts);

    let now = Utc::now();
    let mut selected_idx: Option<u32> = None;
    let mut next_fps: Vec<u64> = Vec::with_capacity(rows.len());
    for (i, row) in rows.iter().enumerate() {
        if let InboxRow::Item(n) = row
            && ui.selected_key.as_deref() == Some(n.composite_key().as_str())
        {
            selected_idx = Some(i as u32);
        }
        next_fps.push(compute_row_fingerprint(
            row,
            group_by,
            cur_lang,
            now,
            &snap.accounts,
            &ctx.ctrl,
        ));
    }

    let rows_changed =
        *ctx.fps_ref.borrow() != next_fps || ctx.str_model.n_items() as usize != rows.len();

    ctx.sync_flag.set(true);
    if rows_changed {
        let tokens: Vec<String> = rows
            .iter()
            .enumerate()
            .map(|(i, row)| match row {
                InboxRow::GroupHeader(hdr) => format!("{i}:hdr:{}", hdr.key),
                InboxRow::Item(n) => format!("{i}:item:{}", n.composite_key()),
            })
            .collect();
        *ctx.fps_ref.borrow_mut() = next_fps;
        *ctx.rows_store.borrow_mut() = rows;

        let str_refs: Vec<&str> = tokens.iter().map(String::as_str).collect();
        ctx.str_model.splice(0, ctx.str_model.n_items(), &str_refs);
    }

    let target_pos = selected_idx.unwrap_or(gtk4::INVALID_LIST_POSITION);
    if ctx.selection.selected() != target_pos {
        ctx.selection.set_selected(target_pos);
    }
    ctx.sync_flag.set(false);
}

fn count_visible_rows(rows: &[InboxRow]) -> (usize, usize) {
    let mut total = 0usize;
    let mut unread = 0usize;
    for row in rows {
        if let InboxRow::Item(n) = row {
            total += 1;
            if n.unread {
                unread += 1;
            }
        }
    }
    (total, unread)
}

fn show_empty_or_loading_state(
    ctx: &InboxRefreshContext,
    is_loading: bool,
    ui: &crate::state::UiState,
) {
    if is_loading {
        ctx.stack.set_visible_child_name("loading");
        return;
    }
    let has_search = !ui.search_query.trim().is_empty();
    if has_search {
        ctx.empty_page.set_title(tr("No Matching Notifications"));
        ctx.empty_page.set_description(Some(tr(
            "Try a different search keyword or clear your filters",
        )));
    } else {
        ctx.empty_page.set_title(tr("All Caught Up"));
        ctx.empty_page
            .set_description(Some(tr("There are no notifications in this view")));
    }
    ctx.clear_btn.set_visible(has_search);
    ctx.stack.set_visible_child_name("empty");
}

fn compute_row_fingerprint(
    row: &InboxRow,
    group_by: GroupBy,
    lang: Language,
    now: chrono::DateTime<Utc>,
    accounts: &[Account],
    controller: &AppController,
) -> u64 {
    let mut h = DefaultHasher::new();
    format!("{lang:?}").hash(&mut h);
    format!("{group_by:?}").hash(&mut h);
    match row {
        InboxRow::GroupHeader(hdr) => {
            0u8.hash(&mut h);
            hdr.key.hash(&mut h);
            hdr.title.hash(&mut h);
            hdr.container_display_name.hash(&mut h);
            hdr.has_duplicate_title.hash(&mut h);
            if hdr.group_by == GroupBy::Account {
                format_account_group_title_from_accounts(
                    &hdr.title,
                    hdr.has_duplicate_title,
                    hdr.account_id.as_ref(),
                    hdr.forge.as_ref(),
                    accounts,
                )
                .hash(&mut h);
            } else if matches!(
                hdr.group_by,
                GroupBy::Date | GroupBy::Urgency | GroupBy::SourceCategory
            ) {
                i18n::group_header_title(hdr.group_by, &hdr.key, &hdr.title, hdr.source_category)
                    .hash(&mut h);
            }
            format!("{:?}", hdr.forge).hash(&mut h);
            format!("{:?}", hdr.source_category).hash(&mut h);
            format!("{:?}", hdr.container_kind).hash(&mut h);
            hdr.unread_count.hash(&mut h);
            hdr.total_count.hash(&mut h);
            hdr.is_first.hash(&mut h);
            for (aid, ids) in &hdr.unread_by_account {
                aid.as_str().hash(&mut h);
                ids.hash(&mut h);
            }
            for (aid, ids) in &hdr.all_by_account {
                aid.as_str().hash(&mut h);
                ids.hash(&mut h);
                controller
                    .capabilities_for(aid)
                    .is_safe_for_auto_done()
                    .hash(&mut h);
            }
        }
        InboxRow::Item(notif) => {
            1u8.hash(&mut h);
            notif.composite_key().hash(&mut h);
            notif.unread.hash(&mut h);
            notif.subject.title.hash(&mut h);
            notif.subject.number.hash(&mut h);
            format!("{:?}", notif.subject.subject_type).hash(&mut h);
            format!("{:?}", notif.subject.state).hash(&mut h);
            format!("{:?}", notif.effective_urgency()).hash(&mut h);
            format!("{:?}", notif.reason).hash(&mut h);
            if let Some(actor) = notif.effective_actor() {
                actor.login.hash(&mut h);
            }
            if let Some(checks) = notif.subject.checks {
                format!("{:?}", checks.status).hash(&mut h);
                checks.passed.hash(&mut h);
                checks.failed.hash(&mut h);
                checks.total.hash(&mut h);
            }
            notif.repository.full_name.hash(&mut h);
            format!("{:?}", notif.repository.kind).hash(&mut h);
            i18n::format_compact_relative_time(notif.updated_at, now).hash(&mut h);
            let caps = controller.capabilities_for(&notif.account_id);
            format!("{:?}", caps.done_semantics).hash(&mut h);
            format!("{:?}", caps.read_state_ownership).hash(&mut h);
        }
    }
    h.finish()
}

/// Build the `SignalListItemFactory` rendering virtualized group header rows & notification rows.
fn build_row_factory(
    controller: AppController,
    rows_store: Rc<RefCell<Vec<InboxRow>>>,
    active_group_by: Rc<Cell<GroupBy>>,
    active_accounts: Rc<RefCell<Vec<Account>>>,
) -> gtk4::SignalListItemFactory {
    let factory = gtk4::SignalListItemFactory::new();

    factory.connect_setup(|_factory, obj| {
        let Some(list_item) = obj.downcast_ref::<gtk4::ListItem>() else {
            return;
        };
        let root_bin = adw::Bin::new();
        list_item.set_child(Some(&root_bin));
    });

    factory.connect_bind(move |_factory, obj| {
        let Some(list_item) = obj.downcast_ref::<gtk4::ListItem>() else {
            return;
        };
        let Some(root_bin) = list_item.child().and_downcast::<adw::Bin>() else {
            return;
        };
        let pos = list_item.position() as usize;
        let row = rows_store.borrow().get(pos).cloned();
        let Some(row) = row else {
            root_bin.set_child(gtk4::Widget::NONE);
            return;
        };

        match row {
            InboxRow::GroupHeader(hdr) => {
                list_item.set_selectable(false);
                list_item.set_activatable(false);
                list_item.set_focusable(false);
                let accounts = active_accounts.borrow();
                let widget = build_group_header_widget(*hdr, &accounts, controller.clone());
                root_bin.set_child(Some(&widget));
            }
            InboxRow::Item(notif) => {
                list_item.set_selectable(true);
                list_item.set_activatable(true);
                list_item.set_focusable(true);
                let widget = build_notification_row_widget(
                    &notif,
                    active_group_by.get(),
                    controller.clone(),
                );
                root_bin.set_child(Some(&widget));
            }
        }
    });

    factory.connect_unbind(|_factory, obj| {
        if let Some(list_item) = obj.downcast_ref::<gtk4::ListItem>()
            && let Some(root_bin) = list_item.child().and_downcast::<adw::Bin>()
        {
            root_bin.set_child(gtk4::Widget::NONE);
        }
    });

    factory
}
