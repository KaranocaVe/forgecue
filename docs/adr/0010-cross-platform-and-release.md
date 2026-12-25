# ADR-0010: Cross-Platform Strategy and Release Pipeline

- **Status:** Accepted
- **Date:** 2026-12-24

## Context

Phase 1 delivers macOS native GUI plus cross-platform Rust Core and CLI, while preserving a clean path for Windows (WinUI 3), Linux (GTK/Qt), and mobile frontends without redesigning Core.

## Decision

1. **Core CI matrix:** Every push/PR validates `forgecue` Core and CLI across `macos-latest`, `ubuntu-latest`, and `windows-latest`.
2. **No Apple assumptions in Core:** All platform capabilities live behind `forgecue-platform` traits; macOS-only code is confined to `apps/macos/` and `bindings/swift/`.
3. **Unified initial versioning:** Workspace crates, CLI, and macOS app share `0.x` SemVer (currently `0.4.1`) initially for low maintenance overhead, with explicit FFI contract versioning (`ffi_contract_version()`) so components can decouple if needed later.
4. **Honest release automation:** Tag-driven GitHub Actions builds macOS Universal Binary (arm64 + x86_64) `.app`/DMG, multi-platform CLI tarballs/zips, SHA-256 checksums, and Cargo dependency inventory (`cargo-metadata-sbom.json`). Code signing, Apple notarization, Sparkle appcast publishing, and crates.io publishing execute strictly when required secrets are configured—never faked.

## Consequences

- Core builds cleanly without Xcode on Linux and Windows.
- Future platform maintainers can plug into `forgecue` directly via UniFFI or C ABI following `docs/ADDING_A_FRONTEND.md`.
