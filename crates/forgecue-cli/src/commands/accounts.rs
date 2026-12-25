//! `forgecue accounts` subcommands.

use std::process::ExitCode;
use std::str::FromStr;

use forgecue::{
    AccountDeliveryPolicy, AccountId, CancellationToken, CredentialRequirement,
    DeviceFlowPollResult, Engine, ForgeCueError, ForgeKind, GitHubCliIdentity, GitHubScopePreset,
    Urgency, redact_hostname_for_display,
};

use crate::cli::AccountsCmd;
use crate::output::{print_json, read_token_securely};

pub(super) async fn handle(
    engine: &Engine,
    action: AccountsCmd,
    as_json: bool,
    non_interactive: bool,
    cancel: &CancellationToken,
) -> Result<ExitCode, ForgeCueError> {
    match action {
        AccountsCmd::Providers => {
            let providers = engine.capabilities().providers();
            if as_json {
                print_json(&providers)?;
            } else {
                for p in providers {
                    println!(
                        "{:<14} | {:<22} | {:<14} | {:<15} | {}",
                        p.id,
                        p.display_name,
                        p.category.as_str(),
                        p.read_state_ownership.as_str(),
                        p.default_hostname
                            .as_deref()
                            .unwrap_or(&p.hostname_placeholder),
                    );
                }
            }
            Ok(ExitCode::SUCCESS)
        }
        AccountsCmd::List => {
            let accounts = engine.accounts().list();
            if as_json {
                let sanitized: Vec<_> = accounts
                    .into_iter()
                    .map(|mut a| {
                        a.hostname = redact_hostname_for_display(&a.hostname);
                        a
                    })
                    .collect();
                print_json(&sanitized)?;
            } else if accounts.is_empty() {
                println!("No accounts enrolled. Use `forgecue accounts add` to enroll one.");
            } else {
                for acct in accounts {
                    let primary = if acct.position == 0 { "*" } else { " " };
                    println!(
                        "{primary} {} | {} ({}) | {} | {}",
                        acct.id,
                        acct.forge.display_name(),
                        redact_hostname_for_display(&acct.hostname),
                        acct.display_handle(),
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
            public,
            github_cli,
            cli_login,
        } => {
            handle_add(
                engine,
                AddAccountArgs {
                    forge: forge.into(),
                    hostname,
                    token,
                    token_stdin,
                    username,
                    public,
                    github_cli,
                    cli_login,
                    as_json,
                    non_interactive,
                },
                cancel,
            )
            .await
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
                let mut acct = engine
                    .accounts()
                    .refresh_metadata(&id, Some(cancel))
                    .await?;
                acct.hostname = redact_hostname_for_display(&acct.hostname);
                refreshed.push(acct);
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
            let status = engine.capabilities().scope_status(&id)?;
            if as_json {
                print_json(&status)?;
            } else {
                println!(
                    "Account {} | Required OK: {} | Recommended OK: {} | Granted: {:?}",
                    id, status.has_required, status.has_recommended, status.granted
                );
            }
            Ok(ExitCode::SUCCESS)
        }
        AccountsCmd::Capabilities { account_id } => {
            let id = AccountId::from_raw(account_id);
            let caps = engine.capabilities().for_account(&id)?;
            let urls = engine.capabilities().web_urls(&id)?;
            if as_json {
                print_json(&serde_json::json!({
                    "account_id": id.as_str(),
                    "capabilities": caps,
                    "web_urls": {
                        "profile": urls.profile.map(|u| u.to_string()),
                        "settings": urls.settings.map(|u| u.to_string()),
                        "issues": urls.issues.map(|u| u.to_string()),
                        "pull_requests": urls.pull_requests.map(|u| u.to_string()),
                        "notifications": urls.notifications.map(|u| u.to_string()),
                        "pat_settings": urls.pat_settings.map(|u| u.to_string()),
                    }
                }))?;
            } else {
                println!(
                    "Account {} | read_state={} | done_semantics={} | remote_resolve={} | unsubscribe={}",
                    id,
                    caps.read_state_ownership.as_str(),
                    caps.done_semantics.as_str(),
                    caps.remote_resolve,
                    caps.unsubscribe_thread,
                );
            }
            Ok(ExitCode::SUCCESS)
        }
        AccountsCmd::DeliveryPolicy {
            account_id,
            include_in_badge,
            notify_os,
            min_notify_urgency,
            reset,
        } => {
            handle_delivery_policy(
                engine,
                account_id,
                include_in_badge,
                notify_os,
                min_notify_urgency,
                reset,
                as_json,
            )
            .await
        }
        AccountsCmd::DiscoverGh { hostname } => {
            handle_discover_gh(engine, hostname, as_json, cancel).await
        }
        AccountsCmd::LoginGithub {
            hostname,
            client_id,
            public_only,
            custom_app,
        } => {
            handle_login_github(
                engine,
                LoginGithubArgs {
                    hostname,
                    client_id,
                    public_only,
                    custom_app,
                    as_json,
                    non_interactive,
                },
                cancel,
            )
            .await
        }
    }
}

struct AddAccountArgs {
    forge: ForgeKind,
    hostname: Option<String>,
    token: Option<String>,
    token_stdin: bool,
    username: Option<String>,
    public: bool,
    github_cli: bool,
    cli_login: Option<String>,
    as_json: bool,
    non_interactive: bool,
}

async fn handle_add(
    engine: &Engine,
    args: AddAccountArgs,
    cancel: &CancellationToken,
) -> Result<ExitCode, ForgeCueError> {
    let host = args
        .hostname
        .or_else(|| args.forge.default_hostname().map(ToString::to_string))
        .ok_or_else(|| {
            ForgeCueError::validation(format!(
                "--hostname is required for {}",
                args.forge.display_name()
            ))
        })?;

    let acct = if args.github_cli {
        if args.forge != ForgeKind::GitHub {
            return Err(ForgeCueError::validation(
                "--github-cli is only supported for GitHub accounts",
            ));
        }
        let identity = args
            .cli_login
            .map(|login| GitHubCliIdentity::Account { login });
        engine
            .accounts()
            .add_github_cli(&host, identity, Some(cancel))
            .await?
    } else if args.public
        || (args.forge.credential_requirement() == CredentialRequirement::Optional
            && args.token.is_none()
            && !args.token_stdin
            && args.non_interactive)
    {
        engine
            .accounts()
            .add_public(args.forge, &host, Some(cancel))
            .await?
    } else {
        let secret =
            read_token_securely(args.token, args.token_stdin, args.non_interactive).await?;
        engine
            .accounts()
            .add_personal_access_token(args.forge, &host, secret, args.username, Some(cancel))
            .await?
    };

    if args.as_json {
        let mut sanitized = acct;
        sanitized.hostname = redact_hostname_for_display(&sanitized.hostname);
        print_json(&sanitized)?;
    } else {
        println!(
            "Enrolled {} account {} ({}) [id: {}]",
            acct.forge.display_name(),
            acct.display_handle(),
            acct.platform,
            acct.id
        );
    }
    Ok(ExitCode::SUCCESS)
}

async fn handle_delivery_policy(
    engine: &Engine,
    account_id: String,
    include_in_badge: Option<bool>,
    notify_os: Option<bool>,
    min_notify_urgency: Option<String>,
    reset: bool,
    as_json: bool,
) -> Result<ExitCode, ForgeCueError> {
    let id = AccountId::from_raw(account_id);
    let updated = if reset {
        engine.accounts().set_delivery_policy(&id, None).await?
    } else if include_in_badge.is_some() || notify_os.is_some() || min_notify_urgency.is_some() {
        let current = engine
            .accounts()
            .list()
            .into_iter()
            .find(|a| a.id == id)
            .ok_or_else(|| ForgeCueError::not_found(format!("account '{id}' not found")))?
            .effective_delivery_policy();
        let next_urgency = match min_notify_urgency.as_deref().map(str::trim) {
            None => current.min_notify_urgency,
            Some(s) if s.is_empty() || s.eq_ignore_ascii_case("any") => None,
            Some(s) => Some(Urgency::from_str(s).map_err(ForgeCueError::validation)?),
        };
        let policy = AccountDeliveryPolicy {
            include_in_badge: include_in_badge.unwrap_or(current.include_in_badge),
            notify_os: notify_os.unwrap_or(current.notify_os),
            min_notify_urgency: next_urgency,
        };
        engine
            .accounts()
            .set_delivery_policy(&id, Some(policy))
            .await?
    } else {
        engine
            .accounts()
            .list()
            .into_iter()
            .find(|a| a.id == id)
            .ok_or_else(|| ForgeCueError::not_found(format!("account '{id}' not found")))?
    };
    let policy = updated.effective_delivery_policy();
    if as_json {
        print_json(&serde_json::json!({
            "account_id": updated.id.as_str(),
            "delivery_policy": policy,
        }))?;
    } else {
        println!(
            "Account {} | include_in_badge={} | notify_os={} | min_notify_urgency={}",
            updated.id,
            policy.include_in_badge,
            policy.notify_os,
            policy.min_notify_urgency.map_or("any", Urgency::as_str)
        );
    }
    Ok(ExitCode::SUCCESS)
}

async fn handle_discover_gh(
    engine: &Engine,
    hostname: String,
    as_json: bool,
    cancel: &CancellationToken,
) -> Result<ExitCode, ForgeCueError> {
    let found = engine
        .accounts()
        .discover_github_cli_accounts(&hostname, Some(cancel))
        .await?;
    if as_json {
        let entries: Vec<_> = found
            .iter()
            .map(|a| {
                let (kind, login) = match &a.identity {
                    GitHubCliIdentity::Account { login } => ("account", Some(login.as_str())),
                    GitHubCliIdentity::Environment => ("environment", None),
                    _ => ("unknown", None),
                };
                serde_json::json!({
                    "kind": kind,
                    "login": login,
                    "active": a.active,
                    "token_source": a.token_source,
                })
            })
            .collect();
        print_json(&entries)?;
    } else if found.is_empty() {
        println!("No GitHub CLI (`gh`) accounts found for {hostname}.");
    } else {
        for a in found {
            let marker = if a.active { "*" } else { " " };
            let label = match a.identity {
                GitHubCliIdentity::Account { login } => format!("@{login}"),
                GitHubCliIdentity::Environment => "environment".to_string(),
                _ => "unknown".to_string(),
            };
            println!(
                "{marker} {label} ({})",
                a.token_source.as_deref().unwrap_or("keyring")
            );
        }
    }
    Ok(ExitCode::SUCCESS)
}

struct LoginGithubArgs {
    hostname: String,
    client_id: String,
    public_only: bool,
    custom_app: bool,
    as_json: bool,
    non_interactive: bool,
}

async fn handle_login_github(
    engine: &Engine,
    args: LoginGithubArgs,
    cancel: &CancellationToken,
) -> Result<ExitCode, ForgeCueError> {
    if args.non_interactive {
        return Err(ForgeCueError::validation(
            "GitHub OAuth Device Flow requires interactive browser authorization",
        ));
    }
    let preset = if args.public_only {
        GitHubScopePreset::PublicOnly
    } else {
        GitHubScopePreset::Full
    };
    let mut session = engine
        .accounts()
        .start_github_device_flow(&args.hostname, &args.client_id, preset, Some(cancel))
        .await?;
    eprintln!(
        "Open {} and enter code: {}",
        session.verification_uri, session.user_code
    );
    loop {
        match engine
            .accounts()
            .poll_github_device_flow(&mut session, args.custom_app, Some(cancel))
            .await?
        {
            DeviceFlowPollResult::Authorized(acct) => {
                let mut sanitized = *acct;
                sanitized.hostname = redact_hostname_for_display(&sanitized.hostname);
                if args.as_json {
                    print_json(&sanitized)?;
                } else {
                    println!(
                        "Enrolled GitHub account {} ({}) [id: {}]",
                        sanitized.display_handle(),
                        sanitized.platform,
                        sanitized.id
                    );
                }
                return Ok(ExitCode::SUCCESS);
            }
            DeviceFlowPollResult::Pending { next_interval } => {
                tokio::select! {
                    () = cancel.cancelled() => return Err(ForgeCueError::cancelled()),
                    () = tokio::time::sleep(next_interval) => {}
                }
            }
            _ => {
                return Err(ForgeCueError::new(
                    forgecue::ErrorKind::Unknown,
                    "unexpected device flow poll result",
                ));
            }
        }
    }
}
