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
