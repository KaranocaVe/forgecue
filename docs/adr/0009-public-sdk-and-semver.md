# ADR-0009: Public Rust SDK Surface and Semantic Versioning

- **Status:** Accepted (Updated 2026-12-29)
- **Date:** 2026-12-24

## Context

ForgeCue Core must serve not only our own native desktop apps and CLI, but also third-party Rust tools and future native frontends, without exposing internal crate implementation details (`rusqlite`, `reqwest`, internal actor structures).

## Decision

Expose a single top-level facade crate `forgecue` (`#![forbid(unsafe_code)]`, decomposed cleanly into `crates/forgecue/src/{api,config,builder,engine}`) with clean, domain-focused sub-APIs (`Engine`, `EngineBuilder`, `AccountsApi`, `NotificationsApi`, `ConfigApi`, `EventsApi`, `CapabilitiesApi`) and re-exported stable models and error types. Internal workspace crates (`forgecue-core`, `forgecue-adapters`, `forgecue-platform`, `forgecue-bridge`) are implementation modules and not promised as independent stable public SDKs.

Encapsulation invariants:
- `ForgeHttpClient::inner()` is restricted to `pub(crate)` so downstream crates and custom adapters cannot bypass guarded HTTP transport (redirect stripping, SSRF/origin guards, error sanitization).
- The ephemeral loopback-only GitHub API base override is exposed as a fail-closed method on the public `EngineBuilder::with_github_api_base_override`, removing any need for downstream bindings (`forgecue-bridge`, `forgecue-cabi`, `forgecue-ffi`) to depend on `forgecue-adapters`.

Use **0.x SemVer** (currently `0.6.4`) until real-world adoption validates API ergonomics:
- During `0.x`, minor bumps (e.g. `0.6.0`) may include breaking API changes documented in `CHANGELOG.md`; patch bumps (e.g. `0.6.4`) are backwards-compatible fixes.
- Experimental interfaces (`ForgeAdapter`, `adapter_kit`, `with_adapter_factory`) are annotated clearly in Rustdoc.
- Rust source API compatibility is tracked separately from binary FFI / C ABI compatibility (`forgecue_bridge::BRIDGE_CONTRACT_VERSION`, exposed via `ffi_contract_version()` and `forgecue_cabi_contract_version()`, currently `0.7.0`).

## Consequences

- `forgecue-cli`, `apps/linux-gnome`, and `forgecue-bridge` (powering both `forgecue-ffi` and `forgecue-cabi`) depend *strictly* on `forgecue` with zero direct dependency on `forgecue-core` or `forgecue-adapters`, continuously proving SDK completeness and enforcing encapsulation (see [ADR-0011](0011-c-abi-for-windows-and-kde.md) and [ADR-0013](0013-bridge-unification-and-xtask.md)).
