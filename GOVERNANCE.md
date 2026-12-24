# Governance

This document describes how **ForgeCue** is governed and how technical decisions are made. It reflects the current reality of an early-stage open-source project and will evolve as the contributor community grows.

## Roles

- **Project Lead / Core Maintainer(s)**: Hold commit/merge rights, oversee Rust Core correctness, security invariants, public SDK API evolution, and release signing.
- **Area Maintainers (as the community grows)**: Trusted contributors with deep expertise in a specific subsystem (e.g., a Forge adapter, Windows WinUI 3 frontend, Linux GTK/Qt frontend, or macOS frontend) who review PRs and maintain quality gates for their area.
- **Contributors**: Anyone submitting issues, bug reports, tests, documentation, adapters, or pull requests.

## Decision-Making Process

1. **Routine changes** (bug fixes, test additions, documentation improvements, non-breaking adapter fixes) are reviewed and merged through standard Pull Requests after passing CI.
2. **Significant architectural or breaking SDK/FFI changes** must be proposed via a GitHub Issue or an Architecture Decision Record (`docs/adr/NNNN-*.md`) describing the problem, options considered, trade-offs, and migration impact before merging.
3. **Core Quality Priority**: Whenever a trade-off arises between frontend convenience and Rust Core correctness, security, or cross-platform neutrality, **Rust Core quality takes precedence**.

## Release & Versioning Policy

- ForgeCue uses Semantic Versioning (`0.x` while public SDK and FFI contracts stabilize prior to `1.0.0`).
- Rust source-level SDK compatibility and binary FFI ABI compatibility are tracked separately (see [docs/BUILD_AND_RELEASE.md](docs/BUILD_AND_RELEASE.md)).
- Releases require all applicable Core quality gates and platform CI checks to pass without suppression.

## Becoming a Maintainer

Active contributors who consistently demonstrate strong engineering judgment, respect for Core invariants, and constructive reviews may be invited by existing maintainers to take ownership of an adapter, frontend, or Core subsystem.
