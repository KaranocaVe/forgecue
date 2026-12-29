//! URL normalization, path-segment validation, and SSRF same-origin guards.

use std::fmt::Write as _;

use forgecue_models::CoreError;
pub use forgecue_models::has_http_scheme_ignore_ascii_case;
use url::Url;

/// Strictly validate an untrusted path segment (e.g., `notification_id`) before URL construction.
///
/// Prevents authenticated same-origin path traversal (`..`, `/`, `\`), query/fragment injection
/// (`?`, `#`), and percent-encoding smuggling (`%`).
pub fn validate_path_segment(segment: &str) -> Result<&str, CoreError> {
    let trimmed = segment.trim();
    let invalid = trimmed.is_empty()
        || trimmed == "."
        || trimmed == ".."
        || trimmed.len() > 256
        || trimmed.chars().any(|c| {
            c.is_whitespace() || c.is_control() || matches!(c, '/' | '\\' | '?' | '#' | '%' | '@')
        });
    if invalid {
        return Err(CoreError::validation(
            "invalid identifier path segment in forge API request",
        ));
    }
    Ok(trimmed)
}

/// Build an API endpoint URL by appending validated literal path segments to `base`
/// (immune to `Url::join` dot-segment traversal and `#`/`?` truncation).
pub fn append_path_segments(base: &Url, segments: &[&str]) -> Result<Url, CoreError> {
    let mut url = base.clone();
    {
        let mut path = url
            .path_segments_mut()
            .map_err(|()| CoreError::validation("base URL cannot be a base"))?;
        path.pop_if_empty();
        for &seg in segments {
            let clean = validate_path_segment(seg)?;
            path.push(clean);
        }
    }
    Ok(url)
}

/// Normalize an API base URL override so it always ends with `/` for safe relative joins.
pub fn normalize_base_url(mut url: Url) -> Url {
    if !url.path().ends_with('/') {
        let mut p = url.path().to_string();
        p.push('/');
        url.set_path(&p);
    }
    url
}

/// Parse an untrusted forge-returned web/avatar URL, enforcing `http`/`https`, non-empty host,
/// and no embedded userinfo credentials.
pub fn parse_safe_web_url(raw: &str) -> Option<Url> {
    let parsed = Url::parse(raw.trim()).ok()?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return None;
    }
    if parsed.host_str().is_none_or(str::is_empty) {
        return None;
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return None;
    }
    Some(parsed)
}

fn prepend_https_if_schemeless(trimmed: &str) -> String {
    if has_http_scheme_ignore_ascii_case(trimmed) {
        trimmed.to_string()
    } else {
        format!("https://{trimmed}")
    }
}

/// Normalize a self-hosted instance origin (`http(s)://host[:port]`) for self-hosted sources
/// (GitLab, Gitea/Forgejo, Bitbucket Data Center, Gerrit, Discourse, Sentry, Gotify, ntfy, or custom).
///
/// Rejects embedded credentials, subpaths, query strings, fragments, and port `:0`.
pub fn normalize_instance_origin(raw: &str, forge_label: &str) -> Result<String, CoreError> {
    let trimmed = raw.trim().trim_end_matches('/');
    if trimmed.is_empty() || trimmed.chars().any(char::is_whitespace) {
        return Err(CoreError::validation(format!(
            "{forge_label} hostname must not be empty"
        )));
    }
    let with_scheme = prepend_https_if_schemeless(trimmed);
    let parsed = Url::parse(&with_scheme)
        .map_err(|e| CoreError::validation(format!("invalid {forge_label} origin: {e}")))?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err(CoreError::validation(format!(
            "{forge_label} origin must use http or https"
        )));
    }
    let host = parsed
        .host_str()
        .filter(|h| !h.is_empty())
        .ok_or_else(|| CoreError::validation(format!("{forge_label} origin missing host")))?;
    if parsed.port() == Some(0) {
        return Err(CoreError::validation(format!(
            "{forge_label} port must not be 0"
        )));
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err(CoreError::validation(format!(
            "{forge_label} origin must not include userinfo credentials"
        )));
    }
    if (parsed.path() != "/" && !parsed.path().is_empty())
        || parsed.query().is_some()
        || parsed.fragment().is_some()
    {
        return Err(CoreError::validation(format!(
            "{forge_label} origin must not include subpath, query, or fragment"
        )));
    }
    let mut origin = format!("{}://{}", parsed.scheme(), host.to_ascii_lowercase());
    if let Some(port) = parsed.port() {
        let _ = write!(origin, ":{port}");
    }
    Ok(origin)
}

/// Normalize a self-hosted service base URL (`http(s)://host[:port][/context-path]`)
/// for platforms that support deployment under a subpath (Gerrit, Bitbucket Data Center,
/// Discourse, Gotify, Sentry). Rejects embedded credentials, query strings, fragments, and port `:0`.
pub fn normalize_service_base_url(raw: &str, label: &str) -> Result<String, CoreError> {
    let trimmed = raw.trim().trim_end_matches('/');
    if trimmed.is_empty() || trimmed.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(CoreError::validation(format!(
            "{label} URL must not be empty or contain whitespace"
        )));
    }
    let with_scheme = prepend_https_if_schemeless(trimmed);
    let parsed = Url::parse(&with_scheme)
        .map_err(|e| CoreError::validation(format!("invalid {label} URL: {e}")))?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err(CoreError::validation(format!(
            "{label} URL must use http or https"
        )));
    }
    let host = parsed
        .host_str()
        .filter(|h| !h.is_empty())
        .ok_or_else(|| CoreError::validation(format!("{label} URL missing host")))?;
    if parsed.port() == Some(0) {
        return Err(CoreError::validation(format!("{label} port must not be 0")));
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err(CoreError::validation(format!(
            "{label} URL must not include userinfo credentials"
        )));
    }
    if parsed.query().is_some() || parsed.fragment().is_some() {
        return Err(CoreError::validation(format!(
            "{label} base URL must not include query parameters or fragments"
        )));
    }
    let mut out = format!("{}://{}", parsed.scheme(), host.to_ascii_lowercase());
    if let Some(port) = parsed.port() {
        let _ = write!(out, ":{port}");
    }
    let path = parsed.path().trim_end_matches('/');
    if !path.is_empty() && path != "/" {
        out.push_str(path);
    }
    Ok(out)
}

/// Normalize a full HTTP/HTTPS resource URL (for Atom/RSS feeds or ntfy topic URLs).
/// Allows path and query parameters; rejects embedded userinfo, fragments, port `:0`, and control chars.
pub fn normalize_http_resource_url(raw: &str, label: &str) -> Result<String, CoreError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(CoreError::validation(format!(
            "{label} URL must not be empty or contain whitespace"
        )));
    }
    let with_scheme = prepend_https_if_schemeless(trimmed);
    let mut parsed = Url::parse(&with_scheme)
        .map_err(|e| CoreError::validation(format!("invalid {label} URL: {e}")))?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err(CoreError::validation(format!(
            "{label} URL must use http or https"
        )));
    }
    if parsed.host_str().is_none_or(str::is_empty) {
        return Err(CoreError::validation(format!("{label} URL missing host")));
    }
    if parsed.port() == Some(0) {
        return Err(CoreError::validation(format!("{label} port must not be 0")));
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err(CoreError::validation(format!(
            "{label} URL must not include embedded userinfo credentials"
        )));
    }
    parsed.set_fragment(None);
    Ok(parsed.to_string())
}

/// Strictly validate that `target` shares the exact same scheme, host, and port as `expected_origin`.
///
/// Prevents SSRF and credential leakage when following API-returned URLs (`follow_url`).
pub fn ensure_same_origin(
    expected_origin: &Url,
    target: &Url,
    require_https: bool,
) -> Result<(), CoreError> {
    if require_https && target.scheme() != "https" {
        return Err(CoreError::validation(format!(
            "refusing to send credentials over non-HTTPS scheme '{}'",
            target.scheme()
        )));
    }
    if !matches!(target.scheme(), "http" | "https") {
        return Err(CoreError::validation(format!(
            "unsupported URL scheme '{}'",
            target.scheme()
        )));
    }
    if !target.username().is_empty() || target.password().is_some() {
        return Err(CoreError::validation(
            "URL must not contain embedded userinfo credentials",
        ));
    }
    let same = expected_origin.scheme() == target.scheme()
        && expected_origin.host_str().map(str::to_ascii_lowercase)
            == target.host_str().map(str::to_ascii_lowercase)
        && expected_origin.port_or_known_default() == target.port_or_known_default();
    if !same {
        return Err(CoreError::validation(
            "refusing to follow cross-origin URL with credentials",
        ));
    }
    Ok(())
}

/// Extract trailing numeric issue/PR/discussion ID ignoring trailing slashes.
pub fn extract_trailing_number(url: &Url) -> Option<u64> {
    url.path_segments()?
        .rev()
        .find(|s| !s.is_empty())?
        .parse::<u64>()
        .ok()
}
