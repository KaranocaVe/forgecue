# AGENTS.md — Contributor & AI Agent Engineering Guide

This guide defines the architectural invariants, build commands, and verification gates for working in the **ForgeCue** repository.

## Core Principle: Shared Core, Native Frontends

1. **All business logic lives in Rust Core** (`crates/forgecue-models`, `crates/forgecue-platform`, `crates/forgecue-adapters`, `crates/forgecue-core`) and is exposed strictly through the public `forgecue` SDK crate.
2. **Never duplicate domain logic in Swift, C#, C++/QML, GTK-rs, FFI, C ABI, or CLI.**
   - `crates/forgecue-cli` must depend **only** on `forgecue` (never directly on `forgecue-core`, `forgecue-adapters`, `rusqlite`, or `reqwest`).
   - `crates/forgecue-ffi` must stay a thin UniFFI adapter over `forgecue::Engine`.
   - `crates/forgecue-cabi` must stay a thin, panic-free C99 ABI adapter over `forgecue::Engine` (except the loopback-only ephemeral test override documented in `docs/adr/0011-c-abi-for-windows-and-kde.md`).
   - `apps/macos/`, `apps/windows/`, `apps/linux-gnome/`, and `apps/linux-kde/` handle native UI layout, OS integrations, and localization only.
3. **Never leak internals through public APIs.** Do not expose `rusqlite`, `reqwest`, or GUI types in `crates/forgecue/src/lib.rs`.
4. **No Electron, WebView, Chromium, Node.js, or mock stubs** masquerading as production functionality.

## Repository Layout

- `crates/forgecue-models/` — Domain models, filter/query engines, versioned config schema, error taxonomy.
- `crates/forgecue-platform/` — Cross-platform traits & OS adapters (`CredentialStore`, `AppPaths`, `Clock`, `UrlOpener`, `NetworkMonitor`).
- `crates/forgecue-adapters/` — Hardened HTTP client + 15 built-in source adapters (`git-forges`, `trackers`, `push-relays`, `feed`), `adapter_kit`, & `wiremock` contract tests.
- `crates/forgecue-core/` — SQLite WAL storage + migrations, atomic `ConfigService`, authoritative `StateStore`, `CoreEngine`, scheduler & concurrency tests.
- `crates/forgecue/` — Public top-level Rust SDK facade, Rustdoc, doctests, and runnable examples.
- `crates/forgecue-cli/` — Standalone CLI consumer of the public SDK.
- `crates/forgecue-ffi/` + `bindings/swift/` — UniFFI 0.33 bindings (`0.6.0`) and `ForgeCueFFI.xcframework`.
- `crates/forgecue-cabi/` — Panic-free C99 ABI (`0.6.0`, `include/forgecue_cabi.h`) powering Windows 11 and Linux KDE Plasma 6.
- `apps/macos/` — Pure Swift 6 / SwiftUI macOS 15+ (Liquid Glass on 26+) menu bar & 3-column inbox client with minimal AppKit/Carbon system bridges.
- `apps/windows/` — .NET 8 C# + WinUI 3 (Windows App SDK 1.8) + Fluent 2 client (`win-x64` & `win-arm64`) over `forgecue-cabi`.
- `apps/linux-gnome/` — Standalone Rust GTK 4.14 + Libadwaita 1.7 client (`io.forgecue.Gnome`) linking directly against `forgecue` (`#![forbid(unsafe_code)]`).
- `apps/linux-kde/` — C++20 + Qt 6.6 + QML + Kirigami 6 + Breeze client (`org.forgecue.kde`) over `forgecue-cabi`.
- `justfile` + `just/` — Single modular `just` command plane powering local development, packaging, repository governance, and all GitHub Actions CI/CD workflows (zero standalone shell/Python helper scripts).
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

macOS FFI & Native App (requires Xcode / Swift 6 and `just` on macOS):

```bash
# Regenerate UniFFI Swift bindings + XCFramework (pass "release 1" for universal arm64+x86_64)
just swift-bindings

# Test Swift FFI bindings and macOS app
just test-ffi-swift
just test-macos

# Assemble and verify native dist/ForgeCue.app (pass "release 1 1" for universal DMG)
just build-macos
just verify-macos
```

Windows 11, Linux GNOME & Linux KDE Plasma 6 frontends:

```bash
# C99 ABI shared/static library & Rust tests
cargo build --release -p forgecue-cabi
cargo test -p forgecue-cabi

# Windows 11 Core xUnit tests (runs on Windows, macOS, or Linux with .NET 8 SDK)
FORGECUE_CABI_DIR="$PWD/target/release" dotnet test apps/windows/ForgeCue.Core.Tests/ForgeCue.Core.Tests.csproj -c Release

# Linux GNOME (requires GTK 4.14+ & Libadwaita 1.7+)
cargo fmt --manifest-path apps/linux-gnome/Cargo.toml -- --check
cargo clippy --manifest-path apps/linux-gnome/Cargo.toml --all-targets -- -D warnings
cargo test --manifest-path apps/linux-gnome/Cargo.toml
cargo audit --file apps/linux-gnome/Cargo.lock

# Linux KDE Plasma 6 (requires Qt 6.6+, KF6 Kirigami 6 & Breeze)
cmake -S apps/linux-kde -B build-kde -G Ninja -DCMAKE_BUILD_TYPE=Release \
  -DFORGECUE_CABI_LIB_DIR="$PWD/target/release" \
  -DFORGECUE_CABI_INCLUDE_DIR="$PWD/crates/forgecue-cabi/include"
cmake --build build-kde
ctest --test-dir build-kde --output-on-failure
```

All local and CI workflows share the unified `justfile` + `just/*.just` command plane (`just --list` for all recipes, including `just check-repo`, `just verify-rust`, `just test-cabi`, `just test-gnome`, `just test-kde`, `just test-windows-core`, `just build-macos`, `just benchmark`, `just skills-install`).

## Agent Skills (`skills-lock.json`)

- Project-scoped agent skills (such as `dickwu/apple-design-skill` for Apple HIG / macOS Liquid Glass reviews) are tracked strictly via the lockfile manifest `skills-lock.json`.
- Skill bodies installed under `.agents/skills/` are gitignored and **must never be committed** to the repository.
- Restore configured skills locally at any time with:

```bash
npx skills install
```

## App Icon Pipeline

- The authoritative macOS app icon is an Apple Icon Composer layered bundle at `apps/macos/Assets/AppIcon.icon/` (full-bleed 1024×1024 vector SVG layers + `icon.json`, supporting macOS 26+ Liquid Glass Default/Dark/Clear/Tinted appearances).
- `just build-macos` (`just/macos.just`) compiles `AppIcon.icon` via `xcrun actool` into `Assets.car` + `AppIcon.icns` on Xcode 26+ (used in `ci-macos.yml` on `macos-26` with `MACOSX_DEPLOYMENT_TARGET=15.0`), falling back cleanly to `xcrun actool` on `apps/macos/Assets/Assets.xcassets` when building locally with Xcode 16.

## Coding & Security Rules

- Production Rust code must not use `unwrap()`, `dbg!`, `todo!`, or `unimplemented!`.
- Never log tokens, `Authorization`/`PRIVATE-TOKEN` headers, or user credentials; wrap secrets in `secrecy::SecretString`.
- Never weaken TLS certificate verification or allow cross-origin credential forwarding on HTTP redirects.
- Never embed upstream Gitify production OAuth Client IDs.
- Use **Conventional Commits** (`feat(core): ...`, `fix(macos): ...`, `docs: ...`, `perf: ...`, `ci: ...`).
- Keep `docs/FEATURE_PARITY.md` and `docs/adr/` synchronized with implementation changes.
