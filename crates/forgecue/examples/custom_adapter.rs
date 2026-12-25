//! Example demonstrating how to register a custom `ForgeAdapter` with the public SDK.

use std::sync::Arc;

use chrono::Utc;
use forgecue::{
    Account, AccountWebUrls, ActionOutcome, AuthVerifyRequest, AuthenticatedAccountInfo,
    AuthenticatedUser, CancellationToken, ContainerKind, Engine, EngineConfig, ForgeAdapter,
    ForgeCueError, ForgeKind, ListNotificationsOptions, ListNotificationsOutcome, Notification,
    NotificationReason, PlatformKind, Repository, RepositoryOwner, ResolvedAuth, SecretToken,
    Subject, SubjectType, UserType, auth::UrlResolveIntent,
};
use url::Url;

struct DemoCustomAdapter {
    base_url: Url,
}

#[async_trait::async_trait]
impl ForgeAdapter for DemoCustomAdapter {
    fn forge_kind(&self) -> ForgeKind {
        ForgeKind::Gitea
    }

    fn validate_hostname(&self, hostname: &str) -> Result<String, ForgeCueError> {
        Ok(hostname.trim().to_ascii_lowercase())
    }

    fn validate_token(&self, token: &str) -> Result<(), ForgeCueError> {
        if token.is_empty() {
            return Err(ForgeCueError::validation("empty token"));
        }
        Ok(())
    }

    async fn fetch_authenticated_user(
        &self,
        _req: &AuthVerifyRequest,
        _cancel: &CancellationToken,
    ) -> Result<AuthenticatedAccountInfo, ForgeCueError> {
        Ok(AuthenticatedAccountInfo {
            user: AuthenticatedUser {
                id: "1".to_string(),
                login: "demo".to_string(),
                name: Some("Demo User".to_string()),
                avatar_url: None,
            },
            platform: PlatformKind::Forgejo,
            version: Some("10.0.0".to_string()),
            scopes: vec![],
            resolved_cli_identity: None,
        })
    }

    async fn list_notifications(
        &self,
        account: &Account,
        _auth: &ResolvedAuth,
        _options: &ListNotificationsOptions,
        _cancel: &CancellationToken,
    ) -> Result<ListNotificationsOutcome, ForgeCueError> {
        let html_url = Url::parse("https://codeberg.org/demo/repo")
            .map_err(|e| ForgeCueError::validation(e.to_string()))?;
        let notif = Notification {
            id: "demo-1".to_string(),
            account_id: account.id.clone(),
            forge: ForgeKind::Gitea,
            unread: true,
            updated_at: Utc::now(),
            reason: NotificationReason::Mention,
            subject: Subject::base("Hello from custom adapter", SubjectType::Issue, None, None),
            repository: Repository {
                name: "repo".to_string(),
                full_name: "demo/repo".to_string(),
                html_url,
                owner: RepositoryOwner {
                    login: "demo".to_string(),
                    avatar_url: None,
                    user_type: UserType::User,
                },
                kind: ContainerKind::Repository,
            },
            order: 0,
            forge_metadata: None,
        };
        Ok(ListNotificationsOutcome::Fetched {
            notifications: vec![notif],
            etag: None,
            last_modified: None,
            poll_interval_secs: None,
            rate_limit_reset_at: None,
            sso_required: false,
        })
    }

    async fn mark_as_read(
        &self,
        _account: &Account,
        _auth: &ResolvedAuth,
        ids: &[String],
        _cancel: &CancellationToken,
    ) -> Vec<ActionOutcome> {
        ids.iter()
            .map(|id| ActionOutcome {
                notification_id: id.clone(),
                result: Ok(()),
            })
            .collect()
    }

    async fn mark_as_done(
        &self,
        account: &Account,
        auth: &ResolvedAuth,
        ids: &[String],
        cancel: &CancellationToken,
    ) -> Vec<ActionOutcome> {
        self.mark_as_read(account, auth, ids, cancel).await
    }

    async fn unsubscribe(
        &self,
        _account: &Account,
        _auth: &ResolvedAuth,
        _id: &str,
        _cancel: &CancellationToken,
    ) -> Result<(), ForgeCueError> {
        Err(ForgeCueError::unsupported("unsubscribe not supported"))
    }

    async fn resolve_notification_url(
        &self,
        _account: &Account,
        _auth: &ResolvedAuth,
        notification: &Notification,
        _intent: UrlResolveIntent,
        _cancel: &CancellationToken,
    ) -> Result<Url, ForgeCueError> {
        Ok(notification.default_web_url())
    }

    fn account_web_urls(&self, _account: &Account) -> AccountWebUrls {
        AccountWebUrls {
            profile: Some(self.base_url.clone()),
            settings: Some(self.base_url.clone()),
            issues: Some(self.base_url.clone()),
            pull_requests: Some(self.base_url.clone()),
            notifications: Some(self.base_url.clone()),
            pat_settings: Some(self.base_url.clone()),
        }
    }
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let adapter = DemoCustomAdapter {
        base_url: Url::parse("https://codeberg.org")?,
    };
    let engine = Engine::builder()
        .config(EngineConfig::ephemeral())
        .with_adapter(Arc::new(adapter))
        .build()?;

    engine.start().await?;
    let acct = engine
        .accounts()
        .add_personal_access_token(
            ForgeKind::Gitea,
            "codeberg.org",
            SecretToken::from("demo-token"),
            None,
            None,
        )
        .await?;
    engine.notifications().refresh(true, None).await?;
    let list = engine.notifications().list();
    println!(
        "Account {} synced {} notification(s): {}",
        acct.user.login,
        list.len(),
        list[0].subject.title
    );
    engine.shutdown().await?;
    Ok(())
}
