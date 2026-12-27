//! Editorial notification detail reader pane (`adw::NavigationPage` + `adw::ToolbarView`).
//!
//! GNOME 48 Circle Award standard (Newsflash / Manuals / Geary / GNOME HIG 48):
//! - Serene `adw::HeaderBar` with at most 3 flat monochrome icon buttons (`Mark Read`,
//!   `Done`/`Dismiss`, `⋮` overflow).
//! - Open editorial hero directly on `--window-bg-color`: typographic kicker (`● Open` /
//!   `● Urgent` + muted `· Stack 2/3`, zero pill capsules), `.title-2`, `adw::Avatar(28px)`,
//!   open selectable prose excerpt (ZERO `.card` box wrapper!), and HIG-compliant text-only
//!   `.pill` primary CTAs paired with a matching-height icon-only `.circular` `Copy Link` button.
//! - Native `adw::PreferencesGroup` with `set_header_suffix` for `CI Checks` (`8/8`, compact
//!   72px × 4px progress bar) and `Reviews` (`✓ Approved`, eliminating the redundant `Review
//!   Decision` row; plain semantic reviewer status text).
//! - Unboxed `Labels` and `Reactions` flowing natively on `--window-bg-color` via Libadwaita 1.7
//!   `adw::WrapBox`, keeping `Metadata` (`Milestone`, `Sub-Issues`) cleanly visible above the fold.

use std::cell::{Cell, RefCell};
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::rc::Rc;

use chrono::{Local, Utc};
use forgecue::{
    CheckStatus, DoneSemantics, ForgeCapabilities, Language, Notification, ReactionContent,
    ReadStateOwnership, ReviewDecision, ReviewState, Urgency, UserType,
};
use gtk4::prelude::*;
use libadwaita as adw;
use libadwaita::prelude::*;

use crate::i18n::{self, tr, tr_fmt, trc, trn};
use crate::icons;
use crate::state::AppController;
use crate::views::{
    clean_container_label, confirm_destructive_delete, make_colored_label_chip,
    make_status_indicator, state_semantic_classes,
};

#[derive(Clone, PartialEq, Eq)]
enum DetailFingerprint {
    Blank {
        lang: Language,
    },
    Empty {
        lang: Language,
    },
    Item {
        composite_key: String,
        updated_at_secs: i64,
        updated_at_nanos: u32,
        unread: bool,
        enriched: bool,
        content_hash: u64,
        lang: Language,
        done_semantics: DoneSemantics,
        read_state_ownership: ReadStateOwnership,
        remote_resolve: bool,
        unsubscribe_thread: bool,
    },
}

fn compute_detail_content_hash(notif: &Notification) -> u64 {
    let mut h = DefaultHasher::new();
    notif.subject.title.hash(&mut h);
    notif.subject.number.hash(&mut h);
    format!("{:?}", notif.subject.state).hash(&mut h);
    format!("{:?}", notif.subject.subject_type).hash(&mut h);
    format!("{:?}", notif.reason).hash(&mut h);
    format!("{:?}", notif.effective_urgency()).hash(&mut h);
    notif.repository.name.hash(&mut h);
    notif.repository.full_name.hash(&mut h);
    format!("{:?}", notif.repository.kind).hash(&mut h);
    notif.subject.is_stacked.hash(&mut h);
    notif.subject.stack_position.hash(&mut h);
    notif.subject.stack_depth.hash(&mut h);
    if let Some(actor) = notif.effective_actor() {
        actor.login.hash(&mut h);
        actor.name.hash(&mut h);
        format!("{:?}", actor.user_type).hash(&mut h);
    }
    notif.subject.comment_count.hash(&mut h);
    notif.subject.excerpt.hash(&mut h);
    if let Some(checks) = notif.subject.checks {
        format!("{:?}", checks.status).hash(&mut h);
        checks.passed.hash(&mut h);
        checks.failed.hash(&mut h);
        checks.pending.hash(&mut h);
        checks.total.hash(&mut h);
    }
    format!("{:?}", notif.subject.review_decision).hash(&mut h);
    for rev in &notif.subject.reviewers {
        rev.user.hash(&mut h);
        format!("{:?}", rev.state).hash(&mut h);
        rev.resolved_threads.hash(&mut h);
        rev.total_threads.hash(&mut h);
    }
    for lbl in &notif.subject.labels {
        lbl.name.hash(&mut h);
        lbl.color.hash(&mut h);
    }
    if let Some(ms) = &notif.subject.milestone {
        ms.title.hash(&mut h);
        ms.open.hash(&mut h);
    }
    if let Some(it) = &notif.subject.issue_type {
        it.name.hash(&mut h);
    }
    if let Some(st) = &notif.subject.issue_status {
        st.name.hash(&mut h);
    }
    if let Some(parent) = &notif.subject.parent_issue {
        parent.number.hash(&mut h);
        parent.title.hash(&mut h);
    }
    if let Some(sub) = notif.subject.sub_issue_progress {
        sub.completed.hash(&mut h);
        sub.total.hash(&mut h);
        sub.percent_completed.hash(&mut h);
    }
    for li in &notif.subject.linked_issues {
        li.number.hash(&mut h);
        li.url.as_str().hash(&mut h);
    }
    for field in &notif.subject.issue_fields {
        field.name.hash(&mut h);
        field.value.hash(&mut h);
        field.fill_color.hash(&mut h);
    }
    for r in &notif.subject.reaction_groups {
        format!("{:?}", r.content).hash(&mut h);
        r.count.hash(&mut h);
    }
    h.finish()
}

/// Detail reader page handle returned to the main window shell.
pub struct DetailView {
    pub page: adw::NavigationPage,
    refresh_fn: Rc<dyn Fn()>,
}

impl DetailView {
    pub fn build(controller: AppController) -> Self {
        let toolbar = adw::ToolbarView::new();

        // Serene HeaderBar: concise single-line title + max 3 flat monochrome icon buttons.
        let header = adw::HeaderBar::new();
        let header_title = adw::WindowTitle::new("", "");
        header.set_title_widget(Some(&header_title));

        let actions_box = gtk4::Box::new(gtk4::Orientation::Horizontal, 4);
        actions_box.set_valign(gtk4::Align::Center);
        header.pack_end(&actions_box);
        toolbar.add_top_bar(&header);

        // Stack: blank calm canvas (0 accounts / 0 visible items), empty selection prompt,
        // and scrollable editorial reader canvas.
        let stack = gtk4::Stack::new();
        stack.set_vexpand(true);

        let blank_canvas = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        blank_canvas.add_css_class("fc-detail-scroll");
        stack.add_named(&blank_canvas, Some("blank"));

        let empty_status = adw::StatusPage::builder()
            .icon_name("fc-inbox-symbolic")
            .title(tr("Select a Notification"))
            .description(tr("Pick a notification from the list to inspect checks, reviews, metadata, and actions"))
            .build();
        stack.add_named(&empty_status, Some("empty"));

        let content_vbox = gtk4::Box::new(gtk4::Orientation::Vertical, 12);
        content_vbox.set_margin_top(12);
        content_vbox.set_margin_bottom(24);
        content_vbox.set_margin_start(24);
        content_vbox.set_margin_end(24);

        let clamp = adw::Clamp::builder()
            .maximum_size(640)
            .tightening_threshold(480)
            .child(&content_vbox)
            .build();

        let scrolled = gtk4::ScrolledWindow::builder()
            .hscrollbar_policy(gtk4::PolicyType::Never)
            .vexpand(true)
            .child(&clamp)
            .build();
        scrolled.add_css_class("fc-detail-scroll");
        stack.add_named(&scrolled, Some("detail"));

        toolbar.set_content(Some(&stack));

        let page = adw::NavigationPage::builder()
            .title(tr("Details"))
            .tag("detail")
            .child(&toolbar)
            .build();

        let last_lang = Rc::new(Cell::new(i18n::current_language()));
        let last_fingerprint: Rc<RefCell<Option<DetailFingerprint>>> = Rc::new(RefCell::new(None));

        let refresh_fn: Rc<dyn Fn()> = {
            let ctrl = controller;
            let act_box = actions_box;
            let hdr_title = header_title;
            let stk = stack;
            let empty_st = empty_status;
            let vbox = content_vbox;
            let scroll_win = scrolled;
            let nav_page = page.clone();
            let lang_cell = last_lang;
            let fp_slot = last_fingerprint;

            Rc::new(move || {
                let cur_lang = i18n::current_language();
                if cur_lang != lang_cell.get() {
                    lang_cell.set(cur_lang);
                    empty_st.set_title(tr("Select a Notification"));
                    empty_st.set_description(Some(tr("Pick a notification from the list to inspect checks, reviews, metadata, and actions")));
                }

                let Some(notif) = ctrl.selected_notification() else {
                    let next_fp = if ctrl.has_visible_notifications() {
                        DetailFingerprint::Empty { lang: cur_lang }
                    } else {
                        DetailFingerprint::Blank { lang: cur_lang }
                    };
                    if fp_slot.borrow().as_ref() == Some(&next_fp) {
                        return;
                    }
                    *fp_slot.borrow_mut() = Some(next_fp.clone());

                    clear_box(&act_box);
                    clear_box(&vbox);
                    hdr_title.set_title("");
                    hdr_title.set_subtitle("");
                    nav_page.set_title(tr("Details"));
                    stk.set_visible_child_name(match next_fp {
                        DetailFingerprint::Blank { .. } => "blank",
                        _ => "empty",
                    });
                    return;
                };

                let caps = ctrl.capabilities_for(&notif.account_id);
                let composite_key = notif.composite_key();
                let next_fp = DetailFingerprint::Item {
                    composite_key: composite_key.clone(),
                    updated_at_secs: notif.updated_at.timestamp(),
                    updated_at_nanos: notif.updated_at.timestamp_subsec_nanos(),
                    unread: notif.unread,
                    enriched: notif.subject.enriched,
                    content_hash: compute_detail_content_hash(&notif),
                    lang: cur_lang,
                    done_semantics: caps.done_semantics,
                    read_state_ownership: caps.read_state_ownership,
                    remote_resolve: caps.remote_resolve,
                    unsubscribe_thread: caps.unsubscribe_thread,
                };
                if fp_slot.borrow().as_ref() == Some(&next_fp) {
                    return;
                }
                let switched_item = !matches!(
                    fp_slot.borrow().as_ref(),
                    Some(DetailFingerprint::Item {
                        composite_key: prev_key,
                        ..
                    }) if prev_key == &composite_key
                );
                *fp_slot.borrow_mut() = Some(next_fp);

                clear_box(&act_box);
                clear_box(&vbox);
                if switched_item {
                    scroll_win.vadjustment().set_value(0.0);
                }

                stk.set_visible_child_name("detail");
                let title_short = notif.subject.identifier(&notif.forge).map_or_else(
                    || {
                        clean_container_label(&notif.repository.name, Some(notif.repository.kind))
                            .to_string()
                    },
                    |id| format!("{} {id}", notif.repository.name),
                );
                hdr_title.set_title(&title_short);
                hdr_title.set_subtitle("");
                nav_page.set_title(&title_short);

                // ---- Max 3 calm flat monochrome HeaderBar icons ----
                populate_header_actions(&act_box, &notif, &caps, ctrl.clone());

                // ---- 1. Open Editorial Hero (unboxed prose + HIG .pill/.circular actions) ----
                vbox.append(&build_editorial_hero(&notif, &caps, ctrl.clone()));

                // ---- 2. CI Checks (Native adw::PreferencesGroup + header_suffix) ----
                if let Some(checks) = notif.subject.checks {
                    vbox.append(&build_checks_group(checks));
                }

                // ---- 3. Reviews (Native adw::PreferencesGroup + decision in header_suffix) ----
                if notif.subject.review_decision.is_some() || !notif.subject.reviewers.is_empty() {
                    vbox.append(&build_reviews_group(
                        notif.subject.review_decision,
                        &notif.subject.reviewers,
                    ));
                }

                // ---- 4. Labels (Unboxed AdwWrapBox directly on --window-bg-color) ----
                if !notif.subject.labels.is_empty() {
                    vbox.append(&build_labels_section(&notif.subject.labels));
                }

                // ---- 5. Metadata (Native adw::PreferencesGroup — visible above the fold) ----
                let details_rows = build_extra_detail_rows(&notif);
                if !details_rows.is_empty() {
                    let meta_group = adw::PreferencesGroup::builder()
                        .title(tr("Metadata"))
                        .build();
                    for row in details_rows {
                        meta_group.add(&row);
                    }
                    vbox.append(&meta_group);
                }

                // ---- 6. Reactions (Unboxed AdwWrapBox directly on --window-bg-color) ----
                if !notif.subject.reaction_groups.is_empty() {
                    vbox.append(&build_reactions_section(&notif.subject.reaction_groups));
                }
            })
        };

        Self { page, refresh_fn }
    }

    pub fn refresh(&self) {
        (self.refresh_fn)();
    }
}

/// Populate at most 3 calm flat monochrome icon-only buttons in the Detail `adw::HeaderBar`.
fn populate_header_actions(
    act_box: &gtk4::Box,
    notif: &Notification,
    caps: &ForgeCapabilities,
    controller: AppController,
) {
    // 1. Mark as Read (flat icon-only, shown only when unread)
    if notif.unread {
        let read_btn = gtk4::Button::builder()
            .icon_name("fc-check-symbolic")
            .tooltip_text(i18n::mark_read_tooltip(caps.read_state_ownership))
            .build();
        read_btn.add_css_class("flat");
        let ctrl = controller.clone();
        let aid = notif.account_id.clone();
        let nid = notif.id.clone();
        read_btn.connect_clicked(move |_| {
            ctrl.mark_as_read(aid.clone(), vec![nid.clone()]);
        });
        act_box.append(&read_btn);
    }

    // 2. Non-destructive Done / Dismiss (flat icon-only; destructive Gotify delete lives
    // explicitly as a labeled red `.pill.destructive-action` in the editorial strip & overflow menu).
    if matches!(
        caps.done_semantics,
        DoneSemantics::ArchiveInbox | DoneSemantics::LocalDismiss
    ) && let Some(done_label) = i18n::done_action_label(caps.done_semantics)
    {
        let done_btn = gtk4::Button::builder()
            .icon_name("fc-done-symbolic")
            .tooltip_text(done_label)
            .build();
        done_btn.add_css_class("flat");
        let ctrl = controller.clone();
        let aid = notif.account_id.clone();
        let nid = notif.id.clone();
        let semantics = caps.done_semantics;
        done_btn.connect_clicked(move |_| {
            let ok_msg = if semantics == DoneSemantics::LocalDismiss {
                tr("Notification dismissed")
            } else {
                tr("Marked as done")
            };
            ctrl.mark_as_done(aid.clone(), vec![nid.clone()], ok_msg);
        });
        act_box.append(&done_btn);
    }

    // 3. Overflow popover menu (flat icon-only): Open in Browser, Copy Link, Resolve, Unsubscribe, Delete
    let overflow_btn = gtk4::MenuButton::builder()
        .icon_name("fc-more-symbolic")
        .tooltip_text(tr("More Actions"))
        .build();
    overflow_btn.add_css_class("flat");

    let popover = gtk4::Popover::new();
    let pbox = gtk4::Box::new(gtk4::Orientation::Vertical, 2);
    pbox.set_margin_top(6);
    pbox.set_margin_bottom(6);
    pbox.set_margin_start(6);
    pbox.set_margin_end(6);

    let open_item = make_menu_button("fc-external-symbolic", tr("Open in Browser"));
    {
        let ctrl = controller.clone();
        let aid = notif.account_id.clone();
        let nid = notif.id.clone();
        let pop = popover.clone();
        open_item.connect_clicked(move |_| {
            pop.popdown();
            ctrl.open_notification(aid.clone(), nid.clone());
        });
    }
    pbox.append(&open_item);

    let copy_item = make_menu_button("fc-copy-symbolic", tr("Copy Link"));
    {
        let ctrl = controller.clone();
        let aid = notif.account_id.clone();
        let nid = notif.id.clone();
        let pop = popover.clone();
        let anchor = overflow_btn.clone().upcast::<gtk4::Widget>();
        copy_item.connect_clicked(move |_| {
            pop.popdown();
            ctrl.copy_link(aid.clone(), nid.clone(), anchor.clone());
        });
    }
    pbox.append(&copy_item);

    if caps.remote_resolve {
        let resolve_item = make_menu_button("fc-resolve-symbolic", tr("Resolve Issue"));
        let ctrl = controller.clone();
        let aid = notif.account_id.clone();
        let nid = notif.id.clone();
        let pop = popover.clone();
        resolve_item.connect_clicked(move |_| {
            pop.popdown();
            ctrl.resolve_notifications(aid.clone(), vec![nid.clone()]);
        });
        pbox.append(&resolve_item);
    }

    if caps.unsubscribe_thread {
        let unsub_item = make_menu_button("fc-mute-symbolic", tr("Unsubscribe"));
        let ctrl = controller.clone();
        let aid = notif.account_id.clone();
        let nid = notif.id.clone();
        let pop = popover.clone();
        unsub_item.connect_clicked(move |_| {
            pop.popdown();
            ctrl.unsubscribe(aid.clone(), nid.clone());
        });
        pbox.append(&unsub_item);
    }

    if caps.done_semantics == DoneSemantics::DeleteRemote {
        pbox.append(&gtk4::Separator::new(gtk4::Orientation::Horizontal));
        let del_item = make_menu_button_styled("fc-trash-symbolic", tr("Delete Message…"), true);
        let ctrl = controller;
        let aid = notif.account_id.clone();
        let nid = notif.id.clone();
        let title = notif.subject.title.clone();
        let pop = popover.clone();
        let anchor = overflow_btn.clone().upcast::<gtk4::Widget>();
        del_item.connect_clicked(move |_| {
            pop.popdown();
            confirm_destructive_delete(&anchor, ctrl.clone(), aid.clone(), nid.clone(), &title);
        });
        pbox.append(&del_item);
    }

    popover.set_child(Some(&pbox));
    overflow_btn.set_popover(Some(&popover));
    act_box.append(&overflow_btn);
}

/// Open editorial hero rendered directly on `--window-bg-color` (zero `.card` wrapper).
fn build_editorial_hero(
    notif: &Notification,
    caps: &ForgeCapabilities,
    controller: AppController,
) -> gtk4::Box {
    let hero = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
    hero.add_css_class("fc-detail-header");

    let urgency = notif.effective_urgency();

    // 1. Typographic kicker line (zero pill boxes!)
    let kicker = gtk4::Box::new(gtk4::Orientation::Horizontal, 6);
    kicker.set_valign(gtk4::Align::Center);

    let provider_icon = gtk4::Image::from_icon_name(icons::forge_icon(&notif.forge));
    provider_icon.set_pixel_size(16);
    provider_icon.add_css_class("dimmed");
    kicker.append(&provider_icon);

    let container_name =
        clean_container_label(&notif.repository.full_name, Some(notif.repository.kind));
    let repo_lbl = gtk4::Label::new(Some(container_name));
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

    // Semantic status dot + plain text (`● Open` / `● Urgent`), zero pill box
    let mut has_status = false;
    if urgency == Urgency::Urgent {
        kicker.append(&make_status_indicator(
            i18n::urgency_label(Urgency::Urgent),
            "fc-status-dot-error",
            "fc-icon-error",
        ));
        has_status = true;
    } else if let Some(state) = notif.subject.state {
        let (dot_cls, txt_cls) = state_semantic_classes(state);
        kicker.append(&make_status_indicator(
            i18n::subject_state_label(state),
            dot_cls,
            txt_cls,
        ));
        has_status = true;
    } else if urgency == Urgency::High {
        kicker.append(&make_status_indicator(
            i18n::urgency_label(Urgency::High),
            "fc-status-dot-warning",
            "fc-icon-warning",
        ));
        has_status = true;
    }

    // Optional muted Stack indicator (`· [stack-icon] Stack 2/3`), zero pill box
    if notif.subject.is_stacked {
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

    hero.append(&kicker);

    // 2. Editorial title (.title-2)
    let title_lbl = gtk4::Label::new(Some(&notif.subject.title));
    title_lbl.add_css_class("title-2");
    title_lbl.set_xalign(0.0);
    title_lbl.set_margin_top(6);
    title_lbl.set_wrap(true);
    title_lbl.set_wrap_mode(gtk4::pango::WrapMode::WordChar);
    title_lbl.set_selectable(true);
    hero.append(&title_lbl);

    // 3. Author AdwAvatar (28px) or crisp 28x28 symbolic badge for bots/providers + metadata line
    let author_row = gtk4::Box::new(gtk4::Orientation::Horizontal, 10);
    author_row.set_margin_top(8);
    author_row.set_valign(gtk4::Align::Center);

    let (avatar_widget, author_primary, is_bot) = if let Some(actor) = notif.effective_actor() {
        let display_name = actor.name.as_deref().unwrap_or(&actor.login);
        let av: gtk4::Widget = if actor.user_type == UserType::Bot {
            build_actor_badge("fc-bot-symbolic")
        } else {
            adw::Avatar::new(28, Some(display_name), true).upcast()
        };
        let label = if actor.login.contains(' ') || actor.login.starts_with('@') {
            actor.login.clone()
        } else if let Some(full) = actor.name.as_deref().filter(|s| !s.trim().is_empty()) {
            format!("{full} (@{})", actor.login)
        } else {
            format!("@{}", actor.login)
        };
        (av, label, actor.user_type == UserType::Bot)
    } else {
        let av = build_actor_badge(icons::forge_icon(&notif.forge));
        (av, i18n::forge_label(&notif.forge).to_string(), false)
    };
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
    hero.append(&author_row);

    // 4. Open Editorial Prose Excerpt directly on `--window-bg-color` (ZERO `.card` box wrapper!)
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

    // 5. HIG-compliant Primary Action Row: wrapping text-only `.pill` buttons + `.circular` copy button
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

    if caps.done_semantics == DoneSemantics::DeleteRemote {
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
        let ctrl = controller;
        let aid = notif.account_id.clone();
        let nid = notif.id.clone();
        copy_btn.connect_clicked(move |btn| {
            ctrl.copy_link(aid.clone(), nid.clone(), btn.clone().upcast());
        });
    }
    action_strip.append(&copy_btn);

    hero.append(&action_strip);
    hero
}

fn build_checks_group(checks: forgecue::CheckSummary) -> adw::PreferencesGroup {
    let group = adw::PreferencesGroup::builder()
        .title(tr("CI Checks"))
        .build();

    let suffix_lbl = gtk4::Label::new(Some(&format!("{}/{}", checks.passed, checks.total)));
    suffix_lbl.add_css_class("caption-heading");
    suffix_lbl.add_css_class("numeric");
    if checks.failed > 0 {
        suffix_lbl.add_css_class("fc-icon-error");
    } else {
        suffix_lbl.add_css_class("dimmed");
    }
    suffix_lbl.set_valign(gtk4::Align::Center);
    group.set_header_suffix(Some(&suffix_lbl));

    let (icon_name, icon_cls, bar_cls) = match checks.status {
        CheckStatus::Success => (
            "fc-ci-pass-symbolic",
            "fc-icon-success",
            "fc-ci-progress-success",
        ),
        CheckStatus::Failure => (
            "fc-ci-fail-symbolic",
            "fc-icon-error",
            "fc-ci-progress-error",
        ),
        _ => (
            "fc-ci-pending-symbolic",
            "fc-icon-warning",
            "fc-ci-progress-warning",
        ),
    };

    let passed_str = checks.passed.to_string();
    let failed_str = checks.failed.to_string();
    let pending_str = checks.pending.to_string();
    let subtitle = tr_fmt(
        tr("{passed} passed · {failed} failed · {pending} pending"),
        &[
            ("passed", &passed_str),
            ("failed", &failed_str),
            ("pending", &pending_str),
        ],
    );

    let row = adw::ActionRow::builder()
        .title(i18n::check_status_label(checks.status))
        .subtitle(&subtitle)
        .use_markup(false)
        .build();

    let icon = gtk4::Image::from_icon_name(icon_name);
    icon.set_pixel_size(18);
    icon.add_css_class(icon_cls);
    row.add_prefix(&icon);

    let bar = gtk4::ProgressBar::new();
    bar.set_fraction(if checks.total > 0 {
        f64::from(checks.passed) / f64::from(checks.total)
    } else {
        0.0
    });
    bar.set_width_request(72);
    bar.set_hexpand(false);
    bar.set_valign(gtk4::Align::Center);
    bar.add_css_class("fc-ci-progress");
    bar.add_css_class(bar_cls);
    row.add_suffix(&bar);

    group.add(&row);
    group
}

fn build_reviews_group(
    review_decision: Option<ReviewDecision>,
    reviewers: &[forgecue::PullRequestReviewer],
) -> adw::PreferencesGroup {
    let group = adw::PreferencesGroup::builder()
        .title(trc("detail-section", "Reviews"))
        .build();

    if let Some(decision) = review_decision {
        let (icon_name, sem_cls) = match decision {
            ReviewDecision::Approved => ("fc-check-symbolic", "fc-icon-success"),
            ReviewDecision::ChangesRequested => ("fc-ci-fail-symbolic", "fc-icon-error"),
            ReviewDecision::ReviewRequired => ("fc-ci-pending-symbolic", "fc-icon-warning"),
            _ => ("fc-review-symbolic", "dimmed"),
        };

        let decision_box = gtk4::Box::new(gtk4::Orientation::Horizontal, 5);
        decision_box.set_valign(gtk4::Align::Center);

        let icon = gtk4::Image::from_icon_name(icon_name);
        icon.set_pixel_size(13);
        icon.add_css_class(sem_cls);
        decision_box.append(&icon);

        let lbl = gtk4::Label::new(Some(i18n::review_decision_label(decision)));
        lbl.add_css_class("caption-heading");
        lbl.add_css_class(sem_cls);
        decision_box.append(&lbl);

        group.set_header_suffix(Some(&decision_box));
    }

    if reviewers.is_empty() {
        let empty_row = adw::ActionRow::builder()
            .title(tr("No individual reviews yet"))
            .use_markup(false)
            .build();
        empty_row.add_css_class("dimmed");
        group.add(&empty_row);
    } else {
        for reviewer in reviewers {
            group.add(&build_reviewer_row(reviewer));
        }
    }

    group
}

fn build_reviewer_row(reviewer: &forgecue::PullRequestReviewer) -> adw::ActionRow {
    let subtitle = if reviewer.total_threads > 0 {
        let resolved_str = reviewer.resolved_threads.to_string();
        let total = u64::from(reviewer.total_threads);
        let total_str = total.to_string();
        tr_fmt(
            trn(
                "{resolved}/{n} thread resolved",
                "{resolved}/{n} threads resolved",
                total,
            ),
            &[("resolved", &resolved_str), ("n", &total_str)],
        )
    } else {
        String::new()
    };

    let row = adw::ActionRow::builder()
        .title(&reviewer.user)
        .subtitle(&subtitle)
        .use_markup(false)
        .build();
    let avatar = adw::Avatar::new(28, Some(&reviewer.user), true);
    row.add_prefix(&avatar);

    if let Some(state) = reviewer.state {
        let status_lbl = gtk4::Label::new(Some(i18n::review_state_label(state)));
        status_lbl.set_valign(gtk4::Align::Center);
        match state {
            ReviewState::Approved => {
                status_lbl.add_css_class("caption-heading");
                status_lbl.add_css_class("fc-icon-success");
            }
            ReviewState::ChangesRequested => {
                status_lbl.add_css_class("caption-heading");
                status_lbl.add_css_class("fc-icon-error");
            }
            ReviewState::Pending => {
                status_lbl.add_css_class("caption-heading");
                status_lbl.add_css_class("fc-icon-warning");
            }
            _ => {
                status_lbl.add_css_class("caption");
                status_lbl.add_css_class("dimmed");
            }
        }
        row.add_suffix(&status_lbl);
    }
    row
}

fn build_labels_section(labels: &[forgecue::Label]) -> gtk4::Box {
    let section = gtk4::Box::new(gtk4::Orientation::Vertical, 6);
    let title = gtk4::Label::new(Some(tr("Labels")));
    title.add_css_class("heading");
    title.set_xalign(0.0);
    section.append(&title);

    let wrap = adw::WrapBox::builder()
        .child_spacing(6)
        .line_spacing(6)
        .build();

    for label in labels {
        wrap.append(&make_colored_label_chip(&label.name, &label.color));
    }

    section.append(&wrap);
    section
}

fn build_extra_detail_rows(notif: &Notification) -> Vec<adw::ActionRow> {
    let mut rows = Vec::new();

    if let Some(milestone) = &notif.subject.milestone {
        let row = adw::ActionRow::builder()
            .title(tr("Milestone"))
            .subtitle(&milestone.title)
            .subtitle_selectable(true)
            .use_markup(false)
            .build();
        row.add_css_class("property");

        let state_lbl = gtk4::Label::new(Some(if milestone.open {
            trc("milestone-state", "Open")
        } else {
            tr("Closed")
        }));
        state_lbl.add_css_class("caption");
        state_lbl.add_css_class(if milestone.open {
            "fc-icon-success"
        } else {
            "dimmed"
        });
        state_lbl.set_valign(gtk4::Align::Center);
        row.add_suffix(&state_lbl);
        rows.push(row);
    }

    if let Some(issue_type) = &notif.subject.issue_type {
        let row = adw::ActionRow::builder()
            .title(tr("Issue Type"))
            .subtitle(&issue_type.name)
            .subtitle_selectable(true)
            .use_markup(false)
            .build();
        row.add_css_class("property");
        rows.push(row);
    }

    if let Some(issue_status) = &notif.subject.issue_status {
        let row = adw::ActionRow::builder()
            .title(tr("Workflow Status"))
            .subtitle(&issue_status.name)
            .subtitle_selectable(true)
            .use_markup(false)
            .build();
        row.add_css_class("property");
        rows.push(row);
    }

    if let Some(parent) = &notif.subject.parent_issue {
        let row = adw::ActionRow::builder()
            .title(tr("Parent Issue"))
            .subtitle(format!("#{} {}", parent.number, parent.title))
            .subtitle_selectable(true)
            .use_markup(false)
            .build();
        row.add_css_class("property");
        rows.push(row);
    }

    if let Some(sub) = notif.subject.sub_issue_progress {
        let completed_str = sub.completed.to_string();
        let total_str = sub.total.to_string();
        let percent_str = sub.percent_completed.to_string();
        let sub_subtitle = tr_fmt(
            tr("{completed}/{total} completed ({percent}%)"),
            &[
                ("completed", &completed_str),
                ("total", &total_str),
                ("percent", &percent_str),
            ],
        );
        let row = adw::ActionRow::builder()
            .title(tr("Sub-Issues"))
            .subtitle(&sub_subtitle)
            .use_markup(false)
            .build();
        row.add_css_class("property");

        let suffix = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
        suffix.set_valign(gtk4::Align::Center);
        let bar = gtk4::ProgressBar::new();
        bar.set_fraction(f64::from(sub.percent_completed) / 100.0);
        bar.set_width_request(72);
        bar.set_hexpand(false);
        bar.set_valign(gtk4::Align::Center);
        bar.add_css_class("fc-ci-progress");
        bar.add_css_class("fc-ci-progress-success");

        let pct = gtk4::Label::new(Some(&format!("{}/{}", sub.completed, sub.total)));
        pct.add_css_class("numeric");
        pct.add_css_class("caption");
        pct.add_css_class("dimmed");
        suffix.append(&bar);
        suffix.append(&pct);
        row.add_suffix(&suffix);
        rows.push(row);
    }

    if !notif.subject.linked_issues.is_empty() {
        let joined: Vec<String> = notif
            .subject
            .linked_issues
            .iter()
            .map(|li| format!("#{}", li.number))
            .collect();
        let row = adw::ActionRow::builder()
            .title(tr("Linked Issues"))
            .subtitle(joined.join(", "))
            .subtitle_selectable(true)
            .use_markup(false)
            .build();
        row.add_css_class("property");
        row.add_css_class("fc-mono-value");
        rows.push(row);
    }

    let excerpt_trimmed = notif.subject.excerpt.as_deref().map(str::trim);
    for field in &notif.subject.issue_fields {
        if excerpt_trimmed.is_some_and(|ex| !ex.is_empty() && field.value.trim() == ex) {
            continue;
        }
        let row = adw::ActionRow::builder()
            .title(i18n::issue_field_label(&field.name))
            .subtitle(&field.value)
            .subtitle_selectable(true)
            .use_markup(false)
            .build();
        row.add_css_class("property");
        rows.push(row);
    }

    rows
}

fn build_reactions_section(reactions: &[forgecue::ReactionGroup]) -> gtk4::Box {
    let section = gtk4::Box::new(gtk4::Orientation::Vertical, 8);
    let title = gtk4::Label::new(Some(tr("Reactions")));
    title.add_css_class("heading");
    title.set_xalign(0.0);
    section.append(&title);

    let wrap = adw::WrapBox::builder()
        .child_spacing(8)
        .line_spacing(6)
        .build();

    for r in reactions {
        let emoji = match r.content {
            ReactionContent::ThumbsUp => "👍",
            ReactionContent::ThumbsDown => "👎",
            ReactionContent::Laugh => "😄",
            ReactionContent::Hooray => "🎉",
            ReactionContent::Confused => "😕",
            ReactionContent::Heart => "❤️",
            ReactionContent::Rocket => "🚀",
            ReactionContent::Eyes => "👀",
            _ => "✨",
        };
        let chip = gtk4::Label::new(Some(&format!("{emoji} {}", r.count)));
        chip.add_css_class("fc-reaction-chip");
        chip.add_css_class("numeric");
        wrap.append(&chip);
    }

    section.append(&wrap);
    section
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

fn make_menu_button(icon_name: &str, label: &str) -> gtk4::Button {
    make_menu_button_styled(icon_name, label, false)
}

fn make_menu_button_styled(icon_name: &str, label: &str, destructive: bool) -> gtk4::Button {
    let btn = gtk4::Button::new();
    btn.add_css_class("flat");
    btn.add_css_class("fc-popover-action");
    let hbox = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
    hbox.set_halign(gtk4::Align::Start);
    let icon = gtk4::Image::from_icon_name(icon_name);
    icon.set_pixel_size(15);
    if destructive {
        icon.add_css_class("fc-icon-error");
    }
    hbox.append(&icon);
    let lbl = gtk4::Label::new(Some(label));
    lbl.set_xalign(0.0);
    if destructive {
        lbl.add_css_class("error");
        lbl.add_css_class("fc-icon-error");
    }
    hbox.append(&lbl);
    btn.set_child(Some(&hbox));
    btn
}

fn clear_box(container: &gtk4::Box) {
    while let Some(child) = container.first_child() {
        container.remove(&child);
    }
}
