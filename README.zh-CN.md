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
  <a href="https://github.com/KaranocaVe/forgecue/releases/latest/download/ForgeCue-0.6.6-macos.dmg"><img src="https://img.shields.io/badge/%E4%B8%8B%E8%BD%BD-macOS%20(DMG)-000000?style=for-the-badge&logo=apple&logoColor=white" alt="一键下载 macOS DMG" /></a>
  <a href="https://github.com/KaranocaVe/forgecue/releases/latest/download/ForgeCue-win-x64-Setup.exe"><img src="https://img.shields.io/badge/%E4%B8%8B%E8%BD%BD-Windows%2011%20(x64)-0078D4?style=for-the-badge&logo=windows11&logoColor=white" alt="一键下载 Windows 11 x64 安装包" /></a>
  <a href="https://github.com/KaranocaVe/forgecue/releases/latest/download/ForgeCueGnome-linux-gnome-x64.AppImage"><img src="https://img.shields.io/badge/%E4%B8%8B%E8%BD%BD-Linux%20GNOME-4A86CF?style=for-the-badge&logo=gnome&logoColor=white" alt="一键下载 Linux GNOME AppImage" /></a>
  <a href="https://github.com/KaranocaVe/forgecue/releases/latest/download/ForgeCueKde-linux-kde-x64.AppImage"><img src="https://img.shields.io/badge/%E4%B8%8B%E8%BD%BD-Linux%20KDE-1D99F3?style=for-the-badge&logo=kde&logoColor=white" alt="一键下载 Linux KDE Plasma 6 AppImage" /></a>
</p>

<p align="center">
  <sub>
    其他直链：
    <a href="https://github.com/KaranocaVe/forgecue/releases/latest/download/ForgeCue-win-arm64-Setup.exe">Windows ARM64</a> ·
    <a href="https://github.com/KaranocaVe/forgecue/releases/latest/download/forgecue-gnome_0.6.6_amd64.deb">Ubuntu/Debian (.deb)</a> ·
    <a href="https://github.com/KaranocaVe/forgecue/releases/latest/download/forgecue-gnome-0.6.6-1.fc44.x86_64.rpm">Fedora (.rpm)</a> ·
    <a href="#下载安装">Homebrew · Scoop · WinGet · APT · DNF · Nix · CLI ↓</a>
  </sub>
</p>

<p align="center">
  <a href="README.md">English</a> · <strong>简体中文</strong>
  &nbsp;&nbsp;|&nbsp;&nbsp;
  <a href="#贴合真实开发场景">使用场景</a> · <a href="#每个平台都像系统自带的应用">全平台原生</a> · <a href="#把所有开发通知收进一处">支持的服务</a> · <a href="#命令行与-rust-sdk">CLI 与 SDK</a> · <a href="docs/ARCHITECTURE.md">技术文档</a>
</p>

<br />

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/scenario-hero-zh-dark.png" />
    <source media="(prefers-color-scheme: light)" srcset="assets/scenario-hero-zh-light.png" />
    <img src="assets/scenario-hero-zh-light.png" width="100%" alt="ForgeCue macOS 液态玻璃菜单栏浮窗直接浮于代码编辑器上方" />
  </picture>
</p>

<p align="center">
  <sub><strong>写代码时不离场。</strong> ForgeCue 安静常驻在菜单栏或系统托盘中，随手点开即可扫一眼待评审 PR、失败的 CI 与告警，不必切回浏览器。</sub>
</p>

---

GitHub 的代码评审、自托管 GitLab 的合并请求、Linear 的任务指派、Sentry 的线上告警、Gotify 推送与发布订阅——多数时候，它们散落在十几个浏览器标签页、邮件过滤器和笨重的 Electron 客户端里。

**ForgeCue** 用同一套轻量、本地优先的 Rust 引擎，把这些消息统一收进桌面收件箱，并为 **macOS**、**Windows 11**、**Linux GNOME** 和 **Linux KDE Plasma 6** 分别打造真正的原生应用。

## 贴合真实开发场景

### 不开主窗口，直接在系统通知横幅里快速处理
代码评审、Sentry 线上崩溃与 Homelab 告警通过 macOS 通知中心、Windows Toast 与 Linux 桌面通知原生送达，直接呈现仓库、触发人与原因，可在横幅菜单里一键标为已读、归档完成或跳转详情，全程不打断开发心流。

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/scenario-notifications-zh-dark.png" />
    <source media="(prefers-color-scheme: light)" srcset="assets/scenario-notifications-zh-light.png" />
    <img src="assets/scenario-notifications-zh-light.png" width="98%" alt="ForgeCue macOS 原生液态玻璃系统通知横幅浮于代码编辑器上方，并展开标为已读与标为已完成快捷操作菜单" />
  </picture>
</p>

### 不用切回浏览器，直接评审 PR 与排查 CI
切到「**评审**」视图，只看真正等你的代码评审。在一个界面里直接查看 CI 检查通过/失败进度、评审者的批准与修改要求、讨论线程计数与上下文，一键打开、标为已读或归档完成。

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/scenario-reviews-dark.png" />
    <source media="(prefers-color-scheme: light)" srcset="assets/scenario-reviews-light.png" />
    <img src="assets/scenario-reviews-light.png" width="98%" alt="ForgeCue 代码评审视图，展示 CI 检查状态栏、评审结论与详情" />
  </picture>
</p>

### 代码之外：线上告警、Homelab 推送与订阅统一值守
线上服务报错或家里 NAS 过热时，「**告警**」视图把 **Sentry** 紧急异常、**Gotify** / **ntfy** 推送、**Linear** 任务与 **Atom/RSS** 订阅收进同一处，并直接提供 **远程解决 Sentry 问题**、**删除推送消息** 等原生操作。

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/scenario-alerts-dark.png" />
    <source media="(prefers-color-scheme: light)" srcset="assets/scenario-alerts-light.png" />
    <img src="assets/scenario-alerts-light.png" width="98%" alt="ForgeCue 告警值守视图，展示 Sentry 严重报错、Gotify 推送与远程解决按钮" />
  </picture>
</p>

### 屏蔽机器人噪音，按账号精细管控打扰
接入多个账号也不会被依赖更新机器人或订阅流刷屏。一键开启「**隐藏机器人**」，组合包含/排除过滤词（`source:sentry`、`urgency:high`、`author:dependabot[bot]`），并为每个账号独立设置菜单栏角标、系统弹窗与最低紧急度门槛。

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/scenario-noise-control-dark.png" />
    <source media="(prefers-color-scheme: light)" srcset="assets/scenario-noise-control-light.png" />
    <img src="assets/scenario-noise-control-light.png" width="98%" alt="ForgeCue 过滤规则与按账号投递策略设置界面" />
  </picture>
</p>

## 每个平台，都像系统自带的应用

ForgeCue 严格遵循各操作系统的原生组件、材质、通知中心、本地化体系与键盘习惯，绝非套壳 WebView。

### Windows 11 — WinUI 3、Fluent 2 与系统托盘浮窗
Outlook 风格阅读视图、半透明系统托盘浮窗、Windows 原生通知与应用内自动更新（[下载 x64](https://github.com/KaranocaVe/forgecue/releases/latest/download/ForgeCue-win-x64-Setup.exe) · [下载 ARM64](https://github.com/KaranocaVe/forgecue/releases/latest/download/ForgeCue-win-arm64-Setup.exe)）。

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/showcase-windows-dark.png" />
    <source media="(prefers-color-scheme: light)" srcset="assets/showcase-windows-light.png" />
    <img src="assets/showcase-windows-light.png" width="98%" alt="ForgeCue Windows 11 WinUI 3 Fluent 2 主界面与系统托盘浮窗" />
  </picture>
</p>

### Linux — GNOME（GTK 4 / Libadwaita）与 KDE Plasma 6（Qt 6 / Kirigami 6）

<table>
  <tr>
    <td width="50%" align="center">
      <picture>
        <source media="(prefers-color-scheme: dark)" srcset="assets/showcase-gnome-dark.png" />
        <source media="(prefers-color-scheme: light)" srcset="assets/showcase-gnome-light.png" />
        <img src="assets/showcase-gnome-light.png" width="100%" alt="ForgeCue Linux GNOME GTK 4 Libadwaita 界面" />
      </picture>
      <br />
      <strong>GNOME</strong> — GTK 4 + Libadwaita（<a href="https://github.com/KaranocaVe/forgecue/releases/latest/download/ForgeCueGnome-linux-gnome-x64.AppImage">AppImage</a> · <a href="#linuxgnomekde-plasma-6-与-cli">APT / DNF / Nix</a>）
    </td>
    <td width="50%" align="center">
      <picture>
        <source media="(prefers-color-scheme: dark)" srcset="assets/showcase-kde-dark.png" />
        <source media="(prefers-color-scheme: light)" srcset="assets/showcase-kde-light.png" />
        <img src="assets/showcase-kde-light.png" width="100%" alt="ForgeCue Linux KDE Plasma 6 Qt 6 Kirigami 6 界面" />
      </picture>
      <br />
      <strong>KDE Plasma 6</strong> — Qt 6 + Kirigami 6 + Breeze（<a href="https://github.com/KaranocaVe/forgecue/releases/latest/download/ForgeCueKde-linux-kde-x64.AppImage">AppImage</a> · <a href="#linuxgnomekde-plasma-6-与-cli">APT / DNF / Nix</a>）
    </td>
  </tr>
</table>

## 把所有开发通知收进一处

自由添加任意数量的个人、工作与自托管账号，内置 **15 种通知源**：

| 类别 | 支持的服务 |
| --- | --- |
| **代码托管与评审** | GitHub（Cloud、Enterprise Server 与 `*.ghe.com`）、GitLab（Cloud 与自托管）、Gitea / Forgejo / Codeberg、Bitbucket Cloud 与 Data Center、Gitee、GitCode、Hugging Face Hub、Gerrit |
| **议题与社区** | Linear、Discourse |
| **告警、推送与订阅** | Sentry、Gotify、ntfy、Atom / RSS / JSON Feeds |

- **离线可用，节省 API 配额** — 通知与详情在本地 SQLite 持久化缓存，冷启动或断网都能秒开；联网后通过 `ETag` 条件请求增量同步，休眠唤醒或切网后自动恢复。
- **直连服务，默认保护隐私** — 不经由任何第三方中转服务器，凭据严格保存在操作系统钥匙串中（macOS Keychain、Windows Credential Manager、Linux Secret Service）。支持个人访问令牌、GitHub OAuth 设备流或直接复用本机 `gh` CLI 登录态。
- **12 种语言原生本地化** — 完整支持 English、简体中文、繁體中文、日本語、한국어、Deutsch、Français、Español、Português (Brasil)、Русский、Italiano 与 Polski，各平台分别采用原生本地化方案（Xcode String Catalog、WinUI MRT Core、GNU gettext 与 KDE `KI18n`）。
- **从 Gitify 平滑迁移** — 完整覆盖 Gitify 的日常工作流，并内置非敏感配置的直接导入。

## 下载安装

### 一键直链下载

| 平台 | 直链安装程序（支持自动更新） | 便携包 / 包管理器 |
| --- | --- | --- |
| **macOS 15+** *（Apple Silicon 与 Intel 通用）* | [下载 `ForgeCue-0.6.6-macos.dmg`](https://github.com/KaranocaVe/forgecue/releases/latest/download/ForgeCue-0.6.6-macos.dmg) | `brew install --cask karanocave/forgecue/forgecue` |
| **Windows 11（`x64`）** | [下载 `ForgeCue-win-x64-Setup.exe`](https://github.com/KaranocaVe/forgecue/releases/latest/download/ForgeCue-win-x64-Setup.exe) | [便携版 `.zip`](https://github.com/KaranocaVe/forgecue/releases/latest/download/ForgeCue-win-x64-Portable.zip) · Scoop · WinGet |
| **Windows 11（`ARM64`）** | [下载 `ForgeCue-win-arm64-Setup.exe`](https://github.com/KaranocaVe/forgecue/releases/latest/download/ForgeCue-win-arm64-Setup.exe) | [便携版 `.zip`](https://github.com/KaranocaVe/forgecue/releases/latest/download/ForgeCue-win-arm64-Portable.zip) · Scoop · WinGet |
| **Linux GNOME（`x86_64`）** | [下载 `ForgeCueGnome.AppImage`](https://github.com/KaranocaVe/forgecue/releases/latest/download/ForgeCueGnome-linux-gnome-x64.AppImage) | [`.deb`](https://github.com/KaranocaVe/forgecue/releases/latest/download/forgecue-gnome_0.6.6_amd64.deb) · [`.rpm`](https://github.com/KaranocaVe/forgecue/releases/latest/download/forgecue-gnome-0.6.6-1.fc44.x86_64.rpm) · [`.tar.gz`](https://github.com/KaranocaVe/forgecue/releases/latest/download/forgecue-gnome-0.6.6-linux-x86_64.tar.gz) |
| **Linux KDE Plasma 6（`x86_64`）** | [下载 `ForgeCueKde.AppImage`](https://github.com/KaranocaVe/forgecue/releases/latest/download/ForgeCueKde-linux-kde-x64.AppImage) | [`.deb`](https://github.com/KaranocaVe/forgecue/releases/latest/download/forgecue-kde_0.6.6_amd64.deb) · [`.rpm`](https://github.com/KaranocaVe/forgecue/releases/latest/download/forgecue-kde-0.6.6-1.fc44.x86_64.rpm) · [`.tar.gz`](https://github.com/KaranocaVe/forgecue/releases/latest/download/forgecue-kde-0.6.6-linux-x86_64.tar.gz) |

完整校验文件（[`SHA256SUMS.txt`](https://github.com/KaranocaVe/forgecue/releases/latest/download/SHA256SUMS.txt)）、独立 CLI 压缩包与构建溯源证明均发布于 [GitHub Releases](https://github.com/KaranocaVe/forgecue/releases/latest) 与 [ForgeCue 分发中心](https://karanocave.github.io/forgecue/)。

### macOS（Homebrew 与 DMG）

```bash
brew tap karanocave/forgecue
brew install --cask forgecue
```

内置 Sparkle 2 自动更新。

> **首次启动提示**：当前版本采用 ad-hoc 签名。若 macOS Gatekeeper 弹窗拦截，将 `ForgeCue.app` 拖入 `/Applications` 后执行 `xattr -dr com.apple.quarantine /Applications/ForgeCue.app`（或右键选择「打开」）。

### Windows 11（Scoop 与 WinGet）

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

> **首次启动提示**：当前 Windows 安装包尚未做商业代码签名，若出现 SmartScreen 提示请点击「更多信息 → 仍要运行」。

### Linux（GNOME、KDE Plasma 6 与 CLI）

**Debian 13+ / Ubuntu 25.04+（CLI 同时兼容 Ubuntu 24.04 LTS — 官方签名 APT 源）：**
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

**Nix Flake：**
```bash
nix run github:KaranocaVe/forgecue#forgecue-gnome    # 或 #forgecue-kde / #forgecue-cli
```

<details>
<summary>更多 Linux 安装方式（Arch Linux AUR、Flatpak 与 Homebrew CLI）</summary>

- **Arch Linux（基于本仓库 `PKGBUILD`）**：配合 Release 的 `SHA256SUMS.txt` 运行 `just generate-aur <ver> SHA256SUMS.txt dist-aur`，再执行 `makepkg -si`（[说明](packaging/aur/README.md)）。
- **Flatpak（基于本仓库清单）**：运行 `just generate-flatpak-sources`，使用 `flatpak-builder --user --install` 构建 `packaging/flatpak/io.github.karanocave.ForgeCue.{Gnome,Kde}.yml`（[说明](packaging/flatpak/README.md)）。
- **Homebrew（Linux CLI）**：`brew tap karanocave/forgecue && brew install forgecue-cli`。

</details>

## 命令行与 Rust SDK

习惯终端或希望把通知接入脚本工作流？**ForgeCue CLI** 覆盖 macOS、Windows 与 Linux（可通过 Homebrew `forgecue-cli`、Scoop `forgecue/forgecue-cli`、WinGet `KaranocaVe.ForgeCue.CLI`、APT、DNF、Nix 或 [GitHub Releases](https://github.com/KaranocaVe/forgecue/releases/latest) 安装）：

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
- [接入新平台前端](docs/ADDING_A_FRONTEND.md) · [安全模型](docs/SECURITY_MODEL.md) · [隐私政策](PRIVACY.md) · [Gitify 功能对照](docs/FEATURE_PARITY.md) · [路线图](docs/ROADMAP.md)

欢迎提交新通知源适配、界面体验改进、多语言润色与问题反馈，详情见 [CONTRIBUTING.md](CONTRIBUTING.md)。

## Star History

<a href="https://www.star-history.com/#KaranocaVe/forgecue&Date">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="https://api.star-history.com/svg?repos=karanocave/forgecue&type=Date&theme=dark" />
    <source media="(prefers-color-scheme: light)" srcset="https://api.star-history.com/svg?repos=karanocave/forgecue&type=Date&theme=light" />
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
