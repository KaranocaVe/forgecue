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
  <a href="https://github.com/KaranocaVe/forgecue/releases/latest/download/ForgeCue-0.6.5-macos.dmg"><img src="https://img.shields.io/badge/Download-macOS%20(DMG)-000000?style=for-the-badge&logo=apple&logoColor=white" alt="Download ForgeCue for macOS" /></a>
  <a href="https://github.com/KaranocaVe/forgecue/releases/latest/download/ForgeCue-win-x64-Setup.exe"><img src="https://img.shields.io/badge/Download-Windows%2011%20(x64)-0078D4?style=for-the-badge&logo=windows11&logoColor=white" alt="Download ForgeCue for Windows 11 x64" /></a>
  <a href="https://github.com/KaranocaVe/forgecue/releases/latest/download/ForgeCueGnome-linux-gnome-x64.AppImage"><img src="https://img.shields.io/badge/Download-Linux%20GNOME-4A86CF?style=for-the-badge&logo=gnome&logoColor=white" alt="Download ForgeCue for Linux GNOME" /></a>
  <a href="https://github.com/KaranocaVe/forgecue/releases/latest/download/ForgeCueKde-linux-kde-x64.AppImage"><img src="https://img.shields.io/badge/Download-Linux%20KDE-1D99F3?style=for-the-badge&logo=kde&logoColor=white" alt="Download ForgeCue for Linux KDE Plasma 6" /></a>
</p>

<p align="center">
  <sub>
    Direct links:
    <a href="https://github.com/KaranocaVe/forgecue/releases/latest/download/ForgeCue-win-arm64-Setup.exe">Windows ARM64</a> ·
    <a href="https://github.com/KaranocaVe/forgecue/releases/latest/download/forgecue-gnome_0.6.5_amd64.deb">Ubuntu/Debian (.deb)</a> ·
    <a href="https://github.com/KaranocaVe/forgecue/releases/latest/download/forgecue-gnome-0.6.5-1.fc44.x86_64.rpm">Fedora (.rpm)</a> ·
    <a href="#download">Homebrew · Scoop · WinGet · APT · DNF · Nix · CLI ↓</a>
  </sub>
</p>

<p align="center">
  <strong>English</strong> · <a href="README.zh-CN.md">简体中文</a>
  &nbsp;&nbsp;|&nbsp;&nbsp;
  <a href="#built-for-real-workflows">Workflows</a> · <a href="#native-on-every-desktop">Platforms</a> · <a href="#everything-in-one-inbox">Integrations</a> · <a href="#command-line--rust-sdk">CLI &amp; SDK</a> · <a href="docs/ARCHITECTURE.md">Docs</a>
</p>

<br />

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/scenario-hero-dark.png" />
    <source media="(prefers-color-scheme: light)" srcset="assets/scenario-hero-light.png" />
    <img src="assets/scenario-hero-light.png" width="100%" alt="ForgeCue Liquid Glass menu bar popover dropping down over a Rust code editor on macOS" />
  </picture>
</p>

<p align="center">
  <sub><strong>Stay in your editor.</strong> ForgeCue sits quietly in your menu bar or system tray and drops down on demand—triage incoming reviews, failing CI, and alerts without leaving your code.</sub>
</p>

---

Pull requests on GitHub, self-hosted GitLab reviews, Linear tasks, Sentry alerts, Gotify pings, and release feeds—most developers scatter these across browser tabs, email filters, and memory-hungry web wrappers.

**ForgeCue** brings all of them into a single desktop inbox powered by one fast, local-first Rust engine and four truly native desktop clients for **macOS**, **Windows 11**, **Linux GNOME**, and **Linux KDE Plasma 6**.

## Built for Real Workflows

### Triage incoming alerts straight from native desktop notifications
Urgent PR reviews, Sentry crashes, and homelab pushes arrive through macOS Notification Center, Windows Toast, and Linux desktop alerts—with repository context, actor, and native quick actions to open, mark read, or archive right from the banner without breaking flow.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/scenario-notifications-dark.png" />
    <source media="(prefers-color-scheme: light)" srcset="assets/scenario-notifications-light.png" />
    <img src="assets/scenario-notifications-light.png" width="98%" alt="Native macOS Liquid Glass ForgeCue notification banners floating over a Rust code editor with expanded Mark as Read and Mark as Done quick actions" />
  </picture>
</p>

### Review PRs & inspect CI checks without 15 browser tabs
Switch to **Reviews** to focus strictly on code waiting on you. Inspect CI pass/fail status, reviewer approvals and change requests, thread counts, labels, and thread context—then open, mark read, or archive in one keystroke.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/scenario-reviews-dark.png" />
    <source media="(prefers-color-scheme: light)" srcset="assets/scenario-reviews-light.png" />
    <img src="assets/scenario-reviews-light.png" width="98%" alt="ForgeCue Reviews view showing Pull Request CI check bar, reviewers, and change requests" />
  </picture>
</p>

### Beyond Git: production alerts, homelab pushes & release feeds
When something breaks in production or your homelab rack overheats, the **Alerts** view pulls **Sentry** exceptions, **Gotify** / **ntfy** pushes, **Linear** tasks, and **Atom/RSS** feeds into the same inbox—with native remote actions like **Resolve in Sentry** and **Delete Message**.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/scenario-alerts-dark.png" />
    <source media="(prefers-color-scheme: light)" srcset="assets/scenario-alerts-light.png" />
    <img src="assets/scenario-alerts-light.png" width="98%" alt="ForgeCue Alerts view showing urgent Sentry production crashes and Gotify homelab notifications with remote Resolve action" />
  </picture>
</p>

### Silence bot noise & control interruptions per account
Keep high-signal notifications without getting paged by dependency bots or noisy RSS feeds. Toggle **Hide Bots**, combine include/exclude filter tokens (`source:sentry`, `urgency:high`, `author:dependabot[bot]`), and tune badge counts, desktop alerts, and urgency thresholds independently for every connected account.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/scenario-noise-control-dark.png" />
    <source media="(prefers-color-scheme: light)" srcset="assets/scenario-noise-control-light.png" />
    <img src="assets/scenario-noise-control-light.png" width="98%" alt="ForgeCue Filters pane with Hide Bots and search tokens alongside per-account delivery policy" />
  </picture>
</p>

## Native on Every Desktop

Every client is built with its operating system's own UI toolkit, materials, notifications, localization stack, and keyboard conventions—never an Electron or WebView shell.

### Windows 11 — WinUI 3, Fluent 2 & System Tray Flyout
Outlook-style reading pane, translucent system tray flyout, native Windows notifications, and automatic updates ([Download x64](https://github.com/KaranocaVe/forgecue/releases/latest/download/ForgeCue-win-x64-Setup.exe) · [ARM64](https://github.com/KaranocaVe/forgecue/releases/latest/download/ForgeCue-win-arm64-Setup.exe)).

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/showcase-windows-dark.png" />
    <source media="(prefers-color-scheme: light)" srcset="assets/showcase-windows-light.png" />
    <img src="assets/showcase-windows-light.png" width="98%" alt="ForgeCue on Windows 11 with WinUI 3 Fluent 2 inbox and system tray flyout" />
  </picture>
</p>

### Linux — GNOME (GTK 4 / Libadwaita) & KDE Plasma 6 (Qt 6 / Kirigami 6)

<table>
  <tr>
    <td width="50%" align="center">
      <picture>
        <source media="(prefers-color-scheme: dark)" srcset="assets/showcase-gnome-dark.png" />
        <source media="(prefers-color-scheme: light)" srcset="assets/showcase-gnome-light.png" />
        <img src="assets/showcase-gnome-light.png" width="100%" alt="ForgeCue on Linux GNOME with GTK 4 and Libadwaita" />
      </picture>
      <br />
      <strong>GNOME</strong> — GTK 4 + Libadwaita (<a href="https://github.com/KaranocaVe/forgecue/releases/latest/download/ForgeCueGnome-linux-gnome-x64.AppImage">AppImage</a> · <a href="#linux-gnome-kde-plasma-6--cli">APT / DNF / Nix</a>)
    </td>
    <td width="50%" align="center">
      <picture>
        <source media="(prefers-color-scheme: dark)" srcset="assets/showcase-kde-dark.png" />
        <source media="(prefers-color-scheme: light)" srcset="assets/showcase-kde-light.png" />
        <img src="assets/showcase-kde-light.png" width="100%" alt="ForgeCue on Linux KDE Plasma 6 with Qt 6 and Kirigami 6" />
      </picture>
      <br />
      <strong>KDE Plasma 6</strong> — Qt 6 + Kirigami 6 + Breeze (<a href="https://github.com/KaranocaVe/forgecue/releases/latest/download/ForgeCueKde-linux-kde-x64.AppImage">AppImage</a> · <a href="#linux-gnome-kde-plasma-6--cli">APT / DNF / Nix</a>)
    </td>
  </tr>
</table>

## Everything in One Inbox

Connect as many personal, work, and self-hosted accounts as you need across **15 built-in sources**:

| Category | Supported Sources |
| --- | --- |
| **Git & Code Review** | GitHub (Cloud, Enterprise Server & `*.ghe.com`), GitLab (Cloud & Self-Managed), Gitea / Forgejo / Codeberg, Bitbucket Cloud & Data Center, Gitee, GitCode, Hugging Face Hub, Gerrit |
| **Issues & Community** | Linear, Discourse |
| **Alerts, Push & Feeds** | Sentry, Gotify, ntfy, Atom / RSS / JSON Feeds |

- **Fast offline, gentle on API quotas** — Notifications and details are cached locally in SQLite so the app opens instantly even offline, uses conditional `ETag` requests to preserve rate limits, and recovers cleanly after sleep or network drops.
- **Private by design** — ForgeCue talks directly to your services with no intermediary server. Tokens stay in your OS credential vault (macOS Keychain, Windows Credential Manager, Linux Secret Service). Sign in via Personal Access Token, GitHub OAuth Device Flow, or an existing `gh` CLI login.
- **Native localization in 12 languages** — English, 简体中文, 繁體中文, 日本語, 한국어, Deutsch, Français, Español, Português (Brasil), Русский, Italiano, and Polski, built with each OS's native localization system (Xcode String Catalog, WinUI MRT Core, GNU gettext, and KDE `KI18n`).
- **Smooth switch from Gitify** — Covers Gitify's full workflow across accounts, filters, and actions, with built-in import for non-sensitive Gitify settings.

## Download

### One-Click Direct Downloads

| Platform | Direct Installer (Auto-Update) | Portable / Package |
| --- | --- | --- |
| **macOS 15+** *(Apple Silicon & Intel)* | [Download `ForgeCue-0.6.5-macos.dmg`](https://github.com/KaranocaVe/forgecue/releases/latest/download/ForgeCue-0.6.5-macos.dmg) | `brew install --cask karanocave/forgecue/forgecue` |
| **Windows 11 (`x64`)** | [Download `ForgeCue-win-x64-Setup.exe`](https://github.com/KaranocaVe/forgecue/releases/latest/download/ForgeCue-win-x64-Setup.exe) | [Portable `.zip`](https://github.com/KaranocaVe/forgecue/releases/latest/download/ForgeCue-win-x64-Portable.zip) · Scoop · WinGet |
| **Windows 11 (`ARM64`)** | [Download `ForgeCue-win-arm64-Setup.exe`](https://github.com/KaranocaVe/forgecue/releases/latest/download/ForgeCue-win-arm64-Setup.exe) | [Portable `.zip`](https://github.com/KaranocaVe/forgecue/releases/latest/download/ForgeCue-win-arm64-Portable.zip) · Scoop · WinGet |
| **Linux GNOME (`x86_64`)** | [Download `ForgeCueGnome.AppImage`](https://github.com/KaranocaVe/forgecue/releases/latest/download/ForgeCueGnome-linux-gnome-x64.AppImage) | [`.deb`](https://github.com/KaranocaVe/forgecue/releases/latest/download/forgecue-gnome_0.6.5_amd64.deb) · [`.rpm`](https://github.com/KaranocaVe/forgecue/releases/latest/download/forgecue-gnome-0.6.5-1.fc44.x86_64.rpm) · [`.tar.gz`](https://github.com/KaranocaVe/forgecue/releases/latest/download/forgecue-gnome-0.6.5-linux-x86_64.tar.gz) |
| **Linux KDE Plasma 6 (`x86_64`)** | [Download `ForgeCueKde.AppImage`](https://github.com/KaranocaVe/forgecue/releases/latest/download/ForgeCueKde-linux-kde-x64.AppImage) | [`.deb`](https://github.com/KaranocaVe/forgecue/releases/latest/download/forgecue-kde_0.6.5_amd64.deb) · [`.rpm`](https://github.com/KaranocaVe/forgecue/releases/latest/download/forgecue-kde-0.6.5-1.fc44.x86_64.rpm) · [`.tar.gz`](https://github.com/KaranocaVe/forgecue/releases/latest/download/forgecue-kde-0.6.5-linux-x86_64.tar.gz) |

All checksums ([`SHA256SUMS.txt`](https://github.com/KaranocaVe/forgecue/releases/latest/download/SHA256SUMS.txt)), CLI archives, and build provenance attestations live on [GitHub Releases](https://github.com/KaranocaVe/forgecue/releases/latest) and the [ForgeCue Distribution Hub](https://karanocave.github.io/forgecue/).

### macOS (Homebrew & DMG)

```bash
brew tap karanocave/forgecue
brew install --cask forgecue
```

Includes automatic in-app updates via Sparkle 2.

> **First-launch note:** ForgeCue is currently ad-hoc signed. If macOS Gatekeeper warns on first launch, drag `ForgeCue.app` to `/Applications` and run `xattr -dr com.apple.quarantine /Applications/ForgeCue.app` (or right-click → Open).

### Windows 11 (Scoop & WinGet)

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

> **First-launch note:** Windows binaries are currently unsigned. If SmartScreen appears, choose *More info → Run anyway*.

### Linux (GNOME, KDE Plasma 6 & CLI)

**Debian 13+ / Ubuntu 25.04+ (CLI also supports Ubuntu 24.04 LTS — Signed APT Repository):**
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

**Nix Flake:**
```bash
nix run github:KaranocaVe/forgecue#forgecue-gnome    # or #forgecue-kde / #forgecue-cli
```

<details>
<summary>More Linux install options (Arch Linux AUR, Flatpak &amp; Homebrew CLI)</summary>

- **Arch Linux (`PKGBUILD` from this repo):** Run `just generate-aur <ver> SHA256SUMS.txt dist-aur` with release `SHA256SUMS.txt` and build with `makepkg -si` ([guide](packaging/aur/README.md)).
- **Flatpak (from this repo):** Generate offline sources with `just generate-flatpak-sources` and install via `flatpak-builder --user --install` using `packaging/flatpak/io.github.karanocave.ForgeCue.{Gnome,Kde}.yml` ([guide](packaging/flatpak/README.md)).
- **Homebrew (Linux CLI):** `brew tap karanocave/forgecue && brew install forgecue-cli`.

</details>

## Command Line & Rust SDK

Prefer the terminal or want to script notifications into your own workflow? **ForgeCue CLI** ships standalone binaries for macOS, Windows, and Linux (via Homebrew `forgecue-cli`, Scoop `forgecue/forgecue-cli`, WinGet `KaranocaVe.ForgeCue.CLI`, APT, DNF, Nix, or direct archives on [GitHub Releases](https://github.com/KaranocaVe/forgecue/releases/latest)):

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
- [Adding a Native Frontend](docs/ADDING_A_FRONTEND.md) · [Security Model](docs/SECURITY_MODEL.md) · [Privacy Policy](PRIVACY.md) · [Feature Parity Matrix](docs/FEATURE_PARITY.md) · [Roadmap](docs/ROADMAP.md)

Contributions—new source adapters, platform polish, translations, and bug reports—are welcome. Start with [CONTRIBUTING.md](CONTRIBUTING.md).

## Star History

<a href="https://www.star-history.com/#KaranocaVe/forgecue&Date">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="https://api.star-history.com/svg?repos=karanocave/forgecue&type=Date&theme=dark" />
    <source media="(prefers-color-scheme: light)" srcset="https://api.star-history.com/svg?repos=karanocave/forgecue&type=Date&theme=light" />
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
