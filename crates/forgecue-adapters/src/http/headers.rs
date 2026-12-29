//! HTTP header construction, Basic Auth encoding, rate-limit/poll header parsing, and Link pagination.

use std::time::Duration;

use chrono::{DateTime, Utc};
use forgecue_models::CoreError;
use reqwest::header::{AUTHORIZATION, HeaderMap, HeaderName, HeaderValue, RETRY_AFTER};
use url::Url;

pub(super) const MAX_RETRY_AFTER_SECS: u64 = 3600;

/// Encode RFC 7617 HTTP Basic Auth value (`Basic <base64(user:pass)>`) after validating
/// there are no colons or control characters in `username` and no control characters in `secret`.
pub fn build_basic_auth_header_value(
    username: &str,
    secret: &str,
    label: &str,
) -> Result<String, CoreError> {
    use base64::Engine as _;

    let u = username.trim();
    let s = secret.trim();
    if u.is_empty() || u.contains(':') || u.chars().any(char::is_control) {
        return Err(CoreError::validation(format!(
            "{label} requires a valid username without ':' or control characters"
        )));
    }
    if s.is_empty() || s.chars().any(char::is_control) {
        return Err(CoreError::validation(format!(
            "{label} password/token must be non-empty without control characters"
        )));
    }
    let encoded = base64::engine::general_purpose::STANDARD.encode(format!("{u}:{s}"));
    Ok(format!("Basic {encoded}"))
}

/// Parse an RFC 3339 timestamp deterministically (falls back to UNIX epoch rather than `Utc::now()`
/// so malformed timestamps never bust enrichment caches on every poll).
pub fn parse_rfc3339_or_epoch(raw: &str) -> DateTime<Utc> {
    DateTime::parse_from_rfc3339(raw)
        .map_or(DateTime::<Utc>::UNIX_EPOCH, |dt| dt.with_timezone(&Utc))
}

/// Parse `Retry-After` header (delta seconds or HTTP date), capped at `MAX_RETRY_AFTER_SECS`.
pub fn parse_retry_after(headers: &HeaderMap) -> Option<Duration> {
    let raw = headers.get(RETRY_AFTER)?.to_str().ok()?.trim();
    if let Ok(secs) = raw.parse::<u64>() {
        return Some(Duration::from_secs(secs.min(MAX_RETRY_AFTER_SECS)));
    }
    if let Ok(dt) = DateTime::parse_from_rfc2822(raw) {
        let now = Utc::now();
        let diff = dt.with_timezone(&Utc) - now;
        if diff.num_seconds() > 0 {
            return Some(Duration::from_secs(
                (diff.num_seconds() as u64).min(MAX_RETRY_AFTER_SECS),
            ));
        }
    }
    None
}

/// Parse `X-RateLimit-Reset` or `RateLimit-Reset` (GitLab) UNIX epoch timestamp header.
pub fn parse_rate_limit_reset(headers: &HeaderMap) -> Option<DateTime<Utc>> {
    let raw = headers
        .get("x-ratelimit-reset")
        .or_else(|| headers.get("ratelimit-reset"))?
        .to_str()
        .ok()?
        .trim();
    let epoch = raw.parse::<i64>().ok()?;
    DateTime::from_timestamp(epoch, 0)
}

/// Parse `X-RateLimit-Reset` / `RateLimit-Reset` ONLY when remaining quota is explicitly `0`.
///
/// GitHub emits `X-RateLimit-Reset` on every healthy `200 OK` / `304 Not Modified`
/// response even when thousands of requests remain; treating that header as an active
/// rate-limit block would stall automatic polling for up to an hour after every sync.
pub fn parse_exhausted_rate_limit_reset(headers: &HeaderMap) -> Option<DateTime<Utc>> {
    let remaining = headers
        .get("x-ratelimit-remaining")
        .or_else(|| headers.get("ratelimit-remaining"))?
        .to_str()
        .ok()?
        .trim()
        .parse::<u64>()
        .ok()?;
    (remaining == 0)
        .then(|| parse_rate_limit_reset(headers))
        .flatten()
}

/// Parse `X-Poll-Interval` header in seconds (positive integers only).
pub fn parse_poll_interval_secs(headers: &HeaderMap) -> Option<u64> {
    let raw = headers.get("x-poll-interval")?.to_str().ok()?.trim();
    let secs = raw.parse::<u64>().ok()?;
    (secs > 0).then_some(secs)
}

/// Parse RFC 8288 `Link` header `rel="next"` URL (handles commas inside `<...>` URLs,
/// case-insensitive `rel`, multi-token `rel="next prefetch"`, and relative URLs).
pub fn parse_next_link_header(headers: &HeaderMap) -> Option<Url> {
    parse_next_link_header_with_base(headers, None)
}

/// Parse RFC 8288 `Link` header `rel="next"` URL, resolving relative targets against `base`.
pub fn parse_next_link_header_with_base(headers: &HeaderMap, base: Option<&Url>) -> Option<Url> {
    let raw = headers.get("link")?.to_str().ok()?;
    let mut rest = raw;
    while let Some(lt) = rest.find('<') {
        let after_lt = &rest[lt + 1..];
        let gt = after_lt.find('>')?;
        let url_str = after_lt[..gt].trim();
        let tail = &after_lt[gt + 1..];

        // Parameters run until the next `<` (or end of header)
        let param_end = tail.find('<').unwrap_or(tail.len());
        let params = &tail[..param_end];
        let is_next = params.split(';').any(|p| {
            let p = p.trim();
            let Some((k, v)) = p.split_once('=') else {
                return false;
            };
            if !k.trim().eq_ignore_ascii_case("rel") {
                return false;
            }
            let unquoted = v.trim().trim_matches('"').trim_end_matches(',').trim();
            unquoted
                .split_whitespace()
                .any(|tok| tok.eq_ignore_ascii_case("next"))
        });

        if is_next {
            if let Ok(parsed) = Url::parse(url_str) {
                return Some(parsed);
            }
            if let Some(b) = base
                && let Ok(joined) = b.join(url_str)
            {
                return Some(joined);
            }
        }
        rest = &tail[param_end..];
    }
    None
}

/// Insert a non-sensitive HTTP header cleanly.
pub fn insert_header(
    headers: &mut HeaderMap,
    name: HeaderName,
    value: &str,
) -> Result<(), CoreError> {
    let hv = HeaderValue::from_str(value)
        .map_err(|_| CoreError::validation(format!("invalid characters in header '{name}'")))?;
    headers.insert(name, hv);
    Ok(())
}

/// Insert a sensitive credential header (marked `set_sensitive(true)` so tracing/debug redacts it).
pub fn insert_sensitive_header(
    headers: &mut HeaderMap,
    name: HeaderName,
    value: &str,
) -> Result<(), CoreError> {
    let mut hv = HeaderValue::from_str(value)
        .map_err(|_| CoreError::validation("invalid characters in authorization token"))?;
    hv.set_sensitive(true);
    headers.insert(name, hv);
    Ok(())
}

/// Insert an `Authorization` header marked sensitive.
pub fn insert_auth_header(headers: &mut HeaderMap, value: &str) -> Result<(), CoreError> {
    insert_sensitive_header(headers, AUTHORIZATION, value)
}
