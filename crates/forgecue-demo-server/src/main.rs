//! Standalone CLI entrypoint for `forgecue-demo-server`.
//!
//! Binds `127.0.0.1:<port>`, emits a single JSON ready line on stdout and flushes immediately:
//! ```json
//! {"base_url":"http://127.0.0.1:54321","port":54321,"profile":"unified"}
//! ```
//! Then serves requests until stdin reaches EOF (parent process closes pipe or exits — ensuring
//! zero orphan processes across Linux, macOS, and Windows) or Ctrl+C / SIGTERM is received.

#![forbid(unsafe_code)]

use std::io::{self, Read, Write};
use std::process::ExitCode;

use forgecue_demo_server::{DemoMockServer, DemoProfile};
use serde::Serialize;
use tokio::sync::oneshot;

#[derive(Debug)]
struct CliConfig {
    profile: DemoProfile,
    port: u16,
    watch_stdin_eof: bool,
}

#[derive(Serialize)]
struct ReadyHandshake<'a> {
    base_url: &'a str,
    port: u16,
    profile: &'a str,
}

fn usage() -> &'static str {
    "Usage: forgecue-demo-server [OPTIONS]\n\
     \n\
     Options:\n\
       --profile <unified|gnome|kde|windows>  Fixture profile (default: unified)\n\
       --port <PORT>                          Loopback TCP port, 0 for ephemeral (default: 0)\n\
       --no-stdin-eof                         Do not exit when stdin reaches EOF\n\
       -h, --help                             Print help and exit\n\
       -V, --version                          Print version and exit\n"
}

enum ParseAction {
    Run(CliConfig),
    ExitOk,
}

fn parse_args<I>(args: I) -> Result<ParseAction, String>
where
    I: IntoIterator<Item = String>,
{
    let mut profile = DemoProfile::Unified;
    let mut port = 0u16;
    let mut watch_stdin_eof = true;

    let mut iter = args.into_iter();
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "-h" | "--help" => {
                print!("{}", usage());
                return Ok(ParseAction::ExitOk);
            }
            "-V" | "--version" => {
                println!("forgecue-demo-server {}", env!("CARGO_PKG_VERSION"));
                return Ok(ParseAction::ExitOk);
            }
            "--no-stdin-eof" => {
                watch_stdin_eof = false;
            }
            "--profile" => {
                let raw = iter
                    .next()
                    .ok_or_else(|| "missing value for --profile".to_string())?;
                profile = raw.parse::<DemoProfile>().map_err(|e| e.to_string())?;
            }
            "--port" => {
                let raw = iter
                    .next()
                    .ok_or_else(|| "missing value for --port".to_string())?;
                port = raw
                    .parse::<u16>()
                    .map_err(|_| format!("invalid --port value '{raw}'; expected 0..=65535"))?;
            }
            other => {
                if let Some(raw) = other.strip_prefix("--profile=") {
                    profile = raw.parse::<DemoProfile>().map_err(|e| e.to_string())?;
                } else if let Some(raw) = other.strip_prefix("--port=") {
                    port = raw
                        .parse::<u16>()
                        .map_err(|_| format!("invalid --port value '{raw}'; expected 0..=65535"))?;
                } else {
                    return Err(format!("unexpected argument '{other}'\n\n{}", usage()));
                }
            }
        }
    }

    Ok(ParseAction::Run(CliConfig {
        profile,
        port,
        watch_stdin_eof,
    }))
}

/// Spawn a detached OS thread monitoring stdin for EOF without blocking Tokio runtime teardown.
fn spawn_stdin_eof_watcher() -> oneshot::Receiver<()> {
    let (tx, rx) = oneshot::channel();
    let _ = std::thread::Builder::new()
        .name("demo-stdin-eof".to_string())
        .spawn(move || {
            let mut stdin = io::stdin().lock();
            let mut sink = [0u8; 256];
            loop {
                match stdin.read(&mut sink) {
                    Ok(0) | Err(_) => break,
                    Ok(_) => {}
                }
            }
            let _ = tx.send(());
        });
    rx
}

async fn wait_for_termination(stdin_eof: Option<oneshot::Receiver<()>>) {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };

    #[cfg(unix)]
    let sigterm = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut sig) => {
                let _ = sig.recv().await;
            }
            Err(_) => std::future::pending::<()>().await,
        }
    };

    #[cfg(not(unix))]
    let sigterm = std::future::pending::<()>();

    let stdin_done = async {
        match stdin_eof {
            Some(rx) => {
                let _ = rx.await;
            }
            None => std::future::pending::<()>().await,
        }
    };

    tokio::select! {
        () = ctrl_c => {}
        () = sigterm => {}
        () = stdin_done => {}
    }
}

#[tokio::main]
async fn main() -> ExitCode {
    let config = match parse_args(std::env::args().skip(1)) {
        Ok(ParseAction::Run(cfg)) => cfg,
        Ok(ParseAction::ExitOk) => return ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("error: {err}");
            return ExitCode::from(2);
        }
    };

    let handle = match DemoMockServer::start_on_port(config.profile, config.port).await {
        Ok(h) => h,
        Err(err) => {
            eprintln!("error: failed to bind 127.0.0.1:{}: {err}", config.port);
            return ExitCode::FAILURE;
        }
    };

    let handshake = ReadyHandshake {
        base_url: handle.base_url(),
        port: handle.port(),
        profile: handle.profile().as_str(),
    };
    let line = match serde_json::to_string(&handshake) {
        Ok(s) => s,
        Err(err) => {
            eprintln!("error: failed to serialize ready handshake: {err}");
            handle.shutdown().await;
            return ExitCode::FAILURE;
        }
    };

    let mut stdout = io::stdout().lock();
    if writeln!(stdout, "{line}").is_err() || stdout.flush().is_err() {
        handle.shutdown().await;
        return ExitCode::FAILURE;
    }
    drop(stdout);

    let stdin_eof = config.watch_stdin_eof.then(spawn_stdin_eof_watcher);
    wait_for_termination(stdin_eof).await;
    handle.shutdown().await;
    ExitCode::SUCCESS
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_args_supports_space_and_equals_forms() {
        let Ok(ParseAction::Run(cfg)) = parse_args(vec![
            "--profile".to_string(),
            "windows".to_string(),
            "--port=18080".to_string(),
            "--no-stdin-eof".to_string(),
        ]) else {
            panic!("expected Run config");
        };
        assert_eq!(cfg.profile, DemoProfile::Windows);
        assert_eq!(cfg.port, 18080);
        assert!(!cfg.watch_stdin_eof);

        let Ok(ParseAction::Run(default_cfg)) = parse_args(Vec::<String>::new()) else {
            panic!("expected default Run config");
        };
        assert_eq!(default_cfg.profile, DemoProfile::Unified);
        assert_eq!(default_cfg.port, 0);
        assert!(default_cfg.watch_stdin_eof);

        assert!(parse_args(vec!["--port=99999".to_string()]).is_err());
        assert!(parse_args(vec!["--unknown".to_string()]).is_err());
    }
}
