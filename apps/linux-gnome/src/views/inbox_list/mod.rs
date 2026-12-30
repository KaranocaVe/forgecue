//! Inbox list pane (`adw::NavigationPage` + `adw::ToolbarView` + virtualized `gtk4::ListView`).
//!
//! Uses a typed `InboxItemObject` GObject model backed by `gio::ListStore` and two recycled widget
//! templates (`"header"` and `"item"` inside a non-homogeneous `gtk4::Stack`) wired once in
//! `connect_setup` and rebound strictly in-place in `connect_bind`.

mod actions;
mod header;
mod row;

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::ops::Range;
use std::rc::Rc;

use chrono::{DateTime, Utc};
use forgecue::{Account, EngineStateSnapshot, GroupBy, InboxStatus, Language, SyncProgress};
use gtk4::gio;
use gtk4::glib;
use gtk4::prelude::*;
use libadwaita as adw;
use libadwaita::prelude::*;

use crate::i18n::{self, tr};
use crate::model::{InboxItemObject, InboxRow, flatten_groups};
use crate::state::{AppController, UiRefreshBundle};

use self::header::{
    GroupHeaderTemplate, build_view_options_popover, format_account_group_title_from_accounts,
    format_inbox_subtitle, update_banner_state,
};
use self::row::NotificationRowTemplate;

type TemplateSlotMap = Rc<RefCell<HashMap<u64, Rc<RowTemplates>>>>;

struct RowTemplates {
    stack: gtk4::Stack,
    header: GroupHeaderTemplate,
    item: NotificationRowTemplate,
    bound_item: Rc<RefCell<Option<InboxItemObject>>>,
}

impl RowTemplates {
    fn new(controller: AppController) -> Self {
        let bound_item: Rc<RefCell<Option<InboxItemObject>>> = Rc::new(RefCell::new(None));
        let header = GroupHeaderTemplate::new(controller.clone(), Rc::clone(&bound_item));
        let item = NotificationRowTemplate::new(controller, Rc::clone(&bound_item));

        let stack = gtk4::Stack::new();
        stack.set_vhomogeneous(false);
        stack.set_hhomogeneous(false);
        stack.set_transition_type(gtk4::StackTransitionType::None);
        stack.add_named(&header.root, Some("header"));
        stack.add_named(&item.root, Some("item"));

        Self {
            stack,
            header,
            item,
            bound_item,
        }
    }

    fn bind_item(
        &self,
        list_item: Option<&gtk4::ListItem>,
        group_by: GroupBy,
        accounts: &[Account],
        now: DateTime<Utc>,
        controller: &AppController,
    ) {
        let Some(item_obj) = self.bound_item.borrow().clone() else {
            return;
        };
        item_obj.with_row(|row| match row {
            InboxRow::GroupHeader(hdr) => {
                if let Some(li) = list_item {
                    li.set_selectable(false);
                    li.set_activatable(false);
                    li.set_focusable(false);
                }
                self.header.bind(hdr, accounts, controller);
                self.stack.set_visible_child_name("header");
            }
            InboxRow::Item(notif) => {
                if let Some(li) = list_item {
                    li.set_selectable(true);
                    li.set_activatable(true);
                    li.set_focusable(true);
                }
                self.item.bind(notif, group_by, now, controller);
                self.stack.set_visible_child_name("item");
            }
        });
    }

    fn unbind(&self) {
        *self.bound_item.borrow_mut() = None;
        self.header.unbind();
        self.item.unbind();
    }
}

struct InboxChromeWidgets {
    wtitle: adw::WindowTitle,
    nav_page: adw::NavigationPage,
    banner: adw::Banner,
    banner_prefs_page: Rc<Cell<Option<&'static str>>>,
    sb_btn: gtk4::ToggleButton,
    srch_btn: gtk4::ToggleButton,
    srch_bar: gtk4::SearchBar,
    srch_entry: gtk4::SearchEntry,
    opt_btn: gtk4::MenuButton,
    ref_btn: gtk4::Button,
    ref_stk: gtk4::Stack,
}

struct InboxPages {
    stack: gtk4::Stack,
    load_lbl: gtk4::Label,
    onboard_page: adw::StatusPage,
    onboard_btn: gtk4::Button,
    empty_page: adw::StatusPage,
    clear_btn: gtk4::Button,
}

struct InboxListModelState {
    list_store: gio::ListStore,
    selection: gtk4::SingleSelection,
    selection_handler_id: glib::SignalHandlerId,
    active_group_by: Rc<Cell<GroupBy>>,
    active_accounts: Rc<RefCell<Vec<Account>>>,
    templates: TemplateSlotMap,
    vis_counts: Rc<Cell<(usize, usize)>>,
    row_keys: RefCell<Vec<String>>,
    row_fps: RefCell<Vec<u64>>,
}

impl InboxListModelState {
    fn with_blocked_selection(&self, f: impl FnOnce()) {
        self.selection.block_signal(&self.selection_handler_id);
        f();
        self.selection.unblock_signal(&self.selection_handler_id);
    }
}

struct InboxRefreshContext {
    ctrl: AppController,
    chrome: InboxChromeWidgets,
    pages: InboxPages,
    model: InboxListModelState,
    lang_cell: Cell<Language>,
}

pub(crate) type OpenPreferencesFn = Rc<dyn Fn(Option<&str>)>;

/// Inbox list view handle returned to the main window shell.
pub(crate) struct InboxListView {
    pub(crate) page: adw::NavigationPage,
    search_bar: gtk4::SearchBar,
    search_entry: gtk4::SearchEntry,
    inner_split: glib::WeakRef<adw::NavigationSplitView>,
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
        on_open_preferences: OpenPreferencesFn,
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
        let banner_prefs_page = Rc::new(Cell::new(None));
        let banner = build_status_banner(
            controller.clone(),
            Rc::clone(&banner_prefs_page),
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

        // ---- Virtualized GtkListView with gio::ListStore + Recycled Templates ----
        let list_model = build_list_model_state(&controller, inner_split, &stack);
        toolbar.set_content(Some(&stack));

        let page = adw::NavigationPage::builder()
            .title(tr("Inbox"))
            .tag("inbox")
            .child(&toolbar)
            .build();

        let refresh_progress_fn = build_progress_refresher(
            controller.clone(),
            window_title.clone(),
            refresh_btn.clone(),
            refresh_stack.clone(),
            stack.clone(),
            Rc::clone(&list_model.vis_counts),
        );

        let ctx = InboxRefreshContext {
            ctrl: controller,
            chrome: InboxChromeWidgets {
                wtitle: window_title,
                nav_page: page.clone(),
                banner,
                banner_prefs_page,
                sb_btn: sidebar_btn,
                srch_btn: search_btn.clone(),
                srch_bar: search_bar.clone(),
                srch_entry: search_entry.clone(),
                opt_btn: options_btn.clone(),
                ref_btn: refresh_btn,
                ref_stk: refresh_stack,
            },
            pages: InboxPages {
                stack,
                load_lbl: loading_lbl,
                onboard_page: onboarding,
                onboard_btn,
                empty_page,
                clear_btn: clear_search_btn,
            },
            model: list_model,
            lang_cell: Cell::new(i18n::current_language()),
        };

        let refresh_fn: Rc<dyn Fn(&UiRefreshBundle)> = Rc::new(move |bundle| {
            render_inbox_list(&ctx, bundle);
        });

        Self {
            page,
            search_bar,
            search_entry,
            inner_split: inner_split.downgrade(),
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
        if let Some(inner) = self.inner_split.upgrade()
            && inner.is_collapsed()
        {
            inner.set_show_content(false);
        }
        self.search_bar.set_search_mode(true);
        self.search_entry.grab_focus();
    }
}

fn build_list_model_state(
    controller: &AppController,
    inner_split: &adw::NavigationSplitView,
    stack: &gtk4::Stack,
) -> InboxListModelState {
    let active_group_by = Rc::new(Cell::new(controller.engine().config().get().ui.group_by));
    let active_accounts: Rc<RefCell<Vec<Account>>> =
        Rc::new(RefCell::new(controller.snapshot().accounts));
    let templates: TemplateSlotMap = Rc::new(RefCell::new(HashMap::new()));

    let list_store = gio::ListStore::new::<InboxItemObject>();
    let selection = gtk4::SingleSelection::new(Some(list_store.clone()));
    selection.set_autoselect(false);
    selection.set_can_unselect(true);

    let factory = build_row_factory(
        controller.clone(),
        Rc::clone(&active_group_by),
        Rc::clone(&active_accounts),
        Rc::clone(&templates),
    );
    let list_view = gtk4::ListView::new(Some(selection.clone()), Some(factory));
    list_view.add_css_class("navigation-sidebar");
    list_view.add_css_class("fc-inbox-list");
    list_view.set_single_click_activate(inner_split.is_collapsed());
    {
        let lv_weak = list_view.downgrade();
        inner_split.connect_collapsed_notify(move |split| {
            if let Some(lv) = lv_weak.upgrade() {
                lv.set_single_click_activate(split.is_collapsed());
            }
        });
    }

    let selection_handler_id =
        wire_list_selection(&selection, &list_view, controller.clone(), inner_split);

    let scrolled = gtk4::ScrolledWindow::builder()
        .hscrollbar_policy(gtk4::PolicyType::Never)
        .vexpand(true)
        .child(&list_view)
        .build();
    stack.add_named(&scrolled, Some("list"));

    InboxListModelState {
        list_store,
        selection,
        selection_handler_id,
        active_group_by,
        active_accounts,
        templates,
        vis_counts: Rc::new(Cell::new((0, 0))),
        row_keys: RefCell::new(Vec::new()),
        row_fps: RefCell::new(Vec::new()),
    }
}

fn sync_sidebar_toggle_visibility(
    split: &adw::OverlaySplitView,
    btn_weak: &glib::WeakRef<gtk4::ToggleButton>,
) {
    if let Some(btn) = btn_weak.upgrade() {
        btn.set_visible(split.is_collapsed() || !split.shows_sidebar());
    }
}

fn build_sidebar_toggle(outer_split: &adw::OverlaySplitView) -> gtk4::ToggleButton {
    let sidebar_btn = gtk4::ToggleButton::builder()
        .icon_name("fc-sidebar-symbolic")
        .tooltip_text(tr("Toggle Sidebar (F9)"))
        .visible(outer_split.is_collapsed() || !outer_split.shows_sidebar())
        .build();
    {
        let btn_weak = sidebar_btn.downgrade();
        outer_split.connect_collapsed_notify(move |split| {
            sync_sidebar_toggle_visibility(split, &btn_weak);
        });
    }
    {
        let btn_weak = sidebar_btn.downgrade();
        outer_split.connect_show_sidebar_notify(move |split| {
            sync_sidebar_toggle_visibility(split, &btn_weak);
        });
    }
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
    banner_prefs_page: Rc<Cell<Option<&'static str>>>,
    on_open_preferences: OpenPreferencesFn,
) -> adw::Banner {
    let banner = adw::Banner::new("");
    banner.set_use_markup(false);
    banner.set_revealed(false);
    banner.connect_button_clicked(move |_| {
        if let Some(page) = banner_prefs_page.get() {
            on_open_preferences(Some(page));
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
        let entry_weak = search_entry.downgrade();
        let sbar_weak = search_bar.downgrade();
        clear_search_btn.connect_clicked(move |_| {
            if let Some(entry) = entry_weak.upgrade() {
                entry.set_text("");
            }
            if let Some(sbar) = sbar_weak.upgrade() {
                sbar.set_search_mode(false);
            }
        });
    }
    empty_page.set_child(Some(&clear_search_btn));
    (empty_page, clear_search_btn)
}

fn wire_list_selection(
    selection: &gtk4::SingleSelection,
    list_view: &gtk4::ListView,
    controller: AppController,
    inner_split: &adw::NavigationSplitView,
) -> glib::SignalHandlerId {
    let handler_id = {
        let ctrl = controller.clone();
        selection.connect_selected_notify(move |sel| {
            let pos = sel.selected();
            if pos == gtk4::INVALID_LIST_POSITION {
                return;
            }
            let maybe_key = sel
                .item(pos)
                .and_downcast::<InboxItemObject>()
                .and_then(|item| item.notification_key());
            if let Some(key) = maybe_key {
                // Keep navigation strictly driven by `connect_activate` when collapsed so
                // keyboard Up/Down arrow browsing never hijacks focus into the detail pane.
                ctrl.select_notification(Some(key), false);
            }
        })
    };

    {
        let inner_weak = inner_split.downgrade();
        let sel_ref = selection.clone();
        list_view.connect_activate(move |_lv, pos| {
            let maybe_key = sel_ref
                .item(pos)
                .and_downcast::<InboxItemObject>()
                .and_then(|item| item.notification_key());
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

    handler_id
}

fn is_cold_initial_load(snap: &EngineStateSnapshot, prog: &SyncProgress, has_search: bool) -> bool {
    snap.last_sync_at.is_none()
        && !has_search
        && (snap.status == InboxStatus::Loading || prog.in_progress)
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
            let has_search = !ctrl.ui_state().search_query.trim().is_empty();
            if is_cold_initial_load(&snap, &prog, has_search) {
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
    ctx.chrome
        .sb_btn
        .set_tooltip_text(Some(tr("Toggle Sidebar (F9)")));
    ctx.chrome
        .srch_btn
        .set_tooltip_text(Some(tr("Search (Ctrl+F)")));
    ctx.chrome
        .opt_btn
        .set_tooltip_text(Some(tr("View Options")));
    ctx.chrome
        .ref_btn
        .set_tooltip_text(Some(tr("Refresh (Ctrl+R)")));
    ctx.chrome
        .srch_entry
        .set_placeholder_text(Some(tr("Search notifications, org:, repo:, source:")));
    ctx.pages.load_lbl.set_text(tr("Syncing notifications…"));
    ctx.pages.onboard_page.set_title(tr("Welcome to ForgeCue"));
    ctx.pages.onboard_page.set_description(Some(tr(
        "Connect GitHub, GitLab, Gitea, Linear, Sentry, Gotify, or Atom/RSS feeds to unify your developer inbox",
    )));
    ctx.pages.onboard_btn.set_label(tr("Add Account"));
    ctx.pages.clear_btn.set_label(tr("Clear Search"));
}

fn clear_list_model(ctx: &InboxRefreshContext) {
    if ctx.model.list_store.n_items() > 0 || !ctx.model.row_keys.borrow().is_empty() {
        ctx.model.with_blocked_selection(|| {
            ctx.model.row_keys.borrow_mut().clear();
            ctx.model.row_fps.borrow_mut().clear();
            ctx.model.list_store.remove_all();
            ctx.model
                .selection
                .set_selected(gtk4::INVALID_LIST_POSITION);
        });
    }
}

fn render_inbox_list(ctx: &InboxRefreshContext, bundle: &UiRefreshBundle) {
    let cur_lang = i18n::current_language();
    sync_localized_chrome(ctx, cur_lang);

    let snap = &bundle.snapshot;
    let prog = ctx.ctrl.progress();
    let ui = &bundle.ui;
    let has_accounts = !snap.accounts.is_empty();
    if ui.search_query.is_empty() && !ctx.chrome.srch_entry.text().is_empty() {
        ctx.chrome.srch_entry.set_text("");
    }

    ctx.chrome.srch_btn.set_sensitive(has_accounts);
    ctx.chrome.opt_btn.set_sensitive(has_accounts);
    ctx.chrome
        .ref_btn
        .set_sensitive(has_accounts && !prog.in_progress);
    ctx.chrome
        .ref_stk
        .set_visible_child_name(if prog.in_progress { "syncing" } else { "idle" });
    if !has_accounts && ctx.chrome.srch_bar.is_search_mode() {
        ctx.chrome.srch_bar.set_search_mode(false);
    }

    let rows = flatten_groups(&bundle.groups);
    let (visible_total, visible_unread) = count_visible_rows(&rows);
    ctx.model.vis_counts.set((visible_total, visible_unread));

    ctx.chrome.wtitle.set_title(&bundle.active_view_title);
    ctx.chrome.nav_page.set_title(&bundle.active_view_title);
    ctx.chrome
        .wtitle
        .set_subtitle(&format_inbox_subtitle(snap, &prog, visible_unread));
    update_banner_state(&ctx.chrome.banner, &ctx.chrome.banner_prefs_page, snap);

    if !has_accounts {
        ctx.pages.stack.set_visible_child_name("onboarding");
        clear_list_model(ctx);
        return;
    }

    if visible_total == 0 {
        show_empty_or_loading_state(ctx, snap, &prog, ui);
        clear_list_model(ctx);
        return;
    }

    ctx.pages.stack.set_visible_child_name("list");
    reconcile_list_store(ctx, bundle, rows, cur_lang);
}

fn reconcile_list_store(
    ctx: &InboxRefreshContext,
    bundle: &UiRefreshBundle,
    rows: Vec<InboxRow>,
    cur_lang: Language,
) {
    let snap = &bundle.snapshot;
    let group_by = bundle.config.ui.group_by;
    ctx.model.active_group_by.set(group_by);
    ctx.model
        .active_accounts
        .borrow_mut()
        .clone_from(&snap.accounts);

    let now = Utc::now();
    let mut selected_idx: Option<u32> = None;
    let mut next_keys: Vec<String> = Vec::with_capacity(rows.len());
    let mut next_fps: Vec<u64> = Vec::with_capacity(rows.len());

    for (i, row) in rows.iter().enumerate() {
        if let InboxRow::Item(n) = row
            && bundle.ui.selected_key.as_deref() == Some(n.composite_key().as_str())
        {
            selected_idx = Some(i as u32);
        }
        next_keys.push(row.structural_key());
        next_fps.push(compute_row_fingerprint(
            row,
            group_by,
            cur_lang,
            now,
            &snap.accounts,
            &ctx.ctrl,
        ));
    }

    let old_keys = ctx.model.row_keys.borrow().clone();
    let old_fps = ctx.model.row_fps.borrow().clone();
    let model_len = ctx.model.list_store.n_items() as usize;

    if old_fps != next_fps || old_keys != next_keys || model_len != rows.len() {
        if old_keys == next_keys && model_len == rows.len() {
            apply_in_place_updates(ctx, rows, &old_fps, next_fps, group_by, &snap.accounts, now);
        } else {
            apply_minimal_splices(ctx, rows, &old_fps, next_keys, next_fps, model_len);
        }
    }

    let target_pos = selected_idx.unwrap_or(gtk4::INVALID_LIST_POSITION);
    if ctx.model.selection.selected() != target_pos {
        ctx.model.with_blocked_selection(|| {
            ctx.model.selection.set_selected(target_pos);
        });
    }
}

fn apply_in_place_updates(
    ctx: &InboxRefreshContext,
    rows: Vec<InboxRow>,
    old_fps: &[u64],
    next_fps: Vec<u64>,
    group_by: GroupBy,
    accounts: &[Account],
    now: DateTime<Utc>,
) {
    for (idx, row) in rows.into_iter().enumerate() {
        if old_fps.get(idx) != next_fps.get(idx)
            && let Some(item_obj) = ctx
                .model
                .list_store
                .item(idx as u32)
                .and_downcast::<InboxItemObject>()
        {
            item_obj.set_row(row);
        }
    }
    *ctx.model.row_fps.borrow_mut() = next_fps;

    let active_templates: Vec<Rc<RowTemplates>> =
        ctx.model.templates.borrow().values().cloned().collect();
    for tpl in active_templates {
        tpl.bind_item(None, group_by, accounts, now, &ctx.ctrl);
    }
}

fn apply_minimal_splices(
    ctx: &InboxRefreshContext,
    rows: Vec<InboxRow>,
    old_fps: &[u64],
    next_keys: Vec<String>,
    next_fps: Vec<u64>,
    model_len: usize,
) {
    let splices =
        (model_len == old_fps.len()).then(|| compute_minimal_splice_ranges(old_fps, &next_fps));
    *ctx.model.row_keys.borrow_mut() = next_keys;
    *ctx.model.row_fps.borrow_mut() = next_fps;

    let mut row_slots: Vec<Option<InboxRow>> = rows.into_iter().map(Some).collect();
    ctx.model.with_blocked_selection(|| {
        if let Some(ranges) = splices {
            for (pos, n_rem, add_range) in ranges {
                let additions: Vec<InboxItemObject> = add_range
                    .filter_map(|i| row_slots.get_mut(i).and_then(Option::take))
                    .map(InboxItemObject::new)
                    .collect();
                ctx.model
                    .list_store
                    .splice(pos as u32, n_rem as u32, &additions);
            }
        } else {
            let additions: Vec<InboxItemObject> = row_slots
                .into_iter()
                .flatten()
                .map(InboxItemObject::new)
                .collect();
            ctx.model
                .list_store
                .splice(0, ctx.model.list_store.n_items(), &additions);
        }
    });
}

/// Compute minimal `(position, n_removals, addition_range)` splice operations transforming
/// `old_fps` into `new_fps` so unchanged rows remain bound without tearing down focus/popovers.
fn compute_minimal_splice_ranges(
    old_fps: &[u64],
    new_fps: &[u64],
) -> Vec<(usize, usize, Range<usize>)> {
    if old_fps == new_fps {
        return Vec::new();
    }
    if old_fps.len() == new_fps.len() {
        let mut ranges = Vec::new();
        let mut idx = 0;
        while idx < old_fps.len() {
            if old_fps[idx] == new_fps[idx] {
                idx += 1;
                continue;
            }
            let start = idx;
            while idx < old_fps.len() && old_fps[idx] != new_fps[idx] {
                idx += 1;
            }
            ranges.push((start, idx - start, start..idx));
        }
        return ranges;
    }

    let old_len = old_fps.len();
    let new_len = new_fps.len();
    let mut prefix = 0;
    while prefix < old_len && prefix < new_len && old_fps[prefix] == new_fps[prefix] {
        prefix += 1;
    }
    let mut suffix = 0;
    while suffix < (old_len - prefix)
        && suffix < (new_len - prefix)
        && old_fps[old_len - 1 - suffix] == new_fps[new_len - 1 - suffix]
    {
        suffix += 1;
    }
    vec![(
        prefix,
        old_len - prefix - suffix,
        prefix..(new_len - suffix),
    )]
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
    snap: &EngineStateSnapshot,
    prog: &SyncProgress,
    ui: &crate::state::UiState,
) {
    let has_search = !ui.search_query.trim().is_empty();
    if has_search {
        ctx.pages
            .empty_page
            .set_title(tr("No Matching Notifications"));
        ctx.pages.empty_page.set_description(Some(tr(
            "Try a different search keyword or clear your filters",
        )));
    } else {
        ctx.pages.empty_page.set_title(tr("All Caught Up"));
        ctx.pages
            .empty_page
            .set_description(Some(tr("There are no notifications in this view")));
    }
    ctx.pages.clear_btn.set_visible(has_search);

    if is_cold_initial_load(snap, prog, has_search) {
        ctx.pages.stack.set_visible_child_name("loading");
    } else {
        ctx.pages.stack.set_visible_child_name("empty");
    }
}

fn compute_row_fingerprint(
    row: &InboxRow,
    group_by: GroupBy,
    lang: Language,
    now: DateTime<Utc>,
    accounts: &[Account],
    controller: &AppController,
) -> u64 {
    let mut h = DefaultHasher::new();
    lang.hash(&mut h);
    group_by.hash(&mut h);
    match row {
        InboxRow::GroupHeader(hdr) => {
            hash_group_header(hdr, accounts, controller, &mut h);
        }
        InboxRow::Item(notif) => {
            hash_notification_row(notif, now, controller, &mut h);
        }
    }
    h.finish()
}

fn hash_group_header(
    hdr: &crate::model::GroupHeaderData,
    accounts: &[Account],
    controller: &AppController,
    h: &mut DefaultHasher,
) {
    0u8.hash(h);
    hdr.key.hash(h);
    hdr.title.hash(h);
    hdr.container_display_name.hash(h);
    hdr.has_duplicate_title.hash(h);
    if hdr.group_by == GroupBy::Account {
        format_account_group_title_from_accounts(
            &hdr.title,
            hdr.has_duplicate_title,
            hdr.account_id.as_ref(),
            hdr.forge.as_ref(),
            accounts,
        )
        .hash(h);
    } else if matches!(
        hdr.group_by,
        GroupBy::Date | GroupBy::Urgency | GroupBy::SourceCategory
    ) {
        i18n::group_header_title(hdr.group_by, &hdr.key, &hdr.title, hdr.source_category).hash(h);
    }
    hdr.forge.hash(h);
    hdr.source_category.hash(h);
    hdr.container_kind.hash(h);
    hdr.unread_count.hash(h);
    hdr.total_count.hash(h);
    hdr.is_first.hash(h);
    for (aid, ids) in &hdr.unread_by_account {
        aid.as_str().hash(h);
        ids.hash(h);
    }
    for (aid, ids) in &hdr.all_by_account {
        aid.as_str().hash(h);
        ids.hash(h);
        controller
            .capabilities_for(aid)
            .is_safe_for_auto_done()
            .hash(h);
    }
}

fn hash_notification_row(
    notif: &forgecue::Notification,
    now: DateTime<Utc>,
    controller: &AppController,
    h: &mut DefaultHasher,
) {
    1u8.hash(h);
    let composite_key = notif.composite_key();
    composite_key.hash(h);
    notif.unread.hash(h);
    controller.is_in_flight(&composite_key).hash(h);
    notif.subject.title.hash(h);
    notif.subject.number.hash(h);
    notif.subject.identifier(&notif.forge).hash(h);
    notif.subject.subject_type.hash(h);
    notif.subject.state.hash(h);
    notif
        .effective_urgency_with_providers(controller.providers_map())
        .hash(h);
    notif.reason.hash(h);
    if let Some(actor) = notif.effective_actor() {
        actor.login.hash(h);
    }
    if let Some(checks) = notif.subject.checks {
        checks.status.hash(h);
        checks.passed.hash(h);
        checks.failed.hash(h);
        checks.total.hash(h);
    }
    notif.repository.full_name.hash(h);
    notif.repository.kind.hash(h);
    i18n::format_compact_relative_time(notif.updated_at, now).hash(h);
    let caps = controller.capabilities_for(&notif.account_id);
    caps.done_semantics.hash(h);
    caps.read_state_ownership.hash(h);
}

fn slot_id_from_list_item(list_item: &gtk4::ListItem) -> Option<u64> {
    let stack = list_item.child().and_downcast::<gtk4::Stack>()?;
    stack.widget_name().parse::<u64>().ok()
}

/// Build the `SignalListItemFactory` creating recycled `header` + `item` templates once in
/// `connect_setup` and rebinding strictly in-place during `connect_bind`.
fn build_row_factory(
    controller: AppController,
    active_group_by: Rc<Cell<GroupBy>>,
    active_accounts: Rc<RefCell<Vec<Account>>>,
    templates: TemplateSlotMap,
) -> gtk4::SignalListItemFactory {
    let factory = gtk4::SignalListItemFactory::new();
    let next_slot_id = Rc::new(Cell::new(1u64));

    {
        let ctrl_setup = controller.clone();
        let map_setup = Rc::clone(&templates);
        let id_counter = Rc::clone(&next_slot_id);
        factory.connect_setup(move |_factory, obj| {
            let Some(list_item) = obj.downcast_ref::<gtk4::ListItem>() else {
                return;
            };
            let slot_id = id_counter.get();
            id_counter.set(slot_id.wrapping_add(1));

            let tpl = Rc::new(RowTemplates::new(ctrl_setup.clone()));
            tpl.stack.set_widget_name(&slot_id.to_string());
            list_item.set_child(Some(&tpl.stack));
            map_setup.borrow_mut().insert(slot_id, tpl);
        });
    }

    {
        let map_bind = Rc::clone(&templates);
        factory.connect_bind(move |_factory, obj| {
            let Some(list_item) = obj.downcast_ref::<gtk4::ListItem>() else {
                return;
            };
            let Some(slot_id) = slot_id_from_list_item(list_item) else {
                return;
            };
            let Some(tpl) = map_bind.borrow().get(&slot_id).cloned() else {
                return;
            };
            let Some(item_obj) = list_item.item().and_downcast::<InboxItemObject>() else {
                tpl.unbind();
                return;
            };

            *tpl.bound_item.borrow_mut() = Some(item_obj);
            let accounts = active_accounts.borrow();
            tpl.bind_item(
                Some(list_item),
                active_group_by.get(),
                &accounts,
                Utc::now(),
                &controller,
            );
        });
    }

    {
        let map_unbind = Rc::clone(&templates);
        factory.connect_unbind(move |_factory, obj| {
            if let Some(list_item) = obj.downcast_ref::<gtk4::ListItem>()
                && let Some(slot_id) = slot_id_from_list_item(list_item)
                && let Some(tpl) = map_unbind.borrow().get(&slot_id).cloned()
            {
                tpl.unbind();
            }
        });
    }

    {
        let map_teardown = templates;
        factory.connect_teardown(move |_factory, obj| {
            if let Some(list_item) = obj.downcast_ref::<gtk4::ListItem>() {
                if let Some(slot_id) = slot_id_from_list_item(list_item)
                    && let Some(tpl) = map_teardown.borrow_mut().remove(&slot_id)
                {
                    tpl.unbind();
                }
                list_item.set_child(gtk4::Widget::NONE);
            }
        });
    }

    factory
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn minimal_splice_ranges_update_only_changed_indices_or_middle_span() {
        assert_eq!(
            compute_minimal_splice_ranges(&[1, 2, 3], &[1, 2, 3]),
            Vec::new()
        );

        // Equal length: disjoint single-item updates preserve untouched rows in between.
        assert_eq!(
            compute_minimal_splice_ranges(&[1, 2, 3, 4, 5], &[1, 20, 3, 40, 5]),
            vec![(1, 1, 1..2), (3, 1, 3..4)]
        );

        // Unequal length: preserves matching prefix and suffix.
        assert_eq!(
            compute_minimal_splice_ranges(&[1, 2, 3, 4], &[1, 20, 21, 4]),
            vec![(1, 2, 1..3)]
        );
        assert_eq!(
            compute_minimal_splice_ranges(&[1, 2, 3], &[1, 9, 2, 3]),
            vec![(1, 0, 1..2)]
        );
    }
}
