//! Complete notification filtering, search token parsing, and facet classification.
//!
//! Covers full Gitify v8.4.0 filtering semantics plus generalized multi-source dimensions:
//! - Between distinct categories: logical AND.
//! - Within checkbox categories: logical OR (empty = unrestricted).
//! - Search qualifiers (`org:`, `repo:`, `title:`, `author:`, `commenter:`, `source:`, `urgency:`):
//!   per-qualifier `(include empty OR any include matches) AND (exclude empty OR no exclude matches)`,
//!   ANDed across distinct qualifiers (supports quoted multi-word values).
//! - Base filters (`org:`, `repo:`, `title:`, `source:`, `urgency:`, `forges`, `source_categories`,
//!   `urgencies`, `subject_types`, `reasons`) execute pre-enrichment;
//!   detailed filters (`author:`, `commenter:`, `user_types`, `hide_bots`, `states`,
//!   `issue_statuses`, `review_request_types`) execute post-enrichment and are bypassed only when
//!   `detailed_notifications` is disabled **and** `!n.subject.enriched` (natively enriched
//!   non-GitHub items always honor detailed filters).

mod eval;
mod facets;
mod tokens;

use std::collections::HashMap;

use crate::forge::{ForgeKind, ProviderDescriptor, SourceCategory};

pub use eval::{
    FilterSet, PortableFilters, filter_notifications, filter_notifications_with_providers,
    matches_base_filters, matches_base_filters_with_providers, matches_detailed_filters,
    matches_filter_set, matches_free_text,
};
pub use facets::{
    FilterFacetCounts, InboxCategory, IssueStatusFilter, ReviewRequestFilter, StateFilter,
    UserTypeFilter, compute_facet_counts, compute_facet_counts_with_providers,
};
pub use tokens::{SearchQualifier, SearchToken};

pub(super) fn effective_source_category<S: std::hash::BuildHasher>(
    forge: &ForgeKind,
    providers: Option<&HashMap<ForgeKind, ProviderDescriptor, S>>,
) -> SourceCategory {
    providers
        .and_then(|map| map.get(forge))
        .map_or_else(|| forge.category(), |d| d.category)
}

pub(super) fn effective_display_name<'a, S: std::hash::BuildHasher>(
    forge: &'a ForgeKind,
    providers: Option<&'a HashMap<ForgeKind, ProviderDescriptor, S>>,
) -> &'a str {
    providers
        .and_then(|map| map.get(forge))
        .map_or_else(|| forge.display_name(), |d| d.display_name.as_str())
}

#[cfg(test)]
mod tests {
    use chrono::Utc;
    use proptest::prelude::*;
    use url::Url;

    use super::*;
    use crate::account::AccountId;
    use crate::forge::ForgeKind;
    use crate::notification::{
        ContainerKind, Notification, NotificationReason, NotificationUser, Repository,
        RepositoryOwner, ReviewRequestType, Subject, SubjectState, SubjectType, Urgency, UserType,
    };

    fn sample_notification(
        org: &str,
        repo: &str,
        title: &str,
        author: &str,
        is_bot: bool,
    ) -> Notification {
        let mut subject = Subject::base(title, SubjectType::PullRequest, None, None);
        subject.state = Some(SubjectState::Open);
        subject.author = Some(NotificationUser {
            login: author.to_string(),
            name: None,
            avatar_url: None,
            html_url: None,
            user_type: if is_bot {
                UserType::Bot
            } else {
                UserType::User
            },
        });
        subject.review_requested = vec![ReviewRequestType::Direct, ReviewRequestType::Team];

        Notification {
            id: "100".to_string(),
            account_id: AccountId::from_raw("github:github.com:1:pat"),
            forge: ForgeKind::GitHub,
            unread: true,
            updated_at: Utc::now(),
            reason: NotificationReason::ReviewRequested,
            subject,
            repository: Repository {
                name: repo.to_string(),
                full_name: format!("{org}/{repo}"),
                html_url: Url::parse("https://github.com/org/repo").expect("static valid url"),
                owner: RepositoryOwner {
                    login: org.to_string(),
                    avatar_url: None,
                    user_type: UserType::Organization,
                },
                kind: ContainerKind::Repository,
            },
            order: 0,
            forge_metadata: None,
        }
    }

    #[test]
    fn search_token_or_within_qualifier_and_across_qualifiers_and_exclude_wins() {
        let n = sample_notification("forgecue", "core", "Fix race condition", "alice", false);
        let mut filters = PortableFilters::default();
        filters
            .include_search_tokens
            .push(SearchToken::parse("org:other").expect("valid"));
        filters
            .include_search_tokens
            .push(SearchToken::parse("org:ForgeCue").expect("valid"));
        filters
            .include_search_tokens
            .push(SearchToken::parse("title:race extra").expect("valid"));
        assert!(matches_base_filters(&n, &filters));

        // Exclude overrides include for the same qualifier
        filters
            .exclude_search_tokens
            .push(SearchToken::parse("org:forgecue").expect("valid"));
        assert!(!matches_base_filters(&n, &filters));
    }

    #[test]
    fn dual_review_request_matches_both_but_classifies_as_direct() {
        let n = sample_notification("org", "repo", "PR", "alice", false);
        assert!(ReviewRequestFilter::Direct.matches(&n));
        assert!(ReviewRequestFilter::Team.matches(&n));
        assert_eq!(
            ReviewRequestFilter::classify(&n),
            ReviewRequestFilter::Direct
        );
    }

    #[test]
    fn bot_filter_and_detailed_bypass_semantics() {
        let bot_n = sample_notification("org", "repo", "Bump deps", "dependabot[bot]", true);
        let filters = PortableFilters {
            user_types: vec![UserTypeFilter::User],
            ..PortableFilters::default()
        };
        assert!(!matches_detailed_filters(&bot_n, &filters, true));
        // When detailed_notifications is false, detailed filters are bypassed
        assert!(matches_detailed_filters(&bot_n, &filters, false));

        // Both `author:dependabot` and `author:dependabot[bot]` match bot authors seamlessly
        assert!(
            SearchToken::parse("author:dependabot")
                .expect("valid")
                .matches(&bot_n)
        );
        assert!(
            SearchToken::parse("author:dependabot[bot]")
                .expect("valid")
                .matches(&bot_n)
        );
    }

    #[test]
    fn multi_source_semantic_filters_quoted_containers_hide_bots_and_categories() {
        // 1. Quoted multi-word container & source/urgency qualifiers
        let mut feed_n = sample_notification(
            "github.com",
            "Release notes from forgecue",
            "v0.3.1",
            "github-actions[bot]",
            true,
        );
        feed_n.forge = ForgeKind::Feed;
        feed_n.reason = NotificationReason::Broadcast;
        feed_n.subject.subject_type = SubjectType::Release;
        feed_n.subject.urgency = Some(Urgency::Low);
        feed_n.subject.excerpt = Some("Rust core multi-source release notes".to_string());
        feed_n.subject.enriched = true;
        feed_n.repository.full_name = "Release notes from forgecue".to_string();
        feed_n.repository.name = "Release notes from forgecue".to_string();

        let repo_tok =
            SearchToken::parse(r#"repo:"Release notes from forgecue""#).expect("quoted repo");
        assert!(repo_tok.matches(&feed_n));
        assert_eq!(
            repo_tok.canonical(),
            r#"repo:"Release notes from forgecue""#
        );
        assert!(
            SearchToken::parse("source:feed")
                .expect("source")
                .matches(&feed_n)
        );
        assert!(
            SearchToken::parse("urgency:low")
                .expect("urgency")
                .matches(&feed_n)
        );
        assert!(matches_free_text(&feed_n, "multi-source"));
        assert!(InboxCategory::Feeds.matches(&feed_n));
        assert!(!InboxCategory::Alerts.matches(&feed_n));

        // 2. System alert (Sentry, author=None) survives `hide_bots = true` while bot Feed item is hidden!
        let mut sentry_n = sample_notification("acme", "api", "Crash in checkout", "ops", false);
        sentry_n.forge = ForgeKind::Sentry;
        sentry_n.reason = NotificationReason::Alert;
        sentry_n.subject.subject_type = SubjectType::Alert;
        sentry_n.subject.author = None;
        sentry_n.subject.user = None;
        sentry_n.subject.urgency = Some(Urgency::Urgent);
        sentry_n.subject.enriched = true;

        let hide_bots_filters = PortableFilters {
            hide_bots: true,
            ..PortableFilters::default()
        };
        assert!(!matches_base_filters(&feed_n, &hide_bots_filters));
        assert!(matches_base_filters(&sentry_n, &hide_bots_filters));
        assert!(InboxCategory::Alerts.matches(&sentry_n));
        assert!(
            SearchToken::parse("source:observability")
                .expect("cat")
                .matches(&sentry_n)
        );
        assert!(
            SearchToken::parse("urgency:urgent")
                .expect("u")
                .matches(&sentry_n)
        );

        // 3. Natively enriched sources honor detailed filters even when `detailed_notifications == false`
        let closed_filter = PortableFilters {
            states: vec![StateFilter::Closed],
            ..PortableFilters::default()
        };
        assert!(!matches_detailed_filters(&sentry_n, &closed_filter, false));

        // 4. `effective_actor` fallback ensures sources with only `subject.user` match `UserTypeFilter::User`
        let mut linear_n = sample_notification("ENG", "Engineering", "Fix login", "alice", false);
        linear_n.forge = ForgeKind::Linear;
        linear_n.reason = NotificationReason::Assign;
        linear_n.subject.subject_type = SubjectType::Task;
        linear_n.subject.user = linear_n.subject.author.take();
        assert_eq!(UserTypeFilter::classify(&linear_n), UserTypeFilter::User);
        assert!(
            SearchToken::parse("author:alice")
                .expect("author")
                .matches(&linear_n)
        );
        assert!(InboxCategory::Tasks.matches(&linear_n));

        // 5. Facet counts populate authoritative categories, forges, source_categories, urgencies
        let facets = compute_facet_counts(&[feed_n, sentry_n, linear_n]);
        assert_eq!(facets.categories.get(&InboxCategory::Alerts), Some(&1));
        assert_eq!(facets.categories.get(&InboxCategory::Tasks), Some(&1));
        assert_eq!(facets.categories.get(&InboxCategory::Feeds), Some(&1));
        assert_eq!(facets.forges.get(&ForgeKind::Linear), Some(&1));
        assert_eq!(facets.urgencies.get(&Urgency::Urgent), Some(&1));
    }

    #[test]
    fn free_text_search_supports_quoted_multiword_tokens_and_non_github_identifiers() {
        let mut feed = sample_notification(
            "blog",
            "Release notes from forgecue",
            "ForgeCue 0.4.0 shipped",
            "maintainers",
            false,
        );
        feed.forge = ForgeKind::Feed;
        feed.repository.full_name = "Release notes from forgecue".to_string();

        assert!(matches_free_text(
            &feed,
            r#"repo:"Release notes from forgecue" "0.4.0 shipped""#
        ));
        assert!(!matches_free_text(
            &feed,
            r#"-repo:"Release notes from forgecue""#
        ));
        assert!(matches_free_text(&feed, r#"-repo:"Other feed""#));

        let mut gl_mr = sample_notification("org", "repo", "Update transport", "alice", false);
        gl_mr.forge = ForgeKind::GitLab;
        gl_mr.subject.subject_type = SubjectType::PullRequest;
        gl_mr.subject.number = Some(42);
        assert!(matches_free_text(&gl_mr, "!42"));

        let mut gerrit_cl = sample_notification("org", "repo", "Refactor sync", "bob", false);
        gerrit_cl.forge = ForgeKind::Gerrit;
        gerrit_cl.subject.subject_type = SubjectType::ChangeList;
        gerrit_cl.subject.number = Some(1756);
        assert!(matches_free_text(&gerrit_cl, r#""CL 1756""#));
    }

    #[test]
    fn custom_provider_urgency_search_uses_registered_provider_category() {
        let custom_kind = ForgeKind::custom("custom-rss").expect("custom kind");
        let desc =
            ProviderDescriptor::custom(custom_kind.clone(), "Custom RSS", SourceCategory::Feed);
        let mut providers = HashMap::new();
        providers.insert(custom_kind.clone(), desc);

        let mut n = sample_notification("news", "digest", "Weekly roundup", "editor", false);
        n.forge = custom_kind;
        n.reason = NotificationReason::Subscribed;
        n.subject.subject_type = SubjectType::Other;
        n.subject.urgency = None;

        // Without provider metadata, unknown custom kind defaults to GitForge -> Normal.
        assert_eq!(n.effective_urgency(), Urgency::Normal);
        assert_eq!(
            n.effective_urgency_with_providers(Some(&providers)),
            Urgency::Low
        );

        let low_tok = SearchToken::parse("urgency:low").expect("urgency:low");
        let normal_tok = SearchToken::parse("urgency:normal").expect("urgency:normal");
        assert!(low_tok.matches_with_providers(&n, Some(&providers)));
        assert!(!normal_tok.matches_with_providers(&n, Some(&providers)));

        let filters = FilterSet {
            search_query: Some("urgency:low".to_string()),
            urgencies: vec![Urgency::Low],
            ..FilterSet::default()
        };
        let matched = filter_notifications_with_providers(
            std::slice::from_ref(&n),
            &filters,
            true,
            false,
            Some(&providers),
        );
        assert_eq!(matched.len(), 1);

        let facets = compute_facet_counts_with_providers(&[n], Some(&providers));
        assert_eq!(facets.urgencies.get(&Urgency::Low), Some(&1));
        assert_eq!(facets.urgencies.get(&Urgency::Normal), None);
    }

    proptest! {
        #[test]
        fn filter_result_is_always_subset_and_idempotent(
            include_title in "[a-z]{1,4}",
            exclude_title in "[a-z]{1,4}",
            titles in prop::collection::vec("[a-z ]{1,16}", 0..25),
        ) {
            let items: Vec<Notification> = titles
                .iter()
                .enumerate()
                .map(|(i, t)| {
                    let mut n = sample_notification("org", "repo", t, "alice", i % 2 == 0);
                    n.id = i.to_string();
                    n
                })
                .collect();

            let filters = FilterSet {
                portable: PortableFilters {
                    include_search_tokens: vec![SearchToken::parse(&format!("title:{include_title}")).expect("valid")],
                    exclude_search_tokens: vec![SearchToken::parse(&format!("title:{exclude_title}")).expect("valid")],
                    ..PortableFilters::default()
                },
                ..FilterSet::default()
            };

            let once = filter_notifications(&items, &filters, true, true);
            let twice = filter_notifications(&once, &filters, true, true);
            prop_assert!(once.len() <= items.len());
            prop_assert_eq!(once, twice);
        }
    }
}
