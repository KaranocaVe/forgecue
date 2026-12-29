# ADR-0013: Shared Binding Bridge (`forgecue-bridge`), `xtask` Automation, and Unified Cargo Workspace

- **Status:** Accepted
- **Date:** 2026-12-29

## Context

As ForgeCue grew to four first-party native desktop frontends (macOS, Windows 11, Linux GNOME, Linux KDE Plasma 6) and eight distribution channels, three sources of structural duplication and drift emerged:

1. **Duplicate FFI / C-ABI logic:** `crates/forgecue-ffi` (UniFFI for Swift) and `crates/forgecue-cabi` (C99 ABI for Windows C# and KDE C++20) independently maintained parallel DTO projections, query parsing, error mapping, observer loops, and helper wrappers, allowing subtle contract drift (e.g., `add_account_public` originally existing only on C-ABI, and `forgecue-cabi` pulling in `forgecue-adapters` solely for a loopback test override).
2. **Embedded Python in `justfile` / `just/*.just`:** Repository governance, 12-language localization verification, WinGet/Scoop/AUR/Sparkle appcast manifest generation, release notes composition, and Release Please PR syncing lived in ~1,900 lines of untyped inline Python heredocs inside `.just` files with no unit tests or compiler checks.
3. **Dual Cargo workspaces and lockfiles:** `apps/linux-gnome` maintained its own standalone `Cargo.lock`, duplicated `[profile.release]` and lint rules, required dual `cargo audit` and dual SBOM generation (`cargo-metadata-gnome-sbom.json`), and risked dependency version skew against root crates.

## Decision

1. **Extract `crates/forgecue-bridge` (`publish = false`, `#![forbid(unsafe_code)]`, `#![deny(clippy::panic)]`):**
   - Centralizes all shared DTO structs, domain-to-bridge mappers (including Core-computed `display_container_name`, `display_actor_label`, `is_destructive_done`, `is_safe_for_auto_done`), query builders, RFC 7396 `patch_config_json`, pure helpers (`plural_category`, `parse_and_normalize_shortcut`, `plan_notification_delivery`, `supported_languages`, `resolve_language`), Tokio runtime lifecycle, and FIFO observer loops.
   - Defines the single canonical `BRIDGE_CONTRACT_VERSION = "0.7.0"` shared by both `forgecue-ffi` and `forgecue-cabi` and enforced against `crates/forgecue-cabi/include/forgecue_cabi.h` by `just check-repo`.
   - Depends strictly on the public `forgecue` SDK (using `EngineBuilder::with_github_api_base_override` for ephemeral numeric-loopback harnesses), eliminating the `forgecue-adapters` dependency from both binding crates completely.
   - Verified via 75/75 C-ABI surface tests (`crates/forgecue-cabi/tests/full_surface.rs`) and cross-layer side-by-side FFI ↔ C-ABI parity tests (`crates/forgecue-ffi/tests/full_surface_and_parity.rs`).

2. **Extract `crates/xtask` (`publish = false`, `#![forbid(unsafe_code)]`):**
   - Moves all structured governance, localization, and packaging generator logic (`check-repo`, `check-l10n`, `generate-winget`, `generate-scoop`, `generate-aur`, `generate-appcast`, `release-notes`, `sync-release-pr`) into a type-checked, unit-tested Rust workspace binary invoked transparently by `justfile` / `just/*.just`.
   - Adds `shellcheck` enforcement across all remaining Bash recipes in `justfile` and `just/*.just` directly inside `xtask check-repo`, while retaining the strict "no standalone `scripts/` directory" policy.

3. **Unify `apps/linux-gnome` into the root Cargo workspace:**
   - Adds `apps/linux-gnome` to root `[workspace].members` while keeping it out of `[workspace].default-members` so non-GTK hosts (macOS, Windows, headless Linux) still run `cargo test` without GTK 4 headers.
   - `apps/linux-gnome/Cargo.toml` inherits `version`, `edition`, `license`, `repository`, `[lints]`, and `[profile.release]` from root `Cargo.toml` (enforced mechanically by `xtask check-repo`), leaving one single root `Cargo.lock` and one single release SBOM (`cargo-metadata-sbom.json`).

## Consequences

- `forgecue-ffi` and `forgecue-cabi` become thin, lockstep wire adapters sharing one tested contract (`0.7.0`) and zero internal crate dependencies.
- Packaging generators and repository/l10n governance gain compile-time safety, fast offline execution, and Rust unit tests (`cargo test -p xtask`).
- Dependency audits (`cargo deny check`, `cargo audit`), Release Please lockfile sync, Flatpak source generation, and Nix flake builds all operate against one single `Cargo.lock`.
