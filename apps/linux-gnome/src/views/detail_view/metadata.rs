//! Enriched metadata sections (CI Checks, Reviews, Labels, Metadata properties, Reactions).

use forgecue::{
    Notification, ReviewDecision, ReviewState, SemanticTone, semantic_tone_for_check_status,
    semantic_tone_for_review_decision,
};
use gtk4::glib;
use gtk4::prelude::*;
use libadwaita as adw;
use libadwaita::prelude::*;

use crate::i18n::{self, tr, tr_fmt, trc, trn};
use crate::views::{make_colored_label_chip, tone_icon_class};

pub(super) fn build_checks_group(checks: forgecue::CheckSummary) -> adw::PreferencesGroup {
    let group = adw::PreferencesGroup::builder()
        .title(glib::markup_escape_text(tr("CI Checks")))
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

    let tone = semantic_tone_for_check_status(checks.status);
    let icon_cls = tone_icon_class(tone).unwrap_or("fc-icon-warning");
    let (icon_name, bar_cls) = match tone {
        SemanticTone::Positive => ("fc-ci-pass-symbolic", "fc-ci-progress-success"),
        SemanticTone::Critical => ("fc-ci-fail-symbolic", "fc-ci-progress-error"),
        _ => ("fc-ci-pending-symbolic", "fc-ci-progress-warning"),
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

pub(super) fn build_reviews_group(
    review_decision: Option<ReviewDecision>,
    reviewers: &[forgecue::PullRequestReviewer],
) -> adw::PreferencesGroup {
    let group = adw::PreferencesGroup::builder()
        .title(glib::markup_escape_text(trc("detail-section", "Reviews")))
        .build();

    if let Some(decision) = review_decision {
        let tone = semantic_tone_for_review_decision(decision);
        let sem_cls = tone_icon_class(tone).unwrap_or("dimmed");
        let icon_name = match tone {
            SemanticTone::Positive => "fc-check-symbolic",
            SemanticTone::Critical => "fc-ci-fail-symbolic",
            SemanticTone::Warning => "fc-ci-pending-symbolic",
            _ => "fc-review-symbolic",
        };

        let decision_box = gtk4::Box::new(gtk4::Orientation::Horizontal, 5);
        decision_box.set_valign(gtk4::Align::Center);

        let icon = gtk4::Image::from_icon_name(icon_name);
        icon.set_pixel_size(13);
        icon.add_css_class(sem_cls);
        decision_box.append(&icon);

        let decision_text = i18n::review_decision_label(decision);
        let lbl = gtk4::Label::new(Some(decision_text));
        lbl.add_css_class("caption-heading");
        lbl.add_css_class(sem_cls);
        lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        lbl.set_tooltip_text(Some(decision_text));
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
        let state_text = i18n::review_state_label(state);
        let status_lbl = gtk4::Label::new(Some(state_text));
        status_lbl.set_valign(gtk4::Align::Center);
        status_lbl.set_xalign(1.0);
        status_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        status_lbl.set_max_width_chars(16);
        status_lbl.set_tooltip_text(Some(state_text));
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

pub(super) fn build_labels_section(labels: &[forgecue::Label]) -> gtk4::Box {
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

pub(super) fn build_extra_detail_rows(notif: &Notification) -> Vec<adw::ActionRow> {
    let mut rows = Vec::new();

    if let Some(milestone) = &notif.subject.milestone {
        rows.push(build_milestone_row(milestone));
    }
    if let Some(issue_type) = &notif.subject.issue_type {
        rows.push(build_property_row(tr("Issue Type"), &issue_type.name));
    }
    if let Some(issue_status) = &notif.subject.issue_status {
        rows.push(build_property_row(
            tr("Workflow Status"),
            &issue_status.name,
        ));
    }
    if let Some(parent) = &notif.subject.parent_issue {
        rows.push(build_property_row(
            tr("Parent Issue"),
            &format!("#{} {}", parent.number, parent.title),
        ));
    }
    if let Some(sub) = notif.subject.sub_issue_progress {
        rows.push(build_sub_issue_row(sub));
    }
    if !notif.subject.linked_issues.is_empty() {
        let joined: Vec<String> = notif
            .subject
            .linked_issues
            .iter()
            .map(|li| format!("#{}", li.number))
            .collect();
        let row = build_property_row(tr("Linked Issues"), &joined.join(", "));
        row.add_css_class("fc-mono-value");
        rows.push(row);
    }

    let excerpt_trimmed = notif.subject.excerpt.as_deref().map(str::trim);
    for field in &notif.subject.issue_fields {
        if excerpt_trimmed.is_some_and(|ex| !ex.is_empty() && field.value.trim() == ex) {
            continue;
        }
        rows.push(build_property_row(
            i18n::issue_field_label(&field.name),
            &field.value,
        ));
    }

    rows
}

fn build_property_row(title: &str, subtitle: &str) -> adw::ActionRow {
    let row = adw::ActionRow::builder()
        .title(title)
        .subtitle(subtitle)
        .subtitle_selectable(true)
        .use_markup(false)
        .build();
    row.add_css_class("property");
    row
}

fn build_milestone_row(milestone: &forgecue::Milestone) -> adw::ActionRow {
    let row = build_property_row(tr("Milestone"), &milestone.title);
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
    row
}

fn build_sub_issue_row(sub: forgecue::SubIssueProgress) -> adw::ActionRow {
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
    row
}

fn reaction_icon_name(content: forgecue::ReactionContent) -> &'static str {
    use forgecue::ReactionContent;
    match content {
        ReactionContent::ThumbsUp => "go-up-symbolic",
        ReactionContent::ThumbsDown => "go-down-symbolic",
        ReactionContent::Laugh => "face-laugh-symbolic",
        ReactionContent::Confused => "dialog-question-symbolic",
        ReactionContent::Heart => "face-smile-symbolic",
        ReactionContent::Rocket => "send-to-symbolic",
        ReactionContent::Eyes => "view-reveal-symbolic",
        // Includes `ReactionContent::Hooray` and any future variants.
        _ => "starred-symbolic",
    }
}

pub(super) fn build_reactions_section(reactions: &[forgecue::ReactionGroup]) -> gtk4::Box {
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
        let chip = gtk4::Box::new(gtk4::Orientation::Horizontal, 5);
        chip.add_css_class("fc-reaction-chip");
        chip.set_tooltip_text(Some(r.content.as_slug()));

        let icon = gtk4::Image::from_icon_name(reaction_icon_name(r.content));
        icon.set_pixel_size(14);
        icon.add_css_class("dimmed");
        let count_lbl = gtk4::Label::new(Some(&r.count.to_string()));
        count_lbl.add_css_class("numeric");

        chip.append(&icon);
        chip.append(&count_lbl);
        wrap.append(&chip);
    }

    section.append(&wrap);
    section
}
