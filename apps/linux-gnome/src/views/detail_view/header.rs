//! Open editorial hero section for the Detail reader pane.

use chrono::{Local, Utc};
use forgecue::{ForgeCapabilities, Notification, ReadStateOwnership, Urgency, UserType};
use gtk4::prelude::*;
use libadwaita as adw;
use libadwaita::prelude::*;

use crate::i18n::{self, tr, tr_fmt, trn};
use crate::icons;
use crate::state::AppController;
use crate::views::{
    confirm_destructive_delete, make_status_indicator, notification_container_label,
    state_semantic_classes,
};

/// Open editorial hero rendered directly on `--window-bg-color` (zero `.card` wrapper).
pub(super) fn build_editorial_hero(
    notif: &Notification,
    caps: &ForgeCapabilities,
    controller: &AppController,
) -> gtk4::Box {
    let hero = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
    hero.add_css_class("fc-detail-header");

    hero.append(&build_kicker(notif, controller.is_demo_mode()));

    let title_lbl = gtk4::Label::new(Some(&notif.subject.title));
    title_lbl.add_css_class("title-2");
    title_lbl.set_xalign(0.0);
    title_lbl.set_margin_top(6);
    title_lbl.set_wrap(true);
    title_lbl.set_wrap_mode(gtk4::pango::WrapMode::WordChar);
    title_lbl.set_selectable(true);
    hero.append(&title_lbl);

    hero.append(&build_author_row(notif, caps));

    if let Some(excerpt) = notif
        .subject
        .excerpt
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let prose = gtk4::Label::new(Some(excerpt));
        prose.add_css_class("body");
        prose.add_css_class("fc-editorial-body");
        prose.set_xalign(0.0);
        prose.set_margin_top(10);
        prose.set_wrap(true);
        prose.set_wrap_mode(gtk4::pango::WrapMode::WordChar);
        prose.set_selectable(true);
        hero.append(&prose);
    }

    hero.append(&build_action_strip(notif, caps, controller));
    hero
}

fn build_kicker(notif: &Notification, demo_mode: bool) -> gtk4::Box {
    let urgency = notif.effective_urgency();
    let kicker = gtk4::Box::new(gtk4::Orientation::Horizontal, 6);
    kicker.set_valign(gtk4::Align::Center);

    let provider_icon = gtk4::Image::from_icon_name(icons::forge_icon(&notif.forge));
    provider_icon.set_pixel_size(16);
    provider_icon.add_css_class("dimmed");
    kicker.append(&provider_icon);

    let container_name = notification_container_label(notif, demo_mode);
    let repo_lbl = gtk4::Label::new(Some(&container_name));
    repo_lbl.add_css_class("caption-heading");
    repo_lbl.add_css_class("dimmed");
    repo_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
    kicker.append(&repo_lbl);

    let sep = gtk4::Label::new(Some("·"));
    sep.add_css_class("caption");
    sep.add_css_class("dimmed");
    kicker.append(&sep);

    let kicker_suffix = notif
        .subject
        .identifier(&notif.forge)
        .unwrap_or_else(|| i18n::subject_type_label(notif.subject.subject_type).to_string());
    let id_lbl = gtk4::Label::new(Some(&kicker_suffix));
    id_lbl.add_css_class("caption");
    id_lbl.add_css_class("numeric");
    id_lbl.add_css_class("dimmed");
    kicker.append(&id_lbl);

    let spacer = gtk4::Box::new(gtk4::Orientation::Horizontal, 0);
    spacer.set_hexpand(true);
    kicker.append(&spacer);

    let has_status = append_status_indicator(&kicker, notif, urgency);
    if notif.subject.is_stacked {
        append_stack_indicator(&kicker, notif, has_status);
    }

    kicker
}

fn append_status_indicator(kicker: &gtk4::Box, notif: &Notification, urgency: Urgency) -> bool {
    if urgency == Urgency::Urgent {
        kicker.append(&make_status_indicator(
            i18n::urgency_label(Urgency::Urgent),
            "fc-status-dot-error",
            "fc-icon-error",
        ));
        return true;
    }
    if let Some(state) = notif.subject.state {
        let (dot_cls, txt_cls) = state_semantic_classes(state);
        kicker.append(&make_status_indicator(
            i18n::subject_state_label(state),
            dot_cls,
            txt_cls,
        ));
        return true;
    }
    if urgency == Urgency::High {
        kicker.append(&make_status_indicator(
            i18n::urgency_label(Urgency::High),
            "fc-status-dot-warning",
            "fc-icon-warning",
        ));
        return true;
    }
    false
}

fn append_stack_indicator(kicker: &gtk4::Box, notif: &Notification, has_status: bool) {
    if has_status {
        let dot_sep = gtk4::Label::new(Some("·"));
        dot_sep.add_css_class("caption");
        dot_sep.add_css_class("dimmed");
        kicker.append(&dot_sep);
    }
    let stack_box = gtk4::Box::new(gtk4::Orientation::Horizontal, 4);
    stack_box.set_valign(gtk4::Align::Center);
    let s_icon = gtk4::Image::from_icon_name("fc-stack-symbolic");
    s_icon.set_pixel_size(12);
    s_icon.add_css_class("dimmed");
    stack_box.append(&s_icon);

    let stack_text = match (notif.subject.stack_position, notif.subject.stack_depth) {
        (Some(pos), Some(depth)) => {
            let pos_str = pos.to_string();
            let depth_str = depth.to_string();
            tr_fmt(
                tr("Stack {position}/{depth}"),
                &[("position", &pos_str), ("depth", &depth_str)],
            )
        }
        _ => tr("Stack").to_string(),
    };
    let s_lbl = gtk4::Label::new(Some(&stack_text));
    s_lbl.add_css_class("caption");
    s_lbl.add_css_class("numeric");
    s_lbl.add_css_class("dimmed");
    stack_box.append(&s_lbl);
    kicker.append(&stack_box);
}

fn build_author_row(notif: &Notification, caps: &ForgeCapabilities) -> gtk4::Box {
    let author_row = gtk4::Box::new(gtk4::Orientation::Horizontal, 10);
    author_row.set_margin_top(8);
    author_row.set_valign(gtk4::Align::Center);

    let (avatar_widget, author_primary, is_bot) = resolve_actor_presentation(notif);
    author_row.append(&avatar_widget);

    let meta_col = gtk4::Box::new(gtk4::Orientation::Vertical, 1);
    meta_col.set_hexpand(true);

    let name_line = gtk4::Box::new(gtk4::Orientation::Horizontal, 6);
    name_line.set_valign(gtk4::Align::Center);
    let name_lbl = gtk4::Label::new(Some(&author_primary));
    name_lbl.add_css_class("heading");
    name_lbl.set_xalign(0.0);
    name_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
    name_line.append(&name_lbl);
    if is_bot {
        let bot_lbl = gtk4::Label::new(Some(tr("Bot")));
        bot_lbl.add_css_class("caption");
        bot_lbl.add_css_class("dimmed");
        bot_lbl.set_valign(gtk4::Align::Center);
        name_line.append(&bot_lbl);
    }
    meta_col.append(&name_line);

    let mut context_parts: Vec<String> = Vec::with_capacity(4);
    context_parts.push(i18n::reason_label(notif.reason).to_string());
    if let Some(comments) = notif.subject.comment_count
        && comments > 0
    {
        let count = u64::from(comments);
        let count_str = count.to_string();
        context_parts.push(tr_fmt(
            trn("{n} comment", "{n} comments", count),
            &[("n", &count_str)],
        ));
    }
    context_parts.push(i18n::format_relative_time(notif.updated_at, Utc::now()));
    if caps.read_state_ownership == ReadStateOwnership::LocalWatermark {
        context_parts.push(tr("Local read tracking").to_string());
    }
    let context_lbl = gtk4::Label::new(Some(&context_parts.join(" · ")));
    context_lbl.add_css_class("caption");
    context_lbl.add_css_class("dimmed");
    context_lbl.add_css_class("numeric");
    context_lbl.set_xalign(0.0);
    context_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
    let local_ts = notif.updated_at.with_timezone(&Local);
    context_lbl.set_tooltip_text(Some(&local_ts.format("%Y-%m-%d %H:%M %Z").to_string()));
    meta_col.append(&context_lbl);

    author_row.append(&meta_col);
    author_row
}

fn resolve_actor_presentation(notif: &Notification) -> (gtk4::Widget, String, bool) {
    let Some(actor) = notif.effective_actor() else {
        let av = build_actor_badge(icons::forge_icon(&notif.forge));
        return (av, i18n::forge_label(&notif.forge).to_string(), false);
    };

    let display_name = actor.name.as_deref().unwrap_or(&actor.login);
    let av: gtk4::Widget = if actor.user_type == UserType::Bot {
        build_actor_badge("fc-bot-symbolic")
    } else {
        adw::Avatar::new(28, Some(display_name), true).upcast()
    };

    let canonical_handle = notif
        .display_actor_label()
        .unwrap_or_else(|| actor.login.clone());
    let label = if let Some(full) = actor
        .name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        && canonical_handle.starts_with('@')
        && !actor.login.trim().starts_with('@')
    {
        format!("{full} ({canonical_handle})")
    } else {
        canonical_handle
    };

    (av, label, actor.user_type == UserType::Bot)
}

fn build_action_strip(
    notif: &Notification,
    caps: &ForgeCapabilities,
    controller: &AppController,
) -> adw::WrapBox {
    let action_strip = adw::WrapBox::builder()
        .child_spacing(8)
        .line_spacing(8)
        .margin_top(10)
        .build();

    let open_btn = gtk4::Button::builder().label(tr("Open in Browser")).build();
    open_btn.add_css_class("pill");
    open_btn.add_css_class("fc-detail-pill");
    {
        let ctrl = controller.clone();
        let aid = notif.account_id.clone();
        let nid = notif.id.clone();
        open_btn.connect_clicked(move |_| {
            ctrl.open_notification(aid.clone(), nid.clone());
        });
    }
    action_strip.append(&open_btn);

    if caps.remote_resolve {
        let resolve_btn = gtk4::Button::builder()
            .label(tr("Resolve"))
            .tooltip_text(tr("Resolve issue on remote server"))
            .build();
        resolve_btn.add_css_class("pill");
        resolve_btn.add_css_class("fc-detail-pill");
        let ctrl = controller.clone();
        let aid = notif.account_id.clone();
        let nid = notif.id.clone();
        resolve_btn.connect_clicked(move |_| {
            ctrl.resolve_notifications(aid.clone(), vec![nid.clone()]);
        });
        action_strip.append(&resolve_btn);
    }

    if caps.is_destructive_done() {
        let del_btn = gtk4::Button::builder()
            .label(tr("Delete Message…"))
            .tooltip_text(tr("Permanently delete message on Gotify server"))
            .build();
        del_btn.add_css_class("pill");
        del_btn.add_css_class("destructive-action");
        del_btn.add_css_class("fc-detail-pill");
        let ctrl = controller.clone();
        let aid = notif.account_id.clone();
        let nid = notif.id.clone();
        let title = notif.subject.title.clone();
        del_btn.connect_clicked(move |btn| {
            confirm_destructive_delete(btn, ctrl.clone(), aid.clone(), nid.clone(), &title);
        });
        action_strip.append(&del_btn);
    }

    let copy_btn = gtk4::Button::builder()
        .icon_name("fc-copy-symbolic")
        .tooltip_text(tr("Copy Link"))
        .valign(gtk4::Align::Center)
        .build();
    copy_btn.add_css_class("circular");
    copy_btn.add_css_class("fc-detail-circular");
    {
        let ctrl = controller.clone();
        let aid = notif.account_id.clone();
        let nid = notif.id.clone();
        copy_btn.connect_clicked(move |btn| {
            ctrl.copy_link(aid.clone(), nid.clone(), btn.clone().upcast());
        });
    }
    action_strip.append(&copy_btn);
    action_strip
}

fn build_actor_badge(icon_name: &str) -> gtk4::Widget {
    let icon = gtk4::Image::from_icon_name(icon_name);
    icon.set_pixel_size(16);
    icon.set_halign(gtk4::Align::Center);
    icon.set_valign(gtk4::Align::Center);

    let badge = adw::Bin::new();
    badge.add_css_class("fc-actor-badge");
    badge.set_halign(gtk4::Align::Center);
    badge.set_valign(gtk4::Align::Center);
    badge.set_hexpand(false);
    badge.set_vexpand(false);
    badge.set_width_request(28);
    badge.set_height_request(28);
    badge.set_child(Some(&icon));
    badge.upcast()
}
