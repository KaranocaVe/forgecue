//! Standalone ForgeCue CLI client built strictly on top of the public `forgecue` Rust SDK.

use std::io::{self, Read};
use std::path::PathBuf;
use std::process::ExitCode;

use clap::{CommandFactory, Parser, Subcommand, ValueEnum};
use clap_complete::Shell;
use forgecue::{
    AccountId, Engine, EngineConfig, ErrorKind, FilterSet, ForgeCueError, ForgeKind,
    GitHubCliIdentity, GroupBy, NotificationQuery, PortableFilters, SearchToken, SecretToken,
    SortOrder, auth::UrlResolveIntent,
};
use serde::Serialize;

#[derive(Debug, Parser)]
#[command(
    name = "forgecue",
    version,
    about = "Cross-platform Git forge notification client powered by ForgeCue Core",
    propagate_version = true
)]
struct Cli {
    /// Emit machine-readable JSON to stdout.
    #[arg(long, global = true)]
    json: bool,

    /// Never prompt interactively on stdin.
    #[arg(long, global = true)]
    non_interactive: bool,

    /// Override configuration JSON file path.
    #[arg(long, global = true, env = "FORGECUE_CONFIG_PATH")]
    config_path: Option<PathBuf>,

    /// Override local SQLite data directory.
    #[arg(long, global = true, env = "FORGECUE_DATA_DIR")]
    data_dir: Option<PathBuf>,

    /// Use an ephemeral in-memory credential store (for headless/CI workflows).
    #[arg(long, global = true)]
    memory_credentials: bool,

    /// Print active configuration path and exit (Gitify CLI parity flag).
    #[arg(long = "config-path-print", hide = true)]
    config_path_print: bool,

    /// Print bundled JSON Schema for `config.json` and exit.
    #[arg(long = "config-schema")]
    config_schema_flag: bool,

    /// Strictly validate active `config.json` and exit with 0 (valid) or 1 (invalid).
    #[arg(long = "config-check")]
    config_check_flag: bool,

    #[command(subcommand)]
    command: Option<Commands>,
}

#[derive(Debug, Subcommand)]
enum Commands {
    /// Manage enrolled Git forge accounts.
    Accounts {
        #[command(subcommand)]
        action: AccountsCmd,
    },
    /// Query, synchronize, and act on notifications.
    Notifications {
        #[command(subcommand)]
        action: NotificationsCmd,
    },
    /// Show engine health, account summaries, and unread counts.
    Status,
    /// Inspect, validate, import, or reset configuration.
    Config {
        #[command(subcommand)]
        action: ConfigCmd,
    },
    /// Generate shell completion scripts.
    Completions {
        #[arg(value_enum)]
        shell: Shell,
    },
}

#[derive(Debug, Subcommand)]
enum AccountsCmd {
    /// List enrolled accounts.
    List,
    /// Enroll a new account via PAT, Atlassian API Token, or GitHub CLI.
    Add {
        /// Forge type: github, gitlab, gitea, bitbucket.
        #[arg(long)]
        forge: String,
        /// Instance hostname or origin (defaults to cloud host for github/gitlab/bitbucket).
        #[arg(long)]
        hostname: Option<String>,
        /// Access token (prefer `--token-stdin` or `FORGECUE_TOKEN` env var to avoid shell history).
        #[arg(long, env = "FORGECUE_TOKEN")]
        token: Option<String>,
        /// Read access token from standard input.
        #[arg(long)]
        token_stdin: bool,
        /// Email/username for Bitbucket Cloud Atlassian API Token.
        #[arg(long)]
        username: Option<String>,
        /// Authenticate via installed GitHub CLI (`gh`) instead of storing a PAT.
        #[arg(long)]
        github_cli: bool,
        /// Optional GitHub CLI login to pin when multiple `gh` accounts exist.
        #[arg(long)]
        cli_login: Option<String>,
    },
    /// Remove an enrolled account and delete its stored credentials.
    Remove { account_id: String },
    /// Promote an account to primary (position 0).
    SetPrimary { account_id: String },
    /// Refresh profile, version, and scopes for an account (or all accounts if omitted).
    Refresh { account_id: Option<String> },
    /// Inspect OAuth/token scopes for an account.
    Scopes { account_id: String },
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum CliSort {
    Stabilized,
    UpdatedDesc,
    UpdatedAsc,
    Repository,
}

impl From<CliSort> for SortOrder {
    fn from(s: CliSort) -> Self {
        match s {
            CliSort::Stabilized => Self::Stabilized,
            CliSort::UpdatedDesc => Self::UpdatedDesc,
            CliSort::UpdatedAsc => Self::UpdatedAsc,
            CliSort::Repository => Self::RepositoryAlpha,
        }
    }
}

#[derive(Debug, Subcommand)]
enum NotificationsCmd {
    /// List cached notifications with optional filters and search.
    List {
        /// Free-text search query (or qualifier terms like `org:foo`).
        #[arg(long)]
        search: Option<String>,
        /// Include search tokens (`org:`, `repo:`, `title:`, `author:`, `commenter:`).
        #[arg(long = "include")]
        include_tokens: Vec<String>,
        /// Exclude search tokens.
        #[arg(long = "exclude")]
        exclude_tokens: Vec<String>,
        /// Restrict to a specific account ID.
        #[arg(long)]
        account: Option<String>,
        /// Show only unread notifications.
        #[arg(long)]
        unread_only: bool,
        /// Group by repository or date.
        #[arg(long)]
        by_date: bool,
        /// Sort order.
        #[arg(long, value_enum, default_value_t = CliSort::UpdatedDesc)]
        sort: CliSort,
        /// Maximum number of items to return.
        #[arg(long)]
        limit: Option<usize>,
    },
    /// Synchronize notifications from all enrolled forges (or one account).
    Refresh {
        /// Bypass conditional ETag/If-Modified-Since cache.
        #[arg(long)]
        force: bool,
        /// Optional single account ID to synchronize.
        #[arg(long)]
        account: Option<String>,
    },
    /// Mark notifications as read (`--all`, `--repo`, or explicit IDs).
    Read {
        #[arg(long)]
        account: Option<String>,
        #[arg(long)]
        repo: Option<String>,
        #[arg(long)]
        all: bool,
        ids: Vec<String>,
    },
    /// Mark notifications as done (falls back to read when forge lacks mark-as-done).
    Done {
        #[arg(long)]
        account: Option<String>,
        #[arg(long)]
        repo: Option<String>,
        #[arg(long)]
        all: bool,
        ids: Vec<String>,
    },
    /// Unsubscribe from a notification thread.
    Unsubscribe {
        #[arg(long)]
        account: String,
        notification_id: String,
    },
    /// Resolve and print a notification's web URL.
    Url {
        #[arg(long)]
        account: String,
        notification_id: String,
        /// Produce a clean shareable link without tracking referrer parameters.
        #[arg(long)]
        shareable: bool,
    },
    /// Open a notification in the system browser and mark it read/done per settings.
    Open {
        #[arg(long)]
        account: String,
        notification_id: String,
    },
    /// Show mutually exclusive filter facet counts.
    Facets,
}

#[derive(Debug, Subcommand)]
enum ConfigCmd {
    /// Print active configuration as JSON.
    Show,
    /// Print active `config.json` absolute path.
    Path,
    /// Print Draft JSON Schema for `config.json`.
    Schema,
    /// Strictly validate `config.json` (rejects unknown keys).
    Check,
    /// Import non-sensitive settings and filters from a Gitify `config.json`.
    ImportGitify {
        /// Path to Gitify's `config.json` (defaults to OS standard Gitify path).
        path: Option<PathBuf>,
    },
    /// Reset settings to defaults while preserving language and filters.
    ResetSettings,
    /// Reset `config.json` completely (keeps enrolled accounts).
    ResetFile,
    /// Full reset: remove all accounts, credentials, local DB, and reset writable config.
    FullReset {
        #[arg(long)]
        yes: bool,
    },
}

#[derive(Serialize)]
struct StatusOutput {
    status: forgecue::InboxStatus,
    revision: u64,
    is_online: bool,
    accounts: usize,
    total_notifications: usize,
    unread_notifications: usize,
    config_valid: bool,
    config_read_only: bool,
    config_path: String,
}

fn exit_code_for(err: &ForgeCueError) -> ExitCode {
    match err.kind {
        ErrorKind::Validation => ExitCode::from(2),
        ErrorKind::BadCredentials | ErrorKind::MissingScopes => ExitCode::from(3),
        ErrorKind::ConfigInvalid | ErrorKind::ConfigReadOnly => ExitCode::from(4),
        _ => ExitCode::from(1),
    }
}

#[tokio::main]
async fn main() -> ExitCode {
    let filter = tracing_subscriber::EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("warn"));
    let _ = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(io::stderr)
        .try_init();

    let cli = Cli::parse();

    match run(cli).await {
        Ok(code) => code,
        Err(err) => {
            eprintln!("error [{}]: {}", err.kind, err.message);
            exit_code_for(&err)
        }
    }
}

async fn run(cli: Cli) -> Result<ExitCode, ForgeCueError> {
    if let Some(Commands::Completions { shell }) = &cli.command {
        let mut cmd = Cli::command();
        clap_complete::generate(*shell, &mut cmd, "forgecue", &mut io::stdout());
        return Ok(ExitCode::SUCCESS);
    }

    if cli.config_schema_flag {
        let schema = forgecue::ForgeCueConfig::json_schema();
        println!(
            "{}",
            serde_json::to_string_pretty(&schema)
                .map_err(|e| ForgeCueError::new(ErrorKind::Unknown, e.to_string()))?
        );
        return Ok(ExitCode::SUCCESS);
    }

    let mut cfg = EngineConfig {
        storage_dir: cli.data_dir.clone(),
        config_path: cli.config_path.clone(),
        database_path: None,
        in_memory_storage: false,
        in_memory_credentials: cli.memory_credentials,
        enable_background_scheduler: false,
        ..EngineConfig::default()
    };
    if let Some(dir) = &cli.data_dir {
        cfg.database_path = Some(dir.join("forgecue.sqlite"));
    }

    let engine = Engine::builder().config(cfg).build()?;

    if cli.config_path_print {
        println!("{}", engine.config().path().display());
        return Ok(ExitCode::SUCCESS);
    }

    if cli.config_check_flag {
        let report = engine.config().check_strict();
        println!(
            "{}",
            serde_json::to_string_pretty(&report)
                .map_err(|e| ForgeCueError::new(ErrorKind::Unknown, e.to_string()))?
        );
        return Ok(if report.valid {
            ExitCode::SUCCESS
        } else {
            ExitCode::from(1)
        });
    }

    let Some(command) = cli.command else {
        let mut cmd = Cli::command();
        let _ = cmd.print_help();
        println!();
        return Ok(ExitCode::SUCCESS);
    };

    engine.start().await?;
    let result = dispatch(&engine, command, cli.json, cli.non_interactive).await;
    let _ = engine.shutdown().await;
    result
}

async fn dispatch(
    engine: &Engine,
    command: Commands,
    as_json: bool,
    non_interactive: bool,
) -> Result<ExitCode, ForgeCueError> {
    match command {
        Commands::Status => {
            let snap = engine.snapshot();
            let out = StatusOutput {
                status: snap.status,
                revision: snap.revision,
                is_online: snap.is_online,
                accounts: snap.accounts.len(),
                total_notifications: snap.total_count,
                unread_notifications: snap.unread_count,
                config_valid: snap.config_status.valid,
                config_read_only: snap.config_status.read_only,
                config_path: snap.config_status.path,
            };
            if as_json {
                print_json(&out)?;
            } else {
                println!(
                    "Status: {:?} | Online: {} | Accounts: {} | Unread: {}/{} | Config: {}",
                    out.status,
                    out.is_online,
                    out.accounts,
                    out.unread_notifications,
                    out.total_notifications,
                    out.config_path
                );
            }
            Ok(ExitCode::SUCCESS)
        }
        Commands::Accounts { action } => {
            handle_accounts(engine, action, as_json, non_interactive).await
        }
        Commands::Notifications { action } => handle_notifications(engine, action, as_json).await,
        Commands::Config { action } => {
            handle_config(engine, action, as_json, non_interactive).await
        }
        Commands::Completions { .. } => Ok(ExitCode::SUCCESS),
    }
}

async fn handle_accounts(
    engine: &Engine,
    action: AccountsCmd,
    as_json: bool,
    non_interactive: bool,
) -> Result<ExitCode, ForgeCueError> {
    match action {
        AccountsCmd::List => {
            let accounts = engine.accounts().list();
            if as_json {
                print_json(&accounts)?;
            } else if accounts.is_empty() {
                println!("No accounts enrolled. Use `forgecue accounts add` to enroll one.");
            } else {
                for acct in accounts {
                    let primary = if acct.position == 0 { "*" } else { " " };
                    println!(
                        "{primary} {} | {} ({}) | @{} | {}",
                        acct.id,
                        acct.forge.display_name(),
                        acct.hostname,
                        acct.user.login,
                        acct.method.compact_label()
                    );
                }
            }
            Ok(ExitCode::SUCCESS)
        }
        AccountsCmd::Add {
            forge,
            hostname,
            token,
            token_stdin,
            username,
            github_cli,
            cli_login,
        } => {
            let forge_kind: ForgeKind = forge.parse().map_err(ForgeCueError::validation)?;
            let host = hostname
                .or_else(|| forge_kind.default_hostname().map(ToString::to_string))
                .ok_or_else(|| {
                    ForgeCueError::validation(format!(
                        "--hostname is required for {}",
                        forge_kind.display_name()
                    ))
                })?;

            let acct = if github_cli {
                if forge_kind != ForgeKind::GitHub {
                    return Err(ForgeCueError::validation(
                        "--github-cli is only supported for GitHub accounts",
                    ));
                }
                let identity = cli_login.map(|login| GitHubCliIdentity::Account { login });
                engine
                    .accounts()
                    .add_github_cli(&host, identity, None)
                    .await?
            } else {
                let secret = if token_stdin {
                    let mut buf = String::new();
                    io::stdin().read_to_string(&mut buf).map_err(|e| {
                        ForgeCueError::validation(format!("failed reading token from stdin: {e}"))
                    })?;
                    SecretToken::from(buf.trim().to_string())
                } else if let Some(tok) = token {
                    SecretToken::from(tok)
                } else if non_interactive {
                    return Err(ForgeCueError::validation(
                        "provide --token, --token-stdin, or FORGECUE_TOKEN in non-interactive mode",
                    ));
                } else {
                    eprint!("Enter access token: ");
                    let mut buf = String::new();
                    io::stdin().read_line(&mut buf).map_err(|e| {
                        ForgeCueError::validation(format!("failed reading token: {e}"))
                    })?;
                    SecretToken::from(buf.trim().to_string())
                };
                engine
                    .accounts()
                    .add_personal_access_token(forge_kind, &host, secret, username, None)
                    .await?
            };

            if as_json {
                print_json(&acct)?;
            } else {
                println!(
                    "Enrolled {} account @{} ({}) [id: {}]",
                    acct.forge.display_name(),
                    acct.user.login,
                    acct.platform,
                    acct.id
                );
            }
            Ok(ExitCode::SUCCESS)
        }
        AccountsCmd::Remove { account_id } => {
            let id = AccountId::from_raw(account_id);
            let removed = engine.accounts().remove(&id).await?;
            if !removed {
                return Err(ForgeCueError::not_found(format!(
                    "account '{id}' not found"
                )));
            }
            if as_json {
                print_json(&serde_json::json!({ "removed": id.as_str() }))?;
            } else {
                println!("Removed account {id}");
            }
            Ok(ExitCode::SUCCESS)
        }
        AccountsCmd::SetPrimary { account_id } => {
            let id = AccountId::from_raw(account_id);
            engine.accounts().set_primary(&id).await?;
            if as_json {
                print_json(&serde_json::json!({ "primary": id.as_str() }))?;
            } else {
                println!("Set primary account to {id}");
            }
            Ok(ExitCode::SUCCESS)
        }
        AccountsCmd::Refresh { account_id } => {
            let ids: Vec<AccountId> = if let Some(raw) = account_id {
                vec![AccountId::from_raw(raw)]
            } else {
                engine.accounts().list().into_iter().map(|a| a.id).collect()
            };
            let mut refreshed = Vec::new();
            for id in ids {
                refreshed.push(engine.accounts().refresh_metadata(&id, None).await?);
            }
            if as_json {
                print_json(&refreshed)?;
            } else {
                println!("Refreshed {} account(s)", refreshed.len());
            }
            Ok(ExitCode::SUCCESS)
        }
        AccountsCmd::Scopes { account_id } => {
            let id = AccountId::from_raw(account_id);
            let acct = engine
                .accounts()
                .get(&id)
                .ok_or_else(|| ForgeCueError::not_found(format!("account '{id}' not found")))?;
            let status = acct.scope_status();
            if as_json {
                print_json(&status)?;
            } else {
                println!(
                    "Account {} | Required OK: {} | Recommended OK: {} | Granted: {:?}",
                    acct.id, status.has_required, status.has_recommended, status.granted
                );
            }
            Ok(ExitCode::SUCCESS)
        }
    }
}

async fn handle_notifications(
    engine: &Engine,
    action: NotificationsCmd,
    as_json: bool,
) -> Result<ExitCode, ForgeCueError> {
    match action {
        NotificationsCmd::List {
            search,
            include_tokens,
            exclude_tokens,
            account,
            unread_only,
            by_date,
            sort,
            limit,
        } => {
            let mut portable = PortableFilters::default();
            for raw in include_tokens {
                portable
                    .include_search_tokens
                    .push(SearchToken::parse(&raw).map_err(ForgeCueError::validation)?);
            }
            for raw in exclude_tokens {
                portable
                    .exclude_search_tokens
                    .push(SearchToken::parse(&raw).map_err(ForgeCueError::validation)?);
            }
            let accounts = account
                .map(|a| vec![AccountId::from_raw(a)])
                .unwrap_or_default();

            let query = NotificationQuery {
                filters: FilterSet {
                    portable,
                    accounts,
                    search_query: search,
                    unread_only: unread_only.then_some(true),
                },
                group_by: if by_date {
                    GroupBy::Date
                } else {
                    GroupBy::Repository
                },
                sort_order: sort.into(),
                apply_account_filter: true,
                limit,
                offset: 0,
            };

            let items = engine.notifications().query(&query);
            if as_json {
                print_json(&items)?;
            } else if items.is_empty() {
                println!("No matching notifications.");
            } else {
                for n in items {
                    let marker = if n.unread { "*" } else { " " };
                    let ident = n
                        .subject
                        .identifier(n.forge)
                        .map(|s| format!(" {s}"))
                        .unwrap_or_default();
                    println!(
                        "{marker} [{}] {} | {}{} ({})",
                        n.id,
                        n.repository.full_name,
                        n.subject.title,
                        ident,
                        n.reason.as_code()
                    );
                }
            }
            Ok(ExitCode::SUCCESS)
        }
        NotificationsCmd::Refresh { force, account } => {
            if let Some(raw) = account {
                let id = AccountId::from_raw(raw);
                engine
                    .notifications()
                    .refresh_account(&id, force, None)
                    .await?;
            } else {
                engine.notifications().refresh(force, None).await?;
            }
            let snap = engine.snapshot();
            if as_json {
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
        NotificationsCmd::Read {
            account,
            repo,
            all,
            ids,
        } => handle_bulk_mark(engine, account, repo, all, ids, false, as_json).await,
        NotificationsCmd::Done {
            account,
            repo,
            all,
            ids,
        } => handle_bulk_mark(engine, account, repo, all, ids, true, as_json).await,
        NotificationsCmd::Unsubscribe {
            account,
            notification_id,
        } => {
            let aid = AccountId::from_raw(account);
            engine
                .notifications()
                .unsubscribe(&aid, &notification_id, None)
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
            let aid = AccountId::from_raw(account);
            let intent = if shareable {
                UrlResolveIntent::Copy
            } else {
                UrlResolveIntent::Open
            };
            let url = engine
                .notifications()
                .resolve_url(&aid, &notification_id, intent, None)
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
            let aid = AccountId::from_raw(account);
            let url = engine
                .notifications()
                .open(&aid, &notification_id, None)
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

async fn handle_bulk_mark(
    engine: &Engine,
    account: Option<String>,
    repo: Option<String>,
    all: bool,
    ids: Vec<String>,
    as_done: bool,
    as_json: bool,
) -> Result<ExitCode, ForgeCueError> {
    let report = if all {
        engine.notifications().mark_all(as_done, None).await?
    } else if let Some(repo_name) = repo {
        let aid = resolve_target_account(engine, account)?;
        engine
            .notifications()
            .mark_repository(&aid, &repo_name, as_done, None)
            .await?
    } else if !ids.is_empty() {
        let aid = resolve_target_account(engine, account)?;
        if as_done {
            engine
                .notifications()
                .mark_as_done(&aid, &ids, None)
                .await?
        } else {
            engine
                .notifications()
                .mark_as_read(&aid, &ids, None)
                .await?
        }
    } else {
        return Err(ForgeCueError::validation(
            "specify notification IDs, --repo <owner/repo>, or --all",
        ));
    };

    if as_json {
        print_json(&serde_json::json!({
            "succeeded": report.succeeded_ids,
            "failed": report.failed,
        }))?;
    } else {
        let verb = if as_done { "done" } else { "read" };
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

async fn handle_config(
    engine: &Engine,
    action: ConfigCmd,
    as_json: bool,
    non_interactive: bool,
) -> Result<ExitCode, ForgeCueError> {
    match action {
        ConfigCmd::Show => {
            print_json(&engine.config().get())?;
            Ok(ExitCode::SUCCESS)
        }
        ConfigCmd::Path => {
            println!("{}", engine.config().path().display());
            Ok(ExitCode::SUCCESS)
        }
        ConfigCmd::Schema => {
            print_json(&engine.config().schema_json())?;
            Ok(ExitCode::SUCCESS)
        }
        ConfigCmd::Check => {
            let report = engine.config().check_strict();
            print_json(&report)?;
            Ok(if report.valid {
                ExitCode::SUCCESS
            } else {
                ExitCode::from(1)
            })
        }
        ConfigCmd::ImportGitify { path } => {
            let src = path
                .or_else(forgecue::EnginePaths::default_gitify_config_path)
                .ok_or_else(|| {
                    ForgeCueError::validation("could not locate Gitify config.json; pass a path")
                })?;
            let (cfg, warnings) = engine.config().import_gitify(&src)?;
            if as_json {
                print_json(&serde_json::json!({
                    "imported": true,
                    "warnings": warnings,
                    "config": cfg,
                }))?;
            } else {
                println!("Imported Gitify configuration from {}", src.display());
                for w in warnings {
                    eprintln!("warning: {w}");
                }
            }
            Ok(ExitCode::SUCCESS)
        }
        ConfigCmd::ResetSettings => {
            let cfg = engine.config().reset_settings()?;
            if as_json {
                print_json(&cfg)?;
            } else {
                println!("Settings reset to defaults (language and filters preserved).");
            }
            Ok(ExitCode::SUCCESS)
        }
        ConfigCmd::ResetFile => {
            let cfg = engine.config().reset_file()?;
            if as_json {
                print_json(&cfg)?;
            } else {
                println!("Configuration file reset to defaults.");
            }
            Ok(ExitCode::SUCCESS)
        }
        ConfigCmd::FullReset { yes } => {
            if !yes && non_interactive {
                return Err(ForgeCueError::validation(
                    "pass --yes to confirm full reset in non-interactive mode",
                ));
            }
            if !yes {
                return Err(ForgeCueError::validation(
                    "full reset signs out all accounts and wipes local data; re-run with --yes",
                ));
            }
            engine.config().full_reset().await?;
            if as_json {
                print_json(&serde_json::json!({ "reset": "full" }))?;
            } else {
                println!("Completed full ForgeCue reset.");
            }
            Ok(ExitCode::SUCCESS)
        }
    }
}

fn print_json<T: Serialize>(value: &T) -> Result<(), ForgeCueError> {
    let s = serde_json::to_string_pretty(value)
        .map_err(|e| ForgeCueError::new(ErrorKind::Unknown, format!("JSON encode error: {e}")))?;
    println!("{s}");
    Ok(())
}
