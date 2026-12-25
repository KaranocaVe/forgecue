//! Hardened HTTP transport and built-in notification source adapters for ForgeCue.
//!
//! Built-in adapters (15 providers):
//! - **Git Forges**:
//!   - [`GitHubAdapter`] — GitHub Cloud, Enterprise Cloud Data Residency (`*.ghe.com`), and GHES
//!   - [`GitLabAdapter`] — GitLab Cloud and Self-Managed
//!   - [`GiteaAdapter`] — Gitea, Forgejo, and Codeberg
//!   - [`BitbucketAdapter`] — Bitbucket Cloud (Atlassian GraphQL Gateway)
//!   - [`BitbucketDataCenterAdapter`] — Bitbucket Data Center / Server (`/rest/api/1.0/inbox/pull-requests`)
//!   - [`GiteeAdapter`] — Gitee Cloud & Enterprise (OpenAPI v5)
//!   - [`GitCodeAdapter`] — GitCode (OpenAPI v5)
//!   - [`HuggingFaceAdapter`] — Hugging Face Hub (Models, Datasets, Spaces, Papers, Posts, Blogs)
//! - **Code Review**:
//!   - [`GerritAdapter`] — Gerrit Code Review (Attention Set REST API)
//! - **Issue Trackers**:
//!   - [`LinearAdapter`] — Linear (GraphQL Inbox)
//! - **Developer Communities**:
//!   - [`DiscourseAdapter`] — Discourse forums (`User-Api-Key` & Admin `Api-Key`)
//! - **Observability & Alerts**:
//!   - [`SentryAdapter`] — Sentry SaaS (multi-region) & Self-Hosted (`assigned:me` + remote resolve)
//! - **Push Relays & Feeds**:
//!   - [`GotifyAdapter`] — Gotify server inbox (`X-Gotify-Key`, remote delete)
//!   - [`NtfyAdapter`] — ntfy.sh & self-hosted topics (public, Bearer, Basic)
//!   - [`FeedAdapter`] — Atom 1.0, RSS 2.0, RSS 1.0 (RDF), and JSON Feed 1.1 (conditional HTTP 304)

pub mod bitbucket;
pub mod bitbucket_dc;
pub mod discourse;
pub mod feed;
pub mod gerrit;
pub mod gitcode;
pub mod gitea;
pub mod gitee;
pub mod github;
pub mod gitlab;
pub mod gotify;
pub mod http;
pub mod huggingface;
pub mod linear;
pub mod ntfy;
pub mod sentry;
pub mod traits;

use std::sync::Arc;

pub use bitbucket::BitbucketAdapter;
pub use bitbucket_dc::BitbucketDataCenterAdapter;
pub use discourse::DiscourseAdapter;
pub use feed::FeedAdapter;
pub use gerrit::GerritAdapter;
pub use gitcode::GitCodeAdapter;
pub use gitea::GiteaAdapter;
pub use gitee::GiteeAdapter;
pub use github::GitHubAdapter;
pub use github::auth::{
    DeviceFlowPollOutcome, DeviceFlowSession, GitHubScopePreset, poll_device_flow_once,
    start_device_flow,
};
pub use github::cli::{DiscoveredGhCliAccount, list_gh_cli_accounts, resolve_gh_cli_token};
pub use gitlab::GitLabAdapter;
pub use gotify::GotifyAdapter;
pub use http::{FORGECUE_USER_AGENT, ForgeHttpClient, RetryPolicy, ensure_same_origin};
pub use huggingface::HuggingFaceAdapter;
pub use linear::LinearAdapter;
pub use ntfy::{NtfyAdapter, parse_ntfy_topic_url};
pub use sentry::SentryAdapter;
pub use traits::{
    AccountWebUrls, ActionOutcome, AdapterRegistry, AuthVerifyRequest, AuthenticatedAccountInfo,
    ForgeAdapter, ListNotificationsOptions, ListNotificationsOutcome, ResolvedAuth,
    UrlResolveIntent,
};

/// Build an [`AdapterRegistry`] pre-populated with all 15 built-in notification source adapters.
pub fn default_registry(http: ForgeHttpClient) -> AdapterRegistry {
    let mut reg = AdapterRegistry::new();
    reg.register(Arc::new(GitHubAdapter::new(http.clone())));
    reg.register(Arc::new(GitLabAdapter::new(http.clone())));
    reg.register(Arc::new(GiteaAdapter::new(http.clone())));
    reg.register(Arc::new(BitbucketAdapter::new(http.clone())));
    reg.register(Arc::new(BitbucketDataCenterAdapter::new(http.clone())));
    reg.register(Arc::new(GiteeAdapter::new(http.clone())));
    reg.register(Arc::new(GitCodeAdapter::new(http.clone())));
    reg.register(Arc::new(HuggingFaceAdapter::new(http.clone())));
    reg.register(Arc::new(GerritAdapter::new(http.clone())));
    reg.register(Arc::new(LinearAdapter::new(http.clone())));
    reg.register(Arc::new(DiscourseAdapter::new(http.clone())));
    reg.register(Arc::new(SentryAdapter::new(http.clone())));
    reg.register(Arc::new(GotifyAdapter::new(http.clone())));
    reg.register(Arc::new(NtfyAdapter::new(http.clone())));
    reg.register(Arc::new(FeedAdapter::new(http)));
    reg
}
