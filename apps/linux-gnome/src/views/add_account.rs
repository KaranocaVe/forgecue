//! Native `adw::Dialog` + `adw::NavigationView` for enrolling any of ForgeCue's 15 providers.
//!
//! - Page 1: Dynamically loads all providers from `engine.capabilities().providers()` and groups
//!   them by `SourceCategory` into `adw::PreferencesGroup`s (zero hardcoded provider switches!).
//! - Page 2: Dynamic auth form adapting strictly to `ProviderDescriptor`:
//!   - Personal Access Token / API Key (`adw::PasswordEntryRow`)
//!   - Optional or required Basic Auth username (`adw::EntryRow`)
//!   - Public unauthenticated URLs (`CredentialRequirement::Optional`, e.g. Atom/RSS feeds & ntfy)
//!   - GitHub OAuth Device Flow (`start_github_device_flow` + user code + copy + open verification
//!     URI + `poll_github_device_flow` + cancel)
//!   - GitHub CLI (`gh`) discovery (`discover_github_cli_accounts` + `add_github_cli`)

use std::cell::RefCell;
use std::rc::Rc;

use forgecue::{
    CancellationToken, CredentialRequirement, DeviceFlowPollResult, GitHubCliIdentity,
    GitHubScopePreset, ProviderDescriptor, SecretToken, SourceCategory,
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
use crate::views::make_pill;

/// Construct an `adw::Dialog` hosting the two-step Add Account `adw::NavigationView`.
pub fn build_add_account_dialog(controller: AppController) -> adw::Dialog {
    let dialog = adw::Dialog::builder()
        .title(tr("Add Account", "添加账户"))
        .content_width(520)
        .content_height(640)
        .build();

    let nav_view = adw::NavigationView::new();
    let picker_page = build_provider_picker_page(controller, nav_view.clone(), dialog.clone());
    nav_view.add(&picker_page);

    dialog.set_child(Some(&nav_view));
    dialog
}

fn build_provider_picker_page(
    controller: AppController,
    nav_view: adw::NavigationView,
    dialog: adw::Dialog,
) -> adw::NavigationPage {
    let toolbar = adw::ToolbarView::new();
    let header = adw::HeaderBar::new();
    let title = adw::WindowTitle::new(
        tr("Add Notification Source", "添加通知来源"),
        tr("15 built-in developer sources", "内置 15 种开发者通知源"),
    );
    header.set_title_widget(Some(&title));
    toolbar.add_top_bar(&header);

    let vbox = gtk4::Box::new(gtk4::Orientation::Vertical, 18);
    vbox.set_margin_top(16);
    vbox.set_margin_bottom(24);
    vbox.set_margin_start(16);
    vbox.set_margin_end(16);

    let providers = controller.engine().capabilities().providers();
    for &cat in SourceCategory::ALL {
        let matching: Vec<&ProviderDescriptor> =
            providers.iter().filter(|p| p.category == cat).collect();
        if matching.is_empty() {
            continue;
        }

        let group = adw::PreferencesGroup::builder()
            .title(glib::markup_escape_text(i18n::source_category_label(cat)))
            .build();

        for desc in matching {
            let auth_hint = describe_provider_auth(desc);
            let row = adw::ActionRow::builder()
                .title(&desc.display_name)
                .subtitle(&auth_hint)
                .activatable(true)
                .build();

            let icon = gtk4::Image::from_icon_name(icons::source_category_icon(desc.category));
            icon.set_pixel_size(18);
            row.add_prefix(&icon);

            if desc.supports_device_flow || desc.supports_cli_auth {
                row.add_suffix(&make_pill("OAuth / CLI", Some("fc-pill-accent")));
            } else if desc.credential_requirement == CredentialRequirement::Optional {
                row.add_suffix(&make_pill(tr("Public", "公开"), Some("fc-pill-success")));
            }

            let chevron = gtk4::Image::from_icon_name("fc-arrow-right-symbolic");
            chevron.add_css_class("dim-label");
            row.add_suffix(&chevron);

            let ctrl = controller.clone();
            let nav = nav_view.clone();
            let dlg = dialog.clone();
            let desc_owned = desc.clone();
            row.connect_activated(move |_| {
                let auth_page = build_auth_page(ctrl.clone(), desc_owned.clone(), dlg.clone());
                nav.push(&auth_page);
            });

            group.add(&row);
        }

        vbox.append(&group);
    }

    let clamp = adw::Clamp::builder().maximum_size(520).child(&vbox).build();

    let scrolled = gtk4::ScrolledWindow::builder()
        .hscrollbar_policy(gtk4::PolicyType::Never)
        .vexpand(true)
        .child(&clamp)
        .build();
    toolbar.set_content(Some(&scrolled));

    adw::NavigationPage::builder()
        .title(tr("Add Account", "添加账户"))
        .tag("providers")
        .child(&toolbar)
        .build()
}

fn describe_provider_auth(desc: &ProviderDescriptor) -> String {
    let mut parts: Vec<&str> = Vec::new();
    match desc.credential_requirement {
        CredentialRequirement::TokenRequired => parts.push(tr("Access Token", "访问令牌")),
        CredentialRequirement::BasicRequired => {
            parts.push(tr("Username + App Token", "用户名与令牌"));
        }
        CredentialRequirement::TokenWithOptionalUsername => {
            parts.push(tr("Token or Basic Auth", "令牌或基础认证"));
        }
        CredentialRequirement::Optional => {
            parts.push(tr("Public URL or Token", "公开 URL 或令牌"));
        }
        _ => parts.push(tr("Token", "令牌")),
    }
    if desc.supports_device_flow {
        parts.push(tr("OAuth Device Flow", "OAuth 设备码"));
    }
    if desc.supports_cli_auth {
        parts.push("gh CLI");
    }
    parts.join(" · ")
}

fn build_auth_page(
    controller: AppController,
    desc: ProviderDescriptor,
    dialog: adw::Dialog,
) -> adw::NavigationPage {
    let toolbar = adw::ToolbarView::new();
    let header = adw::HeaderBar::new();
    let title = adw::WindowTitle::new(
        &desc.display_name,
        i18n::source_category_label(desc.category),
    );
    header.set_title_widget(Some(&title));
    toolbar.add_top_bar(&header);

    let root_box = gtk4::Box::new(gtk4::Orientation::Vertical, 16);
    root_box.set_margin_top(16);
    root_box.set_margin_bottom(24);
    root_box.set_margin_start(18);
    root_box.set_margin_end(18);

    // Active cancellation token for in-flight auth / Device Flow polling.
    let active_cancel: Rc<RefCell<Option<CancellationToken>>> = Rc::new(RefCell::new(None));
    {
        let cancel_ref = Rc::clone(&active_cancel);
        dialog.connect_closed(move |_| {
            if let Some(tok) = cancel_ref.borrow_mut().take() {
                tok.cancel();
            }
        });
    }

    // Shared feedback label for errors/status.
    let status_lbl = gtk4::Label::new(None);
    status_lbl.set_wrap(true);
    status_lbl.set_xalign(0.0);
    status_lbl.add_css_class("caption");
    status_lbl.set_visible(false);

    let has_extra_modes = desc.supports_device_flow || desc.supports_cli_auth;

    let mode_stack = gtk4::Stack::new();
    mode_stack.set_vhomogeneous(false);
    mode_stack.add_named(
        &build_token_or_public_form(
            controller.clone(),
            desc.clone(),
            dialog.clone(),
            status_lbl.clone(),
            Rc::clone(&active_cancel),
        ),
        Some("token"),
    );

    if has_extra_modes {
        let switcher = gtk4::Box::new(gtk4::Orientation::Horizontal, 0);
        switcher.add_css_class("linked");
        switcher.set_halign(gtk4::Align::Center);

        let token_btn = gtk4::ToggleButton::with_label(tr("Access Token", "访问令牌"));
        token_btn.set_active(true);
        {
            let stk = mode_stack.clone();
            let err = status_lbl.clone();
            token_btn.connect_toggled(move |b| {
                if b.is_active() {
                    err.set_visible(false);
                    stk.set_visible_child_name("token");
                }
            });
        }
        switcher.append(&token_btn);

        if desc.supports_device_flow {
            mode_stack.add_named(
                &build_device_flow_form(
                    controller.clone(),
                    desc.clone(),
                    dialog.clone(),
                    status_lbl.clone(),
                    Rc::clone(&active_cancel),
                ),
                Some("device"),
            );
            let dev_btn = gtk4::ToggleButton::with_label(tr("OAuth Device", "设备码登录"));
            dev_btn.set_group(Some(&token_btn));
            let stk = mode_stack.clone();
            let err = status_lbl.clone();
            dev_btn.connect_toggled(move |b| {
                if b.is_active() {
                    err.set_visible(false);
                    stk.set_visible_child_name("device");
                }
            });
            switcher.append(&dev_btn);
        }

        if desc.supports_cli_auth {
            mode_stack.add_named(
                &build_gh_cli_form(
                    controller,
                    desc.clone(),
                    dialog,
                    status_lbl.clone(),
                    Rc::clone(&active_cancel),
                ),
                Some("cli"),
            );
            let cli_btn = gtk4::ToggleButton::with_label("GitHub CLI (gh)");
            cli_btn.set_group(Some(&token_btn));
            let stk = mode_stack.clone();
            let err = status_lbl.clone();
            cli_btn.connect_toggled(move |b| {
                if b.is_active() {
                    err.set_visible(false);
                    stk.set_visible_child_name("cli");
                }
            });
            switcher.append(&cli_btn);
        }

        root_box.append(&switcher);
    }

    root_box.append(&mode_stack);
    root_box.append(&status_lbl);

    let clamp = adw::Clamp::builder()
        .maximum_size(480)
        .child(&root_box)
        .build();

    let scrolled = gtk4::ScrolledWindow::builder()
        .hscrollbar_policy(gtk4::PolicyType::Never)
        .vexpand(true)
        .child(&clamp)
        .build();
    toolbar.set_content(Some(&scrolled));

    adw::NavigationPage::builder()
        .title(&desc.display_name)
        .tag(&desc.id)
        .child(&toolbar)
        .build()
}

fn build_token_or_public_form(
    controller: AppController,
    desc: ProviderDescriptor,
    dialog: adw::Dialog,
    status_lbl: gtk4::Label,
    active_cancel: Rc<RefCell<Option<CancellationToken>>>,
) -> gtk4::Box {
    let vbox = gtk4::Box::new(gtk4::Orientation::Vertical, 14);

    let group = adw::PreferencesGroup::builder()
        .title(tr("Connection Details", "连接配置"))
        .description(match desc.credential_requirement {
            CredentialRequirement::Optional => tr(
                "Leave credentials blank for public feeds or topics, or provide a token for private sources.",
                "公开订阅源或主题可直接留空凭据；若为私有来源请填写令牌。",
            ),
            CredentialRequirement::BasicRequired => tr(
                "Enter your account username/email together with an app password or API token.",
                "请输入用户名/邮箱以及对应的应用密码或 API 令牌。",
            ),
            CredentialRequirement::TokenWithOptionalUsername => tr(
                "Provide a token. Add a username only when using HTTP Basic Auth or admin API keys.",
                "请填写访问令牌；仅在使用 HTTP Basic 认证或管理员密钥时填写用户名。",
            ),
            _ => tr(
                "Credentials are stored securely in your system keyring and never written to config.json.",
                "令牌将安全保存在系统密钥环中，绝不会写入 config.json。",
            ),
        })
        .build();

    let host_row = adw::EntryRow::builder()
        .title(
            if desc.credential_requirement == CredentialRequirement::Optional {
                tr("URL or Hostname", "URL 或主机地址")
            } else {
                tr("Hostname / Instance URL", "主机名 / 实例地址")
            },
        )
        .text(
            desc.default_hostname
                .as_deref()
                .unwrap_or(&desc.hostname_placeholder),
        )
        .editable(desc.hostname_editable)
        .build();
    group.add(&host_row);

    let show_username = matches!(
        desc.credential_requirement,
        CredentialRequirement::BasicRequired
            | CredentialRequirement::TokenWithOptionalUsername
            | CredentialRequirement::Optional
    );
    let user_row = if show_username {
        let title = if desc.credential_requirement == CredentialRequirement::BasicRequired {
            tr("Username / Email", "用户名 / 邮箱")
        } else {
            tr("Username (optional)", "用户名（可选）")
        };
        let r = adw::EntryRow::builder().title(title).build();
        group.add(&r);
        Some(r)
    } else {
        None
    };

    let token_title = if desc.credential_requirement == CredentialRequirement::Optional {
        tr("Access Token (optional)", "访问令牌（可选）")
    } else {
        tr("Personal Access Token / API Key", "个人访问令牌 / API 密钥")
    };
    let token_row = adw::PasswordEntryRow::builder().title(token_title).build();
    group.add(&token_row);

    vbox.append(&group);

    let submit_row = gtk4::Box::new(gtk4::Orientation::Horizontal, 10);
    submit_row.set_halign(gtk4::Align::End);

    let spinner = gtk4::Spinner::new();
    spinner.set_visible(false);
    submit_row.append(&spinner);

    let connect_btn = gtk4::Button::builder()
        .label(tr("Connect Account", "连接账户"))
        .build();
    connect_btn.add_css_class("pill");
    connect_btn.add_css_class("suggested-action");

    {
        let ctrl = controller;
        let dlg = dialog;
        let desc_c = desc;
        let host_e = host_row;
        let user_e = user_row;
        let tok_e = token_row;
        let st_lbl = status_lbl;
        let sp = spinner;
        let cancel_ref = active_cancel;
        connect_btn.connect_clicked(move |btn| {
            let host = host_e.text().trim().to_string();
            let token_raw = tok_e.text().trim().to_string();
            let username = user_e
                .as_ref()
                .map(|u| u.text().trim().to_string())
                .filter(|s| !s.is_empty());

            if host.is_empty() {
                set_error(
                    &st_lbl,
                    tr("Please enter a hostname or URL.", "请输入主机地址或 URL。"),
                );
                return;
            }
            if desc_c.credential_requirement != CredentialRequirement::Optional
                && token_raw.is_empty()
            {
                set_error(
                    &st_lbl,
                    tr("Please enter an access token.", "请输入访问令牌。"),
                );
                return;
            }
            if desc_c.credential_requirement == CredentialRequirement::BasicRequired
                && username.is_none()
            {
                set_error(
                    &st_lbl,
                    tr(
                        "This provider requires a username or email.",
                        "此来源需要提供用户名或邮箱。",
                    ),
                );
                return;
            }

            st_lbl.set_visible(false);
            btn.set_sensitive(false);
            sp.set_visible(true);
            sp.start();

            let cancel = CancellationToken::new();
            *cancel_ref.borrow_mut() = Some(cancel.clone());

            let engine = ctrl.engine().clone();
            let forge = desc_c.forge.clone();
            let is_public = desc_c.credential_requirement == CredentialRequirement::Optional
                && token_raw.is_empty();
            let c2 = ctrl.clone();
            let d2 = dlg.clone();
            let b2 = btn.clone();
            let sp2 = sp.clone();
            let st2 = st_lbl.clone();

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
                                SecretToken::from(token_raw),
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
                    sp2.stop();
                    sp2.set_visible(false);
                    b2.set_sensitive(true);
                    match res {
                        Ok(acct) => {
                            c2.notify_listeners();
                            d2.close();
                            c2.show_toast(&format!(
                                "{} {}",
                                tr("Connected", "已连接"),
                                acct.display_handle()
                            ));
                        }
                        Err(err) => {
                            set_error(&st2, err.message());
                        }
                    }
                },
            );
        });
    }

    submit_row.append(&connect_btn);
    vbox.append(&submit_row);
    vbox
}

fn build_device_flow_form(
    controller: AppController,
    desc: ProviderDescriptor,
    dialog: adw::Dialog,
    status_lbl: gtk4::Label,
    active_cancel: Rc<RefCell<Option<CancellationToken>>>,
) -> gtk4::Box {
    let vbox = gtk4::Box::new(gtk4::Orientation::Vertical, 14);

    let group = adw::PreferencesGroup::builder()
        .title(tr("GitHub OAuth Device Flow", "GitHub OAuth 设备码授权"))
        .description(tr(
            "Enter your GitHub OAuth App Client ID to sign in safely in your browser without pasting tokens.",
            "输入你的 GitHub OAuth App Client ID，即可在浏览器安全完成授权而无需粘贴令牌。",
        ))
        .build();

    let host_row = adw::EntryRow::builder()
        .title(tr("GitHub Hostname", "GitHub 主机名"))
        .text(desc.default_hostname.as_deref().unwrap_or("github.com"))
        .build();
    group.add(&host_row);

    let client_id_row = adw::EntryRow::builder()
        .title(tr("OAuth App Client ID", "OAuth App Client ID"))
        .build();
    group.add(&client_id_row);

    let scope_items = gtk4::StringList::new(&[
        tr(
            "Full (notifications, read:user, repo)",
            "完整权限（含私有仓库）",
        ),
        tr(
            "Public Only (notifications, read:user, public_repo)",
            "仅公开仓库",
        ),
    ]);
    let scope_row = adw::ComboRow::builder()
        .title(tr("OAuth Scope Preset", "授权权限范围"))
        .model(&scope_items)
        .selected(0)
        .build();
    group.add(&scope_row);
    vbox.append(&group);

    // Code display card (revealed once device flow begins)
    let code_card = gtk4::Box::new(gtk4::Orientation::Vertical, 10);
    code_card.add_css_class("card");
    code_card.add_css_class("fc-detail-card");
    code_card.set_visible(false);

    let code_hint = gtk4::Label::new(Some(tr(
        "Enter this code on GitHub to authorize ForgeCue:",
        "请在 GitHub 页面中输入以下设备码以授权 ForgeCue：",
    )));
    code_hint.add_css_class("dim-label");
    code_hint.set_wrap(true);
    code_card.append(&code_hint);

    let code_lbl = gtk4::Label::new(None);
    code_lbl.add_css_class("fc-device-code");
    code_lbl.add_css_class("numeric");
    code_lbl.set_halign(gtk4::Align::Center);
    code_lbl.set_selectable(true);
    code_card.append(&code_lbl);

    let code_actions = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
    code_actions.set_halign(gtk4::Align::Center);

    let copy_code_btn = gtk4::Button::builder()
        .label(tr("Copy Code", "复制设备码"))
        .build();
    let open_uri_btn = gtk4::Button::builder()
        .label(tr("Open Verification Page", "打开验证页面"))
        .build();
    open_uri_btn.add_css_class("suggested-action");
    let cancel_btn = gtk4::Button::builder().label(tr("Cancel", "取消")).build();
    code_actions.append(&copy_code_btn);
    code_actions.append(&open_uri_btn);
    code_actions.append(&cancel_btn);
    code_card.append(&code_actions);

    let poll_status = gtk4::Label::new(Some(tr(
        "Waiting for browser authorization…",
        "正在等待浏览器确认授权…",
    )));
    poll_status.add_css_class("dim-label");
    poll_status.add_css_class("caption");
    code_card.append(&poll_status);
    vbox.append(&code_card);

    let verification_url: Rc<RefCell<String>> = Rc::new(RefCell::new(String::new()));
    let user_code_val: Rc<RefCell<String>> = Rc::new(RefCell::new(String::new()));

    {
        let code_ref = Rc::clone(&user_code_val);
        let ctrl = controller.clone();
        copy_code_btn.connect_clicked(move |btn| {
            let code = code_ref.borrow().clone();
            if !code.is_empty() {
                btn.clipboard().set_text(&code);
                ctrl.show_toast(tr("Device code copied", "设备码已复制"));
            }
        });
    }

    {
        let uri_ref = Rc::clone(&verification_url);
        open_uri_btn.connect_clicked(move |btn| {
            let uri = uri_ref.borrow().clone();
            if !uri.is_empty() {
                let launcher = gtk4::UriLauncher::new(&uri);
                let parent_win = btn.root().and_downcast::<gtk4::Window>();
                launcher.launch(parent_win.as_ref(), gio::Cancellable::NONE, |_| {});
            }
        });
    }

    let start_btn = gtk4::Button::builder()
        .label(tr("Start Device Flow", "开始设备码登录"))
        .halign(gtk4::Align::End)
        .build();
    start_btn.add_css_class("pill");
    start_btn.add_css_class("suggested-action");

    {
        let cancel_ref = Rc::clone(&active_cancel);
        let card = code_card.clone();
        let sbtn = start_btn.clone();
        cancel_btn.connect_clicked(move |_| {
            if let Some(tok) = cancel_ref.borrow_mut().take() {
                tok.cancel();
            }
            card.set_visible(false);
            sbtn.set_sensitive(true);
        });
    }

    {
        let ctrl = controller;
        let dlg = dialog;
        let st_lbl = status_lbl;
        let cancel_ref = active_cancel;
        let card = code_card;
        let clbl = code_lbl;
        let uri_ref = verification_url;
        let code_ref = user_code_val;
        start_btn.connect_clicked(move |btn| {
            let host = host_row.text().trim().to_string();
            let cid = client_id_row.text().trim().to_string();
            if host.is_empty() || cid.is_empty() {
                set_error(
                    &st_lbl,
                    tr(
                        "Please enter both hostname and OAuth Client ID.",
                        "请同时填写主机名和 OAuth Client ID。",
                    ),
                );
                return;
            }
            let preset = if scope_row.selected() == 1 {
                GitHubScopePreset::PublicOnly
            } else {
                GitHubScopePreset::Full
            };

            st_lbl.set_visible(false);
            btn.set_sensitive(false);
            let cancel = CancellationToken::new();
            *cancel_ref.borrow_mut() = Some(cancel.clone());

            let engine = ctrl.engine().clone();
            let c2 = ctrl.clone();
            let d2 = dlg.clone();
            let b2 = btn.clone();
            let st2 = st_lbl.clone();
            let card2 = card.clone();
            let clbl2 = clbl.clone();
            let uri2 = Rc::clone(&uri_ref);
            let code2 = Rc::clone(&code_ref);

            runtime::run_on_tokio_then_glib(
                async move {
                    engine
                        .accounts()
                        .start_github_device_flow(&host, &cid, preset, Some(&cancel))
                        .await
                        .map(|sess| (sess, cancel))
                },
                move |res| match res {
                    Ok((mut session, cancel)) => {
                        *code2.borrow_mut() = session.user_code.clone();
                        *uri2.borrow_mut() = session.verification_uri.to_string();
                        clbl2.set_text(&session.user_code);
                        card2.set_visible(true);

                        let engine_poll = c2.engine().clone();
                        let c3 = c2.clone();
                        let d3 = d2.clone();
                        let b3 = b2.clone();
                        let st3 = st2.clone();
                        let card3 = card2.clone();

                        runtime::run_on_tokio_then_glib(
                            async move {
                                loop {
                                    if cancel.is_cancelled() {
                                        return Err(tr("Sign-in cancelled", "登录已取消").to_string());
                                    }
                                    match engine_poll
                                        .accounts()
                                        .poll_github_device_flow(&mut session, true, Some(&cancel))
                                        .await
                                    {
                                        Ok(DeviceFlowPollResult::Authorized(acct)) => {
                                            let _ = engine_poll
                                                .notifications()
                                                .refresh_account(&acct.id, true, Some(&cancel))
                                                .await;
                                            return Ok(*acct);
                                        }
                                        Ok(DeviceFlowPollResult::Pending { next_interval }) => {
                                            tokio::select! {
                                                () = cancel.cancelled() => {
                                                    return Err(tr("Sign-in cancelled", "登录已取消").to_string());
                                                }
                                                () = tokio::time::sleep(next_interval) => {}
                                            }
                                        }
                                        Err(e) => return Err(e.message().to_string()),
                                        _ => {
                                            return Err(
                                                tr("Unexpected device flow state", "设备码状态异常")
                                                    .to_string(),
                                            );
                                        }
                                    }
                                }
                            },
                            move |poll_res| {
                                card3.set_visible(false);
                                b3.set_sensitive(true);
                                match poll_res {
                                    Ok(acct) => {
                                        c3.notify_listeners();
                                        d3.close();
                                        c3.show_toast(&format!(
                                            "{} {}",
                                            tr("Connected", "已连接"),
                                            acct.display_handle()
                                        ));
                                    }
                                    Err(msg) => set_error(&st3, &msg),
                                }
                            },
                        );
                    }
                    Err(err) => {
                        b2.set_sensitive(true);
                        set_error(&st2, err.message());
                    }
                },
            );
        });
    }

    vbox.append(&start_btn);
    vbox
}

fn build_gh_cli_form(
    controller: AppController,
    desc: ProviderDescriptor,
    dialog: adw::Dialog,
    status_lbl: gtk4::Label,
    active_cancel: Rc<RefCell<Option<CancellationToken>>>,
) -> gtk4::Box {
    let vbox = gtk4::Box::new(gtk4::Orientation::Vertical, 14);

    let group = adw::PreferencesGroup::builder()
        .title(tr("GitHub CLI (gh) Discovery", "GitHub CLI (gh) 账户发现"))
        .description(tr(
            "Reuse an existing authenticated gh CLI session without storing another static token.",
            "复用本地已认证的 gh CLI 会话，无需额外保存静态令牌。",
        ))
        .build();

    let host_row = adw::EntryRow::builder()
        .title(tr("GitHub Hostname", "GitHub 主机名"))
        .text(desc.default_hostname.as_deref().unwrap_or("github.com"))
        .build();
    group.add(&host_row);
    vbox.append(&group);

    let discover_btn = gtk4::Button::builder()
        .label(tr("Discover gh Accounts", "扫描 gh 已登录账户"))
        .halign(gtk4::Align::End)
        .build();
    discover_btn.add_css_class("pill");
    discover_btn.add_css_class("suggested-action");
    vbox.append(&discover_btn);

    let results_list = gtk4::ListBox::new();
    results_list.add_css_class("boxed-list");
    results_list.set_selection_mode(gtk4::SelectionMode::None);
    results_list.set_visible(false);
    vbox.append(&results_list);

    {
        let ctrl = controller;
        let dlg = dialog;
        let st_lbl = status_lbl;
        let cancel_ref = active_cancel;
        let list = results_list;
        discover_btn.connect_clicked(move |btn| {
            let host = host_row.text().trim().to_string();
            if host.is_empty() {
                set_error(&st_lbl, tr("Please enter a GitHub hostname.", "请输入 GitHub 主机名。"));
                return;
            }
            st_lbl.set_visible(false);
            btn.set_sensitive(false);

            let cancel = CancellationToken::new();
            *cancel_ref.borrow_mut() = Some(cancel.clone());

            let engine = ctrl.engine().clone();
            let c2 = ctrl.clone();
            let d2 = dlg.clone();
            let b2 = btn.clone();
            let st2 = st_lbl.clone();
            let list2 = list.clone();
            let host2 = host.clone();

            runtime::run_on_tokio_then_glib(
                async move {
                    engine
                        .accounts()
                        .discover_github_cli_accounts(&host, Some(&cancel))
                        .await
                },
                move |res| {
                    b2.set_sensitive(true);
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
                                    "未找到此主机的 gh CLI 登录账户，请先运行 `gh auth login`。",
                                ),
                            );
                        }
                        Ok(accounts) => {
                            list2.set_visible(true);
                            for discovered in accounts {
                                let label = match &discovered.identity {
                                    GitHubCliIdentity::Account { login } => format!("@{login}"),
                                    GitHubCliIdentity::Environment => {
                                        tr("Environment Token (GH_TOKEN)", "环境变量令牌 (GH_TOKEN)")
                                            .to_string()
                                    }
                                    _ => tr("gh CLI Account", "gh CLI 账户").to_string(),
                                };
                                let sub = discovered
                                    .token_source
                                    .as_deref()
                                    .unwrap_or("gh CLI");
                                let row = adw::ActionRow::builder()
                                    .title(&label)
                                    .subtitle(sub)
                                    .build();
                                let icon = gtk4::Image::from_icon_name("fc-terminal-symbolic");
                                row.add_prefix(&icon);

                                let conn_btn = gtk4::Button::builder()
                                    .label(tr("Connect", "连接"))
                                    .valign(gtk4::Align::Center)
                                    .build();
                                conn_btn.add_css_class("suggested-action");
                                let c3 = c2.clone();
                                let d3 = d2.clone();
                                let st3 = st2.clone();
                                let h3 = host2.clone();
                                let ident = discovered.identity.clone();
                                conn_btn.connect_clicked(move |cb| {
                                    cb.set_sensitive(false);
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
                                                .add_github_cli(&h4, Some(id4), None)
                                                .await;
                                            if let Ok(ref acct) = res {
                                                let _ = eng
                                                    .notifications()
                                                    .refresh_account(&acct.id, true, None)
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
                                                    c4.show_toast(&format!(
                                                        "{} {}",
                                                        tr("Connected", "已连接"),
                                                        acct.display_handle()
                                                    ));
                                                }
                                                Err(e) => set_error(&st4, e.message()),
                                            }
                                        },
                                    );
                                });
                                row.add_suffix(&conn_btn);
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
        });
    }

    vbox
}

fn set_error(label: &gtk4::Label, message: &str) {
    label.set_text(message);
    label.add_css_class("fc-icon-error");
    label.set_visible(true);
}
