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
