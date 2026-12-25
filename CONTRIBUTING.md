# Contributing to ForgeCue

Thank you for your interest in contributing to **ForgeCue**! We welcome contributions across Rust Core, Forge adapters, the CLI, language bindings, native platform frontends, tests, benchmarks, and documentation.

## Architectural Ground Rules

Before writing code, please read [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) and [AGENTS.md](AGENTS.md):

1. **Shared Core, Native Frontends**: Business logic belongs in Rust Core (`crates/forgecue-*`), never duplicated in Swift or future frontends.
2. **Public SDK Discipline**: The CLI (`forgecue-cli`) and third-party consumers must interact strictly through `forgecue`'s public API. If the CLI needs a capability that `forgecue` does not expose, improve the public SDK rather than bypassing it.
3. **Thin FFI Layer**: `forgecue-ffi` maps `forgecue::Engine` into UniFFI types without reimplementing notification rules or leaking Rust panics.
4. **Honest Verification**: Do not submit stubbed features, skipped tests, or unverified claims. Every bug fix affecting Core correctness should include a regression test.

## Development Setup

### Rust Core & CLI (macOS, Linux, Windows)

You do **not** need Xcode to build or test Rust Core or the CLI.

- Install Rust `1.89+` via [rustup](https://rustup.rs/).
- Optionally install [`just`](https://github.com/casey/just) for unified task commands.

```bash
cargo test --workspace --exclude forgecue-benchmarks
cargo test --doc -p forgecue
cargo clippy --workspace --all-targets -- -D warnings -W clippy::cognitive_complexity
cargo fmt --all -- --check
```

### macOS Native Client & Swift Bindings

- macOS `15.0+` with Xcode (Swift 6 toolchain).
- Run `./scripts/generate-swift-bindings.sh` whenever `crates/forgecue-ffi` changes.
- Optional: restore project AI/design skills (e.g., Apple HIG `apple-design`) from `skills-lock.json` via `npx skills install` (skill directories under `.agents/skills/` are gitignored and must not be committed).
- Run tests across both Swift packages:

```bash
swift test --package-path bindings/swift
swift test --package-path apps/macos
```

## Contribution Guides by Area

- **Adding a new notification source / Git forge** (e.g., Azure DevOps, SourceHut): see [docs/ADDING_A_FORGE.md](docs/ADDING_A_FORGE.md). Include `wiremock` contract tests covering identity, notifications, actions, URL safety, and HTTP 401/403/429/5xx error mapping.
- **Building a new native frontend** (Windows WinUI 3, Linux GTK/Qt, iOS, Android, TUI): see [docs/ADDING_A_FRONTEND.md](docs/ADDING_A_FRONTEND.md) and [docs/FFI.md](docs/FFI.md).
- **Changing Core architecture or public SDK contracts**: open an issue first and include an ADR under `docs/adr/` if introducing a new architectural decision.

## Commit & Pull Request Conventions

- Use [Conventional Commits](https://www.conventionalcommits.org/) (e.g., `feat(adapters): ...`, `fix(core): ...`, `docs: ...`, `test(core): ...`).
- Keep pull requests focused and atomic.
- Fill out all relevant sections of `.github/PULL_REQUEST_TEMPLATE.md`, including cross-platform impact and security considerations.
- Update `docs/FEATURE_PARITY.md` if your change affects upstream parity behavior.

## Security & Sensitive Data

Never commit real Personal Access Tokens, OAuth client secrets, private URLs, or unredacted debug logs. Scrub all credentials from test fixtures and issue attachments. To report a security vulnerability, follow [SECURITY.md](SECURITY.md).
