//! Native `adw::Dialog` (`480×620`) + `adw::ToastOverlay` + `adw::NavigationView` for enrolling
//! any of ForgeCue's 15 built-in notification sources.

mod auth_form;
mod device_flow;
mod provider_picker;

use std::cell::RefCell;
use std::rc::Rc;

#[cfg(feature = "screenshot-demo")]
use forgecue::ForgeKind;
use forgecue::{AuthMethod, CancellationToken, ProviderDescriptor};
use gtk4::glib;
use gtk4::prelude::*;
use libadwaita as adw;
use libadwaita::prelude::*;

use crate::i18n::{self, tr};
use crate::state::AppController;

use self::auth_form::{build_gh_cli_form, build_token_or_public_form};
use self::device_flow::build_device_flow_form;
use self::provider_picker::{build_provider_picker_page, localized_provider_name};

/// Shared weak dialog/toast handles and single dialog-scoped cancellation slot passed to Step 2.
#[derive(Clone)]
pub(super) struct AddAccountDialogCtx {
    pub(super) dialog_weak: glib::WeakRef<adw::Dialog>,
    pub(super) toast_weak: glib::WeakRef<adw::ToastOverlay>,
    pub(super) active_cancel: Rc<RefCell<Option<CancellationToken>>>,
}

fn create_dialog_shell(
    controller: &AppController,
) -> (adw::Dialog, adw::NavigationView, AddAccountDialogCtx) {
    let dialog = adw::Dialog::builder()
        .title(tr("Add Account"))
        .content_width(480)
        .content_height(620)
        .build();

    let active_cancel: Rc<RefCell<Option<CancellationToken>>> = Rc::new(RefCell::new(None));
    {
        let cancel_ref = Rc::clone(&active_cancel);
        dialog.connect_closed(move |_| {
            cancel_active_token(&cancel_ref);
        });
    }

    let toast_overlay = adw::ToastOverlay::new();
    let nav_view = adw::NavigationView::new();
    let ctx = AddAccountDialogCtx {
        dialog_weak: dialog.downgrade(),
        toast_weak: toast_overlay.downgrade(),
        active_cancel,
    };

    let picker_page = build_provider_picker_page(controller, &nav_view, &ctx);
    nav_view.add(&picker_page);

    toast_overlay.set_child(Some(&nav_view));
    dialog.set_child(Some(&toast_overlay));
    (dialog, nav_view, ctx)
}

/// Construct an `adw::Dialog` (`480×620`) hosting the two-step Add Account `adw::NavigationView`.
pub(crate) fn build_add_account_dialog(controller: &AppController) -> adw::Dialog {
    let (dialog, _nav_view, _ctx) = create_dialog_shell(controller);
    dialog
}

/// Construct the Add Account `adw::Dialog`, optionally pre-navigated to a provider step & auth
/// tab (with optional preview device code) for deterministic `--screenshot-demo` captures.
#[cfg(feature = "screenshot-demo")]
pub(crate) fn build_add_account_dialog_for_demo(
    controller: AppController,
    initial_forge: Option<ForgeKind>,
    initial_auth_tab: Option<&str>,
    preview_device_code: Option<&str>,
) -> adw::Dialog {
    let (dialog, nav_view, ctx) = create_dialog_shell(&controller);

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
            &desc,
            ctx,
            initial_auth_tab,
            preview_device_code,
        );
        nav_view.push(&auth_page);
    }

    dialog
}

pub(super) fn build_auth_page(
    controller: AppController,
    desc: &ProviderDescriptor,
    ctx: AddAccountDialogCtx,
) -> adw::NavigationPage {
    #[cfg(feature = "screenshot-demo")]
    {
        build_auth_page_inner(controller, desc, ctx, None, None)
    }
    #[cfg(not(feature = "screenshot-demo"))]
    {
        build_auth_page_inner(controller, desc, ctx)
    }
}

fn build_auth_page_inner(
    controller: AppController,
    desc: &ProviderDescriptor,
    ctx: AddAccountDialogCtx,
    #[cfg(feature = "screenshot-demo")] initial_auth_tab: Option<&str>,
    #[cfg(feature = "screenshot-demo")] preview_device_code: Option<&str>,
) -> adw::NavigationPage {
    let provider_name = localized_provider_name(desc).to_string();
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

    let status_lbl = gtk4::Label::new(None);
    status_lbl.set_wrap(true);
    status_lbl.set_xalign(0.0);
    status_lbl.add_css_class("caption");
    status_lbl.set_visible(false);

    let mode_stack = gtk4::Stack::new();
    mode_stack.set_vhomogeneous(false);
    mode_stack.add_named(
        &build_token_or_public_form(
            controller.clone(),
            desc.clone(),
            ctx.dialog_weak.clone(),
            &status_lbl,
            Rc::clone(&ctx.active_cancel),
        ),
        Some("token"),
    );

    if desc.supports_device_flow || desc.supports_cli_auth {
        let toggle_group = build_auth_mode_selector(
            &mode_stack,
            controller,
            desc,
            ctx.clone(),
            &status_lbl,
            #[cfg(feature = "screenshot-demo")]
            initial_auth_tab,
            #[cfg(feature = "screenshot-demo")]
            preview_device_code,
        );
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
        let cancel_ref = ctx.active_cancel;
        page.connect_hidden(move |_| {
            cancel_active_token(&cancel_ref);
        });
    }
    page
}

fn build_auth_mode_selector(
    mode_stack: &gtk4::Stack,
    controller: AppController,
    desc: &ProviderDescriptor,
    ctx: AddAccountDialogCtx,
    status_lbl: &gtk4::Label,
    #[cfg(feature = "screenshot-demo")] initial_auth_tab: Option<&str>,
    #[cfg(feature = "screenshot-demo")] preview_device_code: Option<&str>,
) -> adw::ToggleGroup {
    let toggle_group = adw::ToggleGroup::builder()
        .homogeneous(false)
        .halign(gtk4::Align::Center)
        .build();
    toggle_group.add_css_class("round");

    let token_toggle = adw::Toggle::builder()
        .name("token")
        .label(tr("Access Token"))
        .build();
    toggle_group.add(token_toggle);

    if desc.supports_device_flow {
        mode_stack.add_named(
            &build_device_flow_form(
                controller.clone(),
                desc,
                ctx.clone(),
                status_lbl,
                #[cfg(feature = "screenshot-demo")]
                preview_device_code,
            ),
            Some("device"),
        );
        let dev_toggle = adw::Toggle::builder()
            .name("device")
            .label(tr("OAuth Device"))
            .build();
        toggle_group.add(dev_toggle);
    }

    if desc.supports_cli_auth {
        mode_stack.add_named(
            &build_gh_cli_form(
                controller,
                desc,
                ctx.dialog_weak.clone(),
                status_lbl,
                Rc::clone(&ctx.active_cancel),
            ),
            Some("cli"),
        );
        let cli_toggle = adw::Toggle::builder()
            .name("cli")
            .label(i18n::auth_method_label(AuthMethod::GitHubCli))
            .build();
        toggle_group.add(cli_toggle);
    }

    #[cfg(feature = "screenshot-demo")]
    let initial_tab = match initial_auth_tab {
        Some("device") if desc.supports_device_flow => "device",
        Some("cli") if desc.supports_cli_auth => "cli",
        _ => "token",
    };
    #[cfg(not(feature = "screenshot-demo"))]
    let initial_tab = "token";

    toggle_group.set_active_name(Some(initial_tab));
    mode_stack.set_visible_child_name(initial_tab);
    {
        let stk_weak = mode_stack.downgrade();
        let err_weak = status_lbl.downgrade();
        let cancel_ref = ctx.active_cancel;
        toggle_group.connect_active_name_notify(move |tg| {
            cancel_active_token(&cancel_ref);
            if let Some(name) = tg.active_name() {
                if let Some(err) = err_weak.upgrade() {
                    err.set_visible(false);
                }
                if let Some(stk) = stk_weak.upgrade() {
                    stk.set_visible_child_name(name.as_str());
                }
            }
        });
    }

    toggle_group
}

pub(super) fn cancel_active_token(slot: &RefCell<Option<CancellationToken>>) {
    let prev = slot.borrow_mut().take();
    if let Some(tok) = prev {
        tok.cancel();
    }
}

pub(super) fn replace_active_token(slot: &RefCell<Option<CancellationToken>>) -> CancellationToken {
    cancel_active_token(slot);
    let next = CancellationToken::new();
    *slot.borrow_mut() = Some(next.clone());
    next
}

pub(super) fn set_error(label: &gtk4::Label, message: &str) {
    label.set_text(message);
    label.add_css_class("fc-icon-error");
    label.set_visible(true);
}

#[cfg(test)]
mod tests {
    use super::*;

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
