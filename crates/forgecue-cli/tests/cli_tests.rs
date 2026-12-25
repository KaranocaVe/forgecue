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

    // 2. `--json config path` emits valid JSON object
    let cfg_path = tmp.path().join("cfg.json");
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

    // 5. Mark read -> persists local watermark in SQLite -> force refresh stays empty!
    let read_out = Command::new(cli_bin())
        .args([
            "--json",
            "--memory-credentials",
            "--config-path",
            cfg_path.to_str().expect("utf8"),
            "--data-dir",
            data_dir.to_str().expect("utf8"),
            "notifications",
            "read",
            "--all",
        ])
        .output()
        .expect("read all");
    assert!(read_out.status.success());

    let second_refresh_out = Command::new(cli_bin())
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
        .expect("refresh 2");
    assert!(second_refresh_out.status.success());
    let snap2: serde_json::Value =
        serde_json::from_slice(&second_refresh_out.stdout).expect("snap2");
    assert_eq!(snap2["unread_count"], 0);
    assert_eq!(snap2["total_count"], 0);

    stop.store(true, Ordering::Relaxed);
    let _ = handle.join();
}
