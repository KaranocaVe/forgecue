//! Account identity, authentication metadata, and OAuth scope validation.

use std::fmt;

use chrono::{DateTime, Utc};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use url::Url;

use crate::forge::{AuthMethod, ForgeCapabilities, ForgeKind, PlatformKind, compute_capabilities};
use crate::notification::Urgency;

/// Opaque deterministic identifier for an enrolled account.
///
/// Format: `<forge>:<normalized_origin_or_host>:<user_id>:<auth_method_slug>`
/// (never contains secret tokens).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct AccountId(String);

impl AccountId {
    /// Construct a deterministic account identifier from stable identity components.
    pub fn generate(forge: ForgeKind, hostname: &str, user_id: &str, method: AuthMethod) -> Self {
        let method_slug = match method {
            AuthMethod::OAuthDeviceFlow => "oauth",
            AuthMethod::CustomOAuthApp => "custom_oauth",
            AuthMethod::GitHubCli => "gh_cli",
            AuthMethod::PersonalAccessToken => "pat",
            AuthMethod::None => "public",
        };
        let norm_host = hostname.trim().trim_end_matches('/').to_ascii_lowercase();
        Self(format!(
            "{}:{}:{}:{}",
            forge.as_str(),
            norm_host,
            user_id.trim(),
            method_slug
        ))
    }

    /// Construct from an already-validated stored string.
    pub fn from_raw(id: impl Into<String>) -> Self {
        Self(id.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for AccountId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl AsRef<str> for AccountId {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

impl std::borrow::Borrow<str> for AccountId {
    fn borrow(&self) -> &str {
        &self.0
    }
}

impl From<String> for AccountId {
    fn from(value: String) -> Self {
        Self(value)
    }
}

/// Authenticated user profile for an enrolled account.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuthenticatedUser {
    pub id: String,
    pub login: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub avatar_url: Option<Url>,
}

/// Identity selector for GitHub CLI (`gh`) accounts.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum GitHubCliIdentity {
    Account { login: String },
    Environment,
}

/// Per-account delivery and badge policy controlling signal-to-noise aggregation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", default)]
pub struct AccountDeliveryPolicy {
    /// Include unread notifications from this account in global tray/badge counts.
    pub include_in_badge: bool,
    /// Emit OS desktop notifications & sound when new unread items arrive.
    pub notify_os: bool,
    /// Optional minimum urgency required to emit OS desktop notifications.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min_notify_urgency: Option<Urgency>,
}

impl Default for AccountDeliveryPolicy {
    fn default() -> Self {
        Self {
            include_in_badge: true,
            notify_os: true,
            min_notify_urgency: None,
        }
    }
}

impl AccountDeliveryPolicy {
    /// Provider-aware default delivery policy (`Feed` enters inbox quietly without OS popups).
    pub const fn default_for(forge: ForgeKind) -> Self {
        match forge {
            ForgeKind::Feed => Self {
                include_in_badge: true,
                notify_os: false,
                min_notify_urgency: None,
            },
            _ => Self {
                include_in_badge: true,
                notify_os: true,
                min_notify_urgency: None,
            },
        }
    }
}

/// Metadata describing an enrolled forge account.
///
/// Secrets are NEVER stored on `Account`; tokens live strictly in `CredentialStore`
/// (or are resolved live via `gh` CLI).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Account {
    pub id: AccountId,
    pub forge: ForgeKind,
    pub method: AuthMethod,
    pub platform: PlatformKind,
    /// Hostname or origin (for Gitea/Forgejo self-hosted instances with scheme/port).
    pub hostname: String,
    /// Server version (e.g. GHES `"3.17.0"`, `"latest"`, GitLab `"17.4.0"`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    /// Custom OAuth client ID (public identifier, not secret).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub client_id: Option<String>,
    /// Email / username for HTTP Basic Auth forges (Bitbucket Atlassian API Token).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub username: Option<String>,
    /// Pinned GitHub CLI identity (when `method == AuthMethod::GitHubCli`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cli_identity: Option<GitHubCliIdentity>,
    pub user: AuthenticatedUser,
    #[serde(default)]
    pub scopes: Vec<String>,
    /// Monotonic generation bumped on credential rotation / re-authentication.
    #[serde(default = "default_generation")]
    pub credential_generation: u64,
    /// Display position (0 = primary account).
    #[serde(default)]
    pub position: usize,
    pub created_at: DateTime<Utc>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_refreshed_at: Option<DateTime<Utc>>,
    /// Optional per-account override for badge inclusion and OS desktop alert delivery.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub delivery_policy: Option<AccountDeliveryPolicy>,
}

const fn default_generation() -> u64 {
    1
}

impl Account {
    /// Compute capabilities for this account.
    pub fn capabilities(&self) -> ForgeCapabilities {
        compute_capabilities(self.forge, self.platform, self.version.as_deref())
    }

    /// Effective delivery & badge policy (falling back to provider-appropriate defaults).
    pub fn effective_delivery_policy(&self) -> AccountDeliveryPolicy {
        self.delivery_policy
            .clone()
            .unwrap_or_else(|| AccountDeliveryPolicy::default_for(self.forge))
    }

    /// Evaluate OAuth/token scope completeness matching Gitify's rules.
    pub fn scope_status(&self) -> OAuthScopeStatus {
        evaluate_scopes(self.forge, self.method, &self.scopes)
    }

    /// Keyring key associated with this account's token (`None` for GitHub CLI or public accounts).
    pub fn credential_key(&self) -> Option<String> {
        match self.method {
            AuthMethod::GitHubCli | AuthMethod::None => None,
            _ => Some(format!("account:{}", self.id.as_str())),
        }
    }

    /// Normalized origin URL (`https://<hostname>` unless `hostname` already specifies `http(s)://`).
    pub fn origin_url(&self) -> String {
        let trimmed = self.hostname.trim().trim_end_matches('/');
        if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
            trimmed.to_string()
        } else {
            format!("https://{trimmed}")
        }
    }
}

/// Evaluation of an account's granted API scopes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OAuthScopeStatus {
    pub applicable: bool,
    pub has_required: bool,
    pub has_recommended: bool,
    pub has_alternate: bool,
    pub externally_managed_cli: bool,
    pub granted: Vec<String>,
    pub missing_required: Vec<String>,
    pub missing_recommended: Vec<String>,
}

/// Evaluate OAuth scope rules (exact Gitify semantics for GitHub PAT/OAuth/CLI + GitLab PAT).
pub fn evaluate_scopes(
    forge: ForgeKind,
    method: AuthMethod,
    granted: &[String],
) -> OAuthScopeStatus {
    let has = |scope: &str| granted.iter().any(|s| s.eq_ignore_ascii_case(scope));

    match forge {
        ForgeKind::GitHub => {
            if method == AuthMethod::GitHubCli {
                let can_read_notifications = has("notifications") || has("repo");
                let has_recommended = has("repo");
                let has_alternate = can_read_notifications && has("public_repo");
                let missing_required = if can_read_notifications {
                    Vec::new()
                } else {
                    vec!["notifications".to_string()]
                };
                let missing_recommended = if has_recommended {
                    Vec::new()
                } else {
                    vec!["repo".to_string()]
                };
                OAuthScopeStatus {
                    applicable: true,
                    has_required: can_read_notifications,
                    has_recommended,
                    has_alternate,
                    externally_managed_cli: true,
                    granted: granted.to_vec(),
                    missing_required,
                    missing_recommended,
                }
            } else {
                let required = ["notifications", "read:user"];
                let recommended = ["notifications", "read:user", "repo"];
                let alternate = ["notifications", "read:user", "public_repo"];

                let missing_required: Vec<String> = required
                    .iter()
                    .filter(|s| !has(s))
                    .map(|s| (*s).to_string())
                    .collect();
                let missing_recommended: Vec<String> = recommended
                    .iter()
                    .filter(|s| !has(s))
                    .map(|s| (*s).to_string())
                    .collect();
                let has_alternate = alternate.iter().all(|s| has(s));

                OAuthScopeStatus {
                    applicable: true,
                    has_required: missing_required.is_empty(),
                    has_recommended: missing_recommended.is_empty(),
                    has_alternate,
                    externally_managed_cli: false,
                    granted: granted.to_vec(),
                    missing_required,
                    missing_recommended,
                }
            }
        }
        ForgeKind::GitLab => {
            // GitLab PAT needs `api` (classic) or fine-grained todo+user permissions;
            // if `/personal_access_tokens/self` returned scopes, inspect `api` / `read_api`.
            let has_api = granted.is_empty() || has("api");
            let missing_required = if has_api {
                Vec::new()
            } else {
                vec!["api".to_string()]
            };
            OAuthScopeStatus {
                applicable: !granted.is_empty(),
                has_required: has_api,
                has_recommended: has_api,
                has_alternate: false,
                externally_managed_cli: false,
                granted: granted.to_vec(),
                missing_required,
                missing_recommended: Vec::new(),
            }
        }
        _ => OAuthScopeStatus {
            applicable: false,
            has_required: true,
            has_recommended: true,
            has_alternate: true,
            externally_managed_cli: false,
            granted: granted.to_vec(),
            missing_required: Vec::new(),
            missing_recommended: Vec::new(),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn github_cli_repo_scope_satisfies_required() {
        let scopes = vec!["repo".to_string(), "read:org".to_string()];
        let status = evaluate_scopes(ForgeKind::GitHub, AuthMethod::GitHubCli, &scopes);
        assert!(status.has_required);
        assert!(status.has_recommended);
        assert!(status.externally_managed_cli);
    }

    #[test]
    fn github_pat_requires_notifications_and_read_user() {
        let scopes = vec!["notifications".to_string()];
        let status = evaluate_scopes(ForgeKind::GitHub, AuthMethod::PersonalAccessToken, &scopes);
        assert!(!status.has_required);
        assert_eq!(status.missing_required, vec!["read:user"]);
    }
}
