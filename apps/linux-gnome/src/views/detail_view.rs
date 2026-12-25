//! Editorial notification detail reader pane (`adw::NavigationPage` + `adw::ToolbarView`).
//!
//! GNOME 48 editorial design:
//! - Serene `adw::HeaderBar` with at most 3 flat monochrome icon buttons (`Mark Read`,
//!   `Done`/`Dismiss`, `⋮` overflow — zero `.suggested-action`, zero raised gray boxes).
//! - Open editorial header directly on `--window-bg-color` (no box-in-box `.card` wrapper):
//!   bespoke provider kicker, `.title-2`, `adw::Avatar` (28px), concise single-line context,
//!   and capability-driven inline `adw::ButtonContent` action strip (`Open in Browser`,
//!   conditional Sentry `Resolve`, conditional Gotify destructive `Delete Message…`, `Copy Link`).
//! - Crisp excerpt `.card`, CI checks progress bar, `adw::Avatar` reviewer rows, colored label
//!   chips, `.property` + `subtitle-selectable` Metadata rows, and inline reactions.

use std::rc::Rc;

use chrono::Utc;
use forgecue::{
    CheckStatus, DoneSemantics, ForgeCapabilities, Notification, ReactionContent,
    ReadStateOwnership, ReviewDecision, ReviewState, Urgency, UserType,
};
use gtk4::prelude::*;
use libadwaita as adw;
use libadwaita::prelude::*;

use crate::i18n::{self, tr};
use crate::icons;
use crate::state::AppController;
use crate::views::{
    clean_container_label, confirm_destructive_delete, make_colored_label_chip, make_tag,
    state_tag_class,
};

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

        // Stack: empty placeholder vs scrollable editorial reader canvas.
        let stack = gtk4::Stack::new();
        stack.set_vexpand(true);

        let empty_status = adw::StatusPage::builder()
            .icon_name("fc-inbox-symbolic")
            .title(tr("Select a Notification", "选择一条通知"))
            .description(tr(
                "Pick a notification from the list to inspect checks, reviews, metadata, and actions",
                "从左侧列表中选择通知，即可查看 CI 检查、评审状态、属性详情并执行操作",
            ))
            .build();
        stack.add_named(&empty_status, Some("empty"));

        let content_vbox = gtk4::Box::new(gtk4::Orientation::Vertical, 20);
        content_vbox.set_margin_top(24);
        content_vbox.set_margin_bottom(36);
        content_vbox.set_margin_start(24);
        content_vbox.set_margin_end(24);

        let clamp = adw::Clamp::builder()
            .maximum_size(680)
            .tightening_threshold(500)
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
            .title(tr("Details", "详情"))
            .tag("detail")
            .child(&toolbar)
            .build();

        let refresh_fn: Rc<dyn Fn()> = {
            let ctrl = controller;
            let act_box = actions_box;
            let hdr_title = header_title;
            let stk = stack;
            let vbox = content_vbox;
            let nav_page = page.clone();

            Rc::new(move || {
                clear_box(&act_box);
                clear_box(&vbox);

                let Some(notif) = ctrl.selected_notification() else {
                    hdr_title.set_title("");
                    hdr_title.set_subtitle("");
                    nav_page.set_title(tr("Details", "详情"));
                    stk.set_visible_child_name("empty");
                    return;
                };

                stk.set_visible_child_name("detail");

                let caps = ctrl.capabilities_for(&notif.account_id);
                let title_short = notif.subject.identifier(&notif.forge).map_or_else(
                    || notif.repository.name.clone(),
                    |id| format!("{} {id}", notif.repository.name),
                );
                hdr_title.set_title(&title_short);
                hdr_title.set_subtitle("");
                nav_page.set_title(&title_short);

                // ---- Max 3 calm flat monochrome HeaderBar icons ----
                populate_header_actions(&act_box, &notif, &caps, ctrl.clone());

                // ---- 1. Open Editorial Header (directly on --window-bg-color, zero card wrapper) ----
                vbox.append(&build_editorial_header(&notif, &caps, ctrl.clone()));

                // ---- 2. Excerpt Surface (.card) ----
                if let Some(excerpt) = notif
                    .subject
                    .excerpt
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                {
                    vbox.append(&build_excerpt_card(excerpt));
                }

                // ---- 3. CI Checks (.boxed-list) ----
                if let Some(checks) = notif.subject.checks {
                    vbox.append(&build_section_group(
                        tr("CI Checks", "CI 检查"),
                        vec![build_checks_row(checks)],
                    ));
                }

                // ---- 4. Reviews (.boxed-list with AdwAvatar circles) ----
                if notif.subject.review_decision.is_some() || !notif.subject.reviewers.is_empty() {
                    let mut rows = Vec::new();
                    if let Some(decision) = notif.subject.review_decision {
                        rows.push(build_review_decision_row(decision));
                    }
                    for reviewer in &notif.subject.reviewers {
                        rows.push(build_reviewer_row(reviewer));
                    }
                    vbox.append(&build_section_group(tr("Reviews", "代码评审"), rows));
                }

                // ---- 5. Labels ----
                if !notif.subject.labels.is_empty() {
                    vbox.append(&build_labels_section(&notif.subject.labels));
                }

                // ---- 6. Metadata (.boxed-list with .property + subtitle-selectable rows) ----
                let details_rows = build_extra_detail_rows(&notif);
                if !details_rows.is_empty() {
                    vbox.append(&build_section_group(
                        tr("Metadata", "详细属性"),
                        details_rows,
                    ));
                }

                // ---- 7. Reactions ----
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
    // explicitly as a labeled red CTA in the editorial strip & overflow menu so it can never be
    // triggered accidentally from a monochrome toolbar icon).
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
                tr("Notification dismissed", "通知已忽略")
            } else {
                tr("Marked as done", "已标为完成")
            };
            ctrl.mark_as_done(aid.clone(), vec![nid.clone()], ok_msg);
        });
        act_box.append(&done_btn);
    }

    // 3. Overflow popover menu (flat icon-only): Open in Browser, Copy Link, Resolve, Unsubscribe, Delete
    let overflow_btn = gtk4::MenuButton::builder()
        .icon_name("fc-more-symbolic")
        .tooltip_text(tr("More Actions", "更多操作"))
        .build();
    overflow_btn.add_css_class("flat");

    let popover = gtk4::Popover::new();
    let pbox = gtk4::Box::new(gtk4::Orientation::Vertical, 2);
    pbox.set_margin_top(6);
    pbox.set_margin_bottom(6);
    pbox.set_margin_start(6);
    pbox.set_margin_end(6);

    let open_item = make_menu_button(
        "fc-external-symbolic",
        tr("Open in Browser", "在浏览器中打开"),
    );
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

    let copy_item = make_menu_button("fc-copy-symbolic", tr("Copy Link", "复制链接"));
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
        let resolve_item =
            make_menu_button("fc-resolve-symbolic", tr("Resolve Issue", "解决远端问题"));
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
        let unsub_item = make_menu_button("fc-mute-symbolic", tr("Unsubscribe", "取消订阅"));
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
        let del_item = make_menu_button("fc-trash-symbolic", tr("Delete Message…", "删除消息…"));
        del_item.add_css_class("destructive-action");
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

/// Open editorial header rendered directly on `--window-bg-color` (zero card wrapper).
fn build_editorial_header(
    notif: &Notification,
    caps: &ForgeCapabilities,
    controller: AppController,
) -> gtk4::Box {
    let header = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
    header.add_css_class("fc-detail-header");

    let urgency = notif.effective_urgency();

    // 1. Kicker row: bespoke provider icon + repository + · identifier + concise state chip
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

    // At most one primary state/urgency tag + optional compact Stacked PR indicator
    if urgency == Urgency::Urgent {
        kicker.append(&make_tag(
            i18n::urgency_label(Urgency::Urgent),
            Some("fc-tag-error"),
        ));
    } else if let Some(state) = notif.subject.state {
        kicker.append(&make_tag(
            i18n::subject_state_label(state),
            state_tag_class(state),
        ));
    } else if urgency == Urgency::High {
        kicker.append(&make_tag(
            i18n::urgency_label(Urgency::High),
            Some("fc-tag-warning"),
        ));
    }

    if notif.subject.is_stacked {
        let stack_chip = gtk4::Box::new(gtk4::Orientation::Horizontal, 4);
        stack_chip.add_css_class("fc-tag");
        stack_chip.add_css_class("fc-tag-accent");
        stack_chip.set_valign(gtk4::Align::Center);
        let s_icon = gtk4::Image::from_icon_name("fc-stack-symbolic");
        s_icon.set_pixel_size(12);
        stack_chip.append(&s_icon);
        let text = match (notif.subject.stack_position, notif.subject.stack_depth) {
            (Some(pos), Some(depth)) => format!("{} {pos}/{depth}", tr("Stacked", "堆叠")),
            _ => tr("Stacked", "堆叠").to_string(),
        };
        stack_chip.append(&gtk4::Label::new(Some(&text)));
        kicker.append(&stack_chip);
    }

    header.append(&kicker);

    // 2. Editorial title (.title-2)
    let title_lbl = gtk4::Label::new(Some(&notif.subject.title));
    title_lbl.add_css_class("title-2");
    title_lbl.set_xalign(0.0);
    title_lbl.set_margin_top(8);
    title_lbl.set_wrap(true);
    title_lbl.set_wrap_mode(gtk4::pango::WrapMode::WordChar);
    title_lbl.set_selectable(true);
    header.append(&title_lbl);

    // 3. Author AdwAvatar (28px) + single editorial metadata line
    let author_row = gtk4::Box::new(gtk4::Orientation::Horizontal, 10);
    author_row.set_margin_top(12);
    author_row.set_valign(gtk4::Align::Center);

    let (avatar, author_primary, is_bot) = if let Some(actor) = notif.effective_actor() {
        let display_name = actor.name.as_deref().unwrap_or(&actor.login);
        let av = if actor.user_type == UserType::Bot {
            adw::Avatar::builder()
                .size(28)
                .text(&actor.login)
                .show_initials(false)
                .icon_name("fc-bot-symbolic")
                .build()
        } else {
            adw::Avatar::new(28, Some(display_name), true)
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
        let av = adw::Avatar::builder()
            .size(28)
            .text(notif.forge.display_name())
            .show_initials(false)
            .icon_name(icons::forge_icon(&notif.forge))
            .build();
        (av, notif.forge.display_name().to_string(), false)
    };
    author_row.append(&avatar);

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
        name_line.append(&make_tag("Bot", None));
    }
    meta_col.append(&name_line);

    let mut context_parts: Vec<String> = Vec::with_capacity(4);
    context_parts.push(i18n::reason_label(notif.reason).to_string());
    if let Some(comments) = notif.subject.comment_count
        && comments > 0
    {
        context_parts.push(format!("{comments} {}", tr("comments", "条评论")));
    }
    context_parts.push(i18n::format_relative_time(notif.updated_at, Utc::now()));
    if caps.read_state_ownership == ReadStateOwnership::LocalWatermark {
        context_parts.push(tr("Local read tracking", "本地已读追踪").to_string());
    }
    let context_lbl = gtk4::Label::new(Some(&context_parts.join(" · ")));
    context_lbl.add_css_class("caption");
    context_lbl.add_css_class("dimmed");
    context_lbl.add_css_class("numeric");
    context_lbl.set_xalign(0.0);
    context_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
    context_lbl.set_tooltip_text(Some(
        &notif.updated_at.format("%Y-%m-%d %H:%M UTC").to_string(),
    ));
    meta_col.append(&context_lbl);

    author_row.append(&meta_col);
    header.append(&author_row);

    // 4. Capability-driven inline AdwButtonContent action strip
    let action_strip = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
    action_strip.set_margin_top(16);
    action_strip.set_valign(gtk4::Align::Center);

    let open_content = adw::ButtonContent::builder()
        .icon_name("fc-external-symbolic")
        .label(tr("Open in Browser", "在浏览器中打开"))
        .build();
    let open_btn = gtk4::Button::builder().child(&open_content).build();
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
        let resolve_content = adw::ButtonContent::builder()
            .icon_name("fc-resolve-symbolic")
            .label(tr("Resolve", "解决"))
            .build();
        let resolve_btn = gtk4::Button::builder()
            .child(&resolve_content)
            .tooltip_text(tr(
                "Resolve issue on remote server",
                "在远端服务器中标记此问题为已解决",
            ))
            .build();
        let ctrl = controller.clone();
        let aid = notif.account_id.clone();
        let nid = notif.id.clone();
        resolve_btn.connect_clicked(move |_| {
            ctrl.resolve_notifications(aid.clone(), vec![nid.clone()]);
        });
        action_strip.append(&resolve_btn);
    }

    if caps.done_semantics == DoneSemantics::DeleteRemote {
        let del_content = adw::ButtonContent::builder()
            .icon_name("fc-trash-symbolic")
            .label(tr("Delete Message…", "删除消息…"))
            .build();
        let del_btn = gtk4::Button::builder()
            .child(&del_content)
            .tooltip_text(tr(
                "Permanently delete message on Gotify server",
                "从 Gotify 服务器永久删除此消息",
            ))
            .build();
        del_btn.add_css_class("destructive-action");
        let ctrl = controller.clone();
        let aid = notif.account_id.clone();
        let nid = notif.id.clone();
        let title = notif.subject.title.clone();
        del_btn.connect_clicked(move |btn| {
            confirm_destructive_delete(btn, ctrl.clone(), aid.clone(), nid.clone(), &title);
        });
        action_strip.append(&del_btn);
    }

    let copy_content = adw::ButtonContent::builder()
        .icon_name("fc-copy-symbolic")
        .label(tr("Copy Link", "复制链接"))
        .build();
    let copy_btn = gtk4::Button::builder().child(&copy_content).build();
    copy_btn.add_css_class("flat");
    {
        let ctrl = controller;
        let aid = notif.account_id.clone();
        let nid = notif.id.clone();
        copy_btn.connect_clicked(move |btn| {
            ctrl.copy_link(aid.clone(), nid.clone(), btn.clone().upcast());
        });
    }
    action_strip.append(&copy_btn);

    header.append(&action_strip);
    header
}

fn build_excerpt_card(excerpt: &str) -> gtk4::Box {
    let card = gtk4::Box::new(gtk4::Orientation::Vertical, 6);
    card.add_css_class("card");
    card.add_css_class("fc-excerpt-card");

    let lbl = gtk4::Label::new(Some(excerpt));
    lbl.add_css_class("body");
    lbl.set_xalign(0.0);
    lbl.set_wrap(true);
    lbl.set_wrap_mode(gtk4::pango::WrapMode::WordChar);
    lbl.set_selectable(true);
    card.append(&lbl);
    card
}

fn build_section_group(heading: &str, rows: Vec<adw::ActionRow>) -> gtk4::Box {
    let section = gtk4::Box::new(gtk4::Orientation::Vertical, 8);
    let title = gtk4::Label::new(Some(heading));
    title.add_css_class("heading");
    title.set_xalign(0.0);
    section.append(&title);

    let list = gtk4::ListBox::new();
    list.add_css_class("boxed-list");
    list.set_selection_mode(gtk4::SelectionMode::None);
    for row in rows {
        list.append(&row);
    }
    section.append(&list);
    section
}

fn build_checks_row(checks: forgecue::CheckSummary) -> adw::ActionRow {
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

    let subtitle = format!(
        "{} {} · {} {} · {} {}",
        checks.passed,
        tr("passed", "通过"),
        checks.failed,
        tr("failed", "失败"),
        checks.pending,
        tr("pending", "进行中"),
    );

    let row = adw::ActionRow::builder()
        .title(i18n::check_status_label(checks.status))
        .subtitle(&subtitle)
        .build();

    let icon = gtk4::Image::from_icon_name(icon_name);
    icon.set_pixel_size(18);
    icon.add_css_class(icon_cls);
    row.add_prefix(&icon);

    let suffix_box = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
    suffix_box.set_valign(gtk4::Align::Center);
    let bar = gtk4::ProgressBar::new();
    bar.set_fraction(if checks.total > 0 {
        f64::from(checks.passed) / f64::from(checks.total)
    } else {
        0.0
    });
    bar.set_width_request(96);
    bar.set_valign(gtk4::Align::Center);
    bar.add_css_class("fc-ci-progress");
    bar.add_css_class(bar_cls);

    let frac = gtk4::Label::new(Some(&format!("{}/{}", checks.passed, checks.total)));
    frac.add_css_class("numeric");
    frac.add_css_class("caption");
    frac.add_css_class("dimmed");
    suffix_box.append(&bar);
    suffix_box.append(&frac);
    row.add_suffix(&suffix_box);

    row
}

fn build_review_decision_row(decision: ReviewDecision) -> adw::ActionRow {
    let tag_cls = match decision {
        ReviewDecision::Approved => Some("fc-tag-success"),
        ReviewDecision::ChangesRequested => Some("fc-tag-error"),
        ReviewDecision::ReviewRequired => Some("fc-tag-warning"),
        _ => None,
    };
    let row = adw::ActionRow::builder()
        .title(tr("Review Decision", "评审结论"))
        .build();
    let icon = gtk4::Image::from_icon_name("fc-review-symbolic");
    icon.set_pixel_size(16);
    icon.add_css_class("dimmed");
    row.add_prefix(&icon);
    row.add_suffix(&make_tag(i18n::review_decision_label(decision), tag_cls));
    row
}

fn build_reviewer_row(reviewer: &forgecue::PullRequestReviewer) -> adw::ActionRow {
    let subtitle = if reviewer.total_threads > 0 {
        format!(
            "{}/{} {}",
            reviewer.resolved_threads,
            reviewer.total_threads,
            tr("threads resolved", "条讨论已解决")
        )
    } else {
        String::new()
    };

    let row = adw::ActionRow::builder()
        .title(&reviewer.user)
        .subtitle(&subtitle)
        .build();
    let avatar = adw::Avatar::new(28, Some(&reviewer.user), true);
    row.add_prefix(&avatar);

    if let Some(state) = reviewer.state {
        let cls = match state {
            ReviewState::Approved => Some("fc-tag-success"),
            ReviewState::ChangesRequested => Some("fc-tag-error"),
            ReviewState::Pending => Some("fc-tag-warning"),
            _ => None,
        };
        row.add_suffix(&make_tag(i18n::review_state_label(state), cls));
    }
    row
}

fn build_labels_section(labels: &[forgecue::Label]) -> gtk4::Box {
    let section = gtk4::Box::new(gtk4::Orientation::Vertical, 8);
    let title = gtk4::Label::new(Some(tr("Labels", "标签")));
    title.add_css_class("heading");
    title.set_xalign(0.0);
    section.append(&title);

    let card = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
    card.add_css_class("card");

    let flow = gtk4::FlowBox::new();
    flow.set_selection_mode(gtk4::SelectionMode::None);
    flow.set_column_spacing(6);
    flow.set_row_spacing(6);
    flow.set_margin_top(10);
    flow.set_margin_bottom(10);
    flow.set_margin_start(12);
    flow.set_margin_end(12);
    flow.set_max_children_per_line(8);

    for label in labels {
        flow.insert(&make_colored_label_chip(&label.name, &label.color), -1);
    }

    card.append(&flow);
    section.append(&card);
    section
}

fn build_extra_detail_rows(notif: &Notification) -> Vec<adw::ActionRow> {
    let mut rows = Vec::new();

    if let Some(milestone) = &notif.subject.milestone {
        let row = adw::ActionRow::builder()
            .title(tr("Milestone", "里程碑"))
            .subtitle(&milestone.title)
            .subtitle_selectable(true)
            .use_markup(false)
            .build();
        row.add_css_class("property");
        row.add_suffix(&make_tag(
            if milestone.open {
                tr("Open", "进行中")
            } else {
                tr("Closed", "已关闭")
            },
            if milestone.open {
                Some("fc-tag-success")
            } else {
                None
            },
        ));
        rows.push(row);
    }

    if let Some(issue_type) = &notif.subject.issue_type {
        let row = adw::ActionRow::builder()
            .title(tr("Issue Type", "议题类型"))
            .subtitle(&issue_type.name)
            .subtitle_selectable(true)
            .use_markup(false)
            .build();
        row.add_css_class("property");
        rows.push(row);
    }

    if let Some(issue_status) = &notif.subject.issue_status {
        let row = adw::ActionRow::builder()
            .title(tr("Workflow Status", "工作流状态"))
            .subtitle(&issue_status.name)
            .subtitle_selectable(true)
            .use_markup(false)
            .build();
        row.add_css_class("property");
        rows.push(row);
    }

    if let Some(parent) = &notif.subject.parent_issue {
        let row = adw::ActionRow::builder()
            .title(tr("Parent Issue", "父议题"))
            .subtitle(format!("#{} {}", parent.number, parent.title))
            .subtitle_selectable(true)
            .use_markup(false)
            .build();
        row.add_css_class("property");
        rows.push(row);
    }

    if let Some(sub) = notif.subject.sub_issue_progress {
        let row = adw::ActionRow::builder()
            .title(tr("Sub-Issues", "子议题进度"))
            .subtitle(format!(
                "{}/{} {} ({}%)",
                sub.completed,
                sub.total,
                tr("completed", "已完成"),
                sub.percent_completed
            ))
            .build();
        let icon = gtk4::Image::from_icon_name("fc-task-symbolic");
        icon.set_pixel_size(16);
        icon.add_css_class("dimmed");
        row.add_prefix(&icon);

        let suffix = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
        suffix.set_valign(gtk4::Align::Center);
        let bar = gtk4::ProgressBar::new();
        bar.set_fraction(f64::from(sub.percent_completed) / 100.0);
        bar.set_width_request(96);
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
            .title(tr("Linked Issues", "关联议题"))
            .subtitle(joined.join(", "))
            .subtitle_selectable(true)
            .build();
        row.add_css_class("property");
        row.add_css_class("monospace");
        rows.push(row);
    }

    let excerpt_trimmed = notif.subject.excerpt.as_deref().map(str::trim);
    for field in &notif.subject.issue_fields {
        if excerpt_trimmed.is_some_and(|ex| !ex.is_empty() && field.value.trim() == ex) {
            continue;
        }
        let row = adw::ActionRow::builder()
            .title(&field.name)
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
    let title = gtk4::Label::new(Some(tr("Reactions", "表态反馈")));
    title.add_css_class("heading");
    title.set_xalign(0.0);
    section.append(&title);

    let flow = gtk4::FlowBox::new();
    flow.set_selection_mode(gtk4::SelectionMode::None);
    flow.set_column_spacing(8);
    flow.set_row_spacing(6);
    flow.set_max_children_per_line(10);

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
        flow.insert(&chip, -1);
    }

    section.append(&flow);
    section
}

fn make_menu_button(icon_name: &str, label: &str) -> gtk4::Button {
    let btn = gtk4::Button::new();
    btn.add_css_class("flat");
    let hbox = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
    hbox.set_halign(gtk4::Align::Start);
    let icon = gtk4::Image::from_icon_name(icon_name);
    icon.set_pixel_size(15);
    hbox.append(&icon);
    hbox.append(&gtk4::Label::new(Some(label)));
    btn.set_child(Some(&hbox));
    btn
}

fn clear_box(container: &gtk4::Box) {
    while let Some(child) = container.first_child() {
        container.remove(&child);
    }
}
