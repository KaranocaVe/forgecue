//! Step 1 of Add Account: searchable categorized provider picker across all 15 built-in sources.

use forgecue::{AuthMethod, CredentialRequirement, ForgeKind, ProviderDescriptor, SourceCategory};
use gtk4::glib;
use gtk4::prelude::*;
use libadwaita as adw;
use libadwaita::prelude::*;

use crate::i18n::{self, tr, trc};
use crate::icons;
use crate::state::AppController;

use super::build_auth_page;

pub(super) fn build_provider_picker_page(
    controller: &AppController,
    nav_view: &adw::NavigationView,
    dialog: &adw::Dialog,
) -> adw::NavigationPage {
    let toolbar = adw::ToolbarView::new();
    let header = adw::HeaderBar::new();
    let title = adw::WindowTitle::new(tr("Add Notification Source"), "");
    header.set_title_widget(Some(&title));
    toolbar.add_top_bar(&header);

    let search_entry = gtk4::SearchEntry::builder()
        .placeholder_text(tr("Filter sources"))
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

    let empty_search_lbl = gtk4::Label::new(Some(tr("No notification sources match your search")));
    empty_search_lbl.add_css_class("dimmed");
    empty_search_lbl.set_margin_top(24);
    empty_search_lbl.set_visible(false);

    let filter_groups = build_category_groups(&vbox, controller, nav_view, dialog);
    vbox.append(&empty_search_lbl);

    wire_provider_search(&search_entry, filter_groups, empty_search_lbl);

    let clamp = adw::Clamp::builder().maximum_size(480).child(&vbox).build();
    let scrolled = gtk4::ScrolledWindow::builder()
        .hscrollbar_policy(gtk4::PolicyType::Never)
        .vexpand(true)
        .child(&clamp)
        .build();
    toolbar.set_content(Some(&scrolled));

    // Avoid a glaring auto-focus ring on the pinned search entry on initial dialog open.
    {
        let dlg_weak = dialog.downgrade();
        toolbar.connect_map(move |_| {
            let dlg_idle = dlg_weak.clone();
            glib::idle_add_local_once(move || {
                if let Some(dlg) = dlg_idle.upgrade()
                    && let Some(win) = dlg.root().and_downcast::<gtk4::Window>()
                {
                    gtk4::prelude::GtkWindowExt::set_focus(&win, gtk4::Widget::NONE);
                }
            });
        });
    }

    adw::NavigationPage::builder()
        .title(tr("Add Notification Source"))
        .tag("providers")
        .child(&toolbar)
        .build()
}

type ProviderFilterGroups = Vec<(adw::PreferencesGroup, Vec<(String, adw::ActionRow)>)>;

fn build_category_groups(
    vbox: &gtk4::Box,
    controller: &AppController,
    nav_view: &adw::NavigationView,
    dialog: &adw::Dialog,
) -> ProviderFilterGroups {
    let mut filter_groups = Vec::new();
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
            let row = build_provider_row(
                desc,
                provider_name,
                &auth_hint,
                controller,
                nav_view,
                dialog,
            );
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

    filter_groups
}

fn build_provider_row(
    desc: &ProviderDescriptor,
    provider_name: &str,
    auth_hint: &str,
    controller: &AppController,
    nav_view: &adw::NavigationView,
    dialog: &adw::Dialog,
) -> adw::ActionRow {
    let row = adw::ActionRow::builder()
        .title(provider_name)
        .subtitle(auth_hint)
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
        let auth_page = build_auth_page(ctrl.clone(), &desc_owned, dlg.clone());
        nav.push(&auth_page);
    });
    row
}

fn wire_provider_search(
    search_entry: &gtk4::SearchEntry,
    filter_groups: ProviderFilterGroups,
    empty_lbl: gtk4::Label,
) {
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

pub(super) fn describe_provider_auth(desc: &ProviderDescriptor) -> String {
    let mut parts: Vec<&str> = Vec::new();
    match desc.credential_requirement {
        CredentialRequirement::TokenRequired => parts.push(tr("Access Token")),
        CredentialRequirement::BasicRequired => {
            parts.push(tr("Username + App Token"));
        }
        CredentialRequirement::TokenWithOptionalUsername => {
            parts.push(tr("Token or Basic Auth"));
        }
        CredentialRequirement::Optional => {
            parts.push(tr("Public URL or Token"));
        }
        _ => parts.push(trc("credential-hint", "Token")),
    }
    if desc.supports_device_flow {
        parts.push(tr("OAuth Device Flow"));
    }
    if desc.supports_cli_auth {
        parts.push(i18n::auth_method_label(AuthMethod::GitHubCli));
    }
    parts.join(" · ")
}

pub(super) fn localized_provider_name(desc: &ProviderDescriptor) -> &str {
    if desc.forge == ForgeKind::Feed {
        i18n::forge_label(&desc.forge)
    } else {
        desc.display_name.as_str()
    }
}
