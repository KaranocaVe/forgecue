//! Account enrollment, authentication flows, credential resolution, and metadata refresh.

use std::time::Duration;

use forgecue_adapters::{
    AccountWebUrls, AuthVerifyRequest, AuthenticatedAccountInfo, DeviceFlowPollOutcome,
    DeviceFlowSession, GitHubScopePreset, ResolvedAuth, poll_device_flow_once, start_device_flow,
};
use forgecue_models::{
    Account, AccountDeliveryPolicy, AccountId, AuthMethod, CoreError, CredentialRequirement,
    ErrorKind, ForgeCapabilities, ForgeKind, GitHubCliIdentity, ProviderDescriptor,
};
use secrecy::{ExposeSecret, SecretString};
use tokio_util::sync::CancellationToken;
use tracing::warn;

use super::CoreEngine;

struct EnrollAccountParams {
    forge: ForgeKind,
    hostname: String,
    method: AuthMethod,
    info: AuthenticatedAccountInfo,
    secret_token: Option<SecretString>,
    client_id: Option<String>,
    username: Option<String>,
}

impl CoreEngine {
    pub fn list_accounts(&self) -> Vec<Account> {
        self.state.accounts()
    }

    pub fn get_account(&self, account_id: &AccountId) -> Option<Account> {
        self.state.find_account(account_id)
    }

    pub fn account_capabilities(
        &self,
        account_id: &AccountId,
    ) -> Result<ForgeCapabilities, CoreError> {
        let acct = self
            .state
            .find_account(account_id)
            .ok_or_else(|| CoreError::not_found(format!("account '{account_id}' not found")))?;
        Ok(acct.capabilities())
    }

    pub fn providers(&self) -> Vec<ProviderDescriptor> {
        self.registry.descriptors()
    }

    pub fn account_web_urls(&self, account_id: &AccountId) -> Result<AccountWebUrls, CoreError> {
        let acct = self
            .state
            .find_account(account_id)
            .ok_or_else(|| CoreError::not_found(format!("account '{account_id}' not found")))?;
        let adapter = self.registry.get(acct.forge)?;
        Ok(adapter.account_web_urls(&acct))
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
        let adapter = self.registry.get(forge)?;
        let norm_host = adapter.validate_hostname(hostname)?;
        let req_mode = adapter.descriptor().credential_requirement;
        let token_non_empty = !token.expose_secret().trim().is_empty();

        let trimmed_username = username
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string);

        let (method, auth, secret_to_store) = match req_mode {
            CredentialRequirement::BasicRequired => {
                adapter.validate_token(token.expose_secret())?;
                let user = trimmed_username.clone().ok_or_else(|| {
                    CoreError::validation(format!(
                        "{} requires a username/email address",
                        forge.display_name()
                    ))
                })?;
                (
                    AuthMethod::PersonalAccessToken,
                    ResolvedAuth::Basic {
                        username: user,
                        token: token.clone(),
                    },
                    Some(token),
                )
            }
            CredentialRequirement::TokenRequired => {
                adapter.validate_token(token.expose_secret())?;
                (
                    AuthMethod::PersonalAccessToken,
                    ResolvedAuth::Token(token.clone()),
                    Some(token),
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
                (AuthMethod::PersonalAccessToken, resolved, Some(token))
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
                    (AuthMethod::PersonalAccessToken, resolved, Some(token))
                } else {
                    (AuthMethod::None, ResolvedAuth::None, None)
                }
            }
        };

        let c = self.scoped_cancel(cancel);
        let info = adapter
            .fetch_authenticated_user(
                &AuthVerifyRequest {
                    forge,
                    hostname: norm_host.clone(),
                    method,
                    auth,
                    client_id: None,
                },
                c.token(),
            )
            .await?;

        self.persist_enrolled_account(EnrollAccountParams {
            forge,
            hostname: norm_host,
            method,
            info,
            secret_token: secret_to_store,
            client_id: None,
            username: trimmed_username,
        })
        .await
    }

    /// Enroll a public (unauthenticated) source account such as an Atom/RSS feed or public ntfy topic.
    pub async fn add_account_public(
        &self,
        forge: ForgeKind,
        hostname: &str,
        cancel: Option<&CancellationToken>,
    ) -> Result<Account, CoreError> {
        let adapter = self.registry.get(forge)?;
        if adapter.descriptor().credential_requirement != CredentialRequirement::Optional {
            return Err(CoreError::validation(format!(
                "{} requires authentication credentials",
                forge.display_name()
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
        let c = self.scoped_cancel(cancel);
        start_device_flow(&self.http, hostname, client_id, preset, None, c.token()).await
    }

    /// Poll a GitHub OAuth Device Flow session once; returns `Pending` or enrolls and returns `Account`.
    pub async fn poll_github_device_flow(
        &self,
        session: &mut DeviceFlowSession,
        is_custom_app: bool,
        cancel: Option<&CancellationToken>,
    ) -> Result<Result<Account, Duration>, CoreError> {
        self.ensure_not_shut_down()?;
        let c = self.scoped_cancel(cancel);
        match poll_device_flow_once(&self.http, session, None, c.token()).await? {
            DeviceFlowPollOutcome::Pending { next_interval } => Ok(Err(next_interval)),
            DeviceFlowPollOutcome::Authorized { access_token, .. } => {
                let method = if is_custom_app {
                    AuthMethod::CustomOAuthApp
                } else {
                    AuthMethod::OAuthDeviceFlow
                };
                let adapter = self.registry.get(ForgeKind::GitHub)?;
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
                    .persist_enrolled_account(EnrollAccountParams {
                        forge: ForgeKind::GitHub,
                        hostname: session.hostname.clone(),
                        method,
                        info,
                        secret_token: Some(access_token),
                        client_id: Some(session.client_id.clone()),
                        username: None,
                    })
                    .await?;
                Ok(Ok(acct))
            }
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
        let adapter = self.registry.get(ForgeKind::GitHub)?;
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
            ForgeKind::GitHub,
            AuthMethod::GitHubCli,
            &info.scopes,
        );
        if !scopes.has_required {
            return Err(CoreError::new(
                ErrorKind::MissingScopes,
                "GitHub CLI token is missing notification access; run `gh auth refresh -s notifications`",
            ));
        }

        self.persist_enrolled_account(EnrollAccountParams {
            forge: ForgeKind::GitHub,
            hostname: norm_host,
            method: AuthMethod::GitHubCli,
            info,
            secret_token: None,
            client_id: None,
            username: None,
        })
        .await
    }

    async fn persist_enrolled_account(
        &self,
        params: EnrollAccountParams,
    ) -> Result<Account, CoreError> {
        let now = self.clock.now();
        let id = AccountId::generate(
            params.forge,
            &params.hostname,
            &params.info.user.id,
            params.method,
        );
        let account = Account {
            id,
            forge: params.forge,
            method: params.method,
            platform: params.info.platform,
            hostname: params.hostname,
            version: params.info.version,
            client_id: params.client_id,
            username: params.username,
            cli_identity: params.info.resolved_cli_identity,
            user: params.info.user,
            scopes: params.info.scopes,
            credential_generation: 1,
            position: 0,
            created_at: now,
            last_refreshed_at: Some(now),
            delivery_policy: None,
        };

        // Store secret first so SQLite never points to a missing credential
        if let (Some(key), Some(token)) = (account.credential_key(), params.secret_token) {
            self.credentials.set_secret(&key, token).await?;
        }

        let stored = self.state.upsert_account(account);
        let to_save = stored.clone();
        self.storage
            .run(move |s| s.upsert_account(&to_save))
            .await?;
        self.scheduler_notify.notify_one();
        Ok(stored)
    }

    /// Remove an account, its cached notifications, local filters, and stored credential.
    pub async fn remove_account(&self, account_id: &AccountId) -> Result<bool, CoreError> {
        self.ensure_not_shut_down()?;
        let existing = self.state.find_account(account_id);
        let Some(existing_acct) = existing else {
            return Ok(false);
        };

        let aid = account_id.clone();
        self.storage.run(move |s| s.delete_account(&aid)).await?;
        self.state.remove_account(account_id);

        if let Some(key) = existing_acct.credential_key()
            && let Err(err) = self.credentials.delete_secret(&key).await
        {
            warn!(account = %account_id, error = %err, "failed to delete stored credential on account removal");
        }
        if let Ok(mut p) = self.power.lock() {
            p.server_poll_intervals.remove(account_id);
        }
        if let Ok(mut pending) = self.pending_force_refresh.lock() {
            pending.remove(account_id);
        }
        Ok(true)
    }

    /// Promote an account to primary (index 0).
    pub async fn set_primary_account(&self, account_id: &AccountId) -> Result<(), CoreError> {
        self.ensure_not_shut_down()?;
        let ordered = self
            .state
            .set_primary_account(account_id)
            .ok_or_else(|| CoreError::not_found(format!("account '{account_id}' not found")))?;
        self.storage
            .run(move |s| s.reorder_accounts(&ordered))
            .await?;
        Ok(())
    }

    /// Update per-account badge & OS alert delivery policy (pass `None` to restore provider default).
    pub async fn set_account_delivery_policy(
        &self,
        account_id: &AccountId,
        policy: Option<AccountDeliveryPolicy>,
    ) -> Result<Account, CoreError> {
        self.ensure_not_shut_down()?;
        let updated = self
            .state
            .set_account_delivery_policy(account_id, policy)
            .ok_or_else(|| CoreError::not_found(format!("account '{account_id}' not found")))?;
        let to_save = updated.clone();
        self.storage
            .run(move |s| s.upsert_account(&to_save))
            .await?;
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
        let mut acct = self
            .state
            .find_account(account_id)
            .ok_or_else(|| CoreError::not_found(format!("account '{account_id}' not found")))?;
        let auth = self.resolve_account_auth(&acct).await?;
        let adapter = self.registry.get(acct.forge)?;
        let c = self.scoped_cancel(cancel);

        let info = adapter
            .fetch_authenticated_user(
                &AuthVerifyRequest {
                    forge: acct.forge,
                    hostname: acct.hostname.clone(),
                    method: acct.method,
                    auth,
                    client_id: acct.client_id.clone(),
                },
                c.token(),
            )
            .await?;

        acct.user = info.user;
        acct.platform = info.platform;
        acct.version = info.version;
        acct.scopes = info.scopes;
        if info.resolved_cli_identity.is_some() {
            acct.cli_identity = info.resolved_cli_identity;
        }
        acct.last_refreshed_at = Some(self.clock.now());

        let updated = self
            .state
            .update_account_metadata(acct)
            .ok_or_else(|| CoreError::not_found(format!("account '{account_id}' was removed")))?;
        let to_save = updated.clone();
        self.storage
            .run(move |s| s.upsert_account(&to_save))
            .await?;
        Ok(updated)
    }

    pub(super) async fn resolve_account_auth(
        &self,
        account: &Account,
    ) -> Result<ResolvedAuth, CoreError> {
        if account.method == AuthMethod::GitHubCli {
            return Ok(ResolvedAuth::GitHubCli {
                identity: account.cli_identity.clone(),
            });
        }
        if account.method == AuthMethod::None {
            return Ok(ResolvedAuth::None);
        }
        let key = account
            .credential_key()
            .ok_or_else(|| CoreError::new(ErrorKind::BadCredentials, "missing credential key"))?;
        let secret = self.credentials.get_secret(&key).await?.ok_or_else(|| {
            CoreError::new(
                ErrorKind::BadCredentials,
                "stored credential not found; sign in again",
            )
        })?;
        let needs_basic = account.forge.credential_requirement()
            == CredentialRequirement::BasicRequired
            || account
                .username
                .as_deref()
                .is_some_and(|u| !u.trim().is_empty());
        if needs_basic {
            Ok(ResolvedAuth::Basic {
                username: account.username.clone().unwrap_or_default(),
                token: secret,
            })
        } else {
            Ok(ResolvedAuth::Token(secret))
        }
    }
}
