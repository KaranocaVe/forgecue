# ADR-0009: Public Rust SDK Surface and Semantic Versioning

- **Status:** Accepted
- **Date:** 2026-12-24

## Context

ForgeCue Core must serve not only our own macOS app and CLI, but also third-party Rust tools and future native frontends, without exposing internal crate implementation details (`rusqlite`, `reqwest`, internal actor structures).

## Decision

Expose a single top-level facade crate `forgecue` with clean, domain-focused sub-APIs (`Engine`, `EngineBuilder`, `AccountsApi`, `NotificationsApi`, `ConfigApi`, `EventsApi`, `CapabilitiesApi`) and re-exported stable models and error types. Internal workspace crates (`forgecue-core`, `forgecue-adapters`, `forgecue-platform`) are implementation modules and not promised as independent stable public SDKs.

Use **0.x SemVer** (currently `0.2.0`) until real-world adoption validates API ergonomics:
- During `0.x`, minor bumps (`0.2.0`) may include breaking API changes documented in `CHANGELOG.md`; patch bumps (`0.2.1`) are backwards-compatible fixes.
- Experimental interfaces are annotated clearly in Rustdoc.
- Rust source API compatibility is tracked separately from binary FFI ABI compatibility (`ffi_contract_version()`).

## Consequences

- `forgecue-cli` and `forgecue-ffi` depend *only* on `forgecue`, continuously proving SDK completeness and enforcing encapsulation.
