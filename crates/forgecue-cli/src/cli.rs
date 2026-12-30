//! Command-line argument schema and typed `ValueEnum`s for the `forgecue` CLI.

use std::path::PathBuf;

use clap::{Parser, Subcommand, ValueEnum};
use clap_complete::Shell;
use forgecue::{ForgeKind, GroupBy, InboxCategory, SortOrder, SourceCategory, Urgency};

#[derive(Debug, Parser)]
#[command(
    name = "forgecue",
    version,
    about = "Cross-platform multi-source developer notification client powered by ForgeCue Core",
    propagate_version = true
)]
pub(crate) struct Cli {
    /// Emit machine-readable JSON to stdout (and structured JSON errors to stderr).
    #[arg(long, global = true)]
    pub json: bool,

    /// Never prompt interactively on stdin.
    #[arg(long, global = true)]
    pub non_interactive: bool,

    /// Enable verbose diagnostic logging on stderr (`-v` info, `-vv` debug).
    #[arg(short, long, action = clap::ArgAction::Count, global = true, conflicts_with = "quiet")]
    pub verbose: u8,

    /// Suppress non-fatal warnings on stderr.
    #[arg(short, long, global = true)]
    pub quiet: bool,

    /// Override configuration JSON file path.
    #[arg(long, global = true, env = "FORGECUE_CONFIG_PATH")]
    pub config_path: Option<PathBuf>,

    /// Override local SQLite database directory (does not override `config.json` path).
    #[arg(long, global = true, env = "FORGECUE_DATA_DIR")]
    pub data_dir: Option<PathBuf>,

    /// Use an ephemeral in-memory credential store (for headless/CI workflows).
    #[arg(long, global = true)]
    pub memory_credentials: bool,

    /// Print active configuration path and exit (Gitify CLI parity flag).
    #[arg(long = "config-path-print", hide = true)]
    pub config_path_print: bool,

    /// Print bundled JSON Schema for `config.json` and exit.
    #[arg(long = "config-schema")]
    pub config_schema_flag: bool,

    /// Strictly validate active `config.json` and exit with 0 (valid) or 1 (invalid).
    #[arg(long = "config-check")]
    pub config_check_flag: bool,

    #[command(subcommand)]
    pub command: Option<Commands>,
}

#[derive(Debug, Subcommand)]
pub(crate) enum Commands {
    /// Manage enrolled notification source accounts.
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

#[derive(Debug, Clone, Copy, ValueEnum)]
pub(crate) enum CliForge {
    #[value(name = "github", alias = "gh")]
    Github,
    #[value(name = "gitlab", alias = "gl")]
    Gitlab,
    #[value(name = "gitea", alias = "forgejo", alias = "codeberg")]
    Gitea,
    #[value(
        name = "bitbucket",
        alias = "bb",
        alias = "bitbucket-cloud",
        alias = "bitbucket_cloud"
    )]
    Bitbucket,
    #[value(
        name = "bitbucket-dc",
        alias = "bitbucket_dc",
        alias = "bbdc",
        alias = "bitbucket-server",
        alias = "bitbucket_server"
    )]
    BitbucketDc,
    Gitee,
    Gitcode,
    #[value(
        name = "huggingface",
        alias = "hf",
        alias = "hugging-face",
        alias = "hugging_face"
    )]
    Huggingface,
    Gerrit,
    Linear,
    Discourse,
    Sentry,
    Gotify,
    Ntfy,
    #[value(name = "feed", alias = "rss", alias = "atom", alias = "jsonfeed")]
    Feed,
}

impl From<CliForge> for ForgeKind {
    fn from(f: CliForge) -> Self {
        match f {
            CliForge::Github => Self::GitHub,
            CliForge::Gitlab => Self::GitLab,
            CliForge::Gitea => Self::Gitea,
            CliForge::Bitbucket => Self::Bitbucket,
            CliForge::BitbucketDc => Self::BitbucketDataCenter,
            CliForge::Gitee => Self::Gitee,
            CliForge::Gitcode => Self::GitCode,
            CliForge::Huggingface => Self::HuggingFace,
            CliForge::Gerrit => Self::Gerrit,
            CliForge::Linear => Self::Linear,
            CliForge::Discourse => Self::Discourse,
            CliForge::Sentry => Self::Sentry,
            CliForge::Gotify => Self::Gotify,
            CliForge::Ntfy => Self::Ntfy,
            CliForge::Feed => Self::Feed,
        }
    }
}

#[derive(Subcommand)]
pub(crate) enum AccountsCmd {
    /// List all supported notification source providers and their capabilities.
    Providers,
    /// List enrolled accounts.
    List,
    /// Enroll a new account via PAT, Basic Auth, GitHub CLI, or public (unauthenticated) access.
    Add {
        /// Source provider type.
        #[arg(long, value_enum)]
        forge: CliForge,
        /// Instance hostname, base URL, or feed/topic URL (defaults to cloud host where applicable).
        #[arg(long)]
        hostname: Option<String>,
        /// Access token / API key (prefer `--token-stdin` or `FORGECUE_TOKEN` env var to avoid shell history).
        #[arg(long, env = "FORGECUE_TOKEN", conflicts_with_all = ["token_stdin", "github_cli", "public"])]
        token: Option<String>,
        /// Read access token from standard input.
        #[arg(long, conflicts_with_all = ["token", "github_cli", "public"])]
        token_stdin: bool,
        /// Username/email (required for Bitbucket Cloud; optional for Gerrit, Discourse, Bitbucket DC, ntfy, Feed).
        #[arg(long, conflicts_with = "github_cli")]
        username: Option<String>,
        /// Enroll a public unauthenticated source (supported for Atom/RSS feeds and public ntfy topics).
        #[arg(long, conflicts_with_all = ["token", "token_stdin", "github_cli"])]
        public: bool,
        /// Authenticate via installed GitHub CLI (`gh`) instead of storing a PAT.
        #[arg(long)]
        github_cli: bool,
        /// Optional GitHub CLI login to pin when multiple `gh` accounts exist.
        #[arg(long, requires = "github_cli")]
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
    /// Inspect resolved capabilities and web URLs for an enrolled account.
    Capabilities { account_id: String },
    /// Inspect, update, or reset an account's badge & OS notification delivery policy.
    DeliveryPolicy {
        account_id: String,
        /// Include unread items from this account in global badge counts.
        #[arg(long)]
        include_in_badge: Option<bool>,
        /// Emit OS desktop notifications when new items arrive.
        #[arg(long)]
        notify_os: Option<bool>,
        /// Minimum urgency for OS notifications (`urgent`, `high`, `normal`, `low`, or `any` to clear).
        #[arg(long)]
        min_notify_urgency: Option<String>,
        /// Restore provider-specific default delivery policy.
        #[arg(long, conflicts_with_all = ["include_in_badge", "notify_os", "min_notify_urgency"])]
        reset: bool,
    },
    /// Discover logged-in GitHub CLI (`gh`) accounts for a hostname.
    DiscoverGh {
        #[arg(long, default_value = "github.com")]
        hostname: String,
    },
    /// Authenticate a GitHub account via OAuth Device Flow.
    LoginGithub {
        #[arg(long, default_value = "github.com")]
        hostname: String,
        /// OAuth App client ID.
        #[arg(long)]
        client_id: String,
        /// Request public-repo scopes only instead of full repo scopes.
        #[arg(long)]
        public_only: bool,
        /// Record account method as Custom OAuth App.
        #[arg(long)]
        custom_app: bool,
    },
}

impl std::fmt::Debug for AccountsCmd {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Providers => f.write_str("Providers"),
            Self::List => f.write_str("List"),
            Self::Add {
                forge,
                hostname,
                token,
                token_stdin,
                username,
                public,
                github_cli,
                cli_login,
            } => f
                .debug_struct("Add")
                .field("forge", forge)
                .field(
                    "hostname",
                    &hostname
                        .as_deref()
                        .map(forgecue::redact_hostname_for_display),
                )
                .field("token", &token.as_ref().map(|_| "[REDACTED]"))
                .field("token_stdin", token_stdin)
                .field("username", username)
                .field("public", public)
                .field("github_cli", github_cli)
                .field("cli_login", cli_login)
                .finish(),
            Self::Remove { account_id } => f
                .debug_struct("Remove")
                .field("account_id", account_id)
                .finish(),
            Self::SetPrimary { account_id } => f
                .debug_struct("SetPrimary")
                .field("account_id", account_id)
                .finish(),
            Self::Refresh { account_id } => f
                .debug_struct("Refresh")
                .field("account_id", account_id)
                .finish(),
            Self::Scopes { account_id } => f
                .debug_struct("Scopes")
                .field("account_id", account_id)
                .finish(),
            Self::Capabilities { account_id } => f
                .debug_struct("Capabilities")
                .field("account_id", account_id)
                .finish(),
            Self::DeliveryPolicy {
                account_id,
                include_in_badge,
                notify_os,
                min_notify_urgency,
                reset,
            } => f
                .debug_struct("DeliveryPolicy")
                .field("account_id", account_id)
                .field("include_in_badge", include_in_badge)
                .field("notify_os", notify_os)
                .field("min_notify_urgency", min_notify_urgency)
                .field("reset", reset)
                .finish(),
            Self::DiscoverGh { hostname } => f
                .debug_struct("DiscoverGh")
                .field("hostname", hostname)
                .finish(),
            Self::LoginGithub {
                hostname,
                client_id,
                public_only,
                custom_app,
            } => f
                .debug_struct("LoginGithub")
                .field("hostname", hostname)
                .field("client_id", client_id)
                .field("public_only", public_only)
                .field("custom_app", custom_app)
                .finish(),
        }
    }
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub(crate) enum CliSort {
    Stabilized,
    UpdatedDesc,
    UpdatedAsc,
    Repository,
    Urgency,
}

impl From<CliSort> for SortOrder {
    fn from(s: CliSort) -> Self {
        match s {
            CliSort::Stabilized => Self::Stabilized,
            CliSort::UpdatedDesc => Self::UpdatedDesc,
            CliSort::UpdatedAsc => Self::UpdatedAsc,
            CliSort::Repository => Self::RepositoryAlpha,
            CliSort::Urgency => Self::UrgencyThenUpdated,
        }
    }
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub(crate) enum CliGroupBy {
    #[value(name = "repository", alias = "container")]
    Repository,
    Date,
    Account,
    #[value(name = "source-category", alias = "domain")]
    SourceCategory,
    Urgency,
}

impl From<CliGroupBy> for GroupBy {
    fn from(g: CliGroupBy) -> Self {
        match g {
            CliGroupBy::Repository => Self::Repository,
            CliGroupBy::Date => Self::Date,
            CliGroupBy::Account => Self::Account,
            CliGroupBy::SourceCategory => Self::SourceCategory,
            CliGroupBy::Urgency => Self::Urgency,
        }
    }
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub(crate) enum CliSourceCategory {
    GitForge,
    CodeReview,
    IssueTracker,
    Community,
    Observability,
    PushRelay,
    Feed,
}

impl From<CliSourceCategory> for SourceCategory {
    fn from(c: CliSourceCategory) -> Self {
        match c {
            CliSourceCategory::GitForge => Self::GitForge,
            CliSourceCategory::CodeReview => Self::CodeReview,
            CliSourceCategory::IssueTracker => Self::IssueTracker,
            CliSourceCategory::Community => Self::Community,
            CliSourceCategory::Observability => Self::Observability,
            CliSourceCategory::PushRelay => Self::PushRelay,
            CliSourceCategory::Feed => Self::Feed,
        }
    }
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub(crate) enum CliUrgency {
    Urgent,
    High,
    Normal,
    Low,
}

impl From<CliUrgency> for Urgency {
    fn from(u: CliUrgency) -> Self {
        match u {
            CliUrgency::Urgent => Self::Urgent,
            CliUrgency::High => Self::High,
            CliUrgency::Normal => Self::Normal,
            CliUrgency::Low => Self::Low,
        }
    }
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub(crate) enum CliCategory {
    All,
    Unread,
    Reviews,
    Mentions,
    #[value(name = "alerts", alias = "checks")]
    Alerts,
    Tasks,
    Feeds,
}

impl From<CliCategory> for InboxCategory {
    fn from(c: CliCategory) -> Self {
        match c {
            CliCategory::All => Self::All,
            CliCategory::Unread => Self::Unread,
            CliCategory::Reviews => Self::Reviews,
            CliCategory::Mentions => Self::Mentions,
            CliCategory::Alerts => Self::Alerts,
            CliCategory::Tasks => Self::Tasks,
            CliCategory::Feeds => Self::Feeds,
        }
    }
}

#[derive(Debug, Subcommand)]
pub(crate) enum NotificationsCmd {
    /// List cached notifications with optional filters, search, and multi-source grouping.
    List {
        /// Free-text search query (or qualifier terms like `org:foo`, `source:sentry`, `urgency:high`).
        #[arg(long)]
        search: Option<String>,
        /// Include search tokens (`org:`, `repo:`, `title:`, `source:`, `urgency:`, `author:`, `commenter:`).
        #[arg(long = "include")]
        include_tokens: Vec<String>,
        /// Exclude search tokens.
        #[arg(long = "exclude")]
        exclude_tokens: Vec<String>,
        /// Restrict to a specific account ID.
        #[arg(long)]
        account: Option<String>,
        /// Filter by source provider (repeatable).
        #[arg(long = "forge", value_enum)]
        forges: Vec<CliForge>,
        /// Filter by functional source domain category (repeatable).
        #[arg(long = "source-category", value_enum)]
        source_categories: Vec<CliSourceCategory>,
        /// Filter by normalized urgency tier (repeatable).
        #[arg(long = "urgency", value_enum)]
        urgencies: Vec<CliUrgency>,
        /// Show only unread notifications.
        #[arg(long)]
        unread_only: bool,
        /// Filter by high-level inbox category (`all`, `unread`, `reviews`, `mentions`, `alerts`, `tasks`, `feeds`).
        #[arg(long, value_enum)]
        category: Option<CliCategory>,
        /// Ignore portable filters saved in `config.json` for this query.
        #[arg(long)]
        ignore_config_filters: bool,
        /// Collapse cross-source duplicate items sharing the same canonical URL.
        #[arg(long)]
        deduplicate_url: bool,
        /// List chronologically instead of grouping by container.
        #[arg(long, conflicts_with = "group_by")]
        by_date: bool,
        /// Grouping dimension (`repository`, `date`, `account`, `source-category`, `urgency`; emits grouped JSON when combined with `--json`).
        #[arg(long, value_enum)]
        group_by: Option<CliGroupBy>,
        /// Sort order.
        #[arg(long, value_enum, default_value_t = CliSort::UpdatedDesc)]
        sort: CliSort,
        /// Maximum number of items to return.
        #[arg(long)]
        limit: Option<usize>,
    },
    /// Synchronize notifications from all enrolled sources (or one account).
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
        #[arg(long, conflicts_with = "all")]
        account: Option<String>,
        #[arg(long, conflicts_with_all = ["all", "ids"])]
        repo: Option<String>,
        #[arg(long, conflicts_with_all = ["account", "repo", "ids"])]
        all: bool,
        ids: Vec<String>,
    },
    /// Mark notifications as done (non-destructive local dismiss or inbox archive; explicit for destructive relays).
    Done {
        #[arg(long, conflicts_with = "all")]
        account: Option<String>,
        #[arg(long, conflicts_with_all = ["all", "ids"])]
        repo: Option<String>,
        #[arg(long, conflicts_with_all = ["account", "repo", "ids"])]
        all: bool,
        ids: Vec<String>,
    },
    /// Explicitly resolve remote issues/alerts on supported providers (e.g., Sentry Resolve).
    Resolve {
        /// Account ID (optional when only one account is enrolled).
        #[arg(long)]
        account: Option<String>,
        /// One or more remote notification/issue IDs to resolve.
        #[arg(required = true)]
        ids: Vec<String>,
    },
    /// Unsubscribe from a notification thread.
    Unsubscribe {
        /// Account ID (optional when only one account is enrolled).
        #[arg(long)]
        account: Option<String>,
        notification_id: String,
    },
    /// Resolve and print a notification's web URL.
    Url {
        /// Account ID (optional when only one account is enrolled).
        #[arg(long)]
        account: Option<String>,
        notification_id: String,
        /// Produce a clean shareable link without tracking referrer parameters.
        #[arg(long)]
        shareable: bool,
    },
    /// Open a notification in the system browser and mark it read/done per settings.
    Open {
        /// Account ID (optional when only one account is enrolled).
        #[arg(long)]
        account: Option<String>,
        notification_id: String,
    },
    /// Show mutually exclusive filter facet counts.
    Facets,
}

#[derive(Debug, Subcommand)]
pub(crate) enum ConfigCmd {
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
    /// Inspect, set, or clear device-local account filter IDs.
    AccountFilters {
        /// Replace active device-local account filters with these account IDs (repeatable).
        #[arg(long = "account", conflicts_with = "clear")]
        accounts: Vec<String>,
        /// Clear all device-local account filters (include all enrolled accounts).
        #[arg(long)]
        clear: bool,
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
