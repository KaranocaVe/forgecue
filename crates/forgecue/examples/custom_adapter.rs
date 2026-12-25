//! Example demonstrating a genuine third-party custom [`ForgeAdapter`] (`ForgeKind::custom("jira")`)
//! built using ONLY imports from the public `forgecue` crate — zero extra dependencies required.

use std::sync::Arc;

use forgecue::{
    Account, AccountDeliveryPolicy, AccountWebUrls, ActionOutcome, AuthVerifyRequest,
    AuthenticatedAccountInfo, AuthenticatedUser, CancellationToken, ContainerKind,
    CredentialRequirement, DoneSemantics, Engine, EngineConfig, ExposeSecret, ForgeAdapter,
    ForgeCapabilities, ForgeCueError, ForgeHttpClient, ForgeKind, ListNotificationsOptions,
    ListNotificationsOutcome, Notification, NotificationReason, PlatformKind, ProviderDescriptor,
    ReadStateOwnership, Repository, RepositoryOwner, ResolvedAuth, SecretToken, SourceCategory,
    Subject, SubjectType, Urgency, Url, UrlResolveIntent, UserType, Utc, adapter_kit, async_trait,
};

struct JiraCustomAdapter {
    kind: ForgeKind,
    _http: ForgeHttpClient,
}

#[async_trait]
impl ForgeAdapter for JiraCustomAdapter {
    fn forge_kind(&self) -> ForgeKind {
        self.kind.clone()
    }

    fn descriptor(&self) -> ProviderDescriptor {
        ProviderDescriptor::custom(self.kind.clone(), "Jira", SourceCategory::IssueTracker)
            .with_credential_requirement(CredentialRequirement::TokenRequired)
            .with_read_state_ownership(ReadStateOwnership::LocalWatermark)
            .with_default_hostname("https://jira.example.com", true)
            .with_done_semantics(DoneSemantics::LocalDismiss)
            .with_remote_resolve(true)
            .with_identifier_prefix("JIRA-")
    }

    fn capabilities(&self, _account: &Account) -> ForgeCapabilities {
        ForgeCapabilities::for_local_watermark()
            .with_done_semantics(DoneSemantics::LocalDismiss)
            .with_remote_resolve(true)
            .with_detailed_enrichment(true)
    }

    fn default_delivery_policy(&self) -> AccountDeliveryPolicy {
        AccountDeliveryPolicy::default().with_min_notify_urgency(Some(Urgency::High))
    }

    fn validate_hostname(&self, hostname: &str) -> Result<String, ForgeCueError> {
        adapter_kit::normalize_instance_origin(hostname, "Jira")
    }

    fn validate_token(&self, token: &str) -> Result<(), ForgeCueError> {
        if token.trim().is_empty() {
            return Err(ForgeCueError::validation("Jira API token cannot be empty"));
        }
        Ok(())
    }

    async fn fetch_authenticated_user(
        &self,
        req: &AuthVerifyRequest,
        _cancel: &CancellationToken,
    ) -> Result<AuthenticatedAccountInfo, ForgeCueError> {
        // Demonstrate building request headers via `forgecue::adapter_kit` without adding `reqwest`.
        let mut headers = adapter_kit::HeaderMap::new();
        if let ResolvedAuth::Token(secret) = &req.auth {
            adapter_kit::insert_auth_header(
                &mut headers,
                &format!("Bearer {}", secret.expose_secret()),
            )?;
        }
        let _expected_method = adapter_kit::Method::GET;
        let _expected_status = adapter_kit::StatusCode::OK;
        Ok(AuthenticatedAccountInfo {
            user: AuthenticatedUser {
                id: "jira-42".to_string(),
                login: "jdoe".to_string(),
                name: Some("Jane Doe".to_string()),
                avatar_url: None,
            },
            platform: PlatformKind::custom("jira-cloud")?,
            version: Some("9.12".to_string()),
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
        let project_url = Url::parse(&format!("{}/browse/PLAT", account.hostname))
            .map_err(|e| ForgeCueError::validation(e.to_string()))?;
        let mut subject = Subject::base(
            "Fix checkout race condition",
            SubjectType::Issue,
            None,
            None,
        );
        subject.key = Some("PLAT-142".to_string());
        subject.urgency = Some(Urgency::High);

        let notif = Notification {
            id: "PLAT-142".to_string(),
            account_id: account.id.clone(),
            forge: self.kind.clone(),
            unread: true,
            updated_at: Utc::now(),
            reason: NotificationReason::Assign,
            subject,
            repository: Repository {
                name: "PLAT".to_string(),
                full_name: "Platform".to_string(),
                html_url: project_url,
                owner: RepositoryOwner {
                    login: "acme".to_string(),
                    avatar_url: None,
                    user_type: UserType::Organization,
                },
                kind: ContainerKind::Project,
            },
            order: 0,
            forge_metadata: None,
        };
        Ok(ListNotificationsOutcome::fetched(vec![notif]))
    }

    async fn enrich_notifications(
        &self,
        _account: &Account,
        _auth: &ResolvedAuth,
        mut notifications: Vec<Notification>,
        _cancel: &CancellationToken,
    ) -> Result<Vec<Notification>, ForgeCueError> {
        for n in &mut notifications {
            n.subject.excerpt = Some("Assigned in Sprint 42 (priority: P1)".to_string());
            n.subject.enriched = true;
        }
        Ok(notifications)
    }

    async fn mark_as_read(
        &self,
        _account: &Account,
        _auth: &ResolvedAuth,
        ids: &[String],
        _cancel: &CancellationToken,
    ) -> Vec<ActionOutcome> {
        ActionOutcome::all_ok(ids)
    }

    async fn mark_as_done(
        &self,
        _account: &Account,
        _auth: &ResolvedAuth,
        ids: &[String],
        _cancel: &CancellationToken,
    ) -> Vec<ActionOutcome> {
        ActionOutcome::all_ok(ids)
    }

    async fn resolve_notifications(
        &self,
        _account: &Account,
        _auth: &ResolvedAuth,
        notifications: &[Notification],
        _cancel: &CancellationToken,
    ) -> Vec<ActionOutcome> {
        let ids: Vec<String> = notifications.iter().map(|n| n.id.clone()).collect();
        ActionOutcome::all_ok(&ids)
    }

    async fn unsubscribe(
        &self,
        _account: &Account,
        _auth: &ResolvedAuth,
        _id: &str,
        _cancel: &CancellationToken,
    ) -> Result<(), ForgeCueError> {
        Err(ForgeCueError::unsupported(
            "Jira does not support thread unsubscription",
        ))
    }

    async fn resolve_notification_url(
        &self,
        account: &Account,
        _auth: &ResolvedAuth,
        notification: &Notification,
        _intent: UrlResolveIntent,
        _cancel: &CancellationToken,
    ) -> Result<Url, ForgeCueError> {
        Url::parse(&format!("{}/browse/{}", account.hostname, notification.id))
            .map_err(|e| ForgeCueError::validation(e.to_string()))
    }

    fn account_web_urls(&self, account: &Account) -> AccountWebUrls {
        let base = Url::parse(&account.hostname).ok();
        AccountWebUrls {
            profile: base.clone(),
            settings: base.clone(),
            issues: base.clone(),
            pull_requests: None,
            notifications: base,
            pat_settings: None,
        }
    }
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let jira = ForgeKind::custom("jira")?;
    let jira_for_factory = jira.clone();

    let engine = Engine::builder()
        .config(EngineConfig::ephemeral())
        .without_default_adapters()
        .with_adapter_factory(move |http| {
            Arc::new(JiraCustomAdapter {
                kind: jira_for_factory,
                _http: http.clone(),
            })
        })
        .build()?;

    engine.start().await?;
    let desc = engine
        .capabilities()
        .provider(&jira)
        .ok_or("custom jira provider not registered")?;
    let acct = engine
        .accounts()
        .add_personal_access_token(
            jira,
            "https://jira.example.com",
            SecretToken::from("demo-jira-api-token"),
            None,
            None,
        )
        .await?;
    engine.notifications().refresh(true, None).await?;

    let list = engine.notifications().list();
    let item = &list[0];
    println!(
        "Provider '{}' (@{}) synced {} item: [{}] {} — {}",
        desc.display_name,
        acct.user.login,
        list.len(),
        item.subject
            .identifier(&item.forge)
            .unwrap_or_else(|| item.id.clone()),
        item.subject.title,
        item.subject.excerpt.as_deref().unwrap_or_default(),
    );

    engine
        .notifications()
        .resolve(&acct.id, std::slice::from_ref(&item.id), None)
        .await?;
    engine.shutdown().await?;
    Ok(())
}
