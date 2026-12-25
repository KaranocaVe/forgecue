//! Criterion microbenchmarks measuring ForgeCue Core performance across small, medium,
//! and large multi-account / multi-forge notification workloads, state reconciliation,
//! and both in-memory and on-disk WAL SQLite persistence.
#![allow(clippy::expect_used)]

use chrono::{Duration, Utc};
use criterion::{BatchSize, BenchmarkId, Criterion, Throughput, criterion_group, criterion_main};
use forgecue_core::{DEFAULT_EVENT_CHANNEL_CAPACITY, StateStore, Storage};
use forgecue_models::{
    Account, AccountId, AccountNotifications, AuthMethod, AuthenticatedUser, ConfigStatus,
    FilterSet, ForgeCueConfig, ForgeKind, GroupBy, Notification, NotificationReason,
    NotificationUser, PlatformKind, PortableFilters, Repository, RepositoryOwner,
    ReviewRequestType, SearchToken, SortOrder, Subject, SubjectState, SubjectType, UserType,
    UserTypeFilter, compute_facet_counts, deduplicate_notifications, filter_notifications,
    group_by_repository, sort_notifications, stabilize_order,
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
    let repo_url = Url::parse("https://github.com/org/repo").expect("static url");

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
                    kind: forgecue_models::ContainerKind::Repository,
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

    for size in [25usize, 250, 1_000, 5_000] {
        group.throughput(Throughput::Elements(size as u64));
        let items = generate_workload(size, 4);
        let items_with_dups = generate_workload_with_duplicates(size, 4);

        group.bench_with_input(
            BenchmarkId::new("filter_and_search", size),
            &items,
            |b, data| {
                b.iter(|| std::hint::black_box(filter_notifications(data, &filters, true, true)));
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
                        vec![AccountNotifications {
                            account_id: AccountId::from_raw("github:host:0:pat"),
                            forge: ForgeKind::GitHub,
                            hostname: "github.com".to_string(),
                            account_login: "bench".to_string(),
                            notifications: data.clone(),
                            error: None,
                            sso_required: false,
                            transport_failure: false,
                            synced_at: Some(Utc::now()),
                        }]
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
            ConfigStatus {
                path: String::new(),
                valid: true,
                read_only: false,
                newer_schema: false,
                error: None,
            },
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
                    || AccountNotifications {
                        account_id: acct.id.clone(),
                        forge: ForgeKind::GitHub,
                        hostname: "github.com".to_string(),
                        account_login: "bench".to_string(),
                        notifications: data.clone(),
                        error: None,
                        sso_required: false,
                        transport_failure: false,
                        synced_at: Some(Utc::now()),
                    },
                    |bucket| {
                        let out = store.commit_account_sync(acct.credential_generation, 0, bucket);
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
