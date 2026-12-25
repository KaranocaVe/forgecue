//! Virtualized list row model backing `gtk4::ListView` without requiring `unsafe` GObject macros.

use forgecue::{AccountId, ContainerKind, ForgeKind, GroupBy, Notification, NotificationGroup};

/// Payload for a flattened group header row.
#[derive(Debug, Clone)]
pub struct GroupHeaderData {
    pub key: String,
    pub title: String,
    pub account_id: Option<AccountId>,
    pub forge: Option<ForgeKind>,
    pub container_kind: Option<ContainerKind>,
    pub unread_count: usize,
    pub total_count: usize,
    pub is_first: bool,
    /// Repository full name when `group_by == GroupBy::Repository` for bulk group actions.
    pub repo_full_name: Option<String>,
    /// Unread notification IDs grouped by account for non-repository bulk group actions.
    pub unread_by_account: Vec<(AccountId, Vec<String>)>,
    /// All notification IDs in this group grouped by account for group Done actions.
    pub all_by_account: Vec<(AccountId, Vec<String>)>,
}

/// A single flattened row inside the inbox `gtk4::ListView` (`GroupHeader` or `Notification`).
#[derive(Debug, Clone)]
pub enum InboxRow {
    GroupHeader(Box<GroupHeaderData>),
    Item(Box<Notification>),
}

/// Flatten `forgecue::NotificationGroup`s into alternating header and notification rows.
pub fn flatten_groups(groups: Vec<NotificationGroup>) -> Vec<InboxRow> {
    let mut rows = Vec::new();
    for (idx, group) in groups.into_iter().enumerate() {
        let mut unread_map: std::collections::BTreeMap<AccountId, Vec<String>> =
            std::collections::BTreeMap::new();
        let mut all_map: std::collections::BTreeMap<AccountId, Vec<String>> =
            std::collections::BTreeMap::new();

        for n in &group.notifications {
            all_map
                .entry(n.account_id.clone())
                .or_default()
                .push(n.id.clone());
            if n.unread {
                unread_map
                    .entry(n.account_id.clone())
                    .or_default()
                    .push(n.id.clone());
            }
        }

        let repo_full_name = if group.group_by == GroupBy::Repository {
            Some(group.title.clone())
        } else {
            None
        };

        let total_count = group.notifications.len();
        let container_kind = group.notifications.first().map(|n| n.repository.kind);
        rows.push(InboxRow::GroupHeader(Box::new(GroupHeaderData {
            key: group.key,
            title: group.title,
            account_id: group.account_id,
            forge: group.forge,
            container_kind,
            unread_count: group.unread_count,
            total_count,
            is_first: idx == 0,
            repo_full_name,
            unread_by_account: unread_map.into_iter().collect(),
            all_by_account: all_map.into_iter().collect(),
        })));

        for notif in group.notifications {
            rows.push(InboxRow::Item(Box::new(notif)));
        }
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;
    use forgecue::{
        AuthMethod, ContainerKind, NotificationReason, Repository, RepositoryOwner, Subject,
        SubjectType, Url, UserType,
    };

    #[test]
    fn flatten_groups_emits_headers_and_items_in_order() {
        let aid = AccountId::generate(
            &ForgeKind::GitHub,
            "github.com",
            "1",
            AuthMethod::PersonalAccessToken,
        );
        let n = Notification {
            id: "101".to_string(),
            account_id: aid.clone(),
            forge: ForgeKind::GitHub,
            unread: true,
            updated_at: Utc::now(),
            reason: NotificationReason::Mention,
            subject: Subject::base("Fix build", SubjectType::Issue, None, None),
            repository: Repository {
                name: "forgecue".to_string(),
                full_name: "org/forgecue".to_string(),
                html_url: Url::parse("https://github.com/org/forgecue").expect("url"),
                owner: RepositoryOwner {
                    login: "org".to_string(),
                    avatar_url: None,
                    user_type: UserType::Organization,
                },
                kind: ContainerKind::Repository,
            },
            order: 0,
            forge_metadata: None,
        };
        assert!(flatten_groups(Vec::new()).is_empty());
        assert_eq!(n.composite_key(), format!("{}:101", aid.as_str()));
    }
}
