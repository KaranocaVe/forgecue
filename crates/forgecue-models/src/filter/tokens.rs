//! Search qualifiers and validated search tokens (`org:`, `repo:`, `title:`, `source:`,
//! `urgency:`, `author:`, `commenter:`).

use std::collections::HashMap;
use std::fmt;
use std::str::FromStr;

#[cfg(feature = "schema")]
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::forge::{ForgeKind, ProviderDescriptor, SourceCategory};
use crate::notification::{Notification, Urgency, UserType};

/// Search qualifier prefix supported by Gitify and ForgeCue.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(rename_all = "lowercase")]
pub enum SearchQualifier {
    Author,
    Commenter,
    Org,
    Repo,
    Source,
    Title,
    Urgency,
}

impl SearchQualifier {
    /// Qualifiers that execute pre-enrichment against base notification fields.
    pub const BASE: &'static [Self] = &[
        Self::Org,
        Self::Repo,
        Self::Title,
        Self::Source,
        Self::Urgency,
    ];
    /// Qualifiers requiring enriched or natively populated actor details.
    pub const DETAILED: &'static [Self] = &[Self::Author, Self::Commenter];
    /// All supported search token qualifiers.
    pub const ALL: &'static [Self] = &[
        Self::Org,
        Self::Repo,
        Self::Title,
        Self::Source,
        Self::Urgency,
        Self::Author,
        Self::Commenter,
    ];

    /// Canonical `lowercase` wire identifier matching Serde serialization.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Author => "author",
            Self::Commenter => "commenter",
            Self::Org => "org",
            Self::Repo => "repo",
            Self::Source => "source",
            Self::Title => "title",
            Self::Urgency => "urgency",
        }
    }

    pub const fn prefix(self) -> &'static str {
        match self {
            Self::Author => "author:",
            Self::Commenter => "commenter:",
            Self::Org => "org:",
            Self::Repo => "repo:",
            Self::Source => "source:",
            Self::Title => "title:",
            Self::Urgency => "urgency:",
        }
    }

    pub const fn requires_detailed(self) -> bool {
        matches!(self, Self::Author | Self::Commenter)
    }
}

impl fmt::Display for SearchQualifier {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Validated search token (e.g., `org:gitify-app`, `repo:"Release notes from forgecue"`, `source:sentry`).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(try_from = "String", into = "String")]
pub struct SearchToken {
    qualifier: SearchQualifier,
    value: String,
}

impl SearchToken {
    /// Parse and normalize raw user input matching Gitify's rules while supporting quoted
    /// multi-word container/title values (`repo:"Release notes from forgecue"`) and
    /// multi-source qualifiers (`source:sentry`, `urgency:high`).
    pub fn parse(raw: &str) -> Result<Self, String> {
        let trimmed = raw.trim();
        let lower = trimmed.to_ascii_lowercase();
        let mut matched = None;
        for &q in SearchQualifier::ALL {
            if lower.starts_with(q.prefix()) {
                matched = Some((q, &trimmed[q.prefix().len()..]));
                break;
            }
        }
        let (qualifier, rest) =
            matched.ok_or_else(|| format!("unsupported search token qualifier in '{trimmed}'"))?;
        let val_trimmed = rest.trim();

        let (normalized, was_quoted) =
            if val_trimmed.len() >= 2 && val_trimmed.starts_with('"') && val_trimmed.ends_with('"')
            {
                (val_trimmed[1..val_trimmed.len() - 1].trim(), true)
            } else {
                let val = match qualifier {
                    SearchQualifier::Title => val_trimmed.split_whitespace().next().unwrap_or(""),
                    _ => val_trimmed,
                };
                (val, false)
            };

        if normalized.is_empty() {
            return Err(format!(
                "search token '{}' has empty value",
                qualifier.prefix()
            ));
        }
        if normalized.chars().any(char::is_control) {
            return Err(format!(
                "search token '{}' contains invalid control characters",
                qualifier.prefix()
            ));
        }
        if !was_quoted && normalized.chars().any(char::is_whitespace) {
            return Err(format!(
                "search token '{}' contains whitespace (wrap multi-word values in quotes)",
                qualifier.prefix()
            ));
        }

        if qualifier == SearchQualifier::Source
            && ForgeKind::from_str(normalized).is_err()
            && SourceCategory::from_str(normalized).is_err()
            && ForgeKind::custom(normalized).is_err()
        {
            return Err(format!("unknown source qualifier value '{normalized}'"));
        }
        if qualifier == SearchQualifier::Urgency && Urgency::from_str(normalized).is_err() {
            return Err(format!("unknown urgency qualifier value '{normalized}'"));
        }

        Ok(Self {
            qualifier,
            value: normalized.to_string(),
        })
    }

    pub const fn qualifier(&self) -> SearchQualifier {
        self.qualifier
    }

    pub fn value(&self) -> &str {
        &self.value
    }

    pub fn canonical(&self) -> String {
        if self.value.chars().any(char::is_whitespace) {
            format!("{}\"{}\"", self.qualifier.prefix(), self.value)
        } else {
            format!("{}{}", self.qualifier.prefix(), self.value)
        }
    }

    /// Evaluate whether a notification matches this token (zero-allocation for exact qualifiers).
    pub fn matches(&self, n: &Notification) -> bool {
        self.matches_with_providers::<std::collections::hash_map::RandomState>(n, None)
    }

    /// Evaluate this search token with optional registered provider metadata (so custom
    /// [`ForgeKind::Custom`] sources resolve their true [`SourceCategory`]).
    pub fn matches_with_providers<S: std::hash::BuildHasher>(
        &self,
        n: &Notification,
        providers: Option<&HashMap<ForgeKind, ProviderDescriptor, S>>,
    ) -> bool {
        match self.qualifier {
            SearchQualifier::Org => n.repository.owner.login.eq_ignore_ascii_case(&self.value),
            SearchQualifier::Repo => {
                n.repository.full_name.eq_ignore_ascii_case(&self.value)
                    || n.repository.name.eq_ignore_ascii_case(&self.value)
            }
            SearchQualifier::Title => {
                contains_ascii_case_insensitive(&n.subject.title, &self.value)
            }
            SearchQualifier::Source => {
                let effective_cat = providers
                    .and_then(|map| map.get(&n.forge))
                    .map_or_else(|| n.forge.category(), |d| d.category);
                n.forge.as_str().eq_ignore_ascii_case(&self.value)
                    || ForgeKind::from_str(&self.value).is_ok_and(|k| k == n.forge)
                    || SourceCategory::from_str(&self.value).is_ok_and(|c| c == effective_cat)
            }
            SearchQualifier::Urgency => Urgency::from_str(&self.value)
                .is_ok_and(|u| u == n.effective_urgency_with_providers(providers)),
            SearchQualifier::Author => n
                .effective_actor()
                .is_some_and(|a| login_matches_token(&a.login, a.user_type, &self.value)),
            SearchQualifier::Commenter => n
                .subject
                .commenter
                .as_ref()
                .is_some_and(|c| login_matches_token(&c.login, c.user_type, &self.value)),
        }
    }
}

fn strip_bot_suffix(s: &str) -> &str {
    let len = s.len();
    if len >= 5 && s.as_bytes()[len - 5..].eq_ignore_ascii_case(b"[bot]") {
        &s[..len - 5]
    } else {
        s
    }
}

fn login_matches_token(login: &str, user_type: UserType, needle: &str) -> bool {
    if login.eq_ignore_ascii_case(needle) {
        return true;
    }
    if user_type == UserType::Bot {
        return strip_bot_suffix(login).eq_ignore_ascii_case(strip_bot_suffix(needle));
    }
    false
}

pub(super) fn contains_ascii_case_insensitive(haystack: &str, needle: &str) -> bool {
    if needle.is_empty() {
        return true;
    }
    if needle.is_ascii() {
        let nb = needle.as_bytes();
        let hb = haystack.as_bytes();
        if nb.len() > hb.len() {
            return false;
        }
        return hb.windows(nb.len()).any(|w| w.eq_ignore_ascii_case(nb));
    }
    haystack.to_lowercase().contains(&needle.to_lowercase())
}

impl fmt::Display for SearchToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.canonical())
    }
}

impl TryFrom<String> for SearchToken {
    type Error = String;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::parse(&value)
    }
}

impl From<SearchToken> for String {
    fn from(token: SearchToken) -> Self {
        token.canonical()
    }
}
