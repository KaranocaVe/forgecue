//! Editorial notification detail reader pane (`adw::NavigationPage` + `adw::ToolbarView`).
//!
//! Consumes the pre-fetched `UiRefreshBundle` directly so re-renders perform zero redundant
//! Core queries on the GLib main thread.

mod actions;
mod header;
mod metadata;

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::rc::Rc;

use chrono::Utc;
use forgecue::{
    ContainerKind, DoneSemantics, ForgeKind, Language, Notification, ProviderDescriptor,
    ReadStateOwnership,
};
use gtk4::glib;
use gtk4::prelude::*;
use libadwaita as adw;
use libadwaita::prelude::*;

use crate::i18n::{self, tr};
use crate::state::{AppController, UiRefreshBundle};
use crate::views::{apply_demo_loopback_cleanup, notification_container_label};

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
        relative_time: String,
        unread: bool,
        in_flight: bool,
        enriched: bool,
        content_hash: u64,
        lang: Language,
        done_semantics: DoneSemantics,
        read_state_ownership: ReadStateOwnership,
        remote_resolve: bool,
        unsubscribe_thread: bool,
    },
}

struct DetailRefreshContext {
    ctrl: AppController,
    act_box: gtk4::Box,
    hdr_title: adw::WindowTitle,
    stk: gtk4::Stack,
    empty_st: adw::StatusPage,
    vbox: gtk4::Box,
    scroll_win: gtk4::ScrolledWindow,
    nav_page: adw::NavigationPage,
    lang_cell: Cell<Language>,
    fp_slot: RefCell<Option<DetailFingerprint>>,
}

/// Detail reader page handle returned to the main window shell.
pub(crate) struct DetailView {
    pub(crate) page: adw::NavigationPage,
    refresh_fn: Rc<dyn Fn(&UiRefreshBundle)>,
}

impl DetailView {
    pub(crate) fn build(controller: AppController) -> Self {
        let toolbar = adw::ToolbarView::new();

        let header = adw::HeaderBar::new();
        let header_title = adw::WindowTitle::new("", "");
        header.set_title_widget(Some(&header_title));

        let actions_box = gtk4::Box::new(gtk4::Orientation::Horizontal, 4);
        actions_box.set_valign(gtk4::Align::Center);
        header.pack_end(&actions_box);
        toolbar.add_top_bar(&header);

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

        let ctx = DetailRefreshContext {
            ctrl: controller,
            act_box: actions_box,
            hdr_title: header_title,
            stk: stack,
            empty_st: empty_status,
            vbox: content_vbox,
            scroll_win: scrolled,
            nav_page: page.clone(),
            lang_cell: Cell::new(i18n::current_language()),
            fp_slot: RefCell::new(None),
        };

        let refresh_fn: Rc<dyn Fn(&UiRefreshBundle)> = Rc::new(move |bundle| {
            render_detail(&ctx, bundle);
        });

        Self { page, refresh_fn }
    }

    pub(crate) fn refresh(&self, bundle: &UiRefreshBundle) {
        (self.refresh_fn)(bundle);
    }
}

fn render_detail(ctx: &DetailRefreshContext, bundle: &UiRefreshBundle) {
    let cur_lang = i18n::current_language();
    if cur_lang != ctx.lang_cell.get() {
        ctx.lang_cell.set(cur_lang);
        ctx.empty_st.set_title(tr("Select a Notification"));
        ctx.empty_st.set_description(Some(tr(
            "Pick a notification from the list to inspect checks, reviews, metadata, and actions",
        )));
    }

    let Some(notif) = &bundle.selected_notification else {
        render_empty_state(ctx, bundle.has_visible_notifications, cur_lang);
        return;
    };

    let caps = ctx.ctrl.capabilities_for(&notif.account_id);
    let composite_key = notif.composite_key();
    let in_flight = ctx.ctrl.is_in_flight(&composite_key);
    let now = Utc::now();
    let relative_time = i18n::format_relative_time(notif.updated_at, now);
    let next_fp = DetailFingerprint::Item {
        composite_key: composite_key.clone(),
        updated_at_secs: notif.updated_at.timestamp(),
        updated_at_nanos: notif.updated_at.timestamp_subsec_nanos(),
        relative_time,
        unread: notif.unread,
        in_flight,
        enriched: notif.subject.enriched,
        content_hash: compute_detail_content_hash(notif, ctx.ctrl.providers_map()),
        lang: cur_lang,
        done_semantics: caps.done_semantics,
        read_state_ownership: caps.read_state_ownership,
        remote_resolve: caps.remote_resolve,
        unsubscribe_thread: caps.unsubscribe_thread,
    };
    if ctx.fp_slot.borrow().as_ref() == Some(&next_fp) {
        return;
    }
    let switched_item = !matches!(
        ctx.fp_slot.borrow().as_ref(),
        Some(DetailFingerprint::Item {
            composite_key: prev_key,
            ..
        }) if prev_key == &composite_key
    );
    *ctx.fp_slot.borrow_mut() = Some(next_fp);

    clear_box(&ctx.act_box);
    clear_box(&ctx.vbox);
    if switched_item {
        ctx.scroll_win.vadjustment().set_value(0.0);
    }

    ctx.stk.set_visible_child_name("detail");
    let title_short = format_short_header_title(notif, ctx.ctrl.is_demo_mode());
    ctx.hdr_title.set_title(&title_short);
    ctx.hdr_title.set_subtitle("");
    ctx.nav_page.set_title(&title_short);

    actions::populate_header_actions(&ctx.act_box, notif, &caps, &ctx.ctrl);
    ctx.vbox
        .append(&header::build_editorial_hero(notif, &caps, &ctx.ctrl, now));

    if let Some(checks) = notif.subject.checks {
        ctx.vbox.append(&metadata::build_checks_group(checks));
    }

    if notif.subject.review_decision.is_some() || !notif.subject.reviewers.is_empty() {
        ctx.vbox.append(&metadata::build_reviews_group(
            notif.subject.review_decision,
            &notif.subject.reviewers,
        ));
    }

    if !notif.subject.labels.is_empty() {
        ctx.vbox
            .append(&metadata::build_labels_section(&notif.subject.labels));
    }

    let details_rows = metadata::build_extra_detail_rows(notif);
    if !details_rows.is_empty() {
        let meta_group = adw::PreferencesGroup::builder()
            .title(glib::markup_escape_text(tr("Metadata")))
            .build();
        for row in details_rows {
            meta_group.add(&row);
        }
        ctx.vbox.append(&meta_group);
    }

    if !notif.subject.reaction_groups.is_empty() {
        ctx.vbox.append(&metadata::build_reactions_section(
            &notif.subject.reaction_groups,
        ));
    }
}

fn render_empty_state(
    ctx: &DetailRefreshContext,
    has_visible_notifications: bool,
    cur_lang: Language,
) {
    let next_fp = if has_visible_notifications {
        DetailFingerprint::Empty { lang: cur_lang }
    } else {
        DetailFingerprint::Blank { lang: cur_lang }
    };
    if ctx.fp_slot.borrow().as_ref() == Some(&next_fp) {
        return;
    }
    *ctx.fp_slot.borrow_mut() = Some(next_fp.clone());

    clear_box(&ctx.act_box);
    clear_box(&ctx.vbox);
    ctx.hdr_title.set_title("");
    ctx.hdr_title.set_subtitle("");
    ctx.nav_page.set_title(tr("Details"));
    ctx.stk.set_visible_child_name(match next_fp {
        DetailFingerprint::Blank { .. } => "blank",
        _ => "empty",
    });
}

fn format_short_header_title(notif: &Notification, demo_mode: bool) -> String {
    notif.subject.identifier(&notif.forge).map_or_else(
        || {
            if notif.repository.kind == ContainerKind::Application {
                notification_container_label(notif, demo_mode)
            } else {
                apply_demo_loopback_cleanup(&notif.repository.name, demo_mode).to_string()
            }
        },
        |id| format!("{} {id}", notif.repository.name),
    )
}

fn compute_detail_content_hash(
    notif: &Notification,
    providers: Option<&HashMap<ForgeKind, ProviderDescriptor>>,
) -> u64 {
    let mut h = DefaultHasher::new();
    hash_subject_header(notif, providers, &mut h);
    hash_subject_enrichment(notif, &mut h);
    h.finish()
}

fn hash_subject_header(
    notif: &Notification,
    providers: Option<&HashMap<ForgeKind, ProviderDescriptor>>,
    h: &mut DefaultHasher,
) {
    notif.subject.title.hash(h);
    notif.subject.number.hash(h);
    notif.subject.identifier(&notif.forge).hash(h);
    notif.subject.state.hash(h);
    notif.subject.subject_type.hash(h);
    notif.reason.hash(h);
    notif.effective_urgency_with_providers(providers).hash(h);
    notif.repository.name.hash(h);
    notif.repository.full_name.hash(h);
    notif.repository.kind.hash(h);
    notif.subject.is_stacked.hash(h);
    notif.subject.stack_position.hash(h);
    notif.subject.stack_depth.hash(h);
    if let Some(actor) = notif.effective_actor() {
        actor.login.hash(h);
        actor.name.hash(h);
        actor.user_type.hash(h);
    }
    notif.subject.comment_count.hash(h);
    notif.subject.excerpt.hash(h);
}

fn hash_subject_enrichment(notif: &Notification, h: &mut DefaultHasher) {
    if let Some(checks) = notif.subject.checks {
        checks.status.hash(h);
        checks.passed.hash(h);
        checks.failed.hash(h);
        checks.pending.hash(h);
        checks.total.hash(h);
    }
    notif.subject.review_decision.hash(h);
    for rev in &notif.subject.reviewers {
        rev.user.hash(h);
        rev.state.hash(h);
        rev.resolved_threads.hash(h);
        rev.total_threads.hash(h);
    }
    for lbl in &notif.subject.labels {
        lbl.name.hash(h);
        lbl.color.hash(h);
    }
    if let Some(ms) = &notif.subject.milestone {
        ms.title.hash(h);
        ms.open.hash(h);
    }
    if let Some(it) = &notif.subject.issue_type {
        it.name.hash(h);
    }
    if let Some(st) = &notif.subject.issue_status {
        st.name.hash(h);
    }
    if let Some(parent) = &notif.subject.parent_issue {
        parent.number.hash(h);
        parent.title.hash(h);
    }
    if let Some(sub) = notif.subject.sub_issue_progress {
        sub.completed.hash(h);
        sub.total.hash(h);
        sub.percent_completed.hash(h);
    }
    for li in &notif.subject.linked_issues {
        li.number.hash(h);
        li.url.as_str().hash(h);
    }
    for field in &notif.subject.issue_fields {
        field.name.hash(h);
        field.value.hash(h);
        field.fill_color.hash(h);
    }
    for r in &notif.subject.reaction_groups {
        r.content.hash(h);
        r.count.hash(h);
    }
}

fn clear_box(container: &gtk4::Box) {
    while let Some(child) = container.first_child() {
        container.remove(&child);
    }
}
