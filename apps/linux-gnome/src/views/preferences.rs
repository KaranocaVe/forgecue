//! Canonical GNOME 48 `adw::PreferencesDialog` (`640×620`, `search-enabled = true`) with 4 short tabs:
//! 1. `General` (Appearance, Inbox, Desktop Notifications, Synchronization)
//! 2. `Filters` (Visibility, Include/Exclude search tokens validated via `SearchToken::parse`)
//! 3. `Accounts` (Activatable rows with bespoke provider icons pushing native `AdwNavigationPage`
//!    subpages via `dialog.push_subpage(...)` + bottom `AdwButtonRow("Add Account…")`)
//! 4. `Advanced` (`.property` config diagnostics, Gitify import, 3-level reset with destructive
//!    `AdwButtonRow("Reset Everything…")` & `AdwAlertDialog`)

use std::rc::Rc;

use forgecue::{
    Account, AccountDeliveryPolicy, AuthMethod, ForgeCueConfig, GroupBy, Language, OpenPreference,
    SearchToken, SortOrder, Theme, Urgency,
};
use gtk4::gio;
use gtk4::glib;
use gtk4::prelude::*;
use libadwaita as adw;
use libadwaita::prelude::*;

use crate::i18n::{self, tr};
use crate::icons;
use crate::runtime;
use crate::state::AppController;
use crate::style;
use crate::views::make_tag;

/// Construct a canonical `640×648` `adw::PreferencesDialog` ready to present on the main window.
pub fn build_preferences_dialog(
    controller: AppController,
    on_open_add_account: Rc<dyn Fn()>,
) -> adw::PreferencesDialog {
    let dialog = adw::PreferencesDialog::builder()
        .title(tr("Preferences", "偏好设置"))
        .content_width(640)
        .content_height(648)
        .search_enabled(true)
        .build();

    dialog.add(&build_general_page(controller.clone()));
    dialog.add(&build_filters_page(controller.clone(), dialog.clone()));
    dialog.add(&build_accounts_page(
        controller.clone(),
        dialog.clone(),
        on_open_add_account,
    ));
    dialog.add(&build_advanced_page(controller, dialog.clone()));

    dialog
}

fn build_general_page(controller: AppController) -> adw::PreferencesPage {
    let page = adw::PreferencesPage::builder()
        .title(tr("General", "常规"))
        .icon_name("fc-settings-symbolic")
        .build();

    let cfg = controller.engine().config().get();

    // ---- Appearance group ----
    let appearance = adw::PreferencesGroup::builder()
        .title(tr("Appearance", "外观"))
        .build();

    let theme_items = gtk4::StringList::new(&[
        i18n::theme_label(Theme::System),
        i18n::theme_label(Theme::Light),
        i18n::theme_label(Theme::Dark),
    ]);
    let theme_row = adw::ComboRow::builder()
        .title(tr("Theme", "主题"))
        .subtitle(tr(
            "Choose Light, Dark, or follow GNOME system preference",
            "选择浅色、深色或跟随 GNOME 系统主题",
        ))
        .model(&theme_items)
        .selected(match cfg.ui.theme {
            Theme::Light | Theme::LightColorblind | Theme::LightTritanopia => 1,
            Theme::Dark | Theme::DarkColorblind | Theme::DarkTritanopia | Theme::DarkDimmed => 2,
            _ => 0,
        })
        .build();
    {
        let ctrl = controller.clone();
        theme_row.connect_selected_notify(move |row| {
            let next = match row.selected() {
                1 => Theme::Light,
                2 => Theme::Dark,
                _ => Theme::System,
            };
            if ctrl.engine().config().modify(|c| c.ui.theme = next).is_ok() {
                style::apply_theme(next);
                ctrl.notify_listeners();
            }
        });
    }
    appearance.add(&theme_row);

    let lang_items =
        gtk4::StringList::new(&[tr("System Default", "跟随系统语言"), "English", "简体中文"]);
    let lang_row = adw::ComboRow::builder()
        .title(tr("Language", "语言"))
        .subtitle(tr(
            "Interface localization for labels and dialogs",
            "界面与对话框的显示语言",
        ))
        .model(&lang_items)
        .selected(match cfg.ui.language {
            None => 0,
            Some(Language::En) => 1,
            Some(Language::ZhHans) => 2,
            _ => 0,
        })
        .build();
    {
        let ctrl = controller.clone();
        lang_row.connect_selected_notify(move |row| {
            let next = match row.selected() {
                1 => Some(Language::En),
                2 => Some(Language::ZhHans),
                _ => None,
            };
            if ctrl
                .engine()
                .config()
                .modify(|c| c.ui.language = next)
                .is_ok()
            {
                i18n::set_language(next);
                ctrl.notify_listeners();
            }
        });
    }
    appearance.add(&lang_row);
    page.add(&appearance);

    // ---- Inbox group ----
    let inbox_group = adw::PreferencesGroup::builder()
        .title(tr("Inbox", "收件箱"))
        .build();

    let group_modes = [
        GroupBy::Repository,
        GroupBy::Date,
        GroupBy::Account,
        GroupBy::SourceCategory,
        GroupBy::Urgency,
    ];
    let group_labels: Vec<&str> = group_modes
        .iter()
        .map(|g| i18n::group_by_label(*g))
        .collect();
    let group_model = gtk4::StringList::new(&group_labels);
    let group_selected = group_modes
        .iter()
        .position(|g| *g == cfg.ui.group_by)
        .unwrap_or(0) as u32;
    let group_row = adw::ComboRow::builder()
        .title(tr("Group Notifications By", "通知分组方式"))
        .model(&group_model)
        .selected(group_selected)
        .build();
    {
        let ctrl = controller.clone();
        group_row.connect_selected_notify(move |row| {
            if let Some(&mode) = group_modes.get(row.selected() as usize) {
                ctrl.set_group_by(mode);
            }
        });
    }
    inbox_group.add(&group_row);

    let sort_modes = [
        SortOrder::Stabilized,
        SortOrder::UpdatedDesc,
        SortOrder::UpdatedAsc,
        SortOrder::UrgencyThenUpdated,
    ];
    let sort_labels: Vec<&str> = sort_modes
        .iter()
        .map(|s| i18n::sort_order_label(*s))
        .collect();
    let sort_model = gtk4::StringList::new(&sort_labels);
    let sort_selected = sort_modes
        .iter()
        .position(|s| *s == controller.ui_state().sort_order)
        .unwrap_or(0) as u32;
    let sort_row = adw::ComboRow::builder()
        .title(tr("Sort Order", "排序顺序"))
        .model(&sort_model)
        .selected(sort_selected)
        .build();
    {
        let ctrl = controller.clone();
        sort_row.connect_selected_notify(move |row| {
            if let Some(&order) = sort_modes.get(row.selected() as usize) {
                ctrl.set_sort_order(order);
            }
        });
    }
    inbox_group.add(&sort_row);

    let done_on_open = adw::SwitchRow::builder()
        .title(tr("Mark as Done on Open", "打开时标为完成"))
        .subtitle(tr(
            "Archives non-destructive notifications automatically when opened",
            "在浏览器打开支持归档的通知时自动标为完成",
        ))
        .active(cfg.settings.mark_as_done_on_open)
        .build();
    {
        let ctrl = controller.clone();
        done_on_open.connect_active_notify(move |row| {
            let active = row.is_active();
            let _ = ctrl
                .engine()
                .config()
                .modify(|c| c.settings.mark_as_done_on_open = active);
        });
    }
    inbox_group.add(&done_on_open);

    let detailed_row = adw::SwitchRow::builder()
        .title(tr("Detailed Enrichment", "富信息详情抓取"))
        .subtitle(tr(
            "Fetch CI checks, reviewers, labels, and reactions via GraphQL",
            "通过 GraphQL 获取 CI 检查、评审人、标签与表态信息",
        ))
        .active(cfg.settings.detailed_notifications)
        .build();
    {
        let ctrl = controller.clone();
        detailed_row.connect_active_notify(move |row| {
            let active = row.is_active();
            let _ = ctrl
                .engine()
                .config()
                .modify(|c| c.settings.detailed_notifications = active);
        });
    }
    inbox_group.add(&detailed_row);

    let participating_row = adw::SwitchRow::builder()
        .title(tr("Participating Only", "仅同步参与的会话"))
        .subtitle(tr(
            "Focus on threads you directly participate in where supported",
            "在支持的平台上仅显示你直接参与的通知",
        ))
        .active(cfg.settings.participating)
        .build();
    {
        let ctrl = controller.clone();
        participating_row.connect_active_notify(move |row| {
            let active = row.is_active();
            let _ = ctrl
                .engine()
                .config()
                .modify(|c| c.settings.participating = active);
        });
    }
    inbox_group.add(&participating_row);
    page.add(&inbox_group);

    // ---- Desktop Notifications group (indexed directly by Preferences Search!) ----
    let alerts_group = adw::PreferencesGroup::builder()
        .title(tr("Desktop Notifications", "桌面通知"))
        .description(tr(
            "Delivered through GNOME desktop notifications with quick actions",
            "通过 GNOME 系统通知发送，并支持快捷操作",
        ))
        .build();

    let os_alerts = adw::SwitchRow::builder()
        .title(tr("Show Desktop Notifications", "显示系统通知"))
        .subtitle(tr(
            "Alert when new unread items arrive matching active filters",
            "收到符合筛选条件的新未读通知时弹出系统提醒",
        ))
        .active(cfg.platform.show_notifications)
        .build();
    {
        let ctrl = controller.clone();
        os_alerts.connect_active_notify(move |row| {
            let active = row.is_active();
            let _ = ctrl
                .engine()
                .config()
                .modify(|c| c.platform.show_notifications = active);
        });
    }
    alerts_group.add(&os_alerts);

    let play_sound = adw::SwitchRow::builder()
        .title(tr("Play Notification Sound", "播放提示音"))
        .active(cfg.platform.play_sound)
        .build();
    {
        let ctrl = controller.clone();
        play_sound.connect_active_notify(move |row| {
            let active = row.is_active();
            let _ = ctrl
                .engine()
                .config()
                .modify(|c| c.platform.play_sound = active);
        });
    }
    alerts_group.add(&play_sound);

    let vol_adj = gtk4::Adjustment::new(
        f64::from(cfg.platform.notification_volume),
        0.0,
        100.0,
        5.0,
        10.0,
        0.0,
    );
    let vol_row = adw::SpinRow::builder()
        .title(tr("Alert Volume (%)", "提示音音量 (%)"))
        .adjustment(&vol_adj)
        .numeric(true)
        .build();
    {
        let ctrl = controller.clone();
        vol_row.connect_value_notify(move |row| {
            let v = row.value().round().clamp(0.0, 100.0) as u8;
            let _ = ctrl
                .engine()
                .config()
                .modify(|c| c.platform.notification_volume = v);
        });
    }
    alerts_group.add(&vol_row);

    let show_badge = adw::SwitchRow::builder()
        .title(tr("Unread Count Badge", "未读数量角标"))
        .active(cfg.platform.show_notifications_count_in_tray)
        .build();
    {
        let ctrl = controller.clone();
        show_badge.connect_active_notify(move |row| {
            let active = row.is_active();
            let _ = ctrl
                .engine()
                .config()
                .modify(|c| c.platform.show_notifications_count_in_tray = active);
        });
    }
    alerts_group.add(&show_badge);

    let active_icon = adw::SwitchRow::builder()
        .title(tr("Highlight Unread Indicator", "高亮未读指示状态"))
        .active(cfg.platform.use_unread_active_icon)
        .build();
    {
        let ctrl = controller.clone();
        active_icon.connect_active_notify(move |row| {
            let active = row.is_active();
            let _ = ctrl
                .engine()
                .config()
                .modify(|c| c.platform.use_unread_active_icon = active);
        });
    }
    alerts_group.add(&active_icon);
    page.add(&alerts_group);

    // ---- Synchronization group ----
    let sync_group = adw::PreferencesGroup::builder()
        .title(tr("Synchronization", "同步"))
        .build();

    let interval_mins = (cfg.settings.fetch_interval_ms / 60_000).clamp(1, 60) as f64;
    let interval_adj = gtk4::Adjustment::new(interval_mins, 1.0, 60.0, 1.0, 5.0, 0.0);
    let interval_row = adw::SpinRow::builder()
        .title(tr("Fetch Interval (minutes)", "同步间隔（分钟）"))
        .subtitle(tr(
            "Background polling interval (1–60 minutes)",
            "后台轮询周期（1–60 分钟）",
        ))
        .adjustment(&interval_adj)
        .numeric(true)
        .build();
    {
        let ctrl = controller.clone();
        interval_row.connect_value_notify(move |row| {
            let mins = row.value().round().clamp(1.0, 60.0) as u64;
            let _ = ctrl
                .engine()
                .config()
                .modify(|c| c.settings.fetch_interval_ms = mins * 60_000);
        });
    }
    sync_group.add(&interval_row);

    let open_items = gtk4::StringList::new(&[
        i18n::open_preference_label(OpenPreference::Foreground),
        i18n::open_preference_label(OpenPreference::Background),
    ]);
    let open_row = adw::ComboRow::builder()
        .title(tr("Open Links In", "链接打开方式"))
        .model(&open_items)
        .selected(match cfg.platform.open_links {
            OpenPreference::Background => 1,
            _ => 0,
        })
        .build();
    {
        let ctrl = controller;
        open_row.connect_selected_notify(move |row| {
            let pref = if row.selected() == 1 {
                OpenPreference::Background
            } else {
                OpenPreference::Foreground
            };
            let _ = ctrl
                .engine()
                .config()
                .modify(|c| c.platform.open_links = pref);
        });
    }
    sync_group.add(&open_row);

    page.add(&sync_group);
    page
}

fn build_filters_page(
    controller: AppController,
    dialog: adw::PreferencesDialog,
) -> adw::PreferencesPage {
    let page = adw::PreferencesPage::builder()
        .title(tr("Filters", "筛选器"))
        .icon_name("fc-filter-symbolic")
        .build();

    let cfg = controller.engine().config().get();

    let quick_group = adw::PreferencesGroup::builder()
        .title(tr("Visibility", "可见性过滤"))
        .build();

    let hide_bots = adw::SwitchRow::builder()
        .title(tr("Hide Bot Notifications", "隐藏机器人通知"))
        .subtitle(tr(
            "Filter Dependabot, Renovate, and other bot-authored events without hiding alerts",
            "过滤 Dependabot、Renovate 等机器人通知，同时保留告警",
        ))
        .active(cfg.filters.hide_bots)
        .build();
    {
        let ctrl = controller.clone();
        hide_bots.connect_active_notify(move |row| {
            let active = row.is_active();
            if ctrl
                .engine()
                .config()
                .modify(|c| c.filters.hide_bots = active)
                .is_ok()
            {
                ctrl.notify_listeners();
            }
        });
    }
    quick_group.add(&hide_bots);

    let hide_read = adw::SwitchRow::builder()
        .title(tr("Hide Read Notifications", "隐藏已读通知"))
        .subtitle(tr(
            "Only show unread notifications in the inbox",
            "仅在收件箱中显示未读通知",
        ))
        .active(!cfg.settings.fetch_read_notifications && !controller.ui_state().show_read)
        .build();
    {
        let ctrl = controller.clone();
        hide_read.connect_active_notify(move |row| {
            let hide = row.is_active();
            let _ = ctrl
                .engine()
                .config()
                .modify(|c| c.settings.fetch_read_notifications = !hide);
            ctrl.set_show_read(!hide);
        });
    }
    quick_group.add(&hide_read);
    page.add(&quick_group);

    page.add(&build_token_group(
        controller.clone(),
        dialog.clone(),
        true,
        tr("Include Tokens", "包含筛选词条"),
        tr(
            "Only show notifications matching tokens such as org:forgecue, repo:org/app, source:github, urgency:high",
            "仅显示匹配词条的通知，例如 org:forgecue、repo:org/app、source:github、urgency:high",
        ),
    ));

    page.add(&build_token_group(
        controller,
        dialog,
        false,
        tr("Exclude Tokens", "排除筛选词条"),
        tr(
            "Hide notifications matching tokens such as author:dependabot, title:chore, source:feed",
            "隐藏匹配词条的通知，例如 author:dependabot、title:chore、source:feed",
        ),
    ));

    page
}

fn build_token_group(
    controller: AppController,
    dialog: adw::PreferencesDialog,
    is_include: bool,
    title: &str,
    description: &str,
) -> adw::PreferencesGroup {
    let group = adw::PreferencesGroup::builder()
        .title(title)
        .description(description)
        .build();

    let entry = adw::EntryRow::builder()
        .title(tr(
            "Add token (org:, repo:, title:, author:, source:, urgency:)",
            "添加词条（支持 org:、repo:、title:、author:、source:、urgency:）",
        ))
        .show_apply_button(true)
        .build();

    let validation_lbl = gtk4::Label::new(None);
    validation_lbl.add_css_class("caption");
    validation_lbl.add_css_class("fc-icon-error");
    validation_lbl.set_xalign(0.0);
    validation_lbl.set_visible(false);

    let tokens_box = gtk4::FlowBox::new();
    tokens_box.set_selection_mode(gtk4::SelectionMode::None);
    tokens_box.set_column_spacing(6);
    tokens_box.set_row_spacing(6);
    tokens_box.set_margin_top(6);

    let rebuild_tokens: Rc<dyn Fn()> = {
        let ctrl = controller.clone();
        let flow = tokens_box.clone();
        Rc::new(move || {
            while let Some(child) = flow.first_child() {
                flow.remove(&child);
            }
            let cfg = ctrl.engine().config().get();
            let list = if is_include {
                cfg.filters.include_search_tokens
            } else {
                cfg.filters.exclude_search_tokens
            };
            for tok in list {
                let canonical = tok.canonical();
                let chip = gtk4::Box::new(gtk4::Orientation::Horizontal, 4);
                chip.add_css_class("fc-tag");
                chip.add_css_class(if is_include {
                    "fc-tag-accent"
                } else {
                    "fc-tag-warning"
                });
                chip.append(&gtk4::Label::new(Some(&canonical)));

                let rm_btn = gtk4::Button::builder()
                    .icon_name("fc-ci-fail-symbolic")
                    .tooltip_text(tr("Remove token", "移除词条"))
                    .build();
                rm_btn.add_css_class("flat");
                rm_btn.add_css_class("circular");
                let c2 = ctrl.clone();
                let flow_ref = flow.clone();
                let target_tok = tok.clone();
                rm_btn.connect_clicked(move |btn| {
                    let _ = c2.engine().config().modify(|c| {
                        let vec = if is_include {
                            &mut c.filters.include_search_tokens
                        } else {
                            &mut c.filters.exclude_search_tokens
                        };
                        vec.retain(|t| t != &target_tok);
                    });
                    c2.notify_listeners();
                    if let Some(parent) = btn.parent().and_then(|p| p.parent()) {
                        flow_ref.remove(&parent);
                    }
                });
                chip.append(&rm_btn);
                flow.insert(&chip, -1);
            }
        })
    };

    rebuild_tokens();

    {
        let err_lbl = validation_lbl.clone();
        entry.connect_changed(move |e| {
            let txt = e.text();
            if txt.trim().is_empty() {
                err_lbl.set_visible(false);
                e.remove_css_class("error");
            } else {
                match SearchToken::parse(&txt) {
                    Ok(_) => {
                        err_lbl.set_visible(false);
                        e.remove_css_class("error");
                    }
                    Err(msg) => {
                        err_lbl.set_text(&msg);
                        err_lbl.set_visible(true);
                        e.add_css_class("error");
                    }
                }
            }
        });
    }

    {
        let ctrl = controller;
        let err_lbl = validation_lbl.clone();
        let rebuild = Rc::clone(&rebuild_tokens);
        let dlg = dialog;
        entry.connect_apply(move |e| {
            let raw = e.text();
            match SearchToken::parse(&raw) {
                Ok(token) => {
                    let res = ctrl.engine().config().modify(|c| {
                        if is_include {
                            c.filters.include_search_tokens.push(token);
                        } else {
                            c.filters.exclude_search_tokens.push(token);
                        }
                    });
                    match res {
                        Ok(_) => {
                            e.set_text("");
                            e.remove_css_class("error");
                            err_lbl.set_visible(false);
                            rebuild();
                            ctrl.notify_listeners();
                            dlg.add_toast(adw::Toast::new(tr(
                                "Filter token saved",
                                "筛选词条已保存",
                            )));
                        }
                        Err(err) => {
                            err_lbl.set_text(err.message());
                            err_lbl.set_visible(true);
                        }
                    }
                }
                Err(msg) => {
                    err_lbl.set_text(&msg);
                    err_lbl.set_visible(true);
                    e.add_css_class("error");
                }
            }
        });
    }

    group.add(&entry);
    group.add(&validation_lbl);
    group.add(&tokens_box);
    group
}

fn build_accounts_page(
    controller: AppController,
    dialog: adw::PreferencesDialog,
    on_open_add_account: Rc<dyn Fn()>,
) -> adw::PreferencesPage {
    let page = adw::PreferencesPage::builder()
        .title(tr("Accounts", "账户"))
        .icon_name("fc-user-symbolic")
        .build();

    let accounts_group = adw::PreferencesGroup::builder()
        .title(tr("Connected Accounts", "已连接账户"))
        .description(tr(
            "Select an account to manage alert policy, OAuth scopes, and shortcuts",
            "选择任意账户以管理提醒策略、OAuth 权限与快捷入口",
        ))
        .build();

    let snap = controller.snapshot();
    let accounts = controller.engine().accounts().list();
    if accounts.is_empty() {
        let empty = adw::ActionRow::builder()
            .title(tr("No accounts connected", "尚未连接任何账户"))
            .subtitle(tr(
                "Add GitHub, GitLab, Sentry, Gotify, or Atom/RSS feeds to begin",
                "添加 GitHub、GitLab、Sentry、Gotify 或订阅源以开始使用",
            ))
            .build();
        accounts_group.add(&empty);
    } else {
        for account in accounts {
            let has_error = snap
                .account_notifications
                .iter()
                .find(|b| b.account_id == account.id)
                .is_some_and(|b| b.error.is_some() || b.sso_required);

            let subtitle = format!(
                "{} · {}",
                account.display_hostname(),
                account.method.compact_label()
            );
            let row = adw::ActionRow::builder()
                .title(account.display_handle())
                .subtitle(&subtitle)
                .activatable(true)
                .build();

            let icon = gtk4::Image::from_icon_name(icons::forge_icon(&account.forge));
            icon.set_pixel_size(18);
            row.add_prefix(&icon);

            if account.position == 0 {
                row.add_suffix(&make_tag(tr("Primary", "主账户"), Some("fc-tag-accent")));
            }
            if has_error {
                let err_icon = gtk4::Image::from_icon_name("fc-error-symbolic");
                err_icon.set_pixel_size(14);
                err_icon.add_css_class("fc-icon-error");
                row.add_suffix(&err_icon);
            }

            let chevron = gtk4::Image::from_icon_name("fc-arrow-right-symbolic");
            chevron.add_css_class("dimmed");
            row.add_suffix(&chevron);

            let ctrl = controller.clone();
            let dlg = dialog.clone();
            let acct_owned = account.clone();
            let row_ref = row.clone();
            row.connect_activated(move |_| {
                let subpage = build_account_detail_subpage(
                    &acct_owned,
                    ctrl.clone(),
                    dlg.clone(),
                    row_ref.clone(),
                );
                dlg.push_subpage(&subpage);
            });

            accounts_group.add(&row);
        }
    }

    // Native GNOME Settings-style bottom AdwButtonRow ("Add Account…")
    let add_row = adw::ButtonRow::builder()
        .title(tr("Add Account…", "添加账户…"))
        .start_icon_name("fc-add-symbolic")
        .build();
    {
        let cb = on_open_add_account;
        let dlg = dialog;
        add_row.connect_activated(move |_| {
            dlg.close();
            cb();
        });
    }
    accounts_group.add(&add_row);

    page.add(&accounts_group);
    page
}

/// Native `adw::NavigationPage` pushed via `dialog.push_subpage(...)` for per-account management.
fn build_account_detail_subpage(
    account: &Account,
    controller: AppController,
    dialog: adw::PreferencesDialog,
    parent_row: adw::ActionRow,
) -> adw::NavigationPage {
    let toolbar = adw::ToolbarView::new();
    let header = adw::HeaderBar::new();
    toolbar.add_top_bar(&header);

    let pref_page = adw::PreferencesPage::new();

    // ---- 1. Priority & Alerts ----
    let alerts_group = adw::PreferencesGroup::builder()
        .title(glib::markup_escape_text(tr(
            "Priority & Alerts",
            "优先级与提醒",
        )))
        .build();

    if account.position > 0 {
        let primary_row = adw::ActionRow::builder()
            .title(tr("Primary Account", "主账户"))
            .subtitle(tr(
                "Place this account first in the sidebar and default ordering",
                "将该账户置顶为默认主账户",
            ))
            .build();
        let promote_btn = gtk4::Button::builder()
            .label(tr("Make Primary", "设为主账户"))
            .valign(gtk4::Align::Center)
            .build();
        let ctrl = controller.clone();
        let aid = account.id.clone();
        let dlg = dialog.clone();
        promote_btn.connect_clicked(move |btn| {
            btn.set_sensitive(false);
            let engine = ctrl.engine().clone();
            let c2 = ctrl.clone();
            let d2 = dlg.clone();
            let id = aid.clone();
            runtime::run_on_tokio_then_glib(
                async move { engine.accounts().set_primary(&id).await },
                move |res| match res {
                    Ok(()) => {
                        c2.notify_listeners();
                        d2.add_toast(adw::Toast::new(tr(
                            "Primary account updated",
                            "已更新主账户",
                        )));
                    }
                    Err(e) => d2.add_toast(adw::Toast::new(e.message())),
                },
            );
        });
        primary_row.add_suffix(&promote_btn);
        alerts_group.add(&primary_row);
    }

    let policy = Rc::new(std::cell::RefCell::new(account.effective_delivery_policy()));

    let badge_switch = adw::SwitchRow::builder()
        .title(tr("Include in Unread Badge", "计入未读角标"))
        .active(policy.borrow().include_in_badge)
        .build();
    {
        let ctrl = controller.clone();
        let aid = account.id.clone();
        let pol = Rc::clone(&policy);
        badge_switch.connect_active_notify(move |row| {
            pol.borrow_mut().include_in_badge = row.is_active();
            save_delivery_policy(ctrl.clone(), aid.clone(), pol.borrow().clone());
        });
    }
    alerts_group.add(&badge_switch);

    let os_switch = adw::SwitchRow::builder()
        .title(tr("Desktop Alert Popups", "发送系统弹窗提醒"))
        .active(policy.borrow().notify_os)
        .build();
    {
        let ctrl = controller.clone();
        let aid = account.id.clone();
        let pol = Rc::clone(&policy);
        os_switch.connect_active_notify(move |row| {
            pol.borrow_mut().notify_os = row.is_active();
            save_delivery_policy(ctrl.clone(), aid.clone(), pol.borrow().clone());
        });
    }
    alerts_group.add(&os_switch);

    let urgency_opts = gtk4::StringList::new(&[
        tr("Any Urgency", "所有级别"),
        i18n::urgency_label(Urgency::Normal),
        i18n::urgency_label(Urgency::High),
        i18n::urgency_label(Urgency::Urgent),
    ]);
    let min_u_idx = match policy.borrow().min_notify_urgency {
        None => 0,
        Some(Urgency::Normal) => 1,
        Some(Urgency::High) => 2,
        Some(Urgency::Urgent) => 3,
        _ => 0,
    };
    let urgency_row = adw::ComboRow::builder()
        .title(tr("Minimum Alert Urgency", "最低提醒紧急度"))
        .model(&urgency_opts)
        .selected(min_u_idx)
        .build();
    {
        let ctrl = controller.clone();
        let aid = account.id.clone();
        let pol = Rc::clone(&policy);
        urgency_row.connect_selected_notify(move |row| {
            pol.borrow_mut().min_notify_urgency = match row.selected() {
                1 => Some(Urgency::Normal),
                2 => Some(Urgency::High),
                3 => Some(Urgency::Urgent),
                _ => None,
            };
            save_delivery_policy(ctrl.clone(), aid.clone(), pol.borrow().clone());
        });
    }
    alerts_group.add(&urgency_row);
    pref_page.add(&alerts_group);

    // ---- 2. Authentication & Scopes (.property rows) ----
    let auth_group = adw::PreferencesGroup::builder()
        .title(glib::markup_escape_text(tr(
            "Authentication & Scopes",
            "认证与权限范围",
        )))
        .build();

    let host_row = adw::ActionRow::builder()
        .title(tr("Host", "主机地址"))
        .subtitle(account.display_hostname())
        .subtitle_selectable(true)
        .build();
    host_row.add_css_class("property");
    auth_group.add(&host_row);

    let platform_row = adw::ActionRow::builder()
        .title(tr("Platform", "平台"))
        .subtitle(account.platform.display_name())
        .subtitle_selectable(true)
        .build();
    platform_row.add_css_class("property");
    auth_group.add(&platform_row);

    let method_row = adw::ActionRow::builder()
        .title(tr("Authentication Method", "认证方式"))
        .subtitle(account.method.compact_label())
        .subtitle_selectable(true)
        .build();
    method_row.add_css_class("property");
    auth_group.add(&method_row);

    if let Ok(scope_status) = controller.engine().capabilities().scope_status(&account.id)
        && scope_status.applicable
    {
        let (status_sub, tag_txt, tag_cls, cli_cmd) = if !scope_status.has_required {
            let cmd =
                if scope_status.externally_managed_cli || account.method == AuthMethod::GitHubCli {
                    Some("gh auth refresh -s notifications,read:user,repo")
                } else {
                    None
                };
            (
                format!(
                    "{}: {}",
                    tr("Missing required scopes", "缺少必要权限"),
                    scope_status.missing_required.join(", ")
                ),
                tr("Missing Required", "缺少必要权限"),
                Some("fc-tag-error"),
                cmd,
            )
        } else if !scope_status.has_recommended {
            let cmd =
                if scope_status.externally_managed_cli || account.method == AuthMethod::GitHubCli {
                    Some("gh auth refresh -s repo")
                } else {
                    None
                };
            (
                format!(
                    "{}: {}",
                    tr("Recommended scope missing", "建议补充权限"),
                    scope_status.missing_recommended.join(", ")
                ),
                tr("Partial Scopes", "部分权限"),
                Some("fc-tag-warning"),
                cmd,
            )
        } else {
            let sub = if scope_status.granted.is_empty() {
                tr("All required scopes verified", "所需权限均已验证").to_string()
            } else {
                scope_status.granted.join(", ")
            };
            (sub, tr("Healthy", "正常"), Some("fc-tag-success"), None)
        };

        let scope_row = adw::ActionRow::builder()
            .title(tr("OAuth Scopes", "OAuth 权限范围"))
            .subtitle(&status_sub)
            .subtitle_selectable(true)
            .build();
        scope_row.add_css_class("property");
        scope_row.add_suffix(&make_tag(tag_txt, tag_cls));
        auth_group.add(&scope_row);

        if let Some(cmd) = cli_cmd {
            let cmd_row = adw::ActionRow::builder()
                .title(tr("Refresh CLI Scopes", "刷新 CLI 权限命令"))
                .subtitle(cmd)
                .subtitle_selectable(true)
                .build();
            cmd_row.add_css_class("property");
            cmd_row.add_css_class("monospace");
            let copy_btn = gtk4::Button::builder()
                .icon_name("fc-copy-symbolic")
                .tooltip_text(tr("Copy Command", "复制命令"))
                .valign(gtk4::Align::Center)
                .build();
            copy_btn.add_css_class("flat");
            let dlg = dialog.clone();
            copy_btn.connect_clicked(move |btn| {
                btn.clipboard().set_text(cmd);
                dlg.add_toast(adw::Toast::new(tr("Command copied", "命令已复制")));
            });
            cmd_row.add_suffix(&copy_btn);
            auth_group.add(&cmd_row);
        }
    }
    pref_page.add(&auth_group);

    // ---- 3. Quick Links & Maintenance ----
    let links_group = adw::PreferencesGroup::builder()
        .title(glib::markup_escape_text(tr(
            "Quick Links & Maintenance",
            "快捷入口与维护",
        )))
        .build();

    let refresh_row = adw::ActionRow::builder()
        .title(tr("Refresh Account Metadata", "刷新账户资料"))
        .subtitle(tr(
            "Re-verify handle, scopes, and platform version",
            "重新验证用户名、权限与平台版本",
        ))
        .activatable(true)
        .build();
    let ref_icon = gtk4::Image::from_icon_name("fc-refresh-symbolic");
    ref_icon.add_css_class("dimmed");
    refresh_row.add_suffix(&ref_icon);
    {
        let ctrl = controller.clone();
        let aid = account.id.clone();
        let dlg = dialog.clone();
        refresh_row.connect_activated(move |_| {
            let engine = ctrl.engine().clone();
            let c2 = ctrl.clone();
            let d2 = dlg.clone();
            let id = aid.clone();
            runtime::run_on_tokio_then_glib(
                async move { engine.accounts().refresh_metadata(&id, None).await },
                move |res| match res {
                    Ok(_) => {
                        c2.notify_listeners();
                        d2.add_toast(adw::Toast::new(tr(
                            "Account metadata refreshed",
                            "账户资料已更新",
                        )));
                    }
                    Err(e) => d2.add_toast(adw::Toast::new(e.message())),
                },
            );
        });
    }
    links_group.add(&refresh_row);

    if let Ok(urls) = controller.engine().capabilities().web_urls(&account.id) {
        let mut shortcuts: Vec<(&str, String)> = Vec::new();
        if let Some(u) = urls.notifications {
            shortcuts.push((
                tr("Open Notifications Page", "打开网页通知页"),
                u.to_string(),
            ));
        }
        if let Some(u) = urls.profile {
            shortcuts.push((tr("Open Profile", "打开个人主页"), u.to_string()));
        }
        if let Some(u) = urls.pull_requests {
            shortcuts.push((tr("Open Pull Requests", "打开拉取请求"), u.to_string()));
        }
        if let Some(u) = urls.issues {
            shortcuts.push((tr("Open Issues", "打开议题列表"), u.to_string()));
        }
        if let Some(u) = urls.pat_settings {
            shortcuts.push((tr("Manage Access Tokens", "管理访问令牌"), u.to_string()));
        }

        for (label, url) in shortcuts {
            let row = adw::ActionRow::builder()
                .title(label)
                .activatable(true)
                .build();
            let ext = gtk4::Image::from_icon_name("fc-external-symbolic");
            ext.add_css_class("dimmed");
            row.add_suffix(&ext);
            row.connect_activated(move |r| {
                let launcher = gtk4::UriLauncher::new(&url);
                let parent_win = r.root().and_downcast::<gtk4::Window>();
                launcher.launch(parent_win.as_ref(), gio::Cancellable::NONE, |_| {});
            });
            links_group.add(&row);
        }
    }
    pref_page.add(&links_group);

    // ---- 4. Destructive Remove Account AdwButtonRow ----
    let danger_group = adw::PreferencesGroup::new();
    let remove_row = adw::ButtonRow::builder()
        .title(tr("Remove Account…", "移除账户…"))
        .build();
    remove_row.add_css_class("destructive-action");
    {
        let ctrl = controller;
        let aid = account.id.clone();
        let handle = account.display_handle();
        let dlg = dialog;
        remove_row.connect_activated(move |_| {
            let confirm = adw::AlertDialog::new(
                Some(tr("Remove Account?", "确认移除账户？")),
                Some(&format!(
                    "{} {}",
                    tr(
                        "Stored credentials and cached notifications will be removed for",
                        "将清除以下账户的凭证和本地通知缓存："
                    ),
                    handle
                )),
            );
            confirm.add_responses(&[
                ("cancel", tr("Cancel", "取消")),
                ("remove", tr("Remove Account", "移除账户")),
            ]);
            confirm.set_response_appearance("remove", adw::ResponseAppearance::Destructive);
            confirm.set_default_response(Some("cancel"));
            confirm.set_close_response("cancel");

            let c2 = ctrl.clone();
            let id2 = aid.clone();
            let d2 = dlg.clone();
            let p_row = parent_row.clone();
            confirm.choose(Some(&dlg), gio::Cancellable::NONE, move |resp| {
                if resp == "remove" {
                    let engine = c2.engine().clone();
                    let c3 = c2.clone();
                    let d3 = d2.clone();
                    let pr3 = p_row.clone();
                    let id3 = id2.clone();
                    runtime::run_on_tokio_then_glib(
                        async move { engine.accounts().remove(&id3).await },
                        move |res| match res {
                            Ok(_) => {
                                pr3.set_visible(false);
                                d3.pop_subpage();
                                c3.notify_listeners();
                                d3.add_toast(adw::Toast::new(tr("Account removed", "账户已移除")));
                            }
                            Err(err) => d3.add_toast(adw::Toast::new(err.message())),
                        },
                    );
                }
            });
        });
    }
    danger_group.add(&remove_row);
    pref_page.add(&danger_group);

    toolbar.set_content(Some(&pref_page));

    adw::NavigationPage::builder()
        .title(account.display_handle())
        .child(&toolbar)
        .build()
}

fn save_delivery_policy(
    controller: AppController,
    account_id: forgecue::AccountId,
    policy: AccountDeliveryPolicy,
) {
    let engine = controller.engine().clone();
    runtime::run_on_tokio_then_glib(
        async move {
            engine
                .accounts()
                .set_delivery_policy(&account_id, Some(policy))
                .await
        },
        move |res| {
            if res.is_ok() {
                controller.notify_listeners();
            }
        },
    );
}

fn build_advanced_page(
    controller: AppController,
    dialog: adw::PreferencesDialog,
) -> adw::PreferencesPage {
    let page = adw::PreferencesPage::builder()
        .title(tr("Advanced", "高级"))
        .icon_name("fc-sliders-symbolic")
        .build();

    // ---- Configuration (.property rows) ----
    let cfg_group = adw::PreferencesGroup::builder()
        .title(tr("Configuration", "配置"))
        .build();

    let cfg_path = controller.engine().config().path().display().to_string();
    let path_row = adw::ActionRow::builder()
        .title(tr("Config File", "配置文件路径"))
        .subtitle(&cfg_path)
        .subtitle_selectable(true)
        .build();
    path_row.add_css_class("property");
    path_row.add_css_class("monospace");
    let copy_path_btn = gtk4::Button::builder()
        .icon_name("fc-copy-symbolic")
        .tooltip_text(tr("Copy Path", "复制路径"))
        .valign(gtk4::Align::Center)
        .build();
    copy_path_btn.add_css_class("flat");
    {
        let p = cfg_path;
        let dlg = dialog.clone();
        copy_path_btn.connect_clicked(move |btn| {
            btn.clipboard().set_text(&p);
            dlg.add_toast(adw::Toast::new(tr("Config path copied", "配置路径已复制")));
        });
    }
    path_row.add_suffix(&copy_path_btn);
    cfg_group.add(&path_row);

    let check = controller.engine().config().check_strict();
    let health_row = adw::ActionRow::builder()
        .title(tr("Schema Status", "配置结构校验"))
        .subtitle(
            check
                .error
                .as_deref()
                .or(check.detail.as_deref())
                .unwrap_or(tr(
                    "Schema and keys validated cleanly",
                    "配置结构与字段全部校验通过",
                )),
        )
        .subtitle_selectable(true)
        .build();
    health_row.add_css_class("property");
    let status_tag = make_tag(
        if check.valid {
            tr("Valid", "正常")
        } else {
            tr("Invalid", "异常")
        },
        if check.valid {
            Some("fc-tag-success")
        } else {
            Some("fc-tag-error")
        },
    );
    health_row.add_suffix(&status_tag);

    let recheck_btn = gtk4::Button::builder()
        .icon_name("fc-refresh-symbolic")
        .tooltip_text(tr("Run Strict Check", "重新校验"))
        .valign(gtk4::Align::Center)
        .build();
    recheck_btn.add_css_class("flat");
    {
        let ctrl = controller.clone();
        let hrow = health_row.clone();
        let tag = status_tag;
        recheck_btn.connect_clicked(move |_| {
            let report = ctrl.engine().config().check_strict();
            hrow.set_subtitle(
                report
                    .error
                    .as_deref()
                    .or(report.detail.as_deref())
                    .unwrap_or(tr(
                        "Schema and keys validated cleanly",
                        "配置结构与字段全部校验通过",
                    )),
            );
            tag.set_text(if report.valid {
                tr("Valid", "正常")
            } else {
                tr("Invalid", "异常")
            });
            tag.remove_css_class("fc-tag-success");
            tag.remove_css_class("fc-tag-error");
            tag.add_css_class(if report.valid {
                "fc-tag-success"
            } else {
                "fc-tag-error"
            });
        });
    }
    health_row.add_suffix(&recheck_btn);
    cfg_group.add(&health_row);

    let creds_row = adw::ActionRow::builder()
        .title(tr("Credential Backend", "凭证存储后端"))
        .subtitle(controller.engine().credential_backend_name())
        .subtitle_selectable(true)
        .build();
    creds_row.add_css_class("property");
    cfg_group.add(&creds_row);

    let import_row = adw::ActionRow::builder()
        .title(tr("Import from Gitify…", "从 Gitify 导入…"))
        .subtitle(tr(
            "Imports preferences and filters from a Gitify config.json without reading tokens",
            "导入 Gitify config.json 中的设置与筛选器（自动忽略凭据）",
        ))
        .activatable(true)
        .build();
    let import_chevron = gtk4::Image::from_icon_name("fc-arrow-right-symbolic");
    import_chevron.add_css_class("dimmed");
    import_row.add_suffix(&import_chevron);
    {
        let ctrl = controller.clone();
        let dlg = dialog.clone();
        import_row.connect_activated(move |row| {
            let file_dialog = gtk4::FileDialog::builder()
                .title(tr("Select Gitify config.json", "选择 Gitify config.json"))
                .build();
            let filter = gtk4::FileFilter::new();
            filter.add_mime_type("application/json");
            filter.add_pattern("*.json");
            filter.set_name(Some("JSON"));
            let filters = gio::ListStore::new::<gtk4::FileFilter>();
            filters.append(&filter);
            file_dialog.set_filters(Some(&filters));

            let parent_win = row.root().and_downcast::<gtk4::Window>();
            let c2 = ctrl.clone();
            let d2 = dlg.clone();
            file_dialog.open(parent_win.as_ref(), gio::Cancellable::NONE, move |res| {
                if let Ok(file) = res
                    && let Some(path) = file.path()
                {
                    match c2.engine().config().import_gitify(&path) {
                        Ok((imported_cfg, warnings)) => {
                            apply_config_side_effects(&imported_cfg);
                            c2.notify_listeners();
                            let msg = if warnings.is_empty() {
                                tr("Gitify configuration imported", "Gitify 配置导入成功")
                                    .to_string()
                            } else {
                                format!(
                                    "{} ({} {})",
                                    tr("Gitify configuration imported", "Gitify 配置导入成功"),
                                    warnings.len(),
                                    tr("warnings", "条提示")
                                )
                            };
                            d2.add_toast(adw::Toast::new(&msg));
                        }
                        Err(err) => d2.add_toast(adw::Toast::new(err.message())),
                    }
                }
            });
        });
    }
    cfg_group.add(&import_row);
    page.add(&cfg_group);

    // ---- 3-Level Reset ----
    let reset_group = adw::PreferencesGroup::builder()
        .title(tr("Reset", "重置"))
        .description(tr(
            "Three-level reset lets you restore defaults without losing connected accounts",
            "三级重置支持在不丢失已连接账户的情况下恢复默认配置",
        ))
        .build();

    let reset_l1 = adw::ActionRow::builder()
        .title(tr("Reset Settings", "重置偏好设置"))
        .subtitle(tr(
            "Restore default preferences while keeping language, filters, and accounts",
            "恢复默认设置，保留语言、筛选器和已连接账户",
        ))
        .build();
    let l1_btn = gtk4::Button::builder()
        .label(tr("Reset", "重置"))
        .valign(gtk4::Align::Center)
        .build();
    {
        let ctrl = controller.clone();
        let dlg = dialog.clone();
        l1_btn.connect_clicked(move |_| match ctrl.engine().config().reset_settings() {
            Ok(cfg) => {
                apply_config_side_effects(&cfg);
                ctrl.notify_listeners();
                dlg.add_toast(adw::Toast::new(tr(
                    "Settings reset to defaults",
                    "偏好设置已重置",
                )));
            }
            Err(e) => dlg.add_toast(adw::Toast::new(e.message())),
        });
    }
    reset_l1.add_suffix(&l1_btn);
    reset_group.add(&reset_l1);

    let reset_l2 = adw::ActionRow::builder()
        .title(glib::markup_escape_text(tr(
            "Reset Filters & Configuration",
            "重置筛选器与配置文件",
        )))
        .subtitle(tr(
            "Reset config.json including filters and language while keeping connected accounts",
            "重置 config.json（包含筛选器和语言），保留已连接账户",
        ))
        .build();
    let l2_btn = gtk4::Button::builder()
        .label(tr("Reset File", "重置文件"))
        .valign(gtk4::Align::Center)
        .build();
    {
        let ctrl = controller.clone();
        let dlg = dialog.clone();
        l2_btn.connect_clicked(move |_| match ctrl.engine().config().reset_file() {
            Ok(cfg) => {
                apply_config_side_effects(&cfg);
                ctrl.notify_listeners();
                dlg.add_toast(adw::Toast::new(tr(
                    "Configuration file reset",
                    "配置文件已重置",
                )));
            }
            Err(e) => dlg.add_toast(adw::Toast::new(e.message())),
        });
    }
    reset_l2.add_suffix(&l2_btn);
    reset_group.add(&reset_l2);
    page.add(&reset_group);

    // Level 3: Destructive `adw::ButtonRow` ("Reset Everything…") opening confirmation `adw::AlertDialog`
    let full_reset_group = adw::PreferencesGroup::new();
    let reset_l3 = adw::ButtonRow::builder()
        .title(tr("Reset Everything…", "完全重置…"))
        .build();
    reset_l3.add_css_class("destructive-action");
    {
        let ctrl = controller;
        let dlg = dialog;
        reset_l3.connect_activated(move |_| {
            let alert = adw::AlertDialog::new(
                Some(tr("Reset Everything?", "确认完全重置？")),
                Some(tr(
                    "This will sign out all enrolled accounts, remove all stored tokens from your keyring, wipe the local notification database, and restore factory configuration. This cannot be undone.",
                    "此操作将注销所有已连接账户、删除密钥环中的令牌、清空本地通知数据库并恢复出厂配置，且无法撤销。",
                )),
            );
            alert.add_responses(&[
                ("cancel", tr("Cancel", "取消")),
                ("reset", tr("Reset Everything", "完全重置")),
            ]);
            alert.set_response_appearance("reset", adw::ResponseAppearance::Destructive);
            alert.set_default_response(Some("cancel"));
            alert.set_close_response("cancel");

            let c2 = ctrl.clone();
            let d2 = dlg.clone();
            alert.choose(Some(&dlg), gio::Cancellable::NONE, move |resp| {
                if resp == "reset" {
                    let engine = c2.engine().clone();
                    let c3 = c2.clone();
                    let d3 = d2.clone();
                    runtime::run_on_tokio_then_glib(
                        async move { engine.config().full_reset().await },
                        move |res| match res {
                            Ok(()) => {
                                let cfg = c3.engine().config().get();
                                apply_config_side_effects(&cfg);
                                c3.select_notification(None, false);
                                c3.notify_listeners();
                                d3.close();
                                c3.show_toast(tr("ForgeCue fully reset", "ForgeCue 已完全重置"));
                            }
                            Err(err) => d3.add_toast(adw::Toast::new(err.message())),
                        },
                    );
                }
            });
        });
    }
    full_reset_group.add(&reset_l3);
    page.add(&full_reset_group);

    page
}

fn apply_config_side_effects(cfg: &ForgeCueConfig) {
    i18n::set_language(cfg.ui.language);
    style::apply_theme(cfg.ui.theme);
}
