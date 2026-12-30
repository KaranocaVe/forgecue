//! Pure, zero-I/O presentation primitives shared across Core, CLI, Bridge/FFI/C-ABI,
//! and all native desktop frontends (macOS, Windows, GNOME, KDE).
//!
//! Centralizes action eligibility, batch-done classification, relative-time and calendar
//! date bucketing, semantic color tones, quote-aware filter token list parsing, network
//! host detection, deterministic avatar palette hashing, and WCAG 2.1 contrast adjustment.

use std::collections::HashSet;
use std::fmt;
use std::net::{IpAddr, Ipv6Addr, SocketAddr};

use chrono::{DateTime, Datelike, NaiveDate, Utc};
use serde::{Deserialize, Serialize};

use crate::filter::{SearchQualifier, SearchToken};
use crate::forge::{DoneSemantics, ForgeCapabilities};
use crate::notification::{
    CheckStatus, Notification, ReviewDecision, SubjectState, SubjectType, Urgency,
};

/// Canonical per-notification action eligibility derived once in the domain layer
/// so Rust Core, CLI, Bridge/FFI/C-ABI, and all native frontends agree on action gating.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ActionEligibility {
    pub can_mark_read: bool,
    pub can_mark_done: bool,
    pub is_destructive_done: bool,
    pub is_safe_for_auto_done: bool,
    pub done_semantics: DoneSemantics,
    pub can_resolve: bool,
    pub can_unsubscribe: bool,
}

impl ActionEligibility {
    /// Compute canonical action eligibility for a single notification given its account capabilities.
    pub fn for_notification(notification: &Notification, caps: &ForgeCapabilities) -> Self {
        let can_mark_done = !notification.is_local_read_only()
            && caps.done_semantics.supports_mark_as_done()
            && (caps.is_destructive_done() || notification.unread || caps.is_safe_for_auto_done());
        Self {
            can_mark_read: notification.unread,
            can_mark_done,
            is_destructive_done: caps.is_destructive_done(),
            is_safe_for_auto_done: caps.is_safe_for_auto_done(),
            done_semantics: caps.done_semantics,
            can_resolve: caps.remote_resolve,
            can_unsubscribe: caps.unsubscribe_thread,
        }
    }
}

/// Summary of batch `mark_as_done` eligibility and destructiveness across a heterogeneous selection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct BatchDoneSummary {
    /// Total notifications eligible for `mark_as_done`.
    pub eligible_count: usize,
    /// Number of eligible notifications whose `done_semantics` is destructive (e.g., Gotify delete).
    pub destructive_count: usize,
    /// Number of eligible notifications whose `done_semantics` is non-destructive (`ArchiveInbox` + `LocalDismiss`).
    pub safe_count: usize,
    /// Number of distinct accounts contributing at least one destructive eligible notification.
    pub distinct_destructive_accounts: usize,
    /// Dominant [`DoneSemantics`] representing the batch for action labeling.
    pub dominant_semantics: DoneSemantics,
    /// True when the batch mixes destructive AND safe eligible notifications.
    pub is_mixed_destructive: bool,
    /// True when any eligible notification is destructive and requires confirmation.
    pub requires_confirmation: bool,
}

/// Classify a heterogeneous batch of `(notification, capabilities)` pairs for batch
/// "Mark as Done / Dismiss / Delete" presentation and confirmation gating.
pub fn classify_batch_done<'a>(
    items: impl IntoIterator<Item = (&'a Notification, &'a ForgeCapabilities)>,
) -> BatchDoneSummary {
    let mut eligible_count: usize = 0;
    let mut destructive_count: usize = 0;
    let mut safe_count: usize = 0;
    let mut dismiss_count: usize = 0;
    let mut destructive_accounts: HashSet<&'a str> = HashSet::new();

    for (notification, caps) in items {
        let elig = ActionEligibility::for_notification(notification, caps);
        if !elig.can_mark_done {
            continue;
        }
        eligible_count += 1;
        if elig.is_destructive_done {
            destructive_count += 1;
            destructive_accounts.insert(notification.account_id.as_str());
        } else {
            safe_count += 1;
            if elig.done_semantics == DoneSemantics::LocalDismiss {
                dismiss_count += 1;
            }
        }
    }

    let dominant_semantics = if eligible_count == 0 {
        DoneSemantics::None
    } else if destructive_count == eligible_count {
        DoneSemantics::DeleteRemote
    } else if dismiss_count == eligible_count {
        DoneSemantics::LocalDismiss
    } else {
        DoneSemantics::ArchiveInbox
    };

    BatchDoneSummary {
        eligible_count,
        destructive_count,
        safe_count,
        distinct_destructive_accounts: destructive_accounts.len(),
        dominant_semantics,
        is_mixed_destructive: destructive_count > 0 && safe_count > 0,
        requires_confirmation: destructive_count > 0,
    }
}

/// Locale-independent relative time bucket for notification timestamps.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RelativeTimeBucket {
    JustNow,
    Minutes(u64),
    Hours(u64),
    Days(u64),
    Weeks(u64),
    Months(u64),
    Years(u64),
    CalendarDate { year: i32, month: u32, day: u32 },
}

/// Classify elapsed time between `updated_at_epoch_ms` and `now_epoch_ms` into a
/// locale-independent [`RelativeTimeBucket`].
///
/// - Future timestamps (`updated_at_epoch_ms >= now_epoch_ms`) map cleanly to [`RelativeTimeBucket::JustNow`].
/// - Arithmetic is overflow-safe across the full `i64` range.
/// - When `use_calendar_after_days` is `Some(threshold)` and elapsed days `>= threshold`,
///   returns [`RelativeTimeBucket::CalendarDate`] (UTC calendar date) if representable.
pub fn classify_relative_time(
    updated_at_epoch_ms: i64,
    now_epoch_ms: i64,
    use_calendar_after_days: Option<u64>,
) -> RelativeTimeBucket {
    if updated_at_epoch_ms >= now_epoch_ms {
        return RelativeTimeBucket::JustNow;
    }

    let elapsed_secs = now_epoch_ms.abs_diff(updated_at_epoch_ms) / 1_000;
    if elapsed_secs < 60 {
        return RelativeTimeBucket::JustNow;
    }
    let mins = elapsed_secs / 60;
    if mins < 60 {
        return RelativeTimeBucket::Minutes(mins);
    }
    let hours = mins / 60;
    if hours < 24 {
        return RelativeTimeBucket::Hours(hours);
    }
    let days = hours / 24;
    if let Some(threshold_days) = use_calendar_after_days
        && days >= threshold_days
        && let Some(dt) = DateTime::<Utc>::from_timestamp_millis(updated_at_epoch_ms)
    {
        return RelativeTimeBucket::CalendarDate {
            year: dt.year(),
            month: dt.month(),
            day: dt.day(),
        };
    }
    if days < 14 {
        return RelativeTimeBucket::Days(days);
    }
    let weeks = days / 7;
    if weeks < 8 {
        return RelativeTimeBucket::Weeks(weeks);
    }
    let months = (days / 30).max(1);
    if months < 12 {
        return RelativeTimeBucket::Months(months);
    }
    let years = (days / 365).max(1);
    RelativeTimeBucket::Years(years)
}

/// Calendar bucket for a `GroupBy::Date` section header relative to the caller's local calendar date.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DateGroupBucket {
    Today,
    Yesterday,
    SameYear { month: u32, day: u32 },
    OtherYear { year: i32, month: u32, day: u32 },
}

/// Classify a `YYYY-MM-DD` group header date against the caller's local `YYYY-MM-DD` today string.
///
/// Returns `None` if either string fails strict `YYYY-MM-DD` calendar date parsing.
pub fn classify_date_group(iso_date: &str, local_today_iso: &str) -> Option<DateGroupBucket> {
    let date = NaiveDate::parse_from_str(iso_date.trim(), "%Y-%m-%d").ok()?;
    let today = NaiveDate::parse_from_str(local_today_iso.trim(), "%Y-%m-%d").ok()?;

    if date == today {
        return Some(DateGroupBucket::Today);
    }
    if today.pred_opt() == Some(date) {
        return Some(DateGroupBucket::Yesterday);
    }
    if date.year() == today.year() {
        Some(DateGroupBucket::SameYear {
            month: date.month(),
            day: date.day(),
        })
    } else {
        Some(DateGroupBucket::OtherYear {
            year: date.year(),
            month: date.month(),
            day: date.day(),
        })
    }
}

/// Platform- and theme-independent semantic color tone shared across all native frontends.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SemanticTone {
    Neutral,
    Accent,
    Positive,
    Warning,
    Critical,
    Merged,
}

impl SemanticTone {
    /// Canonical `snake_case` wire identifier matching Serde serialization.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Neutral => "neutral",
            Self::Accent => "accent",
            Self::Positive => "positive",
            Self::Warning => "warning",
            Self::Critical => "critical",
            Self::Merged => "merged",
        }
    }
}

impl fmt::Display for SemanticTone {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Map a `(SubjectState, SubjectType)` pair to its canonical [`SemanticTone`].
pub const fn semantic_tone_for_subject_state(
    state: SubjectState,
    subject_type: SubjectType,
) -> SemanticTone {
    match state {
        SubjectState::Open | SubjectState::Reopened => match subject_type {
            SubjectType::Alert => SemanticTone::Critical,
            SubjectType::RepositoryVulnerabilityAlert
            | SubjectType::RepositoryDependabotAlertsThread
            | SubjectType::RepositoryAdvisory => SemanticTone::Warning,
            SubjectType::Discussion
            | SubjectType::Task
            | SubjectType::ProjectUpdate
            | SubjectType::Topic
            | SubjectType::Release
            | SubjectType::RepositoryInvitation
            | SubjectType::AgentSessionThread => SemanticTone::Accent,
            _ => SemanticTone::Positive,
        },
        SubjectState::Merged => SemanticTone::Merged,
        SubjectState::Completed | SubjectState::Resolved => match subject_type {
            SubjectType::Alert
            | SubjectType::RepositoryVulnerabilityAlert
            | SubjectType::RepositoryDependabotAlertsThread
            | SubjectType::RepositoryAdvisory => SemanticTone::Positive,
            _ => SemanticTone::Merged,
        },
        SubjectState::Answered | SubjectState::Success => SemanticTone::Positive,
        SubjectState::Closed => match subject_type {
            SubjectType::Alert
            | SubjectType::RepositoryVulnerabilityAlert
            | SubjectType::RepositoryDependabotAlertsThread
            | SubjectType::RepositoryAdvisory => SemanticTone::Positive,
            _ => SemanticTone::Critical,
        },
        SubjectState::Failure | SubjectState::TimedOut | SubjectState::ActionRequired => {
            SemanticTone::Critical
        }
        SubjectState::MergeQueue
        | SubjectState::InProgress
        | SubjectState::Pending
        | SubjectState::Queued
        | SubjectState::Requested
        | SubjectState::Waiting => SemanticTone::Warning,
        SubjectState::Draft
        | SubjectState::Duplicate
        | SubjectState::NotPlanned
        | SubjectState::Outdated
        | SubjectState::Cancelled
        | SubjectState::Skipped
        | SubjectState::Stale => SemanticTone::Neutral,
    }
}

/// Map a normalized [`Urgency`] tier to its canonical [`SemanticTone`].
pub const fn semantic_tone_for_urgency(urgency: Urgency) -> SemanticTone {
    match urgency {
        Urgency::Urgent => SemanticTone::Critical,
        Urgency::High => SemanticTone::Warning,
        Urgency::Normal | Urgency::Low => SemanticTone::Neutral,
    }
}

/// Map a CI [`CheckStatus`] to its canonical [`SemanticTone`].
pub const fn semantic_tone_for_check_status(status: CheckStatus) -> SemanticTone {
    match status {
        CheckStatus::Success => SemanticTone::Positive,
        CheckStatus::Failure => SemanticTone::Critical,
        CheckStatus::Pending => SemanticTone::Warning,
    }
}

/// Map a PR [`ReviewDecision`] to its canonical [`SemanticTone`].
pub const fn semantic_tone_for_review_decision(decision: ReviewDecision) -> SemanticTone {
    match decision {
        ReviewDecision::Approved => SemanticTone::Positive,
        ReviewDecision::ChangesRequested => SemanticTone::Critical,
        ReviewDecision::ReviewRequired => SemanticTone::Warning,
    }
}

/// Parse a user-entered whitespace- and/or comma-separated list of search filter tokens.
///
/// Quote-aware: preserves spaces and commas inside double-quoted values (both
/// `repo:"Release notes, v2"` and `"org:foo bar"`), validates every piece via
/// [`SearchToken::parse`], rejects unterminated quotes, and deduplicates
/// case-insensitively while preserving first-seen order.
pub fn parse_filter_token_list(input: &str) -> Result<Vec<SearchToken>, String> {
    let mut raw_tokens: Vec<&str> = Vec::new();
    let mut in_quotes = false;
    let mut token_start: Option<usize> = None;

    for (idx, ch) in input.char_indices() {
        if ch == '"' {
            if token_start.is_none() {
                token_start = Some(idx);
            }
            in_quotes = !in_quotes;
        } else if !in_quotes && (ch.is_whitespace() || ch == ',') {
            if let Some(start) = token_start.take() {
                raw_tokens.push(&input[start..idx]);
            }
        } else if token_start.is_none() {
            token_start = Some(idx);
        }
    }
    if in_quotes {
        return Err("unterminated quote in filter token list".to_string());
    }
    if let Some(start) = token_start {
        raw_tokens.push(&input[start..]);
    }

    let mut tokens = Vec::with_capacity(raw_tokens.len());
    let mut seen: HashSet<(SearchQualifier, String)> = HashSet::with_capacity(raw_tokens.len());

    for raw in raw_tokens {
        let tok = parse_possibly_outer_quoted_token(raw)?;
        let key = (tok.qualifier(), tok.value().to_ascii_lowercase());
        if seen.insert(key) {
            tokens.push(tok);
        }
    }

    Ok(tokens)
}

fn parse_possibly_outer_quoted_token(raw: &str) -> Result<SearchToken, String> {
    let trimmed = raw.trim();
    if trimmed.len() >= 2 && trimmed.starts_with('"') && trimmed.ends_with('"') {
        let inner = trimmed[1..trimmed.len() - 1].trim();
        if let Some((qual, rest)) = inner.split_once(':') {
            let rest_trimmed = rest.trim();
            if rest_trimmed.chars().any(char::is_whitespace)
                && !(rest_trimmed.starts_with('"') && rest_trimmed.ends_with('"'))
            {
                return SearchToken::parse(&format!("{qual}:\"{rest_trimmed}\""));
            }
        }
        return SearchToken::parse(inner);
    }
    SearchToken::parse(trimmed)
}

/// Returns `true` when `label` represents a network host literal (`localhost`, IPv4, IPv6,
/// bracketed IPv6, or any of them with a valid `:port`) rather than a human or org name.
pub fn is_network_host_label(label: &str) -> bool {
    let trimmed = label.trim();
    if trimmed.is_empty() {
        return false;
    }
    if trimmed.eq_ignore_ascii_case("localhost") {
        return true;
    }
    if let Some((host, port)) = trimmed.split_once(':')
        && host.eq_ignore_ascii_case("localhost")
    {
        return port.parse::<u16>().is_ok();
    }
    if trimmed.parse::<IpAddr>().is_ok() || trimmed.parse::<SocketAddr>().is_ok() {
        return true;
    }
    if let Some(rest) = trimmed.strip_prefix('[') {
        let Some((inside, after)) = rest.split_once(']') else {
            return false;
        };
        let valid_after = after.is_empty()
            || after
                .strip_prefix(':')
                .is_some_and(|p| p.parse::<u16>().is_ok());
        return valid_after && parse_ipv6_with_optional_zone(inside);
    }
    if trimmed.contains('%') {
        return parse_ipv6_with_optional_zone(trimmed);
    }
    false
}

fn parse_ipv6_with_optional_zone(raw: &str) -> bool {
    if raw.parse::<Ipv6Addr>().is_ok() {
        return true;
    }
    if let Some((addr, zone)) = raw.split_once('%')
        && !zone.is_empty()
        && zone
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
    {
        return addr.parse::<Ipv6Addr>().is_ok();
    }
    false
}

/// Deterministic avatar palette index derived from `seed` via canonical 64-bit DJB2 hashing.
///
/// Returns `0` safely when `palette_len == 0`.
pub const fn avatar_palette_index(seed: &str, palette_len: usize) -> usize {
    if palette_len == 0 {
        return 0;
    }
    let bytes = seed.as_bytes();
    let mut hash: u64 = 5381;
    let mut i = 0;
    while i < bytes.len() {
        hash = hash
            .wrapping_shl(5)
            .wrapping_add(hash)
            .wrapping_add(bytes[i] as u64);
        i += 1;
    }
    (hash % (palette_len as u64)) as usize
}

const WCAG_AA_NORMAL_TEXT_RATIO: f64 = 4.5;
const DARK_SURFACE_RGB: (u8, u8, u8) = (0x1e, 0x1e, 0x1e);
const LIGHT_SURFACE_RGB: (u8, u8, u8) = (0xff, 0xff, 0xff);

fn linearize_srgb_channel(channel: u8) -> f64 {
    let s = f64::from(channel) / 255.0;
    if s <= 0.04045 {
        s / 12.92
    } else {
        ((s + 0.055) / 1.055).powf(2.4)
    }
}

fn relative_luminance((r, g, b): (u8, u8, u8)) -> f64 {
    0.2126 * linearize_srgb_channel(r)
        + 0.7152 * linearize_srgb_channel(g)
        + 0.0722 * linearize_srgb_channel(b)
}

/// Compute the WCAG 2.1 contrast ratio between two 8-bit sRGB colors (range `1.0..=21.0`).
pub fn wcag_contrast_ratio(fg: (u8, u8, u8), bg: (u8, u8, u8)) -> f64 {
    let l1 = relative_luminance(fg);
    let l2 = relative_luminance(bg);
    let (lighter, darker) = if l1 >= l2 { (l1, l2) } else { (l2, l1) };
    (lighter + 0.05) / (darker + 0.05)
}

/// Parse a 6-character RGB hex string (with or without leading `#`) and adjust its HSL
/// lightness minimally when needed so it achieves at least `4.5:1` WCAG AA contrast against
/// the target surface (`#1e1e1e` in dark mode, `#ffffff` in light mode).
///
/// Returns `None` if `hex` is not a valid 6-character RGB hex color.
pub fn wcag_adjusted_label_rgb(hex: &str, is_dark: bool) -> Option<(u8, u8, u8)> {
    let rgb = parse_hex_rgb(hex)?;
    let surface = if is_dark {
        DARK_SURFACE_RGB
    } else {
        LIGHT_SURFACE_RGB
    };
    if wcag_contrast_ratio(rgb, surface) >= WCAG_AA_NORMAL_TEXT_RATIO {
        return Some(rgb);
    }

    let (hue, sat, lightness) = rgb_to_hsl(rgb);
    if is_dark {
        let mut lo = lightness;
        let mut hi = 1.0_f64;
        for _ in 0..24 {
            let mid = f64::midpoint(lo, hi);
            let cand = hsl_to_rgb(hue, sat, mid);
            if wcag_contrast_ratio(cand, surface) >= WCAG_AA_NORMAL_TEXT_RATIO {
                hi = mid;
            } else {
                lo = mid;
            }
        }
        Some(hsl_to_rgb(hue, sat, hi))
    } else {
        let mut lo = 0.0_f64;
        let mut hi = lightness;
        for _ in 0..24 {
            let mid = f64::midpoint(lo, hi);
            let cand = hsl_to_rgb(hue, sat, mid);
            if wcag_contrast_ratio(cand, surface) >= WCAG_AA_NORMAL_TEXT_RATIO {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        Some(hsl_to_rgb(hue, sat, lo))
    }
}

fn parse_hex_rgb(hex: &str) -> Option<(u8, u8, u8)> {
    let trimmed = hex.trim();
    let raw = trimmed.strip_prefix('#').unwrap_or(trimmed);
    if raw.len() != 6 || !raw.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let red = u8::from_str_radix(&raw[0..2], 16).ok()?;
    let green = u8::from_str_radix(&raw[2..4], 16).ok()?;
    let blue = u8::from_str_radix(&raw[4..6], 16).ok()?;
    Some((red, green, blue))
}

fn rgb_to_hsl((red, green, blue): (u8, u8, u8)) -> (f64, f64, f64) {
    let rf = f64::from(red) / 255.0;
    let gf = f64::from(green) / 255.0;
    let bf = f64::from(blue) / 255.0;

    let max = rf.max(gf).max(bf);
    let min = rf.min(gf).min(bf);
    let delta = max - min;
    let lightness = f64::midpoint(max, min);

    if delta == 0.0 {
        return (0.0, 0.0, lightness);
    }

    let denom = 1.0 - (2.0 * lightness - 1.0).abs();
    let sat = if denom > 0.0 {
        (delta / denom).clamp(0.0, 1.0)
    } else {
        0.0
    };

    let mut hue = if (max - rf).abs() < f64::EPSILON {
        ((gf - bf) / delta) % 6.0
    } else if (max - gf).abs() < f64::EPSILON {
        (bf - rf) / delta + 2.0
    } else {
        (rf - gf) / delta + 4.0
    };
    hue *= 60.0;
    if hue < 0.0 {
        hue += 360.0;
    }
    (hue, sat, lightness.clamp(0.0, 1.0))
}

fn hsl_to_rgb(hue: f64, sat: f64, lightness: f64) -> (u8, u8, u8) {
    let sat = sat.clamp(0.0, 1.0);
    let lightness = lightness.clamp(0.0, 1.0);
    let chroma = (1.0 - (2.0 * lightness - 1.0).abs()) * sat;
    let sector = hue.rem_euclid(360.0) / 60.0;
    let second = chroma * (1.0 - (sector % 2.0 - 1.0).abs());

    let (r1, g1, b1) = if sector < 1.0 {
        (chroma, second, 0.0)
    } else if sector < 2.0 {
        (second, chroma, 0.0)
    } else if sector < 3.0 {
        (0.0, chroma, second)
    } else if sector < 4.0 {
        (0.0, second, chroma)
    } else if sector < 5.0 {
        (second, 0.0, chroma)
    } else {
        (chroma, 0.0, second)
    };

    let offset = lightness - chroma * 0.5;
    let to_u8 = |val: f64| ((val + offset).clamp(0.0, 1.0) * 255.0).round() as u8;
    (to_u8(r1), to_u8(g1), to_u8(b1))
}

#[cfg(test)]
mod tests {
    use chrono::TimeZone;
    use proptest::prelude::*;
    use url::Url;

    use super::*;
    use crate::account::AccountId;
    use crate::forge::{ForgeKind, PlatformKind, compute_capabilities};
    use crate::notification::{
        ContainerKind, NotificationReason, Repository, RepositoryOwner, Subject, UserType,
    };

    fn mk_notif(account: &str, id: &str, forge: ForgeKind, unread: bool) -> Notification {
        Notification {
            id: id.to_string(),
            account_id: AccountId::from_raw(account),
            forge,
            unread,
            updated_at: Utc::now(),
            reason: NotificationReason::Mention,
            subject: Subject::base(format!("Item {id}"), SubjectType::Issue, None, None),
            repository: Repository {
                name: "repo".to_string(),
                full_name: "org/repo".to_string(),
                html_url: Url::parse("https://example.com/org/repo").expect("url"),
                owner: RepositoryOwner {
                    login: "org".to_string(),
                    avatar_url: None,
                    user_type: UserType::Organization,
                },
                kind: ContainerKind::Repository,
            },
            order: 0,
            forge_metadata: None,
        }
    }

    #[test]
    fn action_eligibility_enforces_done_semantics_and_local_read_only() {
        let github_caps =
            compute_capabilities(&ForgeKind::GitHub, &PlatformKind::GitHubCloud, None);
        let gitlab_caps =
            compute_capabilities(&ForgeKind::GitLab, &PlatformKind::GitLabCloud, None);
        let gotify_caps = compute_capabilities(&ForgeKind::Gotify, &PlatformKind::Gotify, None);
        let sentry_caps =
            compute_capabilities(&ForgeKind::Sentry, &PlatformKind::SentryCloud, None);

        // GitHub unread & read: both allow ArchiveInbox done + unsubscribe
        let github_read = mk_notif("gh:1", "1", ForgeKind::GitHub, false);
        let github_elig = ActionEligibility::for_notification(&github_read, &github_caps);
        assert!(!github_elig.can_mark_read);
        assert!(github_elig.can_mark_done);
        assert!(!github_elig.is_destructive_done);
        assert!(github_elig.is_safe_for_auto_done);
        assert_eq!(github_elig.done_semantics, DoneSemantics::ArchiveInbox);
        assert!(!github_elig.can_resolve);
        assert!(github_elig.can_unsubscribe);

        // Local-read-only notification disables mark_as_done even if account capabilities support it
        let local_only_item = github_read.clone().with_local_read_only(true);
        let local_only_elig = ActionEligibility::for_notification(&local_only_item, &github_caps);
        assert!(!local_only_elig.can_mark_done);

        // GitLab has DoneSemantics::None -> cannot mark done
        let gitlab_unread = mk_notif("gl:1", "2", ForgeKind::GitLab, true);
        let gitlab_elig = ActionEligibility::for_notification(&gitlab_unread, &gitlab_caps);
        assert!(gitlab_elig.can_mark_read);
        assert!(!gitlab_elig.can_mark_done);

        // Gotify read item is still eligible for destructive remote delete
        let gotify_read = mk_notif("gotify:1", "3", ForgeKind::Gotify, false);
        let gotify_elig = ActionEligibility::for_notification(&gotify_read, &gotify_caps);
        assert!(!gotify_elig.can_mark_read);
        assert!(gotify_elig.can_mark_done);
        assert!(gotify_elig.is_destructive_done);
        assert!(!gotify_elig.is_safe_for_auto_done);
        assert_eq!(gotify_elig.done_semantics, DoneSemantics::DeleteRemote);

        // Sentry supports remote resolve + local dismiss
        let sentry_unread = mk_notif("sentry:1", "4", ForgeKind::Sentry, true);
        let sentry_elig = ActionEligibility::for_notification(&sentry_unread, &sentry_caps);
        assert!(sentry_elig.can_resolve);
        assert!(sentry_elig.can_mark_done);
        assert_eq!(sentry_elig.done_semantics, DoneSemantics::LocalDismiss);
    }

    #[test]
    fn batch_done_summary_classifies_empty_pure_and_mixed_selections() {
        let github_caps =
            compute_capabilities(&ForgeKind::GitHub, &PlatformKind::GitHubCloud, None);
        let gitlab_caps =
            compute_capabilities(&ForgeKind::GitLab, &PlatformKind::GitLabCloud, None);
        let sentry_caps =
            compute_capabilities(&ForgeKind::Sentry, &PlatformKind::SentryCloud, None);
        let gotify_caps = compute_capabilities(&ForgeKind::Gotify, &PlatformKind::Gotify, None);

        let github_item = mk_notif("gh:1", "1", ForgeKind::GitHub, true);
        let gitlab_item = mk_notif("gl:1", "2", ForgeKind::GitLab, true);
        let sentry_item = mk_notif("sentry:1", "3", ForgeKind::Sentry, true);
        let gotify_acct1_first = mk_notif("gotify:1", "4", ForgeKind::Gotify, true);
        let gotify_acct1_second = mk_notif("gotify:1", "5", ForgeKind::Gotify, false);
        let gotify_acct2_item = mk_notif("gotify:2", "6", ForgeKind::Gotify, true);

        // Ineligible only (GitLab)
        let empty = classify_batch_done([(&gitlab_item, &gitlab_caps)]);
        assert_eq!(empty.eligible_count, 0);
        assert_eq!(empty.dominant_semantics, DoneSemantics::None);
        assert!(!empty.requires_confirmation);
        assert!(!empty.is_mixed_destructive);

        // Pure LocalDismiss
        let dismiss_only = classify_batch_done([(&sentry_item, &sentry_caps)]);
        assert_eq!(dismiss_only.eligible_count, 1);
        assert_eq!(dismiss_only.safe_count, 1);
        assert_eq!(dismiss_only.destructive_count, 0);
        assert_eq!(dismiss_only.dominant_semantics, DoneSemantics::LocalDismiss);
        assert!(!dismiss_only.requires_confirmation);

        // Pure destructive across 2 distinct accounts (3 items)
        let pure_destructive = classify_batch_done([
            (&gotify_acct1_first, &gotify_caps),
            (&gotify_acct1_second, &gotify_caps),
            (&gotify_acct2_item, &gotify_caps),
        ]);
        assert_eq!(pure_destructive.eligible_count, 3);
        assert_eq!(pure_destructive.destructive_count, 3);
        assert_eq!(pure_destructive.safe_count, 0);
        assert_eq!(pure_destructive.distinct_destructive_accounts, 2);
        assert_eq!(
            pure_destructive.dominant_semantics,
            DoneSemantics::DeleteRemote
        );
        assert!(!pure_destructive.is_mixed_destructive);
        assert!(pure_destructive.requires_confirmation);

        // Mixed destructive + safe + ineligible
        let mixed = classify_batch_done([
            (&github_item, &github_caps),
            (&gitlab_item, &gitlab_caps),
            (&sentry_item, &sentry_caps),
            (&gotify_acct1_first, &gotify_caps),
            (&gotify_acct2_item, &gotify_caps),
        ]);
        assert_eq!(mixed.eligible_count, 4);
        assert_eq!(mixed.safe_count, 2);
        assert_eq!(mixed.destructive_count, 2);
        assert_eq!(mixed.distinct_destructive_accounts, 2);
        assert_eq!(mixed.dominant_semantics, DoneSemantics::ArchiveInbox);
        assert!(mixed.is_mixed_destructive);
        assert!(mixed.requires_confirmation);
    }

    #[test]
    fn classify_relative_time_handles_thresholds_calendar_cutoff_future_skew_and_extremes() {
        let now = Utc
            .with_ymd_and_hms(2026, 6, 20, 12, 0, 0)
            .single()
            .expect("now")
            .timestamp_millis();
        let sec = 1_000_i64;
        let min = 60 * sec;
        let hour = 60 * min;
        let day = 24 * hour;

        // Future skew & sub-minute -> JustNow
        assert_eq!(
            classify_relative_time(now + 5_000, now, None),
            RelativeTimeBucket::JustNow
        );
        assert_eq!(
            classify_relative_time(now, now, None),
            RelativeTimeBucket::JustNow
        );
        assert_eq!(
            classify_relative_time(now - 59 * sec, now, None),
            RelativeTimeBucket::JustNow
        );

        // Minutes, hours, days, weeks, months, years
        assert_eq!(
            classify_relative_time(now - 60 * sec, now, None),
            RelativeTimeBucket::Minutes(1)
        );
        assert_eq!(
            classify_relative_time(now - 59 * min, now, None),
            RelativeTimeBucket::Minutes(59)
        );
        assert_eq!(
            classify_relative_time(now - hour, now, None),
            RelativeTimeBucket::Hours(1)
        );
        assert_eq!(
            classify_relative_time(now - 13 * day, now, Some(14)),
            RelativeTimeBucket::Days(13)
        );
        assert_eq!(
            classify_relative_time(now - 14 * day, now, None),
            RelativeTimeBucket::Weeks(2)
        );
        assert_eq!(
            classify_relative_time(now - 60 * day, now, None),
            RelativeTimeBucket::Months(2)
        );
        assert_eq!(
            classify_relative_time(now - 400 * day, now, None),
            RelativeTimeBucket::Years(1)
        );

        // Calendar cutoff at 14 days
        assert_eq!(
            classify_relative_time(now - 14 * day, now, Some(14)),
            RelativeTimeBucket::CalendarDate {
                year: 2026,
                month: 6,
                day: 6,
            }
        );

        // Overflow safety at i64 extremes
        assert!(matches!(
            classify_relative_time(i64::MIN, i64::MAX, None),
            RelativeTimeBucket::Years(_)
        ));
        assert_eq!(
            classify_relative_time(i64::MAX, i64::MIN, Some(14)),
            RelativeTimeBucket::JustNow
        );
    }

    #[test]
    fn classify_date_group_handles_today_yesterday_year_boundaries_and_invalid_dates() {
        assert_eq!(
            classify_date_group("2026-06-20", "2026-06-20"),
            Some(DateGroupBucket::Today)
        );
        assert_eq!(
            classify_date_group("2026-06-19", "2026-06-20"),
            Some(DateGroupBucket::Yesterday)
        );
        assert_eq!(
            classify_date_group("2025-12-31", "2026-01-01"),
            Some(DateGroupBucket::Yesterday)
        );
        assert_eq!(
            classify_date_group("2026-05-04", "2026-06-20"),
            Some(DateGroupBucket::SameYear { month: 5, day: 4 })
        );
        assert_eq!(
            classify_date_group("2025-05-04", "2026-06-20"),
            Some(DateGroupBucket::OtherYear {
                year: 2025,
                month: 5,
                day: 4,
            })
        );
        assert_eq!(classify_date_group("2025-02-29", "2026-06-20"), None);
        assert_eq!(classify_date_group("not-a-date", "2026-06-20"), None);
    }

    #[test]
    fn semantic_tone_helpers_cover_core_subject_urgency_check_and_review_states() {
        assert_eq!(
            semantic_tone_for_subject_state(SubjectState::Open, SubjectType::PullRequest),
            SemanticTone::Positive
        );
        assert_eq!(
            semantic_tone_for_subject_state(SubjectState::Merged, SubjectType::PullRequest),
            SemanticTone::Merged
        );
        assert_eq!(
            semantic_tone_for_subject_state(SubjectState::Draft, SubjectType::PullRequest),
            SemanticTone::Neutral
        );
        assert_eq!(
            semantic_tone_for_subject_state(SubjectState::Open, SubjectType::Alert),
            SemanticTone::Critical
        );
        assert_eq!(
            semantic_tone_for_subject_state(SubjectState::Resolved, SubjectType::Alert),
            SemanticTone::Positive
        );
        assert_eq!(
            semantic_tone_for_subject_state(SubjectState::Completed, SubjectType::Issue),
            SemanticTone::Merged
        );
        assert_eq!(
            semantic_tone_for_subject_state(SubjectState::Failure, SubjectType::WorkflowRun),
            SemanticTone::Critical
        );
        assert_eq!(
            semantic_tone_for_subject_state(SubjectState::InProgress, SubjectType::WorkflowRun),
            SemanticTone::Warning
        );

        assert_eq!(
            semantic_tone_for_urgency(Urgency::Urgent),
            SemanticTone::Critical
        );
        assert_eq!(
            semantic_tone_for_urgency(Urgency::High),
            SemanticTone::Warning
        );
        assert_eq!(
            semantic_tone_for_urgency(Urgency::Normal),
            SemanticTone::Neutral
        );
        assert_eq!(
            semantic_tone_for_urgency(Urgency::Low),
            SemanticTone::Neutral
        );

        assert_eq!(
            semantic_tone_for_check_status(CheckStatus::Success),
            SemanticTone::Positive
        );
        assert_eq!(
            semantic_tone_for_check_status(CheckStatus::Failure),
            SemanticTone::Critical
        );
        assert_eq!(
            semantic_tone_for_check_status(CheckStatus::Pending),
            SemanticTone::Warning
        );

        assert_eq!(
            semantic_tone_for_review_decision(ReviewDecision::Approved),
            SemanticTone::Positive
        );
        assert_eq!(
            semantic_tone_for_review_decision(ReviewDecision::ChangesRequested),
            SemanticTone::Critical
        );
        assert_eq!(
            semantic_tone_for_review_decision(ReviewDecision::ReviewRequired),
            SemanticTone::Warning
        );
    }

    #[test]
    fn parse_filter_token_list_handles_quotes_commas_dedup_and_errors() {
        assert_eq!(parse_filter_token_list("   , , ").expect("empty"), vec![]);

        let parsed = parse_filter_token_list(
            r#"org:acme, repo:"Release notes, v2" "org:foo bar" ORG:ACME, title:fix"#,
        )
        .expect("valid list");
        assert_eq!(parsed.len(), 4);
        assert_eq!(parsed[0].canonical(), "org:acme");
        assert_eq!(parsed[1].canonical(), r#"repo:"Release notes, v2""#);
        assert_eq!(parsed[2].canonical(), r#"org:"foo bar""#);
        assert_eq!(parsed[3].canonical(), "title:fix");

        assert!(parse_filter_token_list(r#"repo:"unclosed"#).is_err());
        assert!(parse_filter_token_list("unknown:value").is_err());
        assert!(parse_filter_token_list("org:").is_err());
    }

    #[test]
    fn is_network_host_label_detects_localhost_ipv4_ipv6_and_ports_cleanly() {
        for host in [
            "localhost",
            "LOCALHOST",
            "localhost:8080",
            "127.0.0.1",
            "127.0.0.1:3000",
            "192.168.1.42:8443",
            "::1",
            "[::1]",
            "[::1]:8080",
            "fe80::1",
            "[fe80::1]",
            "[fe80::1]:9000",
            "fe80::1%en0",
            "[fe80::1%en0]:8080",
        ] {
            assert!(is_network_host_label(host), "expected host: {host}");
        }

        for non_host in [
            "",
            "   ",
            "octocat",
            "github.com",
            "localhost.localdomain",
            "localhost:notaport",
            "localhost:99999",
            "999.0.0.1",
            "127.0.0.1:abc",
            "[not-an-ip]",
            "org/repo",
        ] {
            assert!(
                !is_network_host_label(non_host),
                "expected non-host: {non_host}"
            );
        }
    }

    #[test]
    fn avatar_palette_index_is_deterministic_and_zero_safe() {
        assert_eq!(avatar_palette_index("octocat", 0), 0);
        let idx = avatar_palette_index("octocat", 8);
        assert!(idx < 8);
        assert_eq!(idx, avatar_palette_index("octocat", 8));
        // Matches canonical DJB2(5381) for "a": ((5381 << 5) + 5381 + 97) = 177670; 177670 % 8 = 6
        assert_eq!(avatar_palette_index("a", 8), 6);
    }

    #[test]
    fn wcag_contrast_and_label_adjustment_meet_aa_contrast_across_themes() {
        let bw = wcag_contrast_ratio((0, 0, 0), (255, 255, 255));
        assert!((bw - 21.0).abs() < 1e-6);
        assert!((wcag_contrast_ratio((42, 42, 42), (42, 42, 42)) - 1.0).abs() < 1e-6);

        assert_eq!(wcag_adjusted_label_rgb("", true), None);
        assert_eq!(wcag_adjusted_label_rgb("#fff", true), None);
        assert_eq!(wcag_adjusted_label_rgb("zzzzzz", false), None);

        // Already-accessible labels remain unchanged
        assert_eq!(
            wcag_adjusted_label_rgb("#ffffff", true),
            Some((255, 255, 255))
        );
        assert_eq!(wcag_adjusted_label_rgb("000000", false), Some((0, 0, 0)));

        // Challenging dark-on-dark and light-on-light labels must reach >= 4.5:1
        for hex in [
            "#000000", "#1e1e1e", "#0e8a16", "#0052cc", "#5319e7", "#d93f0b", "#fbca04", "#ffffff",
            "#e4e669", "#c5def5", "#f9d0c4", "#bfdadc",
        ] {
            let dark_rgb = wcag_adjusted_label_rgb(hex, true).expect("valid dark rgb");
            assert!(
                wcag_contrast_ratio(dark_rgb, DARK_SURFACE_RGB) >= WCAG_AA_NORMAL_TEXT_RATIO,
                "dark contrast failed for {hex} -> {dark_rgb:?}"
            );

            let light_rgb = wcag_adjusted_label_rgb(hex, false).expect("valid light rgb");
            assert!(
                wcag_contrast_ratio(light_rgb, LIGHT_SURFACE_RGB) >= WCAG_AA_NORMAL_TEXT_RATIO,
                "light contrast failed for {hex} -> {light_rgb:?}"
            );
        }
    }

    proptest! {
        #[test]
        fn wcag_adjusted_label_rgb_always_achieves_aa_for_any_24bit_color(
            r in any::<u8>(),
            g in any::<u8>(),
            b in any::<u8>(),
            is_dark in any::<bool>(),
        ) {
            let hex = format!("#{r:02x}{g:02x}{b:02x}");
            let adjusted = wcag_adjusted_label_rgb(&hex, is_dark).expect("valid 6-char hex");
            let surface = if is_dark { DARK_SURFACE_RGB } else { LIGHT_SURFACE_RGB };
            let ratio = wcag_contrast_ratio(adjusted, surface);
            prop_assert!(
                ratio >= WCAG_AA_NORMAL_TEXT_RATIO,
                "hex={hex} is_dark={is_dark} adjusted={adjusted:?} ratio={ratio}"
            );
        }
    }
}
