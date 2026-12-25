# ADR-0006: SQLite Persistence and Migration Strategy

- **Status:** Accepted
- **Date:** 2026-12-24

## Context

ForgeCue needs durable, crash-safe storage for accounts metadata (never plaintext tokens), cached notifications, GraphQL enrichment cache, conditional HTTP validators (`ETag` / `Last-Modified`), server poll intervals, and sync metadata across restarts, supporting concurrent CLI/GUI readers cleanly.

## Decision

Use **SQLite** via `rusqlite` (`bundled` feature) in **WAL mode** with `foreign_keys = ON`, `busy_timeout = 5000ms`, explicit transactional boundaries, and an embedded, forward-only versioned migration runner (`schema_migrations` table).

## Rationale

- Zero external database daemon; single portable file per app data directory.
- `bundled` compiles a known SQLite version deterministically across macOS, Windows, and Linux without dynamic linker skew.
- WAL mode allows concurrent read access (e.g., CLI querying cached notifications while GUI syncs) without reader starvation.
- Transactional account-replace / notification-upsert operations guarantee no partial state on crash or power loss.
- Corruption detection (`PRAGMA quick_check`) backs up a corrupt DB file (`*.corrupt.<timestamp>`) and recreates a fresh schema cleanly rather than crashing on startup.

## Consequences

- Blocking SQLite I/O is isolated off Tokio's async worker threads (`tokio::task::spawn_blocking` or dedicated storage executor) so async networking never stalls.
- Every schema change increments `LATEST_DB_SCHEMA_VERSION` and adds an automated upgrade migration test.
