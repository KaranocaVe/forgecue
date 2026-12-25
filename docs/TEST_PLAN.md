# ForgeCue Test Plan

ForgeCue enforces correctness across every architectural boundary through layered automated verification. Real live forge API tests are strictly isolated from offline CI and never require user credentials.

## Test Layers

| Layer | Location | Tooling | Focus |
| --- | --- | --- | --- |
| **Unit Tests** | `crates/*/src/**/*.rs` | `cargo test` | Domain models, capability semver gating, scope validation, error classification, search tokens, filter facets, URL sanitization, origin parsing, `forgecue-ffi` query validation & event bridges |
| **Property-Based Tests** | `crates/forgecue-models/src/{filter,query}.rs` | `proptest` | Deduplication uniqueness & latest-timestamp invariance, sort monotonicity & idempotence, filter subset & idempotence |
| **Persistence & Migration Tests** | `crates/forgecue-core/src/storage/` | `rusqlite` + `tempfile` | `v1 -> v4` forward migration preserving accounts/notifications/filters FK, monotonic `local_watermarks` & cascade delete, `PRAGMA quick_check` corruption backup & recovery, transactional cascades |
| **Configuration Tests** | `crates/forgecue-core/src/config_service.rs`, `crates/forgecue-models/src/config/` | `jsonschema` + `tempfile` | Draft JSON Schema validation, atomic writes, unknown-key read tolerance vs strict `--config-check` rejection, newer-schema read-only guard, Gitify import secret stripping |
| **Source Adapter Contract Tests** | `crates/forgecue-adapters/tests/{contract_tests,batch1_forges_tests,batch1_2_trackers_tests,batch2_protocols_tests}.rs` | `wiremock` | All 15 built-in source adapters: GitHub REST/GraphQL/ETag 304/SSO/Device Flow/actions/referrer IDs; GitLab; Gitea/Forgejo; Bitbucket Cloud & Data Center; Gitee; GitCode; Hugging Face; Gerrit; Linear; Discourse; Sentry; Gotify; ntfy; Atom/RSS/JSON Feeds |
| **Concurrency & Lifecycle Tests** | `crates/forgecue-core/src/state/`, `crates/forgecue-core/tests/engine_tests.rs` | `tokio` + `MockClock` + `wiremock` | Concurrent user mutation vs stale sync, HTTP 304 watermark re-application, `DoneSemantics` guardrails, mid-flight account deletion, credential rotation generation discard, slow-consumer `ResyncRequired` backpressure, sleep/wake/offline, cooperative cancellation, restart persistence |
| **Feature Isolation Matrix** | CI (`ci-rust.yml` `feature-isolation`), `just test-features` | `cargo test` + `cargo clippy` | Minimal `--no-default-features` headless SDK/Core/Adapters builds and `--features git-forges` subset compilation & tests |
| **CLI End-to-End Tests** | `crates/forgecue-cli/tests/cli_tests.rs` | Compiled binary (`CARGO_BIN_EXE_forgecue`) | Headless `--json` status & redaction, grouped JSON listing, delivery policy, account filters, `--config-schema`, `--config-check`, `config import-gitify`, shell completions, exit codes |
| **SDK Examples & Doc-Tests** | `crates/forgecue/src/lib.rs`, `crates/forgecue/examples/*.rs` | `cargo test --doc`, `cargo run --example` | Public SDK quickstart & third-party custom `ForgeAdapter` embedding via `adapter_kit` |
| **FFI Integration Tests** | `bindings/swift/Tests/ForgeCueFFITests/FfiEngineTests.swift` | Swift Testing + `ForgeCueFFI.xcframework` | Swift `async/await` <-> Tokio, foreign callback observer, `FfiError` mapping, strict `FfiQueryParams` validation, cancellation, MainActor safety, ARC <-> Rust `Arc` leak check |
| **macOS Native App Tests** | `apps/macos/Tests/ForgeCueAppTests/` | Swift Testing | Core state-to-UI projection, localization key resolution (`en` & `zh-Hans`), icon/color mapping, hotkey parsing, accessibility helpers, menu bar badge rules |
| **Opt-In Live API Tests** | `crates/forgecue-adapters/tests/live_api_tests.rs` | `#[ignore]` opt-in env tokens | Real-instance verification strictly isolated from offline CI |

## Regression Policy

Every bug affecting state consistency, synchronization, security, or persistence must include a deterministic regression test before merging.
