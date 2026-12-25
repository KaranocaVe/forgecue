//! `forgecue notifications` subcommands.

use std::process::ExitCode;

use forgecue::{
    AccountId, CancellationToken, Engine, FilterSet, ForgeCueError, ForgeKind, GroupBy,
    Notification, NotificationQuery, PortableFilters, SearchToken, SourceCategory, Urgency,
    UrlResolveIntent, redact_hostname_for_display,
};

use crate::cli::NotificationsCmd;
use crate::output::print_json;

pub(super) async fn handle(
    engine: &Engine,
    action: NotificationsCmd,
    as_json: bool,
    cancel: &CancellationToken,
) -> Result<ExitCode, ForgeCueError> {
    match action {
        NotificationsCmd::List {
            search,
            include_tokens,
            exclude_tokens,
            account,
            forges,
            source_categories,
            urgencies,
            unread_only,
            category,
            ignore_config_filters,
            deduplicate_url,
            by_date,
            group_by,
            sort,
            limit,
        } => handle_list(
            engine,
            ListArgs {
                search,
                include_tokens,
                exclude_tokens,
                account,
                forges: forges.into_iter().map(Into::into).collect(),
                source_categories: source_categories.into_iter().map(Into::into).collect(),
                urgencies: urgencies.into_iter().map(Into::into).collect(),
                unread_only,
                category,
                ignore_config_filters,
                deduplicate_url,
                by_date,
                group_by: group_by.map(Into::into),
                sort,
                limit,
                as_json,
            },
        ),
        NotificationsCmd::Refresh { force, account } => {
            handle_refresh(engine, force, account, as_json, cancel).await
        }
        NotificationsCmd::Read {
            account,
            repo,
            all,
            ids,
        } => handle_bulk_mark(engine, account, repo, all, ids, false, as_json, cancel).await,
        NotificationsCmd::Done {
            account,
            repo,
            all,
            ids,
        } => handle_bulk_mark(engine, account, repo, all, ids, true, as_json, cancel).await,
        NotificationsCmd::Resolve { account, ids } => {
            let aid = resolve_target_account(engine, account)?;
            let report = engine
                .notifications()
                .resolve(&aid, &ids, Some(cancel))
                .await?;
            if as_json {
                print_json(&serde_json::json!({
                    "action": "resolve",
                    "succeeded": report.succeeded_ids,
                    "failed": report.failed,
                }))?;
            } else {
                println!(
                    "Resolved {} item(s) ({} failed)",
                    report.succeeded_ids.len(),
                    report.failed.len()
                );
            }
            Ok(if report.failed.is_empty() {
                ExitCode::SUCCESS
            } else {
                ExitCode::from(1)
            })
        }
        NotificationsCmd::Unsubscribe {
            account,
            notification_id,
        } => {
            let aid = resolve_target_account(engine, account)?;
            engine
                .notifications()
                .unsubscribe(&aid, &notification_id, Some(cancel))
                .await?;
            if as_json {
                print_json(&serde_json::json!({ "unsubscribed": notification_id }))?;
            } else {
                println!("Unsubscribed from notification {notification_id}");
            }
            Ok(ExitCode::SUCCESS)
        }
        NotificationsCmd::Url {
            account,
            notification_id,
            shareable,
        } => {
            let aid = resolve_target_account(engine, account)?;
            let intent = if shareable {
                UrlResolveIntent::Copy
            } else {
                UrlResolveIntent::Open
            };
            let url = engine
                .notifications()
                .resolve_url(&aid, &notification_id, intent, Some(cancel))
                .await?;
            if as_json {
                print_json(&serde_json::json!({ "url": url.as_str() }))?;
            } else {
                println!("{url}");
            }
            Ok(ExitCode::SUCCESS)
        }
        NotificationsCmd::Open {
            account,
            notification_id,
        } => {
            let aid = resolve_target_account(engine, account)?;
            let url = engine
                .notifications()
                .open(&aid, &notification_id, Some(cancel))
                .await?;
            if as_json {
                print_json(&serde_json::json!({ "opened": url.as_str() }))?;
            } else {
                println!("Opened {url}");
            }
            Ok(ExitCode::SUCCESS)
        }
        NotificationsCmd::Facets => {
            let facets = engine.notifications().facet_counts();
            print_json(&facets)?;
            Ok(ExitCode::SUCCESS)
        }
    }
}

struct ListArgs {
    search: Option<String>,
    include_tokens: Vec<String>,
    exclude_tokens: Vec<String>,
    account: Option<String>,
    forges: Vec<ForgeKind>,
    source_categories: Vec<SourceCategory>,
    urgencies: Vec<Urgency>,
    unread_only: bool,
    category: Option<crate::cli::CliCategory>,
    ignore_config_filters: bool,
    deduplicate_url: bool,
    by_date: bool,
    group_by: Option<GroupBy>,
    sort: crate::cli::CliSort,
    limit: Option<usize>,
    as_json: bool,
}

fn handle_list(engine: &Engine, args: ListArgs) -> Result<ExitCode, ForgeCueError> {
    let mut portable = if args.ignore_config_filters {
        PortableFilters::default()
    } else {
        engine.config().get().filters
    };
    for raw in args.include_tokens {
        portable
            .include_search_tokens
            .push(SearchToken::parse(&raw).map_err(ForgeCueError::validation)?);
    }
    for raw in args.exclude_tokens {
        portable
            .exclude_search_tokens
            .push(SearchToken::parse(&raw).map_err(ForgeCueError::validation)?);
    }
    let accounts = if let Some(a) = args.account {
        vec![AccountId::from_raw(a)]
    } else if args.ignore_config_filters {
        Vec::new()
    } else {
        engine.config().local_account_filters()
    };

    let effective_group_by = if let Some(g) = args.group_by {
        g
    } else if args.by_date {
        GroupBy::Date
    } else {
        GroupBy::Repository
    };

    let query = NotificationQuery {
        filters: FilterSet {
            portable,
            accounts,
            search_query: args.search,
            unread_only: args.unread_only.then_some(true),
            forges: args.forges,
            source_categories: args.source_categories,
            urgencies: args.urgencies,
            category: args.category.map(Into::into),
            ..FilterSet::default()
        },
        group_by: effective_group_by,
        sort_order: args.sort.into(),
        apply_account_filter: true,
        deduplicate_by_url: args.deduplicate_url,
        limit: args.limit,
        offset: 0,
    };

    if args.as_json {
        if args.group_by.is_some() {
            print_json(&engine.notifications().query_groups(&query))?;
        } else {
            print_json(&engine.notifications().query(&query))?;
        }
    } else if args.by_date && args.group_by.is_none() {
        let items = engine.notifications().query(&query);
        if items.is_empty() {
            println!("No matching notifications.");
        } else {
            for n in &items {
                print_notification_line(n, false);
            }
        }
    } else {
        let groups = engine.notifications().query_groups(&query);
        if groups.is_empty() {
            println!("No matching notifications.");
        } else {
            for (idx, g) in groups.iter().enumerate() {
                if idx > 0 {
                    println!();
                }
                if let Some(sub) = &g.subtitle {
                    println!(
                        "{} [{}] ({} / {} unread)",
                        g.title,
                        sub,
                        g.notifications.len(),
                        g.unread_count
                    );
                } else {
                    println!(
                        "{} ({} / {} unread)",
                        g.title,
                        g.notifications.len(),
                        g.unread_count
                    );
                }
                for n in &g.notifications {
                    print_notification_line(n, true);
                }
            }
        }
    }
    Ok(ExitCode::SUCCESS)
}

async fn handle_refresh(
    engine: &Engine,
    force: bool,
    account: Option<String>,
    as_json: bool,
    cancel: &CancellationToken,
) -> Result<ExitCode, ForgeCueError> {
    if let Some(raw) = account {
        let id = AccountId::from_raw(raw);
        engine
            .notifications()
            .refresh_account(&id, force, Some(cancel))
            .await?;
    } else {
        engine.notifications().refresh(force, Some(cancel)).await?;
    }
    let mut snap = engine.snapshot();
    if as_json {
        for acct in &mut snap.accounts {
            acct.hostname = redact_hostname_for_display(&acct.hostname);
        }
        for bucket in &mut snap.account_notifications {
            bucket.hostname = redact_hostname_for_display(&bucket.hostname);
        }
        print_json(&snap)?;
    } else {
        println!(
            "Synchronized {} account(s): {} unread / {} total",
            snap.accounts.len(),
            snap.unread_count,
            snap.total_count
        );
    }
    Ok(ExitCode::SUCCESS)
}

fn print_notification_line(n: &Notification, grouped: bool) {
    let marker = if n.unread { "*" } else { " " };
    let urgency_tag = match n.effective_urgency() {
        Urgency::Urgent => "[URGENT] ",
        Urgency::High => "[HIGH] ",
        _ => "",
    };
    let ident = n
        .subject
        .identifier(&n.forge)
        .map(|s| format!(" {s}"))
        .unwrap_or_default();
    if grouped {
        println!(
            "  {marker} {}[{}|{}] {}{} ({})",
            urgency_tag,
            n.forge.as_str(),
            n.id,
            n.subject.title,
            ident,
            n.reason.as_code()
        );
    } else {
        println!(
            "{marker} {}[{}|{}] {} | {}{} ({})",
            urgency_tag,
            n.forge.as_str(),
            n.id,
            n.repository.full_name,
            n.subject.title,
            ident,
            n.reason.as_code()
        );
    }
}

#[allow(clippy::too_many_arguments)]
async fn handle_bulk_mark(
    engine: &Engine,
    account: Option<String>,
    repo: Option<String>,
    all: bool,
    ids: Vec<String>,
    as_done: bool,
    as_json: bool,
    cancel: &CancellationToken,
) -> Result<ExitCode, ForgeCueError> {
    let report = if all {
        engine
            .notifications()
            .mark_all(as_done, Some(cancel))
            .await?
    } else if let Some(repo_name) = repo {
        let aid = resolve_target_account(engine, account)?;
        engine
            .notifications()
            .mark_repository(&aid, &repo_name, as_done, Some(cancel))
            .await?
    } else if !ids.is_empty() {
        let aid = resolve_target_account(engine, account)?;
        if as_done {
            engine
                .notifications()
                .mark_as_done(&aid, &ids, Some(cancel))
                .await?
        } else {
            engine
                .notifications()
                .mark_as_read(&aid, &ids, Some(cancel))
                .await?
        }
    } else {
        return Err(ForgeCueError::validation(
            "specify notification IDs, --repo <owner/repo>, or --all",
        ));
    };

    let verb = if as_done { "done" } else { "read" };
    if as_json {
        print_json(&serde_json::json!({
            "action": verb,
            "succeeded": report.succeeded_ids,
            "failed": report.failed,
        }))?;
    } else {
        println!(
            "Marked {} notification(s) as {verb} ({} failed)",
            report.succeeded_ids.len(),
            report.failed.len()
        );
    }

    Ok(if report.failed.is_empty() {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    })
}

fn resolve_target_account(
    engine: &Engine,
    explicit: Option<String>,
) -> Result<AccountId, ForgeCueError> {
    if let Some(raw) = explicit {
        return Ok(AccountId::from_raw(raw));
    }
    let accounts = engine.accounts().list();
    match accounts.as_slice() {
        [only] => Ok(only.id.clone()),
        [] => Err(ForgeCueError::not_found("no accounts enrolled")),
        _ => Err(ForgeCueError::validation(
            "multiple accounts enrolled; specify --account <account_id>",
        )),
    }
}
