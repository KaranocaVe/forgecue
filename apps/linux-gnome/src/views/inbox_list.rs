//! Inbox list pane (`adw::NavigationPage` + `adw::ToolbarView` + virtualized `gtk4::ListView`).
//!
//! Features:
//! - `adw::HeaderBar` with `adw::WindowTitle`, sidebar toggle button (visible when collapsed),
//!   Search toggle (`Ctrl+F`), Refresh (`Ctrl+R`), and View Options popover (Group By, Sort Order,
//!   Show Read, Mark All Read / Mark All Done).
//! - Collapsible `gtk4::SearchBar` + `gtk4::SearchEntry`.
//! - `adw::Banner` for offline, partial sync failures, SSO required, or configuration errors.
//! - `gtk4::Stack` switching cleanly between `adw::StatusPage` (loading/onboarding/empty) and a
//!   virtualized `gtk4::ListView` (`SignalListItemFactory`) with group headers + rich notification rows.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use chrono::Utc;
use forgecue::{DoneSemantics, GroupBy, InboxStatus, Notification, SortOrder, Urgency};
use gtk4::prelude::*;
use libadwaita as adw;
use libadwaita::prelude::*;

use crate::i18n::{self, tr};
use crate::icons;
use crate::model::{InboxRow, flatten_groups};
use crate::state::AppController;
use crate::views::{confirm_destructive_delete, make_pill, state_pill_class, subject_icon_class};

/// Inbox list view handle returned to the main window shell.
pub struct InboxListView {
    pub page: adw::NavigationPage,
    pub search_bar: gtk4::SearchBar,
    pub search_entry: gtk4::SearchEntry,
    refresh_fn: Rc<dyn Fn()>,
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
        let window_title = adw::WindowTitle::new(tr("All", "全部"), "");
        header.set_title_widget(Some(&window_title));

        // Sidebar toggle button: visible only when outer OverlaySplitView collapses (< 1000sp).
        let sidebar_btn = gtk4::ToggleButton::builder()
            .icon_name("fc-sidebar-symbolic")
            .tooltip_text(tr("Toggle Sidebar", "切换侧边栏"))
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
            .tooltip_text(tr("Search (Ctrl+F)", "搜索 (Ctrl+F)"))
            .build();
        header.pack_start(&search_btn);

        // View Options popover menu button.
        let options_popover = build_view_options_popover(controller.clone());
        let options_btn = gtk4::MenuButton::builder()
            .icon_name("fc-filter-symbolic")
            .tooltip_text(tr("View Options", "视图选项"))
            .popover(&options_popover)
            .build();
        header.pack_end(&options_btn);

        // Refresh button.
        let refresh_btn = gtk4::Button::builder()
            .icon_name("fc-refresh-symbolic")
            .tooltip_text(tr("Refresh (Ctrl+R)", "刷新 (Ctrl+R)"))
            .build();
        {
            let ctrl = controller.clone();
            refresh_btn.connect_clicked(move |_| ctrl.refresh(true));
        }
        header.pack_end(&refresh_btn);

        toolbar.add_top_bar(&header);

        // ---- Collapsible SearchBar ----
        let search_entry = gtk4::SearchEntry::builder()
            .hexpand(true)
            .placeholder_text(tr(
                "Search notifications, org:, repo:, source:…",
                "搜索通知，支持 org:、repo:、source:…",
            ))
            .build();
        let search_clamp = adw::Clamp::builder()
            .maximum_size(460)
            .child(&search_entry)
            .build();
        let search_bar = gtk4::SearchBar::builder()
            .child(&search_clamp)
            .show_close_button(true)
            .build();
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
        banner.set_revealed(false);
        let banner_opens_prefs = Rc::new(Cell::new(false));
        {
            let ctrl = controller.clone();
            let opens_prefs = Rc::clone(&banner_opens_prefs);
            let open_prefs_cb = Rc::clone(&on_open_preferences);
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
        let spinner = gtk4::Spinner::new();
        spinner.set_spinning(true);
        spinner.set_size_request(32, 32);
        let loading_lbl = gtk4::Label::new(Some(tr("Syncing notifications…", "正在同步通知…")));
        loading_lbl.add_css_class("dim-label");
        loading_box.append(&spinner);
        loading_box.append(&loading_lbl);
        stack.add_named(&loading_box, Some("loading"));

        // 2. Onboarding page (no accounts enrolled)
        let onboarding = adw::StatusPage::builder()
            .icon_name("io.forgecue.Gnome")
            .title(tr("Welcome to ForgeCue", "欢迎使用 ForgeCue"))
            .description(tr(
                "Connect GitHub, GitLab, Gitea, Linear, Sentry, Gotify, or Atom/RSS feeds to unify your developer inbox.",
                "连接 GitHub、GitLab、Gitea、Linear、Sentry、Gotify 或 Atom/RSS 订阅源，统一管理你的开发者通知。",
            ))
            .build();
        let onboard_btn = gtk4::Button::builder()
            .label(tr("Add Account", "添加账户"))
            .halign(gtk4::Align::Center)
            .build();
        onboard_btn.add_css_class("pill");
        onboard_btn.add_css_class("suggested-action");
        {
            let cb = Rc::clone(&on_add_account);
            onboard_btn.connect_clicked(move |_| cb());
        }
        onboarding.set_child(Some(&onboard_btn));
        stack.add_named(&onboarding, Some("onboarding"));

        // 3. Empty inbox / no matches page
        let empty_page = adw::StatusPage::builder()
            .icon_name("fc-inbox-symbolic")
            .title(tr("All Caught Up", "全部处理完毕"))
            .description(tr(
                "No notifications match the current view.",
                "当前视图下没有通知。",
            ))
            .build();
        let clear_search_btn = gtk4::Button::builder()
            .label(tr("Clear Search", "清除搜索"))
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

        // 4. Virtualized GtkListView backed by StringList + Vec<InboxRow>
        let rows_store: Rc<RefCell<Vec<InboxRow>>> = Rc::new(RefCell::new(Vec::new()));
        let string_model = gtk4::StringList::new(&[]);
        let selection = gtk4::SingleSelection::new(Some(string_model.clone()));
        selection.set_autoselect(false);
        selection.set_can_unselect(true);

        let factory = build_row_factory(controller.clone(), Rc::clone(&rows_store));
        let list_view = gtk4::ListView::new(Some(selection.clone()), Some(factory));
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
                if let Some(InboxRow::Item(notif)) = rows_ref.borrow().get(pos as usize) {
                    let key = notif.composite_key();
                    let navigate = inner.is_collapsed();
                    ctrl.select_notification(Some(key), navigate);
                    if navigate {
                        inner.set_show_content(true);
                    }
                }
            });
        }

        // Also allow clicking/activating the already-selected row on narrow viewports to push detail.
        {
            let ctrl = controller.clone();
            let rows_ref = Rc::clone(&rows_store);
            let inner = inner_split.clone();
            list_view.connect_activate(move |_lv, pos| {
                if let Some(InboxRow::Item(notif)) = rows_ref.borrow().get(pos as usize) {
                    let key = notif.composite_key();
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
            .title(tr("Inbox", "收件箱"))
            .tag("inbox")
            .child(&toolbar)
            .build();

        let refresh_fn: Rc<dyn Fn()> = {
            let ctrl = controller.clone();
            let wtitle = window_title.clone();
            let bnr = banner.clone();
            let bnr_prefs = Rc::clone(&banner_opens_prefs);
            let stk = stack.clone();
            let empty_p = empty_page.clone();
            let clear_btn = clear_search_btn.clone();
            let rows_ref = Rc::clone(&rows_store);
            let str_model = string_model.clone();
            let sel = selection.clone();
            let sync_flag = Rc::clone(&syncing_selection);
            let ref_btn = refresh_btn.clone();
            let nav_page = page.clone();

            Rc::new(move || {
                let snap = ctrl.snapshot();
                let prog = ctrl.progress();
                let ui = ctrl.ui_state();
                let groups = ctrl.query_groups();
                let rows = flatten_groups(groups);

                // Count visible items and unread items in current filtered view.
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

                // Update HeaderBar title & subtitle.
                let view_title = ctrl.active_view_title();
                wtitle.set_title(&view_title);
                nav_page.set_title(&view_title);

                let subtitle = if prog.in_progress && prog.total_accounts > 0 {
                    format!(
                        "{} {}/{}…",
                        tr("Syncing", "正在同步"),
                        prog.completed_accounts,
                        prog.total_accounts
                    )
                } else if !snap.is_online || snap.status == InboxStatus::Offline {
                    tr("Offline", "离线").to_string()
                } else if visible_total == 0 {
                    String::new()
                } else if visible_unread > 0 {
                    format!(
                        "{} {} · {} {}",
                        visible_unread,
                        tr("unread", "未读"),
                        visible_total,
                        tr("total", "总计")
                    )
                } else {
                    format!("{} {}", visible_total, tr("notifications", "条通知"))
                };
                wtitle.set_subtitle(&subtitle);
                ref_btn.set_sensitive(!prog.in_progress);

                // Update AdwBanner state.
                let any_sso = snap.account_notifications.iter().any(|b| b.sso_required);
                if !snap.config_status.valid || snap.config_status.newer_schema {
                    bnr.set_title(
                        snap.config_status
                            .error
                            .as_deref()
                            .unwrap_or(tr("Configuration error detected", "检测到配置文件错误")),
                    );
                    bnr.set_button_label(Some(tr("Preferences", "偏好设置")));
                    bnr_prefs.set(true);
                    bnr.set_revealed(true);
                } else if !snap.is_online || snap.status == InboxStatus::Offline {
                    bnr.set_title(tr(
                        "You are offline. Showing cached notifications.",
                        "当前处于离线状态，显示已缓存的通知。",
                    ));
                    bnr.set_button_label(Some(tr("Retry", "重试")));
                    bnr_prefs.set(false);
                    bnr.set_revealed(true);
                } else if any_sso {
                    bnr.set_title(tr(
                        "One or more accounts require SAML SSO authorization.",
                        "一个或多个账户需要完成 SAML SSO 授权。",
                    ));
                    bnr.set_button_label(Some(tr("Accounts", "查看账户")));
                    bnr_prefs.set(true);
                    bnr.set_revealed(true);
                } else if snap.failed_account_count > 0 {
                    bnr.set_title(&format!(
                        "{} {}",
                        snap.failed_account_count,
                        tr("account(s) failed to sync.", "个账户同步失败。")
                    ));
                    bnr.set_button_label(Some(tr("Retry", "重试")));
                    bnr_prefs.set(false);
                    bnr.set_revealed(true);
                } else if let Some(err) = &snap.global_error {
                    bnr.set_title(&err.message);
                    bnr.set_button_label(Some(tr("Retry", "重试")));
                    bnr_prefs.set(false);
                    bnr.set_revealed(true);
                } else {
                    bnr.set_revealed(false);
                }

                // Choose stack page.
                if snap.accounts.is_empty() {
                    stk.set_visible_child_name("onboarding");
                    rows_ref.borrow_mut().clear();
                    str_model.splice(0, str_model.n_items(), &[]);
                    return;
                }

                if visible_total == 0 {
                    if snap.status == InboxStatus::Loading || prog.in_progress {
                        stk.set_visible_child_name("loading");
                    } else {
                        let has_search = !ui.search_query.trim().is_empty();
                        if has_search {
                            empty_p.set_title(tr("No Matching Notifications", "未找到匹配通知"));
                            empty_p.set_description(Some(tr(
                                "Try a different search keyword or clear your filters.",
                                "请尝试更换搜索关键词或清除筛选条件。",
                            )));
                        } else {
                            empty_p.set_title(tr("All Caught Up", "全部处理完毕"));
                            empty_p.set_description(Some(tr(
                                "There are no notifications in this view.",
                                "当前视图中没有待处理通知。",
                            )));
                        }
                        clear_btn.set_visible(has_search);
                        stk.set_visible_child_name("empty");
                    }
                    rows_ref.borrow_mut().clear();
                    str_model.splice(0, str_model.n_items(), &[]);
                    return;
                }

                stk.set_visible_child_name("list");

                // Rebuild virtualized StringList tokens & restore selected row index.
                sync_flag.set(true);
                let mut selected_idx: Option<u32> = None;
                let tokens: Vec<String> = rows
                    .iter()
                    .enumerate()
                    .map(|(i, row)| match row {
                        InboxRow::GroupHeader(hdr) => format!("{i}:hdr:{}", hdr.key),
                        InboxRow::Item(n) => {
                            let ck = n.composite_key();
                            if ui.selected_key.as_deref() == Some(ck.as_str()) {
                                selected_idx = Some(i as u32);
                            }
                            format!("{i}:item:{ck}")
                        }
                    })
                    .collect();
                *rows_ref.borrow_mut() = rows;

                let str_refs: Vec<&str> = tokens.iter().map(String::as_str).collect();
                str_model.splice(0, str_model.n_items(), &str_refs);

                if let Some(pos) = selected_idx {
                    sel.set_selected(pos);
                } else {
                    sel.set_selected(gtk4::INVALID_LIST_POSITION);
                }
                sync_flag.set(false);
            })
        };

        Self {
            page,
            search_bar,
            search_entry,
            refresh_fn,
        }
    }

    pub fn refresh(&self) {
        (self.refresh_fn)();
    }

    pub fn activate_search(&self) {
        self.search_bar.set_search_mode(true);
        self.search_entry.grab_focus();
    }
}

fn build_view_options_popover(controller: AppController) -> gtk4::Popover {
    let popover = gtk4::Popover::new();
    let vbox = gtk4::Box::new(gtk4::Orientation::Vertical, 6);
    vbox.set_margin_top(10);
    vbox.set_margin_bottom(10);
    vbox.set_margin_start(10);
    vbox.set_margin_end(10);
    vbox.set_width_request(230);

    // Group By section
    let grp_title = gtk4::Label::new(Some(tr("Group By", "分组方式")));
    grp_title.set_xalign(0.0);
    grp_title.add_css_class("dim-label");
    grp_title.add_css_class("caption");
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
        btn.connect_toggled(move |b| {
            if b.is_active() {
                ctrl.set_group_by(mode);
                pop.popdown();
            }
        });
        vbox.append(&btn);
        group_btns.push((mode, btn));
    }

    vbox.append(&gtk4::Separator::new(gtk4::Orientation::Horizontal));

    // Sort Order section
    let sort_title = gtk4::Label::new(Some(tr("Sort Order", "排序方式")));
    sort_title.set_xalign(0.0);
    sort_title.add_css_class("dim-label");
    sort_title.add_css_class("caption");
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
        btn.connect_toggled(move |b| {
            if b.is_active() {
                ctrl.set_sort_order(order);
                pop.popdown();
            }
        });
        vbox.append(&btn);
        sort_btns.push((order, btn));
    }

    vbox.append(&gtk4::Separator::new(gtk4::Orientation::Horizontal));

    // Show Read toggle
    let show_read_btn = gtk4::CheckButton::with_label(tr("Show Read", "显示已读"));
    show_read_btn.set_active(controller.ui_state().show_read);
    {
        let ctrl = controller.clone();
        show_read_btn.connect_toggled(move |b| {
            ctrl.set_show_read(b.is_active());
        });
    }
    vbox.append(&show_read_btn);

    vbox.append(&gtk4::Separator::new(gtk4::Orientation::Horizontal));

    // Bulk inbox actions
    let mark_all_read = gtk4::Button::builder()
        .label(tr("Mark All Read", "全部标为已读"))
        .build();
    mark_all_read.add_css_class("flat");
    {
        let ctrl = controller.clone();
        let pop = popover.clone();
        mark_all_read.connect_clicked(move |_| {
            pop.popdown();
            ctrl.mark_all(false);
        });
    }
    vbox.append(&mark_all_read);

    let mark_all_done = gtk4::Button::builder()
        .label(tr("Mark All Done", "全部标为完成"))
        .build();
    mark_all_done.add_css_class("flat");
    {
        let ctrl = controller.clone();
        let pop = popover.clone();
        mark_all_done.connect_clicked(move |_| {
            pop.popdown();
            ctrl.mark_all(true);
        });
    }
    vbox.append(&mark_all_done);

    // Sync active radio buttons whenever popover opens.
    {
        let ctrl = controller.clone();
        popover.connect_show(move |_| {
            let active_group = ctrl.engine().config().get().ui.group_by;
            for (mode, btn) in &group_btns {
                if *mode == active_group && !btn.is_active() {
                    btn.set_active(true);
                }
            }
            let ui = ctrl.ui_state();
            for (order, btn) in &sort_btns {
                if *order == ui.sort_order && !btn.is_active() {
                    btn.set_active(true);
                }
            }
            if show_read_btn.is_active() != ui.show_read {
                show_read_btn.set_active(ui.show_read);
            }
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
        let root_stack = gtk4::Stack::new();
        root_stack.set_vhomogeneous(false);

        // Placeholder containers replaced cleanly in `bind`.
        let header_box = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
        let item_box = gtk4::Box::new(gtk4::Orientation::Horizontal, 10);
        root_stack.add_named(&header_box, Some("header"));
        root_stack.add_named(&item_box, Some("item"));

        list_item.set_child(Some(&root_stack));
    });

    factory.connect_bind(move |_factory, obj| {
        let Some(list_item) = obj.downcast_ref::<gtk4::ListItem>() else {
            return;
        };
        let Some(root_stack) = list_item.child().and_downcast::<gtk4::Stack>() else {
            return;
        };
        let pos = list_item.position() as usize;
        let row = rows_store.borrow().get(pos).cloned();
        let Some(row) = row else {
            return;
        };

        match row {
            InboxRow::GroupHeader(hdr) => {
                let crate::model::GroupHeaderData {
                    title,
                    subtitle,
                    account_id,
                    forge,
                    unread_count,
                    total_count,
                    is_first,
                    repo_full_name,
                    unread_by_account,
                    all_by_account,
                    ..
                } = *hdr;
                list_item.set_selectable(false);
                list_item.set_activatable(false);

                let Some(header_box) = root_stack
                    .child_by_name("header")
                    .and_downcast::<gtk4::Box>()
                else {
                    return;
                };
                clear_box(&header_box);
                header_box.set_css_classes(if is_first {
                    &["fc-group-header", "fc-group-header-first"]
                } else {
                    &["fc-group-header"]
                });
                header_box.set_valign(gtk4::Align::Center);

                if let Some(f) = &forge {
                    let icon = gtk4::Image::from_icon_name(icons::forge_icon(f));
                    icon.set_pixel_size(14);
                    icon.add_css_class("dim-label");
                    header_box.append(&icon);
                }

                let title_lbl = gtk4::Label::new(Some(&title));
                title_lbl.add_css_class("heading");
                title_lbl.set_xalign(0.0);
                title_lbl.set_hexpand(true);
                title_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
                header_box.append(&title_lbl);

                if let Some(sub) = subtitle {
                    let sub_lbl = gtk4::Label::new(Some(&sub));
                    sub_lbl.add_css_class("dim-label");
                    sub_lbl.add_css_class("caption");
                    header_box.append(&sub_lbl);
                }

                let count_text = if unread_count > 0 {
                    unread_count.to_string()
                } else {
                    total_count.to_string()
                };
                let count_badge = gtk4::Label::new(Some(&count_text));
                count_badge.add_css_class("numeric");
                count_badge.add_css_class("fc-count-pill");
                count_badge.set_valign(gtk4::Align::Center);
                header_box.append(&count_badge);

                // Group Mark Read action
                if unread_count > 0 {
                    let read_btn = gtk4::Button::builder()
                        .icon_name("fc-check-symbolic")
                        .tooltip_text(tr("Mark group as read", "将此分组标为已读"))
                        .build();
                    read_btn.add_css_class("flat");
                    read_btn.add_css_class("circular");
                    let ctrl = controller.clone();
                    let aid = account_id.clone();
                    let repo = repo_full_name.clone();
                    let batches = unread_by_account.clone();
                    read_btn.connect_clicked(move |_| {
                        if let (Some(a), Some(r)) = (&aid, &repo) {
                            ctrl.mark_repository(a.clone(), r.clone(), false);
                        } else {
                            ctrl.mark_batch(batches.clone(), false);
                        }
                    });
                    header_box.append(&read_btn);
                }

                // Group Done action (only for safe non-destructive semantics)
                let can_safe_done = match &account_id {
                    Some(aid) => controller
                        .capabilities_for(aid)
                        .done_semantics
                        .is_safe_for_auto_done(),
                    None => all_by_account.iter().any(|(aid, _)| {
                        controller
                            .capabilities_for(aid)
                            .done_semantics
                            .is_safe_for_auto_done()
                    }),
                };
                if can_safe_done && total_count > 0 {
                    let done_btn = gtk4::Button::builder()
                        .icon_name("fc-done-symbolic")
                        .tooltip_text(tr("Mark group as done", "将此分组标为完成"))
                        .build();
                    done_btn.add_css_class("flat");
                    done_btn.add_css_class("circular");
                    let ctrl = controller.clone();
                    let aid = account_id.clone();
                    let repo = repo_full_name.clone();
                    let safe_batches: Vec<_> = all_by_account
                        .into_iter()
                        .filter(|(a, _)| {
                            ctrl.capabilities_for(a)
                                .done_semantics
                                .is_safe_for_auto_done()
                        })
                        .collect();
                    done_btn.connect_clicked(move |_| {
                        if let (Some(a), Some(r)) = (&aid, &repo) {
                            ctrl.mark_repository(a.clone(), r.clone(), true);
                        } else {
                            ctrl.mark_batch(safe_batches.clone(), true);
                        }
                    });
                    header_box.append(&done_btn);
                }

                root_stack.set_visible_child_name("header");
            }
            InboxRow::Item(notif) => {
                list_item.set_selectable(true);
                list_item.set_activatable(true);

                let Some(item_box) = root_stack.child_by_name("item").and_downcast::<gtk4::Box>()
                else {
                    return;
                };
                clear_box(&item_box);
                item_box.set_css_classes(&["fc-notif-row"]);
                item_box.set_valign(gtk4::Align::Center);

                populate_notification_row(&item_box, &notif, controller.clone());
                root_stack.set_visible_child_name("item");
            }
        }
    });

    factory
}

fn populate_notification_row(row_box: &gtk4::Box, notif: &Notification, controller: AppController) {
    let now = Utc::now();
    let urgency = notif.effective_urgency();

    // Left column: unread accent dot + subject icon
    let left_col = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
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
        notif.subject.state,
        notif.subject.checks.map(|c| c.status),
        urgency,
    ) {
        subj_icon.add_css_class(cls);
    }
    left_col.append(&subj_icon);
    row_box.append(&left_col);

    // Center column: title + metadata + semantic pills
    let center_col = gtk4::Box::new(gtk4::Orientation::Vertical, 4);
    center_col.set_hexpand(true);

    // Top row: title + relative time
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

    let time_lbl = gtk4::Label::new(Some(&i18n::format_relative_time(notif.updated_at, now)));
    time_lbl.add_css_class("dim-label");
    time_lbl.add_css_class("caption");
    time_lbl.add_css_class("numeric");
    time_lbl.set_valign(gtk4::Align::Start);
    top_row.append(&time_lbl);
    center_col.append(&top_row);

    // Bottom metadata row: repo + identifier + pills
    let meta_row = gtk4::Box::new(gtk4::Orientation::Horizontal, 6);
    let mut meta_text = notif.repository.full_name.clone();
    if let Some(ident) = notif.subject.identifier(&notif.forge) {
        meta_text.push(' ');
        meta_text.push_str(&ident);
    }
    let repo_lbl = gtk4::Label::new(Some(&meta_text));
    repo_lbl.add_css_class("dim-label");
    repo_lbl.add_css_class("caption");
    repo_lbl.set_xalign(0.0);
    repo_lbl.set_hexpand(true);
    repo_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
    meta_row.append(&repo_lbl);

    // Compact urgency / CI / reason pill (at most 2 pills to keep rows airy and scannable).
    if matches!(urgency, Urgency::Urgent | Urgency::High) {
        let u_cls = if urgency == Urgency::Urgent {
            Some("fc-pill-error")
        } else {
            Some("fc-pill-warning")
        };
        meta_row.append(&make_pill(i18n::urgency_label(urgency), u_cls));
    } else if let Some(state) = notif.subject.state {
        meta_row.append(&make_pill(
            i18n::subject_state_label(state),
            state_pill_class(state),
        ));
    }

    if let Some(checks) = notif.subject.checks
        && checks.failed > 0
    {
        let ci_txt = format!("CI {}/{}", checks.passed, checks.total);
        meta_row.append(&make_pill(&ci_txt, Some("fc-pill-error")));
    } else {
        let reason_txt = i18n::reason_label(notif.reason);
        meta_row.append(&make_pill(reason_txt, None));
    }

    center_col.append(&meta_row);
    row_box.append(&center_col);

    // Right column: subtle row context menu popover button
    let row_menu_btn = gtk4::MenuButton::builder()
        .icon_name("fc-more-symbolic")
        .tooltip_text(tr("Notification Actions", "通知操作"))
        .valign(gtk4::Align::Center)
        .build();
    row_menu_btn.add_css_class("flat");
    row_menu_btn.add_css_class("circular");
    let ctx_popover = build_row_context_popover(notif, controller, row_menu_btn.clone().upcast());
    row_menu_btn.set_popover(Some(&ctx_popover));
    row_box.append(&row_menu_btn);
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
        let btn = make_popover_action_button("fc-check-symbolic", tr("Mark Read", "标为已读"));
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
        let icon = if caps.done_semantics == DoneSemantics::DeleteRemote {
            "fc-trash-symbolic"
        } else {
            "fc-done-symbolic"
        };
        let btn = make_popover_action_button(icon, done_label);
        if caps.done_semantics == DoneSemantics::DeleteRemote {
            btn.add_css_class("destructive-action");
        }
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
                    tr("Notification dismissed", "通知已忽略")
                } else {
                    tr("Marked as done", "已标为完成")
                };
                ctrl.mark_as_done(aid.clone(), vec![nid.clone()], ok_msg);
            }
        });
        vbox.append(&btn);
    }

    if caps.remote_resolve {
        let btn = make_popover_action_button("fc-resolve-symbolic", tr("Resolve", "解决"));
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

    let open_btn = make_popover_action_button(
        "fc-external-symbolic",
        tr("Open in Browser", "在浏览器中打开"),
    );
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

    let copy_btn = make_popover_action_button("fc-copy-symbolic", tr("Copy Link", "复制链接"));
    {
        let ctrl = controller.clone();
        let aid = notif.account_id.clone();
        let nid = notif.id.clone();
        let pop = popover.clone();
        let anchor = anchor_widget.clone();
        copy_btn.connect_clicked(move |_| {
            pop.popdown();
            ctrl.copy_link(aid.clone(), nid.clone(), anchor.clone());
        });
    }
    vbox.append(&copy_btn);

    if caps.unsubscribe_thread {
        let unsub_btn =
            make_popover_action_button("fc-mute-symbolic", tr("Unsubscribe", "取消订阅"));
        let ctrl = controller.clone();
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
    let btn = gtk4::Button::new();
    btn.add_css_class("flat");
    let hbox = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
    hbox.set_halign(gtk4::Align::Start);
    let icon = gtk4::Image::from_icon_name(icon_name);
    icon.set_pixel_size(15);
    hbox.append(&icon);
    hbox.append(&gtk4::Label::new(Some(label)));
    btn.set_child(Some(&hbox));
    btn
}

fn clear_box(container: &gtk4::Box) {
    while let Some(child) = container.first_child() {
        container.remove(&child);
    }
}
