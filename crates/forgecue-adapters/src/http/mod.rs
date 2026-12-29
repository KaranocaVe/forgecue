//! Hardened HTTP transport shared across all Forge adapters.
//!
//! Guarantees:
//! - Strict TLS verification using OS trust stores (`rustls-platform-verifier`)
//! - Cross-origin and userinfo redirect blocking on authenticated calls, plus dedicated
//!   unauthenticated `send_public_get` redirect support for public syndication feeds
//! - SSRF origin validation for `follow_url` and path-segment validation against traversal
//! - Bounded streaming JSON body reading (protects against OOM / gzip-bomb DoS)
//! - Cooperative cancellation via `CancellationToken`
//! - Bounded retry with jittered exponential backoff & `Retry-After` respect for idempotent GETs
//! - Sanitized error classification (never exposes tokens, URLs, or raw auth headers)

mod body;
mod client;
mod error;
mod headers;
mod html;
mod url_guard;

#[cfg(any(
    feature = "git-forges",
    feature = "trackers",
    feature = "push-relays",
    feature = "feed"
))]
use url::Url;

/// Application User-Agent sent on all forge API requests.
pub const FORGECUE_USER_AGENT: &str = concat!("ForgeCue/", env!("CARGO_PKG_VERSION"));

pub use body::{
    MAX_ERROR_JSON_BYTES, MAX_LIST_JSON_BYTES, MAX_METADATA_JSON_BYTES, read_bytes_bounded,
    read_error_json_or_cancel, read_json_bounded,
};
pub use client::{ForgeHttpClient, HttpClientConfig, RetryPolicy};
pub use error::{classify_http_error, sanitize_remote_message};
pub use headers::{
    build_basic_auth_header_value, insert_auth_header, insert_header, insert_sensitive_header,
    parse_exhausted_rate_limit_reset, parse_next_link_header, parse_next_link_header_with_base,
    parse_poll_interval_secs, parse_rate_limit_reset, parse_retry_after, parse_rfc3339_or_epoch,
};
pub use html::strip_html_tags;
pub use url_guard::{
    append_path_segments, ensure_same_origin, extract_trailing_number,
    has_http_scheme_ignore_ascii_case, normalize_base_url, normalize_http_resource_url,
    normalize_instance_origin, normalize_service_base_url, parse_safe_web_url,
    validate_path_segment,
};

/// Parse a compile-time constant valid URL literal (used strictly for static cloud fallback origins).
#[allow(clippy::expect_used)]
#[cfg(any(
    feature = "git-forges",
    feature = "trackers",
    feature = "push-relays",
    feature = "feed"
))]
pub(crate) fn static_url(raw: &'static str) -> Url {
    Url::parse(raw).expect("static literal URL must be valid")
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use chrono::Utc;
    use forgecue_models::ErrorKind;
    use reqwest::StatusCode;
    use reqwest::header::{AUTHORIZATION, HeaderMap, HeaderValue, RETRY_AFTER};
    use tokio_util::sync::CancellationToken;
    use url::Url;

    use super::*;

    #[test]
    fn same_origin_guard_blocks_cross_host_and_downgrade() {
        let base = Url::parse("https://gitlab.example.com/api/v4/").expect("url");
        let ok = Url::parse("https://gitlab.example.com/api/v4/todos").expect("url");
        let diff_host = Url::parse("https://evil.example.com/api/v4/todos").expect("url");
        let downgrade = Url::parse("http://gitlab.example.com/api/v4/todos").expect("url");
        let userinfo = Url::parse("https://u:p@gitlab.example.com/api/v4/todos").expect("url");

        assert!(ensure_same_origin(&base, &ok, true).is_ok());
        assert!(ensure_same_origin(&base, &diff_host, true).is_err());
        assert!(ensure_same_origin(&base, &downgrade, true).is_err());
        assert!(ensure_same_origin(&base, &userinfo, true).is_err());
    }

    #[test]
    fn url_normalizers_accept_uppercase_http_schemes() {
        assert_eq!(
            normalize_instance_origin("HTTPS://GITLAB.EXAMPLE.COM/", "GitLab").expect("origin"),
            "https://gitlab.example.com"
        );
        assert_eq!(
            normalize_service_base_url("HTTP://push.example.com:8080/gotify/", "Gotify")
                .expect("service"),
            "http://push.example.com:8080/gotify"
        );
        assert_eq!(
            normalize_http_resource_url("HTTPS://Example.COM/feed.xml?k=1", "Feed")
                .expect("resource"),
            "https://example.com/feed.xml?k=1"
        );
    }

    #[test]
    fn path_segment_validator_blocks_traversal_and_fragment_injection() {
        assert!(validate_path_segment("123456").is_ok());
        assert!(validate_path_segment("thread_abc-1").is_ok());
        assert!(validate_path_segment("").is_err());
        assert!(validate_path_segment("..").is_err());
        assert!(validate_path_segment("../../repos/victim/repo").is_err());
        assert!(validate_path_segment("123#fragment").is_err());
        assert!(validate_path_segment("123?query=1").is_err());
        assert!(validate_path_segment("%2e%2e").is_err());

        let base = Url::parse("https://api.github.com/").expect("url");
        let safe = append_path_segments(&base, &["notifications", "threads", "42"]).expect("ok");
        assert_eq!(
            safe.as_str(),
            "https://api.github.com/notifications/threads/42"
        );
        assert!(
            append_path_segments(&base, &["notifications", "threads", "../../repos/a/b"]).is_err()
        );
    }

    #[test]
    fn parses_rfc8288_next_link_header_with_commas_and_case_insensitivity() {
        let mut headers = HeaderMap::new();
        headers.insert(
            "link",
            HeaderValue::from_static(
                r#"<https://api.github.com/notifications?page=2&foo=a,b>; REL="next prefetch", <https://api.github.com/notifications?page=5>; rel="last""#,
            ),
        );
        let next = parse_next_link_header(&headers).expect("next link");
        assert_eq!(
            next.as_str(),
            "https://api.github.com/notifications?page=2&foo=a,b"
        );
    }

    #[test]
    fn classifies_401_403_429_500_and_avoids_attaching_healthy_ratelimit_reset() {
        let mut headers = HeaderMap::new();
        headers.insert(RETRY_AFTER, HeaderValue::from_static("45"));

        assert_eq!(
            classify_http_error("GitLab", StatusCode::UNAUTHORIZED, &headers, None).kind,
            ErrorKind::BadCredentials
        );
        let rl = classify_http_error("GitLab", StatusCode::TOO_MANY_REQUESTS, &headers, None);
        assert_eq!(rl.kind, ErrorKind::RateLimited);
        assert_eq!(rl.retry_after, Some(Duration::from_secs(45)));

        // GitHub secondary rate limit: 403 + Retry-After with remaining > 0
        let sec_rl = classify_http_error("GitHub", StatusCode::FORBIDDEN, &headers, None);
        assert_eq!(sec_rl.kind, ErrorKind::RateLimited);
        assert_eq!(sec_rl.retry_after, Some(Duration::from_secs(45)));

        // Healthy quota 500 with future X-RateLimit-Reset MUST NOT produce a 1-hour retry_after
        let future = (Utc::now() + chrono::Duration::hours(1))
            .timestamp()
            .to_string();
        let mut healthy_500 = HeaderMap::new();
        healthy_500.insert("x-ratelimit-remaining", HeaderValue::from_static("4999"));
        healthy_500.insert(
            "x-ratelimit-reset",
            HeaderValue::from_str(&future).expect("hv"),
        );
        let err500 = classify_http_error(
            "GitHub",
            StatusCode::INTERNAL_SERVER_ERROR,
            &healthy_500,
            None,
        );
        assert_eq!(err500.kind, ErrorKind::Network);
        assert!(err500.retry_after.is_none());

        let ip = classify_http_error(
            "GitHub",
            StatusCode::FORBIDDEN,
            &HeaderMap::new(),
            Some("IP allow list enabled, and your IP address is not permitted"),
        );
        assert_eq!(ip.kind, ErrorKind::IpAllowlist);
    }

    #[test]
    fn exhausted_rate_limit_reset_supports_github_and_gitlab_headers() {
        let mut healthy = HeaderMap::new();
        healthy.insert("x-ratelimit-remaining", HeaderValue::from_static("4999"));
        healthy.insert("x-ratelimit-reset", HeaderValue::from_static("1900000000"));
        assert!(parse_rate_limit_reset(&healthy).is_some());
        assert!(parse_exhausted_rate_limit_reset(&healthy).is_none());

        let mut github_exhausted = HeaderMap::new();
        github_exhausted.insert("x-ratelimit-remaining", HeaderValue::from_static("0"));
        github_exhausted.insert("x-ratelimit-reset", HeaderValue::from_static("1900000000"));
        assert!(parse_exhausted_rate_limit_reset(&github_exhausted).is_some());

        let mut gitlab_exhausted = HeaderMap::new();
        gitlab_exhausted.insert("ratelimit-remaining", HeaderValue::from_static("0"));
        gitlab_exhausted.insert("ratelimit-reset", HeaderValue::from_static("1900000000"));
        assert!(parse_exhausted_rate_limit_reset(&gitlab_exhausted).is_some());
    }

    #[test]
    fn parse_safe_web_url_rejects_javascript_file_and_userinfo() {
        assert!(parse_safe_web_url("https://github.com/org/repo").is_some());
        assert!(parse_safe_web_url("javascript:alert(1)").is_none());
        assert!(parse_safe_web_url("file:///etc/passwd").is_none());
        assert!(parse_safe_web_url("https://user:pass@github.com/org").is_none());
    }

    #[tokio::test]
    async fn send_public_get_rejects_authorization_header() {
        let client = ForgeHttpClient::new(RetryPolicy::default()).expect("client");
        let mut headers = HeaderMap::new();
        headers.insert(AUTHORIZATION, HeaderValue::from_static("Bearer secret"));
        let cancel = CancellationToken::new();
        let err = client
            .send_public_get(
                Url::parse("https://example.com/feed.xml").expect("url"),
                headers,
                &cancel,
            )
            .await
            .expect_err("must reject auth header");
        assert_eq!(err.kind, ErrorKind::Validation);
    }
}
