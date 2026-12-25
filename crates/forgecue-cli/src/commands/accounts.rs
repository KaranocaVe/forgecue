//! `forgecue accounts` subcommands.

use std::process::ExitCode;

use forgecue::{
    AccountId, CancellationToken, CredentialRequirement, Engine, ForgeCueError, ForgeKind,
    GitHubCliIdentity, redact_hostname_for_display,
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
                        "{primary} {} | {} ({}) | @{} | {}",
                        acct.id,
                        acct.forge.display_name(),
                        redact_hostname_for_display(&acct.hostname),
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
            public,
            github_cli,
            cli_login,
        } => {
            let forge_kind: ForgeKind = forge.into();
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
                    .add_github_cli(&host, identity, Some(cancel))
                    .await?
            } else if public
                || (forge_kind.credential_requirement() == CredentialRequirement::Optional
                    && token.is_none()
                    && !token_stdin
                    && non_interactive)
            {
                engine
                    .accounts()
                    .add_public(forge_kind, &host, Some(cancel))
                    .await?
            } else {
                let secret = read_token_securely(token, token_stdin, non_interactive).await?;
                engine
                    .accounts()
                    .add_personal_access_token(forge_kind, &host, secret, username, Some(cancel))
                    .await?
            };

            if as_json {
                let mut sanitized = acct;
                sanitized.hostname = redact_hostname_for_display(&sanitized.hostname);
                print_json(&sanitized)?;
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
                refreshed.push(
                    engine
                        .accounts()
                        .refresh_metadata(&id, Some(cancel))
                        .await?,
                );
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
    }
}
