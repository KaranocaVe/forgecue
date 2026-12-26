<p align="center">
  <img src="assets/logo.png" width="128" height="128" alt="ForgeCue App Icon" />
</p>

<h1 align="center">ForgeCue</h1>

<p align="center">
  <strong>由 Rust 驱动的跨平台 Git Forge 通知客户端，配备真正原生的操作系统界面。</strong>
</p>

<p align="center">
  <a href="https://github.com/KaranocaVe/forgecue/actions/workflows/ci-rust.yml"><img src="https://github.com/KaranocaVe/forgecue/actions/workflows/ci-rust.yml/badge.svg" alt="CI: Rust Core" /></a>
  <a href="https://github.com/KaranocaVe/forgecue/actions/workflows/ci-macos.yml"><img src="https://github.com/KaranocaVe/forgecue/actions/workflows/ci-macos.yml/badge.svg" alt="CI: macOS" /></a>
  <a href="https://github.com/KaranocaVe/forgecue/actions/workflows/ci-windows.yml"><img src="https://github.com/KaranocaVe/forgecue/actions/workflows/ci-windows.yml/badge.svg" alt="CI: Windows 11" /></a>
  <a href="https://github.com/KaranocaVe/forgecue/actions/workflows/ci-linux-gui.yml"><img src="https://github.com/KaranocaVe/forgecue/actions/workflows/ci-linux-gui.yml/badge.svg" alt="CI: Linux GNOME & KDE" /></a>
  <a href="https://github.com/KaranocaVe/forgecue/actions/workflows/security.yml"><img src="https://github.com/KaranocaVe/forgecue/actions/workflows/security.yml/badge.svg" alt="Security Audit" /></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/License-MIT-blue.svg" alt="License: MIT" /></a>
  <img src="https://img.shields.io/badge/Rust-1.89%2B%20(Edition%202024)-orange.svg" alt="Rust 1.89+" />
</p>

<p align="center">
  <a href="README.md">English</a> · <strong>简体中文</strong>
</p>

---

**ForgeCue** 是一个开源、跨平台的 Git Forge 通知管理系统与可嵌入 Rust SDK，其核心架构原则为：

> **Shared Core, Native Frontends（共享核心，原生前端）。**

ForgeCue 不是 Electron 或 WebView 客户端。它将全部 Forge 适配、并发同步、缓存持久化、筛选查询、安全凭据管理与状态机收束于无头（Headless）、跨平台的 **Rust Core**（`forgecue`），并以进程内直连驱动四大桌面原生客户端：**macOS（SwiftUI + Liquid Glass）**、**Windows 11（Fluent 2 + WinUI 3）**、**Linux GNOME（GTK 4 + Libadwaita）** 与 **Linux KDE Plasma 6（Qt 6 + Kirigami 6 + Breeze）**。

## 全平台原生界面截图

### macOS（SwiftUI + Liquid Glass）
<p align="center">
  <img src="assets/screenshot-macos-window.png" width="96%" alt="ForgeCue macOS 原生三栏收件箱窗口（深色模式）" />
</p>
<p align="center">
  <img src="assets/screenshot-macos-inbox.png" width="38%" alt="ForgeCue macOS 原生菜单栏收件箱" />
  <img src="assets/screenshot-macos-settings.png" width="54%" alt="ForgeCue macOS 原生设置" />
</p>

### Windows 11（Fluent 2 + WinUI 3 + Mica / DesktopAcrylic）
<p align="center">
  <img src="assets/screenshot-windows-light.png" width="66%" alt="ForgeCue Windows 11 Fluent 2 浅色模式" />
  <img src="assets/screenshot-windows-flyout.png" width="29%" alt="ForgeCue Windows 11 DesktopAcrylic 托盘浮窗" />
</p>
<p align="center">
  <img src="assets/screenshot-windows-dark.png" width="96%" alt="ForgeCue Windows 11 Fluent 2 深色模式" />
</p>

### Linux GNOME（GTK 4 + Libadwaita）与 KDE Plasma 6（Qt 6 + Kirigami 6 + Breeze）
<p align="center">
  <img src="assets/screenshot-gnome-light.png" width="48%" alt="ForgeCue GNOME Libadwaita 浅色模式" />
  <img src="assets/screenshot-gnome-dark.png" width="48%" alt="ForgeCue GNOME Libadwaita 深色模式" />
</p>
<p align="center">
  <img src="assets/screenshot-kde-light.png" width="48%" alt="ForgeCue KDE Plasma 6 Breeze 浅色模式" />
  <img src="assets/screenshot-kde-dark.png" width="48%" alt="ForgeCue KDE Plasma 6 Breeze 深色模式" />
</p>

*以上截图均实时捕获自共享 Rust Core（`forgecue` / `forgecue-ffi` / `forgecue-cabi`）端到端驱动的真实原生客户端。*

## 核心能力

- **15 类内置通知源 + 开放自定义适配器** — 完整对齐上游 [Gitify](https://github.com/gitify-app/gitify) v8.4.0 有效业务功能（详见 [docs/FEATURE_PARITY.md](docs/FEATURE_PARITY.md)），并扩展 11 类现代开发者通知源与第三方适配器扩展机制：
  - **Git Forge 与代码评审**：GitHub（Cloud、数据驻留 `*.ghe.com`、GHES GraphQL 批量详情与 SSO 检测）、GitLab（Cloud 与自托管）、Gitea / Forgejo / Codeberg、Bitbucket Cloud、Bitbucket Data Center、Gitee、GitCode、Hugging Face Hub、Gerrit（Attention Set）。
  - **议题追踪、可观测性与社区**：Linear、Sentry（本地归档与显式远程 Resolve）、Discourse。
  - **推送中继与标准订阅源**：Gotify、ntfy（公开或认证主题）、Atom / RSS / JSON Feeds。
  - **第三方自定义适配器**：通过 `ForgeKind::custom("slug")`、`ForgeAdapter` 与 `forgecue::adapter_kit` 零修改 Core 接入任意自定义源。
- **安全认证与系统凭据库** — 支持 PAT、GitHub OAuth Device Flow（`device_code` 严格隔离于 Rust 内存，永不跨 FFI 暴露）、自定义 OAuth App、原生 GitHub CLI（`gh`）集成与免密公开源；默认使用按目录隔离命名空间的操作系统安全凭据库（macOS Keychain、Windows Credential Manager、Linux 纯 Rust `zbus` Secret Service），无头环境 fail-closed 绝不静默明文落盘；支持自定义根 CA 与代理（`HttpClientConfig`）、全局拦截跨源重定向凭据泄漏并强制使用 `rustls-platform-verifier`。
- **可靠同步与 SQLite 持久化** — 支持 `ETag` / `If-Modified-Since` 条件请求（HTTP 304）、遵守 `X-Poll-Interval` 与 `Retry-After`、SQLite WAL 原子事务迁移与 `PRAGMA quick_check` 损坏备份恢复、本地已读/归档水位线、跨重启详情缓存、凭据代际（`credential_generation`）与操作纪元（`mutation_epochs`）并发防竞态保护。
- **完整筛选、分组、搜索与操作** — 支持全部 8 维可移植筛选条件及多源分面（`source:`、`urgency:`、`InboxCategory`）、广义分组（仓库/日期/账户/源类别/紧急度）、跨源规范 URL 去重、分账户投递策略、单条/仓库/全局已读与完成、显式远程 Resolve、单条取消订阅与分享链接解析。
- **独立 Rust SDK（`forgecue`）与 CLI（`forgecue-cli`）** — 支持细粒度 Cargo Feature Flags（支持 `--no-default-features` 无头裁剪）、下游零额外依赖重导出、多实例隔离、命令+状态快照+有界事件流与进度流订阅、严格 JSON Schema 校验以及 Gitify 非敏感配置安全导入。
- **原生 macOS 客户端（`apps/macos/`）** — 纯 Swift 6 / SwiftUI 架构（`MenuBarExtra`、三栏 `Window` 与原生 `Settings` 场景），辅以最小 AppKit/Carbon 系统桥接；在 macOS 26+ 原生启用 Liquid Glass 并优雅降级至 macOS 15 系统材质；内置 **Sparkle 2** Ed25519 验签自动更新，集成 `UserNotifications`、`SMAppService` 开机启动、Carbon 全局快捷键、`NWPathMonitor`、休眠/唤醒恢复、无障碍适配与英文/简体中文双语支持。
- **原生 Windows 11 客户端（`apps/windows/`）** — 基于 .NET 8 C# + WinUI 3（Windows App SDK 1.8）与 Fluent 2（支持 `x64` 与 `arm64`），通过 `forgecue-cabi` 直连核心；提供 Outlook 风格双层卡片工作区与 `MicaBackdrop`、统一阅读文档详情视图、15 款 Fluent 矢量 `PathIcon` 平台图标、4 卡片可视化主题选择器、`DesktopAcrylicBackdrop` 系统托盘浮窗、**Velopack** 内置自动更新（安装包启用，Scoop/Chocolatey/便携版自动停用）、原生 Windows Toast 通知、电源/网络恢复及 `en-US` / `zh-CN` 双语支持。
- **原生 Linux GNOME 48 客户端（`apps/linux-gnome/`）** — 基于 Rust GTK 4.16+（API 最低 4.14）+ Libadwaita 1.7+（`io.forgecue.Gnome`），直接进程内链接 `forgecue` 公共 Rust SDK，零 FFI 且强制 `#![forbid(unsafe_code)]`；提供自适应三栏布局、侧边栏层级账户树、开放式无边框阅读器、15 款符号化 SVG 平台图标、3 卡片风格选择器、AppImage 版本的 **Velopack** 自动更新（系统包/Nix/Flatpak 自动交由对应包管理器）、原生 `GNotification` 与休眠/唤醒恢复，以及中英文双语支持。
- **原生 Linux KDE Plasma 6 客户端（`apps/linux-kde/`）** — 基于 C++20 + Qt 6.6 + QML + Kirigami 6 + Breeze（`org.forgecue.kde`），经由 `forgecue-cabi` 驱动；提供可拖拽 `SplitView` 三栏布局、统一 `View` 详情阅读器、Dolphin 风格 `StatusBar` 与斑马纹紧凑多选列表、15 款单色 Breeze 平台 SVG、Plasma 6 可视化主题选择器、AppImage 版本的 **Velopack** 自动更新（系统包/Nix/Flatpak 自动交由对应包管理器）、`KStatusNotifierItem` 托盘与 `KNotification` 系统通知，以及中英文双语支持。

## 支持平台

| 组件 | macOS（`arm64` / `x86_64`） | Windows 11（`arm64` / `x64`） | Linux（`x86_64` / `aarch64`） |
| --- | --- | --- | --- |
| Rust Core 与公共 SDK（`forgecue`） | 已验证（CI + 本地） | 已验证（CI `windows-latest` 与 `windows-11-arm`） | 已验证（CI `ubuntu-latest`、`debian:trixie`、`fedora:44`） |
| 独立 CLI（`forgecue`） | 发行包（`aarch64`、`x86_64`）+ Homebrew | 发行包（`x86_64`、`aarch64`）+ Scoop / WinGet / Chocolatey | 发行包（`x86_64`、`aarch64`）+ APT / DNF / Nix / Homebrew / AUR |
| 语言绑定层 | UniFFI 0.33（`ForgeCueFFI.xcframework`，`0.6.0`） | C99 ABI（`forgecue_cabi.dll`，`0.6.0`） | 直连 Rust SDK（GNOME）与 C99 ABI `libforgecue_cabi.so`（KDE，`0.6.0`） |
| 原生桌面客户端 | **macOS 15+ SwiftUI / Liquid Glass**（Universal `.dmg`、Homebrew Cask、Sparkle 2） | **WinUI 3 / Fluent 2**（Velopack `Setup.exe`、`Portable.zip`、Scoop、WinGet、Chocolatey） | **GNOME 48 与 KDE Plasma 6**（签名 APT/DNF 源、`.deb`/`.rpm`、Velopack AppImage、Nix Flake、AUR、Flatpak、`.tar.gz`） |

## 安装

所有预构建产物、`SHA256SUMS.txt`、Cargo 依赖 SBOM 及 GitHub 构建溯源证明均发布于 [GitHub Releases](https://github.com/KaranocaVe/forgecue/releases)。官方签名 APT/RPM 源与 macOS Sparkle 更新源托管于 [ForgeCue 分发中心](https://karanocave.github.io/forgecue/)。

### macOS（`arm64` + `x86_64` 通用包，macOS 15+）

```bash
# Homebrew Tap（推荐）
brew tap karanocave/forgecue
brew install --cask forgecue   # 原生 macOS 客户端（auto_updates true，macOS 26+ 原生 Liquid Glass）
brew install forgecue-cli      # 独立 CLI 与 Shell 补全（支持 macOS 与 Linux）
```

- **直接下载**：从 [GitHub Releases](https://github.com/KaranocaVe/forgecue/releases) 获取 `ForgeCue-<ver>-macos.dmg`。
- **自动更新与签名说明**：内置 **Sparkle `2.11.1`**，通过 `https://karanocave.github.io/forgecue/macos/appcast.xml` 进行 Ed25519 验签更新。当前 `ForgeCue.app` 采用 ad-hoc 签名（`codesign --sign -`）并固定 Bundle ID 为 `io.forgecue.app`，以便未来平滑切换至 Developer ID 签名与 Apple 公证而不破坏钥匙串或 Sparkle 身份。若首次打开出现 Gatekeeper 提示，将 `ForgeCue.app` 拖入 `/Applications` 后执行 `xattr -dr com.apple.quarantine /Applications/ForgeCue.app`（或右键 → 打开）。

### Windows 11（`x64` 与 `arm64`，自包含 WinUI 3 / Fluent 2）

- **自动更新安装程序（推荐）**：从 [GitHub Releases](https://github.com/KaranocaVe/forgecue/releases) 下载 `ForgeCue-win-x64-Setup.exe` 或 `ForgeCue-win-arm64-Setup.exe`，基于 **Velopack**（`win-x64` / `win-arm64` 通道）提供用户级安装与应用内自动更新，无需预装 .NET 或 Windows App SDK。
- **Scoop**：
  ```powershell
  scoop bucket add forgecue https://github.com/KaranocaVe/scoop-forgecue
  scoop install forgecue/forgecue      # 便携桌面版（自动禁用 Velopack 自更新）
  scoop install forgecue/forgecue-cli  # 独立 CLI
  ```
- **WinGet**：
  ```powershell
  winget install KaranocaVe.ForgeCue
  winget install KaranocaVe.ForgeCue.CLI
  ```
  *（向 `microsoft/winget-pkgs` 提交的清单 PR 随 `v0.6.0` 发布，生效时间取决于 Microsoft 审核进度。）*
- **Chocolatey**：包脚本（`packaging/chocolatey/`、`scripts/generate-chocolatey.py`）已在 CI 中打包并测试。推送至 Chocolatey 社区仓库（`choco install forgecue` / `forgecue-cli`）需配置维护者凭据 `CHOCOLATEY_API_KEY`，亦可直接本地 `choco pack` 安装。
- **便携版与 CLI**：GitHub Releases 同时提供 `ForgeCue-win-{x64,arm64}-Portable.zip`（自动禁用 Velopack 自更新）与 `forgecue-v<ver>-{x86_64,aarch64}-pc-windows-msvc.zip`。*（当前为未签名构建，若首次运行出现 SmartScreen 提示，点击「更多信息 → 仍要运行」。）*

### Linux（GNOME 48、KDE Plasma 6 与独立 CLI）

官方 APT 与 RPM 源均使用 ForgeCue Ed25519 GPG 公钥签名（指纹 `7C88 E682 2FC4 5B63 E2BF C2DC C08B E346 D70B 9BF4`，公钥托管于 `https://karanocave.github.io/forgecue/forgecue-archive-keyring.asc`）。

- **Debian 13（Trixie+）与 Ubuntu（24.04+ CLI，25.04 / 26.04+ 桌面版）— 官方签名 APT 源**：
  ```bash
  curl -fsSL https://karanocave.github.io/forgecue/apt/forgecue.gpg | sudo tee /usr/share/keyrings/forgecue-archive-keyring.gpg >/dev/null
  curl -fsSL https://karanocave.github.io/forgecue/apt/forgecue.sources | sudo tee /etc/apt/sources.list.d/forgecue.sources >/dev/null
  sudo apt update
  sudo apt install forgecue-cli    # 或 forgecue-gnome / forgecue-kde
  ```
- **Fedora 44+ — 官方签名 DNF / RPM 源**：
  ```bash
  sudo curl -fsSL https://karanocave.github.io/forgecue/rpm/forgecue.repo -o /etc/yum.repos.d/forgecue.repo
  sudo dnf install forgecue-cli    # 或 forgecue-gnome / forgecue-kde
  ```
- **自更新 AppImage（Velopack，`x86_64`）**：从 [GitHub Releases](https://github.com/KaranocaVe/forgecue/releases) 下载 `ForgeCueGnome-linux-gnome-x64.AppImage` 或 `ForgeCueKde-linux-kde-x64.AppImage`，通过 GitHub Releases 自动更新（`linux-gnome-x64` / `linux-kde-x64`）；DEB、RPM、AUR、Nix 与 Flatpak 安装版本会自动交由对应包管理器管理更新。
- **Nix Flake（`x86_64-linux`、`aarch64-linux`）**：
  ```bash
  nix run github:KaranocaVe/forgecue#forgecue-cli
  nix run github:KaranocaVe/forgecue#forgecue-gnome
  nix run github:KaranocaVe/forgecue#forgecue-kde
  ```
  *（同时提供 `overlays.default` 与 `devShells.{default,gnome,kde}`。）*
- **Homebrew（Linux CLI，`x86_64` / `arm64`）**：`brew tap karanocave/forgecue && brew install forgecue-cli`。
- **Arch Linux（AUR）**：`scripts/generate-aur.sh` 可生成 `forgecue-cli-bin`、`forgecue-gnome-bin`、`forgecue-kde-bin` 的 `PKGBUILD` 与 `.SRCINFO`（已在 Arch CI 中构建与检查）。自动推送至 `aur.archlinux.org` 需配置维护者凭据 `AUR_SSH_PRIVATE_KEY`，亦可本地 `makepkg` 构建安装。
- **Flatpak / Flathub**：仓库内置 Flathub 清单（`packaging/flatpak/io.github.karanocave.ForgeCue.Gnome.yml`、`io.github.karanocave.ForgeCue.Kde.yml`）与离线 Cargo 源生成脚本（`scripts/generate-flatpak-sources.sh`），支持本地 `flatpak-builder` 构建；上架 Flathub 尚待维护者提交 PR 及配置 `.well-known/org.flathub.VerifiedApps.txt` 域名验证令牌。
- **直接下载单包与便携归档**：每个 GitHub Release 均附带独立 `.deb` / `.rpm` 包及便携 `.tar.gz`（`forgecue-v<ver>-<triple>.tar.gz`、`forgecue-gnome-<ver>-linux-x86_64.tar.gz`、`forgecue-kde-<ver>-linux-x86_64.tar.gz`）。

## 快速开始（从源码构建）

### 从源码构建并运行 CLI（无需安装 GUI SDK）

```bash
cargo build --release -p forgecue-cli

./target/release/forgecue status --json
./target/release/forgecue --config-schema
./target/release/forgecue --config-check

./target/release/forgecue accounts add --forge github --hostname github.com
./target/release/forgecue notifications refresh
./target/release/forgecue notifications list --unread-only
```

### 从源码构建四大原生桌面应用

**macOS（SwiftUI / Liquid Glass）：**
```bash
# 构建 Rust FFI XCFramework、Swift 应用及本地签名 dist/ForgeCue.app
./scripts/build-macos.sh

# 构建 Apple Silicon + Intel 通用二进制（Universal Binary）及 DMG
FORGECUE_UNIVERSAL=1 FORGECUE_CREATE_DMG=1 ./scripts/build-macos.sh

open dist/ForgeCue.app
```

**Windows 11（WinUI 3 / Fluent 2；若为 x64 请替换为 `x86_64-pc-windows-msvc` / `x64` / `win-x64`）：**
```powershell
cargo build --release -p forgecue-cabi --target aarch64-pc-windows-msvc
New-Item -ItemType Directory -Force apps/windows/native/win-arm64 | Out-Null
Copy-Item target/aarch64-pc-windows-msvc/release/forgecue_cabi.dll apps/windows/native/win-arm64/

dotnet publish apps/windows/ForgeCue.App/ForgeCue.App.csproj -c Release -p:Platform=ARM64 -r win-arm64 `
  -p:SelfContained=true -p:WindowsAppSDKSelfContained=true -o dist/ForgeCue-win-arm64
```

**Linux GNOME 48（GTK 4 / Libadwaita）：**
```bash
cargo build --manifest-path apps/linux-gnome/Cargo.toml --release
./apps/linux-gnome/target/release/forgecue-gnome
```

**Linux KDE Plasma 6（Qt 6 / Kirigami 6 / Breeze）：**
```bash
cargo build --release -p forgecue-cabi
cmake -S apps/linux-kde -B build-kde -G Ninja -DCMAKE_BUILD_TYPE=Release \
  -DFORGECUE_CABI_LIB_DIR="$PWD/target/release" \
  -DFORGECUE_CABI_INCLUDE_DIR="$PWD/crates/forgecue-cabi/include"
cmake --build build-kde
./build-kde/bin/forgecue-kde
```

完整构建、测试与打包说明请参阅 [docs/BUILD_AND_RELEASE.md](docs/BUILD_AND_RELEASE.md)。

## 实测性能与对比

以下数据实测于同一台 Apple Silicon 主机（Apple M5，32 GiB 内存，macOS 27.3，`rustc 1.99.1`，薄 LTO + 符号裁剪构建），同机对比已安装的 **Gitify `v8.4.0`（`arm64`，Electron）**；完整进程拆解与边界说明见 [docs/BENCHMARKS.md](docs/BENCHMARKS.md)：

| 指标 | Gitify `v8.4.0`（Electron, `arm64`） | ForgeCue `0.1.0`（原生） | 对比 |
| --- | ---: | ---: | --- |
| 应用包磁盘体积（`arm64`） | 266.2 MB | **15.6 MB**（Universal：31.7 MB） | **小 17.0 倍** |
| 运行进程数 | 5 个进程 | **1 个进程** | **少 5 倍** |
| 静置物理内存（`footprint -p`） | 203.0 MB | **22.0 MB** | **低 9.2 倍** |
| 静置 RSS（`ps -o rss`） | 275.8 MB | **63.5 MB** | **低 4.3 倍** |
| 静置 CPU（`t = 3s`, `t = 6s`） | 0.0% | **0.0%** | 持平 |
| CLI 热启动中位数（`forgecue status --json`） | 无 | **7.84 ms** | — |
| **5,000 条通知**综合筛选+令牌+文本搜索 | — | **633.9 µs**（Criterion） | — |
| SQLite WAL 读取 **500 条通知** | — | **643.6 µs**（Criterion） | — |

## 路线图

- **当前阶段（`0.6.x`）**：覆盖 15 类内置通知源与开放自定义适配器的跨平台 Rust Core、公共 Rust SDK、6 架构独立 CLI、Swift UniFFI 绑定与无 panic C99 ABI（`0.6.0`）、四大原生桌面客户端（macOS、Windows 11、Linux GNOME 48、Linux KDE Plasma 6）、内置自动更新（macOS Sparkle 2、Windows 与 Linux AppImage Velopack）以及全渠道分发体系（Homebrew Tap、GitHub Pages 托管的签名 APT/RPM 源、Nix Flake、Scoop、WinGet、Chocolatey、AUR 与 Flatpak 打包）。
- **规划中**：macOS Developer ID 签名与 Apple 公证、Windows Authenticode 代码签名、外部软件源正式上架（WinGet、Flathub、AUR、Chocolatey、crates.io）、更多源适配器（Azure DevOps、SourceHut 等）以及更深入的系统集成（Spotlight / Jump Lists / GNOME Search / KRunner）。
- **潜在方向**：iOS / Android 原生客户端、终端 TUI、可选后台守护进程与第三方编辑器/启动器集成。

## 许可证与上游致谢

ForgeCue 采用 [MIT 许可证](LICENSE)。

本项目的功能覆盖研究参考了 **[Gitify](https://github.com/gitify-app/gitify)**（MIT License，Copyright © 2015–2024 Emmanouil Konstantinidis）。ForgeCue 为独立使用 Rust、Swift、C# 与 C++/QML 编写的开源项目，并非 Gitify 官方项目。完整第三方版权声明请参阅 [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)。
