//! JSON/human output formatting, exit-code mapping, and secure masked token input.

use std::io::{self, IsTerminal, Read, Write};
use std::process::ExitCode;

use forgecue::{ErrorKind, ForgeCueError, InboxStatus, SecretToken};
use serde::Serialize;

#[derive(Serialize)]
pub(crate) struct StatusOutput {
    pub status: InboxStatus,
    pub revision: u64,
    pub is_online: bool,
    pub accounts: usize,
    pub failed_accounts: usize,
    pub total_notifications: usize,
    pub unread_notifications: usize,
    pub badge_notifications: usize,
    pub urgent_unread_notifications: usize,
    pub config_valid: bool,
    pub config_read_only: bool,
    pub config_path: String,
}

#[derive(Serialize)]
struct CliErrorEnvelope<'a> {
    error: CliErrorBody<'a>,
}

#[derive(Serialize)]
struct CliErrorBody<'a> {
    kind: String,
    message: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    http_status: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    retry_after_secs: Option<u64>,
    sso_required: bool,
}

pub(crate) fn exit_code_for(err: &ForgeCueError) -> ExitCode {
    match err.kind {
        ErrorKind::Validation => ExitCode::from(2),
        ErrorKind::BadCredentials | ErrorKind::MissingScopes | ErrorKind::IpAllowlist => {
            ExitCode::from(3)
        }
        ErrorKind::ConfigInvalid | ErrorKind::ConfigReadOnly => ExitCode::from(4),
        ErrorKind::Cancelled => ExitCode::from(130),
        _ => ExitCode::from(1),
    }
}

pub(crate) fn print_json<T: Serialize>(value: &T) -> Result<(), ForgeCueError> {
    let s = serde_json::to_string_pretty(value)
        .map_err(|e| ForgeCueError::new(ErrorKind::Unknown, format!("JSON encode error: {e}")))?;
    println!("{s}");
    Ok(())
}

pub(crate) fn print_error(err: &ForgeCueError, as_json: bool) {
    if as_json {
        let envelope = CliErrorEnvelope {
            error: CliErrorBody {
                kind: err.kind.to_string(),
                message: &err.message,
                http_status: err.http_status,
                retry_after_secs: err.retry_after.map(|d| d.as_secs()),
                sso_required: err.sso_required,
            },
        };
        if let Ok(json) = serde_json::to_string_pretty(&envelope) {
            eprintln!("{json}");
            return;
        }
    }
    eprintln!("error [{}]: {}", err.kind, err.message);
}

/// Read an access token without blocking the Tokio runtime and without echoing secrets to the TTY.
pub(crate) async fn read_token_securely(
    token: Option<String>,
    token_stdin: bool,
    non_interactive: bool,
) -> Result<SecretToken, ForgeCueError> {
    if token_stdin {
        return tokio::task::spawn_blocking(|| {
            let mut buf = String::new();
            io::stdin().read_to_string(&mut buf).map_err(|e| {
                ForgeCueError::validation(format!("failed reading token from stdin: {e}"))
            })?;
            Ok(into_trimmed_secret(buf))
        })
        .await
        .map_err(|e| {
            ForgeCueError::new(ErrorKind::Unknown, format!("stdin read join error: {e}"))
        })?;
    }

    if let Some(tok) = token {
        return Ok(SecretToken::from(tok));
    }

    if non_interactive || !io::stdin().is_terminal() {
        return Err(ForgeCueError::validation(
            "provide --token, --token-stdin, or FORGECUE_TOKEN when stdin is not interactive",
        ));
    }

    tokio::task::spawn_blocking(prompt_hidden_token)
        .await
        .map_err(|e| ForgeCueError::new(ErrorKind::Unknown, format!("prompt join error: {e}")))?
}

fn prompt_hidden_token() -> Result<SecretToken, ForgeCueError> {
    eprint!("Enter access token: ");
    let _ = io::stderr().flush();

    #[cfg(unix)]
    let echo_guard = UnixNoEchoGuard::disable();

    let mut buf = String::new();
    let res = io::stdin()
        .read_line(&mut buf)
        .map_err(|e| ForgeCueError::validation(format!("failed reading token: {e}")));

    #[cfg(unix)]
    {
        drop(echo_guard);
        eprintln!();
    }

    res?;
    Ok(into_trimmed_secret(buf))
}

/// Trim surrounding ASCII/Unicode whitespace in-place before moving the backing buffer into
/// [`SecretToken`] so the original buffer is zeroized on drop without leaving an untracked copy.
fn into_trimmed_secret(mut buf: String) -> SecretToken {
    let end = buf.trim_end().len();
    buf.truncate(end);
    let start = buf.len() - buf.trim_start().len();
    if start > 0 {
        buf.drain(..start);
    }
    SecretToken::from(buf)
}

#[cfg(unix)]
struct UnixNoEchoGuard {
    disabled: bool,
}

#[cfg(unix)]
impl UnixNoEchoGuard {
    fn disable() -> Self {
        let disabled = std::process::Command::new("stty")
            .arg("-echo")
            .status()
            .is_ok_and(|s| s.success());
        Self { disabled }
    }
}

#[cfg(unix)]
impl Drop for UnixNoEchoGuard {
    fn drop(&mut self) {
        if self.disabled {
            let _ = std::process::Command::new("stty").arg("echo").status();
        }
    }
}
