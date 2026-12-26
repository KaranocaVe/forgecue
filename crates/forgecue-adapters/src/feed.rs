//! Atom 1.0 / RSS 2.0 / RSS 1.0 (RDF) / JSON Feed 1.1 Syndication Adapter.
//!
//! Features:
//! - Supports public feeds (`ResolvedAuth::None`), Bearer token auth, and HTTP Basic Auth
//! - Full conditional polling (`ETag` / `If-None-Match` and `Last-Modified` / `If-Modified-Since`)
//!   with `HTTP 304 Not Modified` short-circuiting and explicit `HTTP 410 Gone` handling
//! - Parses Atom, RSS 2.0, RSS 1.0 (RDF), and JSON Feed 1.1 via `feed-rs`
//! - Strict URL scheme/userinfo sanitization rejecting `javascript:`, `data:`, `file:`, and
//!   embedded credentials in feed/entry links and icons
//! - Uses ForgeCue `LocalWatermark` read/dismiss ownership

use std::collections::HashSet;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use feed_rs::model::{Entry, Feed, FeedType, Link};
use forgecue_models::{
    Account, AuthenticatedUser, ContainerKind, CoreError, ErrorKind, ForgeKind, IssueField, Label,
    Notification, NotificationReason, NotificationUser, PlatformKind, Repository, RepositoryOwner,
    Subject, SubjectType, Urgency, UserType,
};
use reqwest::header::{
    ACCEPT, ETAG, HeaderMap, HeaderValue, IF_MODIFIED_SINCE, IF_NONE_MATCH, LAST_MODIFIED,
};
use reqwest::{Method, StatusCode};
use secrecy::ExposeSecret;
use tokio_util::sync::CancellationToken;
use tracing::warn;
use url::Url;

use crate::http::{
    ForgeHttpClient, MAX_LIST_JSON_BYTES, build_basic_auth_header_value, classify_http_error,
    insert_auth_header, insert_header, normalize_http_resource_url,
    parse_exhausted_rate_limit_reset, parse_safe_web_url, read_bytes_bounded, strip_html_tags,
};
use crate::traits::{
    AccountWebUrls, ActionOutcome, AuthVerifyRequest, AuthenticatedAccountInfo, ForgeAdapter,
    ListNotificationsOptions, ListNotificationsOutcome, ResolvedAuth, UrlResolveIntent,
};

const FEED_ACCEPT_HEADER: &str = "application/atom+xml, application/rss+xml, application/feed+json, application/rdf+xml;q=0.9, application/xml;q=0.8, text/xml;q=0.7";
const FEED_MAX_ENTRIES: usize = 200;
const FEED_MAX_LOGIN_CHARS: usize = 64;
const FEED_MAX_TITLE_CHARS: usize = 200;
const FEED_MAX_SUMMARY_CHARS: usize = 400;
const FEED_MAX_CATEGORIES: usize = 5;
const FEED_DEFAULT_CATEGORY_COLOR: &str = "6e7781";

/// Syndication feed adapter (Atom 1.0, RSS 2.0, RSS 1.0 RDF, JSON Feed 1.1).
#[derive(Debug, Clone)]
pub struct FeedAdapter {
    http: ForgeHttpClient,
    feed_url_override: Option<Url>,
}

impl FeedAdapter {
    pub fn new(http: ForgeHttpClient) -> Self {
        Self {
            http,
            feed_url_override: None,
        }
    }

    pub fn with_feed_url_override(http: ForgeHttpClient, url: Url) -> Self {
        Self {
            http,
            feed_url_override: Some(url),
        }
    }

    fn request_url(&self, raw: &str) -> Result<Url, CoreError> {
        if let Some(ov) = &self.feed_url_override {
            return Ok(ov.clone());
        }
        let normalized = normalize_http_resource_url(raw, "Feed")?;
        Url::parse(&normalized).map_err(|e| CoreError::validation(format!("invalid Feed URL: {e}")))
    }

    fn build_headers(auth: &ResolvedAuth) -> Result<HeaderMap, CoreError> {
        let mut headers = HeaderMap::new();
        headers.insert(ACCEPT, HeaderValue::from_static(FEED_ACCEPT_HEADER));

        match auth {
            ResolvedAuth::None => Ok(headers),
            ResolvedAuth::Token(secret) => {
                let token = secret.expose_secret().trim();
                if token.is_empty() || token.chars().any(|c| c.is_whitespace() || c.is_control()) {
                    return Err(CoreError::validation(
                        "Feed bearer token must be non-empty without whitespace or control characters",
                    ));
                }
                insert_auth_header(&mut headers, &format!("Bearer {token}"))?;
                Ok(headers)
            }
            ResolvedAuth::Basic { username, token } => {
                let value = build_basic_auth_header_value(username, token.expose_secret(), "Feed")?;
                insert_auth_header(&mut headers, &value)?;
                Ok(headers)
            }
            ResolvedAuth::GitHubCli { .. } => Err(CoreError::validation(
                "Feed does not support GitHub CLI authentication",
            )),
        }
    }
}

#[async_trait]
impl ForgeAdapter for FeedAdapter {
    fn forge_kind(&self) -> ForgeKind {
        ForgeKind::Feed
    }

    fn validate_hostname(&self, hostname: &str) -> Result<String, CoreError> {
        normalize_http_resource_url(hostname, "Feed")
    }

    fn validate_token(&self, token: &str) -> Result<(), CoreError> {
        let trimmed = token.trim();
        if trimmed.is_empty() || trimmed.chars().any(|c| c.is_whitespace() || c.is_control()) {
            return Err(CoreError::validation(
                "Feed token must be non-empty without whitespace or control characters",
            ));
        }
        Ok(())
    }

    async fn fetch_authenticated_user(
        &self,
        req: &AuthVerifyRequest,
        cancel: &CancellationToken,
    ) -> Result<AuthenticatedAccountInfo, CoreError> {
        let normalized_url = self.validate_hostname(&req.hostname)?;
        let display_url = Url::parse(&normalized_url)
            .map_err(|e| CoreError::validation(format!("invalid Feed URL: {e}")))?;
        let req_url = self.request_url(&normalized_url)?;
        let headers = Self::build_headers(&req.auth)?;

        let resp = self
            .http
            .send(Method::GET, req_url.clone(), headers, None, cancel)
            .await?;
        let status = resp.status();
        let resp_headers = resp.headers().clone();

        if status == StatusCode::GONE {
            return Err(CoreError::new(
                ErrorKind::NotFound,
                "feed permanently removed (HTTP 410 Gone)",
            )
            .with_status(410));
        }
        if !status.is_success() {
            return Err(classify_http_error("Feed", status, &resp_headers, None));
        }

        let bytes = read_bytes_bounded(resp, MAX_LIST_JSON_BYTES, "Feed", cancel).await?;
        let feed = parse_feed_bytes(&bytes, &display_url)?;

        let host_and_path = format_host_and_path(&display_url);
        let feed_title = feed
            .title
            .as_ref()
            .map(|t| clean_whitespace(&t.content))
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| host_and_path.clone());

        let login = truncate_chars(&feed_title, FEED_MAX_LOGIN_CHARS);
        let avatar_url = feed
            .icon
            .as_ref()
            .or(feed.logo.as_ref())
            .and_then(|img| resolve_safe_feed_url(&img.uri, &display_url));

        Ok(AuthenticatedAccountInfo {
            user: AuthenticatedUser {
                id: forgecue_models::redacted_url_identity(&normalized_url),
                login,
                name: Some(feed_title),
                avatar_url,
            },
            platform: PlatformKind::Feed,
            version: Some(feed_type_label(&feed.feed_type).to_string()),
            scopes: Vec::new(),
            resolved_cli_identity: None,
        })
    }

    async fn list_notifications(
        &self,
        account: &Account,
        auth_val: &ResolvedAuth,
        options: &ListNotificationsOptions,
        cancel: &CancellationToken,
    ) -> Result<ListNotificationsOutcome, CoreError> {
        let req_url = self.request_url(&account.hostname)?;
        let canonical_url = Url::parse(&account.hostname)
            .ok()
            .filter(|u| matches!(u.scheme(), "http" | "https"))
            .unwrap_or_else(|| req_url.clone());

        let mut headers = Self::build_headers(auth_val)?;
        if let Some(etag) = &options.if_none_match
            && insert_header(&mut headers, IF_NONE_MATCH, etag).is_err()
        {
            warn!("ignoring malformed cached ETag validator for Feed");
        }
        if let Some(lm) = &options.if_modified_since
            && insert_header(&mut headers, IF_MODIFIED_SINCE, lm).is_err()
        {
            warn!("ignoring malformed cached Last-Modified validator for Feed");
        }

        let resp = self
            .http
            .send(Method::GET, req_url, headers, None, cancel)
            .await?;
        let status = resp.status();
        let resp_headers = resp.headers().clone();
        let rate_limit_reset_at = parse_exhausted_rate_limit_reset(&resp_headers);

        if status == StatusCode::NOT_MODIFIED {
            return Ok(ListNotificationsOutcome::NotModified {
                etag: header_str(&resp_headers, ETAG).or_else(|| options.if_none_match.clone()),
                last_modified: header_str(&resp_headers, LAST_MODIFIED)
                    .or_else(|| options.if_modified_since.clone()),
                poll_interval_secs: None,
                rate_limit_reset_at,
            });
        }

        if status == StatusCode::GONE {
            return Err(CoreError::new(
                ErrorKind::NotFound,
                "feed permanently removed (HTTP 410 Gone)",
            )
            .with_status(410));
        }

        if !status.is_success() {
            return Err(classify_http_error("Feed", status, &resp_headers, None));
        }

        let etag = header_str(&resp_headers, ETAG);
        let last_modified = header_str(&resp_headers, LAST_MODIFIED);

        let bytes = read_bytes_bounded(resp, MAX_LIST_JSON_BYTES, "Feed", cancel).await?;
        let feed = parse_feed_bytes(&bytes, &canonical_url)?;
        let notifications = transform_feed_entries(account, &feed, &canonical_url);

        Ok(ListNotificationsOutcome::Fetched {
            notifications,
            etag,
            last_modified,
            poll_interval_secs: None,
            rate_limit_reset_at,
            sso_required: false,
        })
    }

    async fn mark_as_read(
        &self,
        _account: &Account,
        _auth_val: &ResolvedAuth,
        notification_ids: &[String],
        _cancel: &CancellationToken,
    ) -> Vec<ActionOutcome> {
        ActionOutcome::all_ok(notification_ids)
    }

    async fn mark_as_done(
        &self,
        _account: &Account,
        _auth_val: &ResolvedAuth,
        notification_ids: &[String],
        _cancel: &CancellationToken,
    ) -> Vec<ActionOutcome> {
        ActionOutcome::all_ok(notification_ids)
    }

    async fn unsubscribe(
        &self,
        _account: &Account,
        _auth_val: &ResolvedAuth,
        _notification_id: &str,
        _cancel: &CancellationToken,
    ) -> Result<(), CoreError> {
        Err(CoreError::unsupported(
            "Atom / RSS feeds do not support thread unsubscribe",
        ))
    }

    async fn resolve_notification_url(
        &self,
        _account: &Account,
        _auth_val: &ResolvedAuth,
        notification: &Notification,
        _intent: UrlResolveIntent,
        _cancel: &CancellationToken,
    ) -> Result<Url, CoreError> {
        Ok(notification
            .subject
            .html_url
            .clone()
            .unwrap_or_else(|| notification.default_web_url()))
    }

    fn account_web_urls(&self, account: &Account) -> AccountWebUrls {
        let feed_url = normalize_http_resource_url(&account.hostname, "Feed")
            .ok()
            .and_then(|s| Url::parse(&s).ok())
            .map(strip_url_secrets);
        AccountWebUrls {
            profile: None,
            settings: None,
            issues: None,
            pull_requests: None,
            notifications: feed_url,
            pat_settings: None,
        }
    }
}

fn header_str(headers: &HeaderMap, name: reqwest::header::HeaderName) -> Option<String> {
    headers
        .get(name)
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
}

fn parse_feed_bytes(bytes: &[u8], base_uri: &Url) -> Result<Feed, CoreError> {
    feed_rs::parser::Builder::new()
        .base_uri(Some(base_uri.as_str()))
        .id_generator(deterministic_missing_id)
        .build()
        .parse(bytes)
        .map_err(|e| {
            CoreError::new(
                ErrorKind::Unknown,
                format!("invalid syndication feed payload: {e}"),
            )
        })
}

/// Deterministic fallback ID generator when a feed omits `<id>` / `<guid>` on an entry.
#[allow(clippy::ref_option)]
fn deterministic_missing_id(
    links: &[Link],
    title: &Option<feed_rs::model::Text>,
    uri: Option<&str>,
) -> String {
    let mut parts = Vec::new();
    if let Some(link) = links.first()
        && !link.href.trim().is_empty()
    {
        parts.push(link.href.trim());
    }
    if let Some(t) = title
        && !t.content.trim().is_empty()
    {
        parts.push(t.content.trim());
    }
    if parts.is_empty()
        && let Some(u) = uri
    {
        parts.push(u.trim());
    }
    let joined = parts.join("|");
    format!("feed-item-{:016x}", fnv1a_64(joined.as_bytes()))
}

fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bytes {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    hash
}

fn transform_feed_entries(
    account: &Account,
    feed: &Feed,
    canonical_feed_url: &Url,
) -> Vec<Notification> {
    let host = canonical_feed_url.host_str().unwrap_or("feed").to_string();
    let feed_title = feed
        .title
        .as_ref()
        .map(|t| clean_whitespace(&t.content))
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| host.clone());

    let site_url = pick_safe_feed_site_url(&feed.links, canonical_feed_url);
    let feed_icon = feed
        .icon
        .as_ref()
        .or(feed.logo.as_ref())
        .and_then(|img| resolve_safe_feed_url(&img.uri, canonical_feed_url));

    let feed_updated = feed
        .updated
        .as_ref()
        .or(feed.published.as_ref())
        .and_then(|zdt| {
            let ts = zdt.timestamp();
            timestamp_to_chrono(ts.as_second(), ts.subsec_nanosecond())
        });

    let repo_template = Repository {
        name: feed_title.clone(),
        full_name: feed_title,
        html_url: site_url,
        owner: RepositoryOwner {
            login: host,
            avatar_url: feed_icon,
            user_type: UserType::Organization,
        },
        kind: ContainerKind::Feed,
    };

    let mut seen_ids = HashSet::new();
    let mut notifications = Vec::with_capacity(feed.entries.len().min(FEED_MAX_ENTRIES));

    for (idx, entry) in feed.entries.iter().take(FEED_MAX_ENTRIES).enumerate() {
        let notif = transform_entry(
            account,
            entry,
            idx,
            canonical_feed_url,
            feed_updated,
            &repo_template,
        );
        if seen_ids.insert(notif.id.clone()) {
            notifications.push(notif);
        }
    }

    notifications
}

fn transform_entry(
    account: &Account,
    entry: &Entry,
    index: usize,
    canonical_feed_url: &Url,
    feed_updated: Option<DateTime<Utc>>,
    repo_template: &Repository,
) -> Notification {
    let entry_base = entry
        .base
        .as_deref()
        .and_then(|b| resolve_safe_feed_url(b, canonical_feed_url))
        .unwrap_or_else(|| canonical_feed_url.clone());

    let entry_url = pick_safe_entry_link(&entry.links, &entry_base);

    let updated_at = entry
        .updated
        .as_ref()
        .or(entry.published.as_ref())
        .and_then(|zdt| {
            let ts = zdt.timestamp();
            timestamp_to_chrono(ts.as_second(), ts.subsec_nanosecond())
        })
        .or(feed_updated)
        .unwrap_or(DateTime::<Utc>::UNIX_EPOCH);

    let title = entry
        .title
        .as_ref()
        .map(|t| clean_whitespace(&t.content))
        .filter(|s| !s.is_empty())
        .map_or_else(
            || "Untitled entry".to_string(),
            |s| truncate_chars(&s, FEED_MAX_TITLE_CHARS),
        );

    let id = {
        let raw_id = entry.id.trim();
        if !raw_id.is_empty() {
            raw_id.to_string()
        } else if let Some(u) = &entry_url {
            u.as_str().to_string()
        } else {
            let fallback_key = format!("{}|{}|{index}", title, updated_at.timestamp());
            format!("feed-entry-{:016x}", fnv1a_64(fallback_key.as_bytes()))
        }
    };

    let release_tag = entry_url.as_ref().and_then(extract_release_tag);
    let subject_type = if release_tag.is_some() {
        SubjectType::Release
    } else {
        SubjectType::FeedEntry
    };

    let mut subject = Subject::base(title.clone(), subject_type, None, None);
    subject.html_url = entry_url;
    subject.tag_name = release_tag;
    subject.urgency = Some(if subject_type == SubjectType::Release {
        Urgency::Normal
    } else {
        Urgency::Low
    });

    if let Some(author) = entry.authors.first()
        && let Some(user) = build_feed_author(author, &entry_base)
    {
        subject.author = Some(user.clone());
        subject.user = Some(user);
    }

    let labels = extract_entry_categories(entry);
    if !labels.is_empty() {
        subject.label_count = Some(labels.len() as u32);
        subject.labels = labels;
    }

    let summary_text = entry
        .summary
        .as_ref()
        .map(|s| s.content.as_str())
        .or_else(|| entry.content.as_ref().and_then(|c| c.body.as_deref()));
    if let Some(raw_summary) = summary_text {
        let plain = strip_html_tags(raw_summary);
        if !plain.is_empty() && plain != title {
            let excerpt = truncate_chars(&plain, FEED_MAX_SUMMARY_CHARS);
            subject.excerpt = Some(excerpt.clone());
            subject.issue_fields.push(IssueField {
                name: "Summary".to_string(),
                value: excerpt,
                fill_color: None,
            });
        }
    }
    subject.enriched = true;

    Notification {
        id,
        account_id: account.id.clone(),
        forge: ForgeKind::Feed,
        unread: true,
        updated_at,
        reason: NotificationReason::Broadcast,
        subject,
        repository: repo_template.clone(),
        order: 0,
        forge_metadata: None,
    }
}

fn build_feed_author(person: &feed_rs::model::Person, base: &Url) -> Option<NotificationUser> {
    let name = person
        .name
        .as_deref()
        .map(clean_whitespace)
        .filter(|s| !s.is_empty());
    let email = person
        .email
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string);
    let login = name.clone().or(email)?;
    let html_url = person
        .uri
        .as_deref()
        .and_then(|u| resolve_safe_feed_url(u, base));

    let user_type = UserType::infer_from_login(&login, None);
    Some(NotificationUser {
        login,
        name,
        avatar_url: None,
        html_url,
        user_type,
    })
}

fn extract_entry_categories(entry: &Entry) -> Vec<Label> {
    let mut seen = HashSet::new();
    let mut labels = Vec::new();
    for cat in &entry.categories {
        let term = cat
            .label
            .as_deref()
            .map(clean_whitespace)
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| clean_whitespace(&cat.term));
        if term.is_empty() {
            continue;
        }
        if seen.insert(term.to_ascii_lowercase()) {
            labels.push(Label {
                name: term,
                color: FEED_DEFAULT_CATEGORY_COLOR.to_string(),
            });
            if labels.len() >= FEED_MAX_CATEGORIES {
                break;
            }
        }
    }
    labels
}

fn pick_safe_entry_link(links: &[Link], base: &Url) -> Option<Url> {
    links
        .iter()
        .filter(|l| {
            l.rel
                .as_deref()
                .is_none_or(|r| r.eq_ignore_ascii_case("alternate"))
        })
        .find_map(|l| resolve_safe_feed_url(&l.href, base))
        .or_else(|| {
            links
                .iter()
                .filter(|l| {
                    l.rel
                        .as_deref()
                        .is_none_or(|r| !r.eq_ignore_ascii_case("self"))
                })
                .find_map(|l| resolve_safe_feed_url(&l.href, base))
        })
        .or_else(|| {
            links
                .iter()
                .find_map(|l| resolve_safe_feed_url(&l.href, base))
        })
}

fn pick_safe_feed_site_url(links: &[Link], canonical_feed_url: &Url) -> Url {
    links
        .iter()
        .filter(|l| {
            l.rel
                .as_deref()
                .is_none_or(|r| r.eq_ignore_ascii_case("alternate"))
        })
        .find_map(|l| resolve_safe_feed_url(&l.href, canonical_feed_url))
        .or_else(|| {
            links
                .iter()
                .filter(|l| {
                    l.rel
                        .as_deref()
                        .is_none_or(|r| !r.eq_ignore_ascii_case("self"))
                })
                .find_map(|l| resolve_safe_feed_url(&l.href, canonical_feed_url))
        })
        .unwrap_or_else(|| strip_url_secrets(canonical_feed_url.clone()))
}

fn strip_url_secrets(mut url: Url) -> Url {
    let _ = url.set_username("");
    let _ = url.set_password(None);
    url.set_query(None);
    url.set_fragment(None);
    url
}

fn resolve_safe_feed_url(raw: &str, base: &Url) -> Option<Url> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    match Url::parse(trimmed) {
        Ok(parsed) => parse_safe_web_url(parsed.as_str()),
        Err(url::ParseError::RelativeUrlWithoutBase) => {
            let joined = base.join(trimmed).ok()?;
            parse_safe_web_url(joined.as_str())
        }
        Err(_) => None,
    }
}

fn extract_release_tag(url: &Url) -> Option<String> {
    let (_, rest) = url.path().split_once("/releases/tag/")?;
    let tag = rest.split('/').find(|s| !s.is_empty())?;
    Some(tag.to_string())
}

fn timestamp_to_chrono(secs: i64, subsec_nanos: i32) -> Option<DateTime<Utc>> {
    if subsec_nanos >= 0 {
        DateTime::from_timestamp(secs, subsec_nanos.cast_unsigned())
    } else {
        let adj_secs = secs.checked_sub(1)?;
        let adj_nanos = 1_000_000_000_i32.checked_add(subsec_nanos)?;
        DateTime::from_timestamp(adj_secs, adj_nanos.cast_unsigned())
    }
}

fn feed_type_label(ft: &FeedType) -> &'static str {
    match ft {
        FeedType::Atom => "Atom",
        FeedType::JSON => "JSON Feed",
        FeedType::RSS0 => "RSS 0.x",
        FeedType::RSS1 => "RSS 1.0",
        FeedType::RSS2 => "RSS 2.0",
    }
}

fn format_host_and_path(url: &Url) -> String {
    let host = url.host_str().unwrap_or("feed");
    let path = url.path().trim_end_matches('/');
    if path.is_empty() || path == "/" {
        host.to_string()
    } else {
        format!("{host}{path}")
    }
}

fn clean_whitespace(raw: &str) -> String {
    raw.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn truncate_chars(input: &str, max_chars: usize) -> String {
    let mut chars = input.chars();
    let prefix: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() && max_chars > 1 {
        let mut truncated: String = prefix.chars().take(max_chars - 1).collect();
        truncated.push('…');
        truncated
    } else {
        prefix
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolve_safe_feed_url_blocks_malicious_schemes_and_userinfo() {
        let base = Url::parse("https://github.com/rust-lang/rust/releases.atom").expect("url");
        assert!(resolve_safe_feed_url("javascript:alert(1)", &base).is_none());
        assert!(resolve_safe_feed_url("data:text/html,<script>alert(1)</script>", &base).is_none());
        assert!(resolve_safe_feed_url("file:///etc/passwd", &base).is_none());
        assert!(resolve_safe_feed_url("https://user:pass@evil.example.com/x", &base).is_none());
        assert_eq!(
            resolve_safe_feed_url("/rust-lang/rust/releases/tag/1.90.0", &base)
                .expect("relative")
                .as_str(),
            "https://github.com/rust-lang/rust/releases/tag/1.90.0"
        );
    }

    #[test]
    fn timestamp_to_chrono_handles_positive_and_pre_epoch_timestamps() {
        let pos = timestamp_to_chrono(1_700_000_000, 500_000_000).expect("pos");
        assert_eq!(pos.timestamp(), 1_700_000_000);
        assert_eq!(pos.timestamp_subsec_nanos(), 500_000_000);

        let neg = timestamp_to_chrono(-5, -123_456_789).expect("neg");
        assert_eq!(neg.timestamp(), -6);
        assert_eq!(neg.timestamp_subsec_nanos(), 876_543_211);
    }

    #[test]
    fn feed_html_stripping_preserves_angle_math_and_decodes_entities() {
        assert_eq!(
            strip_html_tags("latency < 5ms &amp; ok"),
            "latency < 5ms & ok"
        );
        assert_eq!(
            strip_html_tags("<p>latency &lt; 5ms &amp; <b>ok</b></p>"),
            "latency < 5ms & ok"
        );

        let atom = br#"<?xml version="1.0" encoding="utf-8"?>
<feed xmlns="http://www.w3.org/2005/Atom">
  <id>tag:example.org,2026:perf</id>
  <title>Perf Blog</title>
  <updated>2026-12-25T10:00:00Z</updated>
  <entry>
    <id>tag:example.org,2026:e1</id>
    <title>Benchmark update</title>
    <updated>2026-12-25T10:00:00Z</updated>
    <summary type="html">&lt;p&gt;latency &lt; 5ms &amp;amp; &lt;b&gt;ok&lt;/b&gt;&lt;/p&gt;</summary>
  </entry>
</feed>"#;
        let base = Url::parse("https://example.org/feed.xml").expect("url");
        let feed = parse_feed_bytes(atom, &base).expect("parse atom");
        let account = Account {
            id: forgecue_models::AccountId::from_raw("feed:example"),
            forge: ForgeKind::Feed,
            method: forgecue_models::AuthMethod::None,
            platform: PlatformKind::Feed,
            hostname: base.to_string(),
            version: None,
            client_id: None,
            username: None,
            cli_identity: None,
            user: AuthenticatedUser {
                id: "feed".to_string(),
                login: "Perf Blog".to_string(),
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
        let items = transform_feed_entries(&account, &feed, &base);
        assert_eq!(items.len(), 1);
        assert_eq!(
            items[0].subject.excerpt.as_deref(),
            Some("latency < 5ms & ok")
        );
    }
}
