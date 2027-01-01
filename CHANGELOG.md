# Changelog

All notable changes to **ForgeCue** are documented in this file.

The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html). While in `0.x`, breaking changes to the Rust SDK or FFI/C ABI contracts are documented explicitly before `1.0.0`.

## [0.6.6](https://github.com/KaranocaVe/forgecue/compare/v0.6.5...v0.6.6) (2027-01-01)


### Documentation

* **privacy:** add PRIVACY.md and include PrivacyUrl in WinGet manifests ([e2f1fbf](https://github.com/KaranocaVe/forgecue/commit/e2f1fbf7f513cc1e0fe8d20d1816df44763cbd13))

## [0.6.5](https://github.com/KaranocaVe/forgecue/compare/v0.6.4...v0.6.5) (2026-12-31)


### Features

* **models:** add canonical enum slugs, zero-copy query APIs, and shared presentation primitives ([4bc7423](https://github.com/KaranocaVe/forgecue/commit/4bc7423c2deda046c1355c3d9d1f2c60bd29402d))


### Bug Fixes

* **ci:** resolve Clippy must_use ExitCode, Windows Win32 import, and test CodeQL false positives ([7a2d0f4](https://github.com/KaranocaVe/forgecue/commit/7a2d0f455b7279a7eb3364490ed447274b3b3d0d))
* **ci:** resolve zbus advisory, rustdoc/clippy lints, and WinUI import ([46d66a0](https://github.com/KaranocaVe/forgecue/commit/46d66a0dd77b5f382a2a637ce10cc00022092ee3))
* **core:** resolve concurrency races, isolate URL secrets, async config patch, and optimize state/storage ([0ae7a3a](https://github.com/KaranocaVe/forgecue/commit/0ae7a3a5737ec3abe42b2a3486937a90775e2e4c))
* **gnome:** resolve GTK 4/Libadwaita lifecycle, narrow layout, and GNOME HIG defects ([71c9ecd](https://github.com/KaranocaVe/forgecue/commit/71c9ecd1b37c30e536f49fc56e227176fca20140))
* **kde:** fix Breeze Dark provider SVG tinting, Kirigami HIG, and Plasma 6 UI defects ([cf45030](https://github.com/KaranocaVe/forgecue/commit/cf45030911a8d875c5bc74fcd9f4b4e4481cbbd5))
* **macos:** align SwiftUI inbox, popover, sheets, and HIG semantics with macOS 27 ([c74ccd0](https://github.com/KaranocaVe/forgecue/commit/c74ccd0e254c44ab0315db92ee48b47855eed775))
* **macos:** fix VoiceOver row selection, Clear Search focus/selection, and Undo selection restore ([1cc5600](https://github.com/KaranocaVe/forgecue/commit/1cc56009178e28e8011041f354af25b3e67ba0a1))
* **packaging:** omit redundant DisplayVersion in WinGet manifest ([43962e4](https://github.com/KaranocaVe/forgecue/commit/43962e4b4c193f9ee4cfbfafc14386d7089173ea))
* **packaging:** replace transitional gcc-libs with libgcc/libstdc++ in Arch AUR specs ([8448bc7](https://github.com/KaranocaVe/forgecue/commit/8448bc7ba7d474a55898262856c87e20f7a4a19d))
* **security:** migrate Linux Secret Service to secret-service 6 and GNOME to zbus 6 ([5e040e5](https://github.com/KaranocaVe/forgecue/commit/5e040e5963a7cd1dbe79c637f6417989927eb3f2))
* **ui:** resolve macOS 27 List section overlap, narrow-window clipping, popover bleed, and cross-platform layout defects ([8c34b42](https://github.com/KaranocaVe/forgecue/commit/8c34b42c48255f5fdc0dd721d837e9e934099d3a))
* **windows:** resolve WinUI 3 Fluent 2 UI, tray, localization, and lifecycle defects ([e86921c](https://github.com/KaranocaVe/forgecue/commit/e86921cf87e541af378e9a06125a8063c11429b5))


### Performance Improvements

* **build:** eliminate redundant builds and parallelize multi-target just recipes ([44ad170](https://github.com/KaranocaVe/forgecue/commit/44ad1702a8691a56417d06798e302866486c12bf))
* **build:** optimize Cargo dev/release profiles and decouple forgecue-bindgen ([5917b12](https://github.com/KaranocaVe/forgecue/commit/5917b12235d6ab08c1fca44ab7f78c6cccffbca9))
* **ci:** add CI opt-level=1, KDE ccache caching, and main-only PR cache writes ([d05c04e](https://github.com/KaranocaVe/forgecue/commit/d05c04e64618262db4d9dc143e9f96d63e098f84))
* **ci:** add full caching, mold linking, and fast CI profiles across workflows ([1ee14d5](https://github.com/KaranocaVe/forgecue/commit/1ee14d5287f53b6e13386900450bf45c489f6ae3))
* **ci:** parallelize Nix flake matrix, share NuGet cache, and match bindgen profile ([72ff430](https://github.com/KaranocaVe/forgecue/commit/72ff43055b513e85a01960c633ff0fc7425d80e4))
* **linux:** fix KDE ccache isolation, enable mold linking, and streamline Nix flake ([8f569bf](https://github.com/KaranocaVe/forgecue/commit/8f569bff7644fa14f83fcdda4d47108c95fd2296))


### Code Refactoring

* **adapters:** fix ISP defaults, decompose http, add public feed redirects & bounded concurrency, remove regex ([8372619](https://github.com/KaranocaVe/forgecue/commit/8372619b8201ff92089c91342841ab56829444ad))
* **bridge:** extract shared forgecue-bridge crate for FFI and C-ABI ([22dc181](https://github.com/KaranocaVe/forgecue/commit/22dc1818223c62e63ebc91a89ac7fc3291989218))
* **bridge:** upgrade contract to 0.8.0, eliminate Ffi DTO mirror, modularize C-ABI, and verify C99 signatures ([8f0ed9f](https://github.com/KaranocaVe/forgecue/commit/8f0ed9f6ecf8df3aefc7daf1bcfdbb70ea846df1))
* **core:** fix async URL migration, scheduler spin-loop, CoW stabilization, and adapter concurrency ([5799d3d](https://github.com/KaranocaVe/forgecue/commit/5799d3d05976e266b93080fd2eb131b784a9d9c8))
* **gnome:** enable GtkListView recycling, unify action dispatch, localize ErrorKinds, and adopt forgecue-demo-server ([1eb4d34](https://github.com/KaranocaVe/forgecue/commit/1eb4d342c8141f19cba54d9ac7462f4c21990c93))
* **gnome:** fix window/sleep/updater leaks, adopt async config & Core planner, gate demo, and split modules ([12ca4f1](https://github.com/KaranocaVe/forgecue/commit/12ca4f1efe30b1576d4fb51485fa1c3137e4fad9))
* **kde:** adopt C-ABI 0.7.0, remove private QML & model resets, gate demo harness, and split CoreBridge/QML ([6d5d55f](https://github.com/KaranocaVe/forgecue/commit/6d5d55f6cd6e6a2dbabb0c3a47137561d91a5402))
* **kde:** replace QVariantMap with typed model, decompose CoreBridge, complete 12-locale l10n, and adopt Bridge 0.8.0 ([0a6b393](https://github.com/KaranocaVe/forgecue/commit/0a6b393c04cc87fc996148a9602294f69fbb871b))
* **macos:** adopt bridge 0.7.0, fix multi-account delete/leaks, localize relative times, and split views ([131cbd5](https://github.com/KaranocaVe/forgecue/commit/131cbd5ce8e877955e0c45f682460bbedf4be292))
* **macos:** decompose AppStore coordinators, adopt Bridge 0.8.0, and replace window polling with WindowRegistry ([aeb1a51](https://github.com/KaranocaVe/forgecue/commit/aeb1a5180224ee7c3522986c6785cdc0b82e980c))
* **models:** consolidate provider specs, harden schema/urgency, and add shared presentation/delivery models ([e51b789](https://github.com/KaranocaVe/forgecue/commit/e51b789682366d9a4b060541e065dfb3bb343806))
* **sdk:** decompose forgecue crate, adapt async ConfigApi callers, and fix canonical URL benchmark ([88c39e1](https://github.com/KaranocaVe/forgecue/commit/88c39e139a620f1a3ac4e5d225d759f76aef48a5))
* **windows:** adopt C-ABI 0.7.0, add CLDR plurals, gate demo harness, fix disposal/async-void, and split files ([c150d30](https://github.com/KaranocaVe/forgecue/commit/c150d3000ac679749d1fc981902875ffd265ea4e))
* **windows:** extract headless MVVM state/diff engine, debounce search, localize ErrorKinds, and adopt Bridge 0.8.0 ([1e86bfc](https://github.com/KaranocaVe/forgecue/commit/1e86bfce7f39b7c3bd284c9d9f0129a6e558e396))
* **xtask:** extract governance, l10n, and packaging generators into crates/xtask ([cab64ee](https://github.com/KaranocaVe/forgecue/commit/cab64ee40d4c6e9bb4ae64598bbeb045ba41b5ab))


### Documentation

* reconcile architecture, FFI, security, benchmarks, and ADRs with v0.6.4 ([f306dd2](https://github.com/KaranocaVe/forgecue/commit/f306dd273ce43bf699fc8f10dbf5b398e326bbfe))


### Build & Packaging

* fix silent ldd/SHA256 gates, add flake.lock, and unify forgecue-gnome workspace ([e27b191](https://github.com/KaranocaVe/forgecue/commit/e27b191af5ca6f2f031a14bc98423ecb5c277e3b))

## [0.6.4](https://github.com/KaranocaVe/forgecue/compare/v0.6.3...v0.6.4) (2026-12-29)


### Features

* **l10n:** add 112 macOS HIG strings across 12 languages and expand Swift regression tests ([1503c40](https://github.com/KaranocaVe/forgecue/commit/1503c408d3fe01b81365d0246095b3a74039b701))
* **macos:** add delayed-commit Undo, isolated search, multi-selection, and host-scoped alerts ([9f28035](https://github.com/KaranocaVe/forgecue/commit/9f28035fdb68d9c58d3f0b24c0d7bf00817b8c72))
* **macos:** upgrade inbox, menu bar popover, commands, help guide, and accessibility ([eb264e1](https://github.com/KaranocaVe/forgecue/commit/eb264e13c500f217beab496689071de7288fe2eb))


### Bug Fixes

* **core:** default global shortcut to opt-in conflict-free Option+Shift+Cmd+G ([c823602](https://github.com/KaranocaVe/forgecue/commit/c823602e7a597ba757747cc492730174eb26c580))
* **macos:** harden window, popover, Dock, Sparkle, and notification delivery lifecycle ([3f751a1](https://github.com/KaranocaVe/forgecue/commit/3f751a1585d83dc039f73a4c48e99a2ad3bcd124))
* **macos:** unify Settings panes, shortcut recorder, OAuth Device Flow, and scroll chrome ([209e5dc](https://github.com/KaranocaVe/forgecue/commit/209e5dc5e8b1d3c96fe48af6b2df308c210802bf))

## [0.6.3](https://github.com/KaranocaVe/forgecue/compare/v0.6.2...v0.6.3) (2026-12-27)


### Bug Fixes

* **gnome:** fix narrow preferences overflow, sync widget churn, l10n precedence, and device flow UX ([370d764](https://github.com/KaranocaVe/forgecue/commit/370d764c781f447f96f9ed3bf89dd5ecaa78d1cd))
* **kde:** eliminate QQuickMenu crash, fix live theme switch, Kirigami i18n, and narrow layout ([361790e](https://github.com/KaranocaVe/forgecue/commit/361790e200ef36cee02655e2358be96a1458f71b))
* **macos:** fix macOS 27 Liquid Glass chrome, layout, contrast, and NSTableView reentrancy ([10f5ee4](https://github.com/KaranocaVe/forgecue/commit/10f5ee47d8d53a6714416b4ac155cd8af1eb361f))
* **macos:** fix Settings Accounts toolbar bleed, unfocused contrast, and sheet/config edge cases ([f35f0b2](https://github.com/KaranocaVe/forgecue/commit/f35f0b2608e910cda9cdc229dc974aea988f2fcf))
* **packaging:** bundle Qt SVG plugins and Breeze palettes in KDE deb and AppImage ([a6d6fc6](https://github.com/KaranocaVe/forgecue/commit/a6d6fc60ec1d72203fd6abf3f5d5e974438c4ca8))
* **windows:** fix Mica card restore, dark scrim, tray clipping, HiDPI titlebar, and Dark Dimmed theme ([eb0e235](https://github.com/KaranocaVe/forgecue/commit/eb0e235676972a838ea26bd9db8327619754a47c))


### Documentation

* **readme:** add native desktop notification banner showcase scenes ([f31131d](https://github.com/KaranocaVe/forgecue/commit/f31131d759ab0ea7c30f848348ccfd21208fb6ea))

## [0.6.2](https://github.com/KaranocaVe/forgecue/compare/v0.6.1...v0.6.2) (2026-12-27)


### Features

* **core:** expand language metadata and locale resolution to 12 languages ([96bd282](https://github.com/KaranocaVe/forgecue/commit/96bd2821293d961e0b08562285b03879c6e7a636))
* **gnome:** migrate to 12-language native GNU gettext PO/MO catalogs ([a2d94ba](https://github.com/KaranocaVe/forgecue/commit/a2d94ba8ff5ee93b61477614e4a58999c3142225))
* **kde:** migrate to 12-language native KF6::I18n PO/MO catalogs ([79d866a](https://github.com/KaranocaVe/forgecue/commit/79d866a118816bd2d81d2c4d2f2cf332d2410bd3))
* **macos:** add 12-language native Xcode String Catalog localization ([ae135da](https://github.com/KaranocaVe/forgecue/commit/ae135daf1653c0c4854107202842eee363f68929))
* **windows:** migrate to 12-language native WinUI 3 MRT Core Resources.resw ([df2b812](https://github.com/KaranocaVe/forgecue/commit/df2b8127bdc1359c5bbf0d3f6408893b3e2dfd0d))


### Bug Fixes

* **ci:** add .ps1 extension to Windows pwsh just recipes and SHA256-verified actionlint ([f95a49a](https://github.com/KaranocaVe/forgecue/commit/f95a49abb82d8207bf76e3526226e6a6e1582ae0))
* **ci:** fix Windows just default paths and online Cargo.lock sync in Release Please ([c19cabe](https://github.com/KaranocaVe/forgecue/commit/c19cabe303cf019e64e8939f8e9eb795a3584309))
* **core:** avoid Windows Velopack data collision and tolerate missing OS CA store ([dddc7dd](https://github.com/KaranocaVe/forgecue/commit/dddc7dd70ca2b7f74df60147df7f615aef1b1170))
* **packaging:** fix KDE deb/shutdown crash, AppImage libs, and Windows static-CRT CLI ([3f3538f](https://github.com/KaranocaVe/forgecue/commit/3f3538f17f93f0a1525dcd192c5effe118307f39))
* **platform:** satisfy Windows clippy single_match_else in resolve_local_dirs ([79a7aac](https://github.com/KaranocaVe/forgecue/commit/79a7aac89820da5c1d6f85332c97d89b115b83bf))
* **release:** sync README download URLs safely and support draft-release checkout ([51f089f](https://github.com/KaranocaVe/forgecue/commit/51f089f28208d08d9cfa0d767421025d6a7e84c9))
* **windows:** verify ForgeCue.pri and all 12 compiled MRT languages in CI ([21c2354](https://github.com/KaranocaVe/forgecue/commit/21c2354f0bce45c2ee26ed71216b0e46138c5edc))


### Documentation

* **readme:** add one-click download links and scenario-driven visuals ([73f2ecf](https://github.com/KaranocaVe/forgecue/commit/73f2ecf7e0bd8c30d9e71ff9e0acc2d303bd676c))
* **readme:** remove side-by-side comparison section ([76bf647](https://github.com/KaranocaVe/forgecue/commit/76bf647250969a693817dc1d9ed13115c28b1fd1))

## [0.6.1] — 2026-12-26

UI polish for macOS, streamlined distribution channels, and refreshed product documentation & showcase visuals. The FFI & C99 ABI contract version remains `0.6.0`.

### Fixed

- **macOS Native UI Polish (`apps/macos/`)**:
  - Fixed Menu Bar popover scroll content bleeding behind the bottom footer controls (`MenuBarInboxView`).
  - Replaced disconnected flat category blocks and triple-nested selected-row borders with a unified segmented capsule track and calm tint selection (`ForgeCueSurfaceTheme`, `MenuBarNotificationCardRow`), removed duplicate stacked account/repo disclosure chevrons, and aligned metadata separators.
  - Replaced noisy multi-color sidebar circle blocks in `Sources & Projects` and `Accounts` with aligned native SF Symbols and tail truncation (`MainInboxView`), refined row urgency pills and metadata separators (`MailNotificationRowView`), and redesigned `NotificationDetailView` into a unified left-aligned editorial reading header without duplicate review banners.
  - Refined Settings → Accounts sidebar (`AccountsSettingsView`) with native `.sidebar` styling, high-contrast selection icons/stars, smooth circular avatar badge framing, and non-clipped default height.
- **KDE Demo Display Polish (`apps/linux-kde/`)**: Stripped loopback host prefixes from display-only sidebar container labels and non-repository group headers.

### Removed

- Removed Chocolatey packaging scripts, CI/release jobs, and Windows `AppInstallChannel.Chocolatey` detection (`packaging/chocolatey/`, `scripts/generate-chocolatey.py`); Windows distribution focuses on Velopack `Setup.exe`, `Portable.zip`, WinGet, and Scoop.

### Changed

- Rewrote `README.md` and `README.zh-CN.md` as product-focused introductions backed by 10 studio-composed Light/Dark adaptive showcase visuals (`assets/showcase-*.png`), updated GitHub Pages (`packaging/repos/index.html.tmpl`) for repo-direct Arch (`makepkg`) and Flatpak (`flatpak-builder`) installs, and refreshed multi-platform 2× HiDPI showcase demo datasets.

## [0.6.0] — 2026-12-26

Multi-channel release, deployment, and built-in auto-updater overhaul across **macOS**, **Windows 11**, and **Linux** (GNOME 48, KDE Plasma 6, and CLI). The FFI & C99 ABI contract version remains `0.6.0`.

### Added

- **macOS Built-In Sparkle 2 Auto-Updater & DMG-Only Releases (`apps/macos/`, `scripts/build-macos.sh`, `scripts/generate-appcast.sh`)**:
  - Integrated **Sparkle `2.11.1`** (`SPUStandardUpdaterController`) with inside-out ad-hoc signing (`codesign --force --sign -`), fixed Bundle ID `io.forgecue.app`, Ed25519 signature verification (`SUPublicEDKey`), and a GitHub Pages–hosted RSS feed at `https://karanocave.github.io/forgecue/macos/appcast.xml`.
  - Wired **Check for Updates…** in the menu bar / Advanced settings and mapped `AutomaticUpdates` (`Disabled` / `Default` / `Enabled`) cleanly onto Sparkle's `automaticallyChecksForUpdates` and `automaticallyDownloadsUpdates`.
  - Simplified GitHub Release macOS assets to **DMG-only** (`ForgeCue-<ver>-macos.dmg`, removing `.app.zip`) and updated `KaranocaVe/homebrew-forgecue` with `auto_updates true` and Linux `arm64` CLI support.
- **Windows 11 Velopack Auto-Updater & Package Managers (`apps/windows/`, `scripts/generate-{winget,scoop,chocolatey}.py`, `packaging/`)**:
  - Integrated **Velopack `1.3.39-g8d2844f`** (`VelopackApp.Build().Run()` in custom `Program.cs` and `UpdateService` on `win-x64` / `win-arm64` channels) producing `Setup.exe`, `Portable.zip`, `.nupkg`, and `releases.win-{x64,arm64}.json`, with automatic package-manager detection that disables self-updates for Scoop, Chocolatey, and portable installations.
  - Added multi-file **WinGet `1.12.0`** manifest generator (`KaranocaVe.ForgeCue` & `KaranocaVe.ForgeCue.CLI`, `en-US` + `zh-CN`), **Scoop** bucket (`KaranocaVe/scoop-forgecue`) & generator, and **Chocolatey** `.nuspec`/install/uninstall scripts with CI `choco pack` / install / uninstall verification.
- **Linux Velopack Auto-Updater & 8-Channel Distribution (`apps/linux-gnome/`, `apps/linux-kde/`, `flake.nix`, `scripts/`, `packaging/`)**:
  - Integrated **Velopack `1.3.39-g8d2844f`** into **GNOME 48** (Rust `velopack` crate with `#![forbid(unsafe_code)]`, `linux-gnome-x64`) and **KDE Plasma 6** (optional C++20 `velopack_libc`, `linux-kde-x64`) for self-updating AppImage builds, automatically deferring to system package managers for DEB/RPM/AUR/Nix/Flatpak installs.
  - Added full Linux packaging & repository infrastructure:
    - **Signed APT Repository** (Debian 13 Trixie+ / Ubuntu 24.04 CLI / 26.04+ GUI, deb822 + Ed25519 GPG key `7C88 E682 2FC4 5B63 E2BF C2DC C08B E346 D70B 9BF4`) hosted on GitHub Pages (`https://karanocave.github.io/forgecue/apt/`).
    - **Signed RPM/DNF Repository** (Fedora 44+, `rpmsign` + `createrepo_c` + signed `repomd.xml.asc`) hosted on GitHub Pages (`https://karanocave.github.io/forgecue/rpm/`).
    - Direct **`.deb`** (`scripts/package-deb.sh`) and **`.rpm`** (`scripts/package-rpm.sh`, `packaging/rpm/*.spec`) builders for `forgecue-cli`, `forgecue-gnome`, and `forgecue-kde`.
    - **Nix Flake** (`flake.nix`) building `forgecue-cli`, `forgecue-cabi`, `forgecue-gnome`, and `forgecue-kde` with overlay and devShells.
    - **Arch AUR** generator (`scripts/generate-aur.sh`) for `forgecue-{cli,gnome,kde}-bin` (`PKGBUILD` + `.SRCINFO`).
    - **Flathub** manifests (`io.github.karanocave.ForgeCue.Gnome.yml`, `io.github.karanocave.ForgeCue.Kde.yml`) and offline Cargo source generator (`scripts/generate-flatpak-sources.sh`).
    - **Velopack AppImages** (`scripts/package-appimage-{gnome,kde}.sh`) and portable **`.tar.gz`** archives.
- **End-to-End Packaging CI & GitHub Pages Distribution Hub (`.github/workflows/ci-packaging.yml`, `release.yml`, `scripts/build-pages-site.sh`)**:
  - Added `ci-packaging.yml` verifying Nix flake builds, real `apt-get install` on Debian 13 (Sequoia `sqv`), real `dnf install` on Fedora 44, Velopack AppImage assembly & extraction, Arch `makepkg` + `namcap` + `.SRCINFO` parity, and Flathub `flatpak-builder-lint` on every PR.
  - Upgraded `ci-linux-gui.yml` and `release.yml` from EOL Fedora 42 to Fedora 44 and Debian 13 (`debian:trixie`).

## [0.5.2] — 2026-12-26

System notifications, scheduler reliability, and cross-platform runtime bug-fix release across **Rust Core**, **macOS**, **Windows 11**, **Linux GNOME 48**, and **Linux KDE Plasma 6**. The FFI & C99 ABI contract version remains unchanged at `0.6.0`.

### Fixed

- **macOS System Notifications & Runtime (`apps/macos/`, `scripts/build-macos.sh`)**:
  - Added live `UNNotificationSettings` inspection (`OSNotificationAuthorizationStatus`) surfaced directly in **Settings → Notifications** with one-click **Allow Notifications** and **Open System Settings…** recovery controls when macOS notifications are denied or set to alert style `None`.
  - Switched banner alerts to Focus/DND-compliant `UNNotificationSound.default` (muting at `0%` volume and sounding only once per burst; restricting `NSSound` fallback strictly to banner-off sound-only mode) and made **Send Test Notification** async and honest when blocked by macOS.
  - Registered `UNUserNotificationCenter.delegate` and notification categories synchronously inside `applicationDidFinishLaunching` before any async work, ignored `UNNotificationDismissActionIdentifier`, awaited quick-action completion inside `didReceive`, refreshed snapshots prior to alert delivery, added `NSUserNotificationAlertStyle = banner` to `Info.plist`, upgraded burst delivery to 3 individual thread-grouped banners (with title previews on larger batches), and removed the in-memory `publishedIds` gate so cleared notifications withdraw cleanly across restarts.
  - Fixed window foreground activation from `.accessory` / global shortcut / notification clicks, prevented `⇧⌘G` from hiding Settings or leaving the Dock icon stuck, guarded MenuBarExtra → Settings activation policy transitions, deferred Settings-hosted Add Account sheet presentation, lowered oversized Notifications/Filters pane `minHeight` for laptop screens, persisted debounced slider changes on keyboard/track clicks, disabled non-functional update controls on unsigned builds, routed menu bar commands to the active surface, eliminated stale avatar flashes in `CircularAvatarView`, and cleared recovered error banners cleanly.
- **Rust Core (`crates/forgecue-core/`)**:
  - Fixed background scheduler stalling for a full `fetch_interval_ms` after system wake or network reconnect instead of syncing immediately, and threaded shutdown cancellation into scheduled syncs.
  - Added priority-ordered scheduler wake classification (`RescheduleOnly < SyncNormal < SyncForceOnce`) so unrelated UI/platform config edits no longer trigger full HTTP syncs across all accounts, while interval changes reschedule cleanly and scope/enrichment changes fetch fresh data.
  - Suppressed false historical OS alert storms when widening sync scope (`participating`, `fetch_all_notifications`, `max_pages_per_sync`), preserved initial enrichment cache in `notify_window_focused()` while bypassing `304 Not Modified` once on actual invalidation, settled delayed `delay_notification_state` rows on server-owned providers across `304` responses with in-flight mutation guards, and aligned `facet_counts.categories` and snapshot totals with active portable and local account filters.
- **Windows 11 (`apps/windows/`)**:
  - Eliminated duplicate browser tabs opened on notification clicks (Rust Core already opens the URL), normalized `Ctrl+...` global hotkeys back to Rust Core's canonical `CommandOrControl+...` syntax on Apply, implemented Action Center toast `Tag`/`Group` tracking and `notificationsCleared` withdrawal, added **Send test notification** and `0%` volume muting, fixed `DelayNotificationState` row visibility, and moved event subscription ahead of `Client.StartAsync()`.
- **Linux GNOME 48 & KDE Plasma 6 (`apps/linux-gnome/`, `apps/linux-kde/`)**:
  - Registered GNOME desktop notification `GAction`s in `connect_startup` with cold-launch activation, fixed `app.present-window`, tracked and withdrew `"forgecue-batch"` notifications, fixed `delay_notification_state` query filtering, and connected KDE `QQuickWindow::activeChanged` to `bridge.notifyWindowFocused()`.

## [0.5.1] — 2026-12-26

Four-platform large-scale visual QA and UI polish release resolving 116 pixel-verified visual defects across **macOS**, **Windows 11**, **Linux GNOME 48**, and **Linux KDE Plasma 6**, verified across 120 live high-resolution captures covering Light & Dark modes, `en` & `zh-Hans`/`zh-CN`, compact/narrow layouts, Settings panes, Add Account wizards, and Menu Bar / Tray flyouts. The FFI & C99 ABI contract version remains unchanged at `0.6.0`.

### Fixed & Polished

- **macOS Native SwiftUI / Liquid Glass (`apps/macos/`)**:
  - Eliminated opaque dark header boxes on Liquid Glass surfaces, restored vivid accent blue on selected Smart List tiles, refined `Notifications` 4-section height/scrolling, added clean rounded-border inputs on `Filters`, and made Bitbucket Data Center's PAT field visible without scroll cutoff.
  - Upgraded CI progress tracks to proportional multi-segment passed/failed/pending bars (including 100% full-red `0/4` failure state), fixed Dark Mode label swatch contrast, surfaced actionable orange `@account` failure cards cleanly, and completed `zh-Hans` localization across sheets and settings.
  - Centered `PopoverCircleMenuButton` glyphs (`≡` and `…`) cleanly inside their `28×28pt` circular glass plates (eliminating AppKit `NSPopUpButton` left-offset and right-margin spill) and tightened popover footer truncation priority.
- **Windows 11 Fluent 2 / WinUI 3 (`apps/windows/`)**:
  - Fixed reading pane right-edge clipping in compact (`48px`) `NavigationView` mode by moving the `860px` max readable measure off `ScrollViewer`'s direct child onto a `Grid.ColumnDefinition` with `HorizontalScrollMode="Disabled"`.
  - Fixed `SettingsSelectorBar` indicator pill synchronization across cached navigation and live language changes, lowered `TitleSearchBox` minimum width (`260 -> 120`) so narrow `680px` windows keep the search magnifier visible, localized auth method subtitles in `zh-CN` account cards, and refined CommunityToolkit `SettingsCard` / `SettingsExpander` layouts across all 5 Settings tabs and 4 `DesktopAcrylic` tray flyouts.
  - Expanded `--screenshot-demo` to 29 deterministic end-to-end views and removed conflicting `ConfigPath` alongside `GithubApiBaseOverride` so demo runs stay strictly in memory.
- **Linux GNOME 48 GTK 4 / Libadwaita 1.7 (`apps/linux-gnome/`)**:
  - Resolved 26 visual defects across dialog spacing, Dark Mode contrast, label chips, sidebar alignment, and `zh-Hans` localization; replaced `gtk4::Box` with `adw::Bin` on `.fc-actor-badge` (fixing vertical stretch on non-human Gotify/bot details) and hid `Start Device Flow` while the active OAuth code card is displayed.
  - Expanded `--screenshot-demo` to 25 deterministic views across Light/Dark, narrow, Settings, Add Account, and `zh-Hans`.
- **Linux KDE Plasma 6 Qt 6 / Kirigami 6 / Breeze (`apps/linux-kde/`)**:
  - Resolved 30 visual defects with zero QML warnings: restored full wide header `ActionToolBar` visibility (`Group`, `Sort`, `Refresh`, `Mark Read`, `Mark as Done`, `Open`), fixed `GridLayout` row placement on `Request Private Repo Scopes`, localized all dialog `Close` / `Cancel` footer buttons in `zh-Hans`, eliminated right-border bleed and dark-mode avatar contrast defects, aligned `Source & Synchronization` flush-left, and stripped loopback host prefixes in Gotify detail metadata.
  - Expanded `--screenshot-demo` to 23 deterministic views across Light/Dark, narrow, compact multi-select, Settings, Add Account, shortcuts, and `zh-Hans`.
- **Documentation & Showcase Assets (`assets/`)**:
  - Refreshed all 10 README showcase screenshots across macOS, Windows 11, GNOME 48, and KDE Plasma 6 from live post-polish `v0.5.1` captures.

## [0.5.0] — 2026-12-26

Full multi-platform native desktop release introducing the panic-free C99 ABI (`forgecue-cabi`), first-party native desktop applications for **Windows 11 (Fluent 2 / WinUI 3)**, **Linux GNOME 48 (GTK 4 / Libadwaita 1.7)**, and **Linux KDE Plasma 6 (Qt 6 / Kirigami 6 / Breeze)** alongside macOS, pre-release adversarial audit hardening across all layers, and full multi-platform release packaging.

### Added

- **Panic-Free C99 ABI (`crates/forgecue-cabi`, Contract `0.6.0`)**:
  - Added a dedicated `cdylib`/`staticlib` C99 ABI (`crates/forgecue-cabi/include/forgecue_cabi.h`, 64 exported symbols) wrapping the public `forgecue` Rust SDK with 100% parity with `forgecue-ffi` `0.6.0` plus `forgecue_engine_add_account_public` for unauthenticated feeds and public ntfy topics (see [ADR-0011](docs/adr/0011-c-abi-for-windows-and-kde.md)).
  - Enforced `#![deny(clippy::panic)]`, `#![deny(clippy::undocumented_unsafe_blocks)]`, and `std::panic::catch_unwind` at every `extern "C"` boundary; owned private 2-thread Tokio runtime per `ForgeCueEngine*`; borrowed UTF-8 JSON buffers for async callbacks; deterministic `on_drop(user_data)` subscription finalizer; and opaque `ForgeCueDeviceFlowSession*` handles keeping confidential OAuth `device_code` secrets strictly inside Rust.
- **Native Windows 11 Fluent 2 / WinUI 3 Client (`apps/windows/`)**:
  - Built a first-party .NET 8 C# + WinUI 3 (Windows App SDK 1.8) client for both **`win-x64`** and **`win-arm64`**, consuming `forgecue_cabi.dll` via `[LibraryImport]` / `[UnmanagedCallersOnly]` (`ForgeCue.Core`) with xUnit integration tests (`ForgeCue.Core.Tests`).
  - Crafted an Outlook-style dual-sheet inbox shell on `MicaBackdrop` with a unified Reading Document detail pane, 15 custom Fluent vector `PathIcon` provider glyphs, a 4-card visual theme selector, CommunityToolkit `SettingsCard` / `SettingsExpander` preferences, a `Win+N`-style `DesktopAcrylicBackdrop` system tray flyout, native Windows Toast notifications, power/network lifecycle listeners, and full `en-US` + `zh-CN` localization.
- **Native Linux GNOME 48 GTK 4 / Libadwaita 1.7 Client (`apps/linux-gnome/`)**:
  - Built a standalone Rust GTK 4.14 + Libadwaita 1.7 desktop application (`io.forgecue.Gnome`) linking directly against the public `forgecue` Rust SDK in-process with zero FFI boundary and `#![forbid(unsafe_code)]`.
  - Delivered an adaptive three-pane `AdwOverlaySplitView` + `AdwNavigationSplitView` layout with a hierarchical Accounts tree in the sidebar, an open editorial unboxed notification reader, 15 symbolic provider SVGs, a 3-card visual style picker, native `GNotification` / `GNetworkMonitor` / D-Bus sleep-wake integration, validated desktop/AppStream metadata, and `en` + `zh-CN` localization.
- **Native Linux KDE Plasma 6 Qt 6 / Kirigami 6 / Breeze Client (`apps/linux-kde/`)**:
  - Built a native C++20 + Qt 6.6 + QML + Kirigami 6 + Kirigami Addons + Breeze desktop application (`org.forgecue.kde`) consuming `libforgecue_cabi.so` through `CoreBridge`, reactive `QAbstractListModel`s, and CTest integration tests.
  - Delivered a resizable `SplitView` workspace, a unified `View`-backed detail reader, a Dolphin-style `StatusBar` with zebra-striped compact multi-select notification rows, 15 monochrome Breeze provider SVGs, a Plasma 6 visual `ThemePreviewPicker`, `KStatusNotifierItem` tray + `KNotification` desktop alerts, `Settings.ConfigurationView` + `FormCard` preferences, and `en` + `zh-CN` localization.
- **Multi-Platform Release Pipeline & CI Hardening (`.github/workflows/release.yml`, `security.yml`, `deny.toml`)**:
  - Expanded GitHub Releases to publish native desktop builds for **macOS Universal** (`.dmg` + `.app.zip`, unchanged names for `homebrew-forgecue`), **Windows 11** (`ForgeCue-<ver>-windows-x64.zip` + `ForgeCue-<ver>-windows-arm64.zip`), **Linux GNOME 48** (`forgecue-gnome-<ver>-linux-x86_64.tar.gz`), and **Linux KDE Plasma 6** (`forgecue-kde-<ver>-linux-x86_64.tar.gz`).
  - Expanded standalone CLI release binaries from 4 to **6 targets**, adding **`aarch64-unknown-linux-gnu`** and **`aarch64-pc-windows-msvc`** alongside macOS (`aarch64`, `x86_64`), Linux (`x86_64`), and Windows (`x86_64`).
  - Added dual Cargo dependency inventories (`cargo-metadata-sbom.json` + `cargo-metadata-gnome-sbom.json`), `SHA256SUMS.txt`, GitHub build provenance attestation, optional `HOMEBREW_TAP_TOKEN`-gated Homebrew Tap dispatch, `cargo audit --file apps/linux-gnome/Cargo.lock`, and ARM64 target checks in `deny.toml`.

### Fixed & Hardened

- **Pre-Release Adversarial Audit Fixes (Core, C-ABI, GNOME, KDE, Windows 11)**:
  - Hardened `forgecue-cabi` pointer/UTF-8 validation, panic containment, loopback-only test override boundaries, and subscription teardown draining across concurrent shutdowns.
  - Aligned capability-gated `DoneSemantics` and destructive remote-delete confirmation guardrails across GNOME, KDE, and Windows 11 views to match Rust Core invariants.
  - Hardened Linux KDE relocatable tarball staging with verified `$ORIGIN/../lib` `RUNPATH` and `ldd` resolution against bundled `lib/libforgecue_cabi.so`, validated desktop and AppStream metainfo files for both GNOME and KDE, and verified required native DLL/asset presence in Windows 11 self-contained publish bundles.

## [0.4.2] — 2026-12-25

macOS Dark Mode visual polish, contrast, vibrancy, and surface craft release.

### Fixed

- **macOS Dark Mode Vibrancy, Surfaces & Contrast (`apps/macos/`)**:
  - Removed unconditional `.mask` on `MenuBarNotificationCardRow` metadata that broke AppKit Dark Mode `.secondary` vibrancy (fixing pure-white secondary labels on unselected/read rows and low-contrast vanished metadata on selected rows over light wallpapers).
  - Replaced opaque `#1E1E1E` `quickActionCluster` background with an elevated dark translucent capsule + hairline highlight + shadow; added `tint` support to `CompactHoverIconButton` so Gotify's red delete icon renders cleanly in expanded trays.
  - Hardened Dark Mode `InsetSurfaceCard`, category pills, circular icon buttons, capsule buttons, and inline search bar with rich smoky translucent fills + `0.5pt` specular hairline edges so dark popovers remain legible over both dark and bright wallpapers.
  - Replaced inverted-lighting `tint.opacity(0.86) -> tint` gradients on `SidebarSmartTile`, `CategoryIconBadge`, and `CircularAvatarView` with opaque top-lit `tint.mix(with: .white, ...) -> tint` gradients.
  - Added a dedicated muted read-state style on `CategoryIconBadge`, destructive high-contrast styling on Gotify's hero `Delete` pill, luminance-safe dark hex label swatches with rings, and replaced neon `.yellow` (`1.45:1` contrast) on Hugging Face badges with accessible warm golden-amber (`> 4.2:1`).
  - Aligned `MainInboxView` section header background to `.controlBackgroundColor` without double separators; added explicit `windowBackgroundColor` backing to `AddAccountSheet` and `AccountsSettingsView` (fixing transparent divider artifacts); replaced the hardcoded hero avatar badge stroke in `AccountsSettingsView` with a pure vector `eoFill` cutout mask; improved Dark Mode contrast on `FiltersSettingsPane` count pills, token chips, and warning banners.

## [0.4.1] — 2026-12-25

Repository-wide consistency, safety, and polish release hardening `DoneSemantics` invariants, custom provider metrics, HTTP 304 watermark reconciliation, UniFFI contract `v0.6.0`, CLI parity & hostname redaction, macOS 5-mode popover grouping & unified error surfaces, localization cleanup, and CI/release pipelines.

### Fixed & Hardened

- **Core `DoneSemantics`, Custom Providers & HTTP 304 Watermarks (`forgecue-core`, `forgecue-models`, `forgecue-adapters`)**:
  - Enforced `DoneSemantics` invariants across `mark_as_done`, `unsubscribe`, and `mark_repository(..., as_done: true)`: `DoneSemantics::None` reconciles as `MarkAsRead` (preventing ghost prune/reappear when `fetch_read_notifications = true`), and bulk/unsubscribe paths require `is_safe_for_auto_done()` so Gotify messages (`DeleteRemote`) are never silently deleted remotely.
  - Threaded `provider_descriptors` into `compute_snapshot_metrics`, `count_filtered`, `enrich_with_cache`, `effective_urgency_with_providers`, and `group_by_repository_with_providers` so custom third-party adapters observe identical metrics, urgency, and grouping semantics.
  - Re-applied `local_watermarks` during HTTP 304 (`NotModified`) polls and persisted changed state cleanly; preserved existing `delivery_policy` and `created_at` on re-authentication; added quote-aware free-text search, negated qualifiers (`-repo:"..."`), and provider-aware subject identifier search (`!42`, `CL 1756`).
  - Re-exported `reqwest` HTTP helper types (`Method`, `Response`, `StatusCode`, `header`, `HeaderMap`, `HeaderName`, `HeaderValue`) in `forgecue::adapter_kit`, aligned `SortOrder::as_str()` with Serde, and isolated `--no-default-features` / `--features git-forges` builds and tests cleanly in CI.
- **UniFFI Contract `v0.6.0` & CLI Parity (`forgecue-ffi`, `bindings/swift`, `forgecue-cli`)**:
  - Bumped `ffi_contract_version()` to `0.6.0`; added `FfiAccount.method_slug`, `FfiStateSnapshot.per_account_unread`, `FfiFacetCounts.accounts`, and `FfiEngine::reset_account_delivery_policy`; enforced strict `FfiQueryParams` validation (rejecting invalid filter/grouping/sort strings with `FfiError::InvalidInput` instead of fail-open widening); routed all account/snapshot mappings through dynamic capability resolution.
  - Redacted hostnames in `accounts refresh --json` and `notifications refresh --json`; added `accounts delivery-policy`, `accounts capabilities`, `accounts discover-gh`, `accounts login-github`, and `config account-filters`; mapped `ErrorKind::IpAllowlist` to exit code `3`; honored `--group-by` in `notifications list --json`.
- **Native macOS GUI Safety, Consistency & Localization (`apps/macos/`, `scripts/build-macos.sh`)**:
  - Enforced `doneSemantics` guardrails across rows, detail view, menu bar, commands, and `UNUserNotificationCenter` quick actions (3 distinct notification categories: `ARCHIVE`, `DISMISS`, `READ_ONLY`, plus confirmation alert before Gotify `DeleteRemote`).
  - Added full 5-mode grouping (`Repository`, `Date`, `Account`, `SourceCategory`, `Urgency`) to the Menu Bar Popover; unified partial-failure inline error banners across Main Window, Menu Bar Popover, and Settings → Accounts (preserving `hostname` on re-auth and exposing `"low"` urgency + `"Use Source Default"` reset).
  - Declared `CFBundleLocalizations` (`en`, `zh-Hans`) in `Info.plist`; removed 51 orphaned localization keys and unified English/Chinese terminology (429 clean bilingual keys, 0 missing, 0 unused).
- **CI, Release & Documentation Hygiene**:
  - Added Cargo feature-isolation CI job (`--no-default-features` and `--features git-forges`); stapled `ForgeCue.app` before packaging `.dmg` in `release.yml`; removed unused `CDLA-Permissive-2.0` from `deny.toml`; synced docs, ADRs, issue templates, and parity matrix.

## [0.4.0] — 2026-12-25

Multi-source notification engine expansion (15 built-in adapters + custom SDK adapters), Rust Core & SDK hardening, UniFFI contract `v0.5.0`, and complete macOS 26/27 Apple first-party Liquid Glass GUI redesign.

### Added

- **15 Built-In Notification Source Adapters (`forgecue-adapters`, `forgecue-models`)**:
  - Expanded beyond GitHub, GitLab, Gitea/Forgejo, and Bitbucket Cloud with 11 new adapters across 7 domain categories (`git_forge`, `code_review`, `issue_tracker`, `community`, `observability`, `push_relay`, `feed`): **Bitbucket Data Center**, **Gitee**, **GitCode**, **Hugging Face Hub**, **Gerrit**, **Linear**, **Discourse**, **Sentry** (Cloud & Self-Hosted), **Gotify**, **ntfy** (Cloud & Self-Hosted), and **Atom / RSS Feeds**.
  - Added dynamic `ProviderDescriptor` discovery (`category`, `auth_methods`, `credential_requirement`, `read_state_ownership`, `done_semantics`, `supports_*` capability flags), per-account `AccountDeliveryPolicy` (`include_in_badge`, `notify_os`, `min_notify_urgency`), normalized `Urgency` tiers (`urgent`/`high`/`normal`/`low`), `ContainerKind` semantics (`repository`/`project`/`team`/`forum`/`application`/`topic`/`feed`), and notification `excerpt` summaries.
  - Added safe explicit `remote_resolve` action (e.g., Sentry issue resolution) separated from non-destructive inbox triage (`DoneSemantics`: `ArchiveInbox` vs `LocalDismiss` vs `DeleteRemote`), preventing accidental alert resolution or destructive deletes on open/mark-all.
- **SQLite Schema v4 & Local Watermarks (`forgecue-core`)**:
  - Added `local_watermarks` persistence (migration `v3 → v4`, bounded per account) so sources without server-side read bits (Bitbucket DC, Sentry default Done, Gotify read state, ntfy, Atom/RSS feeds) track read/dismiss state cleanly across syncs while resurfacing items on newer remote updates.
- **Generalized Grouping, Facets & Categories (`forgecue-models`, `forgecue-core`, `forgecue-cli`)**:
  - Added 5 grouping modes (`REPOSITORY`, `DATE`, `ACCOUNT`, `SOURCE_CATEGORY`, `URGENCY`), 7 semantic inbox categories (`all`, `unread`, `reviews`, `mentions`, `alerts`, `tasks`, `feeds`), and per-account badge filtering (`snapshot.badge_count`).
- **Modular & Extensible Rust SDK (`forgecue`)**:
  - Added open `ForgeKind::Custom` / `PlatformKind::Custom` support, dynamic `AdapterRegistry` routing, configurable `HttpClientConfig` (custom timeouts, TLS roots, User-Agent), and modular Cargo feature flags (`--no-default-features`, `all-adapters`, `git-forges`, `trackers`, `push-relays`, `feed`, `os-keyring`, `browser-open`, `github-cli`, `schema`).
- **macOS 26/27 Apple First-Party GUI Redesign (`apps/macos/`)**:
  - **Menu Bar Popover**: Pure native `MenuBarExtra(.window)` Liquid Glass with `16pt` borderless translucent modules, Apple Mail-style category capsule bar (`All`/`Unread`/`Reviews`), unified `28×28pt` circular icon controls, Calendar-style capsule footer with `.scrollEdgeEffectStyle(.soft)`, high-contrast `Urgent`/`High` badges, 3-line excerpts, explicit `Resolve` shield control, and zero hover reflow or button truncation.
  - **Main 3-Column Window**: Apple Reminders/Passwords-inspired `2×3` Smart Tiles (`Inbox`, `Unread`, `Reviews`, `Mentions`, `Alerts`, `Tasks`) + `Feeds` row, source-colored circular `Accounts` badges, generalized `Sources & Projects` container list, Reminders-style bold section headers, and an Apple Passwords-style centered Hero Detail Card with borderless grouped `Summary`, `Information` (semantic container label: `Project`/`Team`/`Forum`/`Repository`), `Labels & Fields`, and `Reactions` cards.
  - **Settings → Accounts**: Replaced nested `NavigationStack` with an Apple Mail/Xcode-style two-pane master-detail split (`+` grouped 15-provider menu / `−` footer strip + right grouped detail form with `Read State` and `Delivery Policy`), eliminating the AppKit back-button toolbar collision.
  - Updated bilingual `Localizable.xcstrings` to 452 English and Simplified Chinese (`zh-Hans`) entries with singular/plural count formatting.

### Changed & Hardened

- **Core Concurrency, Security & Reliability (`forgecue-core`, `forgecue-platform`, `forgecue-adapters`)**:
  - Hardened `sync_single_account` with watch-channel coalescing, cooperative cancellation, Weak `StateStore` subscription teardown, and deterministic watermark reconciliation.
  - Redacted credentials, query strings, and feed/topic tokens in display hostnames and deterministic account IDs (`redact_hostname_for_display`, `redacted_url_identity`); canonicalized Keychain service isolation; added Hugging Face OAuth notification scope probing and Discourse `403` auth mapping.
- **UniFFI Contract `v0.5.0` (`forgecue-ffi`, `bindings/swift/`)**:
  - Isolated OAuth `device_code` secrets inside Rust via opaque `FfiDeviceFlowSession` handles; exposed `FfiProviderDescriptor`, `FfiNotificationGroup`, `urgency`, `excerpt`, `container_kind`, `source_category`, `badge_count`, `delivery_policy`, and `resolve_notifications`.

## [0.3.1] — 2026-12-24

Patch release fixing packaged macOS `.app` localization bundle lookup and Windows CI `#[cfg(unix)]` lints.

### Fixed

- **macOS Packaged App Launch (`apps/macos`)**: Replaced SwiftPM's build-path-bound `Bundle.module` with a crash-proof `L10n.resourceBundle` resolver that loads `ForgeCueMacOS_ForgeCueAppCore.bundle` directly from `Contents/Resources/` (and `swift test` paths), fixing a fatal startup crash when running distributed/Homebrew `.app` bundles outside the build machine. Added bundle presence and link-symbol checks to `scripts/build-macos.sh` and `ci-macos.yml`.
- **Windows CI Clippy (`forgecue-core`)**: Guarded Unix-only `parent.exists()` bindings in `config_service.rs` and `storage/mod.rs` with `#[cfg(unix)]` so `windows-latest` CI passes `-D warnings` cleanly.

## [0.3.0] — 2026-12-24

Repository-wide quality, security, concurrency, modularization, FFI (`0.2.0`), CLI, macOS pure SwiftUI, CI/CD, and Homebrew tap distribution release.

### Security & Reliability

- **Adapters & HTTP Transport (`forgecue-adapters`)**: Added strict URL path-segment validation (`validate_path_segment` / `append_path_segments`) against path traversal across GitHub, GitLab, Gitea/Forgejo, and Bitbucket; bounded JSON response decoding (`read_json_bounded`); rejected cross-origin HTTP redirects; fixed HTTP 500/403 rate-limit classification; aborted GraphQL fatal errors immediately without fallback request storms.
- **Core State, Concurrency & SQLite (`forgecue-core`)**:
  - Migrated SQLite schema to **v3** (composite sort index + `ON DELETE CASCADE` foreign key on `local_account_filters`), set `busy_timeout` prior to `journal_mode = WAL`, restricted corruption recovery strictly to genuine SQLite corruption errors, tightened Unix DB file permissions to `0o600`, and pre-serialized payload JSON outside write locks.
  - Isolated `EngineConfig::ephemeral()` with `ConfigService::in_memory()` and added safe bounded file reads + dangling-symlink guards.
  - Emitted `StateStore` events in-lock to guarantee FIFO revision ordering across concurrent writers; preserved cached notifications across transient sync errors (`commit_account_error`); preserved `credential_generation` and SSO metadata on account metadata refresh; eliminated full-snapshot clones on read queries.
  - Eliminated `Arc` cycles via `Weak<CoreEngine>` scheduler tasks + `Drop` teardown; added RAII `ScopedCancel` & `ActiveSyncGuard`, `JoinSet` task ownership, and `pending_force_refresh` coalescing.
- **FFI (`forgecue-ffi`, contract `0.2.0`)**: Enforced `#![deny(clippy::panic)]`, added `FfiEngine::drop` shutdown, fixed watch-channel spin on close, offloaded foreign Swift observer callbacks onto `spawn_blocking`, added structured `FfiQueryParams` (`reasons`, `repository`, `category`), `FfiFacetCounts`, `FfiRepositoryGroup`, and epoch-millisecond timestamps (`updated_at_epoch_ms`).

### Changed & Modularized

- **Workspace & Linting**: Trimmed 16 unused workspace dependencies, banned `openssl-sys`/`native-tls` in `deny.toml`, bumped `base64` to `0.23`, enforced `clippy::cognitive_complexity <= 25` (`clippy.toml`) and `#![warn(missing_docs)]` on `forgecue`, and split monolithic Rust modules into cohesive submodules across `forgecue-models`, `forgecue-adapters`, `forgecue-core`, `forgecue-ffi`, and `forgecue-cli`.
- **CLI (`forgecue-cli`)**: Modularized into `cli`, `output`, and `commands/*`; added structured JSON errors on `stderr`, no-echo TTY token prompts, Ctrl-C cancellation, `--all`/`--account` conflict guards, repository-grouped listing, and bare-help exit without creating a local database.
- **Native macOS App (`apps/macos/`)**:
  - Split monolithic `SystemIntegrations.swift`, `AppStore.swift`, and `SettingsWindowView.swift` into cohesive focused modules (`Platform/*`, `State/AppStore+*.swift`, `Views/Settings/*`, `Views/Components/SharedInboxComponents.swift`).
  - Pushed all category, reason, repository, and search filtering into Rust Core via `FfiQueryParams`; cached O(1) indexes and grouped sections in `AppStore` (eliminating FFI calls during `MenuBarInboxView.body` rendering); adopted FIFO `AsyncStream` event consumption and bounded `NSCache` avatar caching.
  - Fixed P0/P1 issues: `automaticUpdates` Picker tags (`default`/`enabled`/`disabled`), debounced volume Slider commits, user-facing localized errors (`L10n.presentError`) replacing raw `FfiError` dumps, RAII `GlobalHotKeyManager` unregister in `deinit`, `willPresent` & `async didReceive` notification delegate handling, `⇧⌘R` shortcut alignment, `@FocusedValue` `⌘F` search routing, `MainInboxView` error/loading/toast states, WCAG / Increase Contrast colors, and Device Flow cancellation handling.
- **Build Scripts, CI/CD & Notices**: Removed hardcoded Xcode path in `scripts/*.sh`, derived version dynamically from `Cargo.toml`, bundled `LICENSE` and `THIRD_PARTY_NOTICES.md` into `ForgeCue.app/Contents/Resources/`, removed deprecated `codesign --deep`, hardened GitHub Actions workflows (`timeout-minutes`, MSRV `1.89.0`, proper `.p12`/`.p8` notarization & stapling, truthful release notes), removed broken `swift` Dependabot entry, fixed relative issue template links, and added MPL-2.0 source URLs to `THIRD_PARTY_NOTICES.md`.

## [0.2.0] — 2026-12-24

Complete from-scratch Apple Human Interface Guidelines (HIG) redesign of the native macOS client in pure SwiftUI and pure-vector Apple Icon Composer Liquid Glass App Icon.

### Added

- **Three Dedicated Pure SwiftUI macOS Surfaces (`apps/macos/`)**
  - **Menu Bar Floating Inbox (`MenuBarExtra(..., style: .window)` + `MenuBarInboxView`)**: Resident menu bar status item opening a genuine translucent Liquid Glass window with capsule search (`⌘F`), segmented scope picker (`All` · `Unread` · `Reviews`), macOS 26+ `scrollEdgeEffectStyle(.soft, for: .top)`, inline expandable detail trays (no nested popovers), trackpad swipe actions, and contextual menus.
  - **Main Inbox Window (`Window(id: "inbox")` + `MainInboxView`)**: Resizable, full-screen-ready 3-column `NavigationSplitView` (Smart Views / Accounts / Repositories sidebar + Notification list with Category Capsule Bar + Detail Reader pane) with unified macOS `.toolbar` and trailing `.searchable(placement: .toolbar)`.
  - **Native Settings Window (`Settings` scene + `SettingsWindowView`)**: Authentic macOS tabbed `Settings` scene (`General`, `Notifications`, `Filters`, `Accounts`, `Advanced`) with macOS 26+ Liquid Glass active tab pill, dimmed minimize/maximize controls, `.formStyle(.grouped)` layouts, Apple Internet Accounts-style account management (`AccountsSettingsView`), and modal `AddAccountSheet`.
- **Complete Native macOS Main Menu Bar (`ForgeCueCommands`)**: Standard Apple HIG menu hierarchy (`ForgeCue`, `File`, `Edit`, `View`, `Notification`, `Window`, `Help`) with standard Command shortcuts and automatic `.accessory` ↔ `.regular` activation policy transitions.
- **Pure-Vector Apple Icon Composer App Icon (`apps/macos/Assets/AppIcon.icon`)**: 4 pure geometric vector SVG layers (including a watertight single-contour 3-ring Git branch path) compiled via `xcrun actool` into multi-rendition `Assets.car` (`Default`, `Dark`, `ClearLight`, `ClearDark`, `TintedDark`) + `AppIcon.icns`, with macOS 15 fallback `Assets.xcassets`.
- **Expanded Bilingual Localization**: 313 complete English and Simplified Chinese (`zh-Hans`) entries in `Localizable.xcstrings` with static key audit coverage.

### Changed

- **Apple HIG Compliance Overhaul**:
  - Removed custom Electron-style vertical icon rail, hover-only hidden row actions, nested popovers, sub-10 pt fonts, single-letter non-modifier hotkeys, and redundant app-level appearance/contrast overrides in favor of macOS system settings and system-driven Liquid Glass.
  - Formatted global shortcut copy with standard macOS modifier symbol order (`⇧⌘G`).
  - Added `dickwu/apple-design-skill` manifest tracking via `skills-lock.json` (skill bodies excluded from Git).

## [0.1.0] — 2026-12-24

Initial public release of **ForgeCue** (`Shared Core, Native Frontends`) with full Gitify v8.4.0 feature parity, cross-platform Rust Core verified on macOS/Linux/Windows CI, standalone CLI, Universal Swift UniFFI bindings, and ad-hoc signed native macOS 15+/26+ Liquid Glass menu bar client.

### Added

- **Cross-Platform Rust Core (`forgecue-models`, `forgecue-platform`, `forgecue-adapters`, `forgecue-core`)**
  - Unified notification domain model preserving forge-specific metadata across 4 forges, 8 platform variants, 14 subject types, and 16 notification reasons.
  - Complete Gitify v8.4.0 filter and query engine: all 8 portable filter dimensions (`org:`, `repo:`, `title:`, `author:`, `commenter:` include/exclude tokens, user/bot types, subject types, reasons, states, issue statuses, review request types), free-text search, repository/date grouping, deterministic tie-break sorting, facet counts, and order stabilization.
  - Four Forge adapters with `wiremock` contract tests:
    - GitHub Cloud, GitHub Enterprise Cloud Data Residency (`*.ghe.com`), and GitHub Enterprise Server (semver capability gating, GraphQL merged enrichment with adaptive 50→25 batch splitting, all 12 subject handlers, PAT/OAuth Device Flow/Custom OAuth App/native `gh` CLI integration, SSO detection).
    - GitLab Cloud & Self-Managed (To-Dos API, token scopes, uniform HTTP error mapping).
    - Gitea, Forgejo & Codeberg (flexible origin parser, Forgejo detection, direct `html_url`/`state` extraction, `Release` type mapping, bounded pagination).
    - Bitbucket Cloud (Atlassian GraphQL API, cursor pagination, native batch `MarkAsRead`, SSRF same-origin guards).
  - Hardened HTTP client (`reqwest` + `rustls-platform-verifier`) with cross-origin redirect auth stripping, `Retry-After` / `X-Poll-Interval` respect, and conditional `ETag` / `If-Modified-Since` (HTTP 304) caching.
  - SQLite WAL local persistence (`rusqlite` bundled) with versioned schema migrations (`v1 → v2`), foreign-key cascade deletes, persistent enrichment cache, and `PRAGMA quick_check` corruption backup/recovery.
  - Versioned portable JSON configuration with strict JSON Schema validation (`schemars` + `jsonschema`), atomic `0600` writes, read-only & newer-schema protection, 3-level reset, and safe non-sensitive Gitify config import.
  - Fail-closed native OS credential vaults (macOS Keychain, Windows Credential Manager, Linux pure-Rust `zbus` Secret Service) and caller-supplied ephemeral stores for headless environments.
  - Authoritative `StateStore` with monotonic state revisions, race-free `subscribe_with_snapshot`, bounded event streams (`ResyncRequired` on lag), credential generation epochs, and mutation epochs.
- **Public Rust SDK (`forgecue`) & Standalone CLI (`forgecue-cli`)**
  - High-level `Engine`, `EngineBuilder`, `AccountsApi`, `NotificationsApi`, `ConfigApi`, `EventsApi`, and `CapabilitiesApi` with clean Rustdoc, doc-tests, and runnable examples.
  - Standalone `forgecue` CLI depending strictly on the public SDK with JSON/human output, non-interactive mode, shell completions, `--config-schema`, `--config-check`, and `config import-gitify`.
- **Rust ↔ Swift FFI (`forgecue-ffi`, `bindings/swift`)**
  - Thin UniFFI 0.33 bindings with async/await, event callback bridge, cancellation tokens, structured error mapping, deterministic binding generation, and Universal (`arm64` + `x86_64`) `ForgeCueFFI.xcframework` packaging.
- **Native macOS Menu Bar Client (`apps/macos/`)**
  - Swift 6 + SwiftUI + AppKit (`NSStatusItem` + floating `NSPanel`) menu bar application (macOS 15+ baseline, native macOS 26+ Liquid Glass via `@available(macOS 26.0, *)`).
  - Full inbox, sticky repository headers, search, all 8 filter dimensions, metric pills, account & scope management, multi-forge sign-in, native Settings, `UserNotifications`, `SMAppService` Launch at Login, Carbon global hotkeys, `NWPathMonitor`, sleep/wake recovery, accessibility support, and `en` / `zh-Hans` localization (`Localizable.xcstrings`).
  - Original geometric anvil/beacon branding (`assets/logo.svg`, `assets/ForgeCue.icns`).
- **Benchmarks, Documentation & Open-Source Infrastructure**
  - Criterion microbenchmarks (`benchmarks/`) and real runtime/bundle measurement report (`docs/BENCHMARKS.md`).
  - Complete architecture documentation, 10 ADRs (`docs/adr/`), upstream Gitify v8.4.0 parity matrix (`docs/FEATURE_PARITY.md`), community health files, GitHub issue/PR templates, Dependabot config, and GitHub Actions CI/CD workflows.
