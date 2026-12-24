# ADR-0001: Rust for the Shared Business Core

- **Status:** Accepted
- **Date:** 2026-12-24

## Context

ForgeCue targets long-running background notification monitoring across macOS (now) and Windows/Linux/mobile (future), with strict constraints on memory footprint, idle CPU/energy impact, concurrency correctness, and safe embedding in native frontends and CLI tools.

## Decision

Implement the complete domain model, forge adapters, synchronization engine, local persistence, configuration service, and public SDK in stable Rust (Edition 2024).

## Rationale

- **Memory and energy efficiency:** No JS VM, GC pauses, or embedded Chromium runtime; deterministic resource lifetimes match menu-bar utility constraints.
- **Type-system invariants:** Algebraic enums, ownership, `Send + Sync`, and `secrecy::SecretString` express state transitions, credential handling, and concurrency safety at compile time.
- **Portability:** Single compilation model targeting `aarch64-apple-darwin`, `x86_64-apple-darwin`, Windows, and Linux without display server dependencies.
- **Ecosystem fit:** Mature async networking (`tokio`, `reqwest` + `rustls-platform-verifier`), embedded SQLite (`rusqlite`), property testing (`proptest`), HTTP mocking (`wiremock`), and FFI binding generation (`uniffi`).

## Consequences

- Contributors to the Core need a Rust stable toolchain (but never need Xcode).
- Frontend teams integrate through a typed FFI contract rather than writing business logic in Swift/C#/Kotlin.
