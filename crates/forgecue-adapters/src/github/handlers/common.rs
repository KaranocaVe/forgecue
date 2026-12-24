//! Shared GitHub GraphQL/REST parsing utilities for actors, labels, milestones, and reactions.

use chrono::{DateTime, Utc};
use forgecue_models::{
    AccentColor, Account, Label, Milestone, NotificationUser, ReactionContent, ReactionGroup,
    Subject, UserType,
};
use serde_json::Value;

use crate::http::parse_safe_web_url;

/// Format a GitHub notification actor display name (Bots & EMU accounts).
pub fn format_github_actor(account: &Account, user: &NotificationUser) -> String {
    if user.user_type == UserType::Bot
        && let Some(url) = &user.html_url
        && let Some(slug) = url
            .path()
            .strip_prefix("/apps/")
            .map(|s| s.trim_end_matches('/'))
            .filter(|s| !s.is_empty())
    {
        if slug == "copilot-pull-request-reviewer" {
            return "copilot[ai]".to_string();
        }
        return format!("{slug}[bot]");
    }

    let account_emu_suffix = account
        .user
        .login
        .rfind('_')
        .map(|idx| &account.user.login[idx..]);
    let is_emu = user.user_type == UserType::EnterpriseUserAccount
        || account_emu_suffix.is_some_and(|suf| user.login.ends_with(suf));
    if is_emu && let Some(name) = user.name.as_deref().filter(|n| !n.trim().is_empty()) {
        return format!("{name} ({})", user.login);
    }

    user.login.clone()
}

pub(super) fn parse_actor(v: &Value) -> Option<NotificationUser> {
    let obj = v.as_object()?;
    let raw_login = obj.get("login").and_then(Value::as_str)?;
    let html_url = obj
        .get("htmlUrl")
        .and_then(Value::as_str)
        .and_then(parse_safe_web_url);
    let user_type =
        UserType::parse_forge_type(obj.get("type").and_then(Value::as_str).unwrap_or("User"));
    // Align GraphQL Bot logins (`dependabot`) with GitHub REST & search syntax (`dependabot[bot]`).
    let login = if user_type == UserType::Bot
        && !raw_login.ends_with("[bot]")
        && !raw_login.ends_with("[ai]")
    {
        format!("{raw_login}[bot]")
    } else {
        raw_login.to_string()
    };
    Some(NotificationUser {
        login,
        name: obj
            .get("name")
            .and_then(Value::as_str)
            .filter(|s| !s.trim().is_empty())
            .map(ToString::to_string),
        avatar_url: obj
            .get("avatarUrl")
            .and_then(Value::as_str)
            .and_then(parse_safe_web_url),
        html_url,
        user_type,
    })
}

pub(super) fn parse_rest_user(v: &Value) -> Option<NotificationUser> {
    let obj = v.as_object()?;
    let login = obj.get("login").and_then(Value::as_str)?.to_string();
    Some(NotificationUser {
        login,
        name: obj
            .get("name")
            .and_then(Value::as_str)
            .filter(|s| !s.trim().is_empty())
            .map(ToString::to_string),
        avatar_url: obj
            .get("avatar_url")
            .and_then(Value::as_str)
            .and_then(parse_safe_web_url),
        html_url: obj
            .get("html_url")
            .and_then(Value::as_str)
            .and_then(parse_safe_web_url),
        user_type: UserType::parse_forge_type(
            obj.get("type").and_then(Value::as_str).unwrap_or("User"),
        ),
    })
}

pub(super) fn parse_milestone(v: &Value) -> Option<Milestone> {
    let obj = v.as_object()?;
    let title = obj.get("title").and_then(Value::as_str)?.to_string();
    let open = obj
        .get("state")
        .and_then(Value::as_str)
        .is_some_and(|s| s.eq_ignore_ascii_case("OPEN"));
    Some(Milestone { title, open })
}

pub(super) fn parse_labels(node: &Value, subject: &mut Subject) {
    subject.label_count = node
        .pointer("/labels/totalCount")
        .and_then(Value::as_u64)
        .map(|v| v as u32);
    if let Some(arr) = node.pointer("/labels/nodes").and_then(Value::as_array) {
        subject.labels = arr
            .iter()
            .filter_map(|item| {
                let name = item.get("name").and_then(Value::as_str)?.to_string();
                let color = item
                    .get("color")
                    .and_then(Value::as_str)
                    .unwrap_or("ededed")
                    .to_string();
                Some(Label { name, color })
            })
            .collect();
    }
}

pub(super) fn parse_reactions(source: &Value, subject: &mut Subject) {
    subject.reactions_count = source
        .pointer("/reactions/totalCount")
        .and_then(Value::as_u64)
        .map(|v| v as u32);
    if let Some(groups) = source.get("reactionGroups").and_then(Value::as_array) {
        subject.reaction_groups = groups
            .iter()
            .filter_map(|g| {
                let count = g.pointer("/reactors/totalCount").and_then(Value::as_u64)? as u32;
                if count == 0 {
                    return None;
                }
                let content = match g.get("content").and_then(Value::as_str)? {
                    "THUMBS_UP" => ReactionContent::ThumbsUp,
                    "THUMBS_DOWN" => ReactionContent::ThumbsDown,
                    "LAUGH" => ReactionContent::Laugh,
                    "HOORAY" => ReactionContent::Hooray,
                    "CONFUSED" => ReactionContent::Confused,
                    "HEART" => ReactionContent::Heart,
                    "ROCKET" => ReactionContent::Rocket,
                    "EYES" => ReactionContent::Eyes,
                    _ => return None,
                };
                Some(ReactionGroup { content, count })
            })
            .collect();
    }
}

pub(super) fn map_accent_color(raw: Option<&str>) -> AccentColor {
    match raw.unwrap_or("").to_ascii_uppercase().as_str() {
        "GREEN" => AccentColor::Green,
        "PURPLE" => AccentColor::Purple,
        "RED" => AccentColor::Red,
        "YELLOW" => AccentColor::Yellow,
        "BLUE" => AccentColor::Blue,
        "ORANGE" => AccentColor::Orange,
        "PINK" => AccentColor::Pink,
        _ => AccentColor::Gray,
    }
}

pub(super) fn parse_rfc3339(raw: &str) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(raw)
        .ok()
        .map(|dt| dt.with_timezone(&Utc))
}
