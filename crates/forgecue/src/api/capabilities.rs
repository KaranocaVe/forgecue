//! Provider capability discovery, scope inspection, and account web URL API facade.

use std::sync::Arc;

use forgecue_core::CoreEngine;

use crate::{
    AccountId, AccountWebUrls, ForgeCapabilities, ForgeCueError, ForgeKind, OAuthScopeStatus,
    ProviderDescriptor,
};

/// Capability discovery & web shortcut URLs API.
#[derive(Debug, Clone, Copy)]
pub struct CapabilitiesApi<'a> {
    inner: &'a Arc<CoreEngine>,
}

impl<'a> CapabilitiesApi<'a> {
    pub(crate) const fn new(inner: &'a Arc<CoreEngine>) -> Self {
        Self { inner }
    }

    /// List self-describing [`ProviderDescriptor`]s for all registered notification source adapters.
    #[must_use]
    pub fn providers(&self) -> Vec<ProviderDescriptor> {
        self.inner.providers()
    }

    /// Look up the [`ProviderDescriptor`] for a specific [`ForgeKind`] (built-in or custom).
    #[must_use]
    pub fn provider(&self, forge: &ForgeKind) -> Option<ProviderDescriptor> {
        self.inner.provider(forge)
    }

    /// Discover supported notification & enrichment capabilities for an enrolled account.
    pub fn for_account(&self, account_id: &AccountId) -> Result<ForgeCapabilities, ForgeCueError> {
        self.inner.account_capabilities(account_id)
    }

    /// Evaluate OAuth/API scope sufficiency dynamically via the account's registered adapter.
    pub fn scope_status(&self, account_id: &AccountId) -> Result<OAuthScopeStatus, ForgeCueError> {
        self.inner.account_scope_status(account_id)
    }

    /// Build forge web shortcut URLs (profile, settings, issues, PRs, notifications) for an account.
    pub fn web_urls(&self, account_id: &AccountId) -> Result<AccountWebUrls, ForgeCueError> {
        self.inner.account_web_urls(account_id)
    }
}
