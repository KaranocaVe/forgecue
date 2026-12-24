# Local Persistence & Configuration Storage

ForgeCue strictly separates three persistence layers:

1. **Secure Credentials (`CredentialStore`)** — macOS Keychain / Windows Credential Manager / Linux Secret Service (or caller-supplied store in headless environments). Holds access tokens exclusively.
2. **Portable Configuration (`config.json`)** — Human-editable, JSON-Schema-validated, atomically written file (`0o600` on Unix) storing cross-platform settings, UI preferences, platform settings, and portable filters. Never stores accounts or secrets.
3. **Local State Cache (`forgecue.sqlite`)** — Embedded SQLite (`rusqlite` `bundled`) in WAL mode (`foreign_keys = ON`, `busy_timeout = 5000ms`, `synchronous = NORMAL`).

## SQLite Schema & Migrations (`crates/forgecue-core/src/storage.rs`)

Tracked in `schema_migrations(version, applied_at)`:

- **v1:**
  - `accounts` (`id`, `forge`, `hostname`, `position`, `credential_generation`, `created_at`, `payload_json`)
  - `notifications` (`account_id`, `notification_id`, `unread`, `updated_at`, `sort_order`, `payload_json`, `ON DELETE CASCADE`)
  - `enrichment_cache` (`account_id`, `notification_id`, `updated_at`, `subject_json`, `cached_at`, `ON DELETE CASCADE`)
  - `sync_state` (`account_id`, `query_fingerprint`, `etag`, `last_modified`, `server_poll_interval_secs`, `rate_limit_reset_at`, `last_synced_at`, `ON DELETE CASCADE`)
- **v2:**
  - `local_account_filters` (`account_id`)
  - `idx_notifications_account_updated` index on `notifications(account_id, updated_at DESC)`

## Corruption Recovery & Crash Safety

- All multi-row updates run inside explicit SQLite transactions.
- Startup executes `PRAGMA quick_check`. If a database file is corrupt, ForgeCue renames it to `<db>.corrupt.<timestamp>`, removes stale `-wal`/`-shm` files, and recreates a clean schema automatically without crashing.
- Databases written by a newer unsupported schema version fail explicitly rather than corrupting data.
