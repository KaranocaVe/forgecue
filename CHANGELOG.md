# Changelog

All notable changes to **ForgeCue** are documented in this file.

The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html). While in `0.x`, breaking changes to the Rust SDK or UniFFI contract are documented explicitly before `1.0.0`.

## [0.3.1] — 2026-12-24

Patch release fixing packaged macOS `.app` localization bundle lookup and Windows CI `#[cfg(unix)]` lints.

### Fixed

- **macOS Packaged App Launch (`apps/macos`)**: Replaced SwiftPM's build-path-bound `Bundle.module` with a crash-proof `L10n.resourceBundle` resolver that loads `ForgeCueMacOS_ForgeCueAppCore.bundle` directly from `Contents/Resources/` (and `swift test` paths), fixing a fatal startup crash when running distributed/Homebrew `.app` bundles outside the build machine. Added bundle presence and link-symbol checks to `scripts/build-macos.sh` and `ci-macos.yml`.
- **Windows CI Clippy (`forgecue-core`)**: Guarded Unix-only `parent.exists()` bindings in `config_service.rs` and `storage/mod.rs` with `#[cfg(unix)]` so `windows-latest` CI passes `-D warnings` cleanly.

## [0.3.0] — 2026-12-24

Repository-wide quality, security, concurrency, modularization, FFI (`0.2.0`), CLI, macOS pure SwiftUI, CI/CD, and Homebrew tap distribution release.

### Security & Reliability

- **Adapters & HTTP Transport (`forgecue-adapters`)**: Added strict URL path-segment validation (`validate_path_segment` / `append_path_segments`) against path traversal across GitHub, GitLab, Gitea/Forgejo, and Bitbucket; bounded JSON response decoding (`read_json_bounded`); rejected cross-origin HTTP redirects; fixed HTTP 500/403 rate-limit classification; aborted GraphQL fatal errors immediately without fallback request storms.
- **Core State, Concurrency & SQLite (`forgecue-core`)**:
  - Migrated SQLite schema to **v3** (composite sort index + `ON DELETE CASCADE` foreign key on `local_account_filters`), set `busy_timeout` prior to `journal_mode = WAL`, restricted corruption recovery strictly to genuine SQLite corruption errors, tightened Unix DB file permissions to `0o600`, and pre-serialized payload JSON outside write locks.
  - Isolated `EngineConfig::ephemeral()` with `ConfigService::in_memory()` and added safe bounded file reads + dangling-symlink guards.
  - Emitted `StateStore` events in-lock to guarantee FIFO revision ordering across concurrent writers; preserved cached notifications across transient sync errors (`commit_account_error`); preserved `credential_generation` and SSO metadata on account metadata refresh; eliminated full-snapshot clones on read queries.
  - Eliminated `Arc` cycles via `Weak<CoreEngine>` scheduler tasks + `Drop` teardown; added RAII `ScopedCancel` & `ActiveSyncGuard`, `JoinSet` task ownership, and `pending_force_refresh` coalescing.
- **FFI (`forgecue-ffi`, contract `0.2.0`)**: Enforced `#![deny(clippy::panic)]`, added `FfiEngine::drop` shutdown, fixed watch-channel spin on close, offloaded foreign Swift observer callbacks onto `spawn_blocking`, added structured `FfiQueryParams` (`reasons`, `repository`, `category`), `FfiFacetCounts`, `FfiRepositoryGroup`, and epoch-millisecond timestamps (`updated_at_epoch_ms`).

### Changed & Modularized

- **Workspace & Linting**: Trimmed 16 unused workspace dependencies, banned `openssl-sys`/`native-tls` in `deny.toml`, bumped `base64` to `0.23`, enforced `clippy::cognitive_complexity <= 25` (`clippy.toml`) and `#![warn(missing_docs)]` on `forgecue`, and split monolithic Rust modules into cohesive submodules across `forgecue-models`, `forgecue-adapters`, `forgecue-core`, `forgecue-ffi`, and `forgecue-cli`.
- **CLI (`forgecue-cli`)**: Modularized into `cli`, `output`, and `commands/*`; added structured JSON errors on `stderr`, no-echo TTY token prompts, Ctrl-C cancellation, `--all`/`--account` conflict guards, repository-grouped listing, and bare-help exit without creating a local database.
- **Native macOS App (`apps/macos/`)**:
  - Split monolithic `SystemIntegrations.swift`, `AppStore.swift`, and `SettingsWindowView.swift` into cohesive focused modules (`Platform/*`, `State/AppStore+*.swift`, `Views/Settings/*`, `Views/Components/SharedInboxComponents.swift`).
  - Pushed all category, reason, repository, and search filtering into Rust Core via `FfiQueryParams`; cached O(1) indexes and grouped sections in `AppStore` (eliminating FFI calls during `MenuBarInboxView.body` rendering); adopted FIFO `AsyncStream` event consumption and bounded `NSCache` avatar caching.
  - Fixed P0/P1 issues: `automaticUpdates` Picker tags (`default`/`enabled`/`disabled`), debounced volume Slider commits, user-facing localized errors (`L10n.presentError`) replacing raw `FfiError` dumps, RAII `GlobalHotKeyManager` unregister in `deinit`, `willPresent` & `async didReceive` notification delegate handling, `⇧⌘R` shortcut alignment, `@FocusedValue` `⌘F` search routing, `MainInboxView` error/loading/toast states, WCAG / Increase Contrast colors, and Device Flow cancellation handling.
- **Build Scripts, CI/CD & Notices**: Removed hardcoded Xcode path in `scripts/*.sh`, derived version dynamically from `Cargo.toml`, bundled `LICENSE` and `THIRD_PARTY_NOTICES.md` into `ForgeCue.app/Contents/Resources/`, removed deprecated `codesign --deep`, hardened GitHub Actions workflows (`timeout-minutes`, MSRV `1.89.0`, proper `.p12`/`.p8` notarization & stapling, truthful release notes), removed broken `swift` Dependabot entry, fixed relative issue template links, and added MPL-2.0 source URLs to `THIRD_PARTY_NOTICES.md`.

## [0.2.0] — 2026-12-24

Complete from-scratch Apple Human Interface Guidelines (HIG) redesign of the native macOS client in pure SwiftUI and pure-vector Apple Icon Composer Liquid Glass App Icon.

### Added

- **Three Dedicated Pure SwiftUI macOS Surfaces (`apps/macos/`)**
  - **Menu Bar Floating Inbox (`MenuBarExtra(..., style: .window)` + `MenuBarInboxView`)**: Resident menu bar status item opening a genuine translucent Liquid Glass window with capsule search (`⌘F`), segmented scope picker (`All` · `Unread` · `Reviews`), macOS 26+ `scrollEdgeEffectStyle(.soft, for: .top)`, inline expandable detail trays (no nested popovers), trackpad swipe actions, and contextual menus.
  - **Main Inbox Window (`Window(id: "inbox")` + `MainInboxView`)**: Resizable, full-screen-ready 3-column `NavigationSplitView` (Smart Views / Accounts / Repositories sidebar + Notification list with Category Capsule Bar + Detail Reader pane) with unified macOS `.toolbar` and trailing `.searchable(placement: .toolbar)`.
  - **Native Settings Window (`Settings` scene + `SettingsWindowView`)**: Authentic macOS tabbed `Settings` scene (`General`, `Notifications`, `Filters`, `Accounts`, `Advanced`) with macOS 26+ Liquid Glass active tab pill, dimmed minimize/maximize controls, `.formStyle(.grouped)` layouts, Apple Internet Accounts-style account management (`AccountsSettingsView`), and modal `AddAccountSheet`.
- **Complete Native macOS Main Menu Bar (`ForgeCueCommands`)**: Standard Apple HIG menu hierarchy (`ForgeCue`, `File`, `Edit`, `View`, `Notification`, `Window`, `Help`) with standard Command shortcuts and automatic `.accessory` ↔ `.regular` activation policy transitions.
- **Pure-Vector Apple Icon Composer App Icon (`apps/macos/Assets/AppIcon.icon`)**: 4 pure geometric vector SVG layers (including a watertight single-contour 3-ring Git branch path) compiled via `xcrun actool` into multi-rendition `Assets.car` (`Default`, `Dark`, `ClearLight`, `ClearDark`, `TintedDark`) + `AppIcon.icns`, with macOS 15 fallback `Assets.xcassets`.
- **Expanded Bilingual Localization**: 313 complete English and Simplified Chinese (`zh-Hans`) entries in `Localizable.xcstrings` with static key audit coverage.

### Changed

- **Apple HIG Compliance Overhaul**:
  - Removed custom Electron-style vertical icon rail, hover-only hidden row actions, nested popovers, sub-10 pt fonts, single-letter non-modifier hotkeys, and redundant app-level appearance/contrast overrides in favor of macOS system settings and system-driven Liquid Glass.
  - Formatted global shortcut copy with standard macOS modifier symbol order (`⇧⌘G`).
  - Added `dickwu/apple-design-skill` manifest tracking via `skills-lock.json` (skill bodies excluded from Git).

## [0.1.0] — 2026-12-24

Initial public release of **ForgeCue** (`Shared Core, Native Frontends`) with full Gitify v8.4.0 feature parity, cross-platform Rust Core verified on macOS/Linux/Windows CI, standalone CLI, Universal Swift UniFFI bindings, and ad-hoc signed native macOS 15+/26+ Liquid Glass menu bar client.

### Added

- **Cross-Platform Rust Core (`forgecue-models`, `forgecue-platform`, `forgecue-adapters`, `forgecue-core`)**
  - Unified notification domain model preserving forge-specific metadata across 4 forges, 8 platform variants, 14 subject types, and 16 notification reasons.
  - Complete Gitify v8.4.0 filter and query engine: all 8 portable filter dimensions (`org:`, `repo:`, `title:`, `author:`, `commenter:` include/exclude tokens, user/bot types, subject types, reasons, states, issue statuses, review request types), free-text search, repository/date grouping, deterministic tie-break sorting, facet counts, and order stabilization.
  - Four Forge adapters with `wiremock` contract tests:
    - GitHub Cloud, GitHub Enterprise Cloud Data Residency (`*.ghe.com`), and GitHub Enterprise Server (semver capability gating, GraphQL merged enrichment with adaptive 50→25 batch splitting, all 12 subject handlers, PAT/OAuth Device Flow/Custom OAuth App/native `gh` CLI integration, SSO detection).
    - GitLab Cloud & Self-Managed (To-Dos API, token scopes, uniform HTTP error mapping).
    - Gitea, Forgejo & Codeberg (flexible origin parser, Forgejo detection, direct `html_url`/`state` extraction, `Release` type mapping, bounded pagination).
    - Bitbucket Cloud (Atlassian GraphQL API, cursor pagination, native batch `MarkAsRead`, SSRF same-origin guards).
  - Hardened HTTP client (`reqwest` + `rustls-platform-verifier`) with cross-origin redirect auth stripping, `Retry-After` / `X-Poll-Interval` respect, and conditional `ETag` / `If-Modified-Since` (HTTP 304) caching.
  - SQLite WAL local persistence (`rusqlite` bundled) with versioned schema migrations (`v1 → v2`), foreign-key cascade deletes, persistent enrichment cache, and `PRAGMA quick_check` corruption backup/recovery.
  - Versioned portable JSON configuration with strict JSON Schema validation (`schemars` + `jsonschema`), atomic `0600` writes, read-only & newer-schema protection, 3-level reset, and safe non-sensitive Gitify config import.
  - Fail-closed native OS credential vaults (macOS Keychain, Windows Credential Manager, Linux pure-Rust `zbus` Secret Service) and caller-supplied ephemeral stores for headless environments.
  - Authoritative `StateStore` with monotonic state revisions, race-free `subscribe_with_snapshot`, bounded event streams (`ResyncRequired` on lag), credential generation epochs, and mutation epochs.
- **Public Rust SDK (`forgecue`) & Standalone CLI (`forgecue-cli`)**
  - High-level `Engine`, `EngineBuilder`, `AccountsApi`, `NotificationsApi`, `ConfigApi`, `EventsApi`, and `CapabilitiesApi` with clean Rustdoc, doc-tests, and runnable examples.
  - Standalone `forgecue` CLI depending strictly on the public SDK with JSON/human output, non-interactive mode, shell completions, `--config-schema`, `--config-check`, and `config import-gitify`.
- **Rust ↔ Swift FFI (`forgecue-ffi`, `bindings/swift`)**
  - Thin UniFFI 0.33 bindings with async/await, event callback bridge, cancellation tokens, structured error mapping, deterministic binding generation, and Universal (`arm64` + `x86_64`) `ForgeCueFFI.xcframework` packaging.
- **Native macOS Menu Bar Client (`apps/macos/`)**
  - Swift 6 + SwiftUI + AppKit (`NSStatusItem` + floating `NSPanel`) menu bar application (macOS 15+ baseline, native macOS 26+ Liquid Glass via `@available(macOS 26.0, *)`).
  - Full inbox, sticky repository headers, search, all 8 filter dimensions, metric pills, account & scope management, multi-forge sign-in, native Settings, `UserNotifications`, `SMAppService` Launch at Login, Carbon global hotkeys, `NWPathMonitor`, sleep/wake recovery, accessibility support, and `en` / `zh-Hans` localization (`Localizable.xcstrings`).
  - Original geometric anvil/beacon branding (`assets/logo.svg`, `assets/ForgeCue.icns`).
- **Benchmarks, Documentation & Open-Source Infrastructure**
  - Criterion microbenchmarks (`benchmarks/`) and real runtime/bundle measurement report (`docs/BENCHMARKS.md`).
  - Complete architecture documentation, 10 ADRs (`docs/adr/`), upstream Gitify v8.4.0 parity matrix (`docs/FEATURE_PARITY.md`), community health files, GitHub issue/PR templates, Dependabot config, and GitHub Actions CI/CD workflows.
