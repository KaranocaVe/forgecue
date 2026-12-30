//! Zero-full-inbox-clone read queries, grouping, container summaries, and facet counts.

use std::collections::HashMap;
use std::sync::Arc;

use forgecue_models::{
    AccountId, ContainerSummary, FilterFacetCounts, ForgeKind, GroupBy, InboxCategory,
    IssueStatusFilter, Notification, NotificationGroup, NotificationQuery, ProviderDescriptor,
    RepositoryGroup, ReviewRequestFilter, StateFilter, UserTypeFilter,
    compute_container_summaries_iter, deduplicate_by_canonical_url_with_providers,
    filter_notifications_with_providers, into_groups_with_providers,
    into_repository_groups_with_providers, matches_base_filters_with_providers,
    matches_detailed_filters, sort_notifications_with_providers,
};

use super::StateStore;

impl StateStore {
    fn query_unpaginated(
        &self,
        query: &NotificationQuery,
    ) -> (
        Vec<Notification>,
        Arc<HashMap<ForgeKind, ProviderDescriptor>>,
    ) {
        let (bucket_lists, detailed, providers) = {
            let g = self.read_state();
            let lists: Vec<Arc<Vec<Notification>>> = g
                .account_notifications
                .iter()
                .map(|b| Arc::clone(&b.notifications))
                .collect();
            (
                lists,
                g.config.settings.detailed_notifications,
                Arc::clone(&g.provider_descriptors),
            )
        };

        let prov_ref = (!providers.is_empty()).then_some(&*providers);
        let mut filtered = Vec::new();
        for list in &bucket_lists {
            filtered.extend(filter_notifications_with_providers(
                list.as_slice(),
                &query.filters,
                detailed,
                query.apply_account_filter,
                prov_ref,
            ));
        }
        if query.deduplicate_by_url {
            filtered = deduplicate_by_canonical_url_with_providers(filtered, prov_ref);
        }
        sort_notifications_with_providers(&mut filtered, query.sort_order, prov_ref);
        (filtered, providers)
    }

    /// Direct read-lock query avoiding full-inbox cloning.
    pub fn query_notifications(&self, query: &NotificationQuery) -> Vec<Notification> {
        let (mut filtered, _) = self.query_unpaginated(query);
        if query.offset > 0 {
            if query.offset >= filtered.len() {
                return Vec::new();
            }
            filtered = filtered.split_off(query.offset);
        }
        if let Some(limit) = query.limit {
            filtered.truncate(limit);
        }
        filtered
    }

    /// Direct read-lock grouped repository query (paginates by group, never splitting a group).
    pub fn query_grouped_notifications(&self, query: &NotificationQuery) -> Vec<RepositoryGroup> {
        let (items, providers) = self.query_unpaginated(query);
        let prov_ref = (!providers.is_empty()).then_some(&*providers);
        let mut groups = into_repository_groups_with_providers(items, prov_ref);
        if query.offset > 0 {
            if query.offset >= groups.len() {
                return Vec::new();
            }
            groups = groups.split_off(query.offset);
        }
        if let Some(limit) = query.limit {
            groups.truncate(limit);
        }
        groups
    }

    /// Direct read-lock generalized grouping query supporting all [`GroupBy`] modes
    /// (paginates by group, never splitting a group across page boundaries).
    pub fn query_groups(&self, query: &NotificationQuery) -> Vec<NotificationGroup> {
        let (items, providers) = self.query_unpaginated(query);
        let prov_ref = (!providers.is_empty()).then_some(&*providers);
        let mut groups = into_groups_with_providers(items, query.group_by, prov_ref);
        if query.group_by == GroupBy::Account {
            let g = self.read_state();
            let handles: HashMap<&AccountId, String> = g
                .accounts
                .iter()
                .map(|a| (&a.id, a.display_handle()))
                .collect();
            for group in &mut groups {
                if let Some(aid) = &group.account_id
                    && let Some(handle) = handles.get(aid)
                {
                    group.title.clone_from(handle);
                }
            }
        }
        if query.offset > 0 {
            if query.offset >= groups.len() {
                return Vec::new();
            }
            groups = groups.split_off(query.offset);
        }
        if let Some(limit) = query.limit {
            groups.truncate(limit);
        }
        groups
    }

    /// Account-scoped container summaries across cached notifications passing portable filters
    /// and active device-local account filters.
    pub fn container_summaries(&self) -> Vec<ContainerSummary> {
        let (selected_lists, detailed, filters, providers) = {
            let g = self.read_state();
            let lists: Vec<Arc<Vec<Notification>>> = g
                .account_notifications
                .iter()
                .filter(|b| {
                    g.local_account_filters.is_empty()
                        || g.local_account_filters.contains(&b.account_id)
                })
                .map(|b| Arc::clone(&b.notifications))
                .collect();
            (
                lists,
                g.config.settings.detailed_notifications,
                g.config.filters.clone(),
                Arc::clone(&g.provider_descriptors),
            )
        };
        let prov_ref = (!providers.is_empty()).then_some(&*providers);
        compute_container_summaries_iter(selected_lists.iter().flat_map(|list| {
            list.iter().filter(|n| {
                matches_base_filters_with_providers(n, &filters, prov_ref)
                    && matches_detailed_filters(n, &filters, detailed)
            })
        }))
    }

    /// Direct read-lock facet counts avoiding full-inbox notification cloning.
    ///
    /// Delegates to [`Self::facet_counts_filtered`] with `unread_only = None`.
    pub fn facet_counts(&self) -> FilterFacetCounts {
        self.facet_counts_filtered(None)
    }

    /// Direct read-lock facet counts optionally restricted to unread (`Some(true)`) or read
    /// (`Some(false)`) notifications in a single zero-clone `O(N)` pass.
    ///
    /// Disjunctive filter-picker facets (`subject_types`, `reasons`, `accounts`, `forges`, etc.)
    /// are computed across all cached notifications matching `unread_only`, while sidebar
    /// `categories` are additionally scoped to active portable filters and `local_account_filters`
    /// so category counts never exceed the active filtered inbox.
    pub fn facet_counts_filtered(&self, unread_only: Option<bool>) -> FilterFacetCounts {
        let (bucket_lists, detailed, filters, account_filters, providers) = {
            let g = self.read_state();
            let lists: Vec<(AccountId, Arc<Vec<Notification>>)> = g
                .account_notifications
                .iter()
                .map(|b| (b.account_id.clone(), Arc::clone(&b.notifications)))
                .collect();
            (
                lists,
                g.config.settings.detailed_notifications,
                g.config.filters.clone(),
                g.local_account_filters.clone(),
                Arc::clone(&g.provider_descriptors),
            )
        };
        let prov_ref = (!providers.is_empty()).then_some(&*providers);
        let mut facets = FilterFacetCounts::default();
        for (account_id, list) in &bucket_lists {
            let account_selected =
                account_filters.is_empty() || account_filters.contains(account_id);
            for n in list.iter() {
                if let Some(want_unread) = unread_only
                    && n.unread != want_unread
                {
                    continue;
                }
                *facets
                    .subject_types
                    .entry(n.subject.subject_type)
                    .or_insert(0) += 1;
                *facets.reasons.entry(n.reason).or_insert(0) += 1;
                *facets
                    .user_types
                    .entry(UserTypeFilter::classify(n))
                    .or_insert(0) += 1;
                *facets.states.entry(StateFilter::classify(n)).or_insert(0) += 1;
                *facets
                    .issue_statuses
                    .entry(IssueStatusFilter::classify(n))
                    .or_insert(0) += 1;
                *facets
                    .review_request_types
                    .entry(ReviewRequestFilter::classify(n))
                    .or_insert(0) += 1;
                *facets.accounts.entry(n.account_id.clone()).or_insert(0) += 1;
                *facets.forges.entry(n.forge.clone()).or_insert(0) += 1;
                let source_category = prov_ref
                    .and_then(|map| map.get(&n.forge))
                    .map_or_else(|| n.forge.category(), |d| d.category);
                *facets.source_categories.entry(source_category).or_insert(0) += 1;
                *facets
                    .urgencies
                    .entry(n.effective_urgency_with_providers(prov_ref))
                    .or_insert(0) += 1;

                if account_selected
                    && matches_base_filters_with_providers(n, &filters, prov_ref)
                    && matches_detailed_filters(n, &filters, detailed)
                {
                    for &cat in InboxCategory::ALL {
                        if cat.matches_with_providers(n, prov_ref) {
                            *facets.categories.entry(cat).or_insert(0) += 1;
                        }
                    }
                }
            }
        }
        facets
    }

    /// Collect unread notification IDs for a single repository without cloning full snapshots.
    pub fn unread_ids_for_repo(
        &self,
        account_id: &AccountId,
        repository_full_name: &str,
    ) -> Vec<String> {
        let g = self.read_state();
        g.account_notifications
            .iter()
            .filter(|b| &b.account_id == account_id)
            .flat_map(|b| b.notifications.iter())
            .filter(|n| {
                n.unread
                    && n.repository
                        .full_name
                        .eq_ignore_ascii_case(repository_full_name)
            })
            .map(|n| n.id.clone())
            .collect()
    }

    /// Collect unread notification IDs grouped by account without cloning full snapshots.
    pub fn unread_ids_by_account(&self) -> Vec<(AccountId, Vec<String>)> {
        let g = self.read_state();
        g.account_notifications
            .iter()
            .filter_map(|b| {
                let ids: Vec<String> = b
                    .notifications
                    .iter()
                    .filter(|n| n.unread)
                    .map(|n| n.id.clone())
                    .collect();
                (!ids.is_empty()).then(|| (b.account_id.clone(), ids))
            })
            .collect()
    }
}
