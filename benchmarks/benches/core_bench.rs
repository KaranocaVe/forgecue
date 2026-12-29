//! Criterion microbenchmarks measuring ForgeCue Core performance across small, medium,
//! and large multi-account / multi-forge notification workloads, state reconciliation,
//! and both in-memory and on-disk WAL SQLite persistence.
#![allow(clippy::expect_used)]

use chrono::{Duration, Utc};
use criterion::{BatchSize, BenchmarkId, Criterion, Throughput, criterion_group, criterion_main};
use forgecue_core::{DEFAULT_EVENT_CHANNEL_CAPACITY, StateStore, Storage};
use forgecue_models::{
    Account, AccountId, AccountNotifications, AuthMethod, AuthenticatedUser, ConfigStatus,
    ContainerKind, FilterSet, ForgeCueConfig, ForgeKind, GroupBy, InboxCategory, Notification,
    NotificationReason, NotificationUser, PlatformKind, PortableFilters, Repository,
    RepositoryOwner, ReviewRequestType, SearchToken, SortOrder, Subject, SubjectState, SubjectType,
    Urgency, UserType, UserTypeFilter, compute_facet_counts, deduplicate_by_canonical_url,
    deduplicate_notifications, filter_notifications, group_by_repository, group_notifications,
    sort_notifications, stabilize_order,
};
use tempfile::TempDir;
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
    let subject_types = [
        SubjectType::PullRequest,
        SubjectType::Issue,
        SubjectType::Alert,
        SubjectType::Task,
        SubjectType::ChangeList,
        SubjectType::FeedEntry,
        SubjectType::Message,
    ];
    let container_kinds = [
        ContainerKind::Repository,
        ContainerKind::Project,
        ContainerKind::Team,
        ContainerKind::Forum,
        ContainerKind::Application,
        ContainerKind::Topic,
        ContainerKind::Feed,
    ];
    let urgencies = [
        Urgency::Low,
        Urgency::Normal,
        Urgency::High,
        Urgency::Urgent,
    ];
    let repo_url = Url::parse("https://github.com/org/repo").expect("static url");

    (0..count)
        .map(|i| {
            let acct_idx = i % account_count.max(1);
            let forge = forges[acct_idx % forges.len()].clone();
            let repo_idx = i % 25;
            let org = format!("org-{}", acct_idx % 4);
            let repo = format!("service-{repo_idx}");
            let is_bot = i % 5 == 0;

            let mut subject = Subject::base(
                format!("Improve notification sync latency in module {i}"),
                subject_types[i % subject_types.len()],
                Some(
                    Url::parse(&format!(
                        "https://api.example.com/{org}/{repo}/items/{}",
                        i % 500
                    ))
                    .expect("static api url"),
                ),
                None,
            );
            // Populate realistic external HTML URLs with tracking params and intentional
            // cross-source canonical duplicates (~25% overlap) so `deduplicate_canonical_url`
            // benchmarks URL normalization, tracking-param stripping, and richness ranking.
            let canonical_item_id = if i % 4 == 0 { i / 4 } else { i };
            let html_url_str = match i % 4 {
                0 => format!(
                    "https://EXAMPLE.COM/{org}/{repo}/items/{canonical_item_id}/?utm_source=rss&utm_medium=feed#top"
                ),
                1 => format!(
                    "https://example.com/{org}/{repo}/items/{canonical_item_id}?utm_campaign=digest"
                ),
                2 => format!(
                    "https://example.com/{org}/{repo}/items/{canonical_item_id}/?ref=notifications"
                ),
                _ => format!("https://example.com/{org}/{repo}/items/{canonical_item_id}"),
            };
            subject.html_url = Some(Url::parse(&html_url_str).expect("static html url"));
            subject.number = Some(i as u64 + 1);
            subject.state = Some(states[i % states.len()]);
            subject.urgency = Some(urgencies[i % urgencies.len()]);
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
                    kind: container_kinds[i % container_kinds.len()],
                },
                order: i as u64,
                forge_metadata: None,
            }
        })
        .collect()
}

fn generate_workload_with_duplicates(count: usize, account_count: usize) -> Vec<Notification> {
    let mut items = generate_workload(count, account_count);
    // Inject ~20% realistic duplicate thread IDs with newer timestamps
    let dup_count = count / 5;
    for i in 0..dup_count {
        let mut dup = items[i].clone();
        dup.updated_at += Duration::seconds(30);
        items.push(dup);
    }
    items
}

fn sample_account() -> Account {
    Account {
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
        delivery_policy: None,
    }
}

fn bench_filter_sort_group(c: &mut Criterion) {
    let mut group = c.benchmark_group("query_pipeline");

    let filters = FilterSet {
        portable: PortableFilters {
            include_search_tokens: vec![
                SearchToken::parse("org:org-0").expect("valid token"),
                SearchToken::parse("org:org-1").expect("valid token"),
            ],
            exclude_search_tokens: vec![
                SearchToken::parse("author:dependabot[bot]").expect("valid token"),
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

    let alerts_filters = FilterSet {
        category: Some(InboxCategory::Alerts),
        ..FilterSet::default()
    };

    for size in [25usize, 250, 1_000, 5_000] {
        group.throughput(Throughput::Elements(size as u64));
        let items = generate_workload(size, ForgeKind::ALL.len());
        let items_with_dups = generate_workload_with_duplicates(size, ForgeKind::ALL.len());

        group.bench_with_input(
            BenchmarkId::new("filter_and_search", size),
            &items,
            |b, data| {
                b.iter(|| std::hint::black_box(filter_notifications(data, &filters, true, true)));
            },
        );

        group.bench_with_input(
            BenchmarkId::new("filter_alerts_category", size),
            &items,
            |b, data| {
                b.iter(|| {
                    std::hint::black_box(filter_notifications(data, &alerts_filters, true, true))
                });
            },
        );

        group.bench_with_input(
            BenchmarkId::new("group_by_repo", size),
            &items,
            |b, data| {
                b.iter(|| std::hint::black_box(group_by_repository(data)));
            },
        );

        group.bench_with_input(
            BenchmarkId::new("group_by_source_category", size),
            &items,
            |b, data| {
                b.iter(|| std::hint::black_box(group_notifications(data, GroupBy::SourceCategory)));
            },
        );

        group.bench_with_input(
            BenchmarkId::new("group_by_urgency", size),
            &items,
            |b, data| {
                b.iter(|| std::hint::black_box(group_notifications(data, GroupBy::Urgency)));
            },
        );

        group.bench_with_input(
            BenchmarkId::new("sort_urgency_desc", size),
            &items,
            |b, data| {
                b.iter_batched(
                    || data.clone(),
                    |mut cloned| {
                        sort_notifications(&mut cloned, SortOrder::UrgencyThenUpdated);
                        std::hint::black_box(cloned)
                    },
                    BatchSize::SmallInput,
                );
            },
        );

        group.bench_with_input(
            BenchmarkId::new("deduplicate_canonical_url", size),
            &items,
            |b, data| {
                b.iter_batched(
                    || data.clone(),
                    |cloned| std::hint::black_box(deduplicate_by_canonical_url(cloned)),
                    BatchSize::SmallInput,
                );
            },
        );

        group.bench_with_input(
            BenchmarkId::new("sort_updated_desc", size),
            &items,
            |b, data| {
                b.iter_batched(
                    || data.clone(),
                    |mut cloned| {
                        sort_notifications(&mut cloned, SortOrder::UpdatedDesc);
                        std::hint::black_box(cloned)
                    },
                    BatchSize::SmallInput,
                );
            },
        );

        group.bench_with_input(
            BenchmarkId::new("sort_repository_alpha", size),
            &items,
            |b, data| {
                b.iter_batched(
                    || data.clone(),
                    |mut cloned| {
                        sort_notifications(&mut cloned, SortOrder::RepositoryAlpha);
                        std::hint::black_box(cloned)
                    },
                    BatchSize::SmallInput,
                );
            },
        );

        group.bench_with_input(BenchmarkId::new("facet_counts", size), &items, |b, data| {
            b.iter(|| std::hint::black_box(compute_facet_counts(data)));
        });

        group.bench_with_input(
            BenchmarkId::new("deduplicate_20pct_dups", size),
            &items_with_dups,
            |b, data| {
                b.iter_batched(
                    || data.clone(),
                    |cloned| std::hint::black_box(deduplicate_notifications(cloned)),
                    BatchSize::SmallInput,
                );
            },
        );

        let single_acct_items = generate_workload(size, 1);
        group.bench_with_input(
            BenchmarkId::new("stabilize_order_repo", size),
            &single_acct_items,
            |b, data| {
                b.iter_batched(
                    || {
                        vec![
                            AccountNotifications::new(
                                AccountId::from_raw("github:host:0:pat"),
                                ForgeKind::GitHub,
                                "github.com",
                                "bench",
                            )
                            .with_notifications(data.clone())
                            .with_synced_at(Some(Utc::now())),
                        ]
                    },
                    |mut buckets| {
                        stabilize_order(&mut buckets, GroupBy::Repository);
                        std::hint::black_box(buckets)
                    },
                    BatchSize::SmallInput,
                );
            },
        );
    }

    group.finish();
}

fn bench_state_reconciliation(c: &mut Criterion) {
    let mut group = c.benchmark_group("state_reconciliation");
    for size in [100usize, 1_000] {
        group.throughput(Throughput::Elements(size as u64));
        let acct = sample_account();
        let store = StateStore::new(
            ForgeCueConfig::default(),
            ConfigStatus::ok(String::new()),
            vec![acct.clone()],
            vec![],
            vec![],
            DEFAULT_EVENT_CHANNEL_CAPACITY,
        );
        let items = generate_workload(size, 1);

        group.bench_with_input(
            BenchmarkId::new("commit_account_sync", size),
            &items,
            |b, data| {
                b.iter_batched(
                    || {
                        AccountNotifications::new(
                            acct.id.clone(),
                            ForgeKind::GitHub,
                            "github.com",
                            "bench",
                        )
                        .with_notifications(data.clone())
                        .with_synced_at(Some(Utc::now()))
                    },
                    |bucket| {
                        let out =
                            store.commit_account_sync(acct.credential_generation, 0, 0, bucket);
                        assert!(out.is_some());
                        std::hint::black_box(out)
                    },
                    BatchSize::SmallInput,
                );
            },
        );
    }
    group.finish();
}

fn bench_sqlite_persistence(c: &mut Criterion) {
    let mut group = c.benchmark_group("sqlite_persistence");
    let acct = sample_account();

    for size in [50usize, 500] {
        group.throughput(Throughput::Elements(size as u64));
        let items = generate_workload(size, 1);

        // 1. In-memory SQLite
        let mem = Storage::open_in_memory().expect("in-memory sqlite");
        mem.upsert_account(&acct).expect("upsert");

        group.bench_with_input(
            BenchmarkId::new("memory_replace", size),
            &items,
            |b, data| {
                b.iter(|| {
                    mem.replace_account_notifications(&acct.id, data)
                        .expect("replace");
                });
            },
        );

        mem.replace_account_notifications(&acct.id, &items)
            .expect("seed");
        group.bench_function(BenchmarkId::new("memory_load", size), |b| {
            b.iter(|| {
                let loaded = mem.load_account_notifications(&acct.id).expect("load");
                assert_eq!(loaded.len(), size);
                std::hint::black_box(loaded)
            });
        });

        // 2. Real on-disk SQLite WAL
        let dir = TempDir::new().expect("tempdir");
        let disk = Storage::open(dir.path().join("bench.sqlite")).expect("disk sqlite");
        disk.upsert_account(&acct).expect("upsert");

        group.bench_with_input(
            BenchmarkId::new("wal_disk_replace", size),
            &items,
            |b, data| {
                b.iter(|| {
                    disk.replace_account_notifications(&acct.id, data)
                        .expect("replace");
                });
            },
        );

        disk.replace_account_notifications(&acct.id, &items)
            .expect("seed");
        group.bench_function(BenchmarkId::new("wal_disk_load", size), |b| {
            b.iter(|| {
                let loaded = disk.load_account_notifications(&acct.id).expect("load");
                assert_eq!(loaded.len(), size);
                std::hint::black_box(loaded)
            });
        });
    }

    group.finish();
}

criterion_group!(
    benches,
    bench_filter_sort_group,
    bench_state_reconciliation,
    bench_sqlite_persistence
);
criterion_main!(benches);
