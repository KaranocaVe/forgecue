//! Inbox list pane (`adw::NavigationPage` + `adw::ToolbarView` + virtualized `gtk4::ListView`).
//!
//! GNOME 48 Circle Award standard (Newsflash / Geary typographic calm):
//! - Transparent `.navigation-sidebar` `gtk4::ListView` natively inheriting Libadwaita's
//!   `--secondary-sidebar-bg-color` for silky 3-tone gradation.
//! - Concise headerbar subtitle (`"6 unread"`), `.inline` `gtk4::SearchBar`, `adw::Spinner`
//!   during active sync, and flat View Options popover.
//! - Quiet group headers (provider icon + title + dim count, hover-reveal quick check, right-click
//!   context menu) with balanced top padding and zero truncation at `420px` narrow width.
//! - Pill-free editorial 2-line notification rows: routine reasons fold cleanly into dimmed
//!   Line-2 metadata (`#412 · @maya-chen · Review requested`), while genuine emergencies
//!   (`Urgent`, `CI 5/6`) stand out in crisp plain `--error-color` text (zero pill capsules).

use std::cell::{Cell, RefCell};
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::rc::Rc;

use chrono::Utc;
use forgecue::{
    Account, AccountId, DoneSemantics, EngineStateSnapshot, ForgeKind, GroupBy, InboxStatus,
    Language, Notification, NotificationReason, SortOrder, SyncProgress, Urgency,
};
use gtk4::gdk;
use gtk4::prelude::*;
use libadwaita as adw;
use libadwaita::prelude::*;

use crate::i18n::{self, tr, tr_fmt, trc, trn};
use crate::icons;
use crate::model::{GroupHeaderData, InboxRow, filter_safe_done_batches, flatten_groups};
use crate::state::AppController;
use crate::views::{clean_container_label, confirm_destructive_delete, subject_icon_class};

/// Inbox list view handle returned to the main window shell.
pub struct InboxListView {
    pub page: adw::NavigationPage,
    pub search_bar: gtk4::SearchBar,
    pub search_entry: gtk4::SearchEntry,
    pub options_btn: gtk4::MenuButton,
    pub options_popover: gtk4::Popover,
    search_btn: gtk4::ToggleButton,
    refresh_fn: Rc<dyn Fn()>,
    refresh_progress_fn: Rc<dyn Fn()>,
}

impl InboxListView {
    pub fn build(
        controller: AppController,
        outer_split: adw::OverlaySplitView,
        inner_split: adw::NavigationSplitView,
        on_add_account: Rc<dyn Fn()>,
        on_open_preferences: Rc<dyn Fn()>,
    ) -> Self {
        let toolbar = adw::ToolbarView::new();

        // ---- HeaderBar ----
        let header = adw::HeaderBar::new();
        let window_title = adw::WindowTitle::new(tr("All"), "");
        header.set_title_widget(Some(&window_title));

        // Sidebar toggle button: visible only when outer OverlaySplitView collapses (< 980sp).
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
        header.pack_start(&sidebar_btn);

        // Search toggle button.
        let search_btn = gtk4::ToggleButton::builder()
            .icon_name("fc-search-symbolic")
            .tooltip_text(tr("Search (Ctrl+F)"))
            .build();
        header.pack_start(&search_btn);

        // View Options popover menu button (crisp lightweight sliders matching Search & Refresh).
        let options_popover = build_view_options_popover(controller.clone(), inner_split.clone());
        let options_btn = gtk4::MenuButton::builder()
            .icon_name("fc-sliders-symbolic")
            .tooltip_text(tr("View Options"))
            .popover(&options_popover)
            .build();
        header.pack_end(&options_btn);

        // Refresh button (swaps between symbolic refresh icon and `adw::Spinner` while syncing).
        // Hidden in narrow collapsed mode so HeaderBar stays symmetric (Refresh moves into View Options).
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
            let rbtn = refresh_btn.clone();
            inner_split.connect_collapsed_notify(move |split| {
                rbtn.set_visible(!split.is_collapsed());
            });
        }
        {
            let ctrl = controller.clone();
            refresh_btn.connect_clicked(move |_| ctrl.refresh(true));
        }
        header.pack_end(&refresh_btn);

        toolbar.add_top_bar(&header);

        // ---- Inline Collapsible SearchBar ----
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
        {
            let ctrl = controller.clone();
            search_entry.connect_search_changed(move |entry| {
                ctrl.set_search_query(entry.text().to_string());
            });
        }
        toolbar.add_top_bar(&search_bar);

        // ---- AdwBanner for offline / partial sync / SSO / config errors ----
        let banner = adw::Banner::new("");
        banner.set_use_markup(false);
        banner.set_revealed(false);
        let banner_opens_prefs = Rc::new(Cell::new(false));
        {
            let ctrl = controller.clone();
            let opens_prefs = Rc::clone(&banner_opens_prefs);
            let open_prefs_cb = on_open_preferences;
            banner.connect_button_clicked(move |_| {
                if opens_prefs.get() {
                    open_prefs_cb();
                } else {
                    ctrl.refresh(true);
                }
            });
        }
        toolbar.add_top_bar(&banner);

        // ---- Content Stack ----
        let stack = gtk4::Stack::new();
        stack.set_vexpand(true);
        stack.set_transition_type(gtk4::StackTransitionType::Crossfade);
        stack.set_transition_duration(120);

        // 1. Loading page
        let loading_box = gtk4::Box::new(gtk4::Orientation::Vertical, 12);
        loading_box.set_valign(gtk4::Align::Center);
        loading_box.set_halign(gtk4::Align::Center);
        let spinner = adw::Spinner::new();
        spinner.set_size_request(32, 32);
        let loading_lbl = gtk4::Label::new(Some(tr("Syncing notifications…")));
        loading_lbl.add_css_class("dimmed");
        loading_box.append(&spinner);
        loading_box.append(&loading_lbl);
        stack.add_named(&loading_box, Some("loading"));

        // 2. Onboarding page (no accounts enrolled)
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
        {
            let cb = on_add_account;
            onboard_btn.connect_clicked(move |_| cb());
        }
        onboarding.set_child(Some(&onboard_btn));
        stack.add_named(&onboarding, Some("onboarding"));

        // 3. Empty inbox / no matches page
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
        stack.add_named(&empty_page, Some("empty"));

        // 4. Virtualized GtkListView with `.navigation-sidebar` for native secondary-sidebar surface
        let rows_store: Rc<RefCell<Vec<InboxRow>>> = Rc::new(RefCell::new(Vec::new()));
        let string_model = gtk4::StringList::new(&[]);
        let selection = gtk4::SingleSelection::new(Some(string_model.clone()));
        selection.set_autoselect(false);
        selection.set_can_unselect(true);

        let factory = build_row_factory(controller.clone(), Rc::clone(&rows_store));
        let list_view = gtk4::ListView::new(Some(selection.clone()), Some(factory));
        list_view.add_css_class("navigation-sidebar");
        list_view.add_css_class("fc-inbox-list");
        list_view.set_single_click_activate(false);

        let syncing_selection = Rc::new(Cell::new(false));
        {
            let ctrl = controller.clone();
            let rows_ref = Rc::clone(&rows_store);
            let sync_flag = Rc::clone(&syncing_selection);
            let inner = inner_split.clone();
            selection.connect_selected_notify(move |sel| {
                if sync_flag.get() {
                    return;
                }
                let pos = sel.selected();
                if pos == gtk4::INVALID_LIST_POSITION {
                    return;
                }
                // Extract composite key and drop RefCell borrow BEFORE calling
                // `ctrl.select_notification(...)`, which notifies listeners and mutates `rows_ref`.
                let maybe_key = match rows_ref.borrow().get(pos as usize) {
                    Some(InboxRow::Item(notif)) => Some(notif.composite_key()),
                    _ => None,
                };
                if let Some(key) = maybe_key {
                    let navigate = inner.is_collapsed();
                    ctrl.select_notification(Some(key), navigate);
                    if navigate {
                        inner.set_show_content(true);
                    }
                }
            });
        }

        // Allow activating an already-selected row on narrow viewports to push detail.
        {
            let ctrl = controller.clone();
            let rows_ref = Rc::clone(&rows_store);
            let inner = inner_split;
            list_view.connect_activate(move |_lv, pos| {
                // Drop RefCell borrow BEFORE calling `ctrl.select_notification(...)`.
                let maybe_key = match rows_ref.borrow().get(pos as usize) {
                    Some(InboxRow::Item(notif)) => Some(notif.composite_key()),
                    _ => None,
                };
                if let Some(key) = maybe_key {
                    ctrl.select_notification(Some(key), true);
                    if inner.is_collapsed() {
                        inner.set_show_content(true);
                    }
                }
            });
        }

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

        let last_lang = Rc::new(Cell::new(i18n::current_language()));
        let last_visible_counts: Rc<Cell<(usize, usize)>> = Rc::new(Cell::new((0, 0)));
        let last_row_fingerprints: Rc<RefCell<Vec<u64>>> = Rc::new(RefCell::new(Vec::new()));

        let refresh_progress_fn: Rc<dyn Fn()> = {
            let ctrl = controller.clone();
            let wtitle = window_title.clone();
            let ref_btn = refresh_btn.clone();
            let ref_stk = refresh_stack.clone();
            let stk = stack.clone();
            let vis_counts = Rc::clone(&last_visible_counts);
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
        };

        let refresh_fn: Rc<dyn Fn()> = {
            let ctrl = controller;
            let wtitle = window_title;
            let bnr = banner;
            let bnr_prefs = banner_opens_prefs;
            let stk = stack;
            let empty_p = empty_page;
            let clear_btn = clear_search_btn;
            let rows_ref = rows_store;
            let str_model = string_model;
            let sel = selection;
            let sync_flag = syncing_selection;
            let ref_btn = refresh_btn;
            let ref_stk = refresh_stack;
            let nav_page = page.clone();
            let sb_btn = sidebar_btn;
            let srch_btn = search_btn.clone();
            let srch_bar = search_bar.clone();
            let opt_btn = options_btn.clone();
            let srch_entry = search_entry.clone();
            let load_lbl = loading_lbl;
            let onboard_p = onboarding;
            let onboard_b = onboard_btn;
            let lang_cell = last_lang;
            let vis_counts = last_visible_counts;
            let fps_ref = last_row_fingerprints;

            Rc::new(move || {
                let cur_lang = i18n::current_language();
                if cur_lang != lang_cell.get() {
                    lang_cell.set(cur_lang);
                    sb_btn.set_tooltip_text(Some(tr("Toggle Sidebar (F9)")));
                    srch_btn.set_tooltip_text(Some(tr("Search (Ctrl+F)")));
                    opt_btn.set_tooltip_text(Some(tr("View Options")));
                    ref_btn.set_tooltip_text(Some(tr("Refresh (Ctrl+R)")));
                    srch_entry.set_placeholder_text(Some(tr(
                        "Search notifications, org:, repo:, source:",
                    )));
                    load_lbl.set_text(tr("Syncing notifications…"));
                    onboard_p.set_title(tr("Welcome to ForgeCue"));
                    onboard_p.set_description(Some(tr("Connect GitHub, GitLab, Gitea, Linear, Sentry, Gotify, or Atom/RSS feeds to unify your developer inbox")));
                    onboard_b.set_label(tr("Add Account"));
                    clear_btn.set_label(tr("Clear Search"));
                }

                let snap = ctrl.snapshot();
                let prog = ctrl.progress();
                let ui = ctrl.ui_state();
                let has_accounts = !snap.accounts.is_empty();
                if ui.search_query.is_empty() && !srch_entry.text().is_empty() {
                    srch_entry.set_text("");
                }

                srch_btn.set_sensitive(has_accounts);
                opt_btn.set_sensitive(has_accounts);
                ref_btn.set_sensitive(has_accounts && !prog.in_progress);
                ref_stk.set_visible_child_name(if prog.in_progress { "syncing" } else { "idle" });
                if !has_accounts && srch_bar.is_search_mode() {
                    srch_bar.set_search_mode(false);
                }

                let groups = ctrl.query_groups();
                let rows = flatten_groups(groups);

                let mut visible_total = 0usize;
                let mut visible_unread = 0usize;
                for row in &rows {
                    if let InboxRow::Item(n) = row {
                        visible_total += 1;
                        if n.unread {
                            visible_unread += 1;
                        }
                    }
                }
                vis_counts.set((visible_total, visible_unread));

                // Concise HeaderBar title & subtitle (no redundant total suffix).
                let view_title = ctrl.active_view_title();
                wtitle.set_title(&view_title);
                nav_page.set_title(&view_title);
                wtitle.set_subtitle(&format_inbox_subtitle(&snap, &prog, visible_unread));

                // Update AdwBanner state (concise copy suited for 320-420px panes).
                let any_sso = snap.account_notifications.iter().any(|b| b.sso_required);
                if !snap.config_status.valid || snap.config_status.newer_schema {
                    bnr.set_title(
                        snap.config_status
                            .error
                            .as_deref()
                            .unwrap_or(tr("Configuration error")),
                    );
                    bnr.set_button_label(Some(tr("Preferences")));
                    bnr_prefs.set(true);
                    bnr.set_revealed(true);
                } else if !snap.is_online || snap.status == InboxStatus::Offline {
                    bnr.set_title(tr("Offline — cached view"));
                    bnr.set_button_label(Some(tr("Retry")));
                    bnr_prefs.set(false);
                    bnr.set_revealed(true);
                } else if any_sso {
                    bnr.set_title(tr("SAML SSO authorization required"));
                    bnr.set_button_label(Some(trc("banner-action", "Accounts")));
                    bnr_prefs.set(true);
                    bnr.set_revealed(true);
                } else if snap.failed_account_count > 0 {
                    let failed = snap.failed_account_count as u64;
                    let failed_str = failed.to_string();
                    bnr.set_title(&tr_fmt(
                        trn("{n} account failed", "{n} accounts failed", failed),
                        &[("n", &failed_str)],
                    ));
                    bnr.set_button_label(Some(tr("Retry")));
                    bnr_prefs.set(false);
                    bnr.set_revealed(true);
                } else if let Some(err) = &snap.global_error {
                    bnr.set_title(&err.message);
                    bnr.set_button_label(Some(tr("Retry")));
                    bnr_prefs.set(false);
                    bnr.set_revealed(true);
                } else {
                    bnr.set_revealed(false);
                }

                if !has_accounts {
                    stk.set_visible_child_name("onboarding");
                    if str_model.n_items() > 0 || !rows_ref.borrow().is_empty() {
                        sync_flag.set(true);
                        rows_ref.borrow_mut().clear();
                        fps_ref.borrow_mut().clear();
                        str_model.splice(0, str_model.n_items(), &[]);
                        sel.set_selected(gtk4::INVALID_LIST_POSITION);
                        sync_flag.set(false);
                    }
                    return;
                }

                if visible_total == 0 {
                    if snap.status == InboxStatus::Loading || prog.in_progress {
                        stk.set_visible_child_name("loading");
                    } else {
                        let has_search = !ui.search_query.trim().is_empty();
                        if has_search {
                            empty_p.set_title(tr("No Matching Notifications"));
                            empty_p.set_description(Some(tr(
                                "Try a different search keyword or clear your filters",
                            )));
                        } else {
                            empty_p.set_title(tr("All Caught Up"));
                            empty_p.set_description(Some(tr(
                                "There are no notifications in this view",
                            )));
                        }
                        clear_btn.set_visible(has_search);
                        stk.set_visible_child_name("empty");
                    }
                    if str_model.n_items() > 0 || !rows_ref.borrow().is_empty() {
                        sync_flag.set(true);
                        rows_ref.borrow_mut().clear();
                        fps_ref.borrow_mut().clear();
                        str_model.splice(0, str_model.n_items(), &[]);
                        sel.set_selected(gtk4::INVALID_LIST_POSITION);
                        sync_flag.set(false);
                    }
                    return;
                }

                stk.set_visible_child_name("list");

                let group_by = ctrl.engine().config().get().ui.group_by;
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
                        &ctrl,
                    ));
                }

                let rows_changed =
                    *fps_ref.borrow() != next_fps || str_model.n_items() as usize != rows.len();

                sync_flag.set(true);
                if rows_changed {
                    let tokens: Vec<String> = rows
                        .iter()
                        .enumerate()
                        .map(|(i, row)| match row {
                            InboxRow::GroupHeader(hdr) => format!("{i}:hdr:{}", hdr.key),
                            InboxRow::Item(n) => format!("{i}:item:{}", n.composite_key()),
                        })
                        .collect();
                    *fps_ref.borrow_mut() = next_fps;
                    *rows_ref.borrow_mut() = rows;

                    let str_refs: Vec<&str> = tokens.iter().map(String::as_str).collect();
                    str_model.splice(0, str_model.n_items(), &str_refs);
                }

                let target_pos = selected_idx.unwrap_or(gtk4::INVALID_LIST_POSITION);
                if sel.selected() != target_pos {
                    sel.set_selected(target_pos);
                }
                sync_flag.set(false);
            })
        };

        Self {
            page,
            search_bar,
            search_entry,
            options_btn,
            options_popover,
            search_btn,
            refresh_fn,
            refresh_progress_fn,
        }
    }

    pub fn refresh(&self) {
        (self.refresh_fn)();
    }

    pub fn refresh_progress(&self) {
        (self.refresh_progress_fn)();
    }

    pub fn activate_search(&self) {
        if !self.search_btn.is_sensitive() {
            return;
        }
        self.search_bar.set_search_mode(true);
        self.search_entry.grab_focus();
    }
}

fn format_inbox_subtitle(
    snap: &EngineStateSnapshot,
    prog: &SyncProgress,
    visible_unread: usize,
) -> String {
    if prog.in_progress && prog.total_accounts > 0 {
        let completed = prog.completed_accounts.to_string();
        let total = prog.total_accounts.to_string();
        tr_fmt(
            tr("Syncing {completed}/{total}…"),
            &[("completed", &completed), ("total", &total)],
        )
    } else if !snap.is_online || snap.status == InboxStatus::Offline {
        tr("Offline").to_string()
    } else if visible_unread > 0 {
        let count = visible_unread as u64;
        let count_str = count.to_string();
        tr_fmt(trn("{n} unread", "{n} unread", count), &[("n", &count_str)])
    } else {
        String::new()
    }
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
                i18n::group_header_title(
                    hdr.group_by,
                    &hdr.key,
                    &hdr.title,
                    hdr.source_category,
                    now,
                )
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
                    .done_semantics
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

fn build_view_options_popover(
    controller: AppController,
    inner_split: adw::NavigationSplitView,
) -> gtk4::Popover {
    let popover = gtk4::Popover::new();
    let vbox = gtk4::Box::new(gtk4::Orientation::Vertical, 6);
    vbox.set_margin_top(10);
    vbox.set_margin_bottom(10);
    vbox.set_margin_start(10);
    vbox.set_margin_end(10);
    vbox.set_width_request(230);

    // Guards programmatic state sync inside `connect_show` (and error reverts) so toggling active
    // states when opening the popover never fires user actions or immediately self-closes it.
    let syncing = Rc::new(Cell::new(false));

    let grp_title = gtk4::Label::new(Some(tr("Group By")));
    grp_title.set_xalign(0.0);
    grp_title.add_css_class("dimmed");
    grp_title.add_css_class("caption-heading");
    vbox.append(&grp_title);

    let group_modes = [
        GroupBy::Repository,
        GroupBy::Date,
        GroupBy::Account,
        GroupBy::SourceCategory,
        GroupBy::Urgency,
    ];
    let current_group = controller.engine().config().get().ui.group_by;
    let mut first_group_btn: Option<gtk4::CheckButton> = None;
    let mut group_btns: Vec<(GroupBy, gtk4::CheckButton)> = Vec::new();
    for mode in group_modes {
        let btn = gtk4::CheckButton::with_label(i18n::group_by_label(mode));
        if let Some(ref first) = first_group_btn {
            btn.set_group(Some(first));
        } else {
            first_group_btn = Some(btn.clone());
        }
        btn.set_active(mode == current_group);
        let ctrl = controller.clone();
        let pop = popover.clone();
        let sync_flag = Rc::clone(&syncing);
        btn.connect_toggled(move |b| {
            if sync_flag.get() {
                return;
            }
            if b.is_active() {
                ctrl.set_group_by(mode);
                pop.popdown();
            }
        });
        vbox.append(&btn);
        group_btns.push((mode, btn));
    }

    vbox.append(&gtk4::Separator::new(gtk4::Orientation::Horizontal));

    let sort_title = gtk4::Label::new(Some(tr("Sort Order")));
    sort_title.set_xalign(0.0);
    sort_title.add_css_class("dimmed");
    sort_title.add_css_class("caption-heading");
    vbox.append(&sort_title);

    let sort_modes = [
        SortOrder::Stabilized,
        SortOrder::UpdatedDesc,
        SortOrder::UpdatedAsc,
        SortOrder::UrgencyThenUpdated,
    ];
    let current_sort = controller.ui_state().sort_order;
    let mut first_sort_btn: Option<gtk4::CheckButton> = None;
    let mut sort_btns: Vec<(SortOrder, gtk4::CheckButton)> = Vec::new();
    for order in sort_modes {
        let btn = gtk4::CheckButton::with_label(i18n::sort_order_label(order));
        if let Some(ref first) = first_sort_btn {
            btn.set_group(Some(first));
        } else {
            first_sort_btn = Some(btn.clone());
        }
        btn.set_active(order == current_sort);
        let ctrl = controller.clone();
        let pop = popover.clone();
        let sync_flag = Rc::clone(&syncing);
        btn.connect_toggled(move |b| {
            if sync_flag.get() {
                return;
            }
            if b.is_active() {
                ctrl.set_sort_order(order);
                pop.popdown();
            }
        });
        vbox.append(&btn);
        sort_btns.push((order, btn));
    }

    vbox.append(&gtk4::Separator::new(gtk4::Orientation::Horizontal));

    let show_read_btn = gtk4::CheckButton::with_label(tr("Show Read"));
    show_read_btn.set_active(controller.ui_state().show_read);
    {
        let ctrl = controller.clone();
        let sync_flag = Rc::clone(&syncing);
        show_read_btn.connect_toggled(move |b| {
            if sync_flag.get() {
                return;
            }
            let active = b.is_active();
            if let Err(err) = ctrl.set_show_read(active) {
                ctrl.show_toast(err.message());
                sync_flag.set(true);
                b.set_active(!active);
                sync_flag.set(false);
            }
        });
    }
    vbox.append(&show_read_btn);

    vbox.append(&gtk4::Separator::new(gtk4::Orientation::Horizontal));

    let (refresh_pop_btn, refresh_pop_lbl) =
        make_popover_action_button_with_label("fc-refresh-symbolic", tr("Refresh"));
    refresh_pop_btn.set_visible(inner_split.is_collapsed());
    {
        let ctrl = controller.clone();
        let pop = popover.clone();
        refresh_pop_btn.connect_clicked(move |_| {
            pop.popdown();
            ctrl.refresh(true);
        });
    }
    vbox.append(&refresh_pop_btn);

    let (mark_all_read, mark_all_read_lbl) =
        make_popover_action_button_with_label("fc-check-symbolic", tr("Mark All Read"));
    {
        let ctrl = controller.clone();
        let pop = popover.clone();
        mark_all_read.connect_clicked(move |_| {
            pop.popdown();
            ctrl.mark_all(false);
        });
    }
    vbox.append(&mark_all_read);

    let (mark_all_done, mark_all_done_lbl) =
        make_popover_action_button_with_label("fc-done-symbolic", tr("Mark All Done"));
    {
        let ctrl = controller.clone();
        let pop = popover.clone();
        mark_all_done.connect_clicked(move |_| {
            pop.popdown();
            ctrl.mark_all(true);
        });
    }
    vbox.append(&mark_all_done);

    {
        let ctrl = controller;
        let sync_flag = syncing;
        let inner = inner_split;
        popover.connect_show(move |_| {
            sync_flag.set(true);
            grp_title.set_text(tr("Group By"));
            sort_title.set_text(tr("Sort Order"));
            show_read_btn.set_label(Some(tr("Show Read")));
            refresh_pop_lbl.set_text(tr("Refresh"));
            refresh_pop_btn.set_visible(inner.is_collapsed());
            refresh_pop_btn.set_sensitive(!ctrl.progress().in_progress);
            mark_all_read_lbl.set_text(tr("Mark All Read"));
            mark_all_done_lbl.set_text(tr("Mark All Done"));

            let active_group = ctrl.engine().config().get().ui.group_by;
            for (mode, btn) in &group_btns {
                btn.set_label(Some(i18n::group_by_label(*mode)));
                if *mode == active_group && !btn.is_active() {
                    btn.set_active(true);
                }
            }
            let ui = ctrl.ui_state();
            for (order, btn) in &sort_btns {
                btn.set_label(Some(i18n::sort_order_label(*order)));
                if *order == ui.sort_order && !btn.is_active() {
                    btn.set_active(true);
                }
            }
            if show_read_btn.is_active() != ui.show_read {
                show_read_btn.set_active(ui.show_read);
            }
            sync_flag.set(false);
        });
    }

    popover.set_child(Some(&vbox));
    popover
}

/// Build the `SignalListItemFactory` rendering virtualized group header rows & notification rows.
fn build_row_factory(
    controller: AppController,
    rows_store: Rc<RefCell<Vec<InboxRow>>>,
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
                let widget = build_group_header_widget(*hdr, controller.clone());
                root_bin.set_child(Some(&widget));
            }
            InboxRow::Item(notif) => {
                list_item.set_selectable(true);
                list_item.set_activatable(true);
                list_item.set_focusable(true);
                let group_by = controller.engine().config().get().ui.group_by;
                let widget = build_notification_row_widget(&notif, group_by, controller.clone());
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

/// Quiet editorial group header: bespoke provider icon + title + dim count (crossfading on hover
/// into a quick Read/Done batch button over visible items) + full right-click context popover.
fn build_group_header_widget(hdr: GroupHeaderData, controller: AppController) -> gtk4::Box {
    let GroupHeaderData {
        key,
        group_by,
        title,
        account_id,
        has_duplicate_title,
        forge,
        source_category,
        container_kind,
        unread_count,
        total_count,
        is_first,
        unread_by_account,
        all_by_account,
    } = hdr;

    let unread_batches: Vec<(AccountId, Vec<String>)> = unread_by_account
        .into_iter()
        .filter(|(_, ids)| !ids.is_empty())
        .collect();
    let safe_done_batches = filter_safe_done_batches(&all_by_account, |aid| {
        controller
            .capabilities_for(aid)
            .done_semantics
            .is_safe_for_auto_done()
    });
    let has_unread = !unread_batches.is_empty();
    let has_safe_done = !safe_done_batches.is_empty();

    let header_box = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
    header_box.add_css_class("fc-group-header");
    if is_first {
        header_box.add_css_class("fc-group-header-first");
    }
    if has_unread || has_safe_done {
        header_box.add_css_class("fc-group-has-action");
    }
    header_box.set_valign(gtk4::Align::Center);

    if let Some(f) = &forge {
        let icon = gtk4::Image::from_icon_name(icons::forge_icon(f));
        icon.set_pixel_size(14);
        icon.add_css_class("dimmed");
        header_box.append(&icon);
    } else if let Some(cat) = source_category {
        let icon = gtk4::Image::from_icon_name(icons::source_category_icon(cat));
        icon.set_pixel_size(14);
        icon.add_css_class("dimmed");
        header_box.append(&icon);
    }

    let display_title = match group_by {
        GroupBy::Date | GroupBy::Urgency | GroupBy::SourceCategory => {
            i18n::group_header_title(group_by, &key, &title, source_category, Utc::now())
        }
        GroupBy::Account => {
            let accounts = controller.snapshot().accounts;
            format_account_group_title_from_accounts(
                &title,
                has_duplicate_title,
                account_id.as_ref(),
                forge.as_ref(),
                &accounts,
            )
        }
        _ => clean_container_label(&title, container_kind).to_string(),
    };
    let title_lbl = gtk4::Label::new(Some(&display_title));
    title_lbl.add_css_class("caption-heading");
    title_lbl.add_css_class("dimmed");
    title_lbl.set_xalign(0.0);
    title_lbl.set_hexpand(true);
    title_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
    header_box.append(&title_lbl);

    // Trailing overlay: dim numeric count at rest, hover-only quick batch button for visible items.
    let trailing_overlay = gtk4::Overlay::new();
    trailing_overlay.set_valign(gtk4::Align::Center);

    let count_text = if unread_count > 0 {
        unread_count.to_string()
    } else {
        total_count.to_string()
    };
    let count_lbl = gtk4::Label::new(Some(&count_text));
    count_lbl.add_css_class("caption");
    count_lbl.add_css_class("numeric");
    count_lbl.add_css_class("dimmed");
    count_lbl.add_css_class("fc-group-count");
    count_lbl.set_halign(gtk4::Align::End);
    count_lbl.set_valign(gtk4::Align::Center);
    count_lbl.set_width_chars(2);
    count_lbl.set_xalign(1.0);
    trailing_overlay.set_child(Some(&count_lbl));

    if has_unread || has_safe_done {
        let (icon_name, tooltip, as_done, quick_batches) = if has_unread {
            (
                "fc-check-symbolic",
                tr("Mark Group as Read"),
                false,
                unread_batches.clone(),
            )
        } else {
            (
                "fc-done-symbolic",
                tr("Mark Group as Done"),
                true,
                safe_done_batches.clone(),
            )
        };
        let quick_btn = gtk4::Button::builder()
            .icon_name(icon_name)
            .tooltip_text(tooltip)
            .focusable(false)
            .halign(gtk4::Align::End)
            .valign(gtk4::Align::Center)
            .build();
        quick_btn.add_css_class("flat");
        quick_btn.add_css_class("circular");
        quick_btn.add_css_class("fc-group-action");

        let ctrl = controller.clone();
        quick_btn.connect_clicked(move |_| {
            ctrl.mark_batch(quick_batches.clone(), as_done);
        });
        trailing_overlay.add_overlay(&quick_btn);
    }

    header_box.append(&trailing_overlay);

    // Right-click context menu for group bulk actions over strictly visible items.
    if has_unread || has_safe_done {
        let gesture = gtk4::GestureClick::new();
        gesture.set_button(3);
        let box_ref = header_box.clone();
        let ctrl = controller;
        gesture.connect_released(move |g, _n, x, y| {
            g.set_state(gtk4::EventSequenceState::Claimed);
            let pop = build_group_context_popover(
                unread_batches.clone(),
                safe_done_batches.clone(),
                ctrl.clone(),
            );
            present_context_popover(&box_ref, &pop, x, y);
        });
        header_box.add_controller(gesture);
    }

    header_box
}

/// Pill-free editorial 2-line notification row with deduplicated metadata, plain typographic
/// emergency signals (`Urgent`, `CI 5/6`), hover-reveal quick check, and right-click context popover.
fn build_notification_row_widget(
    notif: &Notification,
    group_by: GroupBy,
    controller: AppController,
) -> gtk4::Box {
    let now = Utc::now();
    let urgency = notif.effective_urgency();
    let caps = controller.capabilities_for(&notif.account_id);
    let can_quick_action = notif.unread || caps.done_semantics.is_safe_for_auto_done();

    let row_box = gtk4::Box::new(gtk4::Orientation::Horizontal, 10);
    row_box.add_css_class("fc-notif-row");
    if can_quick_action {
        row_box.add_css_class("fc-row-has-quick-action");
    }
    row_box.set_valign(gtk4::Align::Center);

    // Leading gutter: 6px unread dot (or invisible spacer) + 16px restrained subject icon
    let left_col = gtk4::Box::new(gtk4::Orientation::Horizontal, 6);
    left_col.set_valign(gtk4::Align::Start);
    left_col.set_margin_top(3);

    let dot = gtk4::Box::new(gtk4::Orientation::Horizontal, 0);
    dot.set_valign(gtk4::Align::Center);
    if notif.unread {
        dot.add_css_class("fc-unread-dot");
    } else {
        dot.add_css_class("fc-unread-dot-spacer");
    }
    left_col.append(&dot);

    let subj_icon = gtk4::Image::from_icon_name(icons::subject_icon(
        notif.subject.subject_type,
        notif.subject.state,
    ));
    subj_icon.set_pixel_size(16);
    if let Some(cls) = subject_icon_class(
        notif.subject.subject_type,
        notif.subject.state,
        notif.subject.checks.map(|c| c.status),
        urgency,
    ) {
        subj_icon.add_css_class(cls);
    } else {
        subj_icon.add_css_class("dimmed");
    }
    left_col.append(&subj_icon);
    row_box.append(&left_col);

    // Main content column: Line 1 (title + time/hover-check) + Line 2 (quiet metadata + plain signal)
    let center_col = gtk4::Box::new(gtk4::Orientation::Vertical, 3);
    center_col.set_hexpand(true);

    // Line 1: title + top-right timestamp / hover-reveal quick check overlay
    let top_row = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
    let title_lbl = gtk4::Label::new(Some(&notif.subject.title));
    title_lbl.set_xalign(0.0);
    title_lbl.set_hexpand(true);
    title_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
    title_lbl.set_lines(2);
    title_lbl.set_wrap(true);
    title_lbl.set_wrap_mode(gtk4::pango::WrapMode::WordChar);
    title_lbl.add_css_class(if notif.unread {
        "fc-title-unread"
    } else {
        "fc-title-read"
    });
    top_row.append(&title_lbl);

    let time_overlay = gtk4::Overlay::new();
    time_overlay.set_valign(gtk4::Align::Start);

    let time_lbl = gtk4::Label::new(Some(&i18n::format_compact_relative_time(
        notif.updated_at,
        now,
    )));
    time_lbl.add_css_class("dimmed");
    time_lbl.add_css_class("caption");
    time_lbl.add_css_class("numeric");
    time_lbl.add_css_class("fc-row-time");
    time_lbl.set_halign(gtk4::Align::End);
    time_lbl.set_valign(gtk4::Align::Center);
    time_overlay.set_child(Some(&time_lbl));

    if can_quick_action {
        let is_mark_read = notif.unread;
        let quick_btn = gtk4::Button::builder()
            .icon_name(if is_mark_read {
                "fc-check-symbolic"
            } else {
                "fc-done-symbolic"
            })
            .tooltip_text(if is_mark_read {
                i18n::mark_read_tooltip(caps.read_state_ownership)
            } else {
                i18n::done_action_label(caps.done_semantics).unwrap_or(tr("Mark as Done"))
            })
            .focusable(false)
            .halign(gtk4::Align::End)
            .valign(gtk4::Align::Center)
            .build();
        quick_btn.add_css_class("flat");
        quick_btn.add_css_class("circular");
        quick_btn.add_css_class("fc-row-quick-action");

        let ctrl = controller.clone();
        let aid = notif.account_id.clone();
        let nid = notif.id.clone();
        let semantics = caps.done_semantics;
        quick_btn.connect_clicked(move |_| {
            if is_mark_read {
                ctrl.mark_as_read(aid.clone(), vec![nid.clone()]);
            } else {
                let ok_msg = if semantics == DoneSemantics::LocalDismiss {
                    tr("Notification dismissed")
                } else {
                    tr("Marked as done")
                };
                ctrl.mark_as_done(aid.clone(), vec![nid.clone()], ok_msg);
            }
        });
        time_overlay.add_overlay(&quick_btn);
    }

    top_row.append(&time_overlay);
    center_col.append(&top_row);

    // Line 2: deduplicated metadata + plain typographic critical signal ONLY for Urgent or CI failure
    let meta_row = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
    meta_row.set_valign(gtk4::Align::Center);

    let meta_text = format_row_metadata(notif, group_by);
    let meta_lbl = gtk4::Label::new(Some(&meta_text));
    meta_lbl.add_css_class("dimmed");
    meta_lbl.add_css_class("caption");
    meta_lbl.set_xalign(0.0);
    meta_lbl.set_hexpand(true);
    meta_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
    meta_row.append(&meta_lbl);

    if let Some(signal_text) = pick_critical_signal(notif, urgency) {
        let sig_lbl = gtk4::Label::new(Some(&signal_text));
        sig_lbl.add_css_class("caption");
        sig_lbl.add_css_class("numeric");
        sig_lbl.add_css_class("fc-signal-error");
        sig_lbl.set_valign(gtk4::Align::Center);
        meta_row.append(&sig_lbl);
    }

    center_col.append(&meta_row);
    row_box.append(&center_col);

    // Native right-click context popover on the notification row.
    let gesture = gtk4::GestureClick::new();
    gesture.set_button(3);
    let box_ref = row_box.clone();
    let notif_owned = notif.clone();
    let ctrl = controller;
    gesture.connect_released(move |g, _n, x, y| {
        g.set_state(gtk4::EventSequenceState::Claimed);
        let pop = build_row_context_popover(
            &notif_owned,
            ctrl.clone(),
            box_ref.clone().upcast::<gtk4::Widget>(),
        );
        present_context_popover(&box_ref, &pop, x, y);
    });
    row_box.add_controller(gesture);

    row_box
}

/// Format Line-2 subtitle metadata, folding routine notification reasons (`Review requested`,
/// `Mentioned`, `Assigned`) directly into calm dimmed text while avoiding repository duplication.
fn format_row_metadata(notif: &Notification, group_by: GroupBy) -> String {
    let ident = notif.subject.identifier(&notif.forge);
    let routine_reason = match notif.reason {
        NotificationReason::ReviewRequested
        | NotificationReason::ApprovalRequested
        | NotificationReason::AttentionRequested
        | NotificationReason::Mention
        | NotificationReason::TeamMention
        | NotificationReason::Assign => Some(i18n::reason_label(notif.reason)),
        _ => None,
    };

    if group_by == GroupBy::Repository {
        let mut parts: Vec<String> = Vec::with_capacity(3);
        if let Some(id) = ident {
            parts.push(id);
        }
        if let Some(actor) = notif.effective_actor() {
            let formatted = format_actor_handle(&actor.login);
            if !formatted.is_empty() {
                parts.push(formatted);
            }
        }
        if let Some(reason) = routine_reason {
            parts.push(reason.to_string());
        }
        if !parts.is_empty() {
            return parts.join(" · ");
        }
        return i18n::forge_label(&notif.forge).to_string();
    }

    let container = clean_container_label(&notif.repository.full_name, Some(notif.repository.kind));
    let mut parts: Vec<String> = Vec::with_capacity(3);
    parts.push(container.to_string());
    if let Some(id) = ident {
        parts.push(id);
    }
    if let Some(reason) = routine_reason {
        parts.push(reason.to_string());
    }
    parts.join(" · ")
}

fn format_actor_handle(login: &str) -> String {
    let trimmed = login.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    if trimmed.contains(' ') || trimmed.starts_with('@') {
        trimmed.to_string()
    } else {
        format!("@{trimmed}")
    }
}

/// Emit a plain `--error-color` trailing text signal ONLY for genuine emergencies (`Urgent` or
/// failing CI checks). Zero pill capsules on inbox rows.
fn pick_critical_signal(notif: &Notification, urgency: Urgency) -> Option<String> {
    if urgency == Urgency::Urgent {
        return Some(i18n::urgency_label(Urgency::Urgent).to_string());
    }
    if let Some(checks) = notif.subject.checks
        && checks.failed > 0
    {
        return Some(format!("CI {}/{}", checks.passed, checks.total));
    }
    None
}

fn present_context_popover(
    anchor: &impl IsA<gtk4::Widget>,
    popover: &gtk4::Popover,
    x: f64,
    y: f64,
) {
    popover.set_parent(anchor);
    popover.set_has_arrow(false);
    popover.set_halign(gtk4::Align::Start);
    popover.set_pointing_to(Some(&gdk::Rectangle::new(x as i32, y as i32, 1, 1)));
    popover.connect_closed(|p| {
        p.unparent();
    });
    popover.popup();
}

fn build_group_context_popover(
    unread_batches: Vec<(AccountId, Vec<String>)>,
    safe_done_batches: Vec<(AccountId, Vec<String>)>,
    controller: AppController,
) -> gtk4::Popover {
    let popover = gtk4::Popover::new();
    let vbox = gtk4::Box::new(gtk4::Orientation::Vertical, 2);
    vbox.set_margin_top(6);
    vbox.set_margin_bottom(6);
    vbox.set_margin_start(6);
    vbox.set_margin_end(6);

    if !unread_batches.is_empty() {
        let btn = make_popover_action_button("fc-check-symbolic", tr("Mark Group as Read"));
        let ctrl = controller.clone();
        let pop = popover.clone();
        btn.connect_clicked(move |_| {
            pop.popdown();
            ctrl.mark_batch(unread_batches.clone(), false);
        });
        vbox.append(&btn);
    }

    if !safe_done_batches.is_empty() {
        let btn = make_popover_action_button("fc-done-symbolic", tr("Mark Group as Done"));
        let ctrl = controller;
        let pop = popover.clone();
        btn.connect_clicked(move |_| {
            pop.popdown();
            ctrl.mark_batch(safe_done_batches.clone(), true);
        });
        vbox.append(&btn);
    }

    popover.set_child(Some(&vbox));
    popover
}

fn build_row_context_popover(
    notif: &Notification,
    controller: AppController,
    anchor_widget: gtk4::Widget,
) -> gtk4::Popover {
    let popover = gtk4::Popover::new();
    let vbox = gtk4::Box::new(gtk4::Orientation::Vertical, 2);
    vbox.set_margin_top(6);
    vbox.set_margin_bottom(6);
    vbox.set_margin_start(6);
    vbox.set_margin_end(6);

    let caps = controller.capabilities_for(&notif.account_id);

    if notif.unread {
        let btn = make_popover_action_button("fc-check-symbolic", tr("Mark as Read"));
        btn.set_tooltip_text(Some(i18n::mark_read_tooltip(caps.read_state_ownership)));
        let ctrl = controller.clone();
        let aid = notif.account_id.clone();
        let nid = notif.id.clone();
        let pop = popover.clone();
        btn.connect_clicked(move |_| {
            pop.popdown();
            ctrl.mark_as_read(aid.clone(), vec![nid.clone()]);
        });
        vbox.append(&btn);
    }

    if let Some(done_label) = i18n::done_action_label(caps.done_semantics) {
        let is_destructive = caps.done_semantics == DoneSemantics::DeleteRemote;
        let icon = if is_destructive {
            "fc-trash-symbolic"
        } else {
            "fc-done-symbolic"
        };
        let label = if is_destructive {
            tr("Delete Message…")
        } else {
            done_label
        };
        let btn = make_popover_action_button_styled(icon, label, is_destructive);
        let ctrl = controller.clone();
        let aid = notif.account_id.clone();
        let nid = notif.id.clone();
        let title = notif.subject.title.clone();
        let semantics = caps.done_semantics;
        let pop = popover.clone();
        let anchor = anchor_widget.clone();
        btn.connect_clicked(move |_| {
            pop.popdown();
            if semantics == DoneSemantics::DeleteRemote {
                confirm_destructive_delete(&anchor, ctrl.clone(), aid.clone(), nid.clone(), &title);
            } else {
                let ok_msg = if semantics == DoneSemantics::LocalDismiss {
                    tr("Notification dismissed")
                } else {
                    tr("Marked as done")
                };
                ctrl.mark_as_done(aid.clone(), vec![nid.clone()], ok_msg);
            }
        });
        vbox.append(&btn);
    }

    if caps.remote_resolve {
        let btn = make_popover_action_button("fc-resolve-symbolic", tr("Resolve"));
        let ctrl = controller.clone();
        let aid = notif.account_id.clone();
        let nid = notif.id.clone();
        let pop = popover.clone();
        btn.connect_clicked(move |_| {
            pop.popdown();
            ctrl.resolve_notifications(aid.clone(), vec![nid.clone()]);
        });
        vbox.append(&btn);
    }

    vbox.append(&gtk4::Separator::new(gtk4::Orientation::Horizontal));

    let open_btn = make_popover_action_button("fc-external-symbolic", tr("Open in Browser"));
    {
        let ctrl = controller.clone();
        let aid = notif.account_id.clone();
        let nid = notif.id.clone();
        let pop = popover.clone();
        open_btn.connect_clicked(move |_| {
            pop.popdown();
            ctrl.open_notification(aid.clone(), nid.clone());
        });
    }
    vbox.append(&open_btn);

    let copy_btn = make_popover_action_button("fc-copy-symbolic", tr("Copy Link"));
    {
        let ctrl = controller.clone();
        let aid = notif.account_id.clone();
        let nid = notif.id.clone();
        let pop = popover.clone();
        let anchor = anchor_widget;
        copy_btn.connect_clicked(move |_| {
            pop.popdown();
            ctrl.copy_link(aid.clone(), nid.clone(), anchor.clone());
        });
    }
    vbox.append(&copy_btn);

    if caps.unsubscribe_thread {
        let unsub_btn = make_popover_action_button("fc-mute-symbolic", tr("Unsubscribe"));
        let ctrl = controller;
        let aid = notif.account_id.clone();
        let nid = notif.id.clone();
        let pop = popover.clone();
        unsub_btn.connect_clicked(move |_| {
            pop.popdown();
            ctrl.unsubscribe(aid.clone(), nid.clone());
        });
        vbox.append(&unsub_btn);
    }

    popover.set_child(Some(&vbox));
    popover
}

fn make_popover_action_button(icon_name: &str, label: &str) -> gtk4::Button {
    make_popover_action_button_styled(icon_name, label, false)
}

fn make_popover_action_button_styled(
    icon_name: &str,
    label: &str,
    destructive: bool,
) -> gtk4::Button {
    let (btn, lbl, icon) = make_popover_action_button_parts(icon_name, label);
    if destructive {
        icon.add_css_class("fc-icon-error");
        lbl.add_css_class("error");
        lbl.add_css_class("fc-icon-error");
    }
    btn
}

fn make_popover_action_button_with_label(
    icon_name: &str,
    label: &str,
) -> (gtk4::Button, gtk4::Label) {
    let (btn, lbl, _icon) = make_popover_action_button_parts(icon_name, label);
    (btn, lbl)
}

fn make_popover_action_button_parts(
    icon_name: &str,
    label: &str,
) -> (gtk4::Button, gtk4::Label, gtk4::Image) {
    let btn = gtk4::Button::new();
    btn.add_css_class("flat");
    btn.add_css_class("fc-popover-action");
    let hbox = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
    hbox.set_halign(gtk4::Align::Start);
    let icon = gtk4::Image::from_icon_name(icon_name);
    icon.set_pixel_size(15);
    hbox.append(&icon);
    let lbl = gtk4::Label::new(Some(label));
    lbl.set_xalign(0.0);
    hbox.append(&lbl);
    btn.set_child(Some(&hbox));
    (btn, lbl, icon)
}

fn format_account_group_title_from_accounts(
    title: &str,
    has_duplicate_title: bool,
    account_id: Option<&AccountId>,
    forge: Option<&ForgeKind>,
    accounts: &[Account],
) -> String {
    if !has_duplicate_title {
        return title.to_string();
    }
    let target_acct = account_id.and_then(|aid| accounts.iter().find(|a| &a.id == aid));
    let Some(acct) = target_acct else {
        return forge.map_or_else(
            || title.to_string(),
            |f| format!("{title} · {}", i18n::forge_label(f)),
        );
    };

    let same_forge_duplicate = accounts.iter().any(|other| {
        other.id != acct.id
            && other.forge == acct.forge
            && other
                .display_handle()
                .trim()
                .eq_ignore_ascii_case(title.trim())
    });
    if same_forge_duplicate {
        format!(
            "{title} · {} ({})",
            i18n::forge_label(&acct.forge),
            acct.display_hostname()
        )
    } else {
        format!("{title} · {}", i18n::forge_label(&acct.forge))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use forgecue::{AuthMethod, AuthenticatedUser, PlatformKind};

    fn make_acct(forge: ForgeKind, host: &str, login: &str, user_id: &str) -> Account {
        let id = AccountId::generate(&forge, host, user_id, AuthMethod::PersonalAccessToken);
        Account {
            id,
            forge,
            method: AuthMethod::PersonalAccessToken,
            platform: PlatformKind::GitHubCloud,
            hostname: host.to_string(),
            version: None,
            client_id: None,
            username: None,
            cli_identity: None,
            user: AuthenticatedUser {
                id: user_id.to_string(),
                login: login.to_string(),
                name: None,
                avatar_url: None,
            },
            scopes: Vec::new(),
            credential_generation: 1,
            position: 0,
            created_at: Utc::now(),
            last_refreshed_at: None,
            delivery_policy: None,
        }
    }

    #[test]
    fn account_group_titles_disambiguate_duplicates_without_stripping_handles() {
        let gh_cloud = make_acct(ForgeKind::GitHub, "github.com", "alice-dev", "1");
        let sentry = make_acct(ForgeKind::Sentry, "sentry.io", "alice-dev", "2");
        let gh_ghe = make_acct(ForgeKind::GitHub, "ghe.corp.com", "alice-dev", "3");
        let unique = make_acct(ForgeKind::Gotify, "gotify.local", "localhost/ops", "4");

        // Unique handles keep raw text verbatim (not stripped through clean_container_label).
        assert_eq!(
            format_account_group_title_from_accounts(
                "localhost/ops",
                false,
                Some(&unique.id),
                Some(&ForgeKind::Gotify),
                std::slice::from_ref(&unique)
            ),
            "localhost/ops"
        );

        // Duplicate across different providers disambiguates with provider name.
        let cross_forge = [gh_cloud.clone(), sentry.clone()];
        assert_eq!(
            format_account_group_title_from_accounts(
                "@alice-dev",
                true,
                Some(&gh_cloud.id),
                Some(&ForgeKind::GitHub),
                &cross_forge
            ),
            "@alice-dev · GitHub"
        );
        assert_eq!(
            format_account_group_title_from_accounts(
                "@alice-dev",
                true,
                Some(&sentry.id),
                Some(&ForgeKind::Sentry),
                &cross_forge
            ),
            "@alice-dev · Sentry"
        );

        // Duplicate within the same provider includes hostname as well.
        let same_forge = [gh_cloud.clone(), gh_ghe.clone()];
        assert_eq!(
            format_account_group_title_from_accounts(
                "@alice-dev",
                true,
                Some(&gh_ghe.id),
                Some(&ForgeKind::GitHub),
                &same_forge
            ),
            "@alice-dev · GitHub (ghe.corp.com)"
        );
    }
}
