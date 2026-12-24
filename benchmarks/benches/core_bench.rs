//! Criterion microbenchmarks measuring ForgeCue Core performance across small, medium,
//! and large multi-account / multi-forge notification workloads and SQLite persistence.

use chrono::{Duration, Utc};
use criterion::{BenchmarkId, Criterion, criterion_group, criterion_main};
use forgecue_core::Storage;
use forgecue_models::{
    Account, AccountId, AuthMethod, AuthenticatedUser, FilterSet, ForgeKind, Notification,
    NotificationReason, NotificationUser, PlatformKind, PortableFilters, Repository,
    RepositoryOwner, ReviewRequestType, SearchToken, SortOrder, Subject, SubjectState, SubjectType,
    UserType, UserTypeFilter, compute_facet_counts, deduplicate_notifications,
    filter_notifications, group_by_repository, sort_notifications,
};
use url::Url;

fn generate_workload(count: usize, account_count: usize) -> Vec<Notification> {
    let base_time = Utc::now();
    let forges = ForgeKind::ALL;
    let reasons = [
        NotificationReason::ReviewRequested,
        NotificationReason::Mention,
        NotificationReason::Assign,
        NotificationReason::Comment,
        NotificationReason::CiActivity,
        NotificationReason::Subscribed,
    ];
    let states = [
        SubjectState::Open,
        SubjectState::Closed,
        SubjectState::Merged,
        SubjectState::Draft,
    ];
    let repo_url = Url::parse("https://github.com/org/repo").unwrap_or_else(|_| unreachable!());

    (0..count)
        .map(|i| {
            let acct_idx = i % account_count.max(1);
            let forge = forges[acct_idx % forges.len()];
            let repo_idx = i % 25;
            let org = format!("org-{}", acct_idx % 4);
            let repo = format!("service-{repo_idx}");
            let is_bot = i % 5 == 0;

            let mut subject = Subject::base(
                format!("Improve notification sync latency in module {i}"),
                if i % 3 == 0 {
                    SubjectType::PullRequest
                } else {
                    SubjectType::Issue
                },
                None,
                None,
            );
            subject.number = Some(i as u64 + 1);
            subject.state = Some(states[i % states.len()]);
            subject.author = Some(NotificationUser {
                login: if is_bot {
                    "dependabot[bot]".to_string()
                } else {
                    format!("dev-{}", i % 20)
                },
                name: None,
                avatar_url: None,
                html_url: None,
                user_type: if is_bot {
                    UserType::Bot
                } else {
                    UserType::User
                },
            });
            if i % 4 == 0 {
                subject.review_requested = vec![ReviewRequestType::Direct];
            }
            subject.enriched = true;

            Notification {
                id: format!("thread-{i}"),
                account_id: AccountId::from_raw(format!("{forge}:host:{acct_idx}:pat")),
                forge,
                unread: i % 10 != 0,
                updated_at: base_time - Duration::seconds(i64::try_from(i).unwrap_or(0) * 17),
                reason: reasons[i % reasons.len()],
                subject,
                repository: Repository {
                    name: repo.clone(),
                    full_name: format!("{org}/{repo}"),
                    html_url: repo_url.clone(),
                    owner: RepositoryOwner {
                        login: org,
                        avatar_url: None,
                        user_type: UserType::Organization,
                    },
                },
                order: i as u64,
                forge_metadata: None,
            }
        })
        .collect()
}

fn bench_filter_sort_group(c: &mut Criterion) {
    let mut group = c.benchmark_group("query_pipeline");

    let filters = FilterSet {
        portable: PortableFilters {
            include_search_tokens: vec![
                SearchToken::parse("org:org-0").unwrap_or_else(|_| unreachable!()),
                SearchToken::parse("org:org-1").unwrap_or_else(|_| unreachable!()),
            ],
            exclude_search_tokens: vec![
                SearchToken::parse("author:dependabot[bot]").unwrap_or_else(|_| unreachable!()),
            ],
            user_types: vec![UserTypeFilter::User],
            reasons: vec![
                NotificationReason::ReviewRequested,
                NotificationReason::Mention,
                NotificationReason::Comment,
            ],
            ..PortableFilters::default()
        },
        search_query: Some("sync latency".to_string()),
        ..FilterSet::default()
    };

    for size in [25usize, 250, 1_000, 5_000] {
        let items = generate_workload(size, 4);

        group.bench_with_input(
            BenchmarkId::new("filter_and_search", size),
            &items,
            |b, data| {
                b.iter(|| {
                    std::hint::black_box(filter_notifications(data, &filters, true, true));
                });
            },
        );

        group.bench_with_input(
            BenchmarkId::new("group_by_repo", size),
            &items,
            |b, data| {
                b.iter(|| {
                    std::hint::black_box(group_by_repository(data));
                });
            },
        );

        group.bench_with_input(
            BenchmarkId::new("sort_updated_desc", size),
            &items,
            |b, data| {
                b.iter(|| {
                    let mut cloned = data.clone();
                    sort_notifications(&mut cloned, SortOrder::UpdatedDesc);
                    std::hint::black_box(cloned);
                });
            },
        );

        group.bench_with_input(BenchmarkId::new("facet_counts", size), &items, |b, data| {
            b.iter(|| {
                std::hint::black_box(compute_facet_counts(data));
            });
        });

        group.bench_with_input(BenchmarkId::new("deduplicate", size), &items, |b, data| {
            b.iter(|| {
                std::hint::black_box(deduplicate_notifications(data.clone()));
            });
        });
    }

    group.finish();
}

fn bench_sqlite_persistence(c: &mut Criterion) {
    let mut group = c.benchmark_group("sqlite_persistence");

    for size in [50usize, 500] {
        let storage = Storage::open_in_memory().unwrap_or_else(|_| unreachable!());
        let acct = Account {
            id: AccountId::from_raw("github:host:0:pat"),
            forge: ForgeKind::GitHub,
            method: AuthMethod::PersonalAccessToken,
            platform: PlatformKind::GitHubCloud,
            hostname: "github.com".to_string(),
            version: Some("latest".to_string()),
            client_id: None,
            username: None,
            cli_identity: None,
            user: AuthenticatedUser {
                id: "0".to_string(),
                login: "bench".to_string(),
                name: None,
                avatar_url: None,
            },
            scopes: vec!["notifications".to_string()],
            credential_generation: 1,
            position: 0,
            created_at: Utc::now(),
            last_refreshed_at: None,
        };
        let _ = storage.upsert_account(&acct);
        let items = generate_workload(size, 1);

        group.bench_with_input(
            BenchmarkId::new("replace_notifications", size),
            &items,
            |b, data| {
                b.iter(|| {
                    let _ = storage.replace_account_notifications(&acct.id, data);
                });
            },
        );

        let _ = storage.replace_account_notifications(&acct.id, &items);
        group.bench_function(BenchmarkId::new("load_notifications", size), |b| {
            b.iter(|| {
                let loaded = storage.load_account_notifications(&acct.id);
                std::hint::black_box(loaded)
            });
        });
    }

    group.finish();
}

criterion_group!(benches, bench_filter_sort_group, bench_sqlite_persistence);
criterion_main!(benches);
