//! End-to-end integration tests invoking the compiled `forgecue` CLI binary.
#![allow(clippy::expect_used)]

use std::process::Command;

use tempfile::TempDir;

fn cli_bin() -> &'static str {
    env!("CARGO_BIN_EXE_forgecue")
}

#[test]
fn cli_status_config_schema_check_import_gitify_and_completions() {
    let tmp = TempDir::new().expect("tmp");
    let cfg_path = tmp.path().join("config.json");
    let data_dir = tmp.path().join("data");

    // 1. status --json works headlessly with zero accounts
    let out = Command::new(cli_bin())
        .args([
            "--json",
            "--memory-credentials",
            "--config-path",
            cfg_path.to_str().expect("utf8"),
            "--data-dir",
            data_dir.to_str().expect("utf8"),
            "status",
        ])
        .output()
        .expect("run status");
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let status_json: serde_json::Value =
        serde_json::from_slice(&out.stdout).expect("valid status json");
    assert_eq!(status_json["accounts"], 0);
    assert_eq!(status_json["unread_notifications"], 0);

    // 2. --config-schema emits valid JSON Schema
    let schema_out = Command::new(cli_bin())
        .arg("--config-schema")
        .output()
        .expect("run schema");
    assert!(schema_out.status.success());
    let schema: serde_json::Value =
        serde_json::from_slice(&schema_out.stdout).expect("valid schema");
    assert!(schema.get("properties").is_some());

    // 3. Import Gitify config.json & verify --config-check passes strictly
    let gitify_cfg = tmp.path().join("gitify.json");
    std::fs::write(
        &gitify_cfg,
        r#"{
            "settings": { "theme": "DARK", "playSound": false, "participating": true },
            "filters": { "includeSearchTokens": ["org:forgecue"] }
        }"#,
    )
    .expect("write gitify cfg");

    let import_out = Command::new(cli_bin())
        .args([
            "--json",
            "--memory-credentials",
            "--config-path",
            cfg_path.to_str().expect("utf8"),
            "--data-dir",
            data_dir.to_str().expect("utf8"),
            "config",
            "import-gitify",
            gitify_cfg.to_str().expect("utf8"),
        ])
        .output()
        .expect("run import");
    assert!(import_out.status.success());

    let check_out = Command::new(cli_bin())
        .args([
            "--config-path",
            cfg_path.to_str().expect("utf8"),
            "--data-dir",
            data_dir.to_str().expect("utf8"),
            "--config-check",
        ])
        .output()
        .expect("run check");
    assert!(check_out.status.success());
    let report: serde_json::Value =
        serde_json::from_slice(&check_out.stdout).expect("valid check json");
    assert_eq!(report["valid"], true);

    // 4. Shell completions emit non-empty zsh completion script
    let comp_out = Command::new(cli_bin())
        .args(["completions", "zsh"])
        .output()
        .expect("completions");
    assert!(comp_out.status.success());
    assert!(String::from_utf8_lossy(&comp_out.stdout).contains("#compdef forgecue"));
}

#[test]
fn cli_bare_help_does_not_create_db_and_json_errors_and_flag_guards_work() {
    let tmp = TempDir::new().expect("tmp");
    let data_dir = tmp.path().join("fresh-data");

    // 1. Bare `forgecue` prints help without creating SQLite directory/file
    let help_out = Command::new(cli_bin())
        .args(["--data-dir", data_dir.to_str().expect("utf8")])
        .output()
        .expect("run bare");
    assert!(help_out.status.success());
    assert!(
        !data_dir.join("forgecue.sqlite").exists(),
        "bare invocation must not initialize SQLite"
    );

    // 2. Read-only config & provider commands must NOT eagerly create `forgecue.sqlite` on disk
    let cfg_path = tmp.path().join("cfg.json");
    std::fs::write(&cfg_path, "{}").expect("write valid empty config");
    let db_path = data_dir.join("forgecue.sqlite");
    let readonly_cases: &[&[&str]] = &[
        &["--config-path-print"],
        &["--config-check"],
        &["config", "show"],
        &["config", "path"],
        &["config", "schema"],
        &["config", "check"],
        &["accounts", "providers"],
    ];
    for extra in readonly_cases {
        let mut args = vec![
            "--json",
            "--memory-credentials",
            "--config-path",
            cfg_path.to_str().expect("utf8"),
            "--data-dir",
            data_dir.to_str().expect("utf8"),
        ];
        args.extend_from_slice(extra);
        let out = Command::new(cli_bin()).args(&args).output().expect("run");
        assert!(
            out.status.success(),
            "readonly command {extra:?} failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(
            !db_path.exists(),
            "readonly command {extra:?} must not create forgecue.sqlite on disk"
        );
    }

    // 2b. `--json config path` emits valid JSON object with the exact config path
    let path_out = Command::new(cli_bin())
        .args([
            "--json",
            "--memory-credentials",
            "--config-path",
            cfg_path.to_str().expect("utf8"),
            "--data-dir",
            data_dir.to_str().expect("utf8"),
            "config",
            "path",
        ])
        .output()
        .expect("config path");
    assert!(path_out.status.success());
    let path_json: serde_json::Value =
        serde_json::from_slice(&path_out.stdout).expect("valid json path");
    assert_eq!(path_json["path"], cfg_path.to_str().expect("utf8"));
    assert!(!db_path.exists());

    // 2c. `--config-path-print` without `--config-path` still resolves a real OS path (never `:memory:`)
    let default_path_out = Command::new(cli_bin())
        .args([
            "--memory-credentials",
            "--data-dir",
            data_dir.to_str().expect("utf8"),
            "--config-path-print",
        ])
        .output()
        .expect("default config-path-print");
    assert!(default_path_out.status.success());
    let printed_path = String::from_utf8_lossy(&default_path_out.stdout);
    assert!(
        !printed_path.contains(":memory:"),
        "default config path must not resolve to :memory:, got {printed_path}"
    );
    assert!(!db_path.exists());

    // 3. `--json` errors emit structured JSON on stderr
    let err_out = Command::new(cli_bin())
        .args([
            "--json",
            "--memory-credentials",
            "--config-path",
            cfg_path.to_str().expect("utf8"),
            "--data-dir",
            data_dir.to_str().expect("utf8"),
            "accounts",
            "remove",
            "nonexistent-account",
        ])
        .output()
        .expect("remove nonexistent");
    assert!(!err_out.status.success());
    let err_json: serde_json::Value =
        serde_json::from_slice(&err_out.stderr).expect("structured json error on stderr");
    assert_eq!(err_json["error"]["kind"], "NOT_FOUND");

    // 4. Destructive flag combination `--all --account` is rejected by clap
    let conflict_out = Command::new(cli_bin())
        .args(["notifications", "read", "--all", "--account", "foo"])
        .output()
        .expect("conflict");
    assert!(!conflict_out.status.success());
}

#[test]
fn cli_lists_all_15_providers_and_syncs_public_atom_feed_with_local_watermarks() {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};

    let tmp = TempDir::new().expect("tmp");
    let cfg_path = tmp.path().join("config.json");
    let data_dir = tmp.path().join("data");

    // 1. `accounts providers --json` returns all 15 providers
    let prov_out = Command::new(cli_bin())
        .args([
            "--json",
            "--memory-credentials",
            "--config-path",
            cfg_path.to_str().expect("utf8"),
            "--data-dir",
            data_dir.to_str().expect("utf8"),
            "accounts",
            "providers",
        ])
        .output()
        .expect("providers");
    assert!(
        prov_out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&prov_out.stderr)
    );
    let providers: serde_json::Value =
        serde_json::from_slice(&prov_out.stdout).expect("valid providers json");
    let list = providers.as_array().expect("providers array");
    assert_eq!(list.len(), 15);
    assert!(list.iter().any(|p| p["id"] == "gitee"));
    assert!(list.iter().any(|p| p["id"] == "linear"));
    assert!(list.iter().any(|p| p["id"] == "gerrit"));
    assert!(list.iter().any(|p| p["id"] == "feed"));

    // 2. Stand up an ephemeral local HTTP server serving a real Atom 1.0 release feed
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let addr = listener.local_addr().expect("addr");
    listener.set_nonblocking(true).expect("nonblocking");
    let stop = Arc::new(AtomicBool::new(false));
    let stop_srv = Arc::clone(&stop);

    let atom_body = r#"<?xml version="1.0" encoding="utf-8"?>
<feed xmlns="http://www.w3.org/2005/Atom">
  <id>tag:example.org,2026:releases</id>
  <title>ForgeCue Demo Releases</title>
  <updated>2026-12-25T10:00:00Z</updated>
  <link href="https://example.org/releases" rel="alternate"/>
  <entry>
    <id>tag:example.org,2026:v0.4.0</id>
    <title>ForgeCue v0.4.0</title>
    <updated>2026-12-25T10:00:00Z</updated>
    <link href="https://example.org/releases/tag/v0.4.0"/>
  </entry>
</feed>"#;

    let handle = std::thread::spawn(move || {
        while !stop_srv.load(Ordering::Relaxed) {
            match listener.accept() {
                Ok((mut stream, _)) => {
                    let _ = stream.set_nonblocking(false);
                    let mut req_buf = [0u8; 2048];
                    let _ = stream.read(&mut req_buf);
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/atom+xml\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                        atom_body.len(),
                        atom_body
                    );
                    let _ = stream.write_all(resp.as_bytes());
                    let _ = stream.flush();
                }
                Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    std::thread::sleep(std::time::Duration::from_millis(5));
                }
                Err(_) => break,
            }
        }
    });

    let feed_url = format!("http://{addr}/releases.atom");

    // 3. Enroll public feed via CLI (`--public`, zero token required!)
    let add_out = Command::new(cli_bin())
        .args([
            "--json",
            "--non-interactive",
            "--memory-credentials",
            "--config-path",
            cfg_path.to_str().expect("utf8"),
            "--data-dir",
            data_dir.to_str().expect("utf8"),
            "accounts",
            "add",
            "--forge",
            "feed",
            "--hostname",
            &feed_url,
            "--public",
        ])
        .output()
        .expect("add feed");
    assert!(
        add_out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&add_out.stderr)
    );
    let acct_json: serde_json::Value =
        serde_json::from_slice(&add_out.stdout).expect("account json");
    assert_eq!(acct_json["forge"], "feed");
    assert_eq!(acct_json["method"], "None");

    // 4. Refresh notifications & verify release entry synced
    let ref_out = Command::new(cli_bin())
        .args([
            "--json",
            "--memory-credentials",
            "--config-path",
            cfg_path.to_str().expect("utf8"),
            "--data-dir",
            data_dir.to_str().expect("utf8"),
            "notifications",
            "refresh",
            "--force",
        ])
        .output()
        .expect("refresh");
    assert!(ref_out.status.success());

    let list_out = Command::new(cli_bin())
        .args([
            "--json",
            "--memory-credentials",
            "--config-path",
            cfg_path.to_str().expect("utf8"),
            "--data-dir",
            data_dir.to_str().expect("utf8"),
            "notifications",
            "list",
            "--by-date",
        ])
        .output()
        .expect("list");
    assert!(list_out.status.success());
    let items: serde_json::Value = serde_json::from_slice(&list_out.stdout).expect("items json");
    assert_eq!(items.as_array().expect("arr").len(), 1);
    assert_eq!(items[0]["subject"]["title"], "ForgeCue v0.4.0");

    let acct_id = acct_json["id"].as_str().expect("acct id");
    verify_grouped_policy_filters_and_redaction(
        cfg_path.to_str().expect("utf8"),
        data_dir.to_str().expect("utf8"),
        acct_id,
        &addr.to_string(),
    );

    stop.store(true, Ordering::Relaxed);
    let _ = handle.join();
}

fn verify_grouped_policy_filters_and_redaction(
    cfg_path: &str,
    data_dir: &str,
    acct_id: &str,
    addr: &str,
) {
    let run_cli = |extra: &[&str]| {
        let mut args = vec![
            "--json",
            "--memory-credentials",
            "--config-path",
            cfg_path,
            "--data-dir",
            data_dir,
        ];
        args.extend_from_slice(extra);
        let out = Command::new(cli_bin()).args(args).output().expect("cli");
        assert!(
            out.status.success(),
            "stderr: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        out.stdout
    };

    // 4b. --group-by with --json returns grouped NotificationGroups
    let groups: serde_json::Value = serde_json::from_slice(&run_cli(&[
        "notifications",
        "list",
        "--group-by",
        "urgency",
    ]))
    .expect("groups json");
    assert_eq!(groups.as_array().expect("groups arr").len(), 1);
    assert_eq!(groups[0]["key"], "urgency:normal");

    // 4c. accounts capabilities, delivery-policy, and config account-filters
    let cap_json: serde_json::Value =
        serde_json::from_slice(&run_cli(&["accounts", "capabilities", acct_id])).expect("cap json");
    assert_eq!(cap_json["capabilities"]["done_semantics"], "local_dismiss");

    let dp_json: serde_json::Value = serde_json::from_slice(&run_cli(&[
        "accounts",
        "delivery-policy",
        acct_id,
        "--include-in-badge",
        "false",
        "--min-notify-urgency",
        "high",
    ]))
    .expect("dp json");
    assert_eq!(dp_json["delivery_policy"]["includeInBadge"], false);
    assert_eq!(dp_json["delivery_policy"]["minNotifyUrgency"], "high");

    let af_json: serde_json::Value = serde_json::from_slice(&run_cli(&[
        "config",
        "account-filters",
        "--account",
        acct_id,
    ]))
    .expect("af json");
    assert_eq!(af_json.as_array().expect("arr").len(), 1);
    let _ = run_cli(&["config", "account-filters", "--clear"]);

    // 5. Mark read -> returns unified JSON action field & persists local watermark in SQLite
    let read_json: serde_json::Value =
        serde_json::from_slice(&run_cli(&["notifications", "read", "--all"])).expect("read json");
    assert_eq!(read_json["action"], "read");

    let snap2: serde_json::Value =
        serde_json::from_slice(&run_cli(&["notifications", "refresh", "--force"])).expect("snap2");
    assert_eq!(snap2["unread_count"], 0);
    assert_eq!(snap2["total_count"], 0);

    // 6. Verify tokenized private URL secrets are isolated out of SQLite and CLI JSON output
    let secret_feed_url = format!("http://{addr}/feed.xml?token=super_secret_token");
    let add_secret_text = String::from_utf8_lossy(&run_cli(&[
        "--non-interactive",
        "accounts",
        "add",
        "--forge",
        "feed",
        "--hostname",
        &secret_feed_url,
        "--public",
    ]))
    .to_string();
    assert!(!add_secret_text.contains("super_secret_token"));

    let list_text = String::from_utf8_lossy(&run_cli(&["accounts", "list"])).to_string();
    assert!(!list_text.contains("super_secret_token"));

    // Confirm raw SQLite files (including WAL/SHM if present) never store the secret query token on disk
    let db_path = std::path::Path::new(data_dir).join("forgecue.sqlite");
    assert!(db_path.exists(), "expected forgecue.sqlite to exist");
    for entry in std::fs::read_dir(data_dir).expect("read data dir") {
        let path = entry.expect("dir entry").path();
        if path.is_file() {
            let bytes = std::fs::read(&path).expect("read sqlite file");
            assert!(
                !bytes
                    .windows(b"super_secret_token".len())
                    .any(|w| w == b"super_secret_token"),
                "persisted file {} must never contain tokenized URL secret",
                path.display()
            );
        }
    }

    // Because `--memory-credentials` is ephemeral across subprocesses, refreshing the secret
    // feed in a new process must fail closed with BAD_CREDENTIALS rather than falling back to
    // an insecure persisted URL; refreshing the non-secret feed account still succeeds cleanly.
    let secret_acct_json: serde_json::Value =
        serde_json::from_str(&add_secret_text).expect("secret acct json");
    let secret_acct_id = secret_acct_json["id"].as_str().expect("secret acct id");
    let refresh_err = Command::new(cli_bin())
        .args([
            "--json",
            "--memory-credentials",
            "--config-path",
            cfg_path,
            "--data-dir",
            data_dir,
            "accounts",
            "refresh",
            secret_acct_id,
        ])
        .output()
        .expect("refresh secret acct");
    assert!(!refresh_err.status.success());
    let refresh_err_text = String::from_utf8_lossy(&refresh_err.stderr);
    assert!(!refresh_err_text.contains("super_secret_token"));
    let refresh_err_json: serde_json::Value =
        serde_json::from_str(&refresh_err_text).expect("refresh err json");
    assert_eq!(refresh_err_json["error"]["kind"], "BAD_CREDENTIALS");

    let _ = run_cli(&["accounts", "remove", secret_acct_id]);
    let acct_refresh_text = String::from_utf8_lossy(&run_cli(&["accounts", "refresh"])).to_string();
    assert!(!acct_refresh_text.contains("super_secret_token"));

    let notif_refresh_text =
        String::from_utf8_lossy(&run_cli(&["notifications", "refresh", "--force"])).to_string();
    assert!(!notif_refresh_text.contains("super_secret_token"));
}

#[tokio::test]
async fn cli_wiremock_accounts_lifecycle_and_notification_actions_end_to_end() {
    use serde_json::json;
    use wiremock::matchers::{method, path, query_param};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    let server = MockServer::start().await;

    // Mock Gitea account enrollment endpoints
    Mock::given(method("GET"))
        .and(path("/api/v1/user"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "id": 42,
            "login": "gitea_dev",
            "full_name": "Gitea Dev"
        })))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/api/v1/version"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "version": "1.22.0" })))
        .mount(&server)
        .await;

    // Mock public Atom feed with two entries (supports multi-process CLI actions cleanly)
    let atom_body = r#"<?xml version="1.0" encoding="utf-8"?>
<feed xmlns="http://www.w3.org/2005/Atom">
  <id>tag:wiremock.local,2026:cli-feed</id>
  <title>CLI Wiremock Feed</title>
  <updated>2026-12-25T10:00:00Z</updated>
  <link href="https://wiremock.local/feed" rel="alternate"/>
  <entry>
    <id>item-read</id>
    <title>Item to mark read</title>
    <updated>2026-12-25T10:00:00Z</updated>
    <link href="https://wiremock.local/items/1"/>
  </entry>
  <entry>
    <id>item-done</id>
    <title>Item to mark done</title>
    <updated>2026-12-25T10:01:00Z</updated>
    <link href="https://wiremock.local/items/2"/>
  </entry>
</feed>"#;
    Mock::given(method("GET"))
        .and(path("/public.atom"))
        .respond_with(
            ResponseTemplate::new(200)
                .insert_header("content-type", "application/atom+xml")
                .set_body_string(atom_body),
        )
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/private.atom"))
        .and(query_param("token", "cli_secret_xyz"))
        .respond_with(
            ResponseTemplate::new(200)
                .insert_header("content-type", "application/atom+xml")
                .set_body_string(atom_body),
        )
        .mount(&server)
        .await;

    let tmp = TempDir::new().expect("tmp");
    let cfg_path = tmp.path().join("config.json");
    let data_dir = tmp.path().join("data");
    let cfg_str = cfg_path.to_str().expect("utf8").to_string();
    let data_str = data_dir.to_str().expect("utf8").to_string();

    let run_cli = |extra: &[&str]| {
        let mut args = vec![
            "--json",
            "--non-interactive",
            "--memory-credentials",
            "--config-path",
            cfg_str.as_str(),
            "--data-dir",
            data_str.as_str(),
        ];
        args.extend_from_slice(extra);
        Command::new(cli_bin())
            .args(args)
            .output()
            .expect("run cli")
    };

    // 1. accounts add (Gitea via wiremock + public Feed + tokenized private Feed)
    let gitea_out = run_cli(&[
        "accounts",
        "add",
        "--forge",
        "gitea",
        "--hostname",
        &server.uri(),
        "--token",
        "0123456789abcdef0123456789abcdef01234567",
    ]);
    assert!(
        gitea_out.status.success(),
        "gitea add failed: {}",
        String::from_utf8_lossy(&gitea_out.stderr)
    );
    let gitea_json: serde_json::Value =
        serde_json::from_slice(&gitea_out.stdout).expect("gitea json");
    let gitea_id = gitea_json["id"].as_str().expect("gitea id").to_string();

    let public_feed_url = format!("{}/public.atom", server.uri());
    let feed_out = run_cli(&[
        "accounts",
        "add",
        "--forge",
        "feed",
        "--hostname",
        &public_feed_url,
        "--public",
    ]);
    assert!(
        feed_out.status.success(),
        "feed add failed: {}",
        String::from_utf8_lossy(&feed_out.stderr)
    );
    let feed_json: serde_json::Value = serde_json::from_slice(&feed_out.stdout).expect("feed json");
    let feed_id = feed_json["id"].as_str().expect("feed id").to_string();

    let private_feed_url = format!("{}/private.atom?token=cli_secret_xyz", server.uri());
    let priv_out = run_cli(&[
        "accounts",
        "add",
        "--forge",
        "feed",
        "--hostname",
        &private_feed_url,
        "--public",
    ]);
    assert!(
        priv_out.status.success(),
        "private feed add failed: {}",
        String::from_utf8_lossy(&priv_out.stderr)
    );
    assert!(
        !String::from_utf8_lossy(&priv_out.stdout).contains("cli_secret_xyz"),
        "accounts add JSON must never expose tokenized URL secret"
    );
    let priv_json: serde_json::Value = serde_json::from_slice(&priv_out.stdout).expect("priv json");
    let priv_id = priv_json["id"].as_str().expect("priv id").to_string();

    // 2. accounts list & accounts set-primary
    let list_out = run_cli(&["accounts", "list"]);
    assert!(list_out.status.success());
    assert!(!String::from_utf8_lossy(&list_out.stdout).contains("cli_secret_xyz"));
    let list_json: serde_json::Value = serde_json::from_slice(&list_out.stdout).expect("list json");
    let arr = list_json.as_array().expect("accounts array");
    assert_eq!(arr.len(), 3);
    assert_eq!(arr[0]["id"], gitea_id);

    let set_primary_out = run_cli(&["accounts", "set-primary", &feed_id]);
    assert!(set_primary_out.status.success());
    let list_after_prim: serde_json::Value =
        serde_json::from_slice(&run_cli(&["accounts", "list"]).stdout).expect("list 2");
    assert_eq!(list_after_prim[0]["id"], feed_id);

    // 3. Remove Gitea & private feed accounts, leaving public feed
    assert!(run_cli(&["accounts", "remove", &gitea_id]).status.success());
    assert!(run_cli(&["accounts", "remove", &priv_id]).status.success());
    let list_after_rm: serde_json::Value =
        serde_json::from_slice(&run_cli(&["accounts", "list"]).stdout).expect("list 3");
    assert_eq!(list_after_rm.as_array().expect("arr").len(), 1);

    // 4. notifications refresh -> read -> done -> resolve (unsupported) -> unsubscribe (unsupported)
    let ref_out = run_cli(&["notifications", "refresh", "--force", "--account", &feed_id]);
    assert!(
        ref_out.status.success(),
        "refresh failed: {}",
        String::from_utf8_lossy(&ref_out.stderr)
    );
    let snap: serde_json::Value = serde_json::from_slice(&ref_out.stdout).expect("snap");
    assert_eq!(snap["total_count"], 2);

    let read_out = run_cli(&["notifications", "read", "--account", &feed_id, "item-read"]);
    assert!(read_out.status.success());
    let read_json: serde_json::Value = serde_json::from_slice(&read_out.stdout).expect("read json");
    assert_eq!(read_json["action"], "read");
    assert_eq!(read_json["succeeded"], json!(["item-read"]));

    let done_out = run_cli(&["notifications", "done", "--account", &feed_id, "item-done"]);
    assert!(done_out.status.success());
    let done_json: serde_json::Value = serde_json::from_slice(&done_out.stdout).expect("done json");
    assert_eq!(done_json["action"], "done");
    assert_eq!(done_json["succeeded"], json!(["item-done"]));

    let resolve_err = run_cli(&[
        "notifications",
        "resolve",
        "--account",
        &feed_id,
        "item-read",
    ]);
    assert!(!resolve_err.status.success());
    let resolve_err_json: serde_json::Value =
        serde_json::from_slice(&resolve_err.stderr).expect("resolve err json");
    assert_eq!(resolve_err_json["error"]["kind"], "UNSUPPORTED_CAPABILITY");

    let unsub_err = run_cli(&[
        "notifications",
        "unsubscribe",
        "--account",
        &feed_id,
        "item-read",
    ]);
    assert!(!unsub_err.status.success());
    let unsub_err_json: serde_json::Value =
        serde_json::from_slice(&unsub_err.stderr).expect("unsub err json");
    assert_eq!(unsub_err_json["error"]["kind"], "UNSUPPORTED_CAPABILITY");

    // 5. Remove final account
    assert!(run_cli(&["accounts", "remove", &feed_id]).status.success());
    let empty_list: serde_json::Value =
        serde_json::from_slice(&run_cli(&["accounts", "list"]).stdout).expect("empty list");
    assert_eq!(empty_list.as_array().expect("arr").len(), 0);
}
