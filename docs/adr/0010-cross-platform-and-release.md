# ADR-0010: Cross-Platform Strategy and Release Pipeline

- **Status:** Accepted
- **Date:** 2026-12-24

## Context

ForgeCue ships a cross-platform Rust Core and CLI alongside first-party native desktop frontends for macOS (SwiftUI / Liquid Glass), Windows 11 (WinUI 3 / Fluent 2), Linux GNOME 48 (GTK 4 / Libadwaita), and Linux KDE Plasma 6 (Qt 6 / Kirigami 6 / Breeze), while keeping a clean path for mobile and TUI clients without redesigning Core.

## Decision

1. **Multi-platform CI matrix:** Every push/PR validates `forgecue` Core and CLI across `macos-latest`, `ubuntu-latest`, and `windows-latest` (`ci-rust.yml`), plus dedicated native frontend pipelines for macOS (`ci-macos.yml`), Windows 11 `x64` & `arm64` (`ci-windows.yml`), Linux GNOME & KDE Plasma 6 on `fedora:42` (`ci-linux-gui.yml`), and workspace + GNOME security/license audits (`security.yml`).
2. **No OS lock-in in Core:** All platform capabilities live behind `forgecue-platform` traits; OS-specific UI code is strictly confined to `apps/macos/`, `apps/windows/`, `apps/linux-gnome/`, `apps/linux-kde/`, and `bindings/swift/`.
3. **Unified initial versioning:** Workspace crates, CLI, and native desktop apps share `0.x` SemVer (currently `0.5.1`) initially for low maintenance overhead, with explicit FFI/C ABI contract versioning (`ffi_contract_version()` and `forgecue_cabi_contract_version()`, currently `0.6.0`) so components can decouple if needed later.
4. **Honest multi-platform release automation:** Tag-driven GitHub Actions (`.github/workflows/release.yml`) builds macOS Universal Binary (`arm64` + `x86_64`) `.dmg` & `.app.zip`, Windows 11 self-contained portable zips (`x64` & `arm64`), Linux GNOME 48 & KDE Plasma 6 `x86_64` tarballs (with desktop/AppStream validation and verified `$ORIGIN/../lib` `RUNPATH` for KDE's bundled `libforgecue_cabi.so`), 6-target CLI tarballs/zips (macOS/Linux/Windows `x86_64` & `arm64`/`aarch64`), `SHA256SUMS.txt`, dual Cargo dependency inventories (`cargo-metadata-sbom.json` & `cargo-metadata-gnome-sbom.json`), and GitHub build provenance attestations. Code signing, Apple notarization, Homebrew Tap workflow dispatch, Sparkle appcast publishing, and crates.io publishing execute strictly when required secrets are configured—never faked.

## Consequences

- Core builds cleanly without Xcode, GTK, Qt, or Windows SDK on macOS, Linux, and Windows.
- All four native desktop platforms and 6 CLI architectures ship deterministically from a single Git tag while preserving exact macOS/CLI archive filenames required by `homebrew-forgecue`.
- Future platform maintainers can plug into `forgecue` directly, via UniFFI (`forgecue-ffi`), or via the C99 ABI (`forgecue-cabi`) following `docs/ADDING_A_FRONTEND.md`.
