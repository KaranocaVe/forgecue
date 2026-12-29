# Contributing to ForgeCue

Thank you for your interest in contributing to **ForgeCue**! We welcome contributions across Rust Core, Forge adapters, the CLI, language bindings, native platform frontends, tests, benchmarks, and documentation.

## Architectural Ground Rules

Before writing code, please read [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) and [AGENTS.md](AGENTS.md):

1. **Shared Core, Native Frontends**: Business logic belongs in Rust Core (`crates/forgecue-*`), never duplicated in macOS, Windows 11, Linux GNOME, Linux KDE Plasma 6, or future frontends.
2. **Public SDK Discipline**: The CLI (`forgecue-cli`), GNOME client (`apps/linux-gnome`), shared bridge (`crates/forgecue-bridge`), and third-party consumers must interact strictly through `forgecue`'s public API. If a consumer needs a capability that `forgecue` does not expose, improve the public SDK rather than bypassing it.
3. **Thin FFI & C ABI Layers**: `forgecue-bridge` (`0.7.0`, `#![forbid(unsafe_code)]`) unifies shared DTOs, projections, helpers, and runtime/observer plumbing; `forgecue-ffi` (UniFFI 0.33 for Swift) and `forgecue-cabi` (C99 ABI, 75 symbols for Windows C# and KDE C++20) stay thin wire adapters without reimplementing notification rules or leaking Rust panics.
4. **Honest Verification**: Do not submit stubbed features, skipped tests, or unverified claims. Every bug fix affecting Core correctness should include a regression test.

## Development Setup

### Rust Core, Bridge, CLI & `xtask` (macOS, Linux, Windows)

You do **not** need Xcode or GTK to build or test Rust Core, the CLI, or `crates/xtask` (all Rust crates share one unified root `Cargo.lock`, with `apps/linux-gnome` excluded from `default-members`).

- Install Rust `1.89+` (`1.92+` when building `apps/linux-gnome`) via [rustup](https://rustup.rs/) and [`just`](https://github.com/casey/just) (`just --list` shows every build, test, packaging, and governance recipe; structured governance and packaging tasks are implemented in `crates/xtask`).

```bash
just verify-rust
just check-repo
```

### macOS Native Client & Swift Bindings

- macOS `15.0+` with Xcode (Swift 6 toolchain) and `just`.
- Run `just swift-bindings` whenever `crates/forgecue-bridge` or `crates/forgecue-ffi` changes.
- Optional: restore project AI/design skills (e.g., Apple HIG `apple-design`) from `skills-lock.json` via `just skills-install` (skill directories under `.agents/skills/` are gitignored and must not be committed).
- Run tests across both Swift packages:

```bash
just test-ffi-swift
just test-macos
```

### Windows 11, Linux GNOME & Linux KDE Plasma 6 Clients

- **Windows 11 (`apps/windows/`)**: Targets `net8.0-windows10.0.22621.0` with `Microsoft.WindowsAppSDK 2.7.2`, `Microsoft.Windows.SDK.BuildTools 10.0.28000.3231`, and `CommunityToolkit.WinUI.Controls.* 8.3.x` (.NET 8 SDK + .NET 10 SDK for Velopack `vpk`). Run `just test-windows-core` on any host (or `just build-cabi` + `dotnet test apps/windows/ForgeCue.Core.Tests/ForgeCue.Core.Tests.csproj -c Release` and `dotnet publish apps/windows/ForgeCue.App/ForgeCue.App.csproj` on Windows).
- **Linux GNOME 48 (`apps/linux-gnome/`)**: Member of the unified root Cargo workspace; requires GTK 4.14+, Libadwaita 1.7+, and Rust 1.92+. Run `just test-gnome` and `just gnome-check-metadata`.
- **Linux KDE Plasma 6 (`apps/linux-kde/`)**: Requires Qt 6.6+, CMake 3.24+, Ninja, Extra CMake Modules, KF6 Kirigami 6, and Breeze. Run `just test-kde` and `just kde-check-metadata`.
- **Localization (12 languages)**: Native catalogs live per platform (`Localizable.xcstrings`, MRT Core `.resw` → `ForgeCue.pri`, GNU gettext `.po`, KDE `KI18n` `.po`; see [ADR-0012](docs/adr/0012-native-per-platform-localization.md)). Run `just check-l10n` whenever UI strings change.
- **CI Gate**: Pull requests are gated by `.github/workflows/ci-gate.yml` (which dispatches affected suites + always-on governance/l10n/`shellcheck`/`actionlint`/`zizmor`/`lychee`) alongside `.github/workflows/codeql.yml`.

See [docs/BUILD_AND_RELEASE.md](docs/BUILD_AND_RELEASE.md) for exact platform build and packaging commands.

## Contribution Guides by Area

- **Adding a new notification source / Git forge** (e.g., Azure DevOps, SourceHut): see [docs/ADDING_A_FORGE.md](docs/ADDING_A_FORGE.md). Include `wiremock` contract tests covering identity, notifications, actions, URL safety, and HTTP 401/403/429/5xx error mapping.
- **Working on native frontends or adding a new one** (macOS, Windows 11, Linux GNOME, Linux KDE Plasma 6, or new iOS, Android, TUI clients): see [docs/ADDING_A_FRONTEND.md](docs/ADDING_A_FRONTEND.md) and [docs/FFI.md](docs/FFI.md).
- **Improving or adding translations**: see [docs/adr/0012-native-per-platform-localization.md](docs/adr/0012-native-per-platform-localization.md) and verify parity with `just check-l10n`.
- **Changing Core architecture or public SDK contracts**: open an issue first and include an ADR under `docs/adr/` if introducing a new architectural decision.

## Commit & Pull Request Conventions

- Use [Conventional Commits](https://www.conventionalcommits.org/) (e.g., `feat(adapters): ...`, `fix(core): ...`, `docs: ...`, `test(core): ...`).
- Keep pull requests focused and atomic.
- Fill out all relevant sections of `.github/PULL_REQUEST_TEMPLATE.md` (or use a specialized template via `?template=forge_adapter.md`, `?template=frontend_ui.md`, or `?template=localization.md`), including cross-platform impact and security considerations.
- Update `docs/FEATURE_PARITY.md` if your change affects upstream parity behavior.

## Security & Sensitive Data

Never commit real Personal Access Tokens, OAuth client secrets, private URLs, or unredacted debug logs. Scrub all credentials from test fixtures and issue attachments. To report a security vulnerability, follow [SECURITY.md](SECURITY.md).
