# ForgeCue Roadmap

This roadmap communicates direction without fabricating delivery dates. All platform clients consume the public `forgecue` Rust SDK and thin FFI contracts without modifying Core business logic.

## Current (Delivered — `v0.6.0`)

- Cross-platform Rust Core (`forgecue-models`, `forgecue-platform`, `forgecue-adapters`, `forgecue-core`)
- Public Rust SDK (`forgecue`) with Rustdoc, doctests, and runnable examples
- Standalone CLI (`forgecue-cli`) built strictly on the public SDK, released across 6 targets (macOS `aarch64`/`x86_64`, Linux `x86_64`/`aarch64`, Windows `x86_64`/`aarch64`)
- Deterministic UniFFI 0.33 Swift bindings (`crates/forgecue-ffi` + `ForgeCueFFI.xcframework`) and panic-free C99 ABI (`crates/forgecue-cabi`, contract `0.6.0`)
- **Native macOS client (`apps/macos/`)** — Swift 6 / SwiftUI + minimal AppKit/Carbon system bridges, macOS 15+ baseline, native Liquid Glass on macOS 26+, Sparkle 2 built-in auto-updates, English & Simplified Chinese
- **Native Windows 11 client (`apps/windows/`)** — .NET 8 C# / WinUI 3 (Windows App SDK 1.8) + Fluent 2 (`MicaBackdrop` Outlook dual-sheet, unified Reading Document, 15 Fluent `PathIcon` glyphs, 4-card visual theme selector, `DesktopAcrylicBackdrop` tray flyout, CommunityToolkit `SettingsCard`/`SettingsExpander`, Velopack built-in auto-updates), `win-x64` & `win-arm64`, English & Simplified Chinese
- **Native Linux GNOME 48 client (`apps/linux-gnome/`)** — Rust GTK 4.14 + Libadwaita 1.7 (`io.forgecue.Gnome`, adaptive 3-pane split layout, hierarchical Accounts tree, editorial unboxed reader, 15 symbolic SVGs, 3-card style picker, Velopack AppImage auto-updates, zero FFI, `#![forbid(unsafe_code)]`), English & Simplified Chinese
- **Native Linux KDE Plasma 6 client (`apps/linux-kde/`)** — C++20 Qt 6.6 + QML + Kirigami 6 + Kirigami Addons + Breeze (`org.forgecue.kde`, resizable `SplitView`, unified `View` reader, Dolphin `StatusBar`, 15 monochrome Breeze SVGs, `ThemePreviewPicker`, `KStatusNotifierItem`, `KNotification`, `Settings.ConfigurationView` + `FormCard`, Velopack AppImage auto-updates), English & Simplified Chinese
- Full Gitify v8.4.0 feature parity across GitHub (Cloud, Data Residency, GHES), GitLab (Cloud & Self-Managed), Gitea/Forgejo/Codeberg, and Bitbucket Cloud, plus 11 additional built-in sources (Bitbucket Data Center, Gitee, GitCode, Hugging Face Hub, Gerrit, Linear, Discourse, Sentry, Gotify, ntfy, Atom/RSS/JSON Feeds) and open custom `ForgeAdapter` extensibility via `forgecue::adapter_kit`
- Multi-channel distribution & CI/CD: Homebrew Tap (`karanocave/forgecue`), Scoop Bucket (`KaranocaVe/scoop-forgecue`), WinGet (`microsoft/winget-pkgs`), GitHub Pages signed Ed25519 APT & RPM/DNF repositories + Sparkle `appcast.xml`, Nix Flake, Velopack Linux AppImages, plus in-repo Arch `PKGBUILD` and Flatpak manifests

## Planned

- Developer ID signing & Apple notarization for macOS Universal DMG, Authenticode-signed Windows releases, crates.io publishing, and optional external Flathub / AUR listings
- Additional Source & Forge Adapters (Azure DevOps, SourceHut, CodeCommit, PagerDuty)
- Deeper OS integrations (macOS Spotlight / App Intents, Windows Jump Lists, GNOME Shell search provider, KRunner plugin)

## Potential

- Native iOS / iPadOS companion client (SwiftUI reusing `ForgeCueFFI.xcframework`)
- Native Android companion client (Jetpack Compose via Kotlin bindings)
- Terminal User Interface (`forgecue-tui` built directly on `forgecue`)
- Optional headless daemon mode (`forgecued`) for multi-client setups
- Third-party editor and launcher integrations
