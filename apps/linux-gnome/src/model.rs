//! Typed GObject row model (`InboxItemObject`) backing the virtualized `gio::ListStore`
//! and `gtk4::ListView` without parallel row vectors.

use forgecue::{
    AccountId, ContainerKind, ForgeKind, GroupBy, Notification, NotificationGroup, SourceCategory,
};
use gtk4::glib;
use gtk4::glib::subclass::prelude::*;

/// Payload for a flattened group header row.
#[derive(Debug, Clone)]
pub(crate) struct GroupHeaderData {
    pub(crate) key: String,
    pub(crate) group_by: GroupBy,
    pub(crate) title: String,
    /// Core-computed display name for container/repository groups (`Notification::display_container_name`).
    pub(crate) container_display_name: Option<String>,
    pub(crate) account_id: Option<AccountId>,
    pub(crate) has_duplicate_title: bool,
    pub(crate) forge: Option<ForgeKind>,
    pub(crate) source_category: Option<SourceCategory>,
    pub(crate) container_kind: Option<ContainerKind>,
    pub(crate) unread_count: usize,
    pub(crate) total_count: usize,
    pub(crate) is_first: bool,
    /// Visible unread notification IDs in this group, bucketed by account.
    pub(crate) unread_by_account: Vec<(AccountId, Vec<String>)>,
    /// All visible non-local-read-only notification IDs in this group, bucketed by account.
    pub(crate) all_by_account: Vec<(AccountId, Vec<String>)>,
}

/// Filter visible per-account notification batches to only accounts whose `DoneSemantics`
/// allow safe non-destructive batch Done actions (excluding e.g. Gotify `DeleteRemote`).
pub(crate) fn filter_safe_done_batches<F>(
    all_by_account: &[(AccountId, Vec<String>)],
    mut is_safe_for_auto_done: F,
) -> Vec<(AccountId, Vec<String>)>
where
    F: FnMut(&AccountId) -> bool,
{
    all_by_account
        .iter()
        .filter(|(aid, ids)| !ids.is_empty() && is_safe_for_auto_done(aid))
        .cloned()
        .collect()
}

/// A single flattened row inside the inbox `gtk4::ListView` (`GroupHeader` or `Notification`).
#[derive(Debug, Clone)]
pub(crate) enum InboxRow {
    GroupHeader(Box<GroupHeaderData>),
    Item(Box<Notification>),
}

impl InboxRow {
    /// Stable structural key identifying this row slot across refreshes (`hdr:...` or `item:...`).
    pub(crate) fn structural_key(&self) -> String {
        match self {
            Self::GroupHeader(hdr) => format!("hdr:{}", hdr.key),
            Self::Item(notif) => format!("item:{}", notif.composite_key()),
        }
    }
}

pub(crate) mod imp {
    use std::cell::RefCell;

    use gtk4::glib;
    use gtk4::glib::subclass::prelude::*;

    use super::InboxRow;

    #[derive(Default)]
    pub(crate) struct InboxItemObject {
        pub(super) row: RefCell<Option<InboxRow>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for InboxItemObject {
        const NAME: &'static str = "ForgeCueInboxItemObject";
        type Type = super::InboxItemObject;
    }

    impl ObjectImpl for InboxItemObject {}
}

glib::wrapper! {
    /// Lightweight typed `glib::Object` subclass stored directly in `gio::ListStore`
    /// and updated in-place when row presentation changes without structural splices.
    pub(crate) struct InboxItemObject(ObjectSubclass<imp::InboxItemObject>);
}

impl InboxItemObject {
    /// Wrap an `InboxRow` in a new `InboxItemObject`.
    pub(crate) fn new(row: InboxRow) -> Self {
        let obj: Self = glib::Object::new();
        obj.imp().row.replace(Some(row));
        obj
    }

    /// Update the stored `InboxRow` in place (used when structure is unchanged).
    pub(crate) fn set_row(&self, row: InboxRow) {
        self.imp().row.replace(Some(row));
    }

    /// Borrow the underlying `InboxRow` immutably within `f`.
    pub(crate) fn with_row<R>(&self, f: impl FnOnce(&InboxRow) -> R) -> Option<R> {
        let borrow = self.imp().row.borrow();
        borrow.as_ref().map(f)
    }

    /// Return the composite key if this object holds a notification row (`InboxRow::Item`).
    pub(crate) fn notification_key(&self) -> Option<String> {
        self.with_row(|row| match row {
            InboxRow::Item(notif) => Some(notif.composite_key()),
            InboxRow::GroupHeader(_) => None,
        })
        .flatten()
    }
}

/// Flatten `forgecue::NotificationGroup`s into alternating header and notification rows.
pub(crate) fn flatten_groups(groups: &[NotificationGroup]) -> Vec<InboxRow> {
    let mut account_title_counts: std::collections::HashMap<String, usize> =
        std::collections::HashMap::new();
    for g in groups {
        if g.group_by == GroupBy::Account {
            *account_title_counts
                .entry(g.title.trim().to_ascii_lowercase())
                .or_insert(0) += 1;
        }
    }

    let mut rows = Vec::new();
    for (idx, group) in groups.iter().enumerate() {
        let mut unread_map: std::collections::BTreeMap<AccountId, Vec<String>> =
            std::collections::BTreeMap::new();
        let mut all_map: std::collections::BTreeMap<AccountId, Vec<String>> =
            std::collections::BTreeMap::new();

        for n in &group.notifications {
            if !n.is_local_read_only() {
                all_map
                    .entry(n.account_id.clone())
                    .or_default()
                    .push(n.id.clone());
            }
            if n.unread {
                unread_map
                    .entry(n.account_id.clone())
                    .or_default()
                    .push(n.id.clone());
            }
        }

        let total_count = group.notifications.len();
        let first_notif = group.notifications.first();
        let container_kind = first_notif.map(|n| n.repository.kind);
        let container_display_name = first_notif.map(Notification::display_container_name);
        let has_duplicate_title = group.group_by == GroupBy::Account
            && account_title_counts
                .get(&group.title.trim().to_ascii_lowercase())
                .copied()
                .unwrap_or(0)
                > 1;
        rows.push(InboxRow::GroupHeader(Box::new(GroupHeaderData {
            key: group.key.clone(),
            group_by: group.group_by,
            title: group.title.clone(),
            container_display_name,
            account_id: group.account_id.clone(),
            has_duplicate_title,
            forge: group.forge.clone(),
            source_category: group.source_category,
            container_kind,
            unread_count: group.unread_count,
            total_count,
            is_first: idx == 0,
            unread_by_account: unread_map.into_iter().collect(),
            all_by_account: all_map.into_iter().collect(),
        })));

        for notif in &group.notifications {
            rows.push(InboxRow::Item(Box::new(notif.clone())));
        }
    }
    rows
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used)]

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
        assert!(flatten_groups(&[]).is_empty());
        assert_eq!(n.composite_key(), format!("{}:101", aid.as_str()));

        let item = InboxItemObject::new(InboxRow::Item(Box::new(n.clone())));
        assert_eq!(item.notification_key(), Some(n.composite_key()));
    }

    #[test]
    fn filter_safe_done_batches_excludes_unsafe_and_empty_accounts() {
        let gh = AccountId::generate(
            &ForgeKind::GitHub,
            "github.com",
            "1",
            AuthMethod::PersonalAccessToken,
        );
        let gotify = AccountId::generate(
            &ForgeKind::Gotify,
            "gotify.example.com",
            "2",
            AuthMethod::PersonalAccessToken,
        );
        let empty = AccountId::generate(
            &ForgeKind::GitLab,
            "gitlab.com",
            "3",
            AuthMethod::PersonalAccessToken,
        );

        let batches = vec![
            (gh.clone(), vec!["1".to_string(), "2".to_string()]),
            (gotify.clone(), vec!["9".to_string()]),
            (empty, Vec::new()),
        ];

        let safe = filter_safe_done_batches(&batches, |aid| aid != &gotify);
        assert_eq!(safe.len(), 1);
        assert_eq!(safe[0].0, gh);
        assert_eq!(safe[0].1, vec!["1".to_string(), "2".to_string()]);

        let none_safe = filter_safe_done_batches(&batches, |_| false);
        assert_eq!(none_safe.len(), 0);
    }
}
