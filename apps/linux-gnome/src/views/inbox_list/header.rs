//! Group header widgets, View Options popover, status banners, and inbox subtitle formatting.

use std::cell::Cell;
use std::rc::Rc;

use forgecue::{
    Account, AccountId, EngineStateSnapshot, ForgeKind, GroupBy, InboxStatus, SortOrder,
    SyncProgress,
};
use gtk4::prelude::*;
use libadwaita as adw;

use crate::i18n::{self, tr, tr_fmt, trc, trn};
use crate::icons;
use crate::model::{GroupHeaderData, filter_safe_done_batches};
use crate::state::AppController;
use crate::views::{apply_demo_loopback_cleanup, container_display_label};

use super::actions::{
    build_group_context_popover, make_popover_action_button_with_label, present_context_popover,
};

pub(super) fn format_inbox_subtitle(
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

pub(super) fn update_banner_state(
    banner: &adw::Banner,
    banner_prefs_page: &Cell<Option<&'static str>>,
    snap: &EngineStateSnapshot,
) {
    let any_sso = snap.account_notifications.iter().any(|b| b.sso_required);
    if !snap.config_status.valid || snap.config_status.newer_schema {
        banner.set_title(
            snap.config_status
                .error
                .as_deref()
                .unwrap_or(tr("Configuration error")),
        );
        banner.set_button_label(Some(tr("Preferences")));
        banner_prefs_page.set(Some("advanced"));
        banner.set_revealed(true);
    } else if !snap.is_online || snap.status == InboxStatus::Offline {
        banner.set_title(tr("Offline — cached view"));
        banner.set_button_label(Some(tr("Retry")));
        banner_prefs_page.set(None);
        banner.set_revealed(true);
    } else if any_sso {
        banner.set_title(tr("SAML SSO authorization required"));
        banner.set_button_label(Some(trc("banner-action", "Accounts")));
        banner_prefs_page.set(Some("accounts"));
        banner.set_revealed(true);
    } else if snap.failed_account_count > 0 {
        let failed = snap.failed_account_count as u64;
        let failed_str = failed.to_string();
        banner.set_title(&tr_fmt(
            trn("{n} account failed", "{n} accounts failed", failed),
            &[("n", &failed_str)],
        ));
        banner.set_button_label(Some(tr("Retry")));
        banner_prefs_page.set(None);
        banner.set_revealed(true);
    } else if let Some(err) = &snap.global_error {
        banner.set_title(&err.message);
        banner.set_button_label(Some(tr("Retry")));
        banner_prefs_page.set(None);
        banner.set_revealed(true);
    } else {
        banner_prefs_page.set(None);
        banner.set_revealed(false);
    }
}

pub(super) fn build_view_options_popover(
    controller: AppController,
    inner_split: &adw::NavigationSplitView,
) -> gtk4::Popover {
    let popover = gtk4::Popover::new();
    let vbox = gtk4::Box::new(gtk4::Orientation::Vertical, 6);
    vbox.set_margin_top(10);
    vbox.set_margin_bottom(10);
    vbox.set_margin_start(10);
    vbox.set_margin_end(10);
    vbox.set_width_request(230);

    let syncing = Rc::new(Cell::new(false));

    let grp_title = build_popover_section_title(tr("Group By"));
    vbox.append(&grp_title);
    let group_btns = append_group_radio_buttons(&vbox, &controller, &popover, &syncing);

    vbox.append(&gtk4::Separator::new(gtk4::Orientation::Horizontal));

    let sort_title = build_popover_section_title(tr("Sort Order"));
    vbox.append(&sort_title);
    let sort_btns = append_sort_radio_buttons(&vbox, &controller, &popover, &syncing);

    vbox.append(&gtk4::Separator::new(gtk4::Orientation::Horizontal));

    let show_read_btn = build_show_read_toggle(&controller, &syncing);
    vbox.append(&show_read_btn);

    vbox.append(&gtk4::Separator::new(gtk4::Orientation::Horizontal));

    let (refresh_pop_btn, refresh_pop_lbl) =
        make_popover_action_button_with_label("fc-refresh-symbolic", tr("Refresh"));
    refresh_pop_btn.set_visible(inner_split.is_collapsed());
    {
        let ctrl = controller.clone();
        let pop_weak = popover.downgrade();
        refresh_pop_btn.connect_clicked(move |_| {
            if let Some(pop) = pop_weak.upgrade() {
                pop.popdown();
            }
            ctrl.refresh(true);
        });
    }
    vbox.append(&refresh_pop_btn);

    let (mark_all_read, mark_all_read_lbl) =
        make_popover_action_button_with_label("fc-check-symbolic", tr("Mark All Read"));
    {
        let ctrl = controller.clone();
        let pop_weak = popover.downgrade();
        mark_all_read.connect_clicked(move |_| {
            if let Some(pop) = pop_weak.upgrade() {
                pop.popdown();
            }
            ctrl.mark_all(false);
        });
    }
    vbox.append(&mark_all_read);

    let (mark_all_done, mark_all_done_lbl) =
        make_popover_action_button_with_label("fc-done-symbolic", tr("Mark All Done"));
    {
        let ctrl = controller.clone();
        let pop_weak = popover.downgrade();
        mark_all_done.connect_clicked(move |_| {
            if let Some(pop) = pop_weak.upgrade() {
                pop.popdown();
            }
            ctrl.mark_all(true);
        });
    }
    vbox.append(&mark_all_done);

    {
        let ctrl = controller;
        let sync_flag = syncing;
        let inner_weak = inner_split.downgrade();
        popover.connect_show(move |_| {
            sync_flag.set(true);
            let snap = ctrl.snapshot();
            let has_accounts = !snap.accounts.is_empty();
            let has_unread = snap.unread_count > 0;
            let has_safe_done = snap.account_notifications.iter().any(|b| {
                !b.notifications.is_empty()
                    && ctrl.capabilities_for(&b.account_id).is_safe_for_auto_done()
            });

            grp_title.set_text(tr("Group By"));
            sort_title.set_text(tr("Sort Order"));
            show_read_btn.set_label(Some(tr("Show Read")));
            refresh_pop_lbl.set_text(tr("Refresh"));
            refresh_pop_btn.set_visible(inner_weak.upgrade().is_some_and(|s| s.is_collapsed()));
            refresh_pop_btn.set_sensitive(has_accounts && !ctrl.progress().in_progress);
            mark_all_read_lbl.set_text(tr("Mark All Read"));
            mark_all_read.set_sensitive(has_accounts && has_unread);
            mark_all_done_lbl.set_text(tr("Mark All Done"));
            mark_all_done.set_sensitive(has_accounts && has_safe_done);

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

fn build_popover_section_title(text: &str) -> gtk4::Label {
    let lbl = gtk4::Label::new(Some(text));
    lbl.set_xalign(0.0);
    lbl.add_css_class("dimmed");
    lbl.add_css_class("caption-heading");
    lbl
}

fn append_group_radio_buttons(
    vbox: &gtk4::Box,
    controller: &AppController,
    popover: &gtk4::Popover,
    syncing: &Rc<Cell<bool>>,
) -> Vec<(GroupBy, gtk4::CheckButton)> {
    let group_modes = [
        GroupBy::Repository,
        GroupBy::Date,
        GroupBy::Account,
        GroupBy::SourceCategory,
        GroupBy::Urgency,
    ];
    let current_group = controller.engine().config().get().ui.group_by;
    let mut first_btn: Option<gtk4::CheckButton> = None;
    let mut btns = Vec::with_capacity(group_modes.len());

    for mode in group_modes {
        let btn = gtk4::CheckButton::with_label(i18n::group_by_label(mode));
        if let Some(ref first) = first_btn {
            btn.set_group(Some(first));
        } else {
            first_btn = Some(btn.clone());
        }
        btn.set_active(mode == current_group);
        let ctrl = controller.clone();
        let pop_weak = popover.downgrade();
        let sync_flag = Rc::clone(syncing);
        btn.connect_toggled(move |b| {
            if sync_flag.get() {
                return;
            }
            if b.is_active() {
                ctrl.set_group_by(mode);
                if let Some(pop) = pop_weak.upgrade() {
                    pop.popdown();
                }
            }
        });
        vbox.append(&btn);
        btns.push((mode, btn));
    }

    btns
}

fn append_sort_radio_buttons(
    vbox: &gtk4::Box,
    controller: &AppController,
    popover: &gtk4::Popover,
    syncing: &Rc<Cell<bool>>,
) -> Vec<(SortOrder, gtk4::CheckButton)> {
    let sort_modes = [
        SortOrder::Stabilized,
        SortOrder::UpdatedDesc,
        SortOrder::UpdatedAsc,
        SortOrder::UrgencyThenUpdated,
    ];
    let current_sort = controller.ui_state().sort_order;
    let mut first_btn: Option<gtk4::CheckButton> = None;
    let mut btns = Vec::with_capacity(sort_modes.len());

    for order in sort_modes {
        let btn = gtk4::CheckButton::with_label(i18n::sort_order_label(order));
        if let Some(ref first) = first_btn {
            btn.set_group(Some(first));
        } else {
            first_btn = Some(btn.clone());
        }
        btn.set_active(order == current_sort);
        let ctrl = controller.clone();
        let pop_weak = popover.downgrade();
        let sync_flag = Rc::clone(syncing);
        btn.connect_toggled(move |b| {
            if sync_flag.get() {
                return;
            }
            if b.is_active() {
                ctrl.set_sort_order(order);
                if let Some(pop) = pop_weak.upgrade() {
                    pop.popdown();
                }
            }
        });
        vbox.append(&btn);
        btns.push((order, btn));
    }

    btns
}

fn build_show_read_toggle(
    controller: &AppController,
    syncing: &Rc<Cell<bool>>,
) -> gtk4::CheckButton {
    let show_read_btn = gtk4::CheckButton::with_label(tr("Show Read"));
    show_read_btn.set_active(controller.ui_state().show_read);
    let ctrl = controller.clone();
    let sync_flag = Rc::clone(syncing);
    show_read_btn.connect_toggled(move |b| {
        if sync_flag.get() {
            return;
        }
        let active = b.is_active();
        let btn_weak = b.downgrade();
        let ctrl_err = ctrl.clone();
        let sync_err = Rc::clone(&sync_flag);
        ctrl.set_show_read(active, move |err| {
            ctrl_err.show_toast(err.message());
            if let Some(btn) = btn_weak.upgrade() {
                sync_err.set(true);
                btn.set_active(!active);
                sync_err.set(false);
            }
        });
    });
    show_read_btn
}

/// Quiet editorial group header: bespoke provider icon + title + dim count (crossfading on hover
/// into a quick Read/Done batch button over visible items) + full right-click context popover.
pub(super) fn build_group_header_widget(
    hdr: GroupHeaderData,
    accounts: &[Account],
    controller: AppController,
) -> gtk4::Box {
    let GroupHeaderData {
        key,
        group_by,
        title,
        container_display_name,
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
        controller.capabilities_for(aid).is_safe_for_auto_done()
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

    let demo_mode = controller.is_demo_mode();
    let display_title = match group_by {
        GroupBy::Date | GroupBy::Urgency | GroupBy::SourceCategory => {
            i18n::group_header_title(group_by, &key, &title, source_category)
        }
        GroupBy::Account => format_account_group_title_from_accounts(
            &title,
            has_duplicate_title,
            account_id.as_ref(),
            forge.as_ref(),
            accounts,
        ),
        _ => container_display_name.as_deref().map_or_else(
            || container_display_label(&title, container_kind, demo_mode).to_string(),
            |name| apply_demo_loopback_cleanup(name, demo_mode).to_string(),
        ),
    };
    let title_lbl = gtk4::Label::new(Some(&display_title));
    title_lbl.add_css_class("caption-heading");
    title_lbl.add_css_class("dimmed");
    title_lbl.set_xalign(0.0);
    title_lbl.set_hexpand(true);
    title_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
    header_box.append(&title_lbl);

    let (trailing_overlay, quick_btn) = build_trailing_count_overlay(
        unread_count,
        total_count,
        has_unread,
        has_safe_done,
        &unread_batches,
        &safe_done_batches,
        &controller,
    );
    header_box.append(&trailing_overlay);

    if let Some(btn) = quick_btn {
        let motion = gtk4::EventControllerMotion::new();
        let btn_enter = btn.downgrade();
        motion.connect_enter(move |_, _, _| {
            if let Some(b) = btn_enter.upgrade() {
                b.set_can_target(true);
            }
        });
        let btn_leave = btn.downgrade();
        motion.connect_leave(move |_| {
            if let Some(b) = btn_leave.upgrade() {
                b.set_can_target(false);
            }
        });
        header_box.add_controller(motion);
    }

    if has_unread || has_safe_done {
        let gesture = gtk4::GestureClick::new();
        gesture.set_button(3);
        let box_weak = header_box.downgrade();
        gesture.connect_released(move |g, _n, x, y| {
            g.set_state(gtk4::EventSequenceState::Claimed);
            let Some(box_ref) = box_weak.upgrade() else {
                return;
            };
            let pop = build_group_context_popover(
                unread_batches.clone(),
                safe_done_batches.clone(),
                controller.clone(),
            );
            present_context_popover(&box_ref, &pop, x, y);
        });
        header_box.add_controller(gesture);
    }

    header_box
}

fn build_trailing_count_overlay(
    unread_count: usize,
    total_count: usize,
    has_unread: bool,
    has_safe_done: bool,
    unread_batches: &[(AccountId, Vec<String>)],
    safe_done_batches: &[(AccountId, Vec<String>)],
    controller: &AppController,
) -> (gtk4::Overlay, Option<gtk4::Button>) {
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

    let quick_btn = if has_unread || has_safe_done {
        let (icon_name, tooltip, as_done, quick_batches) = if has_unread {
            (
                "fc-check-symbolic",
                tr("Mark Group as Read"),
                false,
                unread_batches.to_vec(),
            )
        } else {
            (
                "fc-done-symbolic",
                tr("Mark Group as Done"),
                true,
                safe_done_batches.to_vec(),
            )
        };
        let quick_btn = gtk4::Button::builder()
            .icon_name(icon_name)
            .tooltip_text(tooltip)
            .focusable(false)
            .can_target(false)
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
        trailing_overlay.set_measure_overlay(&quick_btn, true);
        Some(quick_btn)
    } else {
        None
    };

    (trailing_overlay, quick_btn)
}

pub(super) fn format_account_group_title_from_accounts(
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
    use chrono::Utc;
    use forgecue::{AuthMethod, AuthenticatedUser, PlatformKind};

    use super::*;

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

        let same_forge = [gh_cloud, gh_ghe.clone()];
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
