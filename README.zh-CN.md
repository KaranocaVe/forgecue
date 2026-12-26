<p align="center">
  <img src="assets/logo.png" width="112" height="112" alt="ForgeCue" />
</p>

<h1 align="center">ForgeCue</h1>

<p align="center">
  <strong>把 GitHub、GitLab、Linear、Sentry 与所有开发动态，收进一个安静、原生的桌面收件箱。</strong>
</p>

<p align="center">
  <a href="https://github.com/KaranocaVe/forgecue/releases/latest"><img src="https://img.shields.io/github/v/release/KaranocaVe/forgecue?label=Release&color=0969da" alt="最新版本" /></a>
  <a href="#下载安装"><img src="https://img.shields.io/badge/Platforms-macOS%20%C2%B7%20Windows%2011%20%C2%B7%20Linux-2ea44f" alt="支持平台：macOS、Windows 11、Linux" /></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/License-MIT-6e7681" alt="MIT 许可证" /></a>
</p>

<p align="center">
  <a href="README.md">English</a> · <strong>简体中文</strong>
  &nbsp;&nbsp;|&nbsp;&nbsp;
  <a href="#下载安装">下载安装</a> · <a href="#把所有开发通知收进一处">支持的服务</a> · <a href="#命令行与-rust-sdk">CLI 与 SDK</a> · <a href="docs/ARCHITECTURE.md">技术文档</a>
</p>

<br />

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/showcase-hero-dark.png" />
    <source media="(prefers-color-scheme: light)" srcset="assets/showcase-hero-light.png" />
    <img src="assets/showcase-hero-light.png" width="100%" alt="ForgeCue macOS 原生桌面收件箱与菜单栏浮窗" />
  </picture>
</p>

---

GitHub 的代码评审、自托管 GitLab 的合并请求、Linear 的任务指派、Sentry 的线上告警、Gotify 推送与发布订阅——多数时候，它们散落在十几个浏览器标签页、邮件过滤器和笨重的 Electron 客户端里。

**ForgeCue** 把这些消息统一放进一个常驻菜单栏或系统托盘的桌面收件箱：平时不打扰，有需要时一按即达。它不套浏览器壳，而是用同一套轻量、本地优先的 Rust 引擎，分别为 **macOS**、**Windows 11**、**Linux GNOME** 和 **Linux KDE Plasma 6** 打造真正的原生应用。

## 每个平台，都像系统自带的应用

ForgeCue 严格遵循各操作系统的设计语言、材质、系统通知与键盘习惯，而非一套界面勉强套在所有平台上。

### macOS
常驻菜单栏的快速处理浮窗与完整的三栏收件箱，在 macOS 26+ 原生适配液态玻璃材质（兼容 macOS 15+），支持应用内自动更新。

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/showcase-macos-settings-dark.png" />
    <source media="(prefers-color-scheme: light)" srcset="assets/showcase-macos-settings-light.png" />
    <img src="assets/showcase-macos-settings-light.png" width="96%" alt="ForgeCue macOS 菜单栏浮窗与原生设置" />
  </picture>
</p>

### Windows 11
采用 Fluent 2 与 WinUI 3 构建，配有 Outlook 风格阅读视图、半透明系统托盘浮窗、Windows 原生通知与应用内自动更新。

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/showcase-windows-dark.png" />
    <source media="(prefers-color-scheme: light)" srcset="assets/showcase-windows-light.png" />
    <img src="assets/showcase-windows-light.png" width="100%" alt="ForgeCue Windows 11 主界面与系统托盘浮窗" />
  </picture>
</p>

### Linux — GNOME
基于 **GTK 4 + Libadwaita** 原生构建，自然融入 Adwaita 深浅色主题、自适应分栏与系统通知。

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/showcase-gnome-dark.png" />
    <source media="(prefers-color-scheme: light)" srcset="assets/showcase-gnome-light.png" />
    <img src="assets/showcase-gnome-light.png" width="94%" alt="ForgeCue Linux GNOME 界面" />
  </picture>
</p>

### Linux — KDE Plasma 6
基于 **Qt 6 + Kirigami 6 + Breeze** 原生构建，支持自由拖拽分栏、键盘优先处理、Plasma 托盘与 Breeze 视觉主题。

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/showcase-kde-dark.png" />
    <source media="(prefers-color-scheme: light)" srcset="assets/showcase-kde-light.png" />
    <img src="assets/showcase-kde-light.png" width="94%" alt="ForgeCue Linux KDE Plasma 6 界面" />
  </picture>
</p>

## 把所有开发通知收进一处

自由添加任意数量的个人、工作与自托管账号，内置 **15 种通知源**：

| 类别 | 支持的服务 |
| --- | --- |
| **代码托管与评审** | GitHub（Cloud、Enterprise Server 与 `*.ghe.com`）、GitLab（Cloud 与自托管）、Gitea / Forgejo / Codeberg、Bitbucket Cloud 与 Data Center、Gitee、GitCode、Hugging Face Hub、Gerrit |
| **议题与社区** | Linear、Discourse |
| **告警、推送与订阅** | Sentry、Gotify、ntfy、Atom / RSS / JSON Feeds |

- **不用频繁切回浏览器** — 在收件箱内直接查看 CI 检查状态、代码评审结论、标签、回应与上下文；一键标记已读、归档完成、远程解决 Sentry 告警或取消订阅刷屏线程，完整支持键盘导航与批量处理。
- **留住重点，屏蔽噪音** — 一键隐藏机器人通知，按仓库、组织、作者、来源或紧急度筛选；按仓库、账号、类别或日期分组，并为每个账号单独设定未读角标与弹窗提醒规则。
- **离线可用，节省 API 配额** — 通知与详情本地持久化缓存，冷启动或断网时都能秒开；联网后自动增量同步，休眠唤醒或网络切换后无缝恢复。
- **直连服务，默认保护隐私** — 不经由任何第三方中转服务器，凭据严格保存在操作系统钥匙串中（macOS Keychain、Windows Credential Manager、Linux Secret Service）。支持个人访问令牌、GitHub OAuth 设备流或直接复用本机 `gh` CLI 登录态。
- **12 种语言原生本地化** — 完整支持 English、简体中文、繁體中文、日本語、한국어、Deutsch、Français、Español、Português (Brasil)、Русский、Italiano 与 Polski，各平台分别采用原生本地化方案（Xcode String Catalog、WinUI MRT Core、GNU gettext 与 KDE `KI18n`），保留系统术语习惯并支持即时切换语言。
- **从 Gitify 平滑迁移** — 完整覆盖 Gitify 的日常工作流，并内置非敏感配置的直接导入。

## 轻到几乎感觉不到它在后台运行

同一台 Apple Silicon 主机（Apple M5，32 GB 内存）上，**ForgeCue**（`v0.1.0`）与 **Gitify**（`v8.4.0`，Electron）的同机实测对比：

| 指标 | Electron（Gitify `v8.4.0`） | ForgeCue（原生） | 对比 |
| --- | ---: | ---: | --- |
| 应用磁盘体积（`arm64`） | 266.2 MB | **15.6 MB** | **小 17 倍** |
| 静置物理内存 | 203.0 MB | **22.0 MB** | **低 9.2 倍** |
| 后台进程数 | 5 个进程 | **1 个进程** | **少 5 倍** |
| 静置 CPU | 0.0% | **0.0%** | — |

*完整测试环境、口径说明与核心微基准详见 [docs/BENCHMARKS.md](docs/BENCHMARKS.md)。*

## 下载安装

所有发行版安装包、校验文件与构建溯源证明均发布于 [GitHub Releases](https://github.com/KaranocaVe/forgecue/releases) 与 [ForgeCue 分发中心](https://karanocave.github.io/forgecue/)。

### macOS（macOS 15+，Apple Silicon 与 Intel 通用包）

```bash
brew tap karanocave/forgecue
brew install --cask forgecue
```

也可直接从 [GitHub Releases](https://github.com/KaranocaVe/forgecue/releases) 下载 **`ForgeCue-<版本号>-macos.dmg`**，内置 Sparkle 自动更新。

> **首次启动提示**：当前版本采用 ad-hoc 签名。若 macOS Gatekeeper 弹窗拦截，将 `ForgeCue.app` 拖入 `/Applications` 后执行 `xattr -dr com.apple.quarantine /Applications/ForgeCue.app`（或右键选择「打开」）。

### Windows 11（`x64` 与 `arm64`）

- **自动更新安装程序（推荐）**：从 [GitHub Releases](https://github.com/KaranocaVe/forgecue/releases) 下载 `ForgeCue-win-x64-Setup.exe` 或 `ForgeCue-win-arm64-Setup.exe`。
- **Scoop**：
  ```powershell
  scoop bucket add forgecue https://github.com/KaranocaVe/scoop-forgecue
  scoop install forgecue/forgecue
  ```
- **WinGet**：
  ```powershell
  winget install KaranocaVe.ForgeCue
  ```
  *（已随 `v0.6.0` 提交至微软 `microsoft/winget-pkgs`，合并生效时间取决于微软审核队列。）*

> **首次启动提示**：当前 Windows 安装包尚未做商业代码签名，若出现 SmartScreen 提示请点击「更多信息 → 仍要运行」。Releases 中也提供免安装便携压缩包。

### Linux（GNOME、KDE Plasma 6 与 CLI）

**Debian 13+ / Ubuntu（官方签名 APT 源）：**
```bash
curl -fsSL https://karanocave.github.io/forgecue/apt/forgecue.gpg | sudo tee /usr/share/keyrings/forgecue-archive-keyring.gpg >/dev/null
curl -fsSL https://karanocave.github.io/forgecue/apt/forgecue.sources | sudo tee /etc/apt/sources.list.d/forgecue.sources >/dev/null
sudo apt update && sudo apt install forgecue-gnome   # 或 forgecue-kde / forgecue-cli
```

**Fedora 44+（官方签名 DNF 源）：**
```bash
sudo curl -fsSL https://karanocave.github.io/forgecue/rpm/forgecue.repo -o /etc/yum.repos.d/forgecue.repo
sudo dnf install forgecue-gnome                      # 或 forgecue-kde / forgecue-cli
```

**自更新 AppImage（`x86_64`）**：从 [GitHub Releases](https://github.com/KaranocaVe/forgecue/releases) 下载 `ForgeCueGnome-linux-gnome-x64.AppImage` 或 `ForgeCueKde-linux-kde-x64.AppImage`。

**Nix Flake：**
```bash
nix run github:KaranocaVe/forgecue#forgecue-gnome    # 或 #forgecue-kde / #forgecue-cli
```

<details>
<summary>更多 Linux 安装方式（Arch Linux、Flatpak、单包下载与 Homebrew CLI）</summary>

- **Arch Linux（基于本仓库 `PKGBUILD`）**：配合 Release 的 `SHA256SUMS.txt` 运行 `just generate-aur <ver> SHA256SUMS.txt dist-aur`，再执行 `makepkg -si`（[说明](packaging/aur/README.md)）。
- **Flatpak（基于本仓库清单）**：运行 `just generate-flatpak-sources`，使用 `flatpak-builder --user --install` 构建 `packaging/flatpak/io.github.karanocave.ForgeCue.{Gnome,Kde}.yml`（[说明](packaging/flatpak/README.md)）。
- **单包与便携归档**：每个 [GitHub Release](https://github.com/KaranocaVe/forgecue/releases) 均附带独立 `.deb`、`.rpm` 与 `.tar.gz`。
- **Homebrew（Linux CLI）**：`brew tap karanocave/forgecue && brew install forgecue-cli`。

</details>

## 命令行与 Rust SDK

习惯终端或希望把通知接入脚本工作流？**ForgeCue CLI** 覆盖 macOS、Windows 与 Linux（可通过 Homebrew `forgecue-cli`、Scoop `forgecue/forgecue-cli`、WinGet `KaranocaVe.ForgeCue.CLI`、APT、DNF 或 Nix 安装）：

```bash
forgecue accounts add --forge github --hostname github.com
forgecue notifications refresh
forgecue notifications list --unread-only
forgecue status --json
```

底层引擎本身也是一套无头、可嵌入的 **Rust SDK**（`crates/forgecue`），并提供开放的适配器接口，方便你集成到自研终端工具、后台服务或公司内部系统中。

## 开发者与贡献指南

架构设计、源码编译与 API 参考均收录于 [`docs/`](docs/)：

- [系统架构](docs/ARCHITECTURE.md) 与 [架构决策记录（ADR）](docs/adr/)
- [构建与发版指南](docs/BUILD_AND_RELEASE.md) — macOS、Windows 与 Linux 从源码编译说明
- [Rust SDK 文档](docs/CORE_API.md) 与 [扩展自定义通知源](docs/ADDING_A_FORGE.md)
- [接入新平台前端](docs/ADDING_A_FRONTEND.md) · [安全模型](docs/SECURITY_MODEL.md) · [Gitify 功能对照](docs/FEATURE_PARITY.md) · [路线图](docs/ROADMAP.md)

欢迎提交新通知源适配、界面体验改进与问题反馈，详情见 [CONTRIBUTING.md](CONTRIBUTING.md)。

## Star History

<a href="https://www.star-history.com/#KaranocaVe/forgecue&Date">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="https://api.star-history.com/svg?repos=karanocave/forgecue&type=Date&theme=dark" />
    <source media="(prefers-color-scheme: light)" srcset="https://api.star-history.com/svg?repos=karanocave/forgecue&type=Date" />
    <img alt="Star History Chart" src="https://api.star-history.com/svg?repos=karanocave/forgecue&type=Date" width="100%" />
  </picture>
</a>

## 许可证与致谢

ForgeCue 基于 [MIT 许可证](LICENSE) 开源。

本项目的功能设计与工作流研究参考了 **[Gitify](https://github.com/gitify-app/gitify)**（MIT License，Copyright © 2015–2024 Emmanouil Konstantinidis）。ForgeCue 为独立开发项目，并非 Gitify 官方产品。完整第三方版权声明见 [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)。

<p align="center">
  <sub>
    构建状态：
    <a href="https://github.com/KaranocaVe/forgecue/actions/workflows/ci-rust.yml">Core</a> ·
    <a href="https://github.com/KaranocaVe/forgecue/actions/workflows/ci-macos.yml">macOS</a> ·
    <a href="https://github.com/KaranocaVe/forgecue/actions/workflows/ci-windows.yml">Windows</a> ·
    <a href="https://github.com/KaranocaVe/forgecue/actions/workflows/ci-linux-gui.yml">Linux</a> ·
    <a href="https://github.com/KaranocaVe/forgecue/actions/workflows/security.yml">Security</a>
  </sub>
</p>
