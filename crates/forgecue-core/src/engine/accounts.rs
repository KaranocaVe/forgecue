//! Account enrollment, authentication flows, tokenized URL secret isolation,
//! credential resolution, and metadata refresh.

use std::sync::atomic::Ordering;

use forgecue_adapters::{
    AccountWebUrls, AuthVerifyRequest, AuthenticatedAccountInfo, DeviceFlowPollOutcome,
    DeviceFlowSession, GitHubScopePreset, ResolvedAuth, poll_device_flow_once, start_device_flow,
};
use forgecue_models::{
    Account, AccountDeliveryPolicy, AccountId, AuthMethod, CoreError, CredentialRequirement,
    ErrorKind, ForgeCapabilities, ForgeKind, GitHubCliIdentity, ProviderDescriptor,
    has_http_scheme_ignore_ascii_case, has_url_query_secret, strip_url_secret_for_storage,
};
use secrecy::{ExposeSecret, SecretString};
use tokio_util::sync::CancellationToken;
use tracing::warn;

use super::{CoreEngine, DeviceFlowPollResult, LifecycleState, SchedulerWake};

struct EnrollAccountParams {
    forge: ForgeKind,
    hostname: String,
    method: AuthMethod,
    info: AuthenticatedAccountInfo,
    secret_token: Option<SecretString>,
    client_id: Option<String>,
    username: Option<String>,
    default_delivery_policy: Option<AccountDeliveryPolicy>,
}

impl CoreEngine {
    pub fn list_accounts(&self) -> Vec<Account> {
        self.state.accounts()
    }

    pub fn get_account(&self, account_id: &AccountId) -> Option<Account> {
        self.state.find_account(account_id)
    }

    /// Dynamically compute capabilities via the registered adapter (supports custom adapters).
    pub(super) fn capabilities_for(&self, account: &Account) -> ForgeCapabilities {
        self.registry
            .get(&account.forge)
            .map_or_else(|_| account.capabilities(), |a| a.capabilities(account))
    }

    pub fn account_capabilities(
        &self,
        account_id: &AccountId,
    ) -> Result<ForgeCapabilities, CoreError> {
        let acct = self
            .state
            .find_account(account_id)
            .ok_or_else(|| CoreError::not_found(format!("account '{account_id}' not found")))?;
        Ok(self.capabilities_for(&acct))
    }

    pub fn providers(&self) -> Vec<ProviderDescriptor> {
        self.registry.descriptors()
    }

    pub fn provider(&self, forge: &ForgeKind) -> Option<ProviderDescriptor> {
        self.registry.descriptor(forge)
    }

    pub fn account_web_urls(&self, account_id: &AccountId) -> Result<AccountWebUrls, CoreError> {
        let acct = self
            .state
            .find_account(account_id)
            .ok_or_else(|| CoreError::not_found(format!("account '{account_id}' not found")))?;
        let adapter = self.registry.get(&acct.forge)?;
        Ok(adapter.account_web_urls(&acct))
    }

    /// Evaluate OAuth / API token scope sufficiency dynamically via the account's registered adapter.
    pub fn account_scope_status(
        &self,
        account_id: &AccountId,
    ) -> Result<forgecue_models::OAuthScopeStatus, CoreError> {
        let acct = self
            .state
            .find_account(account_id)
            .ok_or_else(|| CoreError::not_found(format!("account '{account_id}' not found")))?;
        match self.registry.get(&acct.forge) {
            Ok(adapter) => Ok(adapter.evaluate_scopes(&acct)),
            Err(_) => Ok(acct.scope_status()),
        }
    }

    /// Enroll or re-authenticate an account via token, Basic Auth, or public (no-auth) access
    /// according to the provider's [`CredentialRequirement`].
    pub async fn add_account_pat(
        &self,
        forge: ForgeKind,
        hostname: &str,
        token: SecretString,
        username: Option<String>,
        cancel: Option<&CancellationToken>,
    ) -> Result<Account, CoreError> {
        self.ensure_not_shut_down()?;
        let adapter = self.registry.get(&forge)?;
        let norm_host = adapter.validate_hostname(hostname)?;
        let desc = adapter.descriptor();
        let req_mode = desc.credential_requirement;
        let token_non_empty = !token.expose_secret().trim().is_empty();

        let trimmed_username = username
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string);

        let (method, auth, secret_to_store, persisted_username) = match req_mode {
            CredentialRequirement::BasicRequired => {
                adapter.validate_token(token.expose_secret())?;
                let user = trimmed_username.clone().ok_or_else(|| {
                    CoreError::validation(format!(
                        "{} requires a username/email address",
                        desc.display_name
                    ))
                })?;
                (
                    AuthMethod::PersonalAccessToken,
                    ResolvedAuth::Basic {
                        username: user.clone(),
                        token: token.clone(),
                    },
                    Some(token),
                    Some(user),
                )
            }
            CredentialRequirement::TokenRequired => {
                if trimmed_username.is_some() {
                    return Err(CoreError::validation(format!(
                        "{} uses token-only authentication and does not accept a username",
                        desc.display_name
                    )));
                }
                adapter.validate_token(token.expose_secret())?;
                (
                    AuthMethod::PersonalAccessToken,
                    ResolvedAuth::Token(token.clone()),
                    Some(token),
                    None,
                )
            }
            CredentialRequirement::TokenWithOptionalUsername => {
                adapter.validate_token(token.expose_secret())?;
                let resolved = if let Some(user) = trimmed_username.clone() {
                    ResolvedAuth::Basic {
                        username: user,
                        token: token.clone(),
                    }
                } else {
                    ResolvedAuth::Token(token.clone())
                };
                (
                    AuthMethod::PersonalAccessToken,
                    resolved,
                    Some(token),
                    trimmed_username,
                )
            }
            CredentialRequirement::Optional => {
                if token_non_empty {
                    adapter.validate_token(token.expose_secret())?;
                    let resolved = if let Some(user) = trimmed_username.clone() {
                        ResolvedAuth::Basic {
                            username: user,
                            token: token.clone(),
                        }
                    } else {
                        ResolvedAuth::Token(token.clone())
                    };
                    (
                        AuthMethod::PersonalAccessToken,
                        resolved,
                        Some(token),
                        trimmed_username,
                    )
                } else {
                    (AuthMethod::None, ResolvedAuth::None, None, None)
                }
            }
            _ => {
                adapter.validate_token(token.expose_secret())?;
                (
                    AuthMethod::PersonalAccessToken,
                    ResolvedAuth::Token(token.clone()),
                    Some(token),
                    None,
                )
            }
        };

        let c = self.scoped_cancel(cancel);
        let info = adapter
            .fetch_authenticated_user(
                &AuthVerifyRequest {
                    forge: forge.clone(),
                    hostname: norm_host.clone(),
                    method,
                    auth,
                    client_id: None,
                },
                c.token(),
            )
            .await?;

        let adapter_default = adapter.default_delivery_policy();
        let custom_default_policy = (adapter_default != AccountDeliveryPolicy::default_for(&forge))
            .then_some(adapter_default);

        self.persist_enrolled_account(
            EnrollAccountParams {
                forge,
                hostname: norm_host,
                method,
                info,
                secret_token: secret_to_store,
                client_id: None,
                username: persisted_username,
                default_delivery_policy: custom_default_policy,
            },
            c.token(),
        )
        .await
    }

    /// Enroll a public (unauthenticated) source account such as an Atom/RSS feed or public ntfy topic.
    pub async fn add_account_public(
        &self,
        forge: ForgeKind,
        hostname: &str,
        cancel: Option<&CancellationToken>,
    ) -> Result<Account, CoreError> {
        self.ensure_not_shut_down()?;
        let adapter = self.registry.get(&forge)?;
        if adapter.descriptor().credential_requirement != CredentialRequirement::Optional {
            return Err(CoreError::validation(format!(
                "{} requires authentication credentials",
                adapter.descriptor().display_name
            )));
        }
        self.add_account_pat(
            forge,
            hostname,
            SecretString::from(String::new()),
            None,
            cancel,
        )
        .await
    }

    /// Start GitHub OAuth Device Flow (caller supplies its OAuth App `client_id`).
    pub async fn start_github_device_flow(
        &self,
        hostname: &str,
        client_id: &str,
        preset: GitHubScopePreset,
        cancel: Option<&CancellationToken>,
    ) -> Result<DeviceFlowSession, CoreError> {
        self.ensure_not_shut_down()?;
        let _ = self.registry.get(&ForgeKind::GitHub)?;
        let c = self.scoped_cancel(cancel);
        start_device_flow(
            &self.http,
            hostname,
            client_id,
            preset,
            self.github_api_base_override.as_ref(),
            c.token(),
        )
        .await
    }

    /// Poll a GitHub OAuth Device Flow session once; returns `Pending` or enrolls and returns `Account`.
    pub async fn poll_github_device_flow(
        &self,
        session: &mut DeviceFlowSession,
        is_custom_app: bool,
        cancel: Option<&CancellationToken>,
    ) -> Result<DeviceFlowPollResult, CoreError> {
        self.ensure_not_shut_down()?;
        let c = self.scoped_cancel(cancel);
        match poll_device_flow_once(
            &self.http,
            session,
            self.github_api_base_override.as_ref(),
            c.token(),
        )
        .await?
        {
            DeviceFlowPollOutcome::Pending { next_interval } => {
                Ok(DeviceFlowPollResult::Pending { next_interval })
            }
            DeviceFlowPollOutcome::Authorized { access_token, .. } => {
                let method = if is_custom_app {
                    AuthMethod::CustomOAuthApp
                } else {
                    AuthMethod::OAuthDeviceFlow
                };
                let adapter = self.registry.get(&ForgeKind::GitHub)?;
                let info = adapter
                    .fetch_authenticated_user(
                        &AuthVerifyRequest {
                            forge: ForgeKind::GitHub,
                            hostname: session.hostname.clone(),
                            method,
                            auth: ResolvedAuth::Token(access_token.clone()),
                            client_id: Some(session.client_id.clone()),
                        },
                        c.token(),
                    )
                    .await?;
                let acct = self
                    .persist_enrolled_account(
                        EnrollAccountParams {
                            forge: ForgeKind::GitHub,
                            hostname: session.hostname.clone(),
                            method,
                            info,
                            secret_token: Some(access_token),
                            client_id: Some(session.client_id.clone()),
                            username: None,
                            default_delivery_policy: None,
                        },
                        c.token(),
                    )
                    .await?;
                Ok(DeviceFlowPollResult::Authorized(Box::new(acct)))
            }
            _ => Err(CoreError::new(
                ErrorKind::Unknown,
                "unexpected GitHub OAuth device flow outcome",
            )),
        }
    }

    /// Enroll an account backed by live GitHub CLI (`gh`) credentials (never persisted to disk).
    pub async fn add_account_github_cli(
        &self,
        hostname: &str,
        identity: Option<GitHubCliIdentity>,
        cancel: Option<&CancellationToken>,
    ) -> Result<Account, CoreError> {
        self.ensure_not_shut_down()?;
        let adapter = self.registry.get(&ForgeKind::GitHub)?;
        let norm_host = adapter.validate_hostname(hostname)?;
        let c = self.scoped_cancel(cancel);

        let info = adapter
            .fetch_authenticated_user(
                &AuthVerifyRequest {
                    forge: ForgeKind::GitHub,
                    hostname: norm_host.clone(),
                    method: AuthMethod::GitHubCli,
                    auth: ResolvedAuth::GitHubCli { identity },
                    client_id: None,
                },
                c.token(),
            )
            .await?;

        let scopes = forgecue_models::account::evaluate_scopes(
            &ForgeKind::GitHub,
            AuthMethod::GitHubCli,
            &info.scopes,
        );
        if !scopes.has_required {
            return Err(CoreError::new(
                ErrorKind::MissingScopes,
                "GitHub CLI token is missing notification access; run `gh auth refresh -s notifications`",
            ));
        }

        self.persist_enrolled_account(
            EnrollAccountParams {
                forge: ForgeKind::GitHub,
                hostname: norm_host,
                method: AuthMethod::GitHubCli,
                info,
                secret_token: None,
                client_id: None,
                username: None,
                default_delivery_policy: None,
            },
            c.token(),
        )
        .await
    }

    async fn persist_enrolled_account(
        &self,
        params: EnrollAccountParams,
        cancel: &CancellationToken,
    ) -> Result<Account, CoreError> {
        let _acct_guard = self.account_write_lock.lock().await;
        self.ensure_not_shut_down()?;
        if cancel.is_cancelled() {
            return Err(CoreError::cancelled());
        }

        let now = self.clock.now();
        // Use the validated raw URL ONLY for AccountId generation (which hashes ?query into #q=...)
        // and secure CredentialStore storage; strip secrets BEFORE persisting Account to SQLite/StateStore.
        let id = AccountId::generate(
            &params.forge,
            &params.hostname,
            &params.info.user.id,
            params.method,
        );
        let url_has_secret = has_url_query_secret(&params.hostname);
        let stored_hostname = if url_has_secret {
            strip_url_secret_for_storage(&params.hostname)
        } else {
            params.hostname.clone()
        };

        let (position, credential_generation, existing_created_at, existing_delivery_policy) =
            self.state.preview_account_upsert(&id);
        let account = Account {
            id,
            forge: params.forge,
            method: params.method,
            platform: params.info.platform,
            hostname: stored_hostname,
            version: params.info.version,
            client_id: params.client_id,
            username: params.username,
            cli_identity: params.info.resolved_cli_identity,
            user: params.info.user,
            scopes: params.info.scopes,
            credential_generation,
            position,
            created_at: existing_created_at.unwrap_or(now),
            last_refreshed_at: Some(now),
            delivery_policy: existing_delivery_policy.or(params.default_delivery_policy),
        };

        // Store secrets first (token + tokenized resource URL), then SQLite, then authoritative StateStore.
        if let (Some(key), Some(token)) = (account.credential_key(), params.secret_token) {
            self.credentials.set_secret(&key, token).await?;
        }
        if url_has_secret {
            let url_key = account.url_credential_key();
            self.credentials
                .set_secret(&url_key, SecretString::from(params.hostname))
                .await?;
        }

        let to_save = account.clone();
        self.storage
            .run(move |s| s.upsert_account(&to_save))
            .await?;

        let stored = self.state.upsert_account(account);
        {
            let mut p = self.lock_power();
            p.next_poll_at.remove(&stored.id);
        }
        self.wake_scheduler(SchedulerWake::RescheduleOnly);
        Ok(stored)
    }

    /// Remove an account, its cached notifications, local filters, and stored credentials
    /// (including any isolated tokenized resource URL).
    pub async fn remove_account(&self, account_id: &AccountId) -> Result<bool, CoreError> {
        self.ensure_not_shut_down()?;
        let _acct_guard = self.account_write_lock.lock().await;
        self.ensure_not_shut_down()?;
        let Some(existing_acct) = self.state.find_account(account_id) else {
            return Ok(false);
        };

        // Strict lock hierarchy (`account_write_lock` -> `per_account_persist_lock`): ensures no
        // overlapping sync/action SQLite write can race with `DELETE FROM accounts` FK cascade.
        let persist_lock = self.per_account_persist_lock(account_id);
        {
            let _persist_guard = persist_lock.lock().await;
            let aid = account_id.clone();
            self.storage.run(move |s| s.delete_account(&aid)).await?;
            self.state.remove_account(account_id);
        }
        drop(persist_lock);

        if let Some(key) = existing_acct.credential_key()
            && let Err(err) = self.credentials.delete_secret(&key).await
        {
            warn!(account = %account_id, error = %err, "failed to delete stored credential on account removal");
        }
        if has_http_scheme_ignore_ascii_case(&existing_acct.hostname)
            || existing_acct.has_isolated_url_secret()
        {
            let url_key = existing_acct.url_credential_key();
            if let Err(err) = self.credentials.delete_secret(&url_key).await
                && err.kind != ErrorKind::CredentialStoreUnavailable
            {
                warn!(account = %account_id, error = %err, "failed to delete stored secret URL on account removal");
            }
        }
        {
            let mut p = self.lock_power();
            p.server_poll_intervals.remove(account_id);
            p.last_poll_at.remove(account_id);
            p.next_poll_at.remove(account_id);
        }
        {
            let mut inflight = self.lock_in_flight_syncs();
            if let Some(entry) = inflight.get_mut(account_id) {
                entry.pending_force = false;
            }
        }
        self.persistence_locks.prune_if_unreferenced(account_id);
        Ok(true)
    }

    /// Promote an account to primary (index 0).
    pub async fn set_primary_account(&self, account_id: &AccountId) -> Result<(), CoreError> {
        self.ensure_not_shut_down()?;
        let _acct_guard = self.account_write_lock.lock().await;
        self.ensure_not_shut_down()?;
        let ordered = self
            .state
            .preview_primary_order(account_id)
            .ok_or_else(|| CoreError::not_found(format!("account '{account_id}' not found")))?;
        let to_save = ordered;
        self.storage
            .run(move |s| s.reorder_accounts(&to_save))
            .await?;
        self.state.set_primary_account(account_id);
        Ok(())
    }

    /// Update per-account badge & OS alert delivery policy (pass `None` to restore provider default).
    pub async fn set_account_delivery_policy(
        &self,
        account_id: &AccountId,
        policy: Option<AccountDeliveryPolicy>,
    ) -> Result<Account, CoreError> {
        self.ensure_not_shut_down()?;
        let _acct_guard = self.account_write_lock.lock().await;
        self.ensure_not_shut_down()?;
        let mut to_save = self
            .state
            .find_account(account_id)
            .ok_or_else(|| CoreError::not_found(format!("account '{account_id}' not found")))?;
        // When `None` is passed to restore defaults, honor custom adapters' overridden
        // `default_delivery_policy()` if it differs from the static fallback.
        let effective_policy = match policy {
            Some(p) => Some(p),
            None => self.registry.get(&to_save.forge).ok().and_then(|adapter| {
                let adapter_default = adapter.default_delivery_policy();
                let static_default = AccountDeliveryPolicy::default_for(&to_save.forge);
                (adapter_default != static_default).then_some(adapter_default)
            }),
        };
        to_save.delivery_policy.clone_from(&effective_policy);
        self.storage
            .run(move |s| s.upsert_account(&to_save))
            .await?;
        let updated = self
            .state
            .set_account_delivery_policy(account_id, effective_policy)
            .ok_or_else(|| CoreError::not_found(format!("account '{account_id}' not found")))?;
        Ok(updated)
    }

    /// Refresh user profile, server version, and granted scopes for one account WITHOUT
    /// rotating `credential_generation` or clearing active SSO/error state.
    pub async fn refresh_account_metadata(
        &self,
        account_id: &AccountId,
        cancel: Option<&CancellationToken>,
    ) -> Result<Account, CoreError> {
        self.ensure_not_shut_down()?;
        let acct = self
            .state
            .find_account(account_id)
            .ok_or_else(|| CoreError::not_found(format!("account '{account_id}' not found")))?;
        let c = self.scoped_cancel(cancel);
        if c.token().is_cancelled() {
            return Err(CoreError::cancelled());
        }
        let auth = self.resolve_account_auth(&acct).await?;
        let adapter = self.registry.get(&acct.forge)?;

        let info = adapter
            .fetch_authenticated_user(
                &AuthVerifyRequest {
                    forge: acct.forge.clone(),
                    hostname: acct.hostname.clone(),
                    method: acct.method,
                    auth,
                    client_id: acct.client_id.clone(),
                },
                c.token(),
            )
            .await?;

        let _acct_guard = self.account_write_lock.lock().await;
        self.ensure_not_shut_down()?;
        if c.token().is_cancelled() {
            return Err(CoreError::cancelled());
        }
        let mut latest = self
            .state
            .find_account(account_id)
            .ok_or_else(|| CoreError::not_found(format!("account '{account_id}' was removed")))?;
        latest.user = info.user;
        latest.platform = info.platform;
        latest.version = info.version;
        latest.scopes = info.scopes;
        if info.resolved_cli_identity.is_some() {
            latest.cli_identity = info.resolved_cli_identity;
        }
        latest.last_refreshed_at = Some(self.clock.now());

        let to_save = latest.clone();
        self.storage
            .run(move |s| s.upsert_account(&to_save))
            .await?;
        let updated = self
            .state
            .update_account_metadata(latest)
            .ok_or_else(|| CoreError::not_found(format!("account '{account_id}' was removed")))?;
        Ok(updated)
    }

    pub(super) async fn resolve_account_auth(
        &self,
        account: &Account,
    ) -> Result<ResolvedAuth, CoreError> {
        let inner_auth = if account.method == AuthMethod::GitHubCli {
            ResolvedAuth::GitHubCli {
                identity: account.cli_identity.clone(),
            }
        } else if account.method == AuthMethod::None {
            ResolvedAuth::None
        } else {
            let key = account.credential_key().ok_or_else(|| {
                CoreError::new(ErrorKind::BadCredentials, "missing credential key")
            })?;
            let secret = self.credentials.get_secret(&key).await?.ok_or_else(|| {
                CoreError::new(
                    ErrorKind::BadCredentials,
                    "stored credential not found; sign in again",
                )
            })?;
            let req_mode = self.registry.get(&account.forge).map_or_else(
                |_| account.forge.credential_requirement(),
                |a| a.descriptor().credential_requirement,
            );
            let has_username = account
                .username
                .as_deref()
                .is_some_and(|u| !u.trim().is_empty());
            let needs_basic = match req_mode {
                CredentialRequirement::BasicRequired => true,
                CredentialRequirement::TokenWithOptionalUsername
                | CredentialRequirement::Optional => has_username,
                CredentialRequirement::TokenRequired | _ => false,
            };
            if needs_basic {
                ResolvedAuth::Basic {
                    username: account.username.clone().unwrap_or_default(),
                    token: secret,
                }
            } else {
                ResolvedAuth::Token(secret)
            }
        };

        // If the persisted hostname is a secret-free HTTP(S) URL, resolve any isolated
        // secret-bearing resource URL from `CredentialStore` and wrap in `WithResourceUrl`.
        if !has_url_query_secret(&account.hostname)
            && has_http_scheme_ignore_ascii_case(&account.hostname)
        {
            let url_key = account.url_credential_key();
            let requires_url_secret = account.has_isolated_url_secret();
            match self.credentials.get_secret(&url_key).await {
                Ok(Some(url)) => {
                    return Ok(ResolvedAuth::WithResourceUrl {
                        url,
                        auth: Box::new(inner_auth),
                    });
                }
                Ok(None) if requires_url_secret => {
                    return Err(CoreError::new(
                        ErrorKind::BadCredentials,
                        "stored secret resource URL not found; sign in again",
                    ));
                }
                Ok(None) => {}
                Err(err)
                    if !requires_url_secret
                        && err.kind == ErrorKind::CredentialStoreUnavailable
                        && account.method == AuthMethod::None => {}
                Err(err) => return Err(err),
            }
        }

        Ok(inner_auth)
    }

    /// Migrate any legacy SQLite account rows whose `hostname` still contains a URL query/userinfo
    /// secret into `CredentialStore` under `account.url_credential_key()`, stripping `hostname`
    /// and persisting the sanitized row back to SQLite and `StateStore`.
    ///
    /// Runs at most once during [`CoreEngine::start`] on the caller's full async Tokio runtime
    /// (avoiding nested runtimes or OS threads that break Linux `secret-service` / `zbus` I/O).
    pub(super) async fn migrate_legacy_url_secrets(&self) {
        if self.legacy_url_migration_done.swap(true, Ordering::AcqRel) {
            return;
        }

        let _acct_guard = self.account_write_lock.lock().await;
        if self.lifecycle_state() == LifecycleState::ShutDown {
            return;
        }

        let pending: Vec<Account> = self
            .state
            .accounts()
            .into_iter()
            .filter(|acct| has_url_query_secret(&acct.hostname))
            .collect();
        if pending.is_empty() {
            return;
        }

        for mut acct in pending {
            if self.lifecycle_state() == LifecycleState::ShutDown {
                break;
            }
            let key = acct.url_credential_key();
            let raw_url = acct.hostname.clone();
            match self
                .credentials
                .set_secret(&key, SecretString::from(raw_url))
                .await
            {
                Ok(()) => {
                    let sanitized = strip_url_secret_for_storage(&acct.hostname);
                    acct.hostname.clone_from(&sanitized);
                    let to_save = acct.clone();
                    if let Err(err) = self.storage.run(move |s| s.upsert_account(&to_save)).await {
                        warn!(
                            account = %acct.id,
                            error = %err,
                            "failed to persist migrated secret-stripped account hostname to SQLite"
                        );
                    }
                    self.state.update_account_hostname(&acct.id, sanitized);
                }
                Err(err) => {
                    warn!(
                        account = %acct.id,
                        error = %err,
                        "could not migrate legacy tokenized URL into credential store; retaining legacy row"
                    );
                }
            }
        }
    }
}
