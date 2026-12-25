//! Source/forge identifiers, deployment platforms, authentication methods, provider descriptors,
//! and capability discovery.

use std::fmt;
use std::str::FromStr;

#[cfg(feature = "schema")]
use schemars::JsonSchema;
use semver::Version;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::error::CoreError;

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
        if parse_builtin_forge(&norm).is_some() {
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
            Self::GitHub => "github",
            Self::GitLab => "gitlab",
            Self::Gitea => "gitea",
            Self::Bitbucket => "bitbucket",
            Self::BitbucketDataCenter => "bitbucket_dc",
            Self::Gitee => "gitee",
            Self::GitCode => "gitcode",
            Self::HuggingFace => "huggingface",
            Self::Gerrit => "gerrit",
            Self::Linear => "linear",
            Self::Discourse => "discourse",
            Self::Sentry => "sentry",
            Self::Gotify => "gotify",
            Self::Ntfy => "ntfy",
            Self::Feed => "feed",
            Self::Custom(slug) => slug.as_str(),
        }
    }

    /// Human-readable brand name.
    pub fn display_name(&self) -> &str {
        match self {
            Self::GitHub => "GitHub",
            Self::GitLab => "GitLab",
            Self::Gitea => "Gitea / Forgejo",
            Self::Bitbucket => "Bitbucket Cloud",
            Self::BitbucketDataCenter => "Bitbucket Data Center",
            Self::Gitee => "Gitee",
            Self::GitCode => "GitCode",
            Self::HuggingFace => "Hugging Face Hub",
            Self::Gerrit => "Gerrit",
            Self::Linear => "Linear",
            Self::Discourse => "Discourse",
            Self::Sentry => "Sentry",
            Self::Gotify => "Gotify",
            Self::Ntfy => "ntfy",
            Self::Feed => "Atom / RSS Feed",
            Self::Custom(slug) => slug.as_str(),
        }
    }

    /// High-level functional domain category (custom adapters should override `ForgeAdapter::descriptor()`).
    pub const fn category(&self) -> SourceCategory {
        match self {
            Self::GitHub
            | Self::GitLab
            | Self::Gitea
            | Self::Bitbucket
            | Self::BitbucketDataCenter
            | Self::Gitee
            | Self::GitCode
            | Self::HuggingFace
            | Self::Custom(_) => SourceCategory::GitForge,
            Self::Gerrit => SourceCategory::CodeReview,
            Self::Linear => SourceCategory::IssueTracker,
            Self::Discourse => SourceCategory::Community,
            Self::Sentry => SourceCategory::Observability,
            Self::Gotify | Self::Ntfy => SourceCategory::PushRelay,
            Self::Feed => SourceCategory::Feed,
        }
    }

    /// Default public cloud hostname if applicable.
    pub const fn default_hostname(&self) -> Option<&'static str> {
        match self {
            Self::GitHub => Some("github.com"),
            Self::GitLab => Some("gitlab.com"),
            Self::Bitbucket => Some("bitbucket.org"),
            Self::Gitee => Some("gitee.com"),
            Self::GitCode => Some("gitcode.com"),
            Self::HuggingFace => Some("huggingface.co"),
            Self::Linear => Some("linear.app"),
            Self::Sentry => Some("sentry.io"),
            Self::Gitea
            | Self::BitbucketDataCenter
            | Self::Gerrit
            | Self::Discourse
            | Self::Gotify
            | Self::Ntfy
            | Self::Feed
            | Self::Custom(_) => None,
        }
    }

    /// Credential input policy for enrollment UI and CLI validation.
    pub const fn credential_requirement(&self) -> CredentialRequirement {
        match self {
            Self::Bitbucket => CredentialRequirement::BasicRequired,
            Self::BitbucketDataCenter | Self::Gerrit | Self::Discourse => {
                CredentialRequirement::TokenWithOptionalUsername
            }
            Self::Ntfy | Self::Feed => CredentialRequirement::Optional,
            Self::GitHub
            | Self::GitLab
            | Self::Gitea
            | Self::Gitee
            | Self::GitCode
            | Self::HuggingFace
            | Self::Linear
            | Self::Sentry
            | Self::Gotify
            | Self::Custom(_) => CredentialRequirement::TokenRequired,
        }
    }

    /// Default read-state ownership model for this provider.
    pub const fn read_state_ownership(&self) -> ReadStateOwnership {
        match self {
            Self::BitbucketDataCenter | Self::Sentry | Self::Gotify | Self::Ntfy | Self::Feed => {
                ReadStateOwnership::LocalWatermark
            }
            Self::GitHub
            | Self::GitLab
            | Self::Gitea
            | Self::Bitbucket
            | Self::Gitee
            | Self::GitCode
            | Self::HuggingFace
            | Self::Gerrit
            | Self::Linear
            | Self::Discourse
            | Self::Custom(_) => ReadStateOwnership::Server,
        }
    }

    /// Self-describing provider descriptor shared across Core, SDK, CLI, FFI, and native GUIs.
    pub fn descriptor(&self) -> ProviderDescriptor {
        let detected = PlatformKind::detect(self, self.default_hostname().unwrap_or(""));
        let caps = compute_capabilities(self, &detected, None);
        let (hostname_placeholder, hostname_editable) = match self {
            Self::GitHub => ("github.com", true),
            Self::GitLab => ("gitlab.com", true),
            Self::Gitea => ("https://codeberg.org", true),
            Self::Bitbucket => ("bitbucket.org", false),
            Self::BitbucketDataCenter => ("https://bitbucket.example.com", true),
            Self::Gitee => ("gitee.com", true),
            Self::GitCode => ("gitcode.com", true),
            Self::HuggingFace => ("huggingface.co", false),
            Self::Gerrit => ("https://gerrit-review.googlesource.com", true),
            Self::Linear => ("linear.app", false),
            Self::Discourse => ("https://users.rust-lang.org", true),
            Self::Sentry => ("sentry.io", true),
            Self::Gotify => ("https://gotify.example.com", true),
            Self::Ntfy => ("https://ntfy.sh/my-topic", true),
            Self::Feed => ("https://github.com/rust-lang/rust/releases.atom", true),
            Self::Custom(_) => ("https://example.com", true),
        };
        let identifier_prefix = match self {
            Self::GitLab => Some("!".to_string()),
            Self::Gerrit => Some("CL ".to_string()),
            Self::GitHub
            | Self::Gitea
            | Self::Bitbucket
            | Self::BitbucketDataCenter
            | Self::Gitee
            | Self::GitCode
            | Self::HuggingFace => Some("#".to_string()),
            Self::Linear
            | Self::Discourse
            | Self::Sentry
            | Self::Gotify
            | Self::Ntfy
            | Self::Feed
            | Self::Custom(_) => None,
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

fn parse_builtin_forge(lower: &str) -> Option<ForgeKind> {
    match lower {
        "github" | "gh" => Some(ForgeKind::GitHub),
        "gitlab" | "gl" => Some(ForgeKind::GitLab),
        "gitea" | "forgejo" | "codeberg" => Some(ForgeKind::Gitea),
        "bitbucket" | "bb" | "bitbucket-cloud" | "bitbucket_cloud" => Some(ForgeKind::Bitbucket),
        "bitbucket_dc" | "bitbucket-dc" | "bitbucket-server" | "bitbucket_server" | "bbdc" => {
            Some(ForgeKind::BitbucketDataCenter)
        }
        "gitee" => Some(ForgeKind::Gitee),
        "gitcode" => Some(ForgeKind::GitCode),
        "huggingface" | "hf" | "hugging-face" | "hugging_face" => Some(ForgeKind::HuggingFace),
        "gerrit" => Some(ForgeKind::Gerrit),
        "linear" => Some(ForgeKind::Linear),
        "discourse" => Some(ForgeKind::Discourse),
        "sentry" => Some(ForgeKind::Sentry),
        "gotify" => Some(ForgeKind::Gotify),
        "ntfy" => Some(ForgeKind::Ntfy),
        "feed" | "rss" | "atom" | "jsonfeed" => Some(ForgeKind::Feed),
        _ => None,
    }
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
        if let Some(builtin) = parse_builtin_forge(&lower) {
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

    fn json_schema(generator: &mut schemars::SchemaGenerator) -> schemars::Schema {
        String::json_schema(generator)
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
        self.supports_mark_as_done = !matches!(semantics, DoneSemantics::None);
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
        if let Some(builtin) = parse_builtin_forge(&lower) {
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
    pub fn custom(slug: impl AsRef<str>) -> Result<Self, crate::CoreError> {
        let normalized = slug.as_ref().trim().to_ascii_lowercase();
        if normalized.is_empty() || normalized.len() > 64 {
            return Err(crate::CoreError::validation(
                "custom platform slug must be between 1 and 64 characters",
            ));
        }
        let valid = normalized
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_');
        if !valid || !normalized.as_bytes()[0].is_ascii_alphanumeric() {
            return Err(crate::CoreError::validation(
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

    /// Enable or configure `mark_as_done` semantics.
    pub const fn with_done_semantics(mut self, semantics: DoneSemantics) -> Self {
        self.mark_as_done = !matches!(semantics, DoneSemantics::None);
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

/// Compute unified `ForgeCapabilities` for a provider/platform/version combination.
pub fn compute_capabilities(
    forge: &ForgeKind,
    platform: &PlatformKind,
    version: Option<&str>,
) -> ForgeCapabilities {
    let base = ForgeCapabilities {
        read_state_ownership: forge.read_state_ownership(),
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
    };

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
                done_semantics: if mark_as_done {
                    DoneSemantics::ArchiveInbox
                } else {
                    DoneSemantics::None
                },
                unsubscribe_thread: true,
                detailed_enrichment: true,
                participating_filter: true,
                oauth_scopes: true,
                device_flow_auth: true,
                cli_auth: true,
                github_graphql: Some(GitHubGraphQlCapabilities::for_github(platform, version)),
                ..base
            }
        }
        ForgeKind::GitLab => ForgeCapabilities {
            oauth_scopes: true,
            ..base
        },
        ForgeKind::Gitea | ForgeKind::Discourse | ForgeKind::Custom(_) => base,
        ForgeKind::Bitbucket | ForgeKind::GitCode => ForgeCapabilities {
            batch_mark_as_read: true,
            ..base
        },
        ForgeKind::Gitee => ForgeCapabilities {
            participating_filter: true,
            batch_mark_as_read: true,
            ..base
        },
        ForgeKind::HuggingFace => ForgeCapabilities {
            mark_as_done: true,
            done_semantics: DoneSemantics::ArchiveInbox,
            participating_filter: true,
            batch_mark_as_read: true,
            ..base
        },
        ForgeKind::Gerrit | ForgeKind::Linear => ForgeCapabilities {
            mark_as_done: true,
            done_semantics: DoneSemantics::ArchiveInbox,
            ..base
        },
        ForgeKind::BitbucketDataCenter | ForgeKind::Ntfy | ForgeKind::Feed => ForgeCapabilities {
            mark_as_done: true,
            done_semantics: DoneSemantics::LocalDismiss,
            ..base
        },
        ForgeKind::Sentry => ForgeCapabilities {
            mark_as_done: true,
            done_semantics: DoneSemantics::LocalDismiss,
            remote_resolve: true,
            ..base
        },
        ForgeKind::Gotify => ForgeCapabilities {
            mark_as_done: true,
            done_semantics: DoneSemantics::DeleteRemote,
            ..base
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
            &ForgeKind::GitHub,
            &PlatformKind::GitHubEnterpriseServer,
            Some("3.11.9"),
        );
        assert!(!caps_311.mark_as_done);
        let gql_311 = caps_311.github_graphql.as_ref();
        assert!(gql_311.is_some_and(|g| !g.answered_discussion && !g.sub_issues));

        let caps_313 = compute_capabilities(
            &ForgeKind::GitHub,
            &PlatformKind::GitHubEnterpriseServer,
            Some("3.13.0"),
        );
        assert!(caps_313.mark_as_done);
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
        assert!(!sentry_caps.done_semantics.is_destructive());

        let gotify_caps = compute_capabilities(&ForgeKind::Gotify, &PlatformKind::Gotify, None);
        assert_eq!(
            gotify_caps.read_state_ownership,
            ReadStateOwnership::LocalWatermark
        );
        assert!(gotify_caps.mark_as_done);
        assert_eq!(gotify_caps.done_semantics, DoneSemantics::DeleteRemote);
        assert!(gotify_caps.done_semantics.is_destructive());
        assert!(!gotify_caps.done_semantics.is_safe_for_auto_done());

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
    }
}
