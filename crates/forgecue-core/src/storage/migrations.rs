//! Versioned SQLite schema migrations executed under `IMMEDIATE` transactions.

use chrono::Utc;
use forgecue_models::{CoreError, ErrorKind};
use rusqlite::{Connection, TransactionBehavior, params};

use super::map_sql_err;

/// Latest embedded SQLite schema version.
pub const LATEST_DB_SCHEMA_VERSION: u32 = 4;

pub(super) fn current_schema_version(conn: &Connection) -> Result<u32, CoreError> {
    let has_table: bool = conn
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'schema_migrations')",
            [],
            |r| r.get(0),
        )
        .map_err(map_sql_err)?;
    if !has_table {
        return Ok(0);
    }
    let version: Option<u32> = conn
        .query_row("SELECT MAX(version) FROM schema_migrations", [], |r| {
            r.get(0)
        })
        .map_err(map_sql_err)?;
    Ok(version.unwrap_or(0))
}

pub(super) fn run_migrations(conn: &mut Connection) -> Result<(), CoreError> {
    // Execute schema table bootstrap and all pending migration steps inside a single
    // IMMEDIATE transaction so two Engine instances opening a fresh DB concurrently
    // serialize cleanly without racing on `CREATE TABLE`.
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(map_sql_err)?;

    tx.execute_batch(
        "CREATE TABLE IF NOT EXISTS schema_migrations (
            version INTEGER PRIMARY KEY NOT NULL,
            applied_at TEXT NOT NULL
        );",
    )
    .map_err(map_sql_err)?;

    let current: u32 = tx
        .query_row("SELECT MAX(version) FROM schema_migrations", [], |r| {
            r.get::<_, Option<u32>>(0)
        })
        .map_err(map_sql_err)?
        .unwrap_or(0);

    if current > LATEST_DB_SCHEMA_VERSION {
        return Err(CoreError::new(
            ErrorKind::Persistence,
            format!(
                "database schema version {current} is newer than supported version {LATEST_DB_SCHEMA_VERSION}"
            ),
        ));
    }

    let steps: [(u32, &str); 4] = [
        (1, MIGRATION_V1),
        (2, MIGRATION_V2),
        (3, MIGRATION_V3),
        (4, MIGRATION_V4),
    ];
    for (version, sql) in steps {
        if current < version {
            tx.execute_batch(sql).map_err(map_sql_err)?;
            tx.execute(
                "INSERT INTO schema_migrations (version, applied_at) VALUES (?1, ?2)",
                params![version, Utc::now().to_rfc3339()],
            )
            .map_err(map_sql_err)?;
        }
    }

    tx.commit().map_err(map_sql_err)?;
    Ok(())
}

pub(super) const MIGRATION_V1: &str = r"
CREATE TABLE accounts (
    id TEXT PRIMARY KEY NOT NULL,
    forge TEXT NOT NULL,
    hostname TEXT NOT NULL,
    position INTEGER NOT NULL DEFAULT 0,
    credential_generation INTEGER NOT NULL DEFAULT 1,
    created_at TEXT NOT NULL,
    payload_json TEXT NOT NULL
);

CREATE TABLE notifications (
    account_id TEXT NOT NULL,
    notification_id TEXT NOT NULL,
    unread INTEGER NOT NULL,
    updated_at TEXT NOT NULL,
    sort_order INTEGER NOT NULL DEFAULT 0,
    payload_json TEXT NOT NULL,
    PRIMARY KEY (account_id, notification_id),
    FOREIGN KEY (account_id) REFERENCES accounts(id) ON DELETE CASCADE
);

CREATE TABLE enrichment_cache (
    account_id TEXT NOT NULL,
    notification_id TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    subject_json TEXT NOT NULL,
    cached_at TEXT NOT NULL,
    PRIMARY KEY (account_id, notification_id, updated_at),
    FOREIGN KEY (account_id) REFERENCES accounts(id) ON DELETE CASCADE
);

CREATE TABLE sync_state (
    account_id TEXT NOT NULL,
    query_fingerprint TEXT NOT NULL,
    etag TEXT,
    last_modified TEXT,
    server_poll_interval_secs INTEGER,
    rate_limit_reset_at TEXT,
    last_synced_at TEXT,
    PRIMARY KEY (account_id, query_fingerprint),
    FOREIGN KEY (account_id) REFERENCES accounts(id) ON DELETE CASCADE
);
";

const MIGRATION_V2: &str = r"
CREATE TABLE local_account_filters (
    account_id TEXT PRIMARY KEY NOT NULL
);

CREATE INDEX idx_notifications_account_updated
    ON notifications (account_id, updated_at DESC);
";

const MIGRATION_V3: &str = r"
CREATE INDEX IF NOT EXISTS idx_notifications_account_order
    ON notifications (account_id, sort_order ASC, updated_at DESC);

CREATE TABLE local_account_filters_v3 (
    account_id TEXT PRIMARY KEY NOT NULL,
    FOREIGN KEY (account_id) REFERENCES accounts(id) ON DELETE CASCADE
);

INSERT OR IGNORE INTO local_account_filters_v3 (account_id)
    SELECT f.account_id FROM local_account_filters f
    INNER JOIN accounts a ON a.id = f.account_id;

DROP TABLE local_account_filters;
ALTER TABLE local_account_filters_v3 RENAME TO local_account_filters;
";

const MIGRATION_V4: &str = r"
CREATE TABLE local_watermarks (
    account_id TEXT NOT NULL,
    notification_id TEXT NOT NULL,
    read_updated_at TEXT,
    dismissed_updated_at TEXT,
    recorded_at TEXT NOT NULL,
    PRIMARY KEY (account_id, notification_id),
    FOREIGN KEY (account_id) REFERENCES accounts(id) ON DELETE CASCADE
);

CREATE INDEX idx_local_watermarks_account_recorded
    ON local_watermarks (account_id, recorded_at DESC);
";
