//! Comprehensive integration tests for `forgecue-demo-server` library and CLI binary.

#![forbid(unsafe_code)]
#![allow(clippy::expect_used)]

use std::collections::HashMap;
use std::fmt::Write as _;
use std::io::{BufRead, BufReader};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use forgecue_demo_server::{DemoMockServer, DemoProfile};
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

struct RawResponse {
    status: u16,
    headers: HashMap<String, String>,
    body: Vec<u8>,
}

impl RawResponse {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .get(&name.to_ascii_lowercase())
            .map(String::as_str)
    }

    fn json(&self) -> Value {
        serde_json::from_slice(&self.body).expect("response body should be valid JSON")
    }

    fn text(&self) -> String {
        String::from_utf8(self.body.clone()).expect("response body should be valid UTF-8")
    }
}

async fn http_request(
    port: u16,
    method: &str,
    target: &str,
    headers: &[(&str, &str)],
    body: Option<&[u8]>,
) -> RawResponse {
    let mut stream = TcpStream::connect(("127.0.0.1", port))
        .await
        .expect("connect to loopback mock server");

    let mut req = format!("{method} {target} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n");
    for (k, v) in headers {
        req.push_str(k);
        req.push_str(": ");
        req.push_str(v);
        req.push_str("\r\n");
    }
    if let Some(b) = body {
        let _ = write!(req, "Content-Length: {}\r\n", b.len());
    }
    req.push_str("Connection: close\r\n\r\n");

    stream
        .write_all(req.as_bytes())
        .await
        .expect("write request head");
    if let Some(b) = body {
        stream.write_all(b).await.expect("write request body");
    }

    let mut raw = Vec::new();
    stream
        .read_to_end(&mut raw)
        .await
        .expect("read full HTTP response");

    parse_raw_response(&raw)
}

fn parse_raw_response(raw: &[u8]) -> RawResponse {
    let sep = raw
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .expect("HTTP response should contain CRLFCRLF header terminator");
    let head = std::str::from_utf8(&raw[..sep]).expect("valid UTF-8 response headers");
    let mut lines = head.split("\r\n");
    let status_line = lines.next().expect("status line");
    let status: u16 = status_line
        .split_whitespace()
        .nth(1)
        .expect("status code token")
        .parse()
        .expect("numeric HTTP status");

    let mut headers = HashMap::new();
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            headers.insert(k.trim().to_ascii_lowercase(), v.trim().to_string());
        }
    }

    RawResponse {
        status,
        headers,
        body: raw[sep + 4..].to_vec(),
    }
}

#[tokio::test]
async fn every_profile_serves_all_six_protocol_families_and_cleans_up_on_drop() {
    for profile in DemoProfile::ALL {
        let port = {
            let server = DemoMockServer::start(profile)
                .await
                .expect("start demo server");
            let port = server.port();
            assert_ne!(port, 0);
            assert_eq!(server.profile(), profile);
            assert_eq!(server.base_url(), format!("http://127.0.0.1:{port}"));

            // Health check
            let health = http_request(port, "GET", "/healthz", &[], None).await;
            assert_eq!(health.status, 200);
            assert_eq!(health.json()["profile"], profile.as_str());

            // 1. GitHub REST + OAuth Device Flow + GraphQL
            let gh_user = http_request(port, "GET", "/user", &[], None).await;
            assert_eq!(gh_user.status, 200);
            assert!(gh_user.header("x-oauth-scopes").is_some());
            assert!(gh_user.json()["login"].is_string());

            let gh_notifs = http_request(port, "GET", "/notifications", &[], None).await;
            assert_eq!(gh_notifs.status, 200);
            assert_eq!(gh_notifs.header("x-poll-interval"), Some("60"));
            assert!(gh_notifs.header("etag").is_some());
            let notif_arr = gh_notifs.json();
            let items = notif_arr.as_array().expect("notifications array");
            assert!(
                items.len() >= 3,
                "profile {profile} should serve >= 3 GH items"
            );

            // Check profile-specific hero thread IDs
            let first_id = items[0]["id"].as_str().expect("first thread id");
            match profile {
                DemoProfile::Gnome => assert_eq!(first_id, "gh-pr-1936"),
                DemoProfile::Kde | DemoProfile::Unified => assert_eq!(first_id, "gh-666"),
                DemoProfile::Windows => assert_eq!(first_id, "gh-1337"),
            }

            let single_thread = http_request(
                port,
                "GET",
                &format!("/notifications/threads/{first_id}"),
                &[],
                None,
            )
            .await;
            assert_eq!(single_thread.status, 200);
            assert_eq!(single_thread.json()["id"], first_id);

            // GitHub REST subject endpoints
            for rest_path in [
                "/repos/legacy/cobol-core/pulls/666",
                "/repos/academia/halting-problem/pulls/1936",
                "/repos/dotfiles/vim-escape/issues/1",
                "/repos/coffee-os/firmware/issues/418",
                "/repos/academia/halting-problem/issues/comments/881936",
                "/repos/web-scale/monorepo/actions/runs/9001",
                "/repos/web-scale/monorepo/commits/deadbeef/check-runs",
                "/repos/web-scale/monorepo/commits/deadbeef/status",
                "/repos/web-scale/monorepo/commits/deadbeef",
                "/repos/academia/halting-problem/releases/1",
            ] {
                let r = http_request(port, "GET", rest_path, &[], None).await;
                assert_eq!(r.status, 200, "expected 200 on {rest_path} ({profile})");
                assert!(r.json().is_object());
            }

            // GitHub OAuth Device Flow
            let dev_code = http_request(
                port,
                "POST",
                "/login/device/code",
                &[("Content-Type", "application/json")],
                Some(
                    br#"{"client_id":"demo_client_12345","scope":"notifications read:user repo"}"#,
                ),
            )
            .await;
            assert_eq!(dev_code.status, 200);
            let dev_json = dev_code.json();
            assert_eq!(dev_json["user_code"], "WXYZ-4829");
            assert_eq!(
                dev_json["verification_uri"],
                format!("{}/login/device", server.base_url())
            );

            let pending_tok = http_request(
                port,
                "POST",
                "/login/oauth/access_token",
                &[("Content-Type", "application/json")],
                Some(br#"{"client_id":"demo_client_12345","device_code":"pending"}"#),
            )
            .await;
            assert_eq!(pending_tok.status, 200);
            assert_eq!(pending_tok.json()["error"], "authorization_pending");

            let ok_tok = http_request(
                port,
                "POST",
                "/login/oauth/access_token",
                &[("Content-Type", "application/json")],
                Some(br#"{"client_id":"demo_client_12345","device_code":"demo_device_code_forgecue_0123456789"}"#),
            )
            .await;
            assert_eq!(ok_tok.status, 200);
            assert!(ok_tok.json()["access_token"].as_str().is_some());

            // GitHub GraphQL batch enrichment
            let gql_req = json!({
                "query": "query FetchMergedNotifications { ... }",
                "variables": {
                    "owner0": "legacy", "name0": "cobol-core", "number0": 666,
                    "owner1": "academia", "name1": "halting-problem", "number1": 1936,
                    "owner2": "compiler-club", "name2": "borrow-therapy", "number2": 1337,
                    "owner3": "dotfiles", "name3": "vim-escape", "number3": 1,
                    "owner4": "coffee-os", "name4": "firmware", "number4": 418,
                    "owner5": "ai-hype", "name5": "agi-wrapper", "number5": 2026
                }
            });
            let gql_bytes = serde_json::to_vec(&gql_req).expect("serialize gql");
            let gql_resp = http_request(
                port,
                "POST",
                "/graphql",
                &[("Content-Type", "application/json")],
                Some(&gql_bytes),
            )
            .await;
            assert_eq!(gql_resp.status, 200);
            let gql = gql_resp.json();
            assert_eq!(gql["data"]["node0"]["pullRequest"]["number"], 666);
            assert_eq!(gql["data"]["node1"]["pullRequest"]["number"], 1936);
            assert_eq!(gql["data"]["node2"]["pullRequest"]["number"], 1337);
            assert_eq!(gql["data"]["node3"]["issue"]["number"], 1);
            assert_eq!(gql["data"]["node4"]["issue"]["number"], 418);
            assert_eq!(gql["data"]["node5"]["pullRequest"]["number"], 2026);
            assert!(gql["data"]["node0"]["pullRequest"]["statusCheckRollup"]["state"].is_string());
            assert!(gql["data"]["node3"]["issue"]["subIssuesSummary"]["total"].is_u64());

            // 2. GitLab API v4
            for gl_path in [
                "/api/v4/user",
                "/api/v4/version",
                "/api/v4/personal_access_tokens/self",
                "/api/v4/todos",
                "/api/v4/projects/friday-ops%2Fprod-deploy/merge_requests/404",
                "/api/v4/projects/friday-ops%2Fprod-deploy/issues/7",
            ] {
                let r = http_request(port, "GET", gl_path, &[], None).await;
                assert_eq!(r.status, 200, "expected 200 on {gl_path} ({profile})");
                let _ = r.json();
            }

            // 3. Bitbucket Data Center (both /bbdc/... and unprefixed + /plugins/servlet/...)
            for bbdc_path in [
                "/bbdc/rest/api/1.0/application-properties",
                "/rest/api/1.0/application-properties",
                "/bbdc/rest/api/1.0/users",
                "/rest/api/1.0/users",
                "/bbdc/rest/api/1.0/inbox/pull-requests",
                "/rest/api/1.0/inbox/pull-requests",
                "/rest/api/1.0/projects/FORGE/repos/legacy-bus/pull-requests/742",
                "/plugins/servlet/status",
                "/bbdc/plugins/servlet/status",
            ] {
                let r = http_request(port, "GET", bbdc_path, &[], None).await;
                assert_eq!(r.status, 200, "expected 200 on {bbdc_path} ({profile})");
                assert!(
                    r.header("x-ausername").is_some(),
                    "missing X-AUSERNAME on {bbdc_path}"
                );
                assert_eq!(r.header("x-auserid"), Some("401"));
                let _ = r.json();
            }
            let whoami =
                http_request(port, "GET", "/plugins/servlet/applinks/whoami", &[], None).await;
            assert_eq!(whoami.status, 200);
            assert_ne!(whoami.text().trim(), "");

            // 4. Sentry API v0 (with and without trailing slashes)
            for sentry_path in [
                "/api/0/",
                "/api/0",
                "/api/0/users/me/",
                "/api/0/users/me",
                "/api/0/organizations/",
                "/api/0/organizations",
                "/api/0/organizations/prod-ops/issues/",
                "/api/0/organizations/prod-ops/issues",
            ] {
                let r = http_request(port, "GET", sentry_path, &[], None).await;
                assert_eq!(r.status, 200, "expected 200 on {sentry_path} ({profile})");
                let parsed = r.json();
                if sentry_path.contains("organizations") && !sentry_path.contains("issues") {
                    assert_eq!(parsed[0]["links"]["regionUrl"], server.base_url());
                }
            }

            // 5. Gotify (both /gotify/... and unprefixed root paths)
            for gotify_path in [
                "/gotify/current/user",
                "/current/user",
                "/gotify/version",
                "/version",
                "/gotify/application",
                "/application",
                "/gotify/message",
                "/message",
            ] {
                let r = http_request(port, "GET", gotify_path, &[], None).await;
                assert_eq!(r.status, 200, "expected 200 on {gotify_path} ({profile})");
                let _ = r.json();
            }

            // 6. Atom & RSS Feeds
            for atom_path in ["/releases.atom", "/feed.xml", "/feed.atom"] {
                let r = http_request(port, "GET", atom_path, &[], None).await;
                assert_eq!(r.status, 200, "expected 200 on {atom_path} ({profile})");
                assert!(
                    r.header("content-type")
                        .is_some_and(|ct| ct.contains("application/atom+xml"))
                );
                let xml = r.text();
                assert!(xml.contains("<feed xmlns=\"http://www.w3.org/2005/Atom\">"));
                assert!(xml.contains("<entry>"));
                assert!(xml.contains("</feed>"));
            }
            for rss_path in ["/rss.xml", "/feed.rss"] {
                let r = http_request(port, "GET", rss_path, &[], None).await;
                assert_eq!(r.status, 200, "expected 200 on {rss_path} ({profile})");
                assert!(
                    r.header("content-type")
                        .is_some_and(|ct| ct.contains("application/rss+xml"))
                );
                let xml = r.text();
                assert!(xml.contains("<rss version=\"2.0\">"));
                assert!(xml.contains("<item>"));
                assert!(xml.contains("</rss>"));
            }

            // Drop `server` here without explicit shutdown() to verify Drop cleanup!
            port
        };

        // Wait briefly for aborted accept task to drop TcpListener on the runtime.
        let mut closed = false;
        for _ in 0..30 {
            if TcpStream::connect(("127.0.0.1", port)).await.is_err() {
                closed = true;
                break;
            }
            tokio::time::sleep(Duration::from_millis(15)).await;
        }
        assert!(
            closed,
            "port {port} for profile {profile} should close cleanly on Drop"
        );
    }
}

#[tokio::test]
async fn interactive_mutations_etag_and_reset_work_across_forges() {
    let server = DemoMockServer::start(DemoProfile::Kde)
        .await
        .expect("start kde server");
    let port = server.port();

    // Conditional ETag -> 304 Not Modified on GitHub /notifications
    let first = http_request(port, "GET", "/notifications", &[], None).await;
    assert_eq!(first.status, 200);
    let etag1 = first
        .header("etag")
        .expect("ETag header on /notifications")
        .to_string();
    assert_eq!(first.json().as_array().expect("arr").len(), 4);

    let not_mod = http_request(
        port,
        "GET",
        "/notifications",
        &[("If-None-Match", &etag1)],
        None,
    )
    .await;
    assert_eq!(not_mod.status, 304);
    assert_eq!(not_mod.body, b"");

    // PATCH marks thread read, bumps ETag, flips unread=false and hides under all=false
    let patch = http_request(port, "PATCH", "/notifications/threads/gh-666", &[], None).await;
    assert_eq!(patch.status, 205);

    let after_patch_all_true = http_request(
        port,
        "GET",
        "/notifications?all=true",
        &[("If-None-Match", &etag1)],
        None,
    )
    .await;
    assert_eq!(after_patch_all_true.status, 200);
    let etag2 = after_patch_all_true.header("etag").expect("new ETag");
    assert_ne!(etag1, etag2);
    let all_items = after_patch_all_true.json();
    let gh666 = all_items
        .as_array()
        .expect("array")
        .iter()
        .find(|n| n["id"] == "gh-666")
        .expect("gh-666 present with all=true");
    assert_eq!(gh666["unread"], false);

    let after_patch_all_false =
        http_request(port, "GET", "/notifications?all=false", &[], None).await;
    assert_eq!(after_patch_all_false.status, 200);
    assert!(
        !after_patch_all_false
            .json()
            .as_array()
            .expect("array")
            .iter()
            .any(|n| n["id"] == "gh-666"),
        "mutated-read thread should be omitted when all=false"
    );

    // DELETE marks thread done (removed regardless of all=true)
    let del = http_request(port, "DELETE", "/notifications/threads/gh-1", &[], None).await;
    assert_eq!(del.status, 204);
    assert_eq!(del.body, b"");
    let after_del = http_request(port, "GET", "/notifications?all=true", &[], None).await;
    assert!(
        !after_del
            .json()
            .as_array()
            .expect("array")
            .iter()
            .any(|n| n["id"] == "gh-1")
    );

    // Subscription PUT toggles ignored
    let sub = http_request(
        port,
        "PUT",
        "/notifications/threads/gh-1337/subscription",
        &[("Content-Type", "application/json")],
        Some(br#"{"ignored":true}"#),
    )
    .await;
    assert_eq!(sub.status, 200);
    assert_eq!(sub.json()["ignored"], true);

    // GitLab todo mark_as_done moves todo from pending -> done
    let gl_done = http_request(port, "POST", "/api/v4/todos/9101/mark_as_done", &[], None).await;
    assert_eq!(gl_done.status, 200);
    assert_eq!(gl_done.json()["state"], "done");
    let gl_pending = http_request(port, "GET", "/api/v4/todos?state=pending", &[], None).await;
    assert_eq!(gl_pending.json().as_array().expect("pending").len(), 1);
    let gl_done_list = http_request(port, "GET", "/api/v4/todos?state=done", &[], None).await;
    assert_eq!(gl_done_list.json().as_array().expect("done").len(), 1);

    // Sentry PUT resolves issue and filters out under is:unresolved
    let sentry_put = http_request(
        port,
        "PUT",
        "/api/0/organizations/prod-ops/issues/88999/",
        &[("Content-Type", "application/json")],
        Some(br#"{"status":"resolved"}"#),
    )
    .await;
    assert_eq!(sentry_put.status, 200);
    assert_eq!(sentry_put.json()["status"], "resolved");
    let sentry_unresolved = http_request(
        port,
        "GET",
        "/api/0/organizations/prod-ops/issues/?query=is%3Aunresolved+assigned%3Ame",
        &[],
        None,
    )
    .await;
    assert_eq!(
        sentry_unresolved
            .json()
            .as_array()
            .expect("unresolved")
            .len(),
        1
    );

    // Gotify POST via /gotify/message and DELETE via root /message/{id} share state
    let created = http_request(
        port,
        "POST",
        "/gotify/message",
        &[("Content-Type", "application/json")],
        Some(br#"{"title":"Disk full","message":"/var is at 99%","priority":8}"#),
    )
    .await;
    assert_eq!(created.status, 200);
    let created_id = created.json()["id"].as_u64().expect("created message id");

    let list_root = http_request(port, "GET", "/message", &[], None).await;
    assert_eq!(
        list_root.json()["messages"].as_array().expect("msgs").len(),
        3
    );

    let del_msg = http_request(port, "DELETE", &format!("/message/{created_id}"), &[], None).await;
    assert_eq!(del_msg.status, 200);
    let list_after = http_request(port, "GET", "/gotify/message", &[], None).await;
    assert_eq!(
        list_after.json()["messages"]
            .as_array()
            .expect("msgs")
            .len(),
        2
    );

    // Feed ETag -> 304 Not Modified
    let feed = http_request(port, "GET", "/feed.xml", &[], None).await;
    let feed_etag = feed.header("etag").expect("feed ETag").to_string();
    let feed_304 = http_request(
        port,
        "GET",
        "/feed.xml",
        &[("If-None-Match", &feed_etag)],
        None,
    )
    .await;
    assert_eq!(feed_304.status, 304);
    assert_eq!(feed_304.body, b"");

    // Reset restores all mutated state cleanly
    let reset = http_request(port, "POST", "/_demo/reset", &[], None).await;
    assert_eq!(reset.status, 200);
    let restored = http_request(port, "GET", "/notifications", &[], None).await;
    assert_eq!(restored.json().as_array().expect("restored").len(), 4);

    server.shutdown().await;
    assert!(
        TcpStream::connect(("127.0.0.1", port)).await.is_err(),
        "port should be closed immediately after shutdown().await"
    );
}

#[tokio::test]
async fn http_protocol_edge_cases_and_bounds() {
    let server = DemoMockServer::start(DemoProfile::Unified)
        .await
        .expect("start unified server");
    let port = server.port();

    // HEAD returns headers + Content-Length but empty body
    let head = http_request(port, "HEAD", "/notifications", &[], None).await;
    assert_eq!(head.status, 200);
    assert_eq!(head.body, b"");
    let cl: usize = head
        .header("content-length")
        .expect("Content-Length on HEAD")
        .parse()
        .expect("numeric Content-Length");
    assert!(cl > 0);

    // Transfer-Encoding: chunked POST /graphql
    let chunk_payload =
        br#"{"variables":{"owner0":"academia","name0":"halting-problem","number0":1936}}"#;
    let chunked_wire = format!(
        "POST /graphql HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nTransfer-Encoding: chunked\r\nContent-Type: application/json\r\nConnection: close\r\n\r\n{:x}\r\n{}\r\n0\r\n\r\n",
        chunk_payload.len(),
        std::str::from_utf8(chunk_payload).expect("utf8")
    );
    let mut stream = TcpStream::connect(("127.0.0.1", port))
        .await
        .expect("connect");
    stream
        .write_all(chunked_wire.as_bytes())
        .await
        .expect("write chunked");
    let mut raw = Vec::new();
    stream.read_to_end(&mut raw).await.expect("read chunked");
    let chunked_resp = parse_raw_response(&raw);
    assert_eq!(chunked_resp.status, 200);
    assert_eq!(
        chunked_resp.json()["data"]["node0"]["pullRequest"]["number"],
        1936
    );

    // 404 Not Found on unknown route
    let not_found = http_request(port, "GET", "/does/not/exist", &[], None).await;
    assert_eq!(not_found.status, 404);

    // 413 Payload Too Large when Content-Length exceeds 1 MiB
    let too_big = http_request(
        port,
        "POST",
        "/graphql",
        &[("Content-Length", "2097152")],
        None,
    )
    .await;
    assert_eq!(too_big.status, 413);

    // 431 Request Header Fields Too Large when headers exceed 32 KiB
    let huge_val = "x".repeat(40_000);
    let too_big_hdr = http_request(port, "GET", "/healthz", &[("X-Huge", &huge_val)], None).await;
    assert_eq!(too_big_hdr.status, 431);

    server.shutdown().await;
}

#[tokio::test]
async fn cli_binary_emits_json_ready_handshake_and_exits_cleanly_on_stdin_eof() {
    let bin = env!("CARGO_BIN_EXE_forgecue-demo-server");
    let mut child = Command::new(bin)
        .args(["--profile", "kde", "--port", "0"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn forgecue-demo-server binary");

    let stdin = child.stdin.take().expect("piped stdin");
    let stdout = child.stdout.take().expect("piped stdout");

    // Read the single JSON ready line from stdout on a blocking thread so the async runtime stays free.
    let ready_line = tokio::task::spawn_blocking(move || {
        let mut reader = BufReader::new(stdout);
        let mut line = String::new();
        reader.read_line(&mut line).expect("read ready JSON line");
        line
    })
    .await
    .expect("join stdout reader");

    let handshake: Value =
        serde_json::from_str(ready_line.trim()).expect("ready line must be valid JSON");
    let port = handshake["port"]
        .as_u64()
        .expect("numeric port in handshake") as u16;
    assert_ne!(port, 0);
    assert_eq!(handshake["profile"], "kde");
    assert_eq!(handshake["base_url"], format!("http://127.0.0.1:{port}"));

    // Exercise live routes served by the CLI binary
    let user = http_request(port, "GET", "/user", &[], None).await;
    assert_eq!(user.status, 200);
    assert_eq!(user.json()["login"], "elena");

    let todos = http_request(port, "GET", "/api/v4/todos", &[], None).await;
    assert_eq!(todos.status, 200);
    assert_eq!(todos.json().as_array().expect("todos").len(), 2);

    let feed = http_request(port, "GET", "/feed.xml", &[], None).await;
    assert_eq!(feed.status, 200);
    assert!(feed.text().contains("SmolGPT-12-Params"));

    // Close stdin pipe -> binary must exit cleanly with status 0 (zero orphan processes!)
    drop(stdin);

    let exit_status = tokio::task::spawn_blocking(move || {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            if let Some(status) = child.try_wait().expect("poll child status") {
                return status;
            }
            assert!(
                Instant::now() < deadline,
                "forgecue-demo-server did not exit within 5s after stdin EOF"
            );
            std::thread::sleep(Duration::from_millis(20));
        }
    })
    .await
    .expect("join child waiter");

    assert!(
        exit_status.success(),
        "expected exit code 0 on stdin EOF, got {exit_status}"
    );
    assert!(
        TcpStream::connect(("127.0.0.1", port)).await.is_err(),
        "CLI server port should be closed after exit"
    );
}

#[test]
fn cli_binary_rejects_invalid_profile_with_exit_code_2() {
    let bin = env!("CARGO_BIN_EXE_forgecue-demo-server");
    let output = Command::new(bin)
        .args(["--profile=invalid-platform"])
        .stdin(Stdio::null())
        .output()
        .expect("run cli with invalid profile");
    assert_eq!(output.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("unknown demo profile"));
}
