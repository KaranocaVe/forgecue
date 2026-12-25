# ForgeCue Roadmap

This roadmap communicates direction without fabricating delivery dates. All future platform clients are designed to consume the public `forgecue` Rust SDK and FFI contracts without modifying Core business logic.

## Current (Delivered in This Milestone)

- Cross-platform Rust Core (`forgecue-models`, `forgecue-platform`, `forgecue-adapters`, `forgecue-core`)
- Public Rust SDK (`forgecue`) with Rustdoc, doctests, and runnable examples
- Standalone CLI (`forgecue-cli`) built strictly on the public SDK
- Deterministic UniFFI 0.33 Swift bindings and `ForgeCueFFI.xcframework`
- Native macOS menu bar & 3-column inbox application (pure SwiftUI with minimal AppKit/Carbon system bridges, macOS 15+ baseline, native Liquid Glass on macOS 26+, English & Simplified Chinese)
- Full Gitify v8.4.0 feature parity across GitHub (Cloud, Data Residency, GHES), GitLab (Cloud & Self-Managed), Gitea/Forgejo/Codeberg, and Bitbucket Cloud, plus 11 additional built-in sources (Bitbucket Data Center, Gitee, GitCode, Hugging Face Hub, Gerrit, Linear, Discourse, Sentry, Gotify, ntfy, Atom/RSS/JSON Feeds) and open custom `ForgeAdapter` extensibility via `forgecue::adapter_kit`
- Open-source GitHub repository, CI/CD, security, and release infrastructure

## Planned

- Native Windows GUI (WinUI 3 via UniFFI C# bindings / `forgecue-ffi`)
- Native Linux GUI (GTK 4 / Libadwaita or Qt 6 via `forgecue` Rust SDK or C ABI)
- Additional Source & Forge Adapters (Azure DevOps, SourceHut, CodeCommit, PagerDuty)
- Expanded Rust SDK ecosystem & crates.io publishing
- Deeper platform integrations (Spotlight / Quick Look / macOS Shortcuts & App Intents)

## Potential

- Native iOS / iPadOS companion client (SwiftUI reusing `ForgeCueFFI.xcframework`)
- Native Android companion client (Jetpack Compose via UniFFI Kotlin bindings)
- Terminal User Interface (`forgecue-tui` built directly on `forgecue`)
- Optional headless daemon mode (`forgecued`) for multi-client setups
- Third-party editor and raycast/launcher integrations
