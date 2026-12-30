//! Accounts preferences tab and native `adw::NavigationPage` per-account detail subpages.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use forgecue::{Account, AuthMethod, EngineStateSnapshot};
use gtk4::gio;
use gtk4::glib;
use gtk4::prelude::*;
use libadwaita as adw;
use libadwaita::prelude::*;

use crate::i18n::{self, tr, tr_fmt};
use crate::icons;
use crate::runtime;
use crate::state::{AppController, plain_toast};

use super::{attach_config_status_banner, notifications};

pub(super) fn build_accounts_page(
    controller: AppController,
    dialog_weak: glib::WeakRef<adw::PreferencesDialog>,
    on_open_add_account: Rc<dyn Fn()>,
) -> (adw::PreferencesPage, Rc<dyn Fn()>) {
    let page = adw::PreferencesPage::builder()
        .name("accounts")
        .title(tr("Accounts"))
        .icon_name("fc-user-symbolic")
        .build();

    let snap = controller.snapshot();
    let _ = attach_config_status_banner(&page, &snap.config_status);

    let accounts_group = adw::PreferencesGroup::builder()
        .title(glib::markup_escape_text(tr("Connected Accounts")))
        .description(glib::markup_escape_text(tr(
            "Select an account to manage alert policy, OAuth scopes, and shortcuts",
        )))
        .build();

    let tracked_rows: Rc<RefCell<Vec<gtk4::Widget>>> = Rc::new(RefCell::new(Vec::new()));
    let self_weak: Rc<RefCell<Weak<dyn Fn()>>> = Rc::new(RefCell::new(Weak::<fn()>::new()));

    let rebuild_accounts: Rc<dyn Fn()> = {
        let ctrl = controller;
        let dlg_weak_cb = dialog_weak;
        let group_weak = accounts_group.downgrade();
        let rows_ref = Rc::clone(&tracked_rows);
        let open_add = on_open_add_account;
        let weak_slot = Rc::clone(&self_weak);

        Rc::new(move || {
            let Some(group) = group_weak.upgrade() else {
                return;
            };
            let old_rows = std::mem::take(&mut *rows_ref.borrow_mut());
            for w in old_rows {
                group.remove(&w);
            }

            let trigger_rebuild: Rc<dyn Fn()> = {
                let ws = Rc::clone(&weak_slot);
                Rc::new(move || {
                    let maybe_cb = ws.borrow().upgrade();
                    if let Some(cb) = maybe_cb {
                        cb();
                    }
                })
            };

            let new_widgets =
                populate_accounts_rows(&group, &ctrl, &dlg_weak_cb, &open_add, &trigger_rebuild);
            *rows_ref.borrow_mut() = new_widgets;
        })
    };

    *self_weak.borrow_mut() = Rc::downgrade(&rebuild_accounts);
    rebuild_accounts();
    page.add(&accounts_group);
    (page, rebuild_accounts)
}

fn populate_accounts_rows(
    group: &adw::PreferencesGroup,
    ctrl: &AppController,
    dlg_weak: &glib::WeakRef<adw::PreferencesDialog>,
    open_add: &Rc<dyn Fn()>,
    trigger_rebuild: &Rc<dyn Fn()>,
) -> Vec<gtk4::Widget> {
    let mut new_widgets: Vec<gtk4::Widget> = Vec::new();
    let snap = ctrl.snapshot();
    let accounts = ctrl.engine().accounts().list();

    if accounts.is_empty() {
        let empty = adw::ActionRow::builder()
            .title(tr("No accounts connected"))
            .subtitle(tr(
                "Add GitHub, GitLab, Sentry, Gotify, or Atom/RSS feeds to begin",
            ))
            .use_markup(false)
            .build();
        group.add(&empty);
        new_widgets.push(empty.upcast());
    } else {
        for account in accounts {
            let row = build_account_list_row(&account, &snap, ctrl, dlg_weak, trigger_rebuild);
            group.add(&row);
            new_widgets.push(row.upcast());
        }
    }

    let add_row = adw::ButtonRow::builder()
        .title(tr("Add Account…"))
        .start_icon_name("fc-add-symbolic")
        .use_markup(false)
        .build();
    {
        let cb = Rc::clone(open_add);
        let d_weak = dlg_weak.clone();
        add_row.connect_activated(move |_| {
            if let Some(dlg) = d_weak.upgrade() {
                dlg.close();
            }
            cb();
        });
    }
    group.add(&add_row);
    new_widgets.push(add_row.upcast());

    new_widgets
}

fn build_account_list_row(
    account: &Account,
    snap: &EngineStateSnapshot,
    ctrl: &AppController,
    dlg_weak: &glib::WeakRef<adw::PreferencesDialog>,
    trigger_rebuild: &Rc<dyn Fn()>,
) -> adw::ActionRow {
    let bucket = snap
        .account_notifications
        .iter()
        .find(|b| b.account_id == account.id);
    let has_error = bucket.is_some_and(|b| b.error.is_some() || b.sso_required);
    let error_tip = bucket.and_then(|b| {
        if b.sso_required {
            Some(tr("SAML SSO authorization required").to_string())
        } else {
            b.error
                .as_ref()
                .map(|e| i18n::error_description(e.kind).to_string())
        }
    });

    let subtitle = format!(
        "{} · {}",
        account.display_hostname(),
        i18n::auth_method_label(account.method)
    );
    let row = adw::ActionRow::builder()
        .title(account.display_handle())
        .subtitle(&subtitle)
        .use_markup(false)
        .activatable(true)
        .build();

    let icon = gtk4::Image::from_icon_name(icons::forge_icon(&account.forge));
    icon.set_pixel_size(18);
    row.add_prefix(&icon);

    if account.position == 0 {
        let primary_lbl = gtk4::Label::new(Some(tr("Primary")));
        primary_lbl.add_css_class("caption-heading");
        primary_lbl.add_css_class("fc-icon-accent");
        primary_lbl.set_valign(gtk4::Align::Center);
        row.add_suffix(&primary_lbl);
    }
    if has_error {
        let err_icon = gtk4::Image::from_icon_name("fc-error-symbolic");
        err_icon.set_pixel_size(14);
        err_icon.add_css_class("fc-icon-error");
        if let Some(tip) = error_tip {
            err_icon.set_tooltip_text(Some(&tip));
        }
        row.add_suffix(&err_icon);
    }

    let chevron = gtk4::Image::from_icon_name("fc-arrow-right-symbolic");
    chevron.add_css_class("dimmed");
    row.add_suffix(&chevron);

    let c2 = ctrl.clone();
    let d_weak = dlg_weak.clone();
    let aid = account.id.clone();
    let on_changed = Rc::clone(trigger_rebuild);
    row.connect_activated(move |_| {
        let Some(fresh_acct) = c2.engine().accounts().get(&aid) else {
            on_changed();
            return;
        };
        let Some(dlg) = d_weak.upgrade() else {
            return;
        };
        let subpage = build_account_detail_subpage(
            &fresh_acct,
            c2.clone(),
            d_weak.clone(),
            Rc::clone(&on_changed),
        );
        dlg.push_subpage(&subpage);
    });
    row
}

/// Native `adw::NavigationPage` pushed via `dialog.push_subpage(...)` for per-account management.
pub(super) fn build_account_detail_subpage(
    account: &Account,
    controller: AppController,
    dialog_weak: glib::WeakRef<adw::PreferencesDialog>,
    on_accounts_changed: Rc<dyn Fn()>,
) -> adw::NavigationPage {
    let toolbar = adw::ToolbarView::new();
    let header = adw::HeaderBar::new();
    toolbar.add_top_bar(&header);

    let nav_page = adw::NavigationPage::builder()
        .title(account.display_handle())
        .child(&toolbar)
        .build();

    populate_account_detail_content(
        &toolbar,
        &nav_page,
        account,
        controller,
        dialog_weak,
        on_accounts_changed,
    );

    nav_page
}

fn populate_account_detail_content(
    toolbar: &adw::ToolbarView,
    nav_page: &adw::NavigationPage,
    account: &Account,
    controller: AppController,
    dialog_weak: glib::WeakRef<adw::PreferencesDialog>,
    on_accounts_changed: Rc<dyn Fn()>,
) {
    nav_page.set_title(&account.display_handle());
    let pref_page = adw::PreferencesPage::new();

    if let Some(status_group) = build_account_status_group(
        toolbar,
        nav_page,
        account,
        &controller,
        &dialog_weak,
        &on_accounts_changed,
    ) {
        pref_page.add(&status_group);
    }

    pref_page.add(&notifications::build_account_alerts_group(
        account,
        &controller,
        &dialog_weak,
        Rc::clone(&on_accounts_changed),
    ));
    pref_page.add(&build_auth_and_scopes_group(
        account,
        &controller,
        &dialog_weak,
    ));
    pref_page.add(&build_quick_links_group(
        toolbar,
        nav_page,
        account,
        &controller,
        &dialog_weak,
        &on_accounts_changed,
    ));
    pref_page.add(&build_remove_account_group(
        account,
        controller,
        dialog_weak,
        on_accounts_changed,
    ));

    toolbar.set_content(Some(&pref_page));
}

fn build_account_status_group(
    toolbar: &adw::ToolbarView,
    nav_page: &adw::NavigationPage,
    account: &Account,
    controller: &AppController,
    dialog_weak: &glib::WeakRef<adw::PreferencesDialog>,
    on_accounts_changed: &Rc<dyn Fn()>,
) -> Option<adw::PreferencesGroup> {
    let snap = controller.snapshot();
    let bucket = snap
        .account_notifications
        .iter()
        .find(|b| b.account_id == account.id)?;
    if !bucket.sso_required && bucket.error.is_none() {
        return None;
    }

    let group = adw::PreferencesGroup::builder()
        .title(glib::markup_escape_text(tr("Account Status")))
        .build();

    let (title, subtitle) = if bucket.sso_required {
        let sub = bucket.error.as_ref().map_or_else(
            || {
                tr("Authorize this token for your organization in your provider’s token settings")
                    .to_string()
            },
            |e| i18n::error_description(e.kind).to_string(),
        );
        (tr("SAML SSO authorization required"), sub)
    } else if let Some(err) = &bucket.error {
        (
            tr("Sync Error"),
            i18n::error_description(err.kind).to_string(),
        )
    } else {
        return None;
    };

    let status_row = adw::ActionRow::builder()
        .title(title)
        .subtitle(&subtitle)
        .subtitle_selectable(true)
        .use_markup(false)
        .build();
    let err_icon = gtk4::Image::from_icon_name("fc-error-symbolic");
    err_icon.set_pixel_size(18);
    err_icon.add_css_class("fc-icon-error");
    status_row.add_prefix(&err_icon);

    let retry_btn = gtk4::Button::builder()
        .label(tr("Retry"))
        .valign(gtk4::Align::Center)
        .build();
    {
        let ctrl = controller.clone();
        let aid = account.id.clone();
        let dlg_weak = dialog_weak.clone();
        let tb_weak = toolbar.downgrade();
        let np_weak = nav_page.downgrade();
        let on_changed = Rc::clone(on_accounts_changed);
        retry_btn.connect_clicked(move |btn| {
            btn.set_sensitive(false);
            let btn_weak = btn.downgrade();
            let engine = ctrl.engine().clone();
            let c2 = ctrl.clone();
            let d_weak = dlg_weak.clone();
            let tb2 = tb_weak.clone();
            let np2 = np_weak.clone();
            let id = aid.clone();
            let id_lookup = aid.clone();
            let refresh_accts = Rc::clone(&on_changed);
            runtime::run_on_tokio_then_glib(
                async move {
                    engine
                        .notifications()
                        .refresh_account(&id, true, None)
                        .await
                },
                move |res| {
                    c2.notify_listeners();
                    let Some(dlg) = d_weak.upgrade() else {
                        return;
                    };
                    refresh_accts();
                    match res {
                        Ok(()) => {
                            if let (Some(tb), Some(np), Some(fresh_acct)) = (
                                tb2.upgrade(),
                                np2.upgrade(),
                                c2.engine().accounts().get(&id_lookup),
                            ) {
                                populate_account_detail_content(
                                    &tb,
                                    &np,
                                    &fresh_acct,
                                    c2,
                                    d_weak,
                                    refresh_accts,
                                );
                            } else if let Some(b) = btn_weak.upgrade() {
                                b.set_sensitive(true);
                            }
                        }
                        Err(err) => {
                            if let Some(b) = btn_weak.upgrade() {
                                b.set_sensitive(true);
                            }
                            dlg.add_toast(plain_toast(i18n::error_description(err.kind())));
                        }
                    }
                },
            );
        });
    }
    status_row.add_suffix(&retry_btn);
    group.add(&status_row);
    Some(group)
}

fn build_auth_and_scopes_group(
    account: &Account,
    controller: &AppController,
    dialog_weak: &glib::WeakRef<adw::PreferencesDialog>,
) -> adw::PreferencesGroup {
    let auth_group = adw::PreferencesGroup::builder()
        .title(glib::markup_escape_text(tr("Authentication & Scopes")))
        .build();

    auth_group.add(&make_property_row(tr("Host"), &account.display_hostname()));
    auth_group.add(&make_property_row(
        tr("Platform"),
        i18n::platform_label(&account.platform),
    ));
    auth_group.add(&make_property_row(
        tr("Authentication Method"),
        i18n::auth_method_label(account.method),
    ));

    if let Ok(scope_status) = controller.engine().capabilities().scope_status(&account.id)
        && scope_status.applicable
    {
        append_scope_status_rows(&auth_group, account, &scope_status, dialog_weak);
    }

    auth_group
}

fn format_gh_refresh_command(hostname: &str, scopes: &str) -> String {
    let host = hostname.trim();
    if host.is_empty() || host.eq_ignore_ascii_case("github.com") {
        format!("gh auth refresh -s {scopes}")
    } else {
        format!("gh auth refresh -h {host} -s {scopes}")
    }
}

fn append_scope_status_rows(
    auth_group: &adw::PreferencesGroup,
    account: &Account,
    scope_status: &forgecue::OAuthScopeStatus,
    dialog_weak: &glib::WeakRef<adw::PreferencesDialog>,
) {
    let is_cli = scope_status.externally_managed_cli || account.method == AuthMethod::GitHubCli;
    let host = account.display_hostname();
    let (status_sub, status_txt, sem_cls, cli_cmd) = if !scope_status.has_required {
        let cmd = is_cli.then(|| format_gh_refresh_command(&host, "notifications,read:user,repo"));
        (
            tr_fmt(
                tr("Missing required scopes: {scopes}"),
                &[("scopes", &scope_status.missing_required.join(", "))],
            ),
            tr("Missing Required"),
            "fc-icon-error",
            cmd,
        )
    } else if !scope_status.has_recommended {
        let cmd = is_cli.then(|| format_gh_refresh_command(&host, "repo"));
        (
            tr_fmt(
                tr("Recommended scope missing: {scopes}"),
                &[("scopes", &scope_status.missing_recommended.join(", "))],
            ),
            tr("Partial Scopes"),
            "fc-icon-warning",
            cmd,
        )
    } else {
        let sub = if scope_status.granted.is_empty() {
            tr("All required scopes verified").to_string()
        } else {
            scope_status.granted.join(", ")
        };
        (sub, tr("Healthy"), "fc-icon-success", None)
    };

    let scope_row = make_property_row(tr("OAuth Scopes"), &status_sub);
    let scope_lbl = gtk4::Label::new(Some(status_txt));
    scope_lbl.add_css_class("caption-heading");
    scope_lbl.add_css_class(sem_cls);
    scope_lbl.set_valign(gtk4::Align::Center);
    scope_row.add_suffix(&scope_lbl);
    auth_group.add(&scope_row);

    if let Some(cmd) = cli_cmd {
        let cmd_row = make_property_row(tr("Refresh CLI Scopes"), &cmd);
        cmd_row.add_css_class("fc-mono-value");
        let copy_btn = gtk4::Button::builder()
            .icon_name("fc-copy-symbolic")
            .tooltip_text(tr("Copy Command"))
            .valign(gtk4::Align::Center)
            .build();
        copy_btn.add_css_class("flat");
        let d_weak = dialog_weak.clone();
        copy_btn.connect_clicked(move |btn| {
            btn.clipboard().set_text(&cmd);
            if let Some(dlg) = d_weak.upgrade() {
                dlg.add_toast(plain_toast(tr("Command copied")));
            }
        });
        cmd_row.add_suffix(&copy_btn);
        auth_group.add(&cmd_row);
    }
}

fn build_quick_links_group(
    toolbar: &adw::ToolbarView,
    nav_page: &adw::NavigationPage,
    account: &Account,
    controller: &AppController,
    dialog_weak: &glib::WeakRef<adw::PreferencesDialog>,
    on_accounts_changed: &Rc<dyn Fn()>,
) -> adw::PreferencesGroup {
    let links_group = adw::PreferencesGroup::builder()
        .title(glib::markup_escape_text(tr("Quick Links & Maintenance")))
        .build();

    let refresh_row = adw::ActionRow::builder()
        .title(tr("Refresh Account Metadata"))
        .subtitle(tr("Re-verify handle, scopes, and platform version"))
        .use_markup(false)
        .activatable(true)
        .build();
    let ref_icon = gtk4::Image::from_icon_name("fc-refresh-symbolic");
    ref_icon.add_css_class("dimmed");
    refresh_row.add_suffix(&ref_icon);
    {
        let ctrl = controller.clone();
        let aid = account.id.clone();
        let dlg_weak = dialog_weak.clone();
        let on_changed = Rc::clone(on_accounts_changed);
        let tb_weak = toolbar.downgrade();
        let np_weak = nav_page.downgrade();
        refresh_row.connect_activated(move |row| {
            row.set_sensitive(false);
            let row_weak = row.downgrade();
            let engine = ctrl.engine().clone();
            let c2 = ctrl.clone();
            let d_weak = dlg_weak.clone();
            let id = aid.clone();
            let id_lookup = aid.clone();
            let refresh_accts = Rc::clone(&on_changed);
            let tb2 = tb_weak.clone();
            let np2 = np_weak.clone();
            runtime::run_on_tokio_then_glib(
                async move { engine.accounts().refresh_metadata(&id, None).await },
                move |res| match res {
                    Ok(_) => {
                        c2.notify_listeners();
                        let Some(dlg) = d_weak.upgrade() else {
                            return;
                        };
                        refresh_accts();
                        if let (Some(tb), Some(np), Some(fresh_acct)) = (
                            tb2.upgrade(),
                            np2.upgrade(),
                            c2.engine().accounts().get(&id_lookup),
                        ) {
                            populate_account_detail_content(
                                &tb,
                                &np,
                                &fresh_acct,
                                c2,
                                d_weak,
                                refresh_accts,
                            );
                        } else if let Some(r) = row_weak.upgrade() {
                            r.set_sensitive(true);
                        }
                        dlg.add_toast(plain_toast(tr("Account metadata refreshed")));
                    }
                    Err(e) => {
                        if let Some(r) = row_weak.upgrade() {
                            r.set_sensitive(true);
                        }
                        if let Some(dlg) = d_weak.upgrade() {
                            dlg.add_toast(plain_toast(i18n::error_description(e.kind())));
                        }
                    }
                },
            );
        });
    }
    links_group.add(&refresh_row);

    if let Ok(urls) = controller.engine().capabilities().web_urls(&account.id) {
        let shortcuts = [
            urls.notifications
                .map(|u| (tr("Open Notifications Page"), u.to_string())),
            urls.profile.map(|u| (tr("Open Profile"), u.to_string())),
            urls.pull_requests
                .map(|u| (tr("Open Pull Requests"), u.to_string())),
            urls.issues.map(|u| (tr("Open Issues"), u.to_string())),
            urls.pat_settings
                .map(|u| (tr("Manage Access Tokens"), u.to_string())),
        ];
        for (label, url) in shortcuts.into_iter().flatten() {
            let row = adw::ActionRow::builder()
                .title(label)
                .use_markup(false)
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

    links_group
}

fn build_remove_account_group(
    account: &Account,
    ctrl: AppController,
    dlg_weak: glib::WeakRef<adw::PreferencesDialog>,
    on_changed: Rc<dyn Fn()>,
) -> adw::PreferencesGroup {
    let danger_group = adw::PreferencesGroup::new();
    let remove_row = adw::ButtonRow::builder()
        .title(tr("Remove Account…"))
        .use_markup(false)
        .build();
    remove_row.add_css_class("destructive-action");

    let aid = account.id.clone();
    let handle = account.display_handle();
    remove_row.connect_activated(move |_| {
        let Some(dlg) = dlg_weak.upgrade() else {
            return;
        };
        let body = tr_fmt(
            tr("Stored credentials and cached notifications will be removed for {account}."),
            &[("account", &handle)],
        );
        let confirm = adw::AlertDialog::new(Some(tr("Remove Account?")), Some(&body));
        confirm.add_responses(&[("cancel", tr("Cancel")), ("remove", tr("Remove Account"))]);
        confirm.set_response_appearance("remove", adw::ResponseAppearance::Destructive);
        confirm.set_default_response(Some("cancel"));
        confirm.set_close_response("cancel");

        let c2 = ctrl.clone();
        let id2 = aid.clone();
        let d2_weak = dlg_weak.clone();
        let refresh_accts = Rc::clone(&on_changed);
        confirm.choose(Some(&dlg), gio::Cancellable::NONE, move |resp| {
            if resp == "remove" {
                let engine = c2.engine().clone();
                let c3 = c2.clone();
                let d3_weak = d2_weak.clone();
                let id3 = id2.clone();
                let refresh3 = Rc::clone(&refresh_accts);
                runtime::run_on_tokio_then_glib(
                    async move { engine.accounts().remove(&id3).await },
                    move |res| match res {
                        Ok(_) => {
                            c3.notify_listeners();
                            if let Some(d3) = d3_weak.upgrade() {
                                d3.pop_subpage();
                                refresh3();
                                d3.add_toast(plain_toast(tr("Account removed")));
                            }
                        }
                        Err(err) => {
                            if let Some(d3) = d3_weak.upgrade() {
                                d3.add_toast(plain_toast(i18n::error_description(err.kind())));
                            }
                        }
                    },
                );
            }
        });
    });

    danger_group.add(&remove_row);
    danger_group
}

fn make_property_row(title: &str, subtitle: &str) -> adw::ActionRow {
    let row = adw::ActionRow::builder()
        .title(title)
        .subtitle(subtitle)
        .subtitle_selectable(true)
        .use_markup(false)
        .build();
    row.add_css_class("property");
    row
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gh_refresh_command_includes_hostname_flag_for_enterprise_hosts() {
        assert_eq!(
            format_gh_refresh_command("github.com", "repo"),
            "gh auth refresh -s repo"
        );
        assert_eq!(
            format_gh_refresh_command("GitHub.COM", "notifications,read:user,repo"),
            "gh auth refresh -s notifications,read:user,repo"
        );
        assert_eq!(
            format_gh_refresh_command("ghe.corp.example", "repo"),
            "gh auth refresh -h ghe.corp.example -s repo"
        );
    }
}
