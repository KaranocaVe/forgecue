//! SQLite WAL persistence with versioned migrations and corruption recovery.
//!
//! Credentials/tokens are NEVER stored in SQLite; accounts are keyed solely by
//! opaque [`AccountId`] referencing `CredentialStore`.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use chrono::{DateTime, Utc};
use forgecue_models::{Account, AccountId, CoreError, ErrorKind, Notification, Subject};
use rusqlite::{Connection, OptionalExtension, params};
use tracing::warn;

/// Latest embedded SQLite schema version.
pub const LATEST_DB_SCHEMA_VERSION: u32 = 2;

/// HTTP conditional validator and polling metadata persisted per account + query mode.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SyncCheckpoint {
    pub etag: Option<String>,
    pub last_modified: Option<String>,
    pub server_poll_interval_secs: Option<u64>,
    pub rate_limit_reset_at: Option<DateTime<Utc>>,
    pub last_synced_at: Option<DateTime<Utc>>,
}

/// Thread-safe handle to ForgeCue's local SQLite store.
///
/// Blocking SQLite operations execute inside `tokio::task::spawn_blocking` when
/// called from async contexts via [`Storage::run`].
#[derive(Clone)]
pub struct Storage {
    conn: Arc<Mutex<Connection>>,
    path: Option<PathBuf>,
}

impl std::fmt::Debug for Storage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Storage")
            .field("path", &self.path)
            .finish_non_exhaustive()
    }
}

impl Storage {
    /// Open or create a persistent SQLite database at `path`, running integrity checks
    /// and forward migrations.
    pub fn open(path: impl AsRef<Path>) -> Result<Self, CoreError> {
        let path = path.as_ref().to_path_buf();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| {
                CoreError::persistence(format!("failed to create database directory: {e}"))
            })?;
        }

        let conn = match open_and_verify(&path) {
            Ok(c) => c,
            Err(err) => {
                if path.exists() {
                    let backup = corrupt_backup_path(&path);
                    warn!(
                        db = %path.display(),
                        backup = %backup.display(),
                        error = %err,
                        "detected corrupt SQLite database; backing up and recreating"
                    );
                    let _ = std::fs::rename(&path, &backup);
                    // Remove stale WAL/SHM sidecars if present
                    let _ = std::fs::remove_file(format!("{}-wal", path.display()));
                    let _ = std::fs::remove_file(format!("{}-shm", path.display()));
                    open_and_verify(&path)?
                } else {
                    return Err(err);
                }
            }
        };

        let store = Self {
            conn: Arc::new(Mutex::new(conn)),
            path: Some(path),
        };
        store.migrate()?;
        Ok(store)
    }

    /// Open an isolated in-memory SQLite database (for tests & ephemeral SDK embeddings).
    pub fn open_in_memory() -> Result<Self, CoreError> {
        let conn = Connection::open_in_memory()
            .map_err(|e| CoreError::persistence(format!("failed to open in-memory sqlite: {e}")))?;
        configure_connection(&conn, false)?;
        let store = Self {
            conn: Arc::new(Mutex::new(conn)),
            path: None,
        };
        store.migrate()?;
        Ok(store)
    }

    /// Execute a blocking database closure off the Tokio async worker threads.
    pub async fn run<F, T>(&self, f: F) -> Result<T, CoreError>
    where
        F: FnOnce(&Storage) -> Result<T, CoreError> + Send + 'static,
        T: Send + 'static,
    {
        let this = self.clone();
        tokio::task::spawn_blocking(move || f(&this))
            .await
            .map_err(|e| CoreError::persistence(format!("storage task join failure: {e}")))?
    }

    /// Current applied schema version.
    pub fn schema_version(&self) -> Result<u32, CoreError> {
        let conn = self.lock_conn()?;
        current_schema_version(&conn)
    }

    fn lock_conn(&self) -> Result<std::sync::MutexGuard<'_, Connection>, CoreError> {
        self.conn
            .lock()
            .map_err(|_| CoreError::persistence("sqlite connection lock poisoned"))
    }

    fn migrate(&self) -> Result<(), CoreError> {
        let mut conn = self.lock_conn()?;
        run_migrations(&mut conn)
    }

    // ---- Accounts ----

    pub fn list_accounts(&self) -> Result<Vec<Account>, CoreError> {
        let conn = self.lock_conn()?;
        let mut stmt = conn
            .prepare("SELECT payload_json FROM accounts ORDER BY position ASC, created_at ASC")
            .map_err(map_sql_err)?;
        let rows = stmt
            .query_map([], |row| row.get::<_, String>(0))
            .map_err(map_sql_err)?;

        let mut accounts = Vec::new();
        for row in rows {
            let raw = row.map_err(map_sql_err)?;
            let acct: Account = serde_json::from_str(&raw)
                .map_err(|e| CoreError::persistence(format!("corrupt account json: {e}")))?;
            accounts.push(acct);
        }
        Ok(accounts)
    }

    pub fn upsert_account(&self, account: &Account) -> Result<(), CoreError> {
        let mut conn = self.lock_conn()?;
        let tx = conn.transaction().map_err(map_sql_err)?;
        let payload = serde_json::to_string(account)
            .map_err(|e| CoreError::persistence(format!("failed to serialize account: {e}")))?;
        tx.execute(
            "INSERT INTO accounts (id, forge, hostname, position, credential_generation, created_at, payload_json)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
             ON CONFLICT(id) DO UPDATE SET
                forge = excluded.forge,
                hostname = excluded.hostname,
                position = excluded.position,
                credential_generation = excluded.credential_generation,
                payload_json = excluded.payload_json",
            params![
                account.id.as_str(),
                account.forge.as_str(),
                &account.hostname,
                i64::try_from(account.position).unwrap_or(i64::MAX),
                account.credential_generation.cast_signed(),
                account.created_at.to_rfc3339(),
                payload,
            ],
        )
        .map_err(map_sql_err)?;
        tx.commit().map_err(map_sql_err)?;
        Ok(())
    }

    pub fn delete_account(&self, account_id: &AccountId) -> Result<bool, CoreError> {
        let mut conn = self.lock_conn()?;
        let tx = conn.transaction().map_err(map_sql_err)?;
        let affected = tx
            .execute(
                "DELETE FROM accounts WHERE id = ?1",
                params![account_id.as_str()],
            )
            .map_err(map_sql_err)?;
        tx.execute(
            "DELETE FROM local_account_filters WHERE account_id = ?1",
            params![account_id.as_str()],
        )
        .map_err(map_sql_err)?;
        tx.commit().map_err(map_sql_err)?;
        Ok(affected > 0)
    }

    pub fn reorder_accounts(&self, ordered_ids: &[AccountId]) -> Result<(), CoreError> {
        let mut conn = self.lock_conn()?;
        let tx = conn.transaction().map_err(map_sql_err)?;
        for (pos, id) in ordered_ids.iter().enumerate() {
            let existing: Option<String> = tx
                .query_row(
                    "SELECT payload_json FROM accounts WHERE id = ?1",
                    params![id.as_str()],
                    |r| r.get(0),
                )
                .optional()
                .map_err(map_sql_err)?;
            if let Some(raw) = existing {
                let mut acct: Account = serde_json::from_str(&raw)
                    .map_err(|e| CoreError::persistence(format!("corrupt account json: {e}")))?;
                acct.position = pos;
                let updated = serde_json::to_string(&acct)
                    .map_err(|e| CoreError::persistence(format!("serialize account: {e}")))?;
                tx.execute(
                    "UPDATE accounts SET position = ?1, payload_json = ?2 WHERE id = ?3",
                    params![i64::try_from(pos).unwrap_or(i64::MAX), updated, id.as_str()],
                )
                .map_err(map_sql_err)?;
            }
        }
        tx.commit().map_err(map_sql_err)?;
        Ok(())
    }

    // ---- Notifications ----

    pub fn replace_account_notifications(
        &self,
        account_id: &AccountId,
        notifications: &[Notification],
    ) -> Result<(), CoreError> {
        let mut conn = self.lock_conn()?;
        let tx = conn.transaction().map_err(map_sql_err)?;
        tx.execute(
            "DELETE FROM notifications WHERE account_id = ?1",
            params![account_id.as_str()],
        )
        .map_err(map_sql_err)?;

        {
            let mut stmt = tx
                .prepare(
                    "INSERT INTO notifications (account_id, notification_id, unread, updated_at, sort_order, payload_json)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                )
                .map_err(map_sql_err)?;
            for n in notifications {
                let payload = serde_json::to_string(n).map_err(|e| {
                    CoreError::persistence(format!("failed to serialize notification: {e}"))
                })?;
                stmt.execute(params![
                    account_id.as_str(),
                    &n.id,
                    i64::from(n.unread),
                    n.updated_at.to_rfc3339(),
                    n.order.cast_signed(),
                    payload,
                ])
                .map_err(map_sql_err)?;
            }
        }

        tx.commit().map_err(map_sql_err)?;
        Ok(())
    }

    pub fn load_account_notifications(
        &self,
        account_id: &AccountId,
    ) -> Result<Vec<Notification>, CoreError> {
        let conn = self.lock_conn()?;
        let mut stmt = conn
            .prepare(
                "SELECT payload_json FROM notifications
                 WHERE account_id = ?1
                 ORDER BY sort_order ASC, updated_at DESC",
            )
            .map_err(map_sql_err)?;
        let rows = stmt
            .query_map(params![account_id.as_str()], |row| row.get::<_, String>(0))
            .map_err(map_sql_err)?;

        let mut list = Vec::new();
        for row in rows {
            let raw = row.map_err(map_sql_err)?;
            let n: Notification = serde_json::from_str(&raw)
                .map_err(|e| CoreError::persistence(format!("corrupt notification json: {e}")))?;
            list.push(n);
        }
        Ok(list)
    }

    // ---- Enrichment cache ----

    pub fn load_enrichment_cache(
        &self,
        account_id: &AccountId,
    ) -> Result<HashMap<(String, String), Subject>, CoreError> {
        let conn = self.lock_conn()?;
        let mut stmt = conn
            .prepare(
                "SELECT notification_id, updated_at, subject_json
                 FROM enrichment_cache
                 WHERE account_id = ?1",
            )
            .map_err(map_sql_err)?;
        let rows = stmt
            .query_map(params![account_id.as_str()], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                ))
            })
            .map_err(map_sql_err)?;

        let mut map = HashMap::new();
        for row in rows {
            let (id, updated_at, raw) = row.map_err(map_sql_err)?;
            if let Ok(subject) = serde_json::from_str::<Subject>(&raw) {
                map.insert((id, updated_at), subject);
            }
        }
        Ok(map)
    }

    pub fn put_enrichment_entries(
        &self,
        account_id: &AccountId,
        entries: &[(String, String, Subject)],
        live_keys: &[(String, String)],
    ) -> Result<(), CoreError> {
        let mut conn = self.lock_conn()?;
        let tx = conn.transaction().map_err(map_sql_err)?;
        let now_str = Utc::now().to_rfc3339();

        {
            let mut stmt = tx
                .prepare(
                    "INSERT INTO enrichment_cache (account_id, notification_id, updated_at, subject_json, cached_at)
                     VALUES (?1, ?2, ?3, ?4, ?5)
                     ON CONFLICT(account_id, notification_id, updated_at) DO UPDATE SET
                        subject_json = excluded.subject_json,
                        cached_at = excluded.cached_at",
                )
                .map_err(map_sql_err)?;
            for (nid, updated_at, subject) in entries {
                let raw = serde_json::to_string(subject)
                    .map_err(|e| CoreError::persistence(format!("serialize subject: {e}")))?;
                stmt.execute(params![account_id.as_str(), nid, updated_at, raw, &now_str])
                    .map_err(map_sql_err)?;
            }
        }

        // Prune stale entries for this account that are no longer live
        if !live_keys.is_empty() {
            let live_set: std::collections::HashSet<(&str, &str)> = live_keys
                .iter()
                .map(|(a, b)| (a.as_str(), b.as_str()))
                .collect();
            let existing: Vec<(String, String)> = {
                let mut stmt = tx
                    .prepare(
                        "SELECT notification_id, updated_at FROM enrichment_cache WHERE account_id = ?1",
                    )
                    .map_err(map_sql_err)?;
                let rows = stmt
                    .query_map(params![account_id.as_str()], |r| {
                        Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
                    })
                    .map_err(map_sql_err)?;
                rows.collect::<Result<Vec<_>, _>>().map_err(map_sql_err)?
            };
            for (nid, updated_at) in existing {
                if !live_set.contains(&(nid.as_str(), updated_at.as_str())) {
                    tx.execute(
                        "DELETE FROM enrichment_cache
                         WHERE account_id = ?1 AND notification_id = ?2 AND updated_at = ?3",
                        params![account_id.as_str(), nid, updated_at],
                    )
                    .map_err(map_sql_err)?;
                }
            }
        }

        tx.commit().map_err(map_sql_err)?;
        Ok(())
    }

    pub fn clear_enrichment_cache(&self) -> Result<(), CoreError> {
        let conn = self.lock_conn()?;
        conn.execute("DELETE FROM enrichment_cache", [])
            .map_err(map_sql_err)?;
        Ok(())
    }

    // ---- Sync checkpoints (ETag / Last-Modified / Poll Interval) ----

    pub fn get_sync_checkpoint(
        &self,
        account_id: &AccountId,
        query_fingerprint: &str,
    ) -> Result<SyncCheckpoint, CoreError> {
        let conn = self.lock_conn()?;
        let row = conn
            .query_row(
                "SELECT etag, last_modified, server_poll_interval_secs, rate_limit_reset_at, last_synced_at
                 FROM sync_state
                 WHERE account_id = ?1 AND query_fingerprint = ?2",
                params![account_id.as_str(), query_fingerprint],
                |r| {
                    Ok((
                        r.get::<_, Option<String>>(0)?,
                        r.get::<_, Option<String>>(1)?,
                        r.get::<_, Option<i64>>(2)?,
                        r.get::<_, Option<String>>(3)?,
                        r.get::<_, Option<String>>(4)?,
                    ))
                },
            )
            .optional()
            .map_err(map_sql_err)?;

        match row {
            Some((etag, last_modified, poll_secs, reset_at, synced_at)) => Ok(SyncCheckpoint {
                etag,
                last_modified,
                server_poll_interval_secs: poll_secs.and_then(|v| u64::try_from(v).ok()),
                rate_limit_reset_at: reset_at
                    .as_deref()
                    .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
                    .map(|dt| dt.with_timezone(&Utc)),
                last_synced_at: synced_at
                    .as_deref()
                    .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
                    .map(|dt| dt.with_timezone(&Utc)),
            }),
            None => Ok(SyncCheckpoint::default()),
        }
    }

    pub fn upsert_sync_checkpoint(
        &self,
        account_id: &AccountId,
        query_fingerprint: &str,
        cp: &SyncCheckpoint,
    ) -> Result<(), CoreError> {
        let conn = self.lock_conn()?;
        conn.execute(
            "INSERT INTO sync_state (
                account_id, query_fingerprint, etag, last_modified,
                server_poll_interval_secs, rate_limit_reset_at, last_synced_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
             ON CONFLICT(account_id, query_fingerprint) DO UPDATE SET
                etag = excluded.etag,
                last_modified = excluded.last_modified,
                server_poll_interval_secs = excluded.server_poll_interval_secs,
                rate_limit_reset_at = excluded.rate_limit_reset_at,
                last_synced_at = excluded.last_synced_at",
            params![
                account_id.as_str(),
                query_fingerprint,
                &cp.etag,
                &cp.last_modified,
                cp.server_poll_interval_secs.map(u64::cast_signed),
                cp.rate_limit_reset_at.map(|d| d.to_rfc3339()),
                cp.last_synced_at.map(|d| d.to_rfc3339()),
            ],
        )
        .map_err(map_sql_err)?;
        Ok(())
    }

    // ---- Device-local account filter ----

    pub fn load_local_account_filters(&self) -> Result<Vec<AccountId>, CoreError> {
        let conn = self.lock_conn()?;
        let mut stmt = conn
            .prepare("SELECT account_id FROM local_account_filters ORDER BY account_id ASC")
            .map_err(map_sql_err)?;
        let rows = stmt
            .query_map([], |r| r.get::<_, String>(0))
            .map_err(map_sql_err)?;
        let mut ids = Vec::new();
        for row in rows {
            ids.push(AccountId::from_raw(row.map_err(map_sql_err)?));
        }
        Ok(ids)
    }

    pub fn save_local_account_filters(&self, account_ids: &[AccountId]) -> Result<(), CoreError> {
        let mut conn = self.lock_conn()?;
        let tx = conn.transaction().map_err(map_sql_err)?;
        tx.execute("DELETE FROM local_account_filters", [])
            .map_err(map_sql_err)?;
        for id in account_ids {
            tx.execute(
                "INSERT OR IGNORE INTO local_account_filters (account_id) VALUES (?1)",
                params![id.as_str()],
            )
            .map_err(map_sql_err)?;
        }
        tx.commit().map_err(map_sql_err)?;
        Ok(())
    }

    /// Clear all local persisted accounts, notifications, cache, checkpoints, and local filters.
    pub fn clear_all_data(&self) -> Result<(), CoreError> {
        let mut conn = self.lock_conn()?;
        let tx = conn.transaction().map_err(map_sql_err)?;
        tx.execute("DELETE FROM local_account_filters", [])
            .map_err(map_sql_err)?;
        tx.execute("DELETE FROM enrichment_cache", [])
            .map_err(map_sql_err)?;
        tx.execute("DELETE FROM sync_state", [])
            .map_err(map_sql_err)?;
        tx.execute("DELETE FROM notifications", [])
            .map_err(map_sql_err)?;
        tx.execute("DELETE FROM accounts", [])
            .map_err(map_sql_err)?;
        tx.commit().map_err(map_sql_err)?;
        Ok(())
    }
}

fn open_and_verify(path: &Path) -> Result<Connection, CoreError> {
    let conn = Connection::open(path)
        .map_err(|e| CoreError::persistence(format!("failed to open sqlite: {e}")))?;
    configure_connection(&conn, true)?;
    let check: String = conn
        .query_row("PRAGMA quick_check;", [], |r| r.get(0))
        .map_err(|e| CoreError::persistence(format!("sqlite integrity check failed: {e}")))?;
    if check != "ok" {
        return Err(CoreError::persistence(format!(
            "sqlite integrity check returned: {check}"
        )));
    }
    Ok(conn)
}

fn configure_connection(conn: &Connection, enable_wal: bool) -> Result<(), CoreError> {
    if enable_wal {
        conn.pragma_update(None, "journal_mode", "WAL")
            .map_err(map_sql_err)?;
        conn.pragma_update(None, "synchronous", "NORMAL")
            .map_err(map_sql_err)?;
    }
    conn.pragma_update(None, "foreign_keys", "ON")
        .map_err(map_sql_err)?;
    conn.pragma_update(None, "busy_timeout", 5000_i64)
        .map_err(map_sql_err)?;
    Ok(())
}

fn current_schema_version(conn: &Connection) -> Result<u32, CoreError> {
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

fn run_migrations(conn: &mut Connection) -> Result<(), CoreError> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS schema_migrations (
            version INTEGER PRIMARY KEY NOT NULL,
            applied_at TEXT NOT NULL
        );",
    )
    .map_err(map_sql_err)?;

    let current = current_schema_version(conn)?;
    if current > LATEST_DB_SCHEMA_VERSION {
        return Err(CoreError::new(
            ErrorKind::Persistence,
            format!(
                "database schema version {current} is newer than supported version {LATEST_DB_SCHEMA_VERSION}"
            ),
        ));
    }

    if current < 1 {
        let tx = conn.transaction().map_err(map_sql_err)?;
        tx.execute_batch(MIGRATION_V1).map_err(map_sql_err)?;
        tx.execute(
            "INSERT INTO schema_migrations (version, applied_at) VALUES (1, ?1)",
            params![Utc::now().to_rfc3339()],
        )
        .map_err(map_sql_err)?;
        tx.commit().map_err(map_sql_err)?;
    }

    if current < 2 {
        let tx = conn.transaction().map_err(map_sql_err)?;
        tx.execute_batch(MIGRATION_V2).map_err(map_sql_err)?;
        tx.execute(
            "INSERT INTO schema_migrations (version, applied_at) VALUES (2, ?1)",
            params![Utc::now().to_rfc3339()],
        )
        .map_err(map_sql_err)?;
        tx.commit().map_err(map_sql_err)?;
    }

    Ok(())
}

const MIGRATION_V1: &str = r"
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

fn corrupt_backup_path(path: &Path) -> PathBuf {
    let ts = Utc::now().format("%Y%m%dT%H%M%SZ");
    PathBuf::from(format!("{}.corrupt.{ts}", path.display()))
}

#[allow(clippy::needless_pass_by_value)]
fn map_sql_err(err: rusqlite::Error) -> CoreError {
    CoreError::persistence(format!("sqlite error: {err}"))
}

#[cfg(test)]
mod tests {
    use forgecue_models::{
        AuthMethod, AuthenticatedUser, ForgeKind, NotificationReason, PlatformKind, Repository,
        RepositoryOwner, SubjectType, UserType,
    };
    use tempfile::TempDir;
    use url::Url;

    use super::*;

    fn sample_account(id_suffix: &str) -> Account {
        Account {
            id: AccountId::generate(
                ForgeKind::GitHub,
                "github.com",
                id_suffix,
                AuthMethod::PersonalAccessToken,
            ),
            forge: ForgeKind::GitHub,
            method: AuthMethod::PersonalAccessToken,
            platform: PlatformKind::GitHubCloud,
            hostname: "github.com".to_string(),
            version: Some("latest".to_string()),
            client_id: None,
            username: None,
            cli_identity: None,
            user: AuthenticatedUser {
                id: id_suffix.to_string(),
                login: format!("user_{id_suffix}"),
                name: Some("Test User".to_string()),
                avatar_url: None,
            },
            scopes: vec!["notifications".to_string(), "read:user".to_string()],
            credential_generation: 1,
            position: 0,
            created_at: Utc::now(),
            last_refreshed_at: None,
        }
    }

    #[test]
    fn migration_v1_to_v2_preserves_existing_accounts_and_notifications() {
        let dir = TempDir::new().expect("tempdir");
        let db_path = dir.path().join("upgrade.sqlite");

        // Manually seed a v1 database
        {
            let conn = Connection::open(&db_path).expect("open v1");
            conn.execute_batch(
                "CREATE TABLE schema_migrations (version INTEGER PRIMARY KEY, applied_at TEXT);",
            )
            .expect("migrations table");
            conn.execute_batch(MIGRATION_V1).expect("v1 schema");
            conn.execute(
                "INSERT INTO schema_migrations (version, applied_at) VALUES (1, '2026-01-01T00:00:00Z')",
                [],
            )
            .expect("record v1");
            let acct = sample_account("42");
            let json = serde_json::to_string(&acct).expect("json");
            conn.execute(
                "INSERT INTO accounts (id, forge, hostname, position, credential_generation, created_at, payload_json)
                 VALUES (?1, 'github', 'github.com', 0, 1, '2026-01-01T00:00:00Z', ?2)",
                params![acct.id.as_str(), json],
            )
            .expect("seed account");
        }

        // Open via Storage -> upgrades to v2 seamlessly
        let storage = Storage::open(&db_path).expect("upgrade open");
        assert_eq!(
            storage.schema_version().expect("ver"),
            LATEST_DB_SCHEMA_VERSION
        );
        let accounts = storage.list_accounts().expect("accounts");
        assert_eq!(accounts.len(), 1);
        assert_eq!(accounts[0].user.id, "42");

        // v2 table works immediately
        storage
            .save_local_account_filters(&[accounts[0].id.clone()])
            .expect("save filters");
        assert_eq!(
            storage.load_local_account_filters().expect("load filters"),
            vec![accounts[0].id.clone()]
        );
    }

    #[test]
    fn corrupt_database_is_backed_up_and_recovered() {
        let dir = TempDir::new().expect("tempdir");
        let db_path = dir.path().join("corrupt.sqlite");
        std::fs::write(&db_path, b"this is definitely not a valid sqlite database").expect("write");

        let storage = Storage::open(&db_path).expect("recover corrupt db");
        assert_eq!(
            storage.schema_version().expect("ver"),
            LATEST_DB_SCHEMA_VERSION
        );
        assert_eq!(storage.list_accounts().expect("empty").len(), 0);

        let has_backup = std::fs::read_dir(dir.path())
            .expect("readdir")
            .filter_map(Result::ok)
            .any(|e| e.file_name().to_string_lossy().contains(".corrupt."));
        assert!(has_backup);
    }

    #[test]
    fn cascade_delete_removes_account_notifications_and_checkpoints() {
        let storage = Storage::open_in_memory().expect("mem");
        let acct = sample_account("99");
        storage.upsert_account(&acct).expect("upsert");

        let n = Notification {
            id: "thread-1".to_string(),
            account_id: acct.id.clone(),
            forge: ForgeKind::GitHub,
            unread: true,
            updated_at: Utc::now(),
            reason: NotificationReason::Mention,
            subject: Subject::base("Hello", SubjectType::Issue, None, None),
            repository: Repository {
                name: "repo".to_string(),
                full_name: "org/repo".to_string(),
                html_url: Url::parse("https://github.com/org/repo").expect("url"),
                owner: RepositoryOwner {
                    login: "org".to_string(),
                    avatar_url: None,
                    user_type: UserType::Organization,
                },
            },
            order: 0,
            forge_metadata: None,
        };
        storage
            .replace_account_notifications(&acct.id, &[n])
            .expect("save notif");
        storage
            .upsert_sync_checkpoint(
                &acct.id,
                "default",
                &SyncCheckpoint {
                    etag: Some("\"abc\"".to_string()),
                    server_poll_interval_secs: Some(90),
                    ..SyncCheckpoint::default()
                },
            )
            .expect("save cp");

        assert_eq!(
            storage
                .load_account_notifications(&acct.id)
                .expect("load")
                .len(),
            1
        );
        assert!(storage.delete_account(&acct.id).expect("delete"));
        assert_eq!(
            storage
                .load_account_notifications(&acct.id)
                .expect("empty")
                .len(),
            0
        );
        assert!(
            storage
                .get_sync_checkpoint(&acct.id, "default")
                .expect("empty cp")
                .etag
                .is_none()
        );
    }
}
