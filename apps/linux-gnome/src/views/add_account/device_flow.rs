//! GitHub OAuth Device Flow form with browser verification and cancellable Tokio polling.

use std::cell::RefCell;
use std::rc::Rc;

use forgecue::{
    Account, CancellationToken, DeviceFlowPollResult, DeviceFlowSession, Engine, GitHubScopePreset,
    ProviderDescriptor,
};
use gtk4::gio;
use gtk4::prelude::*;
use libadwaita as adw;
use libadwaita::prelude::*;

use crate::i18n::{tr, tr_fmt};
use crate::runtime;
use crate::state::AppController;

use super::{cancel_active_token, replace_active_token, set_error};

struct DeviceFlowWidgets {
    host_row: adw::EntryRow,
    client_id_row: adw::EntryRow,
    scope_row: adw::ComboRow,
    code_card: gtk4::Box,
    code_lbl: gtk4::Label,
    start_row: gtk4::Box,
    start_btn: gtk4::Button,
    start_spinner: adw::Spinner,
    verification_url: Rc<RefCell<String>>,
    user_code_val: Rc<RefCell<String>>,
}

pub(super) fn build_device_flow_form(
    controller: AppController,
    desc: &ProviderDescriptor,
    dialog: adw::Dialog,
    status_lbl: gtk4::Label,
    active_cancel: Rc<RefCell<Option<CancellationToken>>>,
    #[cfg(feature = "screenshot-demo")] preview_device_code: Option<&str>,
) -> gtk4::Box {
    let vbox = gtk4::Box::new(gtk4::Orientation::Vertical, 14);
    let (group, host_row, client_id_row, scope_row) = build_device_inputs(desc);
    vbox.append(&group);

    let (code_card, code_lbl, copy_code_btn, cancel_btn, open_uri_btn) = build_device_code_card();
    vbox.append(&code_card);

    let verification_url: Rc<RefCell<String>> = Rc::new(RefCell::new(String::new()));
    let user_code_val: Rc<RefCell<String>> = Rc::new(RefCell::new(String::new()));

    let (start_row, start_btn, start_spinner) = build_start_row(&host_row, &client_id_row);

    #[cfg(feature = "screenshot-demo")]
    if let Some(demo_code) = preview_device_code {
        client_id_row.set_text("Iv1.forgecue_demo");
        *user_code_val.borrow_mut() = demo_code.to_string();
        *verification_url.borrow_mut() = "https://github.com/login/device".to_string();
        code_lbl.set_text(demo_code);
        code_card.set_visible(true);
        start_row.set_visible(false);
    }

    wire_device_card_buttons(
        &copy_code_btn,
        &open_uri_btn,
        &cancel_btn,
        &controller,
        &user_code_val,
        &verification_url,
        &active_cancel,
        &code_card,
        &start_row,
        &start_btn,
        &start_spinner,
    );

    let widgets = Rc::new(DeviceFlowWidgets {
        host_row,
        client_id_row,
        scope_row,
        code_card,
        code_lbl,
        start_row: start_row.clone(),
        start_btn: start_btn.clone(),
        start_spinner,
        verification_url,
        user_code_val,
    });

    start_btn.connect_clicked(move |_btn| {
        start_device_flow(&widgets, &controller, &dialog, &status_lbl, &active_cancel);
    });

    vbox.append(&start_row);
    vbox
}

fn build_device_inputs(
    desc: &ProviderDescriptor,
) -> (
    adw::PreferencesGroup,
    adw::EntryRow,
    adw::EntryRow,
    adw::ComboRow,
) {
    let group = adw::PreferencesGroup::builder()
        .title(tr("GitHub OAuth Device Flow"))
        .description(tr("Enter your GitHub OAuth App Client ID to sign in safely in your browser without pasting tokens"))
        .build();

    let host_row = adw::EntryRow::builder()
        .title(tr("GitHub Hostname"))
        .text(desc.default_hostname.as_deref().unwrap_or("github.com"))
        .build();
    group.add(&host_row);

    let client_id_row = adw::EntryRow::builder()
        .title(tr("OAuth App Client ID"))
        .build();
    group.add(&client_id_row);

    let scope_labels = [
        tr("Full (notifications, read:user, repo)"),
        tr("Public Only (notifications, read:user, public_repo)"),
    ];
    let scope_items = gtk4::StringList::new(&scope_labels);
    let scope_row = adw::ComboRow::builder()
        .title(tr("OAuth Scope Preset"))
        .subtitle(scope_labels[0])
        .use_markup(false)
        .model(&scope_items)
        .selected(0)
        .use_subtitle(true)
        .build();
    scope_row.connect_selected_notify(move |row| {
        if let Some(label) = scope_labels.get(row.selected() as usize) {
            row.set_subtitle(label);
        }
    });
    group.add(&scope_row);

    (group, host_row, client_id_row, scope_row)
}

fn build_device_code_card() -> (
    gtk4::Box,
    gtk4::Label,
    gtk4::Button,
    gtk4::Button,
    gtk4::Button,
) {
    let code_card = gtk4::Box::new(gtk4::Orientation::Vertical, 10);
    code_card.add_css_class("card");
    code_card.add_css_class("fc-device-card");
    code_card.set_visible(false);

    let code_hint = gtk4::Label::new(Some(tr("Enter this code on GitHub to authorize ForgeCue:")));
    code_hint.add_css_class("dimmed");
    code_hint.set_wrap(true);
    code_card.append(&code_hint);

    let code_row = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
    code_row.set_halign(gtk4::Align::Center);
    code_row.set_valign(gtk4::Align::Center);

    let code_lbl = gtk4::Label::new(None);
    code_lbl.add_css_class("fc-device-code");
    code_lbl.add_css_class("numeric");
    code_lbl.set_halign(gtk4::Align::Center);
    code_lbl.set_selectable(true);
    code_row.append(&code_lbl);

    let copy_code_btn = gtk4::Button::builder()
        .icon_name("fc-copy-symbolic")
        .tooltip_text(tr("Copy Code"))
        .valign(gtk4::Align::Center)
        .build();
    copy_code_btn.add_css_class("circular");
    copy_code_btn.add_css_class("fc-detail-circular");
    copy_code_btn.update_property(&[gtk4::accessible::Property::Label(tr("Copy Code"))]);
    code_row.append(&copy_code_btn);
    code_card.append(&code_row);

    let code_actions = adw::WrapBox::builder()
        .child_spacing(8)
        .line_spacing(8)
        .align(0.5)
        .halign(gtk4::Align::Fill)
        .build();

    let cancel_btn = gtk4::Button::builder().label(tr("Cancel")).build();
    cancel_btn.add_css_class("pill");
    cancel_btn.add_css_class("flat");
    cancel_btn.add_css_class("fc-device-pill");
    let open_uri_btn = gtk4::Button::builder()
        .label(tr("Open Verification Page"))
        .build();
    open_uri_btn.add_css_class("pill");
    open_uri_btn.add_css_class("suggested-action");
    open_uri_btn.add_css_class("fc-device-pill");
    code_actions.append(&cancel_btn);
    code_actions.append(&open_uri_btn);
    code_card.append(&code_actions);

    let poll_row = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
    poll_row.set_halign(gtk4::Align::Center);
    poll_row.set_valign(gtk4::Align::Center);
    poll_row.append(&adw::Spinner::new());
    let poll_status = gtk4::Label::new(Some(tr("Waiting for browser authorization…")));
    poll_status.add_css_class("dimmed");
    poll_status.add_css_class("caption");
    poll_row.append(&poll_status);
    code_card.append(&poll_row);

    (code_card, code_lbl, copy_code_btn, cancel_btn, open_uri_btn)
}

fn build_start_row(
    host_row: &adw::EntryRow,
    client_id_row: &adw::EntryRow,
) -> (gtk4::Box, gtk4::Button, adw::Spinner) {
    let start_row = gtk4::Box::new(gtk4::Orientation::Horizontal, 10);
    start_row.set_halign(gtk4::Align::Center);
    start_row.set_valign(gtk4::Align::Center);
    start_row.set_margin_top(6);

    let start_spinner = adw::Spinner::new();
    start_spinner.set_visible(false);
    start_row.append(&start_spinner);

    let start_btn = gtk4::Button::builder()
        .label(tr("Start Device Flow"))
        .build();
    start_btn.add_css_class("pill");
    start_btn.add_css_class("suggested-action");
    start_row.append(&start_btn);

    for row in [host_row, client_id_row] {
        let btn = start_btn.clone();
        let srow = start_row.clone();
        row.connect_entry_activated(move |_| {
            if srow.is_visible() && btn.is_sensitive() {
                btn.emit_clicked();
            }
        });
    }

    (start_row, start_btn, start_spinner)
}

#[allow(clippy::too_many_arguments)]
fn wire_device_card_buttons(
    copy_code_btn: &gtk4::Button,
    open_uri_btn: &gtk4::Button,
    cancel_btn: &gtk4::Button,
    controller: &AppController,
    user_code_val: &Rc<RefCell<String>>,
    verification_url: &Rc<RefCell<String>>,
    active_cancel: &Rc<RefCell<Option<CancellationToken>>>,
    code_card: &gtk4::Box,
    start_row: &gtk4::Box,
    start_btn: &gtk4::Button,
    start_spinner: &adw::Spinner,
) {
    {
        let code_ref = Rc::clone(user_code_val);
        let ctrl = controller.clone();
        copy_code_btn.connect_clicked(move |btn| {
            let code = code_ref.borrow().clone();
            if !code.is_empty() {
                btn.clipboard().set_text(&code);
                ctrl.show_toast(tr("Device code copied"));
            }
        });
    }

    {
        let uri_ref = Rc::clone(verification_url);
        open_uri_btn.connect_clicked(move |btn| {
            let uri = uri_ref.borrow().clone();
            if !uri.is_empty() {
                let launcher = gtk4::UriLauncher::new(&uri);
                let parent_win = btn.root().and_downcast::<gtk4::Window>();
                launcher.launch(parent_win.as_ref(), gio::Cancellable::NONE, |_| {});
            }
        });
    }

    {
        let cancel_ref = Rc::clone(active_cancel);
        let card = code_card.clone();
        let srow = start_row.clone();
        let sbtn = start_btn.clone();
        let ssp = start_spinner.clone();
        cancel_btn.connect_clicked(move |_| {
            cancel_active_token(&cancel_ref);
            card.set_visible(false);
            ssp.set_visible(false);
            sbtn.set_sensitive(true);
            srow.set_visible(true);
        });
    }
}

fn start_device_flow(
    w: &Rc<DeviceFlowWidgets>,
    ctrl: &AppController,
    dlg: &adw::Dialog,
    status_lbl: &gtk4::Label,
    active_cancel: &RefCell<Option<CancellationToken>>,
) {
    let host = w.host_row.text().trim().to_string();
    let cid = w.client_id_row.text().trim().to_string();
    if host.is_empty() || cid.is_empty() {
        set_error(
            status_lbl,
            tr("Please enter both hostname and OAuth Client ID"),
        );
        return;
    }
    let preset = if w.scope_row.selected() == 1 {
        GitHubScopePreset::PublicOnly
    } else {
        GitHubScopePreset::Full
    };

    status_lbl.set_visible(false);
    w.start_btn.set_sensitive(false);
    w.start_spinner.set_visible(true);
    let cancel = replace_active_token(active_cancel);
    let cancel_start = cancel.clone();

    let engine = ctrl.engine().clone();
    let w2 = Rc::clone(w);
    let c2 = ctrl.clone();
    let d2 = dlg.clone();
    let st2 = status_lbl.clone();

    runtime::run_on_tokio_then_glib(
        async move {
            engine
                .accounts()
                .start_github_device_flow(&host, &cid, preset, Some(&cancel))
                .await
                .map(|sess| (sess, cancel))
        },
        move |res| {
            w2.start_spinner.set_visible(false);
            match res {
                Ok((session, cancel)) => {
                    if cancel.is_cancelled() {
                        w2.start_btn.set_sensitive(true);
                        w2.start_row.set_visible(true);
                        return;
                    }
                    begin_device_flow_poll(&w2, &c2, &d2, &st2, session, cancel);
                }
                Err(err) => {
                    w2.start_btn.set_sensitive(true);
                    w2.start_row.set_visible(true);
                    if !cancel_start.is_cancelled() {
                        set_error(&st2, err.message());
                    }
                }
            }
        },
    );
}

fn begin_device_flow_poll(
    w: &Rc<DeviceFlowWidgets>,
    ctrl: &AppController,
    dlg: &adw::Dialog,
    status_lbl: &gtk4::Label,
    session: DeviceFlowSession,
    cancel: CancellationToken,
) {
    w.user_code_val.borrow_mut().clone_from(&session.user_code);
    *w.verification_url.borrow_mut() = session.verification_uri.to_string();
    w.code_lbl.set_text(&session.user_code);
    w.code_card.set_visible(true);
    w.start_row.set_visible(false);

    let engine_poll = ctrl.engine().clone();
    let w3 = Rc::clone(w);
    let c3 = ctrl.clone();
    let d3 = dlg.clone();
    let st3 = status_lbl.clone();
    let cancel_check = cancel.clone();

    runtime::run_on_tokio_then_glib(
        async move { poll_device_flow_until_authorized(engine_poll, session, cancel).await },
        move |poll_res| {
            w3.code_card.set_visible(false);
            w3.start_btn.set_sensitive(true);
            w3.start_row.set_visible(true);
            match poll_res {
                Ok(acct) => {
                    c3.notify_listeners();
                    d3.close();
                    c3.show_toast(&tr_fmt(
                        tr("Connected {account}"),
                        &[("account", &acct.display_handle())],
                    ));
                }
                Err(msg) => {
                    if !cancel_check.is_cancelled() {
                        set_error(&st3, &msg);
                    }
                }
            }
        },
    );
}

async fn poll_device_flow_until_authorized(
    engine: Engine,
    mut session: DeviceFlowSession,
    cancel: CancellationToken,
) -> Result<Account, String> {
    loop {
        if cancel.is_cancelled() {
            return Err(tr("Sign-in cancelled").to_string());
        }
        match engine
            .accounts()
            .poll_github_device_flow(&mut session, true, Some(&cancel))
            .await
        {
            Ok(DeviceFlowPollResult::Authorized(acct)) => {
                let _ = engine
                    .notifications()
                    .refresh_account(&acct.id, true, Some(&cancel))
                    .await;
                return Ok(*acct);
            }
            Ok(DeviceFlowPollResult::Pending { next_interval }) => {
                tokio::select! {
                    () = cancel.cancelled() => {
                        return Err(tr("Sign-in cancelled").to_string());
                    }
                    () = tokio::time::sleep(next_interval) => {}
                }
            }
            Err(e) => return Err(e.message().to_string()),
            _ => return Err(tr("Unexpected device flow state").to_string()),
        }
    }
}
