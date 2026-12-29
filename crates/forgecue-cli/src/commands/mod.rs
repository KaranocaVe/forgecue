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

#[cfg(test)]
mod tests {
    use forgecue::{EngineConfig, Url};
    use serde_json::json;
    use wiremock::matchers::{body_json, method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    use super::*;
    use crate::cli::{AccountsCmd, CliForge, NotificationsCmd};

    #[tokio::test]
    async fn cli_dispatch_wiremock_accounts_and_notifications_read_done_resolve_unsubscribe() {
        let gh_server = MockServer::start().await;
        let sentry_server = MockServer::start().await;

        // GitHub mocks
        Mock::given(method("GET"))
            .and(path("/user"))
            .respond_with(
                ResponseTemplate::new(200)
                    .insert_header("x-oauth-scopes", "notifications, read:user, repo")
                    .set_body_json(json!({ "id": 10, "login": "octo" })),
            )
            .mount(&gh_server)
            .await;
        Mock::given(method("GET"))
            .and(path("/notifications"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!([
                {
                    "id": "gh-101",
                    "unread": true,
                    "updated_at": "2026-12-25T10:00:00Z",
                    "reason": "mention",
                    "subject": { "title": "Read me", "type": "Issue", "url": null, "latest_comment_url": null },
                    "repository": {
                        "name": "repo",
                        "full_name": "org/repo",
                        "html_url": "https://github.com/org/repo",
                        "owner": { "login": "org", "type": "Organization" }
                    }
                },
                {
                    "id": "gh-102",
                    "unread": true,
                    "updated_at": "2026-12-25T10:01:00Z",
                    "reason": "mention",
                    "subject": { "title": "Done me", "type": "Issue", "url": null, "latest_comment_url": null },
                    "repository": {
                        "name": "repo",
                        "full_name": "org/repo",
                        "html_url": "https://github.com/org/repo",
                        "owner": { "login": "org", "type": "Organization" }
                    }
                },
                {
                    "id": "gh-103",
                    "unread": true,
                    "updated_at": "2026-12-25T10:02:00Z",
                    "reason": "subscribed",
                    "subject": { "title": "Unsub me", "type": "Issue", "url": null, "latest_comment_url": null },
                    "repository": {
                        "name": "repo",
                        "full_name": "org/repo",
                        "html_url": "https://github.com/org/repo",
                        "owner": { "login": "org", "type": "Organization" }
                    }
                }
            ])))
            .mount(&gh_server)
            .await;
        Mock::given(method("PATCH"))
            .and(path("/notifications/threads/gh-101"))
            .respond_with(ResponseTemplate::new(205))
            .expect(1)
            .mount(&gh_server)
            .await;
        Mock::given(method("DELETE"))
            .and(path("/notifications/threads/gh-102"))
            .respond_with(ResponseTemplate::new(204))
            .expect(1)
            .mount(&gh_server)
            .await;
        Mock::given(method("PUT"))
            .and(path("/notifications/threads/gh-103/subscription"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "ignored": true })))
            .expect(1)
            .mount(&gh_server)
            .await;
        Mock::given(method("PATCH"))
            .and(path("/notifications/threads/gh-103"))
            .respond_with(ResponseTemplate::new(205))
            .expect(1)
            .mount(&gh_server)
            .await;

        // Sentry mocks
        Mock::given(method("GET"))
            .and(path("/api/0/users/me/"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "id": "99",
                "username": "sentry_ops",
                "email": "ops@acme.test",
                "name": "Sentry Ops"
            })))
            .mount(&sentry_server)
            .await;
        Mock::given(method("GET"))
            .and(path("/api/0/organizations/"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!([
                {
                    "slug": "acme",
                    "name": "Acme Corp",
                    "links": { "regionUrl": sentry_server.uri() }
                }
            ])))
            .mount(&sentry_server)
            .await;
        Mock::given(method("GET"))
            .and(path("/api/0/organizations/acme/issues/"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!([
                {
                    "id": "777",
                    "shortId": "ACME-777",
                    "title": "Null pointer in checkout",
                    "level": "fatal",
                    "status": "unresolved",
                    "permalink": format!("{}/organizations/acme/issues/777/", sentry_server.uri()),
                    "lastSeen": "2026-12-25T10:05:00Z",
                    "project": { "id": "1", "slug": "checkout", "name": "Checkout" },
                    "count": "12",
                    "userCount": 4
                }
            ])))
            .mount(&sentry_server)
            .await;
        Mock::given(method("PUT"))
            .and(path("/api/0/organizations/acme/issues/777/"))
            .and(body_json(json!({ "status": "resolved" })))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "status": "resolved" })))
            .expect(1)
            .mount(&sentry_server)
            .await;

        let engine = Engine::builder()
            .config(EngineConfig::ephemeral())
            .with_github_api_base_override(Url::parse(&gh_server.uri()).expect("gh url"))
            .build()
            .expect("build engine");
        engine.start().await.expect("start");
        let cancel = CancellationToken::new();

        // 1. Add GitHub & Sentry accounts via CLI dispatch
        let add_gh_code = dispatch(
            &engine,
            Commands::Accounts {
                action: AccountsCmd::Add {
                    forge: CliForge::Github,
                    hostname: Some("github.com".to_string()),
                    token: Some("ghp_123456789012345678901234567890123456".to_string()),
                    token_stdin: false,
                    username: None,
                    public: false,
                    github_cli: false,
                    cli_login: None,
                },
            },
            true,
            true,
            &cancel,
        )
        .await
        .expect("add github");
        assert_eq!(add_gh_code, ExitCode::SUCCESS);

        let add_sentry_code = dispatch(
            &engine,
            Commands::Accounts {
                action: AccountsCmd::Add {
                    forge: CliForge::Sentry,
                    hostname: Some(sentry_server.uri()),
                    token: Some("sntryu_secret_token_1234567890".to_string()),
                    token_stdin: false,
                    username: None,
                    public: false,
                    github_cli: false,
                    cli_login: None,
                },
            },
            true,
            true,
            &cancel,
        )
        .await
        .expect("add sentry");
        assert_eq!(add_sentry_code, ExitCode::SUCCESS);

        let accounts = engine.accounts().list();
        assert_eq!(accounts.len(), 2);
        let gh_id = accounts[0].id.to_string();
        let sentry_id = accounts[1].id.to_string();

        // 2. Promote Sentry to primary and list accounts
        let set_primary_code = dispatch(
            &engine,
            Commands::Accounts {
                action: AccountsCmd::SetPrimary {
                    account_id: sentry_id.clone(),
                },
            },
            true,
            true,
            &cancel,
        )
        .await
        .expect("set primary");
        assert_eq!(set_primary_code, ExitCode::SUCCESS);
        assert_eq!(engine.accounts().list()[0].id.as_str(), sentry_id);

        let list_code = dispatch(
            &engine,
            Commands::Accounts {
                action: AccountsCmd::List,
            },
            true,
            true,
            &cancel,
        )
        .await
        .expect("list accounts");
        assert_eq!(list_code, ExitCode::SUCCESS);

        // 3. Refresh all accounts
        let refresh_code = dispatch(
            &engine,
            Commands::Notifications {
                action: NotificationsCmd::Refresh {
                    force: true,
                    account: None,
                },
            },
            true,
            true,
            &cancel,
        )
        .await
        .expect("refresh");
        assert_eq!(refresh_code, ExitCode::SUCCESS);
        assert_eq!(engine.snapshot().total_count, 4);

        // 4. notifications read, done, unsubscribe (GitHub) and resolve (Sentry)
        let read_code = dispatch(
            &engine,
            Commands::Notifications {
                action: NotificationsCmd::Read {
                    account: Some(gh_id.clone()),
                    repo: None,
                    all: false,
                    ids: vec!["gh-101".to_string()],
                },
            },
            true,
            true,
            &cancel,
        )
        .await
        .expect("read");
        assert_eq!(read_code, ExitCode::SUCCESS);

        let done_code = dispatch(
            &engine,
            Commands::Notifications {
                action: NotificationsCmd::Done {
                    account: Some(gh_id.clone()),
                    repo: None,
                    all: false,
                    ids: vec!["gh-102".to_string()],
                },
            },
            true,
            true,
            &cancel,
        )
        .await
        .expect("done");
        assert_eq!(done_code, ExitCode::SUCCESS);

        let unsub_code = dispatch(
            &engine,
            Commands::Notifications {
                action: NotificationsCmd::Unsubscribe {
                    account: Some(gh_id.clone()),
                    notification_id: "gh-103".to_string(),
                },
            },
            true,
            true,
            &cancel,
        )
        .await
        .expect("unsubscribe");
        assert_eq!(unsub_code, ExitCode::SUCCESS);

        let resolve_code = dispatch(
            &engine,
            Commands::Notifications {
                action: NotificationsCmd::Resolve {
                    account: Some(sentry_id.clone()),
                    ids: vec!["777".to_string()],
                },
            },
            true,
            true,
            &cancel,
        )
        .await
        .expect("resolve");
        assert_eq!(resolve_code, ExitCode::SUCCESS);

        assert_eq!(engine.snapshot().total_count, 0);

        // 5. Remove both accounts
        let remove_gh_code = dispatch(
            &engine,
            Commands::Accounts {
                action: AccountsCmd::Remove { account_id: gh_id },
            },
            true,
            true,
            &cancel,
        )
        .await
        .expect("remove gh");
        assert_eq!(remove_gh_code, ExitCode::SUCCESS);
        let remove_sentry_code = dispatch(
            &engine,
            Commands::Accounts {
                action: AccountsCmd::Remove {
                    account_id: sentry_id,
                },
            },
            true,
            true,
            &cancel,
        )
        .await
        .expect("remove sentry");
        assert_eq!(remove_sentry_code, ExitCode::SUCCESS);
        assert_eq!(engine.accounts().list().len(), 0);

        engine.shutdown().await.expect("shutdown");
    }
}
