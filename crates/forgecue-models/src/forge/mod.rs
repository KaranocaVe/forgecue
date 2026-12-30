//! Source/forge identifiers, deployment platforms, authentication methods, provider descriptors,
//! and capability discovery.

mod capabilities;
mod specs;

use std::fmt;
use std::str::FromStr;

#[cfg(feature = "schema")]
use schemars::JsonSchema;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::error::CoreError;

pub use capabilities::{
    CredentialRequirement, DoneSemantics, ForgeCapabilities, GitHubGraphQlCapabilities,
    ReadStateOwnership, compute_capabilities, parse_semver_lenient,
};

/// High-level functional domain of a notification source.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum SourceCategory {
    GitForge,
    CodeReview,
    IssueTracker,
    Community,
    Observability,
    PushRelay,
    Feed,
}

impl SourceCategory {
    /// All built-in source domain categories in display order.
    pub const ALL: &'static [Self] = &[
        Self::GitForge,
        Self::CodeReview,
        Self::IssueTracker,
        Self::Community,
        Self::Observability,
        Self::PushRelay,
        Self::Feed,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::GitForge => "git_forge",
            Self::CodeReview => "code_review",
            Self::IssueTracker => "issue_tracker",
            Self::Community => "community",
            Self::Observability => "observability",
            Self::PushRelay => "push_relay",
            Self::Feed => "feed",
        }
    }

    pub const fn display_name(self) -> &'static str {
        match self {
            Self::GitForge => "Git Forges",
            Self::CodeReview => "Code Review",
            Self::IssueTracker => "Issue Trackers",
            Self::Community => "Developer Communities",
            Self::Observability => "Observability & Alerts",
            Self::PushRelay => "Push Relays",
            Self::Feed => "Feeds",
        }
    }
}

impl fmt::Display for SourceCategory {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for SourceCategory {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_lowercase().replace('-', "_").as_str() {
            "git_forge" | "git" | "forge" | "forges" => Ok(Self::GitForge),
            "code_review" | "review" | "reviews" => Ok(Self::CodeReview),
            "issue_tracker" | "tracker" | "trackers" | "issues" => Ok(Self::IssueTracker),
            "community" | "forum" | "forums" => Ok(Self::Community),
            "observability" | "alerts" | "monitoring" => Ok(Self::Observability),
            "push_relay" | "push" | "relay" => Ok(Self::PushRelay),
            "feed" | "feeds" | "rss" | "atom" => Ok(Self::Feed),
            other => Err(format!("unknown source category '{other}'")),
        }
    }
}

/// Supported notification source ecosystems (15 built-in providers plus open [`ForgeKind::Custom`]).
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum ForgeKind {
    GitHub,
    GitLab,
    Gitea,
    Bitbucket,
    BitbucketDataCenter,
    Gitee,
    GitCode,
    HuggingFace,
    Gerrit,
    Linear,
    Discourse,
    Sentry,
    Gotify,
    Ntfy,
    Feed,
    /// Third-party / custom notification source registered via `EngineBuilder::with_adapter`.
    Custom(String),
}

impl ForgeKind {
    /// All built-in providers in display order.
    pub const ALL: &'static [Self] = &[
        Self::GitHub,
        Self::GitLab,
        Self::Gitea,
        Self::Bitbucket,
        Self::BitbucketDataCenter,
        Self::Gitee,
        Self::GitCode,
        Self::HuggingFace,
        Self::Gerrit,
        Self::Linear,
        Self::Discourse,
        Self::Sentry,
        Self::Gotify,
        Self::Ntfy,
        Self::Feed,
    ];

    /// Construct a validated custom provider identifier (e.g. `ForgeKind::custom("jira")?`).
    ///
    /// Slugs must be 1–64 ASCII characters starting with `[a-z0-9]` and containing only
    /// `[a-z0-9_-]`, and must not collide with any built-in provider slug or alias.
    pub fn custom(slug: impl AsRef<str>) -> Result<Self, CoreError> {
        let norm = validate_custom_slug(slug.as_ref())?;
        if specs::parse_builtin_forge(&norm).is_some() {
            return Err(CoreError::validation(format!(
                "provider slug '{norm}' is reserved for a built-in provider"
            )));
        }
        Ok(Self::Custom(norm))
    }

    /// Returns `true` if this is a user-defined custom provider.
    pub const fn is_custom(&self) -> bool {
        matches!(self, Self::Custom(_))
    }

    /// Canonical lowercase identifier.
    pub fn as_str(&self) -> &str {
        match self {
            Self::Custom(slug) => slug.as_str(),
            other => specs::builtin_spec(other).map_or("", |s| s.id),
        }
    }

    /// Human-readable brand name.
    pub fn display_name(&self) -> &str {
        match self {
            Self::Custom(slug) => slug.as_str(),
            other => specs::builtin_spec(other).map_or("", |s| s.display_name),
        }
    }

    /// High-level functional domain category (custom adapters should override `ForgeAdapter::descriptor()`).
    pub const fn category(&self) -> SourceCategory {
        match specs::builtin_spec(self) {
            Some(spec) => spec.category,
            None => SourceCategory::GitForge,
        }
    }

    /// Default public cloud hostname if applicable.
    pub const fn default_hostname(&self) -> Option<&'static str> {
        match specs::builtin_spec(self) {
            Some(spec) => spec.default_hostname,
            None => None,
        }
    }

    /// Credential input policy for enrollment UI and CLI validation.
    pub const fn credential_requirement(&self) -> CredentialRequirement {
        match specs::builtin_spec(self) {
            Some(spec) => spec.credential_requirement,
            None => CredentialRequirement::TokenRequired,
        }
    }

    /// Default read-state ownership model for this provider.
    pub const fn read_state_ownership(&self) -> ReadStateOwnership {
        match specs::builtin_spec(self) {
            Some(spec) => spec.read_state_ownership,
            None => ReadStateOwnership::Server,
        }
    }

    /// Self-describing provider descriptor shared across Core, SDK, CLI, FFI, and native GUIs.
    pub fn descriptor(&self) -> ProviderDescriptor {
        let detected = PlatformKind::detect(self, self.default_hostname().unwrap_or(""));
        let caps = compute_capabilities(self, &detected, None);
        let (hostname_placeholder, hostname_editable, identifier_prefix) =
            match specs::builtin_spec(self) {
                Some(spec) => (
                    spec.hostname_placeholder,
                    spec.hostname_editable,
                    spec.identifier_prefix.map(ToString::to_string),
                ),
                None => ("https://example.com", true, None),
            };

        ProviderDescriptor {
            forge: self.clone(),
            id: self.as_str().to_string(),
            display_name: self.display_name().to_string(),
            category: self.category(),
            read_state_ownership: self.read_state_ownership(),
            credential_requirement: self.credential_requirement(),
            default_hostname: self.default_hostname().map(ToString::to_string),
            hostname_placeholder: hostname_placeholder.to_string(),
            hostname_editable,
            supports_device_flow: caps.device_flow_auth,
            supports_cli_auth: caps.cli_auth,
            supports_mark_as_done: caps.mark_as_done,
            done_semantics: caps.done_semantics,
            supports_remote_resolve: caps.remote_resolve,
            supports_unsubscribe: caps.unsubscribe_thread,
            identifier_prefix,
        }
    }
}

fn validate_custom_slug(raw: &str) -> Result<String, CoreError> {
    let norm = raw.trim().to_ascii_lowercase();
    if norm.is_empty() || norm.len() > 64 {
        return Err(CoreError::validation(
            "custom provider slug must be between 1 and 64 characters",
        ));
    }
    let bytes = norm.as_bytes();
    if !bytes[0].is_ascii_lowercase() && !bytes[0].is_ascii_digit() {
        return Err(CoreError::validation(format!(
            "custom provider slug '{norm}' must start with an ASCII letter or digit"
        )));
    }
    if !bytes
        .iter()
        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || *b == b'_' || *b == b'-')
    {
        return Err(CoreError::validation(format!(
            "custom provider slug '{norm}' may only contain ASCII letters, digits, '_' or '-'"
        )));
    }
    Ok(norm)
}

impl Serialize for ForgeKind {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.as_str())
    }
}

impl<'de> Deserialize<'de> for ForgeKind {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = String::deserialize(deserializer)?;
        let lower = raw.trim().to_ascii_lowercase();
        if let Some(builtin) = specs::parse_builtin_forge(&lower) {
            return Ok(builtin);
        }
        validate_custom_slug(&lower)
            .map(Self::Custom)
            .map_err(serde::de::Error::custom)
    }
}

#[cfg(feature = "schema")]
impl JsonSchema for ForgeKind {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        std::borrow::Cow::Borrowed("ForgeKind")
    }

    fn json_schema(_generator: &mut schemars::SchemaGenerator) -> schemars::Schema {
        let builtins: Vec<serde_json::Value> = specs::BUILTIN_PROVIDER_SPECS
            .iter()
            .map(|spec| serde_json::Value::String(spec.id.to_string()))
            .collect();
        schemars::json_schema!({
            "anyOf": [
                {
                    "type": "string",
                    "enum": builtins
                },
                {
                    "type": "string",
                    "pattern": "^[a-z0-9][a-z0-9_-]{0,63}$"
                }
            ]
        })
    }
}

/// Self-describing metadata for a notification source provider.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProviderDescriptor {
    pub forge: ForgeKind,
    pub id: String,
    pub display_name: String,
    pub category: SourceCategory,
    pub read_state_ownership: ReadStateOwnership,
    pub credential_requirement: CredentialRequirement,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub default_hostname: Option<String>,
    pub hostname_placeholder: String,
    pub hostname_editable: bool,
    pub supports_device_flow: bool,
    pub supports_cli_auth: bool,
    pub supports_mark_as_done: bool,
    #[serde(default)]
    pub done_semantics: DoneSemantics,
    #[serde(default)]
    pub supports_remote_resolve: bool,
    pub supports_unsubscribe: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub identifier_prefix: Option<String>,
}

impl ProviderDescriptor {
    /// Construct a descriptor for a custom third-party notification source adapter.
    pub fn custom(
        forge: ForgeKind,
        display_name: impl Into<String>,
        category: SourceCategory,
    ) -> Self {
        let id = forge.as_str().to_string();
        Self {
            forge,
            id,
            display_name: display_name.into(),
            category,
            read_state_ownership: ReadStateOwnership::Server,
            credential_requirement: CredentialRequirement::TokenRequired,
            default_hostname: None,
            hostname_placeholder: "https://example.com".to_string(),
            hostname_editable: true,
            supports_device_flow: false,
            supports_cli_auth: false,
            supports_mark_as_done: false,
            done_semantics: DoneSemantics::None,
            supports_remote_resolve: false,
            supports_unsubscribe: false,
            identifier_prefix: None,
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

    /// Configure read-state ownership (`Server` vs `LocalWatermark`).
    pub const fn with_read_state_ownership(mut self, ownership: ReadStateOwnership) -> Self {
        self.read_state_ownership = ownership;
        self
    }

    /// Configure enrollment credential requirements.
    pub const fn with_credential_requirement(mut self, req: CredentialRequirement) -> Self {
        self.credential_requirement = req;
        self
    }

    /// Configure default hostname and editability.
    pub fn with_default_hostname(mut self, hostname: impl Into<String>, editable: bool) -> Self {
        let h = hostname.into();
        self.hostname_placeholder.clone_from(&h);
        self.default_hostname = Some(h);
        self.hostname_editable = editable;
        self
    }

    /// Configure placeholder hostname shown in enrollment prompts.
    pub fn with_hostname_placeholder(mut self, placeholder: impl Into<String>) -> Self {
        self.hostname_placeholder = placeholder.into();
        self
    }

    /// Configure `mark_as_done` capability and side-effect semantics.
    pub const fn with_done_semantics(mut self, semantics: DoneSemantics) -> Self {
        self.supports_mark_as_done = semantics.supports_mark_as_done();
        self.done_semantics = semantics;
        self
    }

    /// Configure whether this adapter supports explicit remote resolution (`resolve_notifications`).
    pub const fn with_remote_resolve(mut self, supported: bool) -> Self {
        self.supports_remote_resolve = supported;
        self
    }

    /// Configure whether this adapter supports thread unsubscription.
    pub const fn with_unsubscribe(mut self, supported: bool) -> Self {
        self.supports_unsubscribe = supported;
        self
    }

    /// Configure optional identifier prefix (e.g. `"#"`, `"!"`, `"JIRA-"`).
    pub fn with_identifier_prefix(mut self, prefix: impl Into<String>) -> Self {
        self.identifier_prefix = Some(prefix.into());
        self
    }

    /// Derive baseline [`ForgeCapabilities`] directly from this descriptor.
    pub fn default_capabilities(&self) -> ForgeCapabilities {
        ForgeCapabilities {
            read_state_ownership: self.read_state_ownership,
            mark_as_done: self.supports_mark_as_done,
            done_semantics: self.done_semantics,
            remote_resolve: self.supports_remote_resolve,
            unsubscribe_thread: self.supports_unsubscribe,
            detailed_enrichment: false,
            participating_filter: false,
            oauth_scopes: false,
            device_flow_auth: self.supports_device_flow,
            cli_auth: self.supports_cli_auth,
            batch_mark_as_read: false,
            github_graphql: None,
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
        let lower = s.trim().to_ascii_lowercase();
        if let Some(builtin) = specs::parse_builtin_forge(&lower) {
            return Ok(builtin);
        }
        Err(format!("unknown source provider '{lower}'"))
    }
}

/// Specific deployment flavor of a provider instance (supports open [`PlatformKind::Custom`]).
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum PlatformKind {
    GitHubCloud,
    GitHubEnterpriseCloudDataResidency,
    GitHubEnterpriseServer,
    GitLabCloud,
    GitLabSelfManaged,
    Gitea,
    Forgejo,
    BitbucketCloud,
    BitbucketDataCenter,
    GiteeCloud,
    GiteeEnterprise,
    GitCode,
    HuggingFaceHub,
    Gerrit,
    Linear,
    Discourse,
    SentryCloud,
    SentrySelfHosted,
    Gotify,
    NtfyCloud,
    NtfySelfHosted,
    Feed,
    /// Custom platform deployment flavor for third-party adapters.
    Custom(String),
}

impl PlatformKind {
    /// Construct a validated custom platform identifier (e.g. `"jira-cloud"`).
    ///
    /// Accepts non-empty ASCII alphanumeric strings with `-` or `_` separators (1..=64 chars).
    pub fn custom(slug: impl AsRef<str>) -> Result<Self, CoreError> {
        let normalized = slug.as_ref().trim().to_ascii_lowercase();
        if normalized.is_empty() || normalized.len() > 64 {
            return Err(CoreError::validation(
                "custom platform slug must be between 1 and 64 characters",
            ));
        }
        let valid = normalized
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_');
        if !valid || !normalized.as_bytes()[0].is_ascii_alphanumeric() {
            return Err(CoreError::validation(
                "custom platform slug must start with an ASCII alphanumeric character and contain only [a-z0-9_-]",
            ));
        }
        Ok(Self::Custom(normalized))
    }

    /// Detect platform flavor from provider kind and normalized hostname/URL.
    pub fn detect(forge: &ForgeKind, hostname: &str) -> Self {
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
                if bare_host.is_empty()
                    || bare_host == "github.com"
                    || bare_host.ends_with(".github.com")
                {
                    Self::GitHubCloud
                } else if bare_host == "ghe.com" || bare_host.ends_with(".ghe.com") {
                    Self::GitHubEnterpriseCloudDataResidency
                } else {
                    Self::GitHubEnterpriseServer
                }
            }
            ForgeKind::GitLab => {
                if bare_host.is_empty() || bare_host == "gitlab.com" {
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
            ForgeKind::BitbucketDataCenter => Self::BitbucketDataCenter,
            ForgeKind::Gitee => {
                if bare_host.is_empty()
                    || bare_host == "gitee.com"
                    || bare_host.ends_with(".gitee.com")
                {
                    Self::GiteeCloud
                } else {
                    Self::GiteeEnterprise
                }
            }
            ForgeKind::GitCode => Self::GitCode,
            ForgeKind::HuggingFace => Self::HuggingFaceHub,
            ForgeKind::Gerrit => Self::Gerrit,
            ForgeKind::Linear => Self::Linear,
            ForgeKind::Discourse => Self::Discourse,
            ForgeKind::Sentry => {
                if bare_host.is_empty()
                    || bare_host == "sentry.io"
                    || bare_host.ends_with(".sentry.io")
                {
                    Self::SentryCloud
                } else {
                    Self::SentrySelfHosted
                }
            }
            ForgeKind::Gotify => Self::Gotify,
            ForgeKind::Ntfy => {
                if bare_host.is_empty() || bare_host == "ntfy.sh" {
                    Self::NtfyCloud
                } else {
                    Self::NtfySelfHosted
                }
            }
            ForgeKind::Feed => Self::Feed,
            ForgeKind::Custom(slug) => Self::Custom(slug.clone()),
        }
    }

    /// Canonical wire string matching Serde serialization (alias for [`Self::display_name`]).
    pub fn as_str(&self) -> &str {
        self.display_name()
    }

    pub fn display_name(&self) -> &str {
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
            Self::BitbucketDataCenter => "Bitbucket Data Center",
            Self::GiteeCloud => "Gitee Cloud",
            Self::GiteeEnterprise => "Gitee Enterprise",
            Self::GitCode => "GitCode",
            Self::HuggingFaceHub => "Hugging Face Hub",
            Self::Gerrit => "Gerrit Code Review",
            Self::Linear => "Linear",
            Self::Discourse => "Discourse",
            Self::SentryCloud => "Sentry Cloud",
            Self::SentrySelfHosted => "Sentry Self-Hosted",
            Self::Gotify => "Gotify",
            Self::NtfyCloud => "ntfy Cloud",
            Self::NtfySelfHosted => "ntfy Self-Hosted",
            Self::Feed => "Atom / RSS Feed",
            Self::Custom(name) => name.as_str(),
        }
    }
}

impl Serialize for PlatformKind {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.display_name())
    }
}

impl<'de> Deserialize<'de> for PlatformKind {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = String::deserialize(deserializer)?;
        let parsed = match raw.as_str() {
            "GitHub Cloud" => Self::GitHubCloud,
            "GitHub Enterprise Cloud with Data Residency" => {
                Self::GitHubEnterpriseCloudDataResidency
            }
            "GitHub Enterprise Server" => Self::GitHubEnterpriseServer,
            "GitLab Cloud" => Self::GitLabCloud,
            "GitLab Self-Managed" => Self::GitLabSelfManaged,
            "Gitea" => Self::Gitea,
            "Forgejo" => Self::Forgejo,
            "Bitbucket Cloud" => Self::BitbucketCloud,
            "Bitbucket Data Center" => Self::BitbucketDataCenter,
            "Gitee Cloud" => Self::GiteeCloud,
            "Gitee Enterprise" => Self::GiteeEnterprise,
            "GitCode" => Self::GitCode,
            "Hugging Face Hub" => Self::HuggingFaceHub,
            "Gerrit Code Review" => Self::Gerrit,
            "Linear" => Self::Linear,
            "Discourse" => Self::Discourse,
            "Sentry Cloud" => Self::SentryCloud,
            "Sentry Self-Hosted" => Self::SentrySelfHosted,
            "Gotify" => Self::Gotify,
            "ntfy Cloud" => Self::NtfyCloud,
            "ntfy Self-Hosted" => Self::NtfySelfHosted,
            "Atom / RSS Feed" => Self::Feed,
            _ => Self::Custom(raw),
        };
        Ok(parsed)
    }
}

#[cfg(feature = "schema")]
impl JsonSchema for PlatformKind {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        std::borrow::Cow::Borrowed("PlatformKind")
    }

    fn json_schema(generator: &mut schemars::SchemaGenerator) -> schemars::Schema {
        String::json_schema(generator)
    }
}

impl fmt::Display for PlatformKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.display_name())
    }
}

/// Authentication mechanism used by an enrolled account.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
pub enum AuthMethod {
    #[serde(rename = "OAuth Device Flow")]
    OAuthDeviceFlow,
    #[serde(rename = "Custom OAuth App")]
    CustomOAuthApp,
    #[serde(rename = "GitHub CLI")]
    GitHubCli,
    #[serde(rename = "Personal Access Token")]
    PersonalAccessToken,
    #[serde(rename = "None")]
    None,
}

impl AuthMethod {
    /// Migrate legacy Gitify auth method strings cleanly.
    pub fn from_legacy_label(label: &str) -> Option<Self> {
        match label.trim() {
            "OAuth Device Flow" | "Gitify OAuth App" | "GitHub App" => Some(Self::OAuthDeviceFlow),
            "Custom OAuth App" | "OAuth App" => Some(Self::CustomOAuthApp),
            "GitHub CLI" => Some(Self::GitHubCli),
            "Personal Access Token" | "Atlassian API Token" => Some(Self::PersonalAccessToken),
            "None" | "Public" | "Public (No Auth)" => Some(Self::None),
            _ => None,
        }
    }

    /// Canonical wire string matching Serde serialization.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::OAuthDeviceFlow => "OAuth Device Flow",
            Self::CustomOAuthApp => "Custom OAuth App",
            Self::GitHubCli => "GitHub CLI",
            Self::PersonalAccessToken => "Personal Access Token",
            Self::None => "None",
        }
    }

    /// Canonical machine-readable slug for cross-language bindings and localization lookup.
    pub const fn slug(self) -> &'static str {
        match self {
            Self::OAuthDeviceFlow => "oauth",
            Self::CustomOAuthApp => "custom_oauth",
            Self::GitHubCli => "gh_cli",
            Self::PersonalAccessToken => "pat",
            Self::None => "none",
        }
    }

    pub const fn display_name(self) -> &'static str {
        match self {
            Self::OAuthDeviceFlow => "OAuth Device Flow",
            Self::CustomOAuthApp => "Custom OAuth App",
            Self::GitHubCli => "GitHub CLI",
            Self::PersonalAccessToken => "Personal Access Token",
            Self::None => "Public (No Auth)",
        }
    }

    pub const fn compact_label(self) -> &'static str {
        match self {
            Self::OAuthDeviceFlow => "OAuth",
            Self::CustomOAuthApp => "Custom OAuth",
            Self::GitHubCli => "CLI",
            Self::PersonalAccessToken => "Token",
            Self::None => "Public",
        }
    }
}

impl fmt::Display for AuthMethod {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.display_name())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtin_spec_table_matches_forge_kind_all_in_order() {
        assert_eq!(specs::BUILTIN_PROVIDER_SPECS.len(), ForgeKind::ALL.len());
        for (spec, kind) in specs::BUILTIN_PROVIDER_SPECS
            .iter()
            .zip(ForgeKind::ALL.iter())
        {
            assert_eq!(&spec.kind, kind);
            let resolved = specs::builtin_spec(kind).expect("built-in spec");
            assert_eq!(resolved.id, spec.id);
        }
    }

    #[test]
    fn github_ghes_version_gates_match_upstream() {
        let caps_311 = compute_capabilities(
            &ForgeKind::GitHub,
            &PlatformKind::GitHubEnterpriseServer,
            Some("3.11.9"),
        );
        assert!(!caps_311.mark_as_done);
        assert_eq!(caps_311.done_semantics, DoneSemantics::None);
        assert!(!caps_311.is_safe_for_auto_done());
        let gql_311 = caps_311.github_graphql.as_ref();
        assert!(gql_311.is_some_and(|g| !g.answered_discussion && !g.sub_issues));

        let caps_313 = compute_capabilities(
            &ForgeKind::GitHub,
            &PlatformKind::GitHubEnterpriseServer,
            Some("3.13.0"),
        );
        assert!(caps_313.mark_as_done);
        assert_eq!(caps_313.done_semantics, DoneSemantics::ArchiveInbox);
        assert!(caps_313.is_safe_for_auto_done());
        let gql_313 = caps_313.github_graphql.as_ref();
        assert!(gql_313.is_some_and(|g| g.answered_discussion && !g.sub_issues));

        let caps_323 = compute_capabilities(
            &ForgeKind::GitHub,
            &PlatformKind::GitHubEnterpriseServer,
            Some("3.23"),
        );
        assert!(caps_323.mark_as_done);
        let gql_323 = caps_323.github_graphql.as_ref();
        assert!(gql_323.is_some_and(|g| g.sub_issues && g.issue_fields && !g.issue_statuses));
    }

    #[test]
    fn platform_detection_handles_all_providers() {
        assert_eq!(
            PlatformKind::detect(&ForgeKind::GitHub, "github.com"),
            PlatformKind::GitHubCloud
        );
        assert_eq!(
            PlatformKind::detect(&ForgeKind::GitHub, "acme.ghe.com"),
            PlatformKind::GitHubEnterpriseCloudDataResidency
        );
        assert_eq!(
            PlatformKind::detect(&ForgeKind::GitHub, "git.corp.example"),
            PlatformKind::GitHubEnterpriseServer
        );
        assert_eq!(
            PlatformKind::detect(&ForgeKind::GitLab, "GITLAB.COM"),
            PlatformKind::GitLabCloud
        );
        assert_eq!(
            PlatformKind::detect(&ForgeKind::Gitea, "codeberg.org"),
            PlatformKind::Forgejo
        );
        assert_eq!(
            PlatformKind::detect(&ForgeKind::Gitee, "gitee.com"),
            PlatformKind::GiteeCloud
        );
        assert_eq!(
            PlatformKind::detect(&ForgeKind::Gitee, "git.corp.cn"),
            PlatformKind::GiteeEnterprise
        );
        assert_eq!(
            PlatformKind::detect(&ForgeKind::Sentry, "us.sentry.io"),
            PlatformKind::SentryCloud
        );
        assert_eq!(
            PlatformKind::detect(&ForgeKind::Sentry, "https://sentry.internal.example"),
            PlatformKind::SentrySelfHosted
        );
        assert_eq!(
            PlatformKind::detect(&ForgeKind::Ntfy, "https://ntfy.sh/alerts"),
            PlatformKind::NtfyCloud
        );
        assert_eq!(
            PlatformKind::detect(&ForgeKind::Ntfy, "https://ntfy.example.com/ops"),
            PlatformKind::NtfySelfHosted
        );
    }

    #[test]
    fn provider_descriptors_roundtrip_all_forges_and_aliases() {
        for kind in ForgeKind::ALL {
            let desc = kind.descriptor();
            assert_eq!(&desc.forge, kind);
            assert_eq!(desc.id, kind.as_str());
            assert_eq!(&ForgeKind::from_str(&desc.id).expect("parse"), kind);
            assert_eq!(
                desc.is_destructive_done(),
                desc.done_semantics.is_destructive()
            );
            assert_eq!(
                desc.is_safe_for_auto_done(),
                desc.done_semantics.is_safe_for_auto_done()
            );
        }
        assert_eq!(
            ForgeKind::from_str("bbdc").expect("alias"),
            ForgeKind::BitbucketDataCenter
        );
        assert_eq!(
            ForgeKind::from_str("hf").expect("alias"),
            ForgeKind::HuggingFace
        );
        assert_eq!(ForgeKind::from_str("rss").expect("alias"), ForgeKind::Feed);

        // Open custom provider validation & serde roundtrip
        let jira = ForgeKind::custom("Jira_Cloud").expect("valid custom slug");
        assert_eq!(jira.as_str(), "jira_cloud");
        assert!(jira.is_custom());
        let json = serde_json::to_string(&jira).expect("serialize");
        assert_eq!(json, "\"jira_cloud\"");
        let parsed: ForgeKind = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(parsed, jira);
        assert!(ForgeKind::custom("github").is_err());
        assert!(ForgeKind::custom("bad slug!").is_err());
    }

    #[test]
    fn capabilities_reflect_server_vs_local_watermark_ownership() {
        let sentry_caps =
            compute_capabilities(&ForgeKind::Sentry, &PlatformKind::SentryCloud, None);
        assert_eq!(
            sentry_caps.read_state_ownership,
            ReadStateOwnership::LocalWatermark
        );
        assert!(sentry_caps.mark_as_done);
        assert_eq!(sentry_caps.done_semantics, DoneSemantics::LocalDismiss);
        assert!(sentry_caps.remote_resolve);
        assert!(!sentry_caps.is_destructive_done());
        assert!(sentry_caps.is_safe_for_auto_done());

        let gotify_caps = compute_capabilities(&ForgeKind::Gotify, &PlatformKind::Gotify, None);
        assert_eq!(
            gotify_caps.read_state_ownership,
            ReadStateOwnership::LocalWatermark
        );
        assert!(gotify_caps.mark_as_done);
        assert_eq!(gotify_caps.done_semantics, DoneSemantics::DeleteRemote);
        assert!(gotify_caps.is_destructive_done());
        assert!(!gotify_caps.is_safe_for_auto_done());

        let gotify_desc = ForgeKind::Gotify.descriptor();
        assert!(gotify_desc.is_destructive_done());
        assert!(!gotify_desc.is_safe_for_auto_done());

        let bbdc_caps = compute_capabilities(
            &ForgeKind::BitbucketDataCenter,
            &PlatformKind::BitbucketDataCenter,
            None,
        );
        assert_eq!(
            bbdc_caps.read_state_ownership,
            ReadStateOwnership::LocalWatermark
        );
        assert!(bbdc_caps.mark_as_done);
        assert_eq!(bbdc_caps.done_semantics, DoneSemantics::LocalDismiss);

        let linear_caps = compute_capabilities(&ForgeKind::Linear, &PlatformKind::Linear, None);
        assert_eq!(linear_caps.read_state_ownership, ReadStateOwnership::Server);
        assert!(linear_caps.mark_as_done);
        assert_eq!(linear_caps.done_semantics, DoneSemantics::ArchiveInbox);
        assert!(linear_caps.is_safe_for_auto_done());
        assert!(!linear_caps.is_destructive_done());

        // `with_done_semantics` keeps `mark_as_done` strictly aligned
        let toggled = linear_caps.with_done_semantics(DoneSemantics::None);
        assert!(!toggled.mark_as_done);
        assert_eq!(toggled.done_semantics, DoneSemantics::None);
    }

    #[cfg(feature = "schema")]
    #[test]
    fn forge_kind_json_schema_constrains_builtins_and_custom_slugs() {
        let schema_val = serde_json::to_value(schemars::schema_for!(ForgeKind)).expect("schema");
        let validator = jsonschema::validator_for(&schema_val).expect("valid json schema");

        for kind in ForgeKind::ALL {
            assert!(
                validator.is_valid(&serde_json::json!(kind.as_str())),
                "built-in '{}' must validate",
                kind.as_str()
            );
        }
        for valid_custom in ["jira", "jira_cloud", "my-source-1", "a", &"a".repeat(64)] {
            assert!(
                validator.is_valid(&serde_json::json!(valid_custom)),
                "custom slug '{valid_custom}' must validate"
            );
        }
        for invalid in [
            "",
            "UPPER",
            "bad slug",
            "-leading-dash",
            "_leading_underscore",
            "bad!char",
            &"a".repeat(65),
        ] {
            assert!(
                !validator.is_valid(&serde_json::json!(invalid)),
                "invalid slug '{invalid}' must be rejected by schema"
            );
        }
    }
}
