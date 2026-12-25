//! Subcommand dispatchers backed strictly by the public `forgecue` Rust SDK.

mod accounts;
mod config;
mod notifications;

use std::process::ExitCode;

use forgecue::{CancellationToken, Engine, ForgeCueError};

use crate::cli::Commands;
use crate::output::{StatusOutput, print_json};

pub(crate) async fn dispatch(
    engine: &Engine,
    command: Commands,
    as_json: bool,
    non_interactive: bool,
    cancel: &CancellationToken,
) -> Result<ExitCode, ForgeCueError> {
    match command {
        Commands::Status => {
            let snap = engine.snapshot();
            let out = StatusOutput {
                status: snap.status,
                revision: snap.revision,
                is_online: snap.is_online,
                accounts: snap.accounts.len(),
                failed_accounts: snap.failed_account_count,
                total_notifications: snap.total_count,
                unread_notifications: snap.unread_count,
                badge_notifications: snap.badge_count,
                urgent_unread_notifications: snap.urgent_unread_count,
                config_valid: snap.config_status.valid,
                config_read_only: snap.config_status.read_only,
                config_path: snap.config_status.path,
            };
            if as_json {
                print_json(&out)?;
            } else {
                println!(
                    "Status: {:?} | Online: {} | Accounts: {} (failed: {}) | Unread: {}/{} (badge: {}, urgent: {}) | Config: {}",
                    out.status,
                    out.is_online,
                    out.accounts,
                    out.failed_accounts,
                    out.unread_notifications,
                    out.total_notifications,
                    out.badge_notifications,
                    out.urgent_unread_notifications,
                    out.config_path
                );
            }
            Ok(ExitCode::SUCCESS)
        }
        Commands::Accounts { action } => {
            accounts::handle(engine, action, as_json, non_interactive, cancel).await
        }
        Commands::Notifications { action } => {
            notifications::handle(engine, action, as_json, cancel).await
        }
        Commands::Config { action } => {
            config::handle(engine, action, as_json, non_interactive).await
        }
        Commands::Completions { .. } => Ok(ExitCode::SUCCESS),
    }
}
