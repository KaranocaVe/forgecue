//! `forgecue config` subcommands.

use std::process::ExitCode;

use forgecue::{AccountId, Engine, EnginePaths, ForgeCueError};

use crate::cli::ConfigCmd;
use crate::output::print_json;

pub(super) async fn handle(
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
            let p = engine.config().path().display().to_string();
            if as_json {
                print_json(&serde_json::json!({ "path": p }))?;
            } else {
                println!("{p}");
            }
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
                .or_else(EnginePaths::default_gitify_config_path)
                .ok_or_else(|| {
                    ForgeCueError::validation("could not locate Gitify config.json; pass a path")
                })?;
            let (cfg, warnings) = engine.config().import_gitify(&src).await?;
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
        ConfigCmd::AccountFilters { accounts, clear } => {
            let filters = if clear {
                engine
                    .config()
                    .set_local_account_filters(Vec::new())
                    .await?;
                Vec::new()
            } else if !accounts.is_empty() {
                let ids: Vec<AccountId> = accounts.into_iter().map(AccountId::from_raw).collect();
                engine
                    .config()
                    .set_local_account_filters(ids.clone())
                    .await?;
                ids
            } else {
                engine.config().local_account_filters()
            };
            if as_json {
                print_json(&filters)?;
            } else if filters.is_empty() {
                println!("No device-local account filters active (all accounts included).");
            } else {
                for id in filters {
                    println!("{id}");
                }
            }
            Ok(ExitCode::SUCCESS)
        }
        ConfigCmd::ResetSettings => {
            let cfg = engine.config().reset_settings().await?;
            if as_json {
                print_json(&cfg)?;
            } else {
                println!("Settings reset to defaults (language and filters preserved).");
            }
            Ok(ExitCode::SUCCESS)
        }
        ConfigCmd::ResetFile => {
            let cfg = engine.config().reset_file().await?;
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
