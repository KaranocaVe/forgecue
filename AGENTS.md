# AGENTS.md — Contributor & AI Agent Engineering Guide

This guide defines the architectural invariants, build commands, and verification gates for working in the **ForgeCue** repository.

## Core Principle: Shared Core, Native Frontends

1. **All business logic lives in Rust Core** (`crates/forgecue-models`, `crates/forgecue-platform`, `crates/forgecue-adapters`, `crates/forgecue-core`) and is exposed strictly through the public `forgecue` SDK crate.
2. **Never duplicate domain logic in Swift, FFI, or CLI.**
   - `crates/forgecue-cli` must depend **only** on `forgecue` (never directly on `forgecue-core`, `forgecue-adapters`, `rusqlite`, or `reqwest`).
   - `crates/forgecue-ffi` must stay a thin UniFFI adapter over `forgecue::Engine`.
   - `apps/macos/` handles UI, SwiftUI/AppKit layout, macOS system integrations, and localization (`Localizable.xcstrings`) only.
3. **Never leak internals through public APIs.** Do not expose `rusqlite`, `reqwest`, or GUI types in `crates/forgecue/src/lib.rs`.
4. **No Electron, WebView, Chromium, Node.js, or mock stubs** masquerading as production functionality.

## Repository Layout

- `crates/forgecue-models/` — Domain models, filter/query engines, versioned config schema, error taxonomy.
- `crates/forgecue-platform/` — Cross-platform traits & OS adapters (`CredentialStore`, `AppPaths`, `Clock`, `UrlOpener`, `NetworkMonitor`).
- `crates/forgecue-adapters/` — Hardened HTTP client + 15 built-in source adapters (`git-forges`, `trackers`, `push-relays`, `feed`), `adapter_kit`, & `wiremock` contract tests.
- `crates/forgecue-core/` — SQLite WAL storage + migrations, atomic `ConfigService`, authoritative `StateStore`, `CoreEngine`, scheduler & concurrency tests.
- `crates/forgecue/` — Public top-level Rust SDK facade, Rustdoc, doctests, and runnable examples.
- `crates/forgecue-cli/` — Standalone CLI consumer of the public SDK.
- `crates/forgecue-ffi/` + `bindings/swift/` — UniFFI 0.33 bindings and `ForgeCueFFI.xcframework`.
- `apps/macos/` — Pure Swift 6 / SwiftUI macOS 15+ (Liquid Glass on 26+) menu bar & 3-column inbox client with minimal AppKit/Carbon system bridges.
- `benchmarks/` — Criterion microbenchmarks (`forgecue-benchmarks`).
- `docs/` — Architecture, API, security, feature parity, benchmarks, and ADRs (`docs/adr/`).

## Build & Verification Commands

Rust Core & CLI require **no Xcode** and compile on macOS, Linux, and Windows:

```bash
# Format & strict Clippy (unwrap_used = deny, pedantic + cognitive_complexity <= 25)
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings -W clippy::cognitive_complexity

# Run all Core, Adapter, CLI, FFI, and Doc tests
cargo test --workspace --exclude forgecue-benchmarks
cargo test --doc -p forgecue

# Run SDK examples & verify Rustdoc cleanly
cargo run -p forgecue --example quickstart
cargo run -p forgecue --example custom_adapter
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps

# Run Criterion benchmarks
cargo bench -p forgecue-benchmarks --bench core_bench
```

macOS FFI & Native App (requires Xcode / Swift 6 on macOS):

```bash
# Regenerate UniFFI Swift bindings + XCFramework (add FORGECUE_UNIVERSAL=1 for arm64+x86_64)
./scripts/generate-swift-bindings.sh

# Test Swift FFI bindings and macOS app
# (Set DEVELOPER_DIR to Xcode if xcode-select points to CommandLineTools)
swift test --package-path bindings/swift
swift test --package-path apps/macos

# Assemble native dist/ForgeCue.app
./scripts/build-macos.sh
```

Unified shortcuts are also available in `justfile` (`just fmt`, `just lint`, `just test`, `just build-macos`, `just benchmark`, `just skills-install`).

## Agent Skills (`skills-lock.json`)

- Project-scoped agent skills (such as `dickwu/apple-design-skill` for Apple HIG / macOS Liquid Glass reviews) are tracked strictly via the lockfile manifest `skills-lock.json`.
- Skill bodies installed under `.agents/skills/` are gitignored and **must never be committed** to the repository.
- Restore configured skills locally at any time with:

```bash
npx skills install
```

## App Icon Pipeline

- The authoritative macOS app icon is an Apple Icon Composer layered bundle at `apps/macos/Assets/AppIcon.icon/` (full-bleed 1024×1024 vector SVG layers + `icon.json`, supporting macOS 26+ Liquid Glass Default/Dark/Clear/Tinted appearances).
- `scripts/build-macos.sh` compiles `AppIcon.icon` via `xcrun actool` into `Assets.car` + `AppIcon.icns` on Xcode 26+ (used in `ci-macos.yml` on `macos-26` with `MACOSX_DEPLOYMENT_TARGET=15.0`), falling back cleanly to `xcrun actool` on `apps/macos/Assets/Assets.xcassets` when building locally with Xcode 16.

## Coding & Security Rules

- Production Rust code must not use `unwrap()`, `dbg!`, `todo!`, or `unimplemented!`.
- Never log tokens, `Authorization`/`PRIVATE-TOKEN` headers, or user credentials; wrap secrets in `secrecy::SecretString`.
- Never weaken TLS certificate verification or allow cross-origin credential forwarding on HTTP redirects.
- Never embed upstream Gitify production OAuth Client IDs.
- Use **Conventional Commits** (`feat(core): ...`, `fix(macos): ...`, `docs: ...`, `perf: ...`, `ci: ...`).
- Keep `docs/FEATURE_PARITY.md` and `docs/adr/` synchronized with implementation changes.
