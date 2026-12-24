# ForgeCue Test Plan

ForgeCue enforces correctness across every architectural boundary through layered automated verification. Real live forge API tests are strictly isolated from offline CI and never require user credentials.

## Test Layers

| Layer | Location | Tooling | Focus |
| --- | --- | --- | --- |
| **Unit Tests** | `crates/*/src/*.rs` | `cargo test` | Domain models, capability semver gating, scope validation, error classification, search tokens, filter facets, URL sanitization, origin parsing |
| **Property-Based Tests** | `crates/forgecue-models/src/{filter,query}.rs` | `proptest` | Deduplication uniqueness & latest-timestamp invariance, sort monotonicity & idempotence, filter subset & idempotence |
| **Persistence & Migration Tests** | `crates/forgecue-core/src/storage.rs` | `rusqlite` + `tempfile` | `v1 -> v2` forward migration preserving accounts/notifications, `PRAGMA quick_check` corruption backup & recovery, transactional cascades |
| **Configuration Tests** | `crates/forgecue-core/src/config_service.rs`, `crates/forgecue-models/src/config.rs` | `jsonschema` + `tempfile` | Draft JSON Schema validation, atomic writes, unknown-key read tolerance vs strict `--config-check` rejection, newer-schema read-only guard, Gitify import secret stripping |
| **Forge Adapter Contract Tests** | `crates/forgecue-adapters/tests/contract_tests.rs` | `wiremock` | GitHub REST/GraphQL merged batching/ETag 304/SSO/Device Flow/actions/referrer IDs; GitLab todos & 401/429 mapping; Gitea/Forgejo detection & read; Bitbucket product filter, batch MarkAsRead, and SSRF guard |
| **Concurrency & Lifecycle Tests** | `crates/forgecue-core/src/state.rs`, `crates/forgecue-core/tests/engine_tests.rs` | `tokio` + `MockClock` + `wiremock` | Concurrent user mutation vs stale sync, mid-flight account deletion, credential rotation generation discard, slow-consumer `ResyncRequired` backpressure, sleep/wake/offline, cooperative cancellation, restart persistence |
| **CLI End-to-End Tests** | `crates/forgecue-cli/tests/cli_tests.rs` | Compiled binary (`CARGO_BIN_EXE_forgecue`) | Headless `--json` status, `--config-schema`, `--config-check`, `config import-gitify`, shell completions, exit codes |
| **SDK Examples & Doc-Tests** | `crates/forgecue/src/lib.rs`, `crates/forgecue/examples/*.rs` | `cargo test --doc`, `cargo run --example` | Public SDK quickstart & third-party custom `ForgeAdapter` embedding |
| **FFI Integration Tests** | `bindings/swift/Tests/ForgeCueFFITests/FfiEngineTests.swift` | Swift Testing + `ForgeCueFFI.xcframework` | Swift `async/await` <-> Tokio, foreign callback observer, `FfiError` mapping, cancellation, MainActor safety, ARC <-> Rust `Arc` leak check |
| **macOS Native App Tests** | `apps/macos/Tests/ForgeCueAppTests/` | Swift Testing | Core state-to-UI projection, localization key resolution (`en` & `zh-Hans`), icon/color mapping, accessibility helpers, menu bar badge rules |

## Regression Policy

Every bug affecting state consistency, synchronization, security, or persistence must include a deterministic regression test before merging.
