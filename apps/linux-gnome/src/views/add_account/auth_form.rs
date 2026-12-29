//! Token / Basic / Public URL enrollment form and GitHub CLI (`gh`) account discovery form.

use std::cell::RefCell;
use std::rc::Rc;

use forgecue::{
    AuthMethod, CancellationToken, CredentialRequirement, DiscoveredGhCliAccount,
    GitHubCliIdentity, ProviderDescriptor, SecretToken,
};
use gtk4::prelude::*;
use libadwaita as adw;
use libadwaita::prelude::*;

use crate::i18n::{self, tr, tr_fmt};
use crate::runtime;
use crate::state::AppController;

use super::{replace_active_token, set_error};

pub(super) fn build_token_or_public_form(
    controller: AppController,
    desc: ProviderDescriptor,
    dialog: adw::Dialog,
    status_lbl: gtk4::Label,
    active_cancel: Rc<RefCell<Option<CancellationToken>>>,
) -> gtk4::Box {
    let vbox = gtk4::Box::new(gtk4::Orientation::Vertical, 14);
    let (group, host_row, fixed_host, user_row, token_row) = build_connection_group(&desc);
    vbox.append(&group);

    if let Some(example) = host_example_hint(&desc) {
        let hint_text = tr_fmt(tr("Example: {example}"), &[("example", example)]);
        let hint_lbl = gtk4::Label::new(Some(&hint_text));
        hint_lbl.add_css_class("caption");
        hint_lbl.add_css_class("dimmed");
        hint_lbl.set_xalign(0.0);
        hint_lbl.set_margin_start(4);
        hint_lbl.set_wrap(true);
        hint_lbl.set_selectable(true);
        vbox.append(&hint_lbl);
    }

    let submit_row = gtk4::Box::new(gtk4::Orientation::Horizontal, 10);
    submit_row.set_halign(gtk4::Align::Center);
    submit_row.set_valign(gtk4::Align::Center);
    submit_row.set_margin_top(6);

    let spinner = adw::Spinner::new();
    spinner.set_visible(false);
    submit_row.append(&spinner);

    let connect_btn = gtk4::Button::builder().label(tr("Connect")).build();
    connect_btn.add_css_class("pill");
    connect_btn.add_css_class("suggested-action");

    wire_enter_to_click(host_row.as_ref(), &connect_btn);
    wire_enter_to_click(user_row.as_ref(), &connect_btn);
    {
        let btn = connect_btn.clone();
        token_row.connect_entry_activated(move |_| {
            if btn.is_sensitive() {
                btn.emit_clicked();
            }
        });
    }

    connect_btn.connect_clicked(move |btn| {
        submit_token_form(
            btn,
            &controller,
            &dialog,
            &desc,
            host_row.as_ref(),
            &fixed_host,
            user_row.as_ref(),
            &token_row,
            &status_lbl,
            &spinner,
            &active_cancel,
        );
    });

    submit_row.append(&connect_btn);
    vbox.append(&submit_row);
    vbox
}

fn build_connection_group(
    desc: &ProviderDescriptor,
) -> (
    adw::PreferencesGroup,
    Option<adw::EntryRow>,
    String,
    Option<adw::EntryRow>,
    adw::PasswordEntryRow,
) {
    let group = adw::PreferencesGroup::builder()
        .title(tr("Connection Details"))
        .description(match desc.credential_requirement {
            CredentialRequirement::Optional => tr("Leave credentials blank for public feeds or topics, or provide a token for private sources"),
            CredentialRequirement::BasicRequired => tr("Enter your account username or email together with an app password or API token"),
            CredentialRequirement::TokenWithOptionalUsername => tr("Provide a token. Add a username only when using HTTP Basic Auth or admin API keys"),
            _ => tr("Credentials are stored securely in your system keyring and never written to config.json"),
        })
        .build();

    let host_title = if desc.credential_requirement == CredentialRequirement::Optional {
        tr("URL or Hostname")
    } else {
        tr("Hostname / Instance URL")
    };
    let fixed_host = initial_host_text(desc).to_string();
    let host_row = if desc.hostname_editable {
        let row = adw::EntryRow::builder()
            .title(host_title)
            .text(&fixed_host)
            .build();
        if let Some(example) = host_example_hint(desc) {
            row.set_tooltip_text(Some(example));
        }
        group.add(&row);
        Some(row)
    } else {
        let row = adw::ActionRow::builder()
            .title(host_title)
            .subtitle(&fixed_host)
            .subtitle_selectable(true)
            .use_markup(false)
            .build();
        row.add_css_class("property");
        group.add(&row);
        None
    };

    let show_username = matches!(
        desc.credential_requirement,
        CredentialRequirement::BasicRequired
            | CredentialRequirement::TokenWithOptionalUsername
            | CredentialRequirement::Optional
    );
    let user_row = show_username.then(|| {
        let title = if desc.credential_requirement == CredentialRequirement::BasicRequired {
            tr("Username / Email")
        } else {
            tr("Username (optional)")
        };
        let r = adw::EntryRow::builder().title(title).build();
        group.add(&r);
        r
    });

    let token_title = if desc.credential_requirement == CredentialRequirement::Optional {
        tr("Access Token (optional)")
    } else {
        tr("Personal Access Token / API Key")
    };
    let token_row = adw::PasswordEntryRow::builder().title(token_title).build();
    group.add(&token_row);

    (group, host_row, fixed_host, user_row, token_row)
}

fn wire_enter_to_click(row: Option<&adw::EntryRow>, btn: &gtk4::Button) {
    if let Some(entry_row) = row {
        let btn_c = btn.clone();
        entry_row.connect_entry_activated(move |_| {
            if btn_c.is_sensitive() {
                btn_c.emit_clicked();
            }
        });
    }
}

#[allow(clippy::too_many_arguments)]
fn submit_token_form(
    btn: &gtk4::Button,
    ctrl: &AppController,
    dlg: &adw::Dialog,
    desc: &ProviderDescriptor,
    host_row: Option<&adw::EntryRow>,
    fixed_host: &str,
    user_row: Option<&adw::EntryRow>,
    token_row: &adw::PasswordEntryRow,
    status_lbl: &gtk4::Label,
    spinner: &adw::Spinner,
    active_cancel: &RefCell<Option<CancellationToken>>,
) {
    let host = host_row.map_or_else(|| fixed_host.to_string(), |e| e.text().trim().to_string());
    let secret_input = token_row.text().trim().to_string();
    let username = user_row
        .map(|u| u.text().trim().to_string())
        .filter(|s| !s.is_empty());

    if host.is_empty() {
        set_error(status_lbl, tr("Please enter a hostname or URL"));
        return;
    }
    if desc.credential_requirement != CredentialRequirement::Optional && secret_input.is_empty() {
        set_error(status_lbl, tr("Please enter an access token"));
        return;
    }
    if desc.credential_requirement == CredentialRequirement::BasicRequired && username.is_none() {
        set_error(status_lbl, tr("This provider requires a username or email"));
        return;
    }

    status_lbl.set_visible(false);
    btn.set_sensitive(false);
    spinner.set_visible(true);

    let cancel = replace_active_token(active_cancel);
    let cancel_check = cancel.clone();
    let engine = ctrl.engine().clone();
    let forge = desc.forge.clone();
    let is_public =
        desc.credential_requirement == CredentialRequirement::Optional && secret_input.is_empty();
    let c2 = ctrl.clone();
    let d2 = dlg.clone();
    let b2 = btn.clone();
    let sp2 = spinner.clone();
    let st2 = status_lbl.clone();

    runtime::run_on_tokio_then_glib(
        async move {
            let res = if is_public {
                engine
                    .accounts()
                    .add_public(forge, &host, Some(&cancel))
                    .await
            } else {
                engine
                    .accounts()
                    .add_personal_access_token(
                        forge,
                        &host,
                        SecretToken::from(secret_input),
                        username,
                        Some(&cancel),
                    )
                    .await
            };
            if let Ok(ref acct) = res {
                let _ = engine
                    .notifications()
                    .refresh_account(&acct.id, true, Some(&cancel))
                    .await;
            }
            res
        },
        move |res| {
            sp2.set_visible(false);
            b2.set_sensitive(true);
            match res {
                Ok(acct) => {
                    c2.notify_listeners();
                    d2.close();
                    c2.show_toast(&tr_fmt(
                        tr("Connected {account}"),
                        &[("account", &acct.display_handle())],
                    ));
                }
                Err(err) => {
                    if !cancel_check.is_cancelled() {
                        set_error(&st2, err.message());
                    }
                }
            }
        },
    );
}

pub(super) fn build_gh_cli_form(
    controller: AppController,
    desc: &ProviderDescriptor,
    dialog: adw::Dialog,
    status_lbl: gtk4::Label,
    active_cancel: Rc<RefCell<Option<CancellationToken>>>,
) -> gtk4::Box {
    let vbox = gtk4::Box::new(gtk4::Orientation::Vertical, 14);

    let group = adw::PreferencesGroup::builder()
        .title(tr("GitHub CLI (gh) Discovery"))
        .description(tr(
            "Reuse an existing authenticated gh CLI session without storing another static token",
        ))
        .build();

    let host_row = adw::EntryRow::builder()
        .title(tr("GitHub Hostname"))
        .text(desc.default_hostname.as_deref().unwrap_or("github.com"))
        .build();
    group.add(&host_row);
    vbox.append(&group);

    let discover_row = gtk4::Box::new(gtk4::Orientation::Horizontal, 10);
    discover_row.set_halign(gtk4::Align::Center);
    discover_row.set_valign(gtk4::Align::Center);
    discover_row.set_margin_top(6);

    let discover_spinner = adw::Spinner::new();
    discover_spinner.set_visible(false);
    discover_row.append(&discover_spinner);

    let discover_btn = gtk4::Button::builder()
        .label(tr("Discover gh Accounts"))
        .build();
    discover_btn.add_css_class("pill");
    discover_btn.add_css_class("suggested-action");
    discover_row.append(&discover_btn);
    vbox.append(&discover_row);

    wire_enter_to_click(Some(&host_row), &discover_btn);

    let results_list = gtk4::ListBox::new();
    results_list.add_css_class("boxed-list");
    results_list.set_selection_mode(gtk4::SelectionMode::None);
    results_list.set_visible(false);
    vbox.append(&results_list);

    discover_btn.connect_clicked(move |btn| {
        run_gh_cli_discovery(
            btn,
            &host_row,
            &controller,
            &dialog,
            &status_lbl,
            &results_list,
            &discover_spinner,
            &active_cancel,
        );
    });

    vbox
}

#[allow(clippy::too_many_arguments)]
fn run_gh_cli_discovery(
    btn: &gtk4::Button,
    host_row: &adw::EntryRow,
    ctrl: &AppController,
    dlg: &adw::Dialog,
    status_lbl: &gtk4::Label,
    list: &gtk4::ListBox,
    spinner: &adw::Spinner,
    active_cancel: &Rc<RefCell<Option<CancellationToken>>>,
) {
    let host = host_row.text().trim().to_string();
    if host.is_empty() {
        set_error(status_lbl, tr("Please enter a GitHub hostname"));
        return;
    }
    status_lbl.set_visible(false);
    btn.set_sensitive(false);
    spinner.set_visible(true);

    let cancel = replace_active_token(active_cancel);
    let cancel_discover = cancel.clone();
    let engine = ctrl.engine().clone();
    let c2 = ctrl.clone();
    let d2 = dlg.clone();
    let b2 = btn.clone();
    let dsp2 = spinner.clone();
    let st2 = status_lbl.clone();
    let list2 = list.clone();
    let host2 = host.clone();
    let cancel_ref2 = Rc::clone(active_cancel);

    runtime::run_on_tokio_then_glib(
        async move {
            engine
                .accounts()
                .discover_github_cli_accounts(&host, Some(&cancel))
                .await
        },
        move |res| {
            dsp2.set_visible(false);
            b2.set_sensitive(true);
            if cancel_discover.is_cancelled() {
                return;
            }
            while let Some(child) = list2.first_child() {
                list2.remove(&child);
            }
            match res {
                Ok(accounts) if accounts.is_empty() => {
                    list2.set_visible(false);
                    set_error(
                        &st2,
                        tr(
                            "No authenticated gh CLI accounts found for this host. Run `gh auth login` first.",
                        ),
                    );
                }
                Ok(accounts) => {
                    list2.set_visible(true);
                    for discovered in accounts {
                        let row = build_discovered_gh_row(
                            &discovered,
                            &host2,
                            &c2,
                            &d2,
                            &st2,
                            &cancel_ref2,
                        );
                        list2.append(&row);
                    }
                }
                Err(err) => {
                    list2.set_visible(false);
                    set_error(&st2, err.message());
                }
            }
        },
    );
}

fn build_discovered_gh_row(
    discovered: &DiscoveredGhCliAccount,
    host: &str,
    ctrl: &AppController,
    dlg: &adw::Dialog,
    status_lbl: &gtk4::Label,
    cancel_ref: &Rc<RefCell<Option<CancellationToken>>>,
) -> adw::ActionRow {
    let label = match &discovered.identity {
        GitHubCliIdentity::Account { login } => format!("@{login}"),
        GitHubCliIdentity::Environment => tr("Environment Token (GH_TOKEN)").to_string(),
        _ => tr("gh CLI Account").to_string(),
    };
    let sub = discovered
        .token_source
        .as_deref()
        .unwrap_or_else(|| i18n::auth_method_label(AuthMethod::GitHubCli));
    let row = adw::ActionRow::builder()
        .title(&label)
        .subtitle(sub)
        .use_markup(false)
        .build();
    let icon = gtk4::Image::from_icon_name("fc-terminal-symbolic");
    row.add_prefix(&icon);

    let conn_btn = gtk4::Button::builder()
        .label(tr("Connect"))
        .valign(gtk4::Align::Center)
        .build();
    conn_btn.add_css_class("suggested-action");

    let c3 = ctrl.clone();
    let d3 = dlg.clone();
    let st3 = status_lbl.clone();
    let h3 = host.to_string();
    let ident = discovered.identity.clone();
    let cancel_ref_row = Rc::clone(cancel_ref);
    conn_btn.connect_clicked(move |cb| {
        cb.set_sensitive(false);
        st3.set_visible(false);
        let cancel = replace_active_token(&cancel_ref_row);
        let cancel_connect = cancel.clone();
        let eng = c3.engine().clone();
        let c4 = c3.clone();
        let d4 = d3.clone();
        let st4 = st3.clone();
        let cb2 = cb.clone();
        let h4 = h3.clone();
        let id4 = ident.clone();
        runtime::run_on_tokio_then_glib(
            async move {
                let res = eng
                    .accounts()
                    .add_github_cli(&h4, Some(id4), Some(&cancel))
                    .await;
                if let Ok(ref acct) = res {
                    let _ = eng
                        .notifications()
                        .refresh_account(&acct.id, true, Some(&cancel))
                        .await;
                }
                res
            },
            move |r| {
                cb2.set_sensitive(true);
                match r {
                    Ok(acct) => {
                        c4.notify_listeners();
                        d4.close();
                        c4.show_toast(&tr_fmt(
                            tr("Connected {account}"),
                            &[("account", &acct.display_handle())],
                        ));
                    }
                    Err(e) => {
                        if !cancel_connect.is_cancelled() {
                            set_error(&st4, e.message());
                        }
                    }
                }
            },
        );
    });
    row.add_suffix(&conn_btn);
    row
}

/// Only pre-fill the host input when the provider has a real default cloud hostname;
/// self-hosted / URL-based providers start blank so Connect never submits an example URL.
fn initial_host_text(desc: &ProviderDescriptor) -> &str {
    desc.default_hostname.as_deref().unwrap_or("")
}

/// Return an example URL/hostname hint for providers without a fixed default hostname.
fn host_example_hint(desc: &ProviderDescriptor) -> Option<&str> {
    if desc.default_hostname.is_some() {
        return None;
    }
    let placeholder = desc.hostname_placeholder.trim();
    (!placeholder.is_empty()).then_some(placeholder)
}

#[cfg(test)]
mod tests {
    use forgecue::ForgeKind;

    use super::*;

    #[test]
    fn host_prefill_only_populates_providers_with_real_default_hostname() {
        let gh = ForgeKind::GitHub.descriptor();
        assert_eq!(initial_host_text(&gh), "github.com");
        assert_eq!(host_example_hint(&gh), None);

        for self_hosted in [
            ForgeKind::Gitea,
            ForgeKind::BitbucketDataCenter,
            ForgeKind::Gerrit,
            ForgeKind::Discourse,
            ForgeKind::Gotify,
            ForgeKind::Ntfy,
            ForgeKind::Feed,
        ] {
            let desc = self_hosted.descriptor();
            assert_eq!(
                initial_host_text(&desc),
                "",
                "{self_hosted:?} must not prefill placeholder URL"
            );
            assert!(
                host_example_hint(&desc).is_some(),
                "{self_hosted:?} should display example hint"
            );
        }
    }
}
