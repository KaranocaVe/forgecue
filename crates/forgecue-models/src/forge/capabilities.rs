//! Provider capability models, read-state ownership, done semantics, and version gating.

use std::fmt;

#[cfg(feature = "schema")]
use schemars::JsonSchema;
use semver::Version;
use serde::{Deserialize, Serialize};

use super::specs::builtin_spec;
use super::{ForgeKind, PlatformKind};

/// Side-effect classification of the `mark_as_done` action for a provider.
///
/// Separates non-destructive inbox triage from irreversible remote business-state mutations
/// so automatic actions (`mark_as_done_on_open`, `mark_all --done`) never accidentally
/// resolve production alerts or permanently destroy messages on self-hosted relays.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum DoneSemantics {
    /// Provider has no distinct done/dismiss action beyond mark-as-read.
    #[default]
    None,
    /// Non-destructive remote inbox archive (GitHub Done, Linear Archive, HuggingFace Delete notification, Gerrit remove from attention set).
    ArchiveInbox,
    /// Non-destructive local SQLite watermark dismiss (Bitbucket DC, Sentry default Done, ntfy, Feed).
    LocalDismiss,
    /// Irreversible remote deletion of the underlying message payload (Gotify `DELETE /message/{id}`).
    DeleteRemote,
}

impl DoneSemantics {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::ArchiveInbox => "archive_inbox",
            Self::LocalDismiss => "local_dismiss",
            Self::DeleteRemote => "delete_remote",
        }
    }

    /// True when this provider supports a distinct `mark_as_done` action beyond mark-as-read.
    pub const fn supports_mark_as_done(self) -> bool {
        !matches!(self, Self::None)
    }

    /// True when triggering `mark_as_done` destroys remote payloads or mutates external state.
    pub const fn is_destructive(self) -> bool {
        matches!(self, Self::DeleteRemote)
    }

    /// True when `mark_as_done` is safe for implicit/bulk flows (`mark_as_done_on_open`, `mark_all`).
    pub const fn is_safe_for_auto_done(self) -> bool {
        matches!(self, Self::ArchiveInbox | Self::LocalDismiss)
    }
}

impl fmt::Display for DoneSemantics {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Ownership model for notification read/dismiss state.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum ReadStateOwnership {
    /// Remote server owns unread/read state and accepts mark-read write-backs.
    #[default]
    Server,
    /// Remote source exposes a native inbox/queue/feed without server-side read bits;
    /// ForgeCue tracks per-item `(read_updated_at, dismissed_updated_at)` locally in SQLite
    /// and automatically resurfaces items whenever remote `updated_at` advances.
    LocalWatermark,
}

impl ReadStateOwnership {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Server => "server",
            Self::LocalWatermark => "local_watermark",
        }
    }
}

impl fmt::Display for ReadStateOwnership {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Credential inputs accepted when enrolling an account for a provider.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum CredentialRequirement {
    /// Access token or API key only (e.g., Bearer, Private-Token, X-Gotify-Key, Linear key).
    TokenRequired,
    /// Username/email + secret token/password (HTTP Basic Auth, e.g., Bitbucket Cloud).
    BasicRequired,
    /// Token required; optional username selects Basic Auth or admin header mode
    /// (e.g., Discourse `Api-Key`+`Api-Username` vs `User-Api-Key`; Gerrit Basic vs 3.13+ OAuth Bearer;
    /// Bitbucket Data Center Bearer PAT vs Basic).
    TokenWithOptionalUsername,
    /// Credentials optional (public feeds / public ntfy topics work unauthenticated;
    /// supplying a token enables Bearer auth, or Basic Auth if username is also set).
    Optional,
}

impl CredentialRequirement {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::TokenRequired => "token_required",
            Self::BasicRequired => "basic_required",
            Self::TokenWithOptionalUsername => "token_with_optional_username",
            Self::Optional => "optional",
        }
    }
}

/// Unified provider capabilities exposed per account for CLI, SDK, and GUI gating.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ForgeCapabilities {
    /// Whether read/dismiss state is owned by the remote server or local SQLite watermarks.
    #[serde(default)]
    pub read_state_ownership: ReadStateOwnership,
    /// Supports a distinct done/archive/dismiss/delete action beyond mark-as-read.
    pub mark_as_done: bool,
    /// Side-effect classification of `mark_as_done` (safe archive/dismiss vs destructive delete).
    #[serde(default)]
    pub done_semantics: DoneSemantics,
    /// Supports an explicit remote resolve action on external issues/alerts (e.g., Sentry Resolve).
    #[serde(default)]
    pub remote_resolve: bool,
    /// Supports ignoring/unsubscribing from a notification thread.
    pub unsubscribe_thread: bool,
    /// Supports secondary enrichment pass (GraphQL / REST details).
    pub detailed_enrichment: bool,
    /// Supports `participating=true` server-side filtering.
    pub participating_filter: bool,
    /// Supports OAuth scope inspection & validation.
    pub oauth_scopes: bool,
    /// Supports OAuth Device Flow sign-in.
    pub device_flow_auth: bool,
    /// Supports `gh` CLI authentication.
    pub cli_auth: bool,
    /// Supports native batch mark-as-read in a single API request.
    pub batch_mark_as_read: bool,
    /// GitHub-specific GraphQL schema feature gates (populated for GitHub accounts).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub github_graphql: Option<GitHubGraphQlCapabilities>,
}

impl ForgeCapabilities {
    /// Baseline capabilities for a server-backed provider supporting only mark-as-read.
    pub const fn for_server() -> Self {
        Self {
            read_state_ownership: ReadStateOwnership::Server,
            mark_as_done: false,
            done_semantics: DoneSemantics::None,
            remote_resolve: false,
            unsubscribe_thread: false,
            detailed_enrichment: false,
            participating_filter: false,
            oauth_scopes: false,
            device_flow_auth: false,
            cli_auth: false,
            batch_mark_as_read: false,
            github_graphql: None,
        }
    }

    /// Baseline capabilities for a local-watermark provider supporting local read + local dismiss.
    pub const fn for_local_watermark() -> Self {
        Self {
            read_state_ownership: ReadStateOwnership::LocalWatermark,
            mark_as_done: true,
            done_semantics: DoneSemantics::LocalDismiss,
            remote_resolve: false,
            unsubscribe_thread: false,
            detailed_enrichment: false,
            participating_filter: false,
            oauth_scopes: false,
            device_flow_auth: false,
            cli_auth: false,
            batch_mark_as_read: false,
            github_graphql: None,
        }
    }

    /// True when triggering `mark_as_done` destroys remote payloads or mutates external state.
    pub const fn is_destructive_done(&self) -> bool {
        self.done_semantics.is_destructive()
    }

    /// True when `mark_as_done` is safe for implicit/bulk flows (`mark_as_done_on_open`, `mark_all`).
    pub const fn is_safe_for_auto_done(&self) -> bool {
        self.done_semantics.is_safe_for_auto_done()
    }

    /// Enable or configure `mark_as_done` semantics, keeping `mark_as_done` strictly aligned.
    pub const fn with_done_semantics(mut self, semantics: DoneSemantics) -> Self {
        self.mark_as_done = semantics.supports_mark_as_done();
        self.done_semantics = semantics;
        self
    }

    /// Enable explicit remote issue/alert resolution (`resolve_notifications`).
    pub const fn with_remote_resolve(mut self, enabled: bool) -> Self {
        self.remote_resolve = enabled;
        self
    }

    /// Enable thread unsubscription.
    pub const fn with_unsubscribe(mut self, enabled: bool) -> Self {
        self.unsubscribe_thread = enabled;
        self
    }

    /// Enable secondary notification enrichment via `ForgeAdapter::enrich_notifications`.
    pub const fn with_detailed_enrichment(mut self, enabled: bool) -> Self {
        self.detailed_enrichment = enabled;
        self
    }

    /// Enable server-side `participating` filtering.
    pub const fn with_participating_filter(mut self, enabled: bool) -> Self {
        self.participating_filter = enabled;
        self
    }

    /// Enable native batch mark-as-read reporting.
    pub const fn with_batch_mark_as_read(mut self, enabled: bool) -> Self {
        self.batch_mark_as_read = enabled;
        self
    }
}

/// Version-gated GitHub GraphQL schema capabilities matching Gitify v8.4.0.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct GitHubGraphQlCapabilities {
    pub stacked_pull_requests: bool,
    pub answered_discussion: bool,
    pub sub_issues: bool,
    pub issue_fields: bool,
    pub issue_statuses: bool,
}

impl GitHubGraphQlCapabilities {
    /// Compute gated GraphQL capabilities for a GitHub platform and optional GHES version.
    pub fn for_github(platform: &PlatformKind, version: Option<&str>) -> Self {
        match platform {
            PlatformKind::GitHubCloud => Self {
                stacked_pull_requests: true,
                answered_discussion: true,
                sub_issues: true,
                issue_fields: true,
                issue_statuses: true,
            },
            PlatformKind::GitHubEnterpriseCloudDataResidency => Self {
                stacked_pull_requests: false,
                answered_discussion: true,
                sub_issues: true,
                issue_fields: true,
                issue_statuses: true,
            },
            _ => {
                let parsed = version.and_then(parse_semver_lenient);
                let gte = |major: u64, minor: u64, patch: u64| {
                    parsed
                        .as_ref()
                        .is_some_and(|v| *v >= Version::new(major, minor, patch))
                };
                Self {
                    stacked_pull_requests: false,
                    answered_discussion: gte(3, 12, 0),
                    sub_issues: gte(3, 17, 0),
                    issue_fields: gte(3, 23, 0),
                    issue_statuses: false,
                }
            }
        }
    }
}

/// Compute unified [`ForgeCapabilities`] for a provider/platform/version combination.
pub fn compute_capabilities(
    forge: &ForgeKind,
    platform: &PlatformKind,
    version: Option<&str>,
) -> ForgeCapabilities {
    let Some(spec) = builtin_spec(forge) else {
        return ForgeCapabilities::for_server();
    };

    let mut caps = spec.base_capabilities();
    if *forge == ForgeKind::GitHub {
        let supports_done = match platform {
            PlatformKind::GitHubCloud | PlatformKind::GitHubEnterpriseCloudDataResidency => true,
            _ => version
                .and_then(parse_semver_lenient)
                .is_some_and(|v| v >= Version::new(3, 13, 0)),
        };
        caps = caps.with_done_semantics(if supports_done {
            DoneSemantics::ArchiveInbox
        } else {
            DoneSemantics::None
        });
        caps.github_graphql = Some(GitHubGraphQlCapabilities::for_github(platform, version));
    }
    caps
}

/// Leniently parse versions such as `"3.13"`, `"3.13.4"`, `"v3.17.0-rc1"`, or `"latest"`.
pub fn parse_semver_lenient(raw: &str) -> Option<Version> {
    let trimmed = raw
        .trim()
        .strip_prefix(['v', 'V'])
        .unwrap_or_else(|| raw.trim());
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("latest") {
        return None;
    }
    if let Ok(v) = Version::parse(trimmed) {
        return Some(v);
    }
    let numeric_part = trimmed.split(['-', '+']).next().unwrap_or(trimmed);
    let segments: Vec<&str> = numeric_part.split('.').collect();
    if segments.is_empty() || segments.len() > 3 {
        return None;
    }
    let major = segments[0].parse::<u64>().ok()?;
    let minor = match segments.get(1) {
        Some(s) => s.parse::<u64>().ok()?,
        None => 0,
    };
    let patch = match segments.get(2) {
        Some(s) => s.parse::<u64>().ok()?,
        None => 0,
    };
    Some(Version::new(major, minor, patch))
}
