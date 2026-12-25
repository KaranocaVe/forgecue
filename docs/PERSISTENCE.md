# Local Persistence & Configuration Storage

ForgeCue strictly separates three persistence layers:

1. **Secure Credentials (`CredentialStore`)** — macOS Keychain / Windows Credential Manager / Linux Secret Service (or caller-supplied store in headless environments). Holds access tokens exclusively.
2. **Portable Configuration (`config.json`)** — Human-editable, JSON-Schema-validated, atomically written file (`0o600` on Unix) storing cross-platform settings, UI preferences, platform settings, and portable filters. Never stores accounts or secrets.
3. **Local State Cache (`forgecue.sqlite`)** — Embedded SQLite (`rusqlite` `bundled`, `0o600` on Unix) with `busy_timeout = 5000ms` configured prior to switching to WAL mode (`foreign_keys = ON`, `synchronous = NORMAL`).

## SQLite Schema & Migrations (`crates/forgecue-core/src/storage/`)

Tracked in `schema_migrations(version, applied_at)` (`storage/migrations.rs`):

- **v1:**
  - `accounts` (`id`, `forge`, `hostname`, `position`, `credential_generation`, `created_at`, `payload_json`)
  - `notifications` (`account_id`, `notification_id`, `unread`, `updated_at`, `sort_order`, `payload_json`, `ON DELETE CASCADE`)
  - `enrichment_cache` (`account_id`, `notification_id`, `updated_at`, `subject_json`, `cached_at`, `ON DELETE CASCADE`)
  - `sync_state` (`account_id`, `query_fingerprint`, `etag`, `last_modified`, `server_poll_interval_secs`, `rate_limit_reset_at`, `last_synced_at`, `ON DELETE CASCADE`)
- **v2:**
  - `local_account_filters` (`account_id`)
  - `idx_notifications_account_updated` index on `notifications(account_id, updated_at DESC)`
- **v3:**
  - Rebuilds `local_account_filters` with `FOREIGN KEY (account_id) REFERENCES accounts(id) ON DELETE CASCADE` (pruning orphaned rows).
  - Adds `idx_notifications_account_order` composite index on `notifications(account_id, sort_order ASC, updated_at DESC)`.
- **v4:**
  - Adds `local_watermarks` (`account_id`, `notification_id`, `read_updated_at`, `dismissed_updated_at`, `recorded_at`, `PRIMARY KEY (account_id, notification_id)`, `ON DELETE CASCADE`) plus `idx_local_watermarks_account_recorded` index.
  - Powers monotonic local read/dismiss tracking for `ReadStateOwnership::LocalWatermark` sources (Bitbucket Data Center, Sentry read state, Gotify read state, ntfy, Atom/RSS Feeds) and hybrid local-only items (GitCode non-repo system notices), automatically resurfacing items whenever remote `updated_at` advances strictly past the stored watermark. Retained rows per account are bounded at 5,000 most recent entries.

## Corruption Recovery & Crash Safety

- All multi-row updates pre-serialize JSON before acquiring write locks and execute inside explicit SQLite transactions.
- Startup executes `PRAGMA quick_check`. Genuine corruption errors (`DatabaseCorrupt` / `NotADatabase`) trigger automatic backup (`<db>.corrupt.<timestamp>`), cleanup of stale `-wal`/`-shm` sidecars, and clean schema recreation; transient lock or permission errors propagate explicitly instead of silently renaming a healthy database.
- Databases written by a newer unsupported schema version fail explicitly rather than corrupting data.
