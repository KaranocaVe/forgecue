//! Rich notification detail reader pane (`adw::NavigationPage` + `adw::ToolbarView`).
//!
//! Features:
//! - Capability-aware `adw::HeaderBar` action buttons (`Mark Read`, `Done`/`Dismiss`/`Delete`
//!   strictly honoring `capabilities.done_semantics`, distinct `Resolve` when `remote_resolve`,
//!   `Open in Browser`, overflow menu with `Copy Link` & `Unsubscribe` when `unsubscribe_thread`).
//! - Destructive `adw::AlertDialog` (`ResponseAppearance::Destructive`, Cancel default) for
//!   Gotify `DoneSemantics::DeleteRemote`.
//! - `GtkScrolledWindow` -> `adw::Clamp` (max 680px) containing hero `.card`, excerpt `.card`,
//!   and structured `.boxed-list` (`adw::ActionRow`s) for CI checks (`gtk4::ProgressBar`),
//!   Reviewers (with state + resolved threads), Labels (`gtk4::FlowBox`), Milestone, Issue fields
//!   & sub-issue progress, Stacked PR badge, Linked issues, and Reactions.

use std::rc::Rc;

use chrono::Utc;
use forgecue::{
    CheckStatus, DoneSemantics, Notification, ReactionContent, ReadStateOwnership, ReviewDecision,
    ReviewState, Urgency, UserType,
};
use gtk4::prelude::*;
use libadwaita as adw;
use libadwaita::prelude::*;

use crate::i18n::{self, tr};
use crate::icons;
use crate::state::AppController;
use crate::views::{
    confirm_destructive_delete, make_colored_label_chip, make_pill, state_pill_class,
    subject_icon_class,
};

/// Detail reader page handle returned to the main window shell.
pub struct DetailView {
    pub page: adw::NavigationPage,
    refresh_fn: Rc<dyn Fn()>,
}

impl DetailView {
    pub fn build(controller: AppController) -> Self {
        let toolbar = adw::ToolbarView::new();

        // HeaderBar with dynamic capability-aware actions box at end.
        let header = adw::HeaderBar::new();
        let header_title = adw::WindowTitle::new(tr("Details", "详情"), "");
        header.set_title_widget(Some(&header_title));

        let actions_box = gtk4::Box::new(gtk4::Orientation::Horizontal, 6);
        actions_box.set_valign(gtk4::Align::Center);
        header.pack_end(&actions_box);
        toolbar.add_top_bar(&header);

        // Stack: empty placeholder vs scrollable reader content.
        let stack = gtk4::Stack::new();
        stack.set_vexpand(true);

        let empty_status = adw::StatusPage::builder()
            .icon_name("fc-inbox-symbolic")
            .title(tr("Select a Notification", "选择一条通知"))
            .description(tr(
                "Pick a notification from the list to review CI checks, reviewers, labels, and quick actions.",
                "从左侧列表中选择通知，即可查看 CI 检查、评审状态、标签并执行快捷操作。",
            ))
            .build();
        stack.add_named(&empty_status, Some("empty"));

        let content_vbox = gtk4::Box::new(gtk4::Orientation::Vertical, 16);
        content_vbox.set_margin_top(20);
        content_vbox.set_margin_bottom(28);
        content_vbox.set_margin_start(20);
        content_vbox.set_margin_end(20);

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
            let ctrl = controller.clone();
            let act_box = actions_box.clone();
            let hdr_title = header_title.clone();
            let stk = stack.clone();
            let vbox = content_vbox.clone();
            let nav_page = page.clone();

            Rc::new(move || {
                clear_box(&act_box);
                clear_box(&vbox);

                let Some(notif) = ctrl.selected_notification() else {
                    hdr_title.set_title(tr("Details", "详情"));
                    hdr_title.set_subtitle("");
                    nav_page.set_title(tr("Details", "详情"));
                    stk.set_visible_child_name("empty");
                    return;
                };

                stk.set_visible_child_name("detail");

                let caps = ctrl.capabilities_for(&notif.account_id);
                let title_short = notif.subject.identifier(&notif.forge).map_or_else(
                    || i18n::subject_type_label(notif.subject.subject_type).to_string(),
                    |id| format!("{} {}", notif.repository.name, id),
                );
                hdr_title.set_title(&title_short);
                hdr_title.set_subtitle(notif.forge.display_name());
                nav_page.set_title(&title_short);

                // ---- Capability-aware HeaderBar action buttons ----
                populate_header_actions(&act_box, &notif, &caps, ctrl.clone());

                // ---- 1. Hero summary card (.card) ----
                vbox.append(&build_hero_card(&notif, caps.read_state_ownership));

                // ---- 2. Excerpt card (.card) ----
                if let Some(excerpt) = notif
                    .subject
                    .excerpt
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                {
                    vbox.append(&build_excerpt_card(excerpt));
                }

                // ---- 3. Structured `.boxed-list` metadata sections ----
                if let Some(checks) = notif.subject.checks {
                    vbox.append(&build_section_group(
                        tr("CI Checks", "CI 检查"),
                        vec![build_checks_row(checks)],
                    ));
                }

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

                if !notif.subject.labels.is_empty() {
                    vbox.append(&build_labels_section(&notif.subject.labels));
                }

                let details_rows = build_extra_detail_rows(&notif);
                if !details_rows.is_empty() {
                    vbox.append(&build_section_group(
                        tr("Metadata", "详细属性"),
                        details_rows,
                    ));
                }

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

fn populate_header_actions(
    act_box: &gtk4::Box,
    notif: &Notification,
    caps: &forgecue::ForgeCapabilities,
    controller: AppController,
) {
    // Mark Read button (only shown when unread)
    if notif.unread {
        let read_btn = gtk4::Button::builder()
            .icon_name("fc-check-symbolic")
            .tooltip_text(i18n::mark_read_tooltip(caps.read_state_ownership))
            .build();
        let ctrl = controller.clone();
        let aid = notif.account_id.clone();
        let nid = notif.id.clone();
        read_btn.connect_clicked(move |_| {
            ctrl.mark_as_read(aid.clone(), vec![nid.clone()]);
        });
        act_box.append(&read_btn);
    }

    // Done / Dismiss / Delete button strictly honoring `caps.done_semantics`
    if let Some(done_label) = i18n::done_action_label(caps.done_semantics) {
        let is_destructive = caps.done_semantics == DoneSemantics::DeleteRemote;
        let done_btn = gtk4::Button::new();
        let inner = gtk4::Box::new(gtk4::Orientation::Horizontal, 6);
        inner.append(&gtk4::Image::from_icon_name(if is_destructive {
            "fc-trash-symbolic"
        } else {
            "fc-done-symbolic"
        }));
        inner.append(&gtk4::Label::new(Some(done_label)));
        done_btn.set_child(Some(&inner));
        if is_destructive {
            done_btn.add_css_class("destructive-action");
            done_btn.set_tooltip_text(Some(tr(
                "Permanently delete message on Gotify server",
                "从 Gotify 服务器永久删除此消息",
            )));
        } else {
            done_btn.set_tooltip_text(Some(done_label));
        }

        let ctrl = controller.clone();
        let aid = notif.account_id.clone();
        let nid = notif.id.clone();
        let title = notif.subject.title.clone();
        let semantics = caps.done_semantics;
        done_btn.connect_clicked(move |btn| {
            if semantics == DoneSemantics::DeleteRemote {
                confirm_destructive_delete(btn, ctrl.clone(), aid.clone(), nid.clone(), &title);
            } else {
                let ok_msg = if semantics == DoneSemantics::LocalDismiss {
                    tr("Notification dismissed", "通知已忽略")
                } else {
                    tr("Marked as done", "已标为完成")
                };
                ctrl.mark_as_done(aid.clone(), vec![nid.clone()], ok_msg);
            }
        });
        act_box.append(&done_btn);
    }

    // Distinct Resolve button (e.g., Sentry remote_resolve)
    if caps.remote_resolve {
        let resolve_btn = gtk4::Button::new();
        let inner = gtk4::Box::new(gtk4::Orientation::Horizontal, 6);
        inner.append(&gtk4::Image::from_icon_name("fc-resolve-symbolic"));
        inner.append(&gtk4::Label::new(Some(tr("Resolve", "解决"))));
        resolve_btn.set_child(Some(&inner));
        resolve_btn.set_tooltip_text(Some(tr(
            "Resolve issue on remote server",
            "在远端服务器中标记此问题为已解决",
        )));
        let ctrl = controller.clone();
        let aid = notif.account_id.clone();
        let nid = notif.id.clone();
        resolve_btn.connect_clicked(move |_| {
            ctrl.resolve_notifications(aid.clone(), vec![nid.clone()]);
        });
        act_box.append(&resolve_btn);
    }

    // Open in Browser
    let open_btn = gtk4::Button::builder()
        .icon_name("fc-external-symbolic")
        .tooltip_text(tr("Open in Browser", "在浏览器中打开"))
        .build();
    open_btn.add_css_class("suggested-action");
    {
        let ctrl = controller.clone();
        let aid = notif.account_id.clone();
        let nid = notif.id.clone();
        open_btn.connect_clicked(move |_| {
            ctrl.open_notification(aid.clone(), nid.clone());
        });
    }
    act_box.append(&open_btn);

    // Overflow popover menu: Copy Link + conditional Unsubscribe
    let overflow_btn = gtk4::MenuButton::builder()
        .icon_name("fc-more-symbolic")
        .tooltip_text(tr("More Actions", "更多操作"))
        .build();
    let popover = gtk4::Popover::new();
    let pbox = gtk4::Box::new(gtk4::Orientation::Vertical, 4);
    pbox.set_margin_top(6);
    pbox.set_margin_bottom(6);
    pbox.set_margin_start(6);
    pbox.set_margin_end(6);

    let copy_btn = gtk4::Button::new();
    copy_btn.add_css_class("flat");
    let copy_inner = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
    copy_inner.append(&gtk4::Image::from_icon_name("fc-copy-symbolic"));
    copy_inner.append(&gtk4::Label::new(Some(tr("Copy Link", "复制链接"))));
    copy_btn.set_child(Some(&copy_inner));
    {
        let ctrl = controller.clone();
        let aid = notif.account_id.clone();
        let nid = notif.id.clone();
        let pop = popover.clone();
        let anchor = overflow_btn.clone().upcast::<gtk4::Widget>();
        copy_btn.connect_clicked(move |_| {
            pop.popdown();
            ctrl.copy_link(aid.clone(), nid.clone(), anchor.clone());
        });
    }
    pbox.append(&copy_btn);

    if caps.unsubscribe_thread {
        let unsub_btn = gtk4::Button::new();
        unsub_btn.add_css_class("flat");
        let unsub_inner = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
        unsub_inner.append(&gtk4::Image::from_icon_name("fc-mute-symbolic"));
        unsub_inner.append(&gtk4::Label::new(Some(tr("Unsubscribe", "取消订阅"))));
        unsub_btn.set_child(Some(&unsub_inner));
        let ctrl = controller.clone();
        let aid = notif.account_id.clone();
        let nid = notif.id.clone();
        let pop = popover.clone();
        unsub_btn.connect_clicked(move |_| {
            pop.popdown();
            ctrl.unsubscribe(aid.clone(), nid.clone());
        });
        pbox.append(&unsub_btn);
    }

    popover.set_child(Some(&pbox));
    overflow_btn.set_popover(Some(&popover));
    act_box.append(&overflow_btn);
}

fn build_hero_card(notif: &Notification, read_ownership: ReadStateOwnership) -> gtk4::Box {
    let card = gtk4::Box::new(gtk4::Orientation::Vertical, 12);
    card.add_css_class("card");
    card.add_css_class("fc-detail-card");

    let urgency = notif.effective_urgency();

    // Top badges line: subject icon, type/identifier, state pill, urgency pill, stacked PR pill.
    let badges = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
    badges.set_valign(gtk4::Align::Center);

    let icon = gtk4::Image::from_icon_name(icons::subject_icon(
        notif.subject.subject_type,
        notif.subject.state,
    ));
    icon.set_pixel_size(20);
    if let Some(cls) = subject_icon_class(
        notif.subject.state,
        notif.subject.checks.map(|c| c.status),
        urgency,
    ) {
        icon.add_css_class(cls);
    }
    badges.append(&icon);

    if let Some(ident) = notif.subject.identifier(&notif.forge) {
        let id_pill = make_pill(&ident, None);
        id_pill.add_css_class("numeric");
        badges.append(&id_pill);
    }

    if let Some(state) = notif.subject.state {
        badges.append(&make_pill(
            i18n::subject_state_label(state),
            state_pill_class(state),
        ));
    }

    if matches!(urgency, Urgency::Urgent | Urgency::High) {
        let cls = if urgency == Urgency::Urgent {
            Some("fc-pill-error")
        } else {
            Some("fc-pill-warning")
        };
        badges.append(&make_pill(i18n::urgency_label(urgency), cls));
    }

    if notif.subject.is_stacked {
        let stack_chip = gtk4::Box::new(gtk4::Orientation::Horizontal, 4);
        stack_chip.add_css_class("fc-pill");
        stack_chip.add_css_class("fc-pill-accent");
        let s_icon = gtk4::Image::from_icon_name("fc-stack-symbolic");
        s_icon.set_pixel_size(12);
        stack_chip.append(&s_icon);
        let text = match (notif.subject.stack_position, notif.subject.stack_depth) {
            (Some(pos), Some(depth)) => format!("{} {pos}/{depth}", tr("Stacked PR", "堆叠 PR")),
            _ => tr("Stacked PR", "堆叠 PR").to_string(),
        };
        stack_chip.append(&gtk4::Label::new(Some(&text)));
        badges.append(&stack_chip);
    }

    card.append(&badges);

    // Title (.title-2)
    let title_lbl = gtk4::Label::new(Some(&notif.subject.title));
    title_lbl.add_css_class("title-2");
    title_lbl.set_xalign(0.0);
    title_lbl.set_wrap(true);
    title_lbl.set_wrap_mode(gtk4::pango::WrapMode::WordChar);
    title_lbl.set_selectable(true);
    card.append(&title_lbl);

    // Repository + actor + bot badge + timestamp + reason row
    let meta_flow = gtk4::Box::new(gtk4::Orientation::Horizontal, 10);
    meta_flow.set_valign(gtk4::Align::Center);

    let repo_box = gtk4::Box::new(gtk4::Orientation::Horizontal, 5);
    let repo_icon = gtk4::Image::from_icon_name("fc-repo-symbolic");
    repo_icon.set_pixel_size(14);
    repo_icon.add_css_class("dim-label");
    repo_box.append(&repo_icon);
    let repo_lbl = gtk4::Label::new(Some(&notif.repository.full_name));
    repo_lbl.add_css_class("heading");
    repo_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
    repo_box.append(&repo_lbl);
    meta_flow.append(&repo_box);

    if let Some(actor) = notif.effective_actor() {
        let actor_box = gtk4::Box::new(gtk4::Orientation::Horizontal, 5);
        let actor_icon = gtk4::Image::from_icon_name(if actor.user_type == UserType::Bot {
            "fc-bot-symbolic"
        } else {
            "fc-user-symbolic"
        });
        actor_icon.set_pixel_size(14);
        actor_icon.add_css_class("dim-label");
        actor_box.append(&actor_icon);
        let actor_lbl = gtk4::Label::new(Some(&format!("@{}", actor.login)));
        actor_lbl.add_css_class("dim-label");
        actor_box.append(&actor_lbl);
        if actor.user_type == UserType::Bot {
            actor_box.append(&make_pill("Bot", None));
        }
        meta_flow.append(&actor_box);
    }

    let spacer = gtk4::Box::new(gtk4::Orientation::Horizontal, 0);
    spacer.set_hexpand(true);
    meta_flow.append(&spacer);

    let rel_time = i18n::format_relative_time(notif.updated_at, Utc::now());
    let time_lbl = gtk4::Label::new(Some(&rel_time));
    time_lbl.add_css_class("dim-label");
    time_lbl.add_css_class("caption");
    time_lbl.add_css_class("numeric");
    time_lbl.set_tooltip_text(Some(
        &notif.updated_at.format("%Y-%m-%d %H:%M UTC").to_string(),
    ));
    meta_flow.append(&time_lbl);
    card.append(&meta_flow);

    // Secondary context footer: reason + provider + comment count + watermark note
    let foot = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
    foot.append(&make_pill(
        i18n::reason_label(notif.reason),
        Some("fc-pill-accent"),
    ));
    foot.append(&make_pill(notif.forge.display_name(), None));
    if let Some(comments) = notif.subject.comment_count
        && comments > 0
    {
        let c_txt = format!("{comments} {}", tr("comments", "条评论"));
        foot.append(&make_pill(&c_txt, None));
    }
    if read_ownership == ReadStateOwnership::LocalWatermark {
        let wm = gtk4::Label::new(Some(tr("Local read tracking", "本地已读追踪")));
        wm.add_css_class("dim-label");
        wm.add_css_class("caption");
        wm.set_hexpand(true);
        wm.set_xalign(1.0);
        foot.append(&wm);
    }
    card.append(&foot);

    card
}

fn build_excerpt_card(excerpt: &str) -> gtk4::Box {
    let card = gtk4::Box::new(gtk4::Orientation::Vertical, 6);
    card.add_css_class("card");
    card.add_css_class("fc-excerpt-card");

    let lbl = gtk4::Label::new(Some(excerpt));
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
        "{} {} · {} {} · {} {} ({} {})",
        checks.passed,
        tr("passed", "通过"),
        checks.failed,
        tr("failed", "失败"),
        checks.pending,
        tr("pending", "进行中"),
        checks.total,
        tr("total", "总计")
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
    frac.add_css_class("dim-label");
    suffix_box.append(&bar);
    suffix_box.append(&frac);
    row.add_suffix(&suffix_box);

    row
}

fn build_review_decision_row(decision: ReviewDecision) -> adw::ActionRow {
    let pill_cls = match decision {
        ReviewDecision::Approved => Some("fc-pill-success"),
        ReviewDecision::ChangesRequested => Some("fc-pill-error"),
        ReviewDecision::ReviewRequired => Some("fc-pill-warning"),
        _ => None,
    };
    let row = adw::ActionRow::builder()
        .title(tr("Review Decision", "评审结论"))
        .build();
    let icon = gtk4::Image::from_icon_name("fc-review-symbolic");
    icon.set_pixel_size(16);
    row.add_prefix(&icon);
    row.add_suffix(&make_pill(i18n::review_decision_label(decision), pill_cls));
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
    let icon = gtk4::Image::from_icon_name("fc-user-symbolic");
    icon.set_pixel_size(16);
    row.add_prefix(&icon);

    if let Some(state) = reviewer.state {
        let cls = match state {
            ReviewState::Approved => Some("fc-pill-success"),
            ReviewState::ChangesRequested => Some("fc-pill-error"),
            ReviewState::Pending => Some("fc-pill-warning"),
            _ => None,
        };
        row.add_suffix(&make_pill(i18n::review_state_label(state), cls));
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
    card.set_margin_top(0);

    let flow = gtk4::FlowBox::new();
    flow.set_selection_mode(gtk4::SelectionMode::None);
    flow.set_column_spacing(6);
    flow.set_row_spacing(6);
    flow.set_margin_top(12);
    flow.set_margin_bottom(12);
    flow.set_margin_start(14);
    flow.set_margin_end(14);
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
            .build();
        let icon = gtk4::Image::from_icon_name("fc-milestone-symbolic");
        icon.set_pixel_size(16);
        row.add_prefix(&icon);
        row.add_suffix(&make_pill(
            if milestone.open {
                tr("Open", "进行中")
            } else {
                tr("Closed", "已关闭")
            },
            if milestone.open {
                Some("fc-pill-success")
            } else {
                None
            },
        ));
        rows.push(row);
    }

    if let Some(issue_type) = &notif.subject.issue_type {
        let row = adw::ActionRow::builder()
            .title(tr("Issue Type", "议题类型"))
            .build();
        row.add_suffix(&make_pill(&issue_type.name, Some("fc-pill-accent")));
        rows.push(row);
    }

    if let Some(issue_status) = &notif.subject.issue_status {
        let row = adw::ActionRow::builder()
            .title(tr("Workflow Status", "工作流状态"))
            .build();
        row.add_suffix(&make_pill(&issue_status.name, None));
        rows.push(row);
    }

    if let Some(parent) = &notif.subject.parent_issue {
        let row = adw::ActionRow::builder()
            .title(tr("Parent Issue", "父议题"))
            .subtitle(format!("#{} {}", parent.number, parent.title))
            .build();
        let icon = gtk4::Image::from_icon_name("fc-issue-symbolic");
        icon.set_pixel_size(16);
        row.add_prefix(&icon);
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
        row.add_prefix(&icon);

        let bar = gtk4::ProgressBar::new();
        bar.set_fraction(f64::from(sub.percent_completed) / 100.0);
        bar.set_width_request(96);
        bar.set_valign(gtk4::Align::Center);
        bar.add_css_class("fc-ci-progress");
        bar.add_css_class("fc-ci-progress-success");
        row.add_suffix(&bar);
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
            .build();
        let icon = gtk4::Image::from_icon_name("fc-issue-symbolic");
        icon.set_pixel_size(16);
        row.add_prefix(&icon);
        rows.push(row);
    }

    for field in &notif.subject.issue_fields {
        let row = adw::ActionRow::builder().title(&field.name).build();
        row.add_suffix(&make_pill(&field.value, None));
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

fn clear_box(container: &gtk4::Box) {
    while let Some(child) = container.first_child() {
        container.remove(&child);
    }
}
