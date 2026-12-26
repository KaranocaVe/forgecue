<p align="center">
  <img src="assets/logo.png" width="112" height="112" alt="ForgeCue" />
</p>

<h1 align="center">ForgeCue</h1>

<p align="center">
  <strong>One quiet, native inbox for GitHub, GitLab, Linear, Sentry, and every tool you ship with.</strong>
</p>

<p align="center">
  <a href="https://github.com/KaranocaVe/forgecue/releases/latest"><img src="https://img.shields.io/github/v/release/KaranocaVe/forgecue?label=Release&color=0969da" alt="Latest Release" /></a>
  <a href="#download"><img src="https://img.shields.io/badge/Platforms-macOS%20%C2%B7%20Windows%2011%20%C2%B7%20Linux-2ea44f" alt="Platforms: macOS, Windows 11, Linux" /></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/License-MIT-6e7681" alt="MIT License" /></a>
</p>

<p align="center">
  <strong>English</strong> · <a href="README.zh-CN.md">简体中文</a>
  &nbsp;&nbsp;|&nbsp;&nbsp;
  <a href="#download">Download</a> · <a href="#everything-in-one-inbox">Integrations</a> · <a href="#command-line--rust-sdk">CLI &amp; SDK</a> · <a href="docs/ARCHITECTURE.md">Docs</a>
</p>

<br />

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/showcase-hero-dark.png" />
    <source media="(prefers-color-scheme: light)" srcset="assets/showcase-hero-light.png" />
    <img src="assets/showcase-hero-light.png" width="100%" alt="ForgeCue desktop inbox and menu bar popover on macOS" />
  </picture>
</p>

---

Pull requests on GitHub, self-hosted GitLab reviews, Linear tasks, Sentry alerts, Gotify pings, and release feeds—most developers scatter these across browser tabs, email filters, and memory-hungry web wrappers.

**ForgeCue** brings all of them into a single desktop inbox that stays out of your way until something needs your attention. Instead of wrapping a browser inside Electron, ForgeCue pairs one fast, local-first Rust engine with truly native apps for **macOS**, **Windows 11**, **Linux GNOME**, and **Linux KDE Plasma 6**.

## Native on Every Desktop

Every ForgeCue client is built with the platform's own design language, system materials, notifications, and keyboard habits—never a one-size-fits-all web view.

### macOS
Lives in your menu bar with a quick-triage popover and a full three-column inbox window, adapting natively to Liquid Glass on macOS 26+ (with macOS 15 support) and automatic in-app updates.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/showcase-macos-settings-dark.png" />
    <source media="(prefers-color-scheme: light)" srcset="assets/showcase-macos-settings-light.png" />
    <img src="assets/showcase-macos-settings-light.png" width="96%" alt="ForgeCue macOS menu bar popover and Settings" />
  </picture>
</p>

### Windows 11
Crafted with Fluent 2 and WinUI 3, featuring an Outlook-style reading pane, a translucent system tray flyout, native Windows notifications, and automatic updates.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/showcase-windows-dark.png" />
    <source media="(prefers-color-scheme: light)" srcset="assets/showcase-windows-light.png" />
    <img src="assets/showcase-windows-light.png" width="100%" alt="ForgeCue on Windows 11 with system tray flyout" />
  </picture>
</p>

### Linux — GNOME
Built natively with **GTK 4 + Libadwaita**, integrating cleanly with Adwaita light and dark styles, adaptive panes, and desktop notifications.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/showcase-gnome-dark.png" />
    <source media="(prefers-color-scheme: light)" srcset="assets/showcase-gnome-light.png" />
    <img src="assets/showcase-gnome-light.png" width="94%" alt="ForgeCue on Linux GNOME" />
  </picture>
</p>

### Linux — KDE Plasma 6
Built natively with **Qt 6 + Kirigami 6 + Breeze**, with resizable split views, keyboard-first triage, Plasma tray integration, and Breeze theming.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/showcase-kde-dark.png" />
    <source media="(prefers-color-scheme: light)" srcset="assets/showcase-kde-light.png" />
    <img src="assets/showcase-kde-light.png" width="94%" alt="ForgeCue on Linux KDE Plasma 6" />
  </picture>
</p>

## Everything in One Inbox

Connect as many personal, work, and self-hosted accounts as you need across **15 built-in sources**:

| Category | Supported Sources |
| --- | --- |
| **Git & Code Review** | GitHub (Cloud, Enterprise Server & `*.ghe.com`), GitLab (Cloud & Self-Managed), Gitea / Forgejo / Codeberg, Bitbucket Cloud & Data Center, Gitee, GitCode, Hugging Face Hub, Gerrit |
| **Issues & Community** | Linear, Discourse |
| **Alerts, Push & Feeds** | Sentry, Gotify, ntfy, Atom / RSS / JSON Feeds |

- **Triage without context-switching** — Inspect CI checks, review approvals, labels, reactions, and thread context directly inside ForgeCue. Mark as read, mark done, resolve Sentry issues, or unsubscribe from noisy threads with keyboard shortcuts or batch actions.
- **Keep signal, mute noise** — Hide bot chatter, filter by repository, organization, author, source, or urgency, group your inbox by repository, account, category, or date, and customize badge and desktop alert rules per account.
- **Fast offline, gentle on API quotas** — Notifications and details are cached locally so the app opens instantly even offline, uses conditional requests to save rate limits, and recovers cleanly after sleep or network drops.
- **Private by design** — ForgeCue talks directly to your services with no intermediary server. Tokens stay in your OS credential store (macOS Keychain, Windows Credential Manager, Linux Secret Service). Sign in via Personal Access Token, GitHub OAuth Device Flow, or an existing `gh` CLI login.
- **Native localization in 12 languages** — Available in English, 简体中文, 繁體中文, 日本語, 한국어, Deutsch, Français, Español, Português (Brasil), Русский, Italiano, and Polski, built with each operating system's native localization system (Xcode String Catalog, WinUI MRT Core, GNU gettext, and KDE `KI18n`) for authentic platform idioms and instant language switching.
- **Smooth switch from Gitify** — Covers Gitify's full workflow across accounts, filters, and actions, with built-in import for non-sensitive Gitify settings.

## Light Enough to Forget It's Running

Measured on the same Apple Silicon Mac (Apple M5, 32 GB RAM) comparing **ForgeCue** (`v0.1.0`) side by side against **Gitify** (`v8.4.0`, Electron):

| Metric | Electron (Gitify `v8.4.0`) | ForgeCue (Native) | Difference |
| --- | ---: | ---: | --- |
| App size on disk (`arm64`) | 266.2 MB | **15.6 MB** | **17× smaller** |
| Idle memory footprint | 203.0 MB | **22.0 MB** | **9.2× lower** |
| Running processes | 5 processes | **1 process** | **5× fewer** |
| Idle CPU | 0.0% | **0.0%** | — |

*Full test setup, methodology, and core microbenchmarks are documented in [docs/BENCHMARKS.md](docs/BENCHMARKS.md).*

## Download

All releases, checksums, and build provenance attestations are published on [GitHub Releases](https://github.com/KaranocaVe/forgecue/releases) and the [ForgeCue Distribution Hub](https://karanocave.github.io/forgecue/).

### macOS (macOS 15+, Apple Silicon & Intel)

```bash
brew tap karanocave/forgecue
brew install --cask forgecue
```

Or download **`ForgeCue-<version>-macos.dmg`** from [GitHub Releases](https://github.com/KaranocaVe/forgecue/releases). Includes automatic updates via Sparkle.

> **First-launch note:** ForgeCue is currently ad-hoc signed. If macOS Gatekeeper warns on first launch, drag `ForgeCue.app` to `/Applications` and run `xattr -dr com.apple.quarantine /Applications/ForgeCue.app` (or right-click → Open).

### Windows 11 (`x64` & `arm64`)

- **Installer with automatic updates (Recommended):** Download `ForgeCue-win-x64-Setup.exe` or `ForgeCue-win-arm64-Setup.exe` from [GitHub Releases](https://github.com/KaranocaVe/forgecue/releases).
- **Scoop:**
  ```powershell
  scoop bucket add forgecue https://github.com/KaranocaVe/scoop-forgecue
  scoop install forgecue/forgecue
  ```
- **WinGet:**
  ```powershell
  winget install KaranocaVe.ForgeCue
  ```
  *(Submitted to `microsoft/winget-pkgs` with `v0.6.0`; availability depends on Microsoft's review queue.)*

> **First-launch note:** Windows binaries are currently unsigned. If SmartScreen appears, choose *More info → Run anyway*. Portable ZIP archives are also available on Releases.

### Linux (GNOME, KDE Plasma 6 & CLI)

**Debian 13+ / Ubuntu (Signed APT Repository):**
```bash
curl -fsSL https://karanocave.github.io/forgecue/apt/forgecue.gpg | sudo tee /usr/share/keyrings/forgecue-archive-keyring.gpg >/dev/null
curl -fsSL https://karanocave.github.io/forgecue/apt/forgecue.sources | sudo tee /etc/apt/sources.list.d/forgecue.sources >/dev/null
sudo apt update && sudo apt install forgecue-gnome   # or forgecue-kde / forgecue-cli
```

**Fedora 44+ (Signed DNF Repository):**
```bash
sudo curl -fsSL https://karanocave.github.io/forgecue/rpm/forgecue.repo -o /etc/yum.repos.d/forgecue.repo
sudo dnf install forgecue-gnome                      # or forgecue-kde / forgecue-cli
```

**Self-Updating AppImage (`x86_64`):** Download `ForgeCueGnome-linux-gnome-x64.AppImage` or `ForgeCueKde-linux-kde-x64.AppImage` from [GitHub Releases](https://github.com/KaranocaVe/forgecue/releases).

**Nix Flake:**
```bash
nix run github:KaranocaVe/forgecue#forgecue-gnome    # or #forgecue-kde / #forgecue-cli
```

<details>
<summary>More Linux install options (Arch Linux, Flatpak, standalone packages &amp; Homebrew CLI)</summary>

- **Arch Linux (`PKGBUILD` from this repo):** Run `just generate-aur <ver> SHA256SUMS.txt dist-aur` with release `SHA256SUMS.txt` and build with `makepkg -si` ([guide](packaging/aur/README.md)).
- **Flatpak (from this repo):** Generate offline sources with `just generate-flatpak-sources` and install via `flatpak-builder --user --install` using `packaging/flatpak/io.github.karanocave.ForgeCue.{Gnome,Kde}.yml` ([guide](packaging/flatpak/README.md)).
- **Direct downloads:** Standalone `.deb`, `.rpm`, and portable `.tar.gz` archives are attached to every [GitHub Release](https://github.com/KaranocaVe/forgecue/releases).
- **Homebrew (Linux CLI):** `brew tap karanocave/forgecue && brew install forgecue-cli`.

</details>

## Command Line & Rust SDK

Prefer the terminal or want to script notifications into your own workflow? **ForgeCue CLI** ships standalone binaries for macOS, Windows, and Linux (available via Homebrew `forgecue-cli`, Scoop `forgecue/forgecue-cli`, WinGet `KaranocaVe.ForgeCue.CLI`, APT, DNF, and Nix):

```bash
forgecue accounts add --forge github --hostname github.com
forgecue notifications refresh
forgecue notifications list --unread-only
forgecue status --json
```

The underlying engine is also a clean, headless **Rust SDK** (`crates/forgecue`) with an open adapter interface—so you can embed ForgeCue in your own CLI, TUI, daemon, or custom frontend, or plug in internal company tools without modifying Core.

## For Developers & Contributors

Technical architecture, build instructions, and API references live in [`docs/`](docs/):

- [Architecture Overview](docs/ARCHITECTURE.md) & [Design Decisions (ADRs)](docs/adr/)
- [Build & Release Guide](docs/BUILD_AND_RELEASE.md) — building from source on macOS, Windows, and Linux
- [Public Rust SDK API](docs/CORE_API.md) & [Adding a Custom Source Adapter](docs/ADDING_A_FORGE.md)
- [Adding a Native Frontend](docs/ADDING_A_FRONTEND.md) · [Security Model](docs/SECURITY_MODEL.md) · [Feature Parity Matrix](docs/FEATURE_PARITY.md) · [Roadmap](docs/ROADMAP.md)

Contributions—new source adapters, platform polish, and bug reports—are welcome. Start with [CONTRIBUTING.md](CONTRIBUTING.md).

## Star History

<a href="https://www.star-history.com/#KaranocaVe/forgecue&Date">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="https://api.star-history.com/svg?repos=karanocave/forgecue&type=Date&theme=dark" />
    <source media="(prefers-color-scheme: light)" srcset="https://api.star-history.com/svg?repos=karanocave/forgecue&type=Date" />
    <img alt="Star History Chart" src="https://api.star-history.com/svg?repos=karanocave/forgecue&type=Date" width="100%" />
  </picture>
</a>

## License & Acknowledgments

ForgeCue is open source under the [MIT License](LICENSE).

Its Git forge workflow and feature parity research take inspiration from **[Gitify](https://github.com/gitify-app/gitify)** (MIT License, Copyright © 2015–2024 Emmanouil Konstantinidis). ForgeCue is an independent project and is not affiliated with Gitify. See [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) for full notices.

<p align="center">
  <sub>
    Build status:
    <a href="https://github.com/KaranocaVe/forgecue/actions/workflows/ci-rust.yml">Core</a> ·
    <a href="https://github.com/KaranocaVe/forgecue/actions/workflows/ci-macos.yml">macOS</a> ·
    <a href="https://github.com/KaranocaVe/forgecue/actions/workflows/ci-windows.yml">Windows</a> ·
    <a href="https://github.com/KaranocaVe/forgecue/actions/workflows/ci-linux-gui.yml">Linux</a> ·
    <a href="https://github.com/KaranocaVe/forgecue/actions/workflows/security.yml">Security</a>
  </sub>
</p>
