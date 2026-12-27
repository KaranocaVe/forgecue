# Changelog

All notable changes to **ForgeCue** are documented in this file.

The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html). While in `0.x`, breaking changes to the Rust SDK or FFI/C ABI contracts are documented explicitly before `1.0.0`.

## [0.6.4](https://github.com/KaranocaVe/forgecue/compare/v0.6.3...v0.6.4) (2026-12-27)


### Features

* **adapters:** implement hardened HTTP transport and GitHub, GitLab, Gitea, Bitbucket adapters with contract tests ([c48aca9](https://github.com/KaranocaVe/forgecue/commit/c48aca9fb1b041f69b985542658e926dc630e61f))
* **adapters:** integrate 11 Batch 1 & Batch 2 notification source adapters ([a454bf8](https://github.com/KaranocaVe/forgecue/commit/a454bf8a38b439649016e33834d6bf25878882c5))
* **cabi:** add panic-free C99 ABI crate for Windows and KDE frontends ([b05a80f](https://github.com/KaranocaVe/forgecue/commit/b05a80f544d8fbb713dcd3c6e44249f826158ad5))
* **cabi:** allow ephemeral loopback-only githubApiBaseOverride for real-engine QA ([7678de0](https://github.com/KaranocaVe/forgecue/commit/7678de0f553e6a88ef3ccda466cfa7967e8aad7e))
* **core:** add provider descriptors, local watermarks, and 15-source domain model ([9dd0f97](https://github.com/KaranocaVe/forgecue/commit/9dd0f97364e64f3cc07e888640331dd01a09edd5))
* **core:** expand language metadata and locale resolution to 12 languages ([96bd282](https://github.com/KaranocaVe/forgecue/commit/96bd2821293d961e0b08562285b03879c6e7a636))
* **core:** implement CoreEngine sync, enrichment cache, scheduler, actions, and concurrency tests ([621c95e](https://github.com/KaranocaVe/forgecue/commit/621c95eb1c3fe74edec0d5e33e4a2f471f4cb425))
* **core:** implement domain models, platform abstractions, SQLite storage, config service, and event state store ([8454f8b](https://github.com/KaranocaVe/forgecue/commit/8454f8b2b224d55b6036ffa5e493b82f42a3ccda))
* **ffi,cli:** bump FFI contract to v0.6.0, enforce strict query validation, and complete CLI redaction & parity ([cdf2d9f](https://github.com/KaranocaVe/forgecue/commit/cdf2d9f41cc46a86c80b7ad98e2a7f430ce9b7ab))
* **ffi:** implement production UniFFI SDK bindings, fix pure-Rust Linux keyring, and pass cross-platform Core gate ([943f165](https://github.com/KaranocaVe/forgecue/commit/943f16542d0b5f5ee691f1459ed3b848287f6284))
* **gnome:** migrate to 12-language native GNU gettext PO/MO catalogs ([a2d94ba](https://github.com/KaranocaVe/forgecue/commit/a2d94ba8ff5ee93b61477614e4a58999c3142225))
* **kde:** migrate to 12-language native KF6::I18n PO/MO catalogs ([79d866a](https://github.com/KaranocaVe/forgecue/commit/79d866a118816bd2d81d2c4d2f2cf332d2410bd3))
* **linux-gnome:** add native GTK 4 and Libadwaita frontend ([4b0f80d](https://github.com/KaranocaVe/forgecue/commit/4b0f80d966678dc26b7fab3b0ce2cbfe8430941b))
* **linux-kde:** add native Qt 6 and Kirigami 6 Plasma frontend ([1875ff5](https://github.com/KaranocaVe/forgecue/commit/1875ff5af93d965906a0fc47a3cb8815a8ae29d7))
* **linux:** integrate Velopack auto-updater for GNOME and KDE AppImage builds ([44f2227](https://github.com/KaranocaVe/forgecue/commit/44f222769a323fcd1152326898222d6f3d7698e5))
* **macos,assets:** redesign AppIcon with Apple Icon Composer layered Liquid Glass bundle and actool pipeline ([c73d3e5](https://github.com/KaranocaVe/forgecue/commit/c73d3e5d0ab0de6f6e2458a7968f0ea1cd190aa6))
* **macos,assets:** redesign AppIcon with pure-vector Apple Icon Composer layers ([a49a1e2](https://github.com/KaranocaVe/forgecue/commit/a49a1e27aad5ecb3a787045c9304244a46014995))
* **macos,assets:** replace clipart icon with sculpted Forged Signal Ribbon + amber Cue prism AppIcon.icon ([6f32e6b](https://github.com/KaranocaVe/forgecue/commit/6f32e6beb7089242c49fa0d73435a9c337780cd1))
* **macos,docs:** complete remaining filter/settings parity controls, universal XCFramework script, and feature parity matrix ([5d97a76](https://github.com/KaranocaVe/forgecue/commit/5d97a76665f1020327d189d551f95c32b22c15de))
* **macos,ffi:** expose 15 provider descriptors and local-watermark UI across Swift bindings and macOS app ([f724f02](https://github.com/KaranocaVe/forgecue/commit/f724f02f905dcebbb4fa51b2617aacc49a6fa0c3))
* **macos:** add 12-language native Xcode String Catalog localization ([ae135da](https://github.com/KaranocaVe/forgecue/commit/ae135daf1653c0c4854107202842eee363f68929))
* **macos:** adopt native Liquid Glass controls and polish visual craft ([94e3e17](https://github.com/KaranocaVe/forgecue/commit/94e3e17e4e76e13a9c943af3156c92c5e9c62349))
* **macos:** clean-slate UI redesign with luminous inset cards, semantic badges, and Apple Mail polish ([beb54ef](https://github.com/KaranocaVe/forgecue/commit/beb54eff3bc010f1835e8b2e1bcb0636b84a2e1f))
* **macos:** implement native SwiftUI/AppKit menu bar app with Liquid Glass, system integrations, and en/zh-Hans localization ([4218287](https://github.com/KaranocaVe/forgecue/commit/4218287e15b5b612210eca5d2f9a533f083e501f))
* **macos:** integrate Sparkle 2.11.1 auto-updater and DMG-only appcast pipeline ([2de20b2](https://github.com/KaranocaVe/forgecue/commit/2de20b2ddd766653d8f33f5b04bce4f65781f598))
* **macos:** rebuild native GUI in pure SwiftUI targeting macOS 26/27 Liquid Glass ([a0169cf](https://github.com/KaranocaVe/forgecue/commit/a0169cf85d6b8f48462e4f7fcdbb45f0c65fcbec))
* **macos:** redesign menu bar and main window in macOS 26/27 first-party Apple style ([3528358](https://github.com/KaranocaVe/forgecue/commit/3528358c3a42776d249c2e6d4c6350a3ff25c34f))
* **macos:** redesign native macOS GUI from scratch strictly following Apple HIG ([2525d49](https://github.com/KaranocaVe/forgecue/commit/2525d49eacf05efd0cbbe0721ee8acc372ac22c6))
* native Windows 11, Linux GNOME 48 & KDE Plasma 6 frontends, C99 ABI & v0.5.0 release ([fdcadbe](https://github.com/KaranocaVe/forgecue/commit/fdcadbea9d0b5c3209b8123726254df9ad8c31d4))
* **packaging:** add Linux Nix, DEB, RPM, AUR, Flathub, AppImage, and signed APT/RPM repos ([86bdcbb](https://github.com/KaranocaVe/forgecue/commit/86bdcbb751cd1d294d0b2e435adced269b555c20))
* **release:** v0.6.0 built-in updaters (Sparkle 2 / Velopack) and multi-channel distribution ([41780ef](https://github.com/KaranocaVe/forgecue/commit/41780ef877b52da9a30fe4cb2d7af33480291035))
* **sdk,cli,ffi,macos:** expose generalized grouping, urgency, delivery policy, and safe remote resolve ([ad31cf3](https://github.com/KaranocaVe/forgecue/commit/ad31cf3e8170b7d94fa68f140816a436976ab499))
* **sdk,cli:** implement public forgecue SDK, runnable examples, Rustdoc, and standalone CLI ([8ff32c3](https://github.com/KaranocaVe/forgecue/commit/8ff32c32f7574faa1262508dc117971f8f1e4c4b))
* **sdk,ffi,cli:** polish public SDK surface, isolate FFI device_code (v0.5.0), and sync docs ([6cb617e](https://github.com/KaranocaVe/forgecue/commit/6cb617ed92ce1c7d80e412c3c7016bad67731b10))
* **sdk:** harden models, platform, and adapters for custom sources, features, and HTTP config ([7682433](https://github.com/KaranocaVe/forgecue/commit/76824337cfbca1d9d5c8ff2499a8a8c847b063ab))
* **windows:** add native WinUI 3 Fluent 2 frontend and ARM64/x64 CI ([21585de](https://github.com/KaranocaVe/forgecue/commit/21585de632a625028a7435ef7fa280e2ec52783f))
* **windows:** integrate Velopack auto-updater and WinGet, Scoop, and Chocolatey packaging ([3adddfa](https://github.com/KaranocaVe/forgecue/commit/3adddfac7476d89fe6b25e7527380e2fa9a83303))
* **windows:** migrate to 12-language native WinUI 3 MRT Core Resources.resw ([df2b812](https://github.com/KaranocaVe/forgecue/commit/df2b8127bdc1359c5bbf0d3f6408893b3e2dfd0d))


### Bug Fixes

* **adapters,docs:** probe HF OAuth notification scope, map Discourse 403 auth, add live tests, and update docs ([c3f1a5a](https://github.com/KaranocaVe/forgecue/commit/c3f1a5a764e7cf66cfd3f79919e674b529cce244))
* **ci:** add .ps1 extension to Windows pwsh just recipes and SHA256-verified actionlint ([f95a49a](https://github.com/KaranocaVe/forgecue/commit/f95a49abb82d8207bf76e3526226e6a6e1582ae0))
* **ci:** disambiguate WinUI DispatcherQueueTimer and elide GNOME i18n lifetimes ([c4897f2](https://github.com/KaranocaVe/forgecue/commit/c4897f223dd924b3c7480920d865c7dabb675b6c))
* **ci:** fix GNOME Result&lt;Account&gt; match, KDE I18nHelper header include & WinUI RECT init ([7f90423](https://github.com/KaranocaVe/forgecue/commit/7f90423aae3ced12ea2d15af81c02051ca13f579))
* **ci:** fix Windows just default paths and online Cargo.lock sync in Release Please ([c19cabe](https://github.com/KaranocaVe/forgecue/commit/c19cabe303cf019e64e8939f8e9eb795a3584309))
* **ci:** format cabi test, link pkgs.sqlite in Nix flake, and handle winget validate warning exit code ([0b61ab9](https://github.com/KaranocaVe/forgecue/commit/0b61ab90429f750b0f22d4137aefc1d13bc23348))
* **ci:** resolve Debian 13 KF6 names, KDE -fexceptions, Nix aws-lc, Windows vpk, and Flathub IDs ([d3de811](https://github.com/KaranocaVe/forgecue/commit/d3de811b32e7e273bff4b7c6cfabdc7936f2179a))
* **ci:** satisfy Windows clippy needless_bool, fix macOS Bash 3.2 empty arrays, and prune unused deps ([af40f7d](https://github.com/KaranocaVe/forgecue/commit/af40f7d94522191a1871ebdb7b0c091018a0859f))
* **core,adapters,ffi:** fix live GitHub polling stall, 304 recovery, enrichment URLs/bots, cancellation, and FFI slugs ([d52028b](https://github.com/KaranocaVe/forgecue/commit/d52028b87527a44a12c990fdb692a02373152593))
* **core,cabi,adapters,cli:** resolve C-ABI UAF/callback leaks, core watermark cancel & adapter edge cases ([9f9a446](https://github.com/KaranocaVe/forgecue/commit/9f9a446d1ad7715cf4a312931e60262dc5ff3cb1))
* **core,sdk,adapters:** harden DoneSemantics invariants, custom metrics, 304 watermarks, and feature isolation ([0d10cf3](https://github.com/KaranocaVe/forgecue/commit/0d10cf322e06fb91a8645e16dbef55d2173ada3f))
* **core:** avoid Windows Velopack data collision and tolerate missing OS CA store ([dddc7dd](https://github.com/KaranocaVe/forgecue/commit/dddc7dd70ca2b7f74df60147df7f615aef1b1170))
* **core:** fix scheduler wake stall, spurious config syncs, 304 settling, and category counts ([e6b9a13](https://github.com/KaranocaVe/forgecue/commit/e6b9a1369e653a7acd226f1e0c0181899530c0fb))
* **core:** guard unix-only parent directory existence checks on Windows ([8496022](https://github.com/KaranocaVe/forgecue/commit/849602277b189e382fb134f3ca7bdba26ed3eac0))
* **core:** harden watermarks, cancellation, coalesced sync, lifecycle, and dynamic adapter routing ([a3163ae](https://github.com/KaranocaVe/forgecue/commit/a3163ae0817dba740ea6f9abb1b02145b7376f87))
* **github,macos,docs:** strip unused GraphQL batch vars, guard macOS 26 Liquid Glass SDK, add Gitify benchmark, and finalize repo metadata ([1b25a3f](https://github.com/KaranocaVe/forgecue/commit/1b25a3f59cd351b073994ee4f30d458475edff8d))
* **gnome:** fix narrow preferences overflow, sync widget churn, l10n precedence, and device flow UX ([370d764](https://github.com/KaranocaVe/forgecue/commit/370d764c781f447f96f9ed3bf89dd5ecaa78d1cd))
* **kde:** eliminate QQuickMenu crash, fix live theme switch, Kirigami i18n, and narrow layout ([361790e](https://github.com/KaranocaVe/forgecue/commit/361790e200ef36cee02655e2358be96a1458f71b))
* **linux-gnome:** explicitly enforce 0700 mode on runtime icon tempdir ([7f39953](https://github.com/KaranocaVe/forgecue/commit/7f39953dd2a6b2be2d041f80bfc1cbe5520c5048))
* **linux-gnome:** resolve 24 visual defects across dialogs, contrast, alignment, zh-Hans & expanded QA ([91511e5](https://github.com/KaranocaVe/forgecue/commit/91511e55f4682d570ee81104c546e0159f1407ef))
* **linux-gnome:** resolve RefCell panics, Pango escaping, stale selection & preferences bugs ([c2a56d7](https://github.com/KaranocaVe/forgecue/commit/c2a56d749df6a6cd38562d7418ae501796791b31))
* **linux-kde:** resolve 26 visual defects across avatars, insets, contrast, settings, zh-Hans & expanded QA ([13616fa](https://github.com/KaranocaVe/forgecue/commit/13616fa00228ce9323391955cd5d9095ed646fec))
* **linux-kde:** resolve HTML injection, shutdown/device-flow races, tray & relocatable packaging ([290f548](https://github.com/KaranocaVe/forgecue/commit/290f54868f0a21c448591954dd6ad4209c7df395))
* **macos:** add raw Localizable.xcstrings fallback in L10n for SwiftPM 6.0 compatibility ([3a56853](https://github.com/KaranocaVe/forgecue/commit/3a568533c517f10a7d88c6ccb68595382f8c0037))
* **macos:** build arm64 and x86_64 separately and lipo-merge for Xcode 16 universal CI ([d47b605](https://github.com/KaranocaVe/forgecue/commit/d47b605b141ae81720fbc4ab6d8890b680b50e53))
* **macos:** eliminate jarring color blocks, popover footer bleed-through, and layout misalignments ([2f55b0d](https://github.com/KaranocaVe/forgecue/commit/2f55b0dd904623982bc56c976ec67cb8d4fa4110))
* **macos:** eliminate popover hover reflow and refine HIG motion & controls ([297f16a](https://github.com/KaranocaVe/forgecue/commit/297f16acf907a198657d018dc11631b18b549dbc))
* **macos:** enforce Apple HIG Liquid Glass restraint, native controls, and visual polish ([62c06bd](https://github.com/KaranocaVe/forgecue/commit/62c06bd497a8a32f4a194af3db3ef8c3cdddbb4d))
* **macos:** enforce doneSemantics safety, 5-mode popover grouping, unified error surfaces, and clean localization ([d49a0c0](https://github.com/KaranocaVe/forgecue/commit/d49a0c0945d9945ec6cd145f9d958dcc43298a6e))
* **macos:** fix macOS 27 Liquid Glass chrome, layout, contrast, and NSTableView reentrancy ([10f5ee4](https://github.com/KaranocaVe/forgecue/commit/10f5ee47d8d53a6714416b4ac155cd8af1eb361f))
* **macos:** fix quit deadlock, double browser open, unread menu bar badge, sheet targeting, and L10n parity ([329e2a6](https://github.com/KaranocaVe/forgecue/commit/329e2a66feed1879467ea122911f153e90296709))
* **macos:** fix Settings Accounts toolbar bleed, unfocused contrast, and sheet/config edge cases ([f35f0b2](https://github.com/KaranocaVe/forgecue/commit/f35f0b2608e910cda9cdc229dc974aea988f2fcf))
* **macos:** overhaul Dark Mode contrast, vibrancy, surfaces, and icon gradients ([e1f0a08](https://github.com/KaranocaVe/forgecue/commit/e1f0a0850d520ea11e053587bff5373cbc8e1d09))
* **macos:** overhaul UserNotifications delivery, permission UX, window activation, and controls ([e10aba0](https://github.com/KaranocaVe/forgecue/commit/e10aba05a9df32d0cd59b2c32e41787c69826fa6))
* **macos:** remove duplicate Re-authenticate CTA in AccountsSettingsView ([327d221](https://github.com/KaranocaVe/forgecue/commit/327d22136a2c9837ea6015016a661ed26df3da03))
* **macos:** replace Settings Accounts NavigationStack with native master-detail split ([f23f251](https://github.com/KaranocaVe/forgecue/commit/f23f251731a1a3003f5cfcb4db9ab57b1baeb85b))
* **macos:** resolve 28 visual defects across Liquid Glass surfaces, sheets, settings & detail ([48aaec4](https://github.com/KaranocaVe/forgecue/commit/48aaec4002ed9afed4dd4c7e904edd4bb99a8339))
* **macos:** resolve localization bundle from Contents/Resources without SwiftPM Bundle.module ([b80bc9b](https://github.com/KaranocaVe/forgecue/commit/b80bc9b91f40c37086fcdcc5287a7a9a6a553186))
* **macos:** unify and clarify SF Symbols across actions, subjects, and sidebar ([7c46de2](https://github.com/KaranocaVe/forgecue/commit/7c46de2295727ee8d3868c9d71e2ffaff70fc9f9))
* **multiplatform:** fix Windows duplicate tab, hotkey normalization, toast withdrawal, GNOME/KDE lifecycle ([5e7de33](https://github.com/KaranocaVe/forgecue/commit/5e7de335f47dc35c510145258467bc333fcb92da))
* **nix:** provide SSL_CERT_FILE for sandbox checkPhase and deflake macOS sheet delay test ([1aac085](https://github.com/KaranocaVe/forgecue/commit/1aac0855b5f0a4edd619efaf7f42b5c65b81a75f))
* overhaul system notifications and runtime bugs across all platforms (v0.5.2) ([313a994](https://github.com/KaranocaVe/forgecue/commit/313a994619a84bff3ac326b92f0bb5ca2235f56f))
* **packaging:** bundle Qt SVG plugins and Breeze palettes in KDE deb and AppImage ([a6d6fc6](https://github.com/KaranocaVe/forgecue/commit/a6d6fc60ec1d72203fd6abf3f5d5e974438c4ca8))
* **packaging:** fix KDE deb/shutdown crash, AppImage libs, and Windows static-CRT CLI ([3f3538f](https://github.com/KaranocaVe/forgecue/commit/3f3538f17f93f0a1525dcd192c5effe118307f39))
* **packaging:** fix Windows Program.cs discard, KDE RPM spec %dir, and Nix sandbox HOME/cache ([c665477](https://github.com/KaranocaVe/forgecue/commit/c665477e67244b13ce486105402006a57215471e))
* **packaging:** support RPM 6.0 rpmsign macro, WinGet 1.12.0 schema, Nix --no-eval-cache, and cabi test timeout ([62772aa](https://github.com/KaranocaVe/forgecue/commit/62772aa0c0b27c85d039640f5cb862f4a0244b06))
* **pages:** isolate GPG passphrase umask 077 and add dispatchable publish-pages workflow ([6027b3c](https://github.com/KaranocaVe/forgecue/commit/6027b3c879b688df7fcaef065fd0fb75866ba0ea))
* **platform:** satisfy Windows clippy single_match_else in resolve_local_dirs ([79a7aac](https://github.com/KaranocaVe/forgecue/commit/79a7aac89820da5c1d6f85332c97d89b115b83bf))
* **release:** avoid SIGPIPE under pipefail when verifying binaries ([b248926](https://github.com/KaranocaVe/forgecue/commit/b248926d1627e9667951322e3fe1eeb8dc22c027))
* **release:** install xauth alongside xvfb in Debian 13 KDE release job ([fe441ae](https://github.com/KaranocaVe/forgecue/commit/fe441aea027c1447c23efd0c0416ce3b77708563))
* **release:** sync README download URLs safely and support draft-release checkout ([51f089f](https://github.com/KaranocaVe/forgecue/commit/51f089f28208d08d9cfa0d767421025d6a7e84c9))
* **ui:** resolve Round-2 visual regressions across GNOME, KDE, macOS & Windows QA ([3d11028](https://github.com/KaranocaVe/forgecue/commit/3d11028f8fdec375d460d42aa103c08cee5d8295))
* **windows:** disambiguate System.Buffer.BlockCopy in ScreenshotCaptureService ([2c43065](https://github.com/KaranocaVe/forgecue/commit/2c43065af28ee095e1e5893780c3745664eded44))
* **windows:** fix compact-nav reading pane clipping, SelectorBar sync, narrow title search & zh-CN auth labels ([b62525d](https://github.com/KaranocaVe/forgecue/commit/b62525d4fc54f8dd907a11890865eadd70340080))
* **windows:** fix Mica card restore, dark scrim, tray clipping, HiDPI titlebar, and Dark Dimmed theme ([eb0e235](https://github.com/KaranocaVe/forgecue/commit/eb0e235676972a838ea26bd9db8327619754a47c))
* **windows:** fix runtime EN/zh-CN override, nav sync, tray i18n, and dialog density ([77abc03](https://github.com/KaranocaVe/forgecue/commit/77abc03b6079b360321090e9b0fa14fe4afb59c0))
* **windows:** fix theme propagation, Fluent glyphs, localization, and visual QA capture ([ac2f2a8](https://github.com/KaranocaVe/forgecue/commit/ac2f2a860d01490cd258aef9c9f9145d8f7e7efd))
* **windows:** polish live screenshot capture, settings localization, CI bar & wizard ([ee118a1](https://github.com/KaranocaVe/forgecue/commit/ee118a144dab784d341f1c4da4959d0d058ff3b7))
* **windows:** resolve 25 visual defects across inbox, flyout, settings, narrow mode & expanded QA ([812dcf1](https://github.com/KaranocaVe/forgecue/commit/812dcf10267883b22ad1f9e122b7615f91c06155))
* **windows:** resolve tray double-fire, DPI crash, UAF leases, single-instance & i18n parity ([ef206e3](https://github.com/KaranocaVe/forgecue/commit/ef206e3acd2f4c64e7ccb622f1b3b70af525fb2c))
* **windows:** send X-AUSERNAME and X-AUSERID headers in Bitbucket DC mock ([09bd8fc](https://github.com/KaranocaVe/forgecue/commit/09bd8fc98297ba526efeecd8f35efb0d709d6393))
* **windows:** unignore ForgeCue.App and include WinUI 3 frontend sources ([e699d65](https://github.com/KaranocaVe/forgecue/commit/e699d651bc1c9405cd36e1d47a8a3227d98cecd4))
* **windows:** use IDictionary for AppNotificationActivatedEventArgs.Arguments ([767e15b](https://github.com/KaranocaVe/forgecue/commit/767e15b95c599857fd7f5f37a8f1aa7e66249f84))
* **windows:** verify ForgeCue.pri and all 12 compiled MRT languages in CI ([21c2354](https://github.com/KaranocaVe/forgecue/commit/21c2354f0bce45c2ee26ed71216b0e46138c5edc))


### Performance Improvements

* **core,macos:** enable LTO/strip, add Criterion benchmarks, app icon, real screenshots, universal binary verification, and BENCHMARKS.md ([487a660](https://github.com/KaranocaVe/forgecue/commit/487a660cf51ef58a1cae5cd78e2b0e0bfcbd9424))


### Code Refactoring

* **core,adapters:** calibrate multi-source semantic layer and aggregation engine ([0556361](https://github.com/KaranocaVe/forgecue/commit/05563617af2ca20639165d1fda70ef78331a3a95))
* **core:** split sync scheduler wait steps to satisfy cognitive complexity lint ([0809b71](https://github.com/KaranocaVe/forgecue/commit/0809b71ad27307e3065f33d3dab1736b91fc1b85))
* **linux-gnome:** elevate UI to GNOME 48 Circle craft with open editorial reader & visual style picker ([bf50da9](https://github.com/KaranocaVe/forgecue/commit/bf50da971c499ceaac9c21905d1dbf6e36aeff78))
* **linux-gnome:** redesign UI to authentic GNOME 48 / Libadwaita 1.7 craft ([cd1008d](https://github.com/KaranocaVe/forgecue/commit/cd1008d3ac13ded147a202519abef64099b4106a))
* **linux-kde:** elevate UI to KDE Plasma 6 Gear craft with SplitView, unified View reader & 15 provider SVGs ([913fa28](https://github.com/KaranocaVe/forgecue/commit/913fa282276aa040cf4d39c1e73e8966bdd12462))
* **linux-kde:** redesign UI to authentic KDE Plasma 6 / Kirigami 6 craft ([19f6573](https://github.com/KaranocaVe/forgecue/commit/19f65737bafaf19bc7dfaa6995804e178634b63d))
* **macos:** modularize SwiftUI app, fix P0/P1 defects, and push domain queries to Core ([f348b0a](https://github.com/KaranocaVe/forgecue/commit/f348b0aded56faa76e5b8b2c11f15e043493b633))
* **rust:** harden workspace deps, adapters, core concurrency, SDK, FFI, CLI, and benchmarks ([574b3c1](https://github.com/KaranocaVe/forgecue/commit/574b3c1df1898bf30755d60f8622e5e28705b809))
* **windows:** elevate UI to Windows 11 v3 craft with Outlook dual-sheet, 15 provider PathIcons & Win+N flyout ([4ddc466](https://github.com/KaranocaVe/forgecue/commit/4ddc466ce5da1eb33fa1f9fb0e075694d0accec8))
* **windows:** redesign UI to authentic Windows 11 Fluent 2 / WinUI 3 craft ([4cd29be](https://github.com/KaranocaVe/forgecue/commit/4cd29be2bc4b4e89720cdef21dc59d519bf96575))


### Documentation

* **assets:** refresh all 10 showcase screenshots from v0.5.1 visual QA ([9a67ecf](https://github.com/KaranocaVe/forgecue/commit/9a67ecf6e69d841ec77ff66e87e6642df70229f3))
* **assets:** refresh GNOME, KDE and Windows 11 showcase screenshots to v3 first-party craft ([162e403](https://github.com/KaranocaVe/forgecue/commit/162e403d62b325b35b045720505e1179928e422b))
* **assets:** refresh Windows 11, GNOME 48, and KDE Plasma 6 v2 showcase screenshots ([b60ab42](https://github.com/KaranocaVe/forgecue/commit/b60ab42455b276882d881d5faf71a828f1adcfc2))
* **ci:** sync architecture, parity, ADRs, workflows, and issue templates ([243ace5](https://github.com/KaranocaVe/forgecue/commit/243ace59b970ef1aed533bcffb491f0b52bed9c4))
* document Windows 11, GNOME, and KDE Plasma 6 frontends and fix cabi rustdoc ([25196aa](https://github.com/KaranocaVe/forgecue/commit/25196aa1a67f4a847c0a773485c15b9c6c4ed98c))
* initialize repository with Gitify v8.4.0 audit and feature parity matrix ([5676f9e](https://github.com/KaranocaVe/forgecue/commit/5676f9e8cd57b45b4a48f2f24f297b4a1f8e6ded))
* **macos:** update SwiftUI GUI docs, parity matrix, and macOS 27 screenshots ([afd16eb](https://github.com/KaranocaVe/forgecue/commit/afd16eb54c4b24a0d259276f971377c87435cc83))
* **readme:** add adaptive Star History chart ([f0b2ecc](https://github.com/KaranocaVe/forgecue/commit/f0b2ecc06b39cf547dfd9f931ce39c69cf5ad1f2))
* **readme:** add native desktop notification banner showcase scenes ([f31131d](https://github.com/KaranocaVe/forgecue/commit/f31131d759ab0ea7c30f848348ccfd21208fb6ea))
* **readme:** add one-click download links and scenario-driven visuals ([73f2ecf](https://github.com/KaranocaVe/forgecue/commit/73f2ecf7e0bd8c30d9e71ff9e0acc2d303bd676c))
* **readme:** remove side-by-side comparison section ([76bf647](https://github.com/KaranocaVe/forgecue/commit/76bf647250969a693817dc1d9ed13115c28b1fd1))
* **readme:** replace raw screenshots with studio-composed light/dark showcase visuals ([a5cd04b](https://github.com/KaranocaVe/forgecue/commit/a5cd04b60aa89f53c72e388a6f99a72c742b94a6))
* **readme:** rewrite English and Chinese READMEs as product-focused showcase ([6dfbd7e](https://github.com/KaranocaVe/forgecue/commit/6dfbd7e0bddc9438e354746679782ce837359d1d))
* synchronize README, CHANGELOG, and architecture docs with refactor ([e321613](https://github.com/KaranocaVe/forgecue/commit/e321613a3918834eb797acf0100d3c90ef9b6734))


### Build & Packaging

* **macos:** stamp active macOS SDK version on SwiftPM executable ([392a570](https://github.com/KaranocaVe/forgecue/commit/392a57075ca4536def2748551fefa7f7e2b87418))
* scaffold Rust workspace and validate UniFFI Swift XCFramework prototype ([563d766](https://github.com/KaranocaVe/forgecue/commit/563d76644eb4c414a8b630d8cd2636f895f3443c))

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
