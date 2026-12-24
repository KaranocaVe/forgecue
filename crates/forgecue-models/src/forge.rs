//! Forge identifiers, deployment platforms, authentication methods, and capability discovery.

use std::fmt;
use std::str::FromStr;

use schemars::JsonSchema;
use semver::Version;
use serde::{Deserialize, Serialize};

/// Supported Git forge ecosystems.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum ForgeKind {
    #[serde(rename = "github")]
    GitHub,
    #[serde(rename = "gitlab")]
    GitLab,
    #[serde(rename = "gitea")]
    Gitea,
    #[serde(rename = "bitbucket")]
    Bitbucket,
}

impl ForgeKind {
    /// All built-in forges in display order.
    pub const ALL: [Self; 4] = [Self::GitHub, Self::Gitea, Self::Bitbucket, Self::GitLab];

    /// Canonical lowercase identifier.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::GitHub => "github",
            Self::GitLab => "gitlab",
            Self::Gitea => "gitea",
            Self::Bitbucket => "bitbucket",
        }
    }

    /// Human-readable brand name.
    pub const fn display_name(self) -> &'static str {
        match self {
            Self::GitHub => "GitHub",
            Self::GitLab => "GitLab",
            Self::Gitea => "Gitea",
            Self::Bitbucket => "Bitbucket",
        }
    }

    /// Default public cloud hostname if applicable.
    pub const fn default_hostname(self) -> Option<&'static str> {
        match self {
            Self::GitHub => Some("github.com"),
            Self::GitLab => Some("gitlab.com"),
            Self::Gitea => None,
            Self::Bitbucket => Some("bitbucket.org"),
        }
    }
}

impl fmt::Display for ForgeKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for ForgeKind {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_lowercase().as_str() {
            "github" | "gh" => Ok(Self::GitHub),
            "gitlab" | "gl" => Ok(Self::GitLab),
            "gitea" | "forgejo" | "codeberg" => Ok(Self::Gitea),
            "bitbucket" | "bb" => Ok(Self::Bitbucket),
            other => Err(format!("unknown forge '{other}'")),
        }
    }
}

/// Specific deployment flavor of a forge instance.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub enum PlatformKind {
    #[serde(rename = "GitHub Cloud")]
    GitHubCloud,
    #[serde(rename = "GitHub Enterprise Cloud with Data Residency")]
    GitHubEnterpriseCloudDataResidency,
    #[serde(rename = "GitHub Enterprise Server")]
    GitHubEnterpriseServer,
    #[serde(rename = "GitLab Cloud")]
    GitLabCloud,
    #[serde(rename = "GitLab Self-Managed")]
    GitLabSelfManaged,
    #[serde(rename = "Gitea")]
    Gitea,
    #[serde(rename = "Forgejo")]
    Forgejo,
    #[serde(rename = "Bitbucket Cloud")]
    BitbucketCloud,
}

impl PlatformKind {
    /// Detect platform flavor from forge kind and normalized hostname.
    pub fn detect(forge: ForgeKind, hostname: &str) -> Self {
        let lower = hostname.trim().to_ascii_lowercase();
        let without_scheme = lower
            .strip_prefix("https://")
            .or_else(|| lower.strip_prefix("http://"))
            .unwrap_or(&lower);
        let authority = without_scheme
            .split(['/', '?', '#'])
            .next()
            .unwrap_or(without_scheme);
        let bare_host = if authority.starts_with('[') {
            authority
                .find(']')
                .map_or(authority, |end| &authority[..=end])
        } else {
            authority.split(':').next().unwrap_or(authority)
        };

        match forge {
            ForgeKind::GitHub => {
                if bare_host == "github.com" || bare_host.ends_with(".github.com") {
                    Self::GitHubCloud
                } else if bare_host == "ghe.com" || bare_host.ends_with(".ghe.com") {
                    Self::GitHubEnterpriseCloudDataResidency
                } else {
                    Self::GitHubEnterpriseServer
                }
            }
            ForgeKind::GitLab => {
                if bare_host == "gitlab.com" {
                    Self::GitLabCloud
                } else {
                    Self::GitLabSelfManaged
                }
            }
            ForgeKind::Gitea => {
                if bare_host == "codeberg.org" || bare_host.ends_with(".codeberg.org") {
                    Self::Forgejo
                } else {
                    Self::Gitea
                }
            }
            ForgeKind::Bitbucket => Self::BitbucketCloud,
        }
    }

    pub const fn display_name(self) -> &'static str {
        match self {
            Self::GitHubCloud => "GitHub Cloud",
            Self::GitHubEnterpriseCloudDataResidency => {
                "GitHub Enterprise Cloud with Data Residency"
            }
            Self::GitHubEnterpriseServer => "GitHub Enterprise Server",
            Self::GitLabCloud => "GitLab Cloud",
            Self::GitLabSelfManaged => "GitLab Self-Managed",
            Self::Gitea => "Gitea",
            Self::Forgejo => "Forgejo",
            Self::BitbucketCloud => "Bitbucket Cloud",
        }
    }
}

impl fmt::Display for PlatformKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.display_name())
    }
}

/// Authentication mechanism used by an enrolled account.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub enum AuthMethod {
    #[serde(rename = "OAuth Device Flow")]
    OAuthDeviceFlow,
    #[serde(rename = "Custom OAuth App")]
    CustomOAuthApp,
    #[serde(rename = "GitHub CLI")]
    GitHubCli,
    #[serde(rename = "Personal Access Token")]
    PersonalAccessToken,
}

impl AuthMethod {
    /// Migrate legacy Gitify auth method strings cleanly.
    pub fn from_legacy_label(label: &str) -> Option<Self> {
        match label.trim() {
            "OAuth Device Flow" | "Gitify OAuth App" | "GitHub App" => Some(Self::OAuthDeviceFlow),
            "Custom OAuth App" | "OAuth App" => Some(Self::CustomOAuthApp),
            "GitHub CLI" => Some(Self::GitHubCli),
            "Personal Access Token" | "Atlassian API Token" => Some(Self::PersonalAccessToken),
            _ => None,
        }
    }

    pub const fn display_name(self) -> &'static str {
        match self {
            Self::OAuthDeviceFlow => "OAuth Device Flow",
            Self::CustomOAuthApp => "Custom OAuth App",
            Self::GitHubCli => "GitHub CLI",
            Self::PersonalAccessToken => "Personal Access Token",
        }
    }

    pub const fn compact_label(self) -> &'static str {
        match self {
            Self::OAuthDeviceFlow => "OAuth",
            Self::CustomOAuthApp => "Custom OAuth",
            Self::GitHubCli => "CLI",
            Self::PersonalAccessToken => "PAT",
        }
    }
}

impl fmt::Display for AuthMethod {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.display_name())
    }
}

/// Unified forge capabilities exposed per account for CLI, SDK, and GUI gating.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ForgeCapabilities {
    /// Supports distinct `DELETE` / mark-as-done separate from mark-as-read.
    pub mark_as_done: bool,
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

/// Version-gated GitHub GraphQL schema capabilities matching Gitify v8.4.0.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct GitHubGraphQlCapabilities {
    pub stacked_pull_requests: bool,
    pub answered_discussion: bool,
    pub sub_issues: bool,
    pub issue_fields: bool,
    pub issue_statuses: bool,
}

impl GitHubGraphQlCapabilities {
    /// Compute gated GraphQL capabilities for a GitHub platform and optional GHES version.
    pub fn for_github(platform: PlatformKind, version: Option<&str>) -> Self {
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

/// Compute unified `ForgeCapabilities` for a forge/platform/version combination.
pub fn compute_capabilities(
    forge: ForgeKind,
    platform: PlatformKind,
    version: Option<&str>,
) -> ForgeCapabilities {
    match forge {
        ForgeKind::GitHub => {
            let mark_as_done = match platform {
                PlatformKind::GitHubCloud | PlatformKind::GitHubEnterpriseCloudDataResidency => {
                    true
                }
                _ => version
                    .and_then(parse_semver_lenient)
                    .is_some_and(|v| v >= Version::new(3, 13, 0)),
            };
            ForgeCapabilities {
                mark_as_done,
                unsubscribe_thread: true,
                detailed_enrichment: true,
                participating_filter: true,
                oauth_scopes: true,
                device_flow_auth: true,
                cli_auth: true,
                batch_mark_as_read: false,
                github_graphql: Some(GitHubGraphQlCapabilities::for_github(platform, version)),
            }
        }
        ForgeKind::GitLab => ForgeCapabilities {
            mark_as_done: false,
            unsubscribe_thread: false,
            detailed_enrichment: false,
            participating_filter: false,
            oauth_scopes: true,
            device_flow_auth: false,
            cli_auth: false,
            batch_mark_as_read: false,
            github_graphql: None,
        },
        ForgeKind::Gitea => ForgeCapabilities {
            mark_as_done: false,
            unsubscribe_thread: false,
            detailed_enrichment: false,
            participating_filter: false,
            oauth_scopes: false,
            device_flow_auth: false,
            cli_auth: false,
            batch_mark_as_read: false,
            github_graphql: None,
        },
        ForgeKind::Bitbucket => ForgeCapabilities {
            mark_as_done: false,
            unsubscribe_thread: false,
            detailed_enrichment: false,
            participating_filter: false,
            oauth_scopes: false,
            device_flow_auth: false,
            cli_auth: false,
            batch_mark_as_read: true,
            github_graphql: None,
        },
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn github_ghes_version_gates_match_upstream() {
        let caps_311 = compute_capabilities(
            ForgeKind::GitHub,
            PlatformKind::GitHubEnterpriseServer,
            Some("3.11.9"),
        );
        assert!(!caps_311.mark_as_done);
        let gql_311 = caps_311.github_graphql.as_ref();
        assert!(gql_311.is_some_and(|g| !g.answered_discussion && !g.sub_issues));

        let caps_313 = compute_capabilities(
            ForgeKind::GitHub,
            PlatformKind::GitHubEnterpriseServer,
            Some("3.13.0"),
        );
        assert!(caps_313.mark_as_done);
        let gql_313 = caps_313.github_graphql.as_ref();
        assert!(gql_313.is_some_and(|g| g.answered_discussion && !g.sub_issues));

        let caps_323 = compute_capabilities(
            ForgeKind::GitHub,
            PlatformKind::GitHubEnterpriseServer,
            Some("3.23"),
        );
        let gql_323 = caps_323.github_graphql.as_ref();
        assert!(gql_323.is_some_and(|g| g.sub_issues && g.issue_fields && !g.issue_statuses));
    }

    #[test]
    fn platform_detection_handles_cloud_dr_and_self_hosted() {
        assert_eq!(
            PlatformKind::detect(ForgeKind::GitHub, "github.com"),
            PlatformKind::GitHubCloud
        );
        assert_eq!(
            PlatformKind::detect(ForgeKind::GitHub, "acme.ghe.com"),
            PlatformKind::GitHubEnterpriseCloudDataResidency
        );
        assert_eq!(
            PlatformKind::detect(ForgeKind::GitHub, "git.corp.example"),
            PlatformKind::GitHubEnterpriseServer
        );
        assert_eq!(
            PlatformKind::detect(ForgeKind::GitLab, "GITLAB.COM"),
            PlatformKind::GitLabCloud
        );
        assert_eq!(
            PlatformKind::detect(ForgeKind::Gitea, "codeberg.org"),
            PlatformKind::Forgejo
        );
    }
}
