//! Native `adw::Dialog` (`480×648`) + `adw::NavigationView` for enrolling any of ForgeCue's
//! 15 built-in notification sources.
//!
//! GNOME 48 Circle Award craft:
//! - Page 1: Clean single-line header (`Add Notification Source`), pinned non-scrolling search
//!   strip in `ToolbarView` top bar (without an intrusive auto-focus ring on initial open), and
//!   categorized `adw::PreferencesGroup`s with all 15 bespoke per-provider 16×16 GNOME symbolic
//!   SVGs (`icons::forge_icon(&desc.forge)`) and zero redundant pill badges.
//! - Page 2: Dynamic auth form using Libadwaita 1.7 `adw::ToggleGroup` (`.round`), centered
//!   standalone `.pill.suggested-action` primary CTAs, and `adw::Spinner` during verification.

use std::cell::RefCell;
use std::rc::Rc;

use forgecue::{
    CancellationToken, CredentialRequirement, DeviceFlowPollResult, ForgeKind, GitHubCliIdentity,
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

/// Construct an `adw::Dialog` (`480×648`) hosting the two-step Add Account `adw::NavigationView`.
pub fn build_add_account_dialog(controller: AppController) -> adw::Dialog {
    build_add_account_dialog_for_demo(controller, None, None, None)
}

/// Construct the Add Account `adw::Dialog`, optionally pre-navigated to a provider step & auth
/// tab (with optional preview device code) for deterministic `--screenshot-demo` captures.
pub fn build_add_account_dialog_for_demo(
    controller: AppController,
    initial_forge: Option<ForgeKind>,
    initial_auth_tab: Option<&str>,
    preview_device_code: Option<&str>,
) -> adw::Dialog {
    let dialog = adw::Dialog::builder()
        .title(tr("Add Account", "添加账户"))
        .content_width(480)
        .content_height(648)
        .build();

    let nav_view = adw::NavigationView::new();
    let picker_page =
        build_provider_picker_page(controller.clone(), nav_view.clone(), dialog.clone());
    nav_view.add(&picker_page);

    if let Some(forge) = initial_forge {
        let desc = controller
            .engine()
            .capabilities()
            .providers()
            .into_iter()
            .find(|p| p.forge == forge)
            .unwrap_or_else(|| forge.descriptor());
        let auth_page = build_auth_page_inner(
            controller,
            desc,
            dialog.clone(),
            initial_auth_tab,
            preview_device_code,
        );
        nav_view.push(&auth_page);
    }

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
    let title = adw::WindowTitle::new(tr("Add Notification Source", "添加通知来源"), "");
    header.set_title_widget(Some(&title));
    toolbar.add_top_bar(&header);

    // Pinned non-scrolling search strip in ToolbarView top bar (GNOME Contacts pattern).
    let search_entry = gtk4::SearchEntry::builder()
        .placeholder_text(tr("Filter sources", "筛选通知来源"))
        .hexpand(true)
        .build();
    let search_clamp = adw::Clamp::builder()
        .maximum_size(480)
        .margin_top(2)
        .margin_bottom(10)
        .margin_start(16)
        .margin_end(16)
        .child(&search_entry)
        .build();
    toolbar.add_top_bar(&search_clamp);

    let vbox = gtk4::Box::new(gtk4::Orientation::Vertical, 18);
    vbox.set_margin_top(8);
    vbox.set_margin_bottom(24);
    vbox.set_margin_start(16);
    vbox.set_margin_end(16);

    let empty_search_lbl = gtk4::Label::new(Some(tr(
        "No notification sources match your search",
        "未找到匹配的通知来源",
    )));
    empty_search_lbl.add_css_class("dimmed");
    empty_search_lbl.set_margin_top(24);
    empty_search_lbl.set_visible(false);

    // Track (group, Vec<(search_haystack_lower, row)>) for live filtering.
    let mut filter_groups: Vec<(adw::PreferencesGroup, Vec<(String, adw::ActionRow)>)> = Vec::new();

    let providers = controller.engine().capabilities().providers();
    for &cat in SourceCategory::ALL {
        let matching: Vec<&ProviderDescriptor> =
            providers.iter().filter(|p| p.category == cat).collect();
        if matching.is_empty() {
            continue;
        }

        let cat_label = i18n::source_category_label(cat);
        let group = adw::PreferencesGroup::builder()
            .title(glib::markup_escape_text(cat_label))
            .build();

        let mut group_rows = Vec::with_capacity(matching.len());

        for desc in matching {
            let auth_hint = describe_provider_auth(desc);
            let provider_name = localized_provider_name(desc);
            let row = adw::ActionRow::builder()
                .title(provider_name)
                .subtitle(&auth_hint)
                .use_markup(false)
                .activatable(true)
                .build();

            let icon = gtk4::Image::from_icon_name(icons::forge_icon(&desc.forge));
            icon.set_pixel_size(18);
            row.add_prefix(&icon);

            let chevron = gtk4::Image::from_icon_name("fc-arrow-right-symbolic");
            chevron.add_css_class("dimmed");
            row.add_suffix(&chevron);

            let ctrl = controller.clone();
            let nav = nav_view.clone();
            let dlg = dialog.clone();
            let desc_owned = desc.clone();
            row.connect_activated(move |_| {
                let auth_page = build_auth_page_inner(
                    ctrl.clone(),
                    desc_owned.clone(),
                    dlg.clone(),
                    None,
                    None,
                );
                nav.push(&auth_page);
            });

            let haystack = format!(
                "{} {} {} {} {}",
                provider_name, desc.display_name, desc.id, cat_label, auth_hint
            )
            .to_lowercase();
            group.add(&row);
            group_rows.push((haystack, row));
        }

        vbox.append(&group);
        filter_groups.push((group, group_rows));
    }

    vbox.append(&empty_search_lbl);

    // Wire live search filter across groups and provider rows.
    {
        let empty_lbl = empty_search_lbl;
        search_entry.connect_search_changed(move |entry| {
            let needle = entry.text().trim().to_lowercase();
            let mut any_visible = false;
            for (group, rows) in &filter_groups {
                let mut group_visible = false;
                for (haystack, row) in rows {
                    let matched = needle.is_empty() || haystack.contains(&needle);
                    row.set_visible(matched);
                    if matched {
                        group_visible = true;
                        any_visible = true;
                    }
                }
                group.set_visible(group_visible);
            }
            empty_lbl.set_visible(!any_visible);
        });
    }

    let clamp = adw::Clamp::builder().maximum_size(480).child(&vbox).build();

    let scrolled = gtk4::ScrolledWindow::builder()
        .hscrollbar_policy(gtk4::PolicyType::Never)
        .vexpand(true)
        .child(&clamp)
        .build();
    toolbar.set_content(Some(&scrolled));

    // Avoid a glaring auto-focus ring on the pinned search entry on initial dialog open.
    {
        let dlg_ref = dialog;
        toolbar.connect_map(move |_| {
            let dlg_idle = dlg_ref.clone();
            glib::idle_add_local_once(move || {
                if let Some(win) = dlg_idle.root().and_downcast::<gtk4::Window>() {
                    gtk4::prelude::GtkWindowExt::set_focus(&win, gtk4::Widget::NONE);
                }
            });
        });
    }

    adw::NavigationPage::builder()
        .title(tr("Add Notification Source", "添加通知来源"))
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

fn localized_provider_name(desc: &ProviderDescriptor) -> &str {
    if desc.forge == ForgeKind::Feed {
        i18n::forge_label(&desc.forge)
    } else {
        desc.display_name.as_str()
    }
}

fn build_auth_page_inner(
    controller: AppController,
    desc: ProviderDescriptor,
    dialog: adw::Dialog,
    initial_auth_tab: Option<&str>,
    preview_device_code: Option<&str>,
) -> adw::NavigationPage {
    let provider_name = localized_provider_name(&desc).to_string();
    let toolbar = adw::ToolbarView::new();
    let header = adw::HeaderBar::new();
    let title = adw::WindowTitle::new(&provider_name, i18n::source_category_label(desc.category));
    header.set_title_widget(Some(&title));
    toolbar.add_top_bar(&header);

    let root_box = gtk4::Box::new(gtk4::Orientation::Vertical, 16);
    root_box.set_margin_top(16);
    root_box.set_margin_bottom(24);
    root_box.set_margin_start(18);
    root_box.set_margin_end(18);

    // Active cancellation token for in-flight auth / Device Flow / CLI discovery.
    let active_cancel: Rc<RefCell<Option<CancellationToken>>> = Rc::new(RefCell::new(None));
    {
        let cancel_ref = Rc::clone(&active_cancel);
        dialog.connect_closed(move |_| {
            cancel_active_token(&cancel_ref);
        });
    }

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
        let toggle_group = adw::ToggleGroup::builder()
            .homogeneous(false)
            .halign(gtk4::Align::Center)
            .build();
        toggle_group.add_css_class("round");

        let token_toggle = adw::Toggle::builder()
            .name("token")
            .label(tr("Access Token", "访问令牌"))
            .build();
        toggle_group.add(token_toggle);

        if desc.supports_device_flow {
            mode_stack.add_named(
                &build_device_flow_form(
                    controller.clone(),
                    desc.clone(),
                    dialog.clone(),
                    status_lbl.clone(),
                    Rc::clone(&active_cancel),
                    preview_device_code,
                ),
                Some("device"),
            );
            let dev_toggle = adw::Toggle::builder()
                .name("device")
                .label(tr("OAuth Device", "设备码登录"))
                .build();
            toggle_group.add(dev_toggle);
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
            let cli_toggle = adw::Toggle::builder().name("cli").label("gh CLI").build();
            toggle_group.add(cli_toggle);
        }

        let initial_tab = match initial_auth_tab {
            Some("device") if desc.supports_device_flow => "device",
            Some("cli") if desc.supports_cli_auth => "cli",
            _ => "token",
        };
        toggle_group.set_active_name(Some(initial_tab));
        mode_stack.set_visible_child_name(initial_tab);
        {
            let stk = mode_stack.clone();
            let err = status_lbl.clone();
            let cancel_ref = Rc::clone(&active_cancel);
            toggle_group.connect_active_name_notify(move |tg| {
                cancel_active_token(&cancel_ref);
                if let Some(name) = tg.active_name() {
                    err.set_visible(false);
                    stk.set_visible_child_name(name.as_str());
                }
            });
        }

        root_box.append(&toggle_group);
    }

    root_box.append(&mode_stack);
    root_box.append(&status_lbl);

    let clamp = adw::Clamp::builder()
        .maximum_size(460)
        .child(&root_box)
        .build();

    let scrolled = gtk4::ScrolledWindow::builder()
        .hscrollbar_policy(gtk4::PolicyType::Never)
        .vexpand(true)
        .child(&clamp)
        .build();
    toolbar.set_content(Some(&scrolled));

    let page = adw::NavigationPage::builder()
        .title(&provider_name)
        .tag(&desc.id)
        .child(&toolbar)
        .build();
    {
        let cancel_ref = active_cancel;
        page.connect_hidden(move |_| {
            cancel_active_token(&cancel_ref);
        });
    }
    page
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
                "Leave credentials blank for public feeds or topics, or provide a token for private sources",
                "公开订阅源或主题可直接留空凭据；若为私有来源请填写令牌",
            ),
            CredentialRequirement::BasicRequired => tr(
                "Enter your account username or email together with an app password or API token",
                "请输入用户名或邮箱以及对应的应用密码或 API 令牌",
            ),
            CredentialRequirement::TokenWithOptionalUsername => tr(
                "Provide a token. Add a username only when using HTTP Basic Auth or admin API keys",
                "请填写访问令牌；仅在使用 HTTP Basic 认证或管理员密钥时填写用户名",
            ),
            _ => tr(
                "Credentials are stored securely in your system keyring and never written to config.json",
                "令牌将安全保存在系统密钥环中，绝不会写入 config.json",
            ),
        })
        .build();

    let host_title = if desc.credential_requirement == CredentialRequirement::Optional {
        tr("URL or Hostname", "URL 或主机地址")
    } else {
        tr("Hostname / Instance URL", "主机名 / 实例地址")
    };
    let fixed_host = initial_host_text(&desc).to_string();
    let host_row: Option<adw::EntryRow> = if desc.hostname_editable {
        let row = adw::EntryRow::builder()
            .title(host_title)
            .text(&fixed_host)
            .build();
        if let Some(example) = host_example_hint(&desc) {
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

    if let Some(example) = host_example_hint(&desc) {
        let hint_lbl = gtk4::Label::new(Some(&format!("{}: {example}", tr("Example", "示例"))));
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

    let connect_btn = gtk4::Button::builder().label(tr("Connect", "连接")).build();
    connect_btn.add_css_class("pill");
    connect_btn.add_css_class("suggested-action");

    {
        let ctrl = controller;
        let dlg = dialog;
        let desc_c = desc;
        let host_e = host_row;
        let host_fixed = fixed_host;
        let user_e = user_row;
        let tok_e = token_row;
        let st_lbl = status_lbl;
        let sp = spinner;
        let cancel_ref = active_cancel;
        connect_btn.connect_clicked(move |btn| {
            let host = host_e
                .as_ref()
                .map_or_else(|| host_fixed.clone(), |e| e.text().trim().to_string());
            let token_raw = tok_e.text().trim().to_string();
            let username = user_e
                .as_ref()
                .map(|u| u.text().trim().to_string())
                .filter(|s| !s.is_empty());

            if host.is_empty() {
                set_error(
                    &st_lbl,
                    tr("Please enter a hostname or URL", "请输入主机地址或 URL"),
                );
                return;
            }
            if desc_c.credential_requirement != CredentialRequirement::Optional
                && token_raw.is_empty()
            {
                set_error(
                    &st_lbl,
                    tr("Please enter an access token", "请输入访问令牌"),
                );
                return;
            }
            if desc_c.credential_requirement == CredentialRequirement::BasicRequired
                && username.is_none()
            {
                set_error(
                    &st_lbl,
                    tr(
                        "This provider requires a username or email",
                        "此来源需要提供用户名或邮箱",
                    ),
                );
                return;
            }

            st_lbl.set_visible(false);
            btn.set_sensitive(false);
            sp.set_visible(true);

            let cancel = replace_active_token(&cancel_ref);
            let cancel_check = cancel.clone();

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
                            if !cancel_check.is_cancelled() {
                                set_error(&st2, err.message());
                            }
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
    preview_device_code: Option<&str>,
) -> gtk4::Box {
    let vbox = gtk4::Box::new(gtk4::Orientation::Vertical, 14);

    let group = adw::PreferencesGroup::builder()
        .title(tr("GitHub OAuth Device Flow", "GitHub OAuth 设备码授权"))
        .description(tr(
            "Enter your GitHub OAuth App Client ID to sign in safely in your browser without pasting tokens",
            "输入你的 GitHub OAuth App Client ID，即可在浏览器安全完成授权而无需粘贴令牌",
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

    let code_card = gtk4::Box::new(gtk4::Orientation::Vertical, 10);
    code_card.add_css_class("card");
    code_card.add_css_class("fc-device-card");
    code_card.set_visible(false);

    let code_hint = gtk4::Label::new(Some(tr(
        "Enter this code on GitHub to authorize ForgeCue:",
        "请在 GitHub 页面中输入以下设备码以授权 ForgeCue：",
    )));
    code_hint.add_css_class("dimmed");
    code_hint.set_wrap(true);
    code_card.append(&code_hint);

    let code_lbl = gtk4::Label::new(None);
    code_lbl.add_css_class("fc-device-code");
    code_lbl.add_css_class("numeric");
    code_lbl.set_halign(gtk4::Align::Center);
    code_lbl.set_selectable(true);
    code_card.append(&code_lbl);

    let code_actions = adw::WrapBox::builder()
        .child_spacing(8)
        .line_spacing(8)
        .align(0.5)
        .halign(gtk4::Align::Center)
        .build();

    let copy_code_btn = gtk4::Button::builder()
        .label(tr("Copy Code", "复制设备码"))
        .build();
    copy_code_btn.add_css_class("pill");
    let open_uri_btn = gtk4::Button::builder()
        .label(tr("Open Verification Page", "打开验证页面"))
        .build();
    open_uri_btn.add_css_class("pill");
    open_uri_btn.add_css_class("suggested-action");
    let cancel_btn = gtk4::Button::builder().label(tr("Cancel", "取消")).build();
    cancel_btn.add_css_class("pill");
    cancel_btn.add_css_class("flat");
    code_actions.append(&copy_code_btn);
    code_actions.append(&open_uri_btn);
    code_actions.append(&cancel_btn);
    code_card.append(&code_actions);

    let poll_row = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
    poll_row.set_halign(gtk4::Align::Center);
    poll_row.set_valign(gtk4::Align::Center);
    let poll_spinner = adw::Spinner::new();
    poll_row.append(&poll_spinner);
    let poll_status = gtk4::Label::new(Some(tr(
        "Waiting for browser authorization…",
        "正在等待浏览器确认授权…",
    )));
    poll_status.add_css_class("dimmed");
    poll_status.add_css_class("caption");
    poll_row.append(&poll_status);
    code_card.append(&poll_row);
    vbox.append(&code_card);

    let verification_url: Rc<RefCell<String>> = Rc::new(RefCell::new(String::new()));
    let user_code_val: Rc<RefCell<String>> = Rc::new(RefCell::new(String::new()));

    let start_row = gtk4::Box::new(gtk4::Orientation::Horizontal, 10);
    start_row.set_halign(gtk4::Align::Center);
    start_row.set_valign(gtk4::Align::Center);
    start_row.set_margin_top(6);

    let start_spinner = adw::Spinner::new();
    start_spinner.set_visible(false);
    start_row.append(&start_spinner);

    let start_btn = gtk4::Button::builder()
        .label(tr("Start Device Flow", "开始设备码登录"))
        .build();
    start_btn.add_css_class("pill");
    start_btn.add_css_class("suggested-action");
    start_row.append(&start_btn);

    if let Some(demo_code) = preview_device_code {
        client_id_row.set_text("Iv1.forgecue_demo");
        *user_code_val.borrow_mut() = demo_code.to_string();
        *verification_url.borrow_mut() = "https://github.com/login/device".to_string();
        code_lbl.set_text(demo_code);
        code_card.set_visible(true);
        start_row.set_visible(false);
    }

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

    {
        let cancel_ref = Rc::clone(&active_cancel);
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

    {
        let ctrl = controller;
        let dlg = dialog;
        let st_lbl = status_lbl;
        let cancel_ref = active_cancel;
        let card = code_card;
        let srow = start_row.clone();
        let clbl = code_lbl;
        let uri_ref = verification_url;
        let code_ref = user_code_val;
        let ssp = start_spinner;
        start_btn.connect_clicked(move |btn| {
            let host = host_row.text().trim().to_string();
            let cid = client_id_row.text().trim().to_string();
            if host.is_empty() || cid.is_empty() {
                set_error(
                    &st_lbl,
                    tr(
                        "Please enter both hostname and OAuth Client ID",
                        "请同时填写主机名和 OAuth Client ID",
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
            ssp.set_visible(true);
            let cancel = replace_active_token(&cancel_ref);
            let cancel_start = cancel.clone();

            let engine = ctrl.engine().clone();
            let c2 = ctrl.clone();
            let d2 = dlg.clone();
            let b2 = btn.clone();
            let srow2 = srow.clone();
            let ssp2 = ssp.clone();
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
                move |res| {
                    ssp2.set_visible(false);
                    match res {
                        Ok((mut session, cancel)) => {
                            if cancel.is_cancelled() {
                                b2.set_sensitive(true);
                                srow2.set_visible(true);
                                return;
                            }
                            *code2.borrow_mut() = session.user_code.clone();
                            *uri2.borrow_mut() = session.verification_uri.to_string();
                            clbl2.set_text(&session.user_code);
                            card2.set_visible(true);
                            srow2.set_visible(false);

                            let engine_poll = c2.engine().clone();
                            let c3 = c2.clone();
                            let d3 = d2.clone();
                            let b3 = b2.clone();
                            let srow3 = srow2.clone();
                            let st3 = st2.clone();
                            let card3 = card2.clone();
                            let cancel_poll_check = cancel.clone();

                            runtime::run_on_tokio_then_glib(
                                async move {
                                    loop {
                                        if cancel.is_cancelled() {
                                            return Err(
                                                tr("Sign-in cancelled", "登录已取消").to_string()
                                            );
                                        }
                                        match engine_poll
                                            .accounts()
                                            .poll_github_device_flow(
                                                &mut session,
                                                true,
                                                Some(&cancel),
                                            )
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
                                                return Err(tr(
                                                    "Unexpected device flow state",
                                                    "设备码状态异常",
                                                )
                                                .to_string());
                                            }
                                        }
                                    }
                                },
                                move |poll_res| {
                                    card3.set_visible(false);
                                    b3.set_sensitive(true);
                                    srow3.set_visible(true);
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
                                        Err(msg) => {
                                            if !cancel_poll_check.is_cancelled() {
                                                set_error(&st3, &msg);
                                            }
                                        }
                                    }
                                },
                            );
                        }
                        Err(err) => {
                            b2.set_sensitive(true);
                            srow2.set_visible(true);
                            if !cancel_start.is_cancelled() {
                                set_error(&st2, err.message());
                            }
                        }
                    }
                },
            );
        });
    }

    vbox.append(&start_row);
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
            "Reuse an existing authenticated gh CLI session without storing another static token",
            "复用本地已认证的 gh CLI 会话，无需额外保存静态令牌",
        ))
        .build();

    let host_row = adw::EntryRow::builder()
        .title(tr("GitHub Hostname", "GitHub 主机名"))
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
        .label(tr("Discover gh Accounts", "扫描 gh 已登录账户"))
        .build();
    discover_btn.add_css_class("pill");
    discover_btn.add_css_class("suggested-action");
    discover_row.append(&discover_btn);
    vbox.append(&discover_row);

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
        let dsp = discover_spinner;
        discover_btn.connect_clicked(move |btn| {
            let host = host_row.text().trim().to_string();
            if host.is_empty() {
                set_error(
                    &st_lbl,
                    tr("Please enter a GitHub hostname", "请输入 GitHub 主机名"),
                );
                return;
            }
            st_lbl.set_visible(false);
            btn.set_sensitive(false);
            dsp.set_visible(true);

            let cancel = replace_active_token(&cancel_ref);
            let cancel_discover = cancel.clone();

            let engine = ctrl.engine().clone();
            let c2 = ctrl.clone();
            let d2 = dlg.clone();
            let b2 = btn.clone();
            let dsp2 = dsp.clone();
            let st2 = st_lbl.clone();
            let list2 = list.clone();
            let host2 = host.clone();
            let cancel_ref2 = Rc::clone(&cancel_ref);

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
                                let sub = discovered.token_source.as_deref().unwrap_or("gh CLI");
                                let row = adw::ActionRow::builder()
                                    .title(&label)
                                    .subtitle(sub)
                                    .use_markup(false)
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
                                let cancel_ref_row = Rc::clone(&cancel_ref2);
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
                                                    c4.show_toast(&format!(
                                                        "{} {}",
                                                        tr("Connected", "已连接"),
                                                        acct.display_handle()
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

fn cancel_active_token(slot: &RefCell<Option<CancellationToken>>) {
    let prev = slot.borrow_mut().take();
    if let Some(tok) = prev {
        tok.cancel();
    }
}

fn replace_active_token(slot: &RefCell<Option<CancellationToken>>) -> CancellationToken {
    cancel_active_token(slot);
    let next = CancellationToken::new();
    *slot.borrow_mut() = Some(next.clone());
    next
}

fn set_error(label: &gtk4::Label, message: &str) {
    label.set_text(message);
    label.add_css_class("fc-icon-error");
    label.set_visible(true);
}

#[cfg(test)]
mod tests {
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

    #[test]
    fn replace_active_token_cancels_previous_in_flight_token() {
        let slot: RefCell<Option<CancellationToken>> = RefCell::new(None);
        let t1 = replace_active_token(&slot);
        assert!(!t1.is_cancelled());

        let t2 = replace_active_token(&slot);
        assert!(t1.is_cancelled(), "previous token must be cancelled");
        assert!(!t2.is_cancelled());

        cancel_active_token(&slot);
        assert!(t2.is_cancelled());
        assert!(slot.borrow().is_none());
    }
}
