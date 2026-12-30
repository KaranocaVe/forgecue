//! Bounded HTTP/1.1 loopback server built directly on `tokio::net::TcpListener`.
//!
//! Enforces strict header/body size limits, connection concurrency limits, per-connection I/O
//! timeouts, `Content-Length` and `Transfer-Encoding: chunked` body decoding, percent-decoded
//! query parsing, RFC 9110 `If-None-Match` weak ETag comparison, `HEAD` support, and graceful
//! shutdown via `tokio::sync::watch`.

use std::collections::HashMap;
use std::io;
use std::net::{Ipv4Addr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;

use serde_json::Value;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{Semaphore, watch};
use tokio::task::JoinHandle;
use tokio::time::timeout;

use crate::DemoProfile;
use crate::fixtures::DemoState;

/// Maximum accepted HTTP request header section size (32 KiB).
pub(crate) const MAX_HEADER_BYTES: usize = 32 * 1024;
/// Maximum accepted HTTP request body size (1 MiB).
pub(crate) const MAX_BODY_BYTES: usize = 1024 * 1024;
/// Maximum concurrent TCP client connections.
const MAX_CONCURRENT_CONNECTIONS: usize = 64;
/// Read timeout per HTTP request.
const READ_TIMEOUT: Duration = Duration::from_secs(10);
/// Write timeout per HTTP response.
const WRITE_TIMEOUT: Duration = Duration::from_secs(10);

/// Parsed inbound HTTP/1.1 request.
#[derive(Debug, Clone)]
pub(crate) struct HttpRequest {
    pub method: String,
    pub path: String,
    pub query: Vec<(String, String)>,
    pub headers: HashMap<String, String>,
    pub body: Vec<u8>,
}

impl HttpRequest {
    /// Look up a request header case-insensitively.
    pub(crate) fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .get(&name.to_ascii_lowercase())
            .map(String::as_str)
    }

    /// Look up the first query parameter matching `key`.
    pub(crate) fn query_param(&self, key: &str) -> Option<&str> {
        self.query
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    }

    /// Evaluate RFC 9110 weak comparison for `If-None-Match` against `current_etag`.
    pub(crate) fn if_none_match_matches(&self, current_etag: &str) -> bool {
        let Some(raw) = self.header("if-none-match") else {
            return false;
        };
        let target = strip_weak_prefix(current_etag.trim());
        for candidate in raw.split(',') {
            let trimmed = candidate.trim();
            if trimmed == "*" {
                return true;
            }
            if strip_weak_prefix(trimmed) == target {
                return true;
            }
        }
        false
    }
}

fn strip_weak_prefix(tag: &str) -> &str {
    tag.strip_prefix("W/")
        .or_else(|| tag.strip_prefix("w/"))
        .unwrap_or(tag)
}

/// Outbound HTTP/1.1 response.
#[derive(Debug, Clone)]
pub(crate) struct HttpResponse {
    pub status: u16,
    pub reason: &'static str,
    pub content_type: &'static str,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl HttpResponse {
    pub(crate) fn json(status: u16, reason: &'static str, value: &Value) -> Self {
        let body = serde_json::to_vec(value).unwrap_or_else(|_| b"{}".to_vec());
        Self {
            status,
            reason,
            content_type: "application/json; charset=utf-8",
            headers: Vec::new(),
            body,
        }
    }

    pub(crate) fn json_ok(value: &Value) -> Self {
        Self::json(200, "OK", value)
    }

    pub(crate) fn xml_ok(content_type: &'static str, xml: String) -> Self {
        Self {
            status: 200,
            reason: "OK",
            content_type,
            headers: Vec::new(),
            body: xml.into_bytes(),
        }
    }

    pub(crate) fn text_ok(text: impl Into<String>) -> Self {
        Self {
            status: 200,
            reason: "OK",
            content_type: "text/plain; charset=utf-8",
            headers: Vec::new(),
            body: text.into().into_bytes(),
        }
    }

    pub(crate) fn no_content() -> Self {
        Self {
            status: 204,
            reason: "No Content",
            content_type: "application/json; charset=utf-8",
            headers: Vec::new(),
            body: Vec::new(),
        }
    }

    pub(crate) fn reset_content() -> Self {
        Self {
            status: 205,
            reason: "Reset Content",
            content_type: "application/json; charset=utf-8",
            headers: Vec::new(),
            body: Vec::new(),
        }
    }

    pub(crate) fn not_modified(etag: &str) -> Self {
        Self {
            status: 304,
            reason: "Not Modified",
            content_type: "application/json; charset=utf-8",
            headers: vec![("ETag".to_string(), etag.to_string())],
            body: Vec::new(),
        }
    }

    pub(crate) fn bad_request(message: &str) -> Self {
        Self::json(
            400,
            "Bad Request",
            &serde_json::json!({ "error": "bad_request", "message": message }),
        )
    }

    pub(crate) fn not_found(path: &str) -> Self {
        Self::json(
            404,
            "Not Found",
            &serde_json::json!({ "error": "not_found", "path": path }),
        )
    }

    pub(crate) fn payload_too_large() -> Self {
        Self::json(
            413,
            "Payload Too Large",
            &serde_json::json!({ "error": "payload_too_large" }),
        )
    }

    pub(crate) fn headers_too_large() -> Self {
        Self::json(
            431,
            "Request Header Fields Too Large",
            &serde_json::json!({ "error": "request_header_fields_too_large" }),
        )
    }

    pub(crate) fn with_header(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.headers.push((name.into(), value.into()));
        self
    }

    fn serialize(&self, omit_body: bool) -> Vec<u8> {
        let suppress_body_and_length = matches!(self.status, 204 | 304);
        let mut wire = Vec::with_capacity(256 + if omit_body { 0 } else { self.body.len() });
        wire.extend_from_slice(format!("HTTP/1.1 {} {}\r\n", self.status, self.reason).as_bytes());
        if !suppress_body_and_length {
            wire.extend_from_slice(format!("Content-Type: {}\r\n", self.content_type).as_bytes());
            wire.extend_from_slice(format!("Content-Length: {}\r\n", self.body.len()).as_bytes());
        }
        for (k, v) in &self.headers {
            wire.extend_from_slice(format!("{k}: {v}\r\n").as_bytes());
        }
        wire.extend_from_slice(b"Connection: close\r\n\r\n");
        if !omit_body && !suppress_body_and_length && !self.body.is_empty() {
            wire.extend_from_slice(&self.body);
        }
        wire
    }
}

/// Internal server resources returned to `DemoServerHandle`.
pub(crate) struct SpawnedServer {
    pub port: u16,
    pub base_url: String,
    pub shutdown_tx: watch::Sender<bool>,
    pub accept_task: JoinHandle<()>,
}

/// Bind `127.0.0.1:<port>` and launch the bounded Tokio HTTP/1.1 accept loop.
pub(crate) async fn spawn_server(profile: DemoProfile, port: u16) -> io::Result<SpawnedServer> {
    let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    let listener = TcpListener::bind(addr).await?;
    let bound_port = listener.local_addr()?.port();
    let base_url = format!("http://127.0.0.1:{bound_port}");
    let state = Arc::new(DemoState::new(profile, base_url.clone(), bound_port));

    let (shutdown_tx, mut shutdown_rx) = watch::channel(false);
    let permits = Arc::new(Semaphore::new(MAX_CONCURRENT_CONNECTIONS));

    let accept_task = tokio::spawn(async move {
        loop {
            let accept_res = tokio::select! {
                changed = shutdown_rx.changed() => {
                    if changed.is_err() || *shutdown_rx.borrow() {
                        break;
                    }
                    continue;
                }
                res = listener.accept() => res,
            };

            let Ok((stream, _peer)) = accept_res else {
                break;
            };

            let Ok(permit) = Arc::clone(&permits).acquire_owned().await else {
                break;
            };
            let conn_state = Arc::clone(&state);
            let conn_shutdown = shutdown_rx.clone();

            tokio::spawn(async move {
                let _permit = permit;
                handle_connection(stream, conn_state, conn_shutdown).await;
            });
        }
    });

    Ok(SpawnedServer {
        port: bound_port,
        base_url,
        shutdown_tx,
        accept_task,
    })
}

enum ParseError {
    Closed,
    HeadersTooLarge,
    BodyTooLarge,
    BadRequest(&'static str),
}

async fn handle_connection(
    mut stream: TcpStream,
    state: Arc<DemoState>,
    mut shutdown_rx: watch::Receiver<bool>,
) {
    let _ = stream.set_nodelay(true);

    let read_result = tokio::select! {
        changed = shutdown_rx.changed() => {
            if changed.is_ok() && *shutdown_rx.borrow() {
                return;
            }
            return;
        }
        res = timeout(READ_TIMEOUT, read_http_request(&mut stream)) => res,
    };

    let Ok(parsed) = read_result else {
        return;
    };

    let (response, is_head, drain_peer) = match parsed {
        Ok(req) => {
            let is_head = req.method == "HEAD";
            let routed_req = if is_head {
                HttpRequest {
                    method: "GET".to_string(),
                    ..req
                }
            } else {
                req
            };
            (state.route(&routed_req), is_head, false)
        }
        Err(ParseError::Closed) => return,
        Err(ParseError::HeadersTooLarge) => (HttpResponse::headers_too_large(), false, true),
        Err(ParseError::BodyTooLarge) => (HttpResponse::payload_too_large(), false, true),
        Err(ParseError::BadRequest(msg)) => (HttpResponse::bad_request(msg), false, true),
    };

    let wire = response.serialize(is_head);
    let _ = timeout(WRITE_TIMEOUT, stream.write_all(&wire)).await;
    let _ = timeout(WRITE_TIMEOUT, stream.shutdown()).await;

    // On early error responses (400/413/431), briefly drain bounded unread peer data after
    // sending our FIN so the OS kernel does not emit a TCP RST that discards the response on
    // macOS/BSD before the client finishes reading it.
    if drain_peer {
        let mut sink = [0u8; 4096];
        let mut drained = 0usize;
        let _ = timeout(Duration::from_millis(50), async {
            while drained < 64 * 1024 {
                match stream.read(&mut sink).await {
                    Ok(0) | Err(_) => break,
                    Ok(n) => drained += n,
                }
            }
        })
        .await;
    }
}

async fn read_http_request(stream: &mut TcpStream) -> Result<HttpRequest, ParseError> {
    let mut buf = Vec::with_capacity(4096);
    let mut chunk = [0u8; 4096];

    let header_end = loop {
        if let Some(pos) = find_header_end(&buf) {
            break pos;
        }
        if buf.len() >= MAX_HEADER_BYTES {
            return Err(ParseError::HeadersTooLarge);
        }
        let n = stream
            .read(&mut chunk)
            .await
            .map_err(|_| ParseError::Closed)?;
        if n == 0 {
            return Err(ParseError::Closed);
        }
        buf.extend_from_slice(&chunk[..n]);
        if find_header_end(&buf).is_none() && buf.len() > MAX_HEADER_BYTES {
            return Err(ParseError::HeadersTooLarge);
        }
    };

    let head_bytes = &buf[..header_end];
    let head_str = std::str::from_utf8(head_bytes)
        .map_err(|_| ParseError::BadRequest("invalid UTF-8 in HTTP headers"))?;
    let mut lines = head_str.split("\r\n");
    let request_line = lines
        .next()
        .ok_or(ParseError::BadRequest("missing request line"))?;
    let mut req_parts = request_line.split_whitespace();
    let method = req_parts
        .next()
        .ok_or(ParseError::BadRequest("missing HTTP method"))?
        .to_ascii_uppercase();
    let raw_target = req_parts
        .next()
        .ok_or(ParseError::BadRequest("missing request target"))?;
    let _version = req_parts
        .next()
        .ok_or(ParseError::BadRequest("missing HTTP version"))?;

    let mut headers: HashMap<String, String> = HashMap::new();
    for line in lines {
        if line.is_empty() {
            continue;
        }
        if let Some((k, v)) = line.split_once(':') {
            let key = k.trim().to_ascii_lowercase();
            let val = v.trim().to_string();
            headers
                .entry(key)
                .and_modify(|existing| {
                    existing.push_str(", ");
                    existing.push_str(&val);
                })
                .or_insert(val);
        }
    }

    let (path, query) = parse_target(raw_target);

    let body_start = header_end + 4;
    let remaining = buf.split_off(body_start);

    let is_chunked = headers
        .get("transfer-encoding")
        .is_some_and(|v| v.to_ascii_lowercase().contains("chunked"));

    let body = if is_chunked {
        read_chunked_body(stream, remaining).await?
    } else if let Some(cl_raw) = headers.get("content-length") {
        let content_len: usize = cl_raw
            .trim()
            .parse()
            .map_err(|_| ParseError::BadRequest("invalid Content-Length header"))?;
        if content_len > MAX_BODY_BYTES {
            return Err(ParseError::BodyTooLarge);
        }
        read_fixed_body(stream, remaining, content_len).await?
    } else {
        Vec::new()
    };

    Ok(HttpRequest {
        method,
        path,
        query,
        headers,
        body,
    })
}

fn find_header_end(buf: &[u8]) -> Option<usize> {
    buf.windows(4).position(|w| w == b"\r\n\r\n")
}

async fn read_fixed_body(
    stream: &mut TcpStream,
    mut buf: Vec<u8>,
    content_len: usize,
) -> Result<Vec<u8>, ParseError> {
    if buf.len() >= content_len {
        buf.truncate(content_len);
        return Ok(buf);
    }
    buf.reserve(content_len.saturating_sub(buf.len()));
    let mut chunk = [0u8; 4096];
    while buf.len() < content_len {
        let remaining = content_len - buf.len();
        let to_read = remaining.min(chunk.len());
        let n = stream
            .read(&mut chunk[..to_read])
            .await
            .map_err(|_| ParseError::Closed)?;
        if n == 0 {
            break;
        }
        buf.extend_from_slice(&chunk[..n]);
    }
    Ok(buf)
}

async fn read_chunked_body(
    stream: &mut TcpStream,
    mut raw: Vec<u8>,
) -> Result<Vec<u8>, ParseError> {
    let mut decoded = Vec::new();
    let mut cursor = 0usize;
    let mut tmp = [0u8; 4096];

    loop {
        let line_end = loop {
            if let Some(rel) = raw[cursor..].windows(2).position(|w| w == b"\r\n") {
                break cursor + rel;
            }
            if raw.len().saturating_sub(cursor) > 1024 {
                return Err(ParseError::BadRequest("chunk size line too long"));
            }
            let n = stream
                .read(&mut tmp)
                .await
                .map_err(|_| ParseError::Closed)?;
            if n == 0 {
                return Err(ParseError::BadRequest("unexpected EOF in chunked body"));
            }
            raw.extend_from_slice(&tmp[..n]);
        };

        let size_line = std::str::from_utf8(&raw[cursor..line_end])
            .map_err(|_| ParseError::BadRequest("invalid chunk size line"))?;
        let hex_part = size_line.split(';').next().unwrap_or("").trim();
        let chunk_size = usize::from_str_radix(hex_part, 16)
            .map_err(|_| ParseError::BadRequest("invalid hex chunk size"))?;
        cursor = line_end + 2;

        if chunk_size == 0 {
            break;
        }

        if decoded.len().saturating_add(chunk_size) > MAX_BODY_BYTES {
            return Err(ParseError::BodyTooLarge);
        }

        let needed = cursor
            .checked_add(chunk_size)
            .and_then(|v| v.checked_add(2))
            .ok_or(ParseError::BodyTooLarge)?;
        while raw.len() < needed {
            let n = stream
                .read(&mut tmp)
                .await
                .map_err(|_| ParseError::Closed)?;
            if n == 0 {
                return Err(ParseError::BadRequest("truncated chunked body"));
            }
            raw.extend_from_slice(&tmp[..n]);
        }

        decoded.extend_from_slice(&raw[cursor..cursor + chunk_size]);
        if &raw[cursor + chunk_size..cursor + chunk_size + 2] != b"\r\n" {
            return Err(ParseError::BadRequest("missing CRLF after chunk data"));
        }
        cursor += chunk_size + 2;
    }

    Ok(decoded)
}

fn parse_target(raw_target: &str) -> (String, Vec<(String, String)>) {
    // Support origin-form (`/path?q=1`) and strip scheme/authority if absolute-form is sent.
    let target = if let Some(rest) = raw_target
        .strip_prefix("http://")
        .or_else(|| raw_target.strip_prefix("https://"))
    {
        rest.find('/').map_or("/", |idx| &rest[idx..])
    } else {
        raw_target
    };

    let (raw_path, raw_query) = match target.split_once('?') {
        Some((p, q)) => (p, Some(q)),
        None => (target, None),
    };

    let query = raw_query
        .map(|q| {
            q.split('&')
                .filter(|pair| !pair.is_empty())
                .map(|pair| match pair.split_once('=') {
                    Some((k, v)) => (percent_decode(k, true), percent_decode(v, true)),
                    None => (percent_decode(pair, true), String::new()),
                })
                .collect()
        })
        .unwrap_or_default();

    (raw_path.to_string(), query)
}

pub(crate) fn percent_decode(input: &str, plus_as_space: bool) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' if plus_as_space => {
                out.push(b' ');
                i += 1;
            }
            b'%' if i + 2 < bytes.len() => {
                if let (Some(hi), Some(lo)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2])) {
                    out.push((hi << 4) | lo);
                    i += 3;
                } else {
                    out.push(b'%');
                    i += 1;
                }
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

const fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percent_decoding_handles_sentry_query_and_encoded_paths() {
        let (path, query) = parse_target(
            "/api/0/organizations/prod-ops/issues/?query=is%3Aunresolved+assigned%3Ame&limit=50",
        );
        assert_eq!(path, "/api/0/organizations/prod-ops/issues/");
        assert_eq!(
            query,
            vec![
                ("query".to_string(), "is:unresolved assigned:me".to_string()),
                ("limit".to_string(), "50".to_string()),
            ]
        );
    }

    #[test]
    fn weak_etag_matching_supports_lists_and_wildcard() {
        let mut headers = HashMap::new();
        headers.insert(
            "if-none-match".to_string(),
            r#""other", W/"forgecue-gh-kde-v0""#.to_string(),
        );
        let req = HttpRequest {
            method: "GET".to_string(),
            path: "/notifications".to_string(),
            query: Vec::new(),
            headers,
            body: Vec::new(),
        };
        assert!(req.if_none_match_matches(r#"W/"forgecue-gh-kde-v0""#));
        assert!(req.if_none_match_matches(r#""forgecue-gh-kde-v0""#));
        assert!(!req.if_none_match_matches(r#"W/"forgecue-gh-kde-v1""#));
    }
}
