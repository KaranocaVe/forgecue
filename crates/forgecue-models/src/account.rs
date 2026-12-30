//! Account identity, authentication metadata, and OAuth scope validation.

use std::fmt;
use std::str::FromStr;

use chrono::{DateTime, Utc};
#[cfg(feature = "schema")]
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use url::Url;

use crate::forge::{AuthMethod, ForgeCapabilities, ForgeKind, PlatformKind, compute_capabilities};
use crate::notification::Urgency;

/// Returns `true` when `raw` begins with an ASCII case-insensitive `http://` or `https://` scheme.
pub fn has_http_scheme_ignore_ascii_case(raw: &str) -> bool {
    let bytes = raw.as_bytes();
    (bytes.len() >= 7 && bytes[..7].eq_ignore_ascii_case(b"http://"))
        || (bytes.len() >= 8 && bytes[..8].eq_ignore_ascii_case(b"https://"))
}

/// Returns `true` when an HTTP(S) URL contains a `?query` string or embedded `user[:pass]@`
/// credentials that should be stored in the credential vault instead of plain-text config/SQLite.
pub fn has_url_query_secret(raw: &str) -> bool {
    let trimmed = raw.trim();
    if !has_http_scheme_ignore_ascii_case(trimmed) {
        return false;
    }
    if let Ok(parsed) = Url::parse(trimmed) {
        return parsed.query().is_some()
            || !parsed.username().is_empty()
            || parsed.password().is_some();
    }
    if trimmed.contains('?') {
        return true;
    }
    if let Some(scheme_end) = trimmed.find("://") {
        let rest = &trimmed[scheme_end + 3..];
        let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
        return rest[..authority_end].contains('@');
    }
    false
}

/// Strip embedded userinfo credentials, `?query` parameters, and `#fragment` from an HTTP(S) URL
/// so `Account.hostname` stores ONLY the secret-free base URL.
pub fn strip_url_secret_for_storage(raw: &str) -> String {
    let trimmed = raw.trim();
    if !has_http_scheme_ignore_ascii_case(trimmed) {
        return trimmed.to_string();
    }
    if let Ok(mut parsed) = Url::parse(trimmed) {
        let _ = parsed.set_username("");
        let _ = parsed.set_password(None);
        parsed.set_query(None);
        parsed.set_fragment(None);
        let mut out = parsed.to_string();
        // Avoid adding a trailing slash when the original URL had none and path was empty.
        if !trimmed.ends_with('/') && out.ends_with('/') && parsed.path() == "/" {
            let without_scheme = trimmed.split_once("://").map_or("", |(_, rest)| rest);
            let host_part = without_scheme
                .split(['/', '?', '#'])
                .next()
                .unwrap_or(without_scheme);
            if !without_scheme[host_part.len()..].starts_with('/') {
                out.pop();
            }
        }
        return out;
    }
    let base_end = trimmed.find(['?', '#']).unwrap_or(trimmed.len());
    let mut prefix = trimmed[..base_end].to_string();
    if let Some(scheme_end) = prefix.find("://") {
        let auth_start = scheme_end + 3;
        let rest = &prefix[auth_start..];
        let authority_end = rest.find('/').unwrap_or(rest.len());
        if let Some(at_rel) = rest[..authority_end].rfind('@') {
            prefix.replace_range(auth_start..=auth_start + at_rel, "");
        }
    }
    prefix
}

/// Strip embedded credentials, query strings, and fragments from HTTP(S) URLs so private
/// feed/topic tokens or basic-auth passwords are never displayed in logs, debug dumps, or CLI summaries.
pub fn redact_hostname_for_display(raw: &str) -> String {
    let trimmed = raw.trim();
    if has_http_scheme_ignore_ascii_case(trimmed) {
        let had_query =
            Url::parse(trimmed).map_or_else(|_| trimmed.contains('?'), |u| u.query().is_some());
        let clean = strip_url_secret_for_storage(trimmed);
        if had_query {
            return format!("{clean}?[REDACTED]");
        }
        return clean;
    }
    trimmed.to_string()
}

/// Produce a deterministic, secret-free identity string for an HTTP(S) resource URL
/// (strips embedded credentials and replaces `?query`/`#fragment` with an FNV-1a hash).
pub fn redacted_url_identity(raw: &str) -> String {
    sanitize_id_url_component(raw, false)
}

const ISOLATED_URL_SECRET_MARKER: &str = "#q=";

/// Compute the 64-bit FNV-1a hash of `bytes`.
pub const fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    let mut i = 0;
    while i < bytes.len() {
        hash ^= bytes[i] as u64;
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        i += 1;
    }
    hash
}

/// Compute a lowercase 16-hex-character 64-bit FNV-1a digest of `input`.
///
/// Used as a deterministic, secret-free identifier hash across URL secret isolation,
/// credential service derivation, and feed item key generation.
pub fn fnv1a_64_hex(input: &str) -> String {
    format!("{:016x}", fnv1a_64(input.as_bytes()))
}

fn sanitize_id_url_component(raw: &str, lowercase_base: bool) -> String {
    let trimmed = raw.trim().trim_end_matches('/');
    if has_http_scheme_ignore_ascii_case(trimmed) {
        let base_end = trimmed.find(['?', '#']).unwrap_or(trimmed.len());
        let suffix = &trimmed[base_end..];
        let mut base_raw = trimmed[..base_end].trim_end_matches('/').to_string();
        if let Some(scheme_end) = base_raw.find("://") {
            let auth_start = scheme_end + 3;
            let rest = &base_raw[auth_start..];
            let authority_end = rest.find('/').unwrap_or(rest.len());
            if let Some(at_rel) = rest[..authority_end].rfind('@') {
                base_raw.replace_range(auth_start..=auth_start + at_rel, "");
            }
        }
        let base = if lowercase_base {
            base_raw.to_ascii_lowercase()
        } else {
            base_raw
        };
        if !suffix.is_empty() {
            let suffix_hash = fnv1a_64_hex(suffix);
            return format!("{base}{ISOLATED_URL_SECRET_MARKER}{suffix_hash}");
        }
        return base;
    }
    if lowercase_base {
        trimmed.to_ascii_lowercase()
    } else {
        trimmed.to_string()
    }
}

/// Opaque deterministic identifier for an enrolled account.
///
/// Format: `<forge>:<normalized_origin_or_host>:<user_id>:<auth_method_slug>`
/// (never contains secret tokens or raw URL query parameters).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct AccountId(String);

impl AccountId {
    /// Construct a deterministic account identifier from stable identity components.
    pub fn generate(forge: &ForgeKind, hostname: &str, user_id: &str, method: AuthMethod) -> Self {
        let method_slug = match method {
            AuthMethod::OAuthDeviceFlow => "oauth",
            AuthMethod::CustomOAuthApp => "custom_oauth",
            AuthMethod::GitHubCli => "gh_cli",
            AuthMethod::PersonalAccessToken => "pat",
            AuthMethod::None => "public",
        };
        let norm_host = sanitize_id_url_component(hostname, true);
        let norm_user = sanitize_id_url_component(user_id, false);
        Self(format!(
            "{}:{}:{}:{}",
            forge.as_str(),
            norm_host,
            norm_user,
            method_slug
        ))
    }

    /// Construct from an already-validated stored string.
    pub fn from_raw(id: impl Into<String>) -> Self {
        Self(id.into())
    }

    /// Borrow the canonical identifier string.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Returns `true` when this identifier carries the `#q=` URL-secret isolation marker,
    /// indicating that a secret-bearing resource URL is stored in the credential vault
    /// under `account-url:<account_id>`.
    pub fn has_isolated_url_secret(&self) -> bool {
        self.0.contains(ISOLATED_URL_SECRET_MARKER)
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

impl From<&str> for AccountId {
    fn from(value: &str) -> Self {
        Self(value.to_string())
    }
}

impl FromStr for AccountId {
    type Err = std::convert::Infallible;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Ok(Self(s.to_string()))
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
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum GitHubCliIdentity {
    Account { login: String },
    Environment,
}

/// Per-account delivery and badge policy controlling signal-to-noise aggregation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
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
    pub const fn default_for(forge: &ForgeKind) -> Self {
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

    /// Construct a quiet policy (counted in badge, no OS desktop alerts).
    pub const fn quiet() -> Self {
        Self {
            include_in_badge: true,
            notify_os: false,
            min_notify_urgency: None,
        }
    }

    /// Set whether unread notifications count toward the global badge.
    pub const fn with_include_in_badge(mut self, include: bool) -> Self {
        self.include_in_badge = include;
        self
    }

    /// Set whether OS desktop alerts fire on new arrivals.
    pub const fn with_notify_os(mut self, notify: bool) -> Self {
        self.notify_os = notify;
        self
    }

    /// Restrict OS desktop alerts to notifications at or above `urgency`.
    pub const fn with_min_notify_urgency(mut self, urgency: Option<Urgency>) -> Self {
        self.min_notify_urgency = urgency;
        self
    }
}

/// Metadata describing an enrolled forge account.
///
/// Secrets are NEVER stored on `Account`; tokens live strictly in `CredentialStore`
/// (or are resolved live via `gh` CLI). `Debug` redacts URL query strings in `hostname`.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Account {
    pub id: AccountId,
    pub forge: ForgeKind,
    pub method: AuthMethod,
    pub platform: PlatformKind,
    /// Hostname or origin (for Gitea/Forgejo/self-hosted/feed instances with scheme/port).
    pub hostname: String,
    /// Server version (e.g. GHES `"3.17.0"`, `"latest"`, GitLab `"17.4.0"`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    /// Custom OAuth client ID (public identifier, not secret).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub client_id: Option<String>,
    /// Email or username for HTTP Basic Auth / username-keyed sources (Bitbucket Cloud,
    /// Bitbucket Data Center, Gerrit, Discourse, or self-hosted ntfy).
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

impl fmt::Debug for Account {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Account")
            .field("id", &self.id)
            .field("forge", &self.forge)
            .field("method", &self.method)
            .field("platform", &self.platform)
            .field("hostname", &redact_hostname_for_display(&self.hostname))
            .field("version", &self.version)
            .field("client_id", &self.client_id)
            .field("username", &self.username)
            .field("cli_identity", &self.cli_identity)
            .field("user", &self.user)
            .field("scopes", &self.scopes)
            .field("credential_generation", &self.credential_generation)
            .field("position", &self.position)
            .field("created_at", &self.created_at)
            .field("last_refreshed_at", &self.last_refreshed_at)
            .field("delivery_policy", &self.delivery_policy)
            .finish()
    }
}

const fn default_generation() -> u64 {
    1
}

impl Account {
    /// Compute capabilities for this account (built-in fallback; prefer `engine.capabilities().for_account(...)`
    /// when custom adapters are registered).
    pub fn capabilities(&self) -> ForgeCapabilities {
        compute_capabilities(&self.forge, &self.platform, self.version.as_deref())
    }

    /// Effective delivery & badge policy (falling back to provider-appropriate defaults).
    pub fn effective_delivery_policy(&self) -> AccountDeliveryPolicy {
        self.delivery_policy
            .clone()
            .unwrap_or_else(|| AccountDeliveryPolicy::default_for(&self.forge))
    }

    /// Display-safe hostname with URL query strings redacted (`?[REDACTED]`).
    pub fn display_hostname(&self) -> String {
        redact_hostname_for_display(&self.hostname)
    }

    /// Return a display-safe clone with `hostname` redacted via [`Self::display_hostname`].
    pub fn redacted_for_display(&self) -> Self {
        let mut cloned = self.clone();
        cloned.hostname = self.display_hostname();
        cloned
    }

    /// Human-friendly account handle omitting the `@` prefix for non-user sources
    /// such as Atom/RSS feeds and unauthenticated public ntfy topics.
    pub fn display_handle(&self) -> String {
        if self.forge == ForgeKind::Feed
            || (self.forge == ForgeKind::Ntfy && self.method == AuthMethod::None)
        {
            self.user.login.clone()
        } else {
            format!("@{}", self.user.login)
        }
    }

    /// Evaluate OAuth/token scope completeness matching Gitify's rules.
    pub fn scope_status(&self) -> OAuthScopeStatus {
        evaluate_scopes(&self.forge, self.method, &self.scopes)
    }

    /// Keyring key associated with this account's token (`None` for GitHub CLI or public accounts).
    pub fn credential_key(&self) -> Option<String> {
        match self.method {
            AuthMethod::GitHubCli | AuthMethod::None => None,
            _ => Some(format!("account:{}", self.id.as_str())),
        }
    }

    /// Keyring key for storing a secret-bearing resource URL (e.g. a private feed URL with `?token=`).
    pub fn url_credential_key(&self) -> String {
        format!("account-url:{}", self.id.as_str())
    }

    /// Returns `true` when this account relies on an isolated secret-bearing resource URL
    /// stored in the credential vault (indicated by the `#q=` marker on `self.id`).
    pub fn has_isolated_url_secret(&self) -> bool {
        self.id.has_isolated_url_secret()
    }

    /// Normalized origin URL (`https://<hostname>` unless `hostname` already specifies `http(s)://`).
    pub fn origin_url(&self) -> String {
        let trimmed = self.hostname.trim().trim_end_matches('/');
        if has_http_scheme_ignore_ascii_case(trimmed) {
            if let Some((scheme, rest)) = trimmed.split_once("://") {
                format!("{}://{rest}", scheme.to_ascii_lowercase())
            } else {
                trimmed.to_string()
            }
        } else {
            format!("https://{trimmed}")
        }
    }
}

/// Evaluation of an account's granted API scopes.
#[non_exhaustive]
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
    forge: &ForgeKind,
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
        let status = evaluate_scopes(&ForgeKind::GitHub, AuthMethod::GitHubCli, &scopes);
        assert!(status.has_required);
        assert!(status.has_recommended);
        assert!(status.externally_managed_cli);
    }

    #[test]
    fn github_pat_requires_notifications_and_read_user() {
        let scopes = vec!["notifications".to_string()];
        let status = evaluate_scopes(&ForgeKind::GitHub, AuthMethod::PersonalAccessToken, &scopes);
        assert!(!status.has_required);
        assert_eq!(status.missing_required, vec!["read:user"]);
    }

    #[test]
    fn tokenized_feed_urls_are_redacted_in_account_id_and_display() {
        let secret_url = "https://feeds.example.com/private.atom?token=supersecret123";
        let id = AccountId::generate(&ForgeKind::Feed, secret_url, secret_url, AuthMethod::None);
        assert!(!id.as_str().contains("supersecret123"));
        assert!(id.as_str().contains("#q="));
        assert_eq!(
            redact_hostname_for_display(secret_url),
            "https://feeds.example.com/private.atom?[REDACTED]"
        );

        let id_other = AccountId::generate(
            &ForgeKind::Feed,
            "https://feeds.example.com/private.atom?token=different456",
            "https://feeds.example.com/private.atom?token=different456",
            AuthMethod::None,
        );
        assert_ne!(id, id_other);
    }

    #[test]
    fn url_secret_helpers_and_account_redaction_cover_case_insensitive_schemes() {
        assert!(has_http_scheme_ignore_ascii_case("HTTP://example.com"));
        assert!(has_http_scheme_ignore_ascii_case("Https://example.com"));
        assert!(!has_http_scheme_ignore_ascii_case("ftp://example.com"));

        assert!(has_url_query_secret(
            "HTTPS://feeds.example.com/private.atom?token=abc"
        ));
        assert!(has_url_query_secret(
            "https://user:pass@feeds.example.com/private.atom"
        ));
        assert!(!has_url_query_secret(
            "https://feeds.example.com/public.atom#latest"
        ));
        assert!(!has_url_query_secret("github.com"));

        assert_eq!(
            strip_url_secret_for_storage(
                "HTTPS://user:pass@feeds.example.com/private.atom?token=abc#frag"
            ),
            "https://feeds.example.com/private.atom"
        );
        assert_eq!(
            strip_url_secret_for_storage("https://example.com?token=abc"),
            "https://example.com"
        );
        assert_eq!(strip_url_secret_for_storage("github.com"), "github.com");

        let acct = Account {
            id: AccountId::from_raw("feed:https://feeds.example.com/private.atom#q=1:u:public"),
            forge: ForgeKind::Feed,
            method: AuthMethod::None,
            platform: PlatformKind::Feed,
            hostname: "HTTPS://feeds.example.com/private.atom?token=secret".to_string(),
            version: None,
            client_id: None,
            username: None,
            cli_identity: None,
            user: AuthenticatedUser {
                id: "u".to_string(),
                login: "Private Feed".to_string(),
                name: None,
                avatar_url: None,
            },
            scopes: Vec::new(),
            credential_generation: 1,
            position: 0,
            created_at: Utc::now(),
            last_refreshed_at: None,
            delivery_policy: None,
        };
        assert_eq!(
            acct.url_credential_key(),
            "account-url:feed:https://feeds.example.com/private.atom#q=1:u:public"
        );
        assert_eq!(
            acct.origin_url(),
            "https://feeds.example.com/private.atom?token=secret"
        );
        let redacted = acct.redacted_for_display();
        assert_eq!(
            redacted.hostname,
            "https://feeds.example.com/private.atom?[REDACTED]"
        );
        assert!(acct.has_isolated_url_secret());
        assert!(acct.id.has_isolated_url_secret());
        assert!(!AccountId::from_raw("github:github.com:1:pat").has_isolated_url_secret());
    }

    #[test]
    fn fnv1a_64_hex_matches_standard_test_vectors() {
        assert_eq!(fnv1a_64(b""), 0xcbf2_9ce4_8422_2325);
        assert_eq!(fnv1a_64_hex(""), "cbf29ce484222325");
        assert_eq!(fnv1a_64_hex("foobar"), "85944171f73967e8");
    }
}
