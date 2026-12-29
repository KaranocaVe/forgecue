//! SQLite WAL persistence with versioned migrations and corruption recovery.
//!
//! Credentials/tokens are NEVER stored in SQLite; accounts are keyed solely by
//! opaque [`AccountId`] referencing `CredentialStore`.

mod migrations;

use std::collections::{HashMap, HashSet};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use chrono::{DateTime, Utc};
use forgecue_models::{Account, AccountId, CoreError, Notification, Subject};
use rusqlite::{Connection, ErrorCode, OptionalExtension, TransactionBehavior, params};
use tracing::warn;

pub use migrations::LATEST_DB_SCHEMA_VERSION;
use migrations::{current_schema_version, run_migrations};

/// HTTP conditional validator and polling metadata persisted per account + query mode.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SyncCheckpoint {
    pub etag: Option<String>,
    pub last_modified: Option<String>,
    pub server_poll_interval_secs: Option<u64>,
    pub rate_limit_reset_at: Option<DateTime<Utc>>,
    pub last_synced_at: Option<DateTime<Utc>>,
}

/// Per-item local read/dismiss watermarks for sources without server-side read bits.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LocalWatermark {
    pub read_updated_at: Option<DateTime<Utc>>,
    pub dismissed_updated_at: Option<DateTime<Utc>>,
}

/// Monotonic update record applied to a single item's [`LocalWatermark`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalWatermarkUpdate {
    pub notification_id: String,
    pub read_updated_at: Option<DateTime<Utc>>,
    pub dismissed_updated_at: Option<DateTime<Utc>>,
}

/// Maximum number of local watermark entries retained per account.
const MAX_LOCAL_WATERMARKS_PER_ACCOUNT: i64 = 5_000;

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

enum OpenDbError {
    Corrupt(String),
    Other(CoreError),
}

impl Storage {
    /// Open or create a persistent SQLite database at `path`, running integrity checks
    /// and forward migrations. Only genuine SQLite corruption triggers backup + recreate;
    /// transient locks (`SQLITE_BUSY`) or permission errors propagate without touching disk.
    pub fn open(path: impl AsRef<Path>) -> Result<Self, CoreError> {
        let path = path.as_ref().to_path_buf();
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            #[cfg(unix)]
            let existed = parent.exists();
            std::fs::create_dir_all(parent).map_err(|e| {
                CoreError::persistence(format!("failed to create database directory: {e}"))
            })?;
            #[cfg(unix)]
            if !existed {
                use std::os::unix::fs::PermissionsExt;
                let _ = std::fs::set_permissions(parent, std::fs::Permissions::from_mode(0o700));
            }
        }

        let conn = match open_and_verify(&path) {
            Ok(c) => c,
            Err(OpenDbError::Corrupt(reason)) if path.exists() => {
                let backup = corrupt_backup_path(&path);
                warn!(
                    db = %path.display(),
                    backup = %backup.display(),
                    reason = %reason,
                    "detected corrupt SQLite database; backing up and recreating"
                );
                let _ = std::fs::rename(&path, &backup);
                let _ = std::fs::remove_file(append_os_suffix(&path, "-wal"));
                let _ = std::fs::remove_file(append_os_suffix(&path, "-shm"));
                open_and_verify(&path).map_err(|e| match e {
                    OpenDbError::Corrupt(msg) => {
                        CoreError::persistence(format!("recreated sqlite db still invalid: {msg}"))
                    }
                    OpenDbError::Other(err) => err,
                })?
            }
            Err(OpenDbError::Corrupt(reason)) => {
                return Err(CoreError::persistence(format!(
                    "sqlite database integrity failure: {reason}"
                )));
            }
            Err(OpenDbError::Other(err)) => return Err(err),
        };

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
        }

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
        configure_connection(&conn, false).map_err(|e| match e {
            OpenDbError::Corrupt(msg) => CoreError::persistence(msg),
            OpenDbError::Other(err) => err,
        })?;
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
        let raw_rows: Vec<String> = {
            let conn = self.lock_conn()?;
            let mut stmt = conn
                .prepare("SELECT payload_json FROM accounts ORDER BY position ASC, created_at ASC")
                .map_err(map_sql_err)?;
            let rows = stmt
                .query_map([], |row| row.get::<_, String>(0))
                .map_err(map_sql_err)?;
            rows.collect::<Result<Vec<_>, _>>().map_err(map_sql_err)?
        };

        let mut accounts = Vec::with_capacity(raw_rows.len());
        for raw in raw_rows {
            let acct: Account = serde_json::from_str(&raw)
                .map_err(|e| CoreError::persistence(format!("corrupt account json: {e}")))?;
            accounts.push(acct);
        }
        Ok(accounts)
    }

    pub fn upsert_account(&self, account: &Account) -> Result<(), CoreError> {
        let payload = serde_json::to_string(account)
            .map_err(|e| CoreError::persistence(format!("failed to serialize account: {e}")))?;
        let created_at = account.created_at.to_rfc3339();
        let pos = i64::try_from(account.position).unwrap_or(i64::MAX);
        let cred_gen = account.credential_generation.cast_signed();

        let mut conn = self.lock_conn()?;
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(map_sql_err)?;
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
                pos,
                cred_gen,
                created_at,
                payload,
            ],
        )
        .map_err(map_sql_err)?;
        tx.commit().map_err(map_sql_err)?;
        Ok(())
    }

    pub fn delete_account(&self, account_id: &AccountId) -> Result<bool, CoreError> {
        let mut conn = self.lock_conn()?;
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(map_sql_err)?;
        let affected = tx
            .execute(
                "DELETE FROM accounts WHERE id = ?1",
                params![account_id.as_str()],
            )
            .map_err(map_sql_err)?;
        tx.commit().map_err(map_sql_err)?;
        Ok(affected > 0)
    }

    pub fn reorder_accounts(&self, ordered_ids: &[AccountId]) -> Result<(), CoreError> {
        let mut conn = self.lock_conn()?;
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(map_sql_err)?;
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
        // Pre-serialize outside the SQLite lock to minimize contention.
        let mut serialized = Vec::with_capacity(notifications.len());
        for n in notifications {
            let payload = serde_json::to_string(n).map_err(|e| {
                CoreError::persistence(format!("failed to serialize notification: {e}"))
            })?;
            serialized.push((
                n.id.as_str(),
                i64::from(n.unread),
                n.updated_at.to_rfc3339(),
                n.order.cast_signed(),
                payload,
            ));
        }

        let mut conn = self.lock_conn()?;
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(map_sql_err)?;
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
            for (nid, unread, updated_at, order, payload) in serialized {
                stmt.execute(params![
                    account_id.as_str(),
                    nid,
                    unread,
                    updated_at,
                    order,
                    payload,
                ])
                .map_err(map_sql_err)?;
            }
        }

        tx.commit().map_err(map_sql_err)?;
        Ok(())
    }

    /// Update only the `unread` bit and `payload_json` for specific notifications on an account
    /// (avoids full-account `DELETE + INSERT` rewrites on single-item read actions).
    pub fn update_notifications_unread(
        &self,
        account_id: &AccountId,
        notifications: &[Notification],
    ) -> Result<usize, CoreError> {
        if notifications.is_empty() {
            return Ok(0);
        }
        let mut serialized = Vec::with_capacity(notifications.len());
        for n in notifications {
            let payload = serde_json::to_string(n).map_err(|e| {
                CoreError::persistence(format!("failed to serialize notification: {e}"))
            })?;
            serialized.push((n.id.as_str(), i64::from(n.unread), payload));
        }

        let mut conn = self.lock_conn()?;
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(map_sql_err)?;
        let mut updated = 0usize;
        {
            let mut stmt = tx
                .prepare_cached(
                    "UPDATE notifications
                     SET unread = ?3, payload_json = ?4
                     WHERE account_id = ?1 AND notification_id = ?2",
                )
                .map_err(map_sql_err)?;
            for (nid, unread, payload) in serialized {
                updated += stmt
                    .execute(params![account_id.as_str(), nid, unread, payload])
                    .map_err(map_sql_err)?;
            }
        }
        tx.commit().map_err(map_sql_err)?;
        Ok(updated)
    }

    /// Delete specific notifications by ID for an account without rewriting unrelated rows.
    pub fn delete_notifications_by_ids(
        &self,
        account_id: &AccountId,
        notification_ids: &[String],
    ) -> Result<usize, CoreError> {
        if notification_ids.is_empty() {
            return Ok(0);
        }
        let mut conn = self.lock_conn()?;
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(map_sql_err)?;
        let mut deleted = 0usize;
        {
            let mut stmt = tx
                .prepare_cached(
                    "DELETE FROM notifications
                     WHERE account_id = ?1 AND notification_id = ?2",
                )
                .map_err(map_sql_err)?;
            for nid in notification_ids {
                deleted += stmt
                    .execute(params![account_id.as_str(), nid.as_str()])
                    .map_err(map_sql_err)?;
            }
        }
        tx.commit().map_err(map_sql_err)?;
        Ok(deleted)
    }

    pub fn load_account_notifications(
        &self,
        account_id: &AccountId,
    ) -> Result<Vec<Notification>, CoreError> {
        let raw_rows: Vec<String> = {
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
            rows.collect::<Result<Vec<_>, _>>().map_err(map_sql_err)?
        };

        let mut list = Vec::with_capacity(raw_rows.len());
        for raw in raw_rows {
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
        let raw_rows: Vec<(String, String, String)> = {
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
            rows.collect::<Result<Vec<_>, _>>().map_err(map_sql_err)?
        };

        let mut map = HashMap::with_capacity(raw_rows.len());
        for (id, updated_at, raw) in raw_rows {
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
        let mut serialized = Vec::with_capacity(entries.len());
        for (nid, updated_at, subject) in entries {
            let raw = serde_json::to_string(subject)
                .map_err(|e| CoreError::persistence(format!("serialize subject: {e}")))?;
            serialized.push((nid.as_str(), updated_at.as_str(), raw));
        }
        let now_str = Utc::now().to_rfc3339();

        let mut conn = self.lock_conn()?;
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(map_sql_err)?;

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
            for (nid, updated_at, raw) in serialized {
                stmt.execute(params![account_id.as_str(), nid, updated_at, raw, &now_str])
                    .map_err(map_sql_err)?;
            }
        }

        // Prune stale entries for this account that are no longer live
        if !live_keys.is_empty() {
            let live_set: HashSet<(&str, &str)> = live_keys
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
            let mut del_stmt = tx
                .prepare(
                    "DELETE FROM enrichment_cache
                     WHERE account_id = ?1 AND notification_id = ?2 AND updated_at = ?3",
                )
                .map_err(map_sql_err)?;
            for (nid, updated_at) in existing {
                if !live_set.contains(&(nid.as_str(), updated_at.as_str())) {
                    del_stmt
                        .execute(params![account_id.as_str(), nid, updated_at])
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

    /// Hydrate maximum persisted `X-Poll-Interval` per account on startup so the scheduler
    /// honors server-requested minimum intervals immediately after restart.
    pub fn load_server_poll_intervals(&self) -> Result<HashMap<AccountId, u64>, CoreError> {
        let conn = self.lock_conn()?;
        let mut stmt = conn
            .prepare(
                "SELECT account_id, MAX(server_poll_interval_secs)
                 FROM sync_state
                 WHERE server_poll_interval_secs IS NOT NULL AND server_poll_interval_secs > 0
                 GROUP BY account_id",
            )
            .map_err(map_sql_err)?;
        let rows = stmt
            .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))
            .map_err(map_sql_err)?;
        let mut map = HashMap::new();
        for row in rows {
            let (aid, secs) = row.map_err(map_sql_err)?;
            if let Ok(u) = u64::try_from(secs)
                && u > 0
            {
                map.insert(AccountId::from_raw(aid), u);
            }
        }
        Ok(map)
    }

    // ---- Local read/dismiss watermarks (for LocalWatermark & hybrid sources) ----

    pub fn load_local_watermarks(
        &self,
        account_id: &AccountId,
    ) -> Result<HashMap<String, LocalWatermark>, CoreError> {
        let raw_rows: Vec<(String, Option<String>, Option<String>)> = {
            let conn = self.lock_conn()?;
            let mut stmt = conn
                .prepare(
                    "SELECT notification_id, read_updated_at, dismissed_updated_at
                     FROM local_watermarks
                     WHERE account_id = ?1",
                )
                .map_err(map_sql_err)?;
            let rows = stmt
                .query_map(params![account_id.as_str()], |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, Option<String>>(1)?,
                        r.get::<_, Option<String>>(2)?,
                    ))
                })
                .map_err(map_sql_err)?;
            rows.collect::<Result<Vec<_>, _>>().map_err(map_sql_err)?
        };

        let mut map = HashMap::with_capacity(raw_rows.len());
        for (nid, read_raw, dismissed_raw) in raw_rows {
            let read_updated_at = read_raw
                .as_deref()
                .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
                .map(|dt| dt.with_timezone(&Utc));
            let dismissed_updated_at = dismissed_raw
                .as_deref()
                .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
                .map(|dt| dt.with_timezone(&Utc));
            map.insert(
                nid,
                LocalWatermark {
                    read_updated_at,
                    dismissed_updated_at,
                },
            );
        }
        Ok(map)
    }

    /// Monotonically advance local read/dismiss watermarks for an account (never moves backward).
    pub fn upsert_local_watermarks(
        &self,
        account_id: &AccountId,
        updates: &[LocalWatermarkUpdate],
        recorded_at: DateTime<Utc>,
    ) -> Result<(), CoreError> {
        if updates.is_empty() {
            return Ok(());
        }
        let recorded_str = recorded_at.to_rfc3339();
        let mut conn = self.lock_conn()?;
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(map_sql_err)?;

        {
            let mut select_stmt = tx
                .prepare_cached(
                    "SELECT read_updated_at, dismissed_updated_at
                     FROM local_watermarks
                     WHERE account_id = ?1 AND notification_id = ?2",
                )
                .map_err(map_sql_err)?;
            let mut upsert_stmt = tx
                .prepare_cached(
                    "INSERT INTO local_watermarks (
                        account_id, notification_id, read_updated_at, dismissed_updated_at, recorded_at
                     ) VALUES (?1, ?2, ?3, ?4, ?5)
                     ON CONFLICT(account_id, notification_id) DO UPDATE SET
                        read_updated_at = excluded.read_updated_at,
                        dismissed_updated_at = excluded.dismissed_updated_at,
                        recorded_at = excluded.recorded_at",
                )
                .map_err(map_sql_err)?;

            for update in updates {
                let nid = update.notification_id.as_str();
                let existing: Option<(Option<String>, Option<String>)> = select_stmt
                    .query_row(params![account_id.as_str(), nid], |r| {
                        Ok((r.get(0)?, r.get(1)?))
                    })
                    .optional()
                    .map_err(map_sql_err)?;

                let (prev_read, prev_dismissed) = match existing {
                    Some((r, d)) => (
                        r.as_deref()
                            .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
                            .map(|dt| dt.with_timezone(&Utc)),
                        d.as_deref()
                            .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
                            .map(|dt| dt.with_timezone(&Utc)),
                    ),
                    None => (None, None),
                };

                let merged_read = max_opt_dt(prev_read, update.read_updated_at);
                let merged_dismissed = max_opt_dt(prev_dismissed, update.dismissed_updated_at);

                upsert_stmt
                    .execute(params![
                        account_id.as_str(),
                        nid,
                        merged_read.map(|d| d.to_rfc3339()),
                        merged_dismissed.map(|d| d.to_rfc3339()),
                        &recorded_str,
                    ])
                    .map_err(map_sql_err)?;
            }
        }

        // Keep per-account watermark table bounded to prevent unbounded growth on noisy feeds.
        tx.execute(
            "DELETE FROM local_watermarks
             WHERE account_id = ?1
               AND notification_id NOT IN (
                   SELECT notification_id FROM local_watermarks
                   WHERE account_id = ?1
                   ORDER BY recorded_at DESC
                   LIMIT ?2
               )",
            params![account_id.as_str(), MAX_LOCAL_WATERMARKS_PER_ACCOUNT],
        )
        .map_err(map_sql_err)?;

        tx.commit().map_err(map_sql_err)?;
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
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(map_sql_err)?;
        tx.execute("DELETE FROM local_account_filters", [])
            .map_err(map_sql_err)?;
        {
            let mut stmt = tx
                .prepare("INSERT OR IGNORE INTO local_account_filters (account_id) VALUES (?1)")
                .map_err(map_sql_err)?;
            for id in account_ids {
                stmt.execute(params![id.as_str()]).map_err(map_sql_err)?;
            }
        }
        tx.commit().map_err(map_sql_err)?;
        Ok(())
    }

    /// Clear all local persisted accounts, notifications, cache, checkpoints, and local filters.
    pub fn clear_all_data(&self) -> Result<(), CoreError> {
        let mut conn = self.lock_conn()?;
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(map_sql_err)?;
        tx.execute("DELETE FROM local_watermarks", [])
            .map_err(map_sql_err)?;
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

fn is_corruption_error(err: &rusqlite::Error) -> bool {
    matches!(
        err.sqlite_error_code(),
        Some(ErrorCode::DatabaseCorrupt | ErrorCode::NotADatabase)
    )
}

#[allow(clippy::needless_pass_by_value)]
fn classify_open_sql_err(context: &str, err: rusqlite::Error) -> OpenDbError {
    if is_corruption_error(&err) {
        OpenDbError::Corrupt(format!("{context}: {err}"))
    } else {
        OpenDbError::Other(CoreError::persistence(format!("{context}: {err}")))
    }
}

fn open_and_verify(path: &Path) -> Result<Connection, OpenDbError> {
    let conn = Connection::open(path).map_err(|e| classify_open_sql_err("open sqlite", e))?;
    configure_connection(&conn, true)?;
    let check: String = conn
        .query_row("PRAGMA quick_check;", [], |r| r.get(0))
        .map_err(|e| classify_open_sql_err("sqlite quick_check", e))?;
    if check != "ok" {
        return Err(OpenDbError::Corrupt(format!(
            "sqlite quick_check returned: {check}"
        )));
    }
    Ok(conn)
}

fn configure_connection(conn: &Connection, enable_wal: bool) -> Result<(), OpenDbError> {
    // Configure busy_timeout FIRST so journal_mode = WAL waits cleanly for concurrent readers/writers
    // instead of failing immediately with SQLITE_BUSY.
    conn.pragma_update(None, "busy_timeout", 5000_i64)
        .map_err(|e| classify_open_sql_err("pragma busy_timeout", e))?;
    conn.pragma_update(None, "foreign_keys", "ON")
        .map_err(|e| classify_open_sql_err("pragma foreign_keys", e))?;
    if enable_wal {
        // SQLite may return SQLITE_BUSY immediately (bypassing busy_timeout) when two
        // connections concurrently transition a brand-new DB into WAL mode.
        let mut last_err = None;
        for attempt in 0..25 {
            match conn.pragma_update(None, "journal_mode", "WAL") {
                Ok(()) => {
                    last_err = None;
                    break;
                }
                Err(e)
                    if matches!(
                        e.sqlite_error_code(),
                        Some(ErrorCode::DatabaseBusy | ErrorCode::DatabaseLocked)
                    ) && attempt < 24 =>
                {
                    last_err = Some(e);
                    std::thread::sleep(std::time::Duration::from_millis(10));
                }
                Err(e) => {
                    last_err = Some(e);
                    break;
                }
            }
        }
        if let Some(e) = last_err {
            return Err(classify_open_sql_err("pragma journal_mode", e));
        }
        conn.pragma_update(None, "synchronous", "NORMAL")
            .map_err(|e| classify_open_sql_err("pragma synchronous", e))?;
    }
    Ok(())
}

fn append_os_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut os = OsString::from(path.as_os_str());
    os.push(suffix);
    PathBuf::from(os)
}

fn corrupt_backup_path(path: &Path) -> PathBuf {
    let ts = Utc::now().format("%Y%m%dT%H%M%SZ");
    append_os_suffix(path, &format!(".corrupt.{ts}"))
}

#[allow(clippy::needless_pass_by_value)]
pub(super) fn map_sql_err(err: rusqlite::Error) -> CoreError {
    CoreError::persistence(format!("sqlite error: {err}"))
}

fn max_opt_dt(a: Option<DateTime<Utc>>, b: Option<DateTime<Utc>>) -> Option<DateTime<Utc>> {
    match (a, b) {
        (Some(x), Some(y)) => Some(x.max(y)),
        (Some(x), None) => Some(x),
        (None, Some(y)) => Some(y),
        (None, None) => None,
    }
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
                &ForgeKind::GitHub,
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
            delivery_policy: None,
        }
    }

    #[test]
    fn migration_v1_to_latest_preserves_existing_accounts_and_filters_fk() {
        let dir = TempDir::new().expect("tempdir");
        let db_path = dir.path().join("upgrade.sqlite");

        // Manually seed a v1 database
        {
            let conn = Connection::open(&db_path).expect("open v1");
            conn.execute_batch(
                "CREATE TABLE schema_migrations (version INTEGER PRIMARY KEY, applied_at TEXT);",
            )
            .expect("migrations table");
            conn.execute_batch(migrations::MIGRATION_V1)
                .expect("v1 schema");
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

        // Open via Storage -> upgrades seamlessly to latest schema (v4)
        let storage = Storage::open(&db_path).expect("upgrade open");
        assert_eq!(
            storage.schema_version().expect("ver"),
            LATEST_DB_SCHEMA_VERSION
        );
        let accounts = storage.list_accounts().expect("accounts");
        assert_eq!(accounts.len(), 1);
        assert_eq!(accounts[0].user.id, "42");

        storage
            .save_local_account_filters(&[accounts[0].id.clone()])
            .expect("save filters");
        assert_eq!(
            storage.load_local_account_filters().expect("load filters"),
            vec![accounts[0].id.clone()]
        );

        // Deleting account cascades into local_account_filters via v3 FK!
        assert!(storage.delete_account(&accounts[0].id).expect("delete"));
        assert_eq!(
            storage
                .load_local_account_filters()
                .expect("empty filters")
                .len(),
            0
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
    fn busy_database_is_not_treated_as_corrupt_or_deleted() {
        let dir = TempDir::new().expect("tempdir");
        let db_path = dir.path().join("locked.sqlite");

        // Create a valid DB with 1 account first
        let acct = sample_account("55");
        {
            let storage = Storage::open(&db_path).expect("initial open");
            storage.upsert_account(&acct).expect("seed");
        }

        // Hold an exclusive lock on a separate connection (using rollback journal to guarantee EXCLUSIVE lock)
        let locker = Connection::open(&db_path).expect("locker open");
        locker
            .pragma_update(None, "journal_mode", "DELETE")
            .expect("delete mode");
        locker
            .execute_batch("BEGIN EXCLUSIVE;")
            .expect("begin exclusive");

        // Opening via open_and_verify with short busy_timeout would fail SQLITE_BUSY,
        // verify classify_open_sql_err never misclassifies SQLITE_BUSY as Corrupt!
        let busy_err = rusqlite::Error::SqliteFailure(
            rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_BUSY),
            Some("database is locked".to_string()),
        );
        assert!(
            !is_corruption_error(&busy_err),
            "SQLITE_BUSY must never be treated as database corruption"
        );
        let perm_err = rusqlite::Error::SqliteFailure(
            rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_PERM),
            Some("access denied".to_string()),
        );
        assert!(!is_corruption_error(&perm_err));

        locker.execute_batch("ROLLBACK;").expect("rollback");
        drop(locker);

        // Verify original DB and account remain intact with zero .corrupt. backup files
        let reopened = Storage::open(&db_path).expect("reopen");
        assert_eq!(reopened.list_accounts().expect("accounts").len(), 1);
        let has_backup = std::fs::read_dir(dir.path())
            .expect("readdir")
            .filter_map(Result::ok)
            .any(|e| e.file_name().to_string_lossy().contains(".corrupt."));
        assert!(!has_backup);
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
                kind: forgecue_models::ContainerKind::Repository,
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

        let intervals = storage
            .load_server_poll_intervals()
            .expect("poll intervals");
        assert_eq!(intervals.get(&acct.id), Some(&90));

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

    #[test]
    fn local_watermarks_advance_monotonically_and_cascade_on_account_delete() {
        let storage = Storage::open_in_memory().expect("mem");
        let acct = sample_account("wm1");
        storage.upsert_account(&acct).expect("upsert");

        let t1 = Utc::now();
        let t2 = t1 + chrono::Duration::seconds(60);
        let t0 = t1 - chrono::Duration::seconds(60);

        storage
            .upsert_local_watermarks(
                &acct.id,
                &[LocalWatermarkUpdate {
                    notification_id: "item-1".to_string(),
                    read_updated_at: Some(t1),
                    dismissed_updated_at: None,
                }],
                t1,
            )
            .expect("write t1");
        // Attempt backward update -> must NOT regress read_updated_at
        storage
            .upsert_local_watermarks(
                &acct.id,
                &[LocalWatermarkUpdate {
                    notification_id: "item-1".to_string(),
                    read_updated_at: Some(t0),
                    dismissed_updated_at: None,
                }],
                t2,
            )
            .expect("attempt regress");
        let loaded = storage.load_local_watermarks(&acct.id).expect("load");
        assert_eq!(loaded["item-1"].read_updated_at, Some(t1));
        assert_eq!(loaded["item-1"].dismissed_updated_at, None);

        // Advance dismissed watermark to t2 -> read stays t1, dismissed becomes t2
        storage
            .upsert_local_watermarks(
                &acct.id,
                &[LocalWatermarkUpdate {
                    notification_id: "item-1".to_string(),
                    read_updated_at: None,
                    dismissed_updated_at: Some(t2),
                }],
                t2,
            )
            .expect("advance dismissed");
        let loaded2 = storage.load_local_watermarks(&acct.id).expect("load2");
        assert_eq!(loaded2["item-1"].read_updated_at, Some(t1));
        assert_eq!(loaded2["item-1"].dismissed_updated_at, Some(t2));

        // Cascade delete on account removal
        assert!(storage.delete_account(&acct.id).expect("delete"));
        assert!(
            storage
                .load_local_watermarks(&acct.id)
                .expect("empty wm")
                .is_empty()
        );
    }

    #[test]
    fn targeted_notification_updates_and_deletes_preserve_untouched_rows() {
        let storage = Storage::open_in_memory().expect("mem");
        let acct = sample_account("targeted");
        storage.upsert_account(&acct).expect("upsert");

        let mk = |id: &str, order: u64| Notification {
            id: id.to_string(),
            account_id: acct.id.clone(),
            forge: ForgeKind::GitHub,
            unread: true,
            updated_at: Utc::now(),
            reason: NotificationReason::Mention,
            subject: Subject::base(format!("Title {id}"), SubjectType::Issue, None, None),
            repository: Repository {
                name: "repo".to_string(),
                full_name: "org/repo".to_string(),
                html_url: Url::parse("https://github.com/org/repo").expect("url"),
                owner: RepositoryOwner {
                    login: "org".to_string(),
                    avatar_url: None,
                    user_type: UserType::Organization,
                },
                kind: forgecue_models::ContainerKind::Repository,
            },
            order,
            forge_metadata: None,
        };

        let n1 = mk("n1", 0);
        let mut n2 = mk("n2", 1);
        let n3 = mk("n3", 2);
        storage
            .replace_account_notifications(&acct.id, &[n1, n2.clone(), n3])
            .expect("seed");

        // Targeted unread update modifies only n2
        n2.unread = false;
        let updated = storage
            .update_notifications_unread(&acct.id, std::slice::from_ref(&n2))
            .expect("targeted update");
        assert_eq!(updated, 1);

        let loaded = storage.load_account_notifications(&acct.id).expect("load");
        assert_eq!(loaded.len(), 3);
        assert!(loaded[0].unread);
        assert!(!loaded[1].unread);
        assert!(loaded[2].unread);

        // Targeted delete removes only n1 and leaves n2 (read) and n3 (unread) intact
        let deleted = storage
            .delete_notifications_by_ids(&acct.id, &["n1".to_string()])
            .expect("targeted delete");
        assert_eq!(deleted, 1);

        let loaded2 = storage.load_account_notifications(&acct.id).expect("load2");
        let ids: Vec<&str> = loaded2.iter().map(|n| n.id.as_str()).collect();
        assert_eq!(ids, vec!["n2", "n3"]);
        assert!(!loaded2[0].unread);
        assert!(loaded2[1].unread);
    }
}
