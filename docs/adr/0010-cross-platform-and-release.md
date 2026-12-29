# ADR-0010: Cross-Platform Strategy and Release Pipeline

- **Status:** Accepted (Updated 2026-12-29; see also [ADR-0013](0013-bridge-unification-and-xtask.md))
- **Date:** 2026-12-24

## Context

ForgeCue ships a cross-platform Rust Core and CLI alongside first-party native desktop frontends for macOS (SwiftUI / Liquid Glass), Windows 11 (WinUI 3 / Fluent 2), Linux GNOME 48 (GTK 4 / Libadwaita), and Linux KDE Plasma 6 (Qt 6 / Kirigami 6 / Breeze), while keeping a clean path for mobile and TUI clients without redesigning Core.

## Decision

1. **Unified CI Gate & Security Pipeline:** Every push/PR runs through `.github/workflows/ci-gate.yml` (which uses `dorny/paths-filter` to dispatch only affected suites and aggregates results into one required `CI Gate` check):
   - Always runs `ci-governance.yml` (`just check-repo` via `crates/xtask`, 12-language `check-l10n`, `shellcheck` over `.just` Bash recipes, SHA-256 verified `actionlint`, `zizmor`, and offline `lychee` Markdown link/anchor verification).
   - Validates Rust Core, SDK, Bridge, C-ABI, FFI, and CLI across `macos-latest`, `ubuntu-latest`, and `windows-latest` (`ci-rust.yml`), plus native frontend pipelines for macOS (`ci-macos.yml`), Windows 11 `x64` & `arm64` (`ci-windows.yml`), Linux GNOME & KDE Plasma 6 on **`fedora:44`** (`ci-linux-gui.yml`), Linux packaging & Nix/DEB/RPM/AppImage/AUR/Flatpak verification (`ci-packaging.yml`), and unified-lockfile `cargo-deny`/`cargo-audit` + Dependency Review (`security.yml`).
   - Multi-language CodeQL Advanced Setup (`.github/workflows/codeql.yml`) analyzes `actions`, `rust`, `csharp`, and `c-cpp` on pushes/PRs to `main` and weekly schedules.
   - All GitHub Actions are 40-char SHA-pinned, Dependabot enforces a 7-day `cooldown`, and `apps/linux-gnome` is unified into the root Cargo workspace (single `Cargo.lock`, single `cargo-metadata-sbom.json`; see [ADR-0013](0013-bridge-unification-and-xtask.md)).
2. **No OS lock-in in Core:** All platform capabilities live behind `forgecue-platform` traits; OS-specific UI code is strictly confined to `apps/macos/`, `apps/windows/`, `apps/linux-gnome/`, `apps/linux-kde/`, and `bindings/swift/`.
3. **Unified versioning & independent bridge contract:** Workspace crates, CLI, and native desktop apps share `0.x` SemVer (currently `0.6.4`) automated via **Release Please** (`.github/workflows/release-please.yml`), with explicit FFI/C ABI contract versioning (`forgecue_bridge::BRIDGE_CONTRACT_VERSION`, currently `0.7.0`) so components can decouple if needed later.
4. **Honest multi-channel release automation:** Release Please (and manual `v*.*.*` tag pushes) drive `.github/workflows/release.yml`, with signing and downstream publishing jobs scoped to the protected GitHub **`release` Environment** (`main` + `v*.*.*`). Each release produces:
   - **macOS Universal Binary (`arm64` + `x86_64`):** strictly **DMG-only** (`ForgeCue-<ver>-macos.dmg`, no `.app.zip`) with Sparkle 2 Ed25519 appcast published to GitHub Pages.
   - **Windows 11 (`x64` & `arm64`):** self-contained .NET 8 / WinUI 3 (`Microsoft.WindowsAppSDK` `2.7.2`) Velopack `Setup.exe`, `Portable.zip`, `.nupkg`, `RELEASES-win-*`, and `releases.win-*.json`.
   - **Linux GNOME 48 & KDE Plasma 6 (`x86_64`):** `debian:trixie` builds portable `.tar.gz`, `.deb`, and self-updating Velopack AppImages (`ForgeCueGnome` / `ForgeCueKde`); `fedora:44` builds `.rpm` packages (with desktop/AppStream validation and verified `$ORIGIN/../lib` `RUNPATH` for KDE's bundled `libforgecue_cabi.so`).
   - **6-target CLI:** macOS/Linux/Windows `x86_64` & `arm64`/`aarch64` archives plus Linux `.deb` (`amd64`/`arm64`) and `.rpm` (`x86_64`/`aarch64`).
   - **Verification, SBOM & Provenance:** Pre-release 34-asset completeness gate, self-verified `SHA256SUMS.txt` (`sha256sum -c`), unified `cargo-metadata-sbom.json`, SHA-pinned `actions/attest-build-provenance@v4`, Ed25519 GPG-signed APT & RPM repos on GitHub Pages with live post-release verification (`just release-verify-pages`), and downstream channel dispatch (Homebrew Tap, Scoop Bucket, WinGet via Komac, AUR) executed strictly when required secrets are configured—never faked.

## Consequences

- Core builds cleanly without Xcode, GTK, Qt, or Windows SDK on macOS, Linux, and Windows (`default-members` excludes `apps/linux-gnome`).
- All four native desktop platforms, 6 CLI architectures, and signed APT/RPM/Sparkle distribution channels ship deterministically from one Release Please merge or Git tag.
- Future platform maintainers can plug into `forgecue` directly, via UniFFI (`forgecue-ffi`), or via the C99 ABI (`forgecue-cabi`) following `docs/ADDING_A_FRONTEND.md`.
