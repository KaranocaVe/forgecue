//! Filters preferences tab: visibility toggles and Include/Exclude `SearchToken` chip groups.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use forgecue::{SearchToken, parse_filter_token_list};
use gtk4::glib;
use gtk4::prelude::*;
use libadwaita as adw;
use libadwaita::prelude::*;

use crate::i18n::{self, tr};
use crate::state::{AppController, plain_toast};

use super::{attach_config_status_banner, connect_config_switch};

pub(super) fn build_filters_page(
    controller: AppController,
    dialog: &adw::PreferencesDialog,
) -> adw::PreferencesPage {
    let page = adw::PreferencesPage::builder()
        .name("filters")
        .title(tr("Filters"))
        .icon_name("fc-filter-symbolic")
        .build();

    let snap = controller.snapshot();
    let read_only = attach_config_status_banner(&page, &snap.config_status);

    let cfg = controller.engine().config().get();

    let quick_group = adw::PreferencesGroup::builder()
        .title(glib::markup_escape_text(tr("Visibility")))
        .build();

    let hide_bots = adw::SwitchRow::builder()
        .title(tr("Hide Bot Notifications"))
        .subtitle(tr(
            "Filter Dependabot, Renovate, and other bot-authored events without hiding alerts",
        ))
        .use_markup(false)
        .active(cfg.filters.hide_bots)
        .sensitive(!read_only)
        .build();
    connect_config_switch(&hide_bots, controller.clone(), dialog, true, |c, active| {
        c.filters.hide_bots = active;
    });
    quick_group.add(&hide_bots);

    let delay_active = cfg.settings.delay_notification_state;
    let hide_read = adw::SwitchRow::builder()
        .title(tr("Hide Read Notifications"))
        .subtitle(hide_read_subtitle(delay_active))
        .use_markup(false)
        .active(!controller.ui_state().show_read)
        .sensitive(!read_only && !delay_active)
        .build();
    {
        let ctrl = controller.clone();
        let dlg_weak = dialog.downgrade();
        let syncing = Rc::new(Cell::new(false));
        hide_read.connect_active_notify(move |row| {
            if syncing.get() {
                return;
            }
            let hide = row.is_active();
            let row_weak = row.downgrade();
            let dlg_ref = dlg_weak.clone();
            let sync_cb = Rc::clone(&syncing);
            ctrl.set_show_read(!hide, move |err| {
                if let Some(dlg) = dlg_ref.upgrade() {
                    dlg.add_toast(plain_toast(i18n::error_description(err.kind())));
                }
                if let Some(r) = row_weak.upgrade() {
                    sync_cb.set(true);
                    r.set_active(!hide);
                    sync_cb.set(false);
                }
            });
        });
    }
    quick_group.add(&hide_read);

    let delay_row = adw::SwitchRow::builder()
        .title(tr("Keep Read Until Next Sync"))
        .subtitle(tr(
            "Keep recently read notifications visible until the next refresh",
        ))
        .use_markup(false)
        .active(delay_active)
        .sensitive(!read_only)
        .build();
    connect_config_switch(&delay_row, controller.clone(), dialog, true, |c, active| {
        c.settings.delay_notification_state = active;
    });
    {
        let hide_read_weak = hide_read.downgrade();
        delay_row.connect_active_notify(move |row| {
            if let Some(hr) = hide_read_weak.upgrade() {
                let active = row.is_active();
                hr.set_sensitive(!read_only && !active);
                hr.set_subtitle(hide_read_subtitle(active));
            }
        });
    }
    quick_group.add(&delay_row);

    page.add(&quick_group);

    page.add(&build_token_group(
        controller.clone(),
        dialog,
        true,
        read_only,
        tr("Include Tokens"),
        tr("Only show notifications matching tokens such as org:forgecue, repo:org/app, source:github, urgency:high"),
    ));

    page.add(&build_token_group(
        controller,
        dialog,
        false,
        read_only,
        tr("Exclude Tokens"),
        tr("Hide notifications matching tokens such as author:dependabot, title:chore, source:feed"),
    ));

    page
}

fn hide_read_subtitle(delay_active: bool) -> &'static str {
    if delay_active {
        tr("Paused while “Keep Read Until Next Sync” is enabled")
    } else {
        tr("Only show unread notifications in the inbox")
    }
}

fn build_token_group(
    controller: AppController,
    dialog: &adw::PreferencesDialog,
    is_include: bool,
    read_only: bool,
    title: &str,
    description: &str,
) -> adw::PreferencesGroup {
    let group = adw::PreferencesGroup::builder()
        .title(glib::markup_escape_text(title))
        .description(glib::markup_escape_text(description))
        .build();

    let entry = adw::EntryRow::builder()
        .title(tr("Add filter token"))
        .use_markup(false)
        .show_apply_button(true)
        .sensitive(!read_only)
        .build();

    let validation_lbl = gtk4::Label::new(None);
    validation_lbl.add_css_class("caption");
    validation_lbl.add_css_class("fc-icon-error");
    validation_lbl.set_xalign(0.0);
    validation_lbl.set_wrap(true);
    validation_lbl.set_margin_start(4);
    validation_lbl.set_margin_top(4);
    validation_lbl.set_visible(false);

    let tokens_box = adw::WrapBox::builder()
        .child_spacing(6)
        .line_spacing(6)
        .margin_top(8)
        .build();

    let rebuild_weak: Rc<RefCell<Weak<dyn Fn()>>> = Rc::new(RefCell::new(Weak::<fn()>::new()));

    let rebuild_tokens: Rc<dyn Fn()> = {
        let ctrl = controller.clone();
        let wrap = tokens_box.clone();
        let dlg_weak = dialog.downgrade();
        let self_weak = Rc::clone(&rebuild_weak);
        Rc::new(move || {
            while let Some(child) = wrap.first_child() {
                wrap.remove(&child);
            }
            let cfg = ctrl.engine().config().get();
            let list = if is_include {
                cfg.filters.include_search_tokens
            } else {
                cfg.filters.exclude_search_tokens
            };
            wrap.set_visible(!list.is_empty());

            for tok in list {
                let chip =
                    build_token_chip(&tok, is_include, read_only, &ctrl, &dlg_weak, &self_weak);
                wrap.append(&chip);
            }
        })
    };

    *rebuild_weak.borrow_mut() = Rc::downgrade(&rebuild_tokens);
    rebuild_tokens();

    wire_token_entry_validation(&entry, &validation_lbl);
    wire_token_entry_apply(
        &entry,
        controller,
        dialog,
        is_include,
        &validation_lbl,
        rebuild_tokens,
    );

    group.add(&entry);
    group.add(&validation_lbl);
    group.add(&tokens_box);
    group
}

fn build_token_chip(
    tok: &SearchToken,
    is_include: bool,
    read_only: bool,
    ctrl: &AppController,
    dlg_weak: &glib::WeakRef<adw::PreferencesDialog>,
    rebuild_weak: &Rc<RefCell<Weak<dyn Fn()>>>,
) -> gtk4::Box {
    let canonical = tok.canonical();
    let chip = gtk4::Box::new(gtk4::Orientation::Horizontal, 6);
    chip.add_css_class("fc-filter-chip");
    chip.add_css_class(if is_include {
        "fc-filter-chip-accent"
    } else {
        "fc-filter-chip-warning"
    });
    chip.set_valign(gtk4::Align::Center);

    let dot = gtk4::Box::new(gtk4::Orientation::Horizontal, 0);
    dot.add_css_class("fc-filter-dot");
    dot.add_css_class(if is_include {
        "fc-filter-dot-accent"
    } else {
        "fc-filter-dot-warning"
    });
    dot.set_valign(gtk4::Align::Center);
    chip.append(&dot);

    let tok_lbl = gtk4::Label::new(Some(&canonical));
    tok_lbl.set_valign(gtk4::Align::Center);
    chip.append(&tok_lbl);

    let rm_icon = gtk4::Image::from_icon_name("fc-close-symbolic");
    rm_icon.set_pixel_size(12);
    rm_icon.add_css_class("dimmed");
    let rm_btn = gtk4::Button::builder()
        .child(&rm_icon)
        .tooltip_text(tr("Remove token"))
        .valign(gtk4::Align::Center)
        .sensitive(!read_only)
        .build();
    rm_btn.add_css_class("flat");
    rm_btn.add_css_class("circular");
    rm_btn.add_css_class("fc-chip-remove-btn");

    let c2 = ctrl.clone();
    let d_weak = dlg_weak.clone();
    let weak_cb = Rc::clone(rebuild_weak);
    let target_tok = tok.clone();
    rm_btn.connect_clicked(move |_| {
        let target = target_tok.clone();
        let ctrl_cb = c2.clone();
        let dlg_cb = d_weak.clone();
        let weak_done = Rc::clone(&weak_cb);
        c2.modify_config(
            move |c| {
                let vec = if is_include {
                    &mut c.filters.include_search_tokens
                } else {
                    &mut c.filters.exclude_search_tokens
                };
                vec.retain(|t| t != &target);
            },
            move |res| match res {
                Ok(_) => {
                    ctrl_cb.notify_listeners();
                    let weak_idle = Rc::clone(&weak_done);
                    glib::idle_add_local_once(move || {
                        let maybe_cb = weak_idle.borrow().upgrade();
                        if let Some(cb) = maybe_cb {
                            cb();
                        }
                    });
                }
                Err(err) => {
                    if let Some(dlg) = dlg_cb.upgrade() {
                        dlg.add_toast(plain_toast(i18n::error_description(err.kind())));
                    }
                }
            },
        );
    });
    chip.append(&rm_btn);
    chip
}

fn wire_token_entry_validation(entry: &adw::EntryRow, validation_lbl: &gtk4::Label) {
    let err_lbl = validation_lbl.clone();
    entry.connect_changed(move |e| {
        let txt = e.text();
        if txt.trim().is_empty() {
            err_lbl.set_visible(false);
            e.remove_css_class("error");
        } else {
            match parse_filter_token_list(&txt) {
                Ok(_) => {
                    err_lbl.set_visible(false);
                    e.remove_css_class("error");
                }
                Err(msg) => {
                    err_lbl.set_text(&msg);
                    err_lbl.set_visible(true);
                    e.add_css_class("error");
                }
            }
        }
    });
}

fn wire_token_entry_apply(
    entry: &adw::EntryRow,
    ctrl: AppController,
    dialog: &adw::PreferencesDialog,
    is_include: bool,
    validation_lbl: &gtk4::Label,
    rebuild: Rc<dyn Fn()>,
) {
    let err_lbl = validation_lbl.clone();
    let dlg_weak = dialog.downgrade();
    entry.connect_apply(move |e| {
        let raw = e.text();
        if raw.trim().is_empty() {
            return;
        }
        match parse_filter_token_list(&raw) {
            Ok(tokens) if !tokens.is_empty() => {
                let inserted = Arc::new(AtomicBool::new(false));
                let inserted_flag = Arc::clone(&inserted);
                let entry_weak = e.downgrade();
                let err_weak = err_lbl.downgrade();
                let dlg_cb = dlg_weak.clone();
                let ctrl_cb = ctrl.clone();
                let rebuild_cb = Rc::clone(&rebuild);
                ctrl.modify_config(
                    move |c| {
                        let list = if is_include {
                            &mut c.filters.include_search_tokens
                        } else {
                            &mut c.filters.exclude_search_tokens
                        };
                        for token in tokens {
                            if push_unique_search_token(list, token) {
                                inserted_flag.store(true, Ordering::Release);
                            }
                        }
                    },
                    move |res| match res {
                        Ok(_) => {
                            if let Some(entry_ref) = entry_weak.upgrade() {
                                entry_ref.set_text("");
                                entry_ref.remove_css_class("error");
                            }
                            if let Some(lbl) = err_weak.upgrade() {
                                lbl.set_visible(false);
                            }
                            rebuild_cb();
                            if inserted.load(Ordering::Acquire) {
                                ctrl_cb.notify_listeners();
                                if let Some(dlg) = dlg_cb.upgrade() {
                                    dlg.add_toast(plain_toast(tr("Filter token saved")));
                                }
                            }
                        }
                        Err(err) => {
                            let desc = i18n::error_description(err.kind());
                            if let Some(lbl) = err_weak.upgrade() {
                                lbl.set_text(desc);
                                lbl.set_visible(true);
                            }
                            if let Some(dlg) = dlg_cb.upgrade() {
                                dlg.add_toast(plain_toast(desc));
                            }
                        }
                    },
                );
            }
            Ok(_) => {}
            Err(msg) => {
                err_lbl.set_text(&msg);
                err_lbl.set_visible(true);
                e.add_css_class("error");
            }
        }
    });
}

fn push_unique_search_token(tokens: &mut Vec<SearchToken>, token: SearchToken) -> bool {
    if tokens.contains(&token) {
        return false;
    }
    tokens.push(token);
    true
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used)]

    use super::*;

    #[test]
    fn push_unique_search_token_deduplicates_identical_tokens() {
        let mut tokens = Vec::new();
        let t1 = SearchToken::parse("org:forgecue").expect("valid token");
        let t2 = SearchToken::parse("org:forgecue").expect("valid duplicate token");
        let t3 = SearchToken::parse("author:dependabot").expect("valid distinct token");

        assert!(push_unique_search_token(&mut tokens, t1));
        assert!(!push_unique_search_token(&mut tokens, t2));
        assert!(push_unique_search_token(&mut tokens, t3));
        assert_eq!(tokens.len(), 2);
    }
}
