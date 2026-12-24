# ADR-0003: In-Process FFI over Local Daemon / HTTP / WebSocket

- **Status:** Accepted
- **Date:** 2026-12-24

## Context

A Rust Core can be integrated into a native macOS GUI either in-process via FFI (static library / XCFramework) or out-of-process via a local daemon over Unix sockets, HTTP, or WebSockets.

## Decision

Embed the Core in-process via a thin FFI layer by default, while keeping the `Engine` lifecycle completely decoupled from any GUI framework so an optional headless daemon or IPC server remains trivially buildable on top of the public Rust SDK in the future.

## Rationale

- **Zero IPC attack surface:** No local listening ports, auth handshake tokens, or stray background daemon processes surviving app quit.
- **Single process lifecycle:** macOS login items, sandboxing, Keychain access prompts, and energy attribution apply to one coherent `.app` process.
- **Minimal latency and overhead:** Direct in-memory calls and event callbacks avoid JSON-over-socket serialization churn.

## Consequences

- FFI boundary must strictly enforce panic safety, non-blocking async calls (never stalling Swift `MainActor`), and clean `Arc`/ARC ownership.
- Multi-client concurrent access (e.g., CLI running alongside GUI) coordinates safely through SQLite WAL transactions and atomic config file writes.
