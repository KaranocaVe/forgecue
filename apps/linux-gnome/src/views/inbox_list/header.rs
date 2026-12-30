//! Reusable group header template, View Options popover, status banners, and inbox subtitle formatting.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use forgecue::{
    Account, AccountId, EngineStateSnapshot, ForgeKind, GroupBy, InboxStatus, SortOrder,
    SyncProgress,
};
use gtk4::prelude::*;
use libadwaita as adw;

use crate::i18n::{self, tr, tr_fmt, trc, trn};
use crate::icons;
use crate::model::{GroupHeaderData, InboxItemObject, InboxRow, filter_safe_done_batches};
use crate::state::AppController;
use crate::views::action_dispatcher::make_popover_action_button_with_label;
use crate::views::{apply_demo_loopback_cleanup, container_display_label};

use super::actions::{build_group_context_popover, present_context_popover};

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
        banner.set_title(i18n::error_description(err.kind));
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
            ctrl_err.show_toast(i18n::error_description(err.kind()));
            if let Some(btn) = btn_weak.upgrade() {
                sync_err.set(true);
                btn.set_active(!active);
                sync_err.set(false);
            }
        });
    });
    show_read_btn
}

/// Reusable quiet editorial section header widget template constructed once in `connect_setup`.
pub(super) struct GroupHeaderTemplate {
    pub(super) root: gtk4::Box,
    icon: gtk4::Image,
    title_lbl: gtk4::Label,
    count_lbl: gtk4::Label,
    quick_btn: gtk4::Button,
}

impl GroupHeaderTemplate {
    /// Construct the section header widget tree and wire hover, click, and context menu once.
    pub(super) fn new(
        controller: AppController,
        bound_item: Rc<RefCell<Option<InboxItemObject>>>,
    ) -> Self {
        let root = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
        root.add_css_class("fc-group-header");
        root.set_valign(gtk4::Align::Center);

        let icon = gtk4::Image::new();
        icon.set_pixel_size(14);
        icon.add_css_class("dimmed");
        icon.set_visible(false);
        root.append(&icon);

        let title_lbl = gtk4::Label::new(None);
        title_lbl.add_css_class("caption-heading");
        title_lbl.add_css_class("dimmed");
        title_lbl.set_xalign(0.0);
        title_lbl.set_hexpand(true);
        title_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        root.append(&title_lbl);

        let trailing_overlay = gtk4::Overlay::new();
        trailing_overlay.set_valign(gtk4::Align::Center);

        let count_lbl = gtk4::Label::new(None);
        count_lbl.add_css_class("caption");
        count_lbl.add_css_class("numeric");
        count_lbl.add_css_class("dimmed");
        count_lbl.add_css_class("fc-group-count");
        count_lbl.set_halign(gtk4::Align::End);
        count_lbl.set_valign(gtk4::Align::Center);
        count_lbl.set_width_chars(2);
        count_lbl.set_xalign(1.0);
        trailing_overlay.set_child(Some(&count_lbl));

        let quick_btn = gtk4::Button::builder()
            .icon_name("fc-check-symbolic")
            .focusable(false)
            .can_target(false)
            .visible(false)
            .halign(gtk4::Align::End)
            .valign(gtk4::Align::Center)
            .build();
        quick_btn.add_css_class("flat");
        quick_btn.add_css_class("circular");
        quick_btn.add_css_class("fc-group-action");
        trailing_overlay.add_overlay(&quick_btn);
        trailing_overlay.set_measure_overlay(&quick_btn, true);
        root.append(&trailing_overlay);

        wire_header_controllers(&root, &quick_btn, controller, bound_item);

        Self {
            root,
            icon,
            title_lbl,
            count_lbl,
            quick_btn,
        }
    }

    /// Rebind icon, title, unread count, CSS classes, and quick-action button state in place.
    pub(super) fn bind(
        &self,
        hdr: &GroupHeaderData,
        accounts: &[Account],
        controller: &AppController,
    ) {
        let (unread_batches, safe_done_batches) = compute_group_batches(hdr, controller);
        let has_unread = !unread_batches.is_empty();
        let has_safe_done = !safe_done_batches.is_empty();
        let has_action = has_unread || has_safe_done;

        if hdr.is_first {
            self.root.add_css_class("fc-group-header-first");
        } else {
            self.root.remove_css_class("fc-group-header-first");
        }
        if has_action {
            self.root.add_css_class("fc-group-has-action");
        } else {
            self.root.remove_css_class("fc-group-has-action");
        }

        if let Some(f) = &hdr.forge {
            self.icon.set_icon_name(Some(icons::forge_icon(f)));
            self.icon.set_visible(true);
        } else if let Some(cat) = hdr.source_category {
            self.icon
                .set_icon_name(Some(icons::source_category_icon(cat)));
            self.icon.set_visible(true);
        } else {
            self.icon.clear();
            self.icon.set_visible(false);
        }

        let display_title = resolve_group_display_title(hdr, accounts, controller.is_demo_mode());
        self.title_lbl.set_text(&display_title);

        let count_text = if hdr.unread_count > 0 {
            hdr.unread_count.to_string()
        } else {
            hdr.total_count.to_string()
        };
        self.count_lbl.set_text(&count_text);

        if has_unread {
            self.quick_btn.set_icon_name("fc-check-symbolic");
            self.quick_btn
                .set_tooltip_text(Some(tr("Mark Group as Read")));
            self.quick_btn.set_visible(true);
            let hovering = self.root.state_flags().contains(gtk4::StateFlags::PRELIGHT);
            self.quick_btn.set_can_target(hovering);
        } else if has_safe_done {
            self.quick_btn.set_icon_name("fc-done-symbolic");
            self.quick_btn
                .set_tooltip_text(Some(tr("Mark Group as Done")));
            self.quick_btn.set_visible(true);
            let hovering = self.root.state_flags().contains(gtk4::StateFlags::PRELIGHT);
            self.quick_btn.set_can_target(hovering);
        } else {
            self.quick_btn.set_visible(false);
            self.quick_btn.set_can_target(false);
        }
    }

    /// Clear transient hover targetability when recycled out of the viewport.
    pub(super) fn unbind(&self) {
        self.quick_btn.set_can_target(false);
    }
}

type GroupBatches = (Vec<(AccountId, Vec<String>)>, Vec<(AccountId, Vec<String>)>);

fn compute_group_batches(hdr: &GroupHeaderData, controller: &AppController) -> GroupBatches {
    let unread_batches: Vec<(AccountId, Vec<String>)> = hdr
        .unread_by_account
        .iter()
        .filter(|(_, ids)| !ids.is_empty())
        .cloned()
        .collect();
    let safe_done_batches = filter_safe_done_batches(&hdr.all_by_account, |aid| {
        controller.capabilities_for(aid).is_safe_for_auto_done()
    });
    (unread_batches, safe_done_batches)
}

fn extract_bound_group_batches(
    bound_item: &RefCell<Option<InboxItemObject>>,
    controller: &AppController,
) -> Option<GroupBatches> {
    let item = bound_item.borrow().clone()?;
    item.with_row(|row| match row {
        InboxRow::GroupHeader(hdr) => Some(compute_group_batches(hdr, controller)),
        InboxRow::Item(_) => None,
    })
    .flatten()
}

fn wire_header_controllers(
    root: &gtk4::Box,
    quick_btn: &gtk4::Button,
    controller: AppController,
    bound_item: Rc<RefCell<Option<InboxItemObject>>>,
) {
    {
        let ctrl = controller.clone();
        let bound_click = Rc::clone(&bound_item);
        quick_btn.connect_clicked(move |_| {
            let Some((unread_batches, safe_done_batches)) =
                extract_bound_group_batches(&bound_click, &ctrl)
            else {
                return;
            };
            if !unread_batches.is_empty() {
                ctrl.mark_batch(unread_batches, false);
            } else if !safe_done_batches.is_empty() {
                ctrl.mark_batch(safe_done_batches, true);
            }
        });
    }

    let motion = gtk4::EventControllerMotion::new();
    {
        let btn_enter = quick_btn.downgrade();
        motion.connect_enter(move |_, _, _| {
            if let Some(btn) = btn_enter.upgrade()
                && btn.is_visible()
            {
                btn.set_can_target(true);
            }
        });
        let btn_leave = quick_btn.downgrade();
        motion.connect_leave(move |_| {
            if let Some(btn) = btn_leave.upgrade() {
                btn.set_can_target(false);
            }
        });
    }
    root.add_controller(motion);

    let gesture = gtk4::GestureClick::new();
    gesture.set_button(3);
    let box_weak = root.downgrade();
    gesture.connect_released(move |g, _n, x, y| {
        let Some((unread_batches, safe_done_batches)) =
            extract_bound_group_batches(&bound_item, &controller)
        else {
            return;
        };
        if unread_batches.is_empty() && safe_done_batches.is_empty() {
            return;
        }
        g.set_state(gtk4::EventSequenceState::Claimed);
        let Some(box_ref) = box_weak.upgrade() else {
            return;
        };
        let pop =
            build_group_context_popover(unread_batches, safe_done_batches, controller.clone());
        present_context_popover(&box_ref, &pop, x, y);
    });
    root.add_controller(gesture);
}

fn resolve_group_display_title(
    hdr: &GroupHeaderData,
    accounts: &[Account],
    demo_mode: bool,
) -> String {
    match hdr.group_by {
        GroupBy::Date | GroupBy::Urgency | GroupBy::SourceCategory => {
            i18n::group_header_title(hdr.group_by, &hdr.key, &hdr.title, hdr.source_category)
        }
        GroupBy::Account => format_account_group_title_from_accounts(
            &hdr.title,
            hdr.has_duplicate_title,
            hdr.account_id.as_ref(),
            hdr.forge.as_ref(),
            accounts,
        ),
        _ => hdr.container_display_name.as_deref().map_or_else(
            || container_display_label(&hdr.title, hdr.container_kind, demo_mode).to_string(),
            |name| apply_demo_loopback_cleanup(name, demo_mode).to_string(),
        ),
    }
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
