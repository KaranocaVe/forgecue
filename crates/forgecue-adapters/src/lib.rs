//! Hardened HTTP transport and built-in Git forge adapters for ForgeCue.
//!
//! Built-in adapters:
//! - [`GitHubAdapter`]: GitHub Cloud, Enterprise Cloud Data Residency (`*.ghe.com`), and GHES
//! - [`GitLabAdapter`]: GitLab Cloud and Self-Managed
//! - [`GiteaAdapter`]: Gitea, Forgejo, and Codeberg
//! - [`BitbucketAdapter`]: Bitbucket Cloud (Atlassian GraphQL Gateway)

pub mod bitbucket;
pub mod gitea;
pub mod github;
pub mod gitlab;
pub mod http;
pub mod traits;

use std::sync::Arc;

pub use bitbucket::BitbucketAdapter;
pub use gitea::GiteaAdapter;
pub use github::GitHubAdapter;
pub use github::auth::{
    DeviceFlowPollOutcome, DeviceFlowSession, GitHubScopePreset, poll_device_flow_once,
    start_device_flow,
};
pub use github::cli::{DiscoveredGhCliAccount, list_gh_cli_accounts, resolve_gh_cli_token};
pub use gitlab::GitLabAdapter;
pub use http::{FORGECUE_USER_AGENT, ForgeHttpClient, RetryPolicy, ensure_same_origin};
pub use traits::{
    AccountWebUrls, ActionOutcome, AdapterRegistry, AuthVerifyRequest, AuthenticatedAccountInfo,
    ForgeAdapter, ListNotificationsOptions, ListNotificationsOutcome, ResolvedAuth,
    UrlResolveIntent,
};

/// Build an [`AdapterRegistry`] pre-populated with all 4 built-in forge adapters.
pub fn default_registry(http: ForgeHttpClient) -> AdapterRegistry {
    let mut reg = AdapterRegistry::new();
    reg.register(Arc::new(GitHubAdapter::new(http.clone())));
    reg.register(Arc::new(GitLabAdapter::new(http.clone())));
    reg.register(Arc::new(GiteaAdapter::new(http.clone())));
    reg.register(Arc::new(BitbucketAdapter::new(http)));
    reg
}
