//! Native GitHub CLI (`gh`) authentication integration.
//!
//! Matches Gitify v8.4.0 security & UX guarantees:
//! - Appends standard Homebrew / `~/.local/bin` paths on Unix (ignoring empty `$HOME`)
//! - Disables interactive prompts and update nags (`GH_PROMPT_DISABLED=1`, `GH_NO_UPDATE_NOTIFIER=1`)
//! - 10s execution timeout & cooperative cancellation
//! - Distinguishes stored `gh` accounts vs host-scoped environment variables (`GH_TOKEN`, etc.)
//! - Fails closed when `Environment` identity is selected and host-appropriate env vars are absent
//! - Never persists resolved tokens to disk

use std::collections::HashMap;
#[cfg(feature = "github-cli")]
use std::time::Duration;

use forgecue_models::{CoreError, ErrorKind, GitHubCliIdentity};
use secrecy::SecretString;
use serde::{Deserialize, Serialize};
#[cfg(feature = "github-cli")]
use tokio::process::Command;
use tokio_util::sync::CancellationToken;

use super::auth::validate_github_hostname;

#[cfg(feature = "github-cli")]
const GH_CLI_TIMEOUT: Duration = Duration::from_secs(10);
const CLOUD_ENV_TOKEN_VARS: [&str; 2] = ["GH_TOKEN", "GITHUB_TOKEN"];
const ENTERPRISE_ENV_TOKEN_VARS: [&str; 2] = ["GH_ENTERPRISE_TOKEN", "GITHUB_ENTERPRISE_TOKEN"];
const ALL_ENV_TOKEN_VARS: [&str; 4] = [
    "GH_TOKEN",
    "GITHUB_TOKEN",
    "GH_ENTERPRISE_TOKEN",
    "GITHUB_ENTERPRISE_TOKEN",
];

/// Discovered `gh` CLI account entry returned by `list_gh_cli_accounts`.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiscoveredGhCliAccount {
    pub identity: GitHubCliIdentity,
    pub active: bool,
    pub token_source: Option<String>,
}

/// Validate a GitHub CLI hostname before passing to `gh`.
pub fn is_valid_cli_hostname(hostname: &str) -> bool {
    hostname.trim().len() <= 253 && validate_github_hostname(hostname).is_ok()
}

/// Validate a GitHub CLI login (`[a-z0-9][a-z0-9_-]{0,38}`, including EMU `_shortcode`).
pub fn is_valid_cli_login(login: &str) -> bool {
    let trimmed = login.trim();
    !trimmed.is_empty()
        && trimmed.len() <= 39
        && trimmed
            .bytes()
            .next()
            .is_some_and(|b| b.is_ascii_alphanumeric())
        && trimmed
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// Check whether the host-appropriate GitHub CLI environment token variable is set.
pub fn has_host_env_token(hostname: &str) -> bool {
    let vars: &[&str] = if hostname.trim().eq_ignore_ascii_case("github.com") {
        &CLOUD_ENV_TOKEN_VARS
    } else {
        &ENTERPRISE_ENV_TOKEN_VARS
    };
    vars.iter()
        .any(|k| std::env::var_os(k).is_some_and(|v| !v.is_empty()))
}

#[derive(Debug, Deserialize)]
struct GhAuthStatusJson {
    #[serde(default)]
    hosts: HashMap<String, Vec<GhHostAccount>>,
}

#[derive(Debug, Deserialize)]
struct GhHostAccount {
    #[serde(default)]
    state: String,
    #[serde(default)]
    active: bool,
    #[serde(default)]
    login: Option<String>,
    #[serde(default, rename = "tokenSource")]
    token_source: Option<String>,
}

fn parse_gh_auth_status_json(raw: &str) -> Result<Vec<DiscoveredGhCliAccount>, CoreError> {
    let parsed: GhAuthStatusJson = serde_json::from_str(raw).map_err(|e| {
        CoreError::new(
            ErrorKind::UnsupportedCapability,
            format!("gh CLI version does not support `--json hosts` or returned invalid JSON: {e}"),
        )
    })?;

    let mut accounts = Vec::new();
    for entries in parsed.hosts.values() {
        for entry in entries {
            if !entry.state.eq_ignore_ascii_case("success") {
                continue;
            }
            // Check environment-variable token source FIRST: modern `gh` populates both `login`
            // and `tokenSource: "GH_TOKEN"` when authenticated via environment variables.
            if entry
                .token_source
                .as_deref()
                .is_some_and(|src| ALL_ENV_TOKEN_VARS.contains(&src))
            {
                accounts.push(DiscoveredGhCliAccount {
                    identity: GitHubCliIdentity::Environment,
                    active: entry.active,
                    token_source: entry.token_source.clone(),
                });
            } else if let Some(login) = entry.login.as_deref().filter(|s| !s.trim().is_empty())
                && is_valid_cli_login(login)
            {
                accounts.push(DiscoveredGhCliAccount {
                    identity: GitHubCliIdentity::Account {
                        login: login.trim().to_string(),
                    },
                    active: entry.active,
                    token_source: entry.token_source.clone(),
                });
            }
        }
    }

    Ok(accounts)
}

/// Discover authenticated accounts in `gh` CLI for `hostname`.
pub async fn list_gh_cli_accounts(
    hostname: &str,
    cancel: &CancellationToken,
) -> Result<Vec<DiscoveredGhCliAccount>, CoreError> {
    if !is_valid_cli_hostname(hostname) {
        return Err(CoreError::validation(format!(
            "invalid GitHub CLI hostname '{hostname}'"
        )));
    }

    let output = run_gh(
        &[
            "auth",
            "status",
            "--hostname",
            hostname.trim(),
            "--json",
            "hosts",
        ],
        cancel,
    )
    .await?;

    parse_gh_auth_status_json(&output)
}

/// Resolve a live token from `gh auth token` for `hostname` and optional pinned identity.
pub async fn resolve_gh_cli_token(
    hostname: &str,
    identity: Option<&GitHubCliIdentity>,
    cancel: &CancellationToken,
) -> Result<SecretString, CoreError> {
    if !is_valid_cli_hostname(hostname) {
        return Err(CoreError::validation(format!(
            "invalid GitHub CLI hostname '{hostname}'"
        )));
    }

    if matches!(identity, Some(GitHubCliIdentity::Environment)) && !has_host_env_token(hostname) {
        return Err(CoreError::new(
            ErrorKind::BadCredentials,
            "GitHub CLI environment token is no longer set for this host",
        ));
    }

    let mut args = vec!["auth", "token", "--hostname", hostname.trim()];
    let owned_login: String;
    if let Some(GitHubCliIdentity::Account { login }) = identity {
        if !is_valid_cli_login(login) {
            return Err(CoreError::validation("invalid GitHub CLI account login"));
        }
        owned_login = login.trim().to_string();
        args.push("--user");
        args.push(&owned_login);
    }

    let stdout = run_gh(&args, cancel).await?;
    let token = stdout.trim();
    if token.is_empty() {
        return Err(CoreError::new(
            ErrorKind::BadCredentials,
            "GitHub CLI returned an empty token",
        ));
    }
    Ok(SecretString::from(token.to_string()))
}

#[cfg(not(feature = "github-cli"))]
#[allow(clippy::unused_async)]
async fn run_gh(_args: &[&str], cancel: &CancellationToken) -> Result<String, CoreError> {
    if cancel.is_cancelled() {
        return Err(CoreError::cancelled());
    }
    Err(CoreError::unsupported(
        "GitHub CLI (`gh`) integration requires the `github-cli` Cargo feature",
    ))
}

#[cfg(feature = "github-cli")]
async fn run_gh(args: &[&str], cancel: &CancellationToken) -> Result<String, CoreError> {
    let mut cmd = Command::new("gh");
    cmd.args(args);
    cmd.env("GH_PROMPT_DISABLED", "1");
    cmd.env("GH_NO_UPDATE_NOTIFIER", "1");
    cmd.kill_on_drop(true);

    #[cfg(unix)]
    {
        let current_path = std::env::var("PATH").unwrap_or_default();
        let home = std::env::var("HOME").unwrap_or_default();
        let mut extra = vec![
            "/opt/homebrew/bin".to_string(),
            "/usr/local/bin".to_string(),
            "/home/linuxbrew/.linuxbrew/bin".to_string(),
        ];
        if !home.trim().is_empty() {
            extra.push(format!("{home}/.local/bin"));
        }
        let mut combined = current_path;
        for dir in extra {
            if !dir.is_empty() && !combined.split(':').any(|p| p == dir) {
                if !combined.is_empty() {
                    combined.push(':');
                }
                combined.push_str(&dir);
            }
        }
        cmd.env("PATH", combined);
    }

    let fut = cmd.output();
    let output = tokio::select! {
        () = cancel.cancelled() => return Err(CoreError::cancelled()),
        res = tokio::time::timeout(GH_CLI_TIMEOUT, fut) => {
            match res {
                Ok(Ok(out)) => out,
                Ok(Err(e)) if e.kind() == std::io::ErrorKind::NotFound => {
                    return Err(CoreError::new(
                        ErrorKind::UnsupportedCapability,
                        "GitHub CLI (`gh`) is not installed or not found on PATH",
                    ));
                }
                Ok(Err(e)) => {
                    return Err(CoreError::new(
                        ErrorKind::Unknown,
                        format!("failed to execute gh CLI: {e}"),
                    ));
                }
                Err(_) => {
                    return Err(CoreError::new(
                        ErrorKind::Network,
                        "GitHub CLI (`gh`) timed out after 10 seconds",
                    ));
                }
            }
        }
    };

    if !output.status.success() {
        let stderr_lower = String::from_utf8_lossy(&output.stderr).to_ascii_lowercase();
        if stderr_lower.contains("unknown flag") && args.contains(&"--json") {
            return Err(CoreError::new(
                ErrorKind::UnsupportedCapability,
                "installed GitHub CLI (`gh`) is too old to support `--json hosts`; upgrade `gh`",
            ));
        }
        return Err(CoreError::new(
            ErrorKind::BadCredentials,
            "GitHub CLI is not authenticated for the requested host/account",
        ));
    }

    String::from_utf8(output.stdout).map_err(|_| {
        CoreError::new(
            ErrorKind::BadCredentials,
            "GitHub CLI output was not valid UTF-8",
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_cli_hostnames_and_logins() {
        assert!(is_valid_cli_hostname("github.com"));
        assert!(is_valid_cli_hostname("git.corp-1.example.com"));
        assert!(!is_valid_cli_hostname("https://github.com"));
        assert!(!is_valid_cli_hostname("-bad"));
        assert!(!is_valid_cli_hostname("foo..bar.com"));

        assert!(is_valid_cli_login("octocat"));
        assert!(is_valid_cli_login("alice_acme"));
        assert!(!is_valid_cli_login("bad login"));
    }

    #[test]
    fn parses_env_token_source_as_environment_even_when_login_present() {
        let raw = r#"{
            "hosts": {
                "github.com": [
                    { "state": "success", "active": true, "login": "octocat", "tokenSource": "GH_TOKEN" },
                    { "state": "success", "active": false, "login": "alice", "tokenSource": "keyring" }
                ]
            }
        }"#;
        let found = parse_gh_auth_status_json(raw).expect("valid");
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].identity, GitHubCliIdentity::Environment);
        assert_eq!(
            found[1].identity,
            GitHubCliIdentity::Account {
                login: "alice".to_string()
            }
        );
    }
}
