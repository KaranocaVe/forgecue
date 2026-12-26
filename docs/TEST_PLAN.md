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
| **FFI Integration Tests (Swift)** | `bindings/swift/Tests/ForgeCueFFITests/FfiEngineTests.swift` | Swift Testing + `ForgeCueFFI.xcframework` | Swift `async/await` <-> Tokio, foreign callback observer, `FfiError` mapping, strict `FfiQueryParams` validation, cancellation, MainActor safety, ARC <-> Rust `Arc` leak check |
| **C99 ABI Safety & Contract Tests** | `crates/forgecue-cabi/` | `cargo test -p forgecue-cabi` | Panic-free `catch_unwind` boundaries, NULL/invalid-UTF-8 error mapping, contract `0.6.0` JSON DTO round-trips, subscription `on_drop` finalizer draining, opaque device-flow session isolation, loopback-only test override guard |
| **macOS Native App Tests** | `apps/macos/Tests/ForgeCueAppTests/` | Swift Testing (`ci-macos.yml`) | Core state-to-UI projection, localization key resolution (`en` & `zh-Hans`), icon/color mapping, hotkey parsing, accessibility helpers, menu bar badge rules, `.app` bundle & `Info.plist` checks |
| **Windows 11 C-ABI & Bundle Tests** | `apps/windows/ForgeCue.Core.Tests/` | xUnit (`dotnet test`, `ci-windows.yml` on `win-x64` & `win-arm64`) | End-to-end `[LibraryImport]` P/Invoke integration against `forgecue_cabi.dll`, managed callback/GCHandle lifecycle, plus self-contained WinUI 3 publish verification (`ForgeCue.exe`, `forgecue_cabi.dll`, icons, notices) |
| **Linux GNOME App & Metadata Checks** | `apps/linux-gnome/` | `cargo fmt/clippy/test`, `desktop-file-validate`, `appstreamcli`, `cargo audit` (`ci-linux-gui.yml` on `fedora:42`, `security.yml`) | `#![forbid(unsafe_code)]` Rust GTK 4 / Libadwaita unit tests, `.desktop` and AppStream `.metainfo.xml` validation, standalone `apps/linux-gnome/Cargo.lock` RustSec audit |
| **Linux KDE Plasma 6 CTest & Packaging** | `apps/linux-kde/tests/` | QTest / CTest (`QT_QPA_PLATFORM=offscreen`), `desktop-file-validate`, `appstreamcli`, `readelf`/`ldd` (`ci-linux-gui.yml` on `fedora:42`, `release.yml`) | C++20 `CoreBridge` & `QAbstractListModel` integration against `libforgecue_cabi.so`, `.desktop` and AppStream `.metainfo.xml` validation, verified `$ORIGIN/../lib` `RUNPATH` and `ldd` resolution in staged release tarballs |
| **Opt-In Live API Tests** | `crates/forgecue-adapters/tests/live_api_tests.rs` | `#[ignore]` opt-in env tokens | Real-instance verification strictly isolated from offline CI |

## Regression Policy

Every bug affecting state consistency, synchronization, security, or persistence must include a deterministic regression test before merging.
