//! GitHub OAuth Device Flow form with browser verification and cancellable Tokio polling.

use std::cell::RefCell;
use std::rc::Rc;

use forgecue::{
    Account, CancellationToken, DeviceFlowPollResult, DeviceFlowSession, Engine, GitHubScopePreset,
    ProviderDescriptor,
};
use gtk4::gio;
use gtk4::glib;
use gtk4::prelude::*;
use libadwaita as adw;
use libadwaita::prelude::*;

use crate::i18n::{self, tr, tr_fmt};
use crate::runtime;
use crate::state::{AppController, plain_toast};

use super::{AddAccountDialogCtx, cancel_active_token, replace_active_token, set_error};

struct DeviceFlowWidgets {
    host_row: glib::WeakRef<adw::EntryRow>,
    client_id_row: glib::WeakRef<adw::EntryRow>,
    scope_row: glib::WeakRef<adw::ComboRow>,
    code_card: glib::WeakRef<gtk4::Box>,
    code_lbl: glib::WeakRef<gtk4::Label>,
    start_row: glib::WeakRef<gtk4::Box>,
    start_btn: glib::WeakRef<gtk4::Button>,
    start_spinner: glib::WeakRef<adw::Spinner>,
    verification_url: Rc<RefCell<String>>,
    user_code_val: Rc<RefCell<String>>,
}

pub(super) fn build_device_flow_form(
    controller: AppController,
    desc: &ProviderDescriptor,
    ctx: AddAccountDialogCtx,
    status_lbl: &gtk4::Label,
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
        &ctx.toast_weak,
        &user_code_val,
        &verification_url,
        &ctx.active_cancel,
        &code_card,
        &start_row,
        &start_btn,
        &start_spinner,
    );

    let widgets = Rc::new(DeviceFlowWidgets {
        host_row: host_row.downgrade(),
        client_id_row: client_id_row.downgrade(),
        scope_row: scope_row.downgrade(),
        code_card: code_card.downgrade(),
        code_lbl: code_lbl.downgrade(),
        start_row: start_row.downgrade(),
        start_btn: start_btn.downgrade(),
        start_spinner: start_spinner.downgrade(),
        verification_url,
        user_code_val,
    });

    let status_weak = status_lbl.downgrade();
    start_btn.connect_clicked(move |_btn| {
        start_device_flow(
            &widgets,
            &controller,
            &ctx.dialog_weak,
            &status_weak,
            &ctx.active_cancel,
        );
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
        .title(glib::markup_escape_text(tr("GitHub OAuth Device Flow")))
        .description(glib::markup_escape_text(tr(
            "Enter your GitHub OAuth App Client ID to sign in safely in your browser without pasting tokens",
        )))
        .build();

    let host_row = adw::EntryRow::builder()
        .title(tr("GitHub Hostname"))
        .text(desc.default_hostname.as_deref().unwrap_or("github.com"))
        .use_markup(false)
        .build();
    group.add(&host_row);

    let client_id_row = adw::EntryRow::builder()
        .title(tr("OAuth App Client ID"))
        .use_markup(false)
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
    code_hint.set_wrap_mode(gtk4::pango::WrapMode::WordChar);
    code_hint.set_justify(gtk4::Justification::Center);
    code_card.append(&code_hint);

    let code_row = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
    code_row.set_halign(gtk4::Align::Center);
    code_row.set_valign(gtk4::Align::Center);

    let code_lbl = gtk4::Label::new(None);
    code_lbl.add_css_class("fc-device-code");
    code_lbl.add_css_class("numeric");
    code_lbl.set_halign(gtk4::Align::Center);
    code_lbl.set_selectable(true);
    code_lbl.set_focusable(false);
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
    poll_status.set_wrap(true);
    poll_status.set_wrap_mode(gtk4::pango::WrapMode::WordChar);
    poll_status.set_justify(gtk4::Justification::Center);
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
        let btn_weak = start_btn.downgrade();
        let srow_weak = start_row.downgrade();
        row.connect_entry_activated(move |_| {
            if let (Some(srow), Some(btn)) = (srow_weak.upgrade(), btn_weak.upgrade())
                && srow.is_visible()
                && btn.is_sensitive()
            {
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
    toast_weak: &glib::WeakRef<adw::ToastOverlay>,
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
        let overlay_weak = toast_weak.clone();
        copy_code_btn.connect_clicked(move |btn| {
            let code = code_ref.borrow().clone();
            if !code.is_empty() {
                btn.clipboard().set_text(&code);
                if let Some(overlay) = overlay_weak.upgrade() {
                    overlay.add_toast(plain_toast(tr("Device code copied")));
                }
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
        let card_weak = code_card.downgrade();
        let srow_weak = start_row.downgrade();
        let sbtn_weak = start_btn.downgrade();
        let ssp_weak = start_spinner.downgrade();
        cancel_btn.connect_clicked(move |_| {
            cancel_active_token(&cancel_ref);
            if let Some(card) = card_weak.upgrade() {
                card.set_visible(false);
            }
            if let Some(ssp) = ssp_weak.upgrade() {
                ssp.set_visible(false);
            }
            if let Some(sbtn) = sbtn_weak.upgrade() {
                sbtn.set_sensitive(true);
            }
            if let Some(srow) = srow_weak.upgrade() {
                srow.set_visible(true);
            }
        });
    }
}

fn start_device_flow(
    w: &Rc<DeviceFlowWidgets>,
    ctrl: &AppController,
    dlg_weak: &glib::WeakRef<adw::Dialog>,
    status_weak: &glib::WeakRef<gtk4::Label>,
    active_cancel: &RefCell<Option<CancellationToken>>,
) {
    let (Some(host_row), Some(client_id_row), Some(scope_row), Some(status_lbl)) = (
        w.host_row.upgrade(),
        w.client_id_row.upgrade(),
        w.scope_row.upgrade(),
        status_weak.upgrade(),
    ) else {
        return;
    };

    let host = host_row.text().trim().to_string();
    let cid = client_id_row.text().trim().to_string();
    if host.is_empty() || cid.is_empty() {
        set_error(
            &status_lbl,
            tr("Please enter both hostname and OAuth Client ID"),
        );
        return;
    }
    let preset = if scope_row.selected() == 1 {
        GitHubScopePreset::PublicOnly
    } else {
        GitHubScopePreset::Full
    };

    status_lbl.set_visible(false);
    if let Some(btn) = w.start_btn.upgrade() {
        btn.set_sensitive(false);
    }
    if let Some(sp) = w.start_spinner.upgrade() {
        sp.set_visible(true);
    }
    let cancel = replace_active_token(active_cancel);
    let cancel_start = cancel.clone();

    let engine = ctrl.engine().clone();
    let w2 = Rc::clone(w);
    let c2 = ctrl.clone();
    let d2 = dlg_weak.clone();
    let st2 = status_weak.clone();

    runtime::run_on_tokio_then_glib(
        async move {
            engine
                .accounts()
                .start_github_device_flow(&host, &cid, preset, Some(&cancel))
                .await
                .map(|sess| (sess, cancel))
        },
        move |res| {
            if let Some(sp) = w2.start_spinner.upgrade() {
                sp.set_visible(false);
            }
            match res {
                Ok((session, cancel)) => {
                    if cancel.is_cancelled() {
                        restore_start_controls(&w2);
                        return;
                    }
                    begin_device_flow_poll(&w2, &c2, &d2, &st2, session, cancel);
                }
                Err(err) => {
                    restore_start_controls(&w2);
                    if !cancel_start.is_cancelled()
                        && let Some(st) = st2.upgrade()
                    {
                        set_error(&st, i18n::error_description(err.kind()));
                    }
                }
            }
        },
    );
}

fn restore_start_controls(w: &DeviceFlowWidgets) {
    if let Some(btn) = w.start_btn.upgrade() {
        btn.set_sensitive(true);
    }
    if let Some(row) = w.start_row.upgrade() {
        row.set_visible(true);
    }
}

fn begin_device_flow_poll(
    w: &Rc<DeviceFlowWidgets>,
    ctrl: &AppController,
    dlg_weak: &glib::WeakRef<adw::Dialog>,
    status_weak: &glib::WeakRef<gtk4::Label>,
    session: DeviceFlowSession,
    cancel: CancellationToken,
) {
    w.user_code_val.borrow_mut().clone_from(&session.user_code);
    *w.verification_url.borrow_mut() = session.verification_uri.to_string();
    if let Some(lbl) = w.code_lbl.upgrade() {
        lbl.set_text(&session.user_code);
    }
    if let Some(card) = w.code_card.upgrade() {
        card.set_visible(true);
        let card_weak = card.downgrade();
        glib::idle_add_local_once(move || {
            if let Some(c) = card_weak.upgrade()
                && let Some(scrolled) = c
                    .ancestor(gtk4::ScrolledWindow::static_type())
                    .and_downcast::<gtk4::ScrolledWindow>()
            {
                let vadj = scrolled.vadjustment();
                let target = (vadj.upper() - vadj.page_size()).max(vadj.lower());
                vadj.set_value(target);
            }
        });
    }
    if let Some(row) = w.start_row.upgrade() {
        row.set_visible(false);
    }

    let engine_poll = ctrl.engine().clone();
    let w3 = Rc::clone(w);
    let c3 = ctrl.clone();
    let d3 = dlg_weak.clone();
    let st3 = status_weak.clone();
    let cancel_check = cancel.clone();

    runtime::run_on_tokio_then_glib(
        async move { poll_device_flow_until_authorized(engine_poll, session, cancel).await },
        move |poll_res| {
            if let Some(card) = w3.code_card.upgrade() {
                card.set_visible(false);
            }
            restore_start_controls(&w3);
            match poll_res {
                Ok(acct) => {
                    c3.notify_listeners();
                    if let Some(dlg) = d3.upgrade() {
                        dlg.close();
                    }
                    c3.show_toast(&tr_fmt(
                        tr("Connected {account}"),
                        &[("account", &acct.display_handle())],
                    ));
                }
                Err(msg) => {
                    if !cancel_check.is_cancelled()
                        && let Some(st) = st3.upgrade()
                    {
                        set_error(&st, &msg);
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
            Err(e) => return Err(i18n::error_description(e.kind()).to_string()),
            _ => return Err(tr("Unexpected device flow state").to_string()),
        }
    }
}
