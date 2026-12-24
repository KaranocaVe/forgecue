# Changelog

All notable changes to **ForgeCue** are documented in this file.

The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html). While in `0.x`, breaking changes to the Rust SDK or UniFFI contract are documented explicitly before `1.0.0`.

## [0.2.0] — 2026-12-24

Complete from-scratch Apple Human Interface Guidelines (HIG) redesign of the native macOS client and pure-vector Apple Icon Composer Liquid Glass App Icon.

### Added

- **Three Dedicated Native macOS Surfaces (`apps/macos/`)**
  - **Menu Bar Popover (`MenuBarCoordinator` + `MenuBarPopoverView`)**: Real detachable `NSPopover` anchored to the resident `NSStatusItem`, native AppKit `NSSearchField` (`⌘F`), macOS 26+ `scrollEdgeEffectStyle(.soft, for: .top)`, inline expandable detail trays (no nested popovers), trackpad swipe actions, and contextual menus.
  - **Main Inbox Window (`MainWindowController` + `MainInboxWindowView`)**: Resizable, full-screen-ready 3-column `NavigationSplitView` (Smart Views / Accounts / Repositories sidebar + Notification list + Inspector detail pane) with unified macOS `.toolbar` and trailing `.searchable(placement: .toolbar)`.
  - **Preferences Settings Window (`SettingsWindowController` + `SettingsPanesView` + `AccountsSettingsPane` + `AddAccountSheet`)**: Authentic macOS Preferences window with fixed noncustomizable `.preference` `NSToolbar` (`General`, `Notifications`, `Filters`, `Accounts`, `Advanced`), dimmed minimize/maximize buttons, pane-synced titles, persisted last-viewed pane, native `.formStyle(.grouped)` layouts, Internet Accounts-style master-detail account management, and modal account enrollment sheet.
- **Complete Native macOS Main Menu Bar (`MainMenuBuilder`)**: Standard Apple HIG menu hierarchy (`ForgeCue`, `File`, `Edit`, `View`, `Notification`, `Window`, `Help`) with `NSMenuItemValidation`, standard Command shortcuts, and automatic `.accessory` ↔ `.regular` activation policy transitions.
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
