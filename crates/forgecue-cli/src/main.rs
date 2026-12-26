//! Standalone ForgeCue CLI client built strictly on top of the public `forgecue` Rust SDK.

#![forbid(unsafe_code)]

mod cli;
mod commands;
mod output;

use std::io;
use std::process::ExitCode;

use clap::{CommandFactory, Parser};
use forgecue::{CancellationToken, Engine, EngineConfig, ErrorKind, ForgeCueError};

use cli::{AccountsCmd, Cli, Commands, ConfigCmd};
use output::{exit_code_for, print_error, print_json};

#[tokio::main]
async fn main() -> ExitCode {
    let cli = Cli::parse();

    let default_level = if cli.quiet {
        "error"
    } else {
        match cli.verbose {
            0 => "warn",
            1 => "info",
            _ => "debug",
        }
    };
    let filter = tracing_subscriber::EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new(default_level));
    let _ = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(io::stderr)
        .try_init();

    let as_json = cli.json;
    match run(cli).await {
        Ok(code) => code,
        Err(err) => {
            print_error(&err, as_json);
            exit_code_for(&err)
        }
    }
}

fn uses_in_memory_storage(cli: &Cli) -> bool {
    cli.config_path_print
        || cli.config_check_flag
        || matches!(
            &cli.command,
            Some(
                Commands::Config {
                    action: ConfigCmd::Show
                        | ConfigCmd::Path
                        | ConfigCmd::Schema
                        | ConfigCmd::Check
                } | Commands::Accounts {
                    action: AccountsCmd::Providers
                }
            )
        )
}

async fn run(cli: Cli) -> Result<ExitCode, ForgeCueError> {
    if let Some(Commands::Completions { shell }) = &cli.command {
        let mut cmd = Cli::command();
        clap_complete::generate(*shell, &mut cmd, "forgecue", &mut io::stdout());
        return Ok(ExitCode::SUCCESS);
    }

    if cli.config_schema_flag {
        let schema = forgecue::ForgeCueConfig::json_schema();
        print_json(&schema)?;
        return Ok(ExitCode::SUCCESS);
    }

    // Print help without creating/touching SQLite or config files when no command/flag is passed
    if cli.command.is_none() && !cli.config_path_print && !cli.config_check_flag {
        let mut cmd = Cli::command();
        let _ = cmd.print_help();
        println!();
        return Ok(ExitCode::SUCCESS);
    }

    let in_memory_storage = uses_in_memory_storage(&cli);
    // `--data-dir` overrides only the SQLite database location, preserving default `config.json`
    // unless `--config-path` is also explicitly specified.
    let mut cfg = EngineConfig::new()
        .with_in_memory_storage(in_memory_storage)
        .with_in_memory_config(false)
        .with_in_memory_credentials(cli.memory_credentials)
        .with_background_scheduler(false);
    if let Some(config_path) = cli.config_path.clone() {
        cfg = cfg.with_config_path(config_path);
    }
    if !in_memory_storage && let Some(data_dir) = &cli.data_dir {
        cfg = cfg.with_database_path(data_dir.join("forgecue.sqlite"));
    }

    let engine = Engine::builder().config(cfg).build()?;

    if cli.config_path_print {
        let p = engine.config().path().display().to_string();
        if cli.json {
            print_json(&serde_json::json!({ "path": p }))?;
        } else {
            println!("{p}");
        }
        return Ok(ExitCode::SUCCESS);
    }

    if cli.config_check_flag {
        let report = engine.config().check_strict();
        print_json(&report)?;
        return Ok(if report.valid {
            ExitCode::SUCCESS
        } else {
            ExitCode::from(1)
        });
    }

    let Some(command) = cli.command else {
        return Ok(ExitCode::SUCCESS);
    };

    // Bridge SIGINT (Ctrl-C) into cooperative Core cancellation
    let cancel = CancellationToken::new();
    let cancel_sig = cancel.clone();
    let sig_handle = tokio::spawn(async move {
        if tokio::signal::ctrl_c().await.is_ok() {
            cancel_sig.cancel();
        }
    });

    engine.start().await?;
    let result = commands::dispatch(&engine, command, cli.json, cli.non_interactive, &cancel).await;
    sig_handle.abort();
    let _ = engine.shutdown().await;
    result.map_err(|e| {
        if cancel.is_cancelled() && e.kind != ErrorKind::Cancelled {
            ForgeCueError::cancelled()
        } else {
            e
        }
    })
}
