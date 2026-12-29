//! Account management & authentication API facade.

use std::sync::Arc;

use forgecue_core::CoreEngine;

use crate::{
    Account, AccountDeliveryPolicy, AccountId, CancellationToken, DeviceFlowPollResult,
    DeviceFlowSession, DiscoveredGhCliAccount, ForgeCueError, ForgeKind, GitHubCliIdentity,
    GitHubScopePreset, SecretToken,
};

/// Account management & authentication API.
#[derive(Debug, Clone, Copy)]
pub struct AccountsApi<'a> {
    inner: &'a Arc<CoreEngine>,
}

impl<'a> AccountsApi<'a> {
    pub(crate) const fn new(inner: &'a Arc<CoreEngine>) -> Self {
        Self { inner }
    }

    /// List all enrolled accounts in display order (index 0 = primary).
    #[must_use]
    pub fn list(&self) -> Vec<Account> {
        self.inner.list_accounts()
    }

    /// Look up a single account by [`AccountId`].
    #[must_use]
    pub fn get(&self, account_id: &AccountId) -> Option<Account> {
        self.inner.get_account(account_id)
    }

    /// Enroll or re-authenticate an account using a token, Basic Auth, or empty token for public sources.
    pub async fn add_personal_access_token(
        &self,
        forge: ForgeKind,
        hostname: &str,
        token: SecretToken,
        username: Option<String>,
        cancel: Option<&CancellationToken>,
    ) -> Result<Account, ForgeCueError> {
        self.inner
            .add_account_pat(forge, hostname, token, username, cancel)
            .await
    }

    /// Enroll a public (unauthenticated) source such as an Atom/RSS feed or public ntfy topic.
    pub async fn add_public(
        &self,
        forge: ForgeKind,
        hostname: &str,
        cancel: Option<&CancellationToken>,
    ) -> Result<Account, ForgeCueError> {
        self.inner.add_account_public(forge, hostname, cancel).await
    }

    /// Begin GitHub OAuth Device Flow using a caller-configured OAuth App Client ID.
    pub async fn start_github_device_flow(
        &self,
        hostname: &str,
        client_id: &str,
        preset: GitHubScopePreset,
        cancel: Option<&CancellationToken>,
    ) -> Result<DeviceFlowSession, ForgeCueError> {
        self.inner
            .start_github_device_flow(hostname, client_id, preset, cancel)
            .await
    }

    /// Poll a GitHub OAuth Device Flow session once.
    ///
    /// Returns [`DeviceFlowPollResult::Authorized`] once authorized, or
    /// [`DeviceFlowPollResult::Pending`] with the next polling delay while awaiting user approval.
    pub async fn poll_github_device_flow(
        &self,
        session: &mut DeviceFlowSession,
        is_custom_app: bool,
        cancel: Option<&CancellationToken>,
    ) -> Result<DeviceFlowPollResult, ForgeCueError> {
        self.inner
            .poll_github_device_flow(session, is_custom_app, cancel)
            .await
    }

    /// Discover authenticated accounts from a local GitHub CLI (`gh`) installation.
    pub async fn discover_github_cli_accounts(
        &self,
        hostname: &str,
        cancel: Option<&CancellationToken>,
    ) -> Result<Vec<DiscoveredGhCliAccount>, ForgeCueError> {
        self.inner
            .discover_github_cli_accounts(hostname, cancel)
            .await
    }

    /// Enroll an account authenticated dynamically via GitHub CLI (`gh`).
    pub async fn add_github_cli(
        &self,
        hostname: &str,
        identity: Option<GitHubCliIdentity>,
        cancel: Option<&CancellationToken>,
    ) -> Result<Account, ForgeCueError> {
        self.inner
            .add_account_github_cli(hostname, identity, cancel)
            .await
    }

    /// Remove an enrolled account, wiping its stored credential and cached notifications.
    pub async fn remove(&self, account_id: &AccountId) -> Result<bool, ForgeCueError> {
        self.inner.remove_account(account_id).await
    }

    /// Promote an account to primary (position 0).
    pub async fn set_primary(&self, account_id: &AccountId) -> Result<(), ForgeCueError> {
        self.inner.set_primary_account(account_id).await
    }

    /// Update per-account badge inclusion & OS alert delivery policy (`None` restores defaults).
    pub async fn set_delivery_policy(
        &self,
        account_id: &AccountId,
        policy: Option<AccountDeliveryPolicy>,
    ) -> Result<Account, ForgeCueError> {
        self.inner
            .set_account_delivery_policy(account_id, policy)
            .await
    }

    /// Refresh user profile, server version, and granted OAuth scopes for an account.
    pub async fn refresh_metadata(
        &self,
        account_id: &AccountId,
        cancel: Option<&CancellationToken>,
    ) -> Result<Account, ForgeCueError> {
        self.inner
            .refresh_account_metadata(account_id, cancel)
            .await
    }
}
