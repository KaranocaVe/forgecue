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

#![forbid(unsafe_code)]

#[cfg(feature = "git-forges")]
pub mod bitbucket;
#[cfg(feature = "git-forges")]
pub mod bitbucket_dc;
pub mod common;
#[cfg(feature = "trackers")]
pub mod discourse;
#[cfg(feature = "feed")]
pub mod feed;
#[cfg(feature = "git-forges")]
pub mod gerrit;
#[cfg(feature = "git-forges")]
pub mod gitcode;
#[cfg(feature = "git-forges")]
pub mod gitea;
#[cfg(feature = "git-forges")]
pub mod gitee;
pub mod github;
#[cfg(feature = "git-forges")]
pub mod gitlab;
#[cfg(feature = "push-relays")]
pub mod gotify;
pub mod http;
#[cfg(feature = "git-forges")]
pub mod huggingface;
#[cfg(feature = "trackers")]
pub mod linear;
#[cfg(feature = "push-relays")]
pub mod ntfy;
#[cfg(any(feature = "git-forges", feature = "trackers", feature = "push-relays"))]
pub(crate) mod ops;
#[cfg(feature = "trackers")]
pub mod sentry;
pub mod traits;

#[cfg(any(
    feature = "git-forges",
    feature = "trackers",
    feature = "push-relays",
    feature = "feed"
))]
use std::sync::Arc;

#[cfg(feature = "git-forges")]
pub use bitbucket::BitbucketAdapter;
#[cfg(feature = "git-forges")]
pub use bitbucket_dc::BitbucketDataCenterAdapter;
#[cfg(feature = "trackers")]
pub use discourse::DiscourseAdapter;
#[cfg(feature = "feed")]
pub use feed::FeedAdapter;
#[cfg(feature = "git-forges")]
pub use gerrit::GerritAdapter;
#[cfg(feature = "git-forges")]
pub use gitcode::GitCodeAdapter;
#[cfg(feature = "git-forges")]
pub use gitea::GiteaAdapter;
#[cfg(feature = "git-forges")]
pub use gitee::GiteeAdapter;
#[cfg(feature = "git-forges")]
pub use github::GitHubAdapter;
pub use github::auth::{
    DeviceFlowPollOutcome, DeviceFlowSession, GitHubScopePreset, poll_device_flow_once,
    start_device_flow,
};
pub use github::cli::{DiscoveredGhCliAccount, list_gh_cli_accounts, resolve_gh_cli_token};
#[cfg(feature = "git-forges")]
pub use gitlab::GitLabAdapter;
#[cfg(feature = "push-relays")]
pub use gotify::GotifyAdapter;
pub use http::{
    FORGECUE_USER_AGENT, ForgeHttpClient, HttpClientConfig, RetryPolicy, ensure_same_origin,
};
#[cfg(feature = "git-forges")]
pub use huggingface::HuggingFaceAdapter;
#[cfg(feature = "trackers")]
pub use linear::LinearAdapter;
#[cfg(feature = "push-relays")]
pub use ntfy::{NtfyAdapter, parse_ntfy_topic_url};
#[cfg(feature = "trackers")]
pub use sentry::SentryAdapter;
pub use traits::{
    AccountWebUrls, ActionOutcome, AdapterRegistry, AuthVerifyRequest, AuthenticatedAccountInfo,
    ForgeAdapter, ListNotificationsOptions, ListNotificationsOutcome, ResolvedAuth,
    UrlResolveIntent,
};

/// Curated HTTP, URL-normalization, SSRF-guard, and error-classification helpers for
/// authoring custom third-party [`ForgeAdapter`] implementations without pulling `reqwest` directly.
pub mod adapter_kit {
    pub use crate::common::{deserialize_id_to_string, truncate_chars, validate_non_empty_token};
    pub use crate::http::{
        FORGECUE_USER_AGENT, ForgeHttpClient, HttpClientConfig, MAX_ERROR_JSON_BYTES,
        MAX_LIST_JSON_BYTES, MAX_METADATA_JSON_BYTES, RetryPolicy, append_path_segments,
        classify_http_error, ensure_same_origin, has_http_scheme_ignore_ascii_case,
        insert_auth_header, insert_sensitive_header, normalize_http_resource_url,
        normalize_instance_origin, normalize_service_base_url, parse_next_link_header,
        parse_safe_web_url, read_bytes_bounded, read_error_json_or_cancel, read_json_bounded,
        sanitize_remote_message, validate_path_segment,
    };
    pub use reqwest::header::{self, HeaderMap, HeaderName, HeaderValue};
    pub use reqwest::{Method, Response, StatusCode};
}

/// Build an [`AdapterRegistry`] pre-populated with all enabled built-in notification source adapters.
#[allow(unused_mut)]
pub fn default_registry(http: &ForgeHttpClient) -> AdapterRegistry {
    let mut reg = AdapterRegistry::new();
    #[cfg(feature = "git-forges")]
    {
        reg.register(Arc::new(GitHubAdapter::new(http.clone())));
        reg.register(Arc::new(GitLabAdapter::new(http.clone())));
        reg.register(Arc::new(GiteaAdapter::new(http.clone())));
        reg.register(Arc::new(BitbucketAdapter::new(http.clone())));
        reg.register(Arc::new(BitbucketDataCenterAdapter::new(http.clone())));
        reg.register(Arc::new(GiteeAdapter::new(http.clone())));
        reg.register(Arc::new(GitCodeAdapter::new(http.clone())));
        reg.register(Arc::new(HuggingFaceAdapter::new(http.clone())));
        reg.register(Arc::new(GerritAdapter::new(http.clone())));
    }
    #[cfg(feature = "trackers")]
    {
        reg.register(Arc::new(LinearAdapter::new(http.clone())));
        reg.register(Arc::new(DiscourseAdapter::new(http.clone())));
        reg.register(Arc::new(SentryAdapter::new(http.clone())));
    }
    #[cfg(feature = "push-relays")]
    {
        reg.register(Arc::new(GotifyAdapter::new(http.clone())));
        reg.register(Arc::new(NtfyAdapter::new(http.clone())));
    }
    #[cfg(feature = "feed")]
    {
        reg.register(Arc::new(FeedAdapter::new(http.clone())));
    }
    let _ = http;
    reg
}
