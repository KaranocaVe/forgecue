# Third-Party Notices

ForgeCue is an independent, clean-room Rust + native frontend project inspired by and designed for feature parity with Gitify. ForgeCue is not affiliated with, endorsed by, or an official project of the Gitify authors or GitHub.

## Upstream Reference Attribution

### Gitify
- **Repository:** https://github.com/gitify-app/gitify
- **License:** MIT License
- **Audited Reference:** `v8.4.0` / `main` commit `aa557ac1a11c21ff7a1bebf132156082030444bd` (audited 2026-12-24)
- **Usage:** Functional specification, API interaction semantics, forge adapter capability matrix, filter/grouping rules, and configuration compatibility. All ForgeCue Rust Core, CLI, FFI, C ABI, and native macOS, Windows 11, Linux GNOME, and Linux KDE code is newly authored.

```text
The MIT License (MIT)

Copyright (c) 2015-2024 Emmanouil Konstantinidis

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

## Weak-Copyleft (MPL-2.0) Dependency Source Availability

Binary distributions of ForgeCue statically link the following Mozilla Public License 2.0 (`MPL-2.0`) Rust crates (unmodified from crates.io). Complete source code for these components is available at their upstream repositories and via crates.io:

- **uniffi / uniffi_core (`0.33.x`)** — Mozilla UniFFI bindings runtime (macOS Swift FFI bindings in `ForgeCue.app`) — https://github.com/mozilla/uniffi-rs
- **option-ext (`0.2.x`)** — Option extension helpers (transitive via `directories`, statically linked in `forgecue` CLI, `ForgeCue.app`, `forgecue_cabi.dll`, `libforgecue_cabi.so`, and `forgecue-gnome`) — https://github.com/soc/option-ext

## Platform Frontend Third-Party Components

### macOS Native App (`apps/macos/`)
- **`bindings/swift/Package.swift`** declares zero external third-party Swift packages and statically links the Rust `ForgeCueFFI.xcframework`.
- **`apps/macos/Package.swift`** links Apple system frameworks (`SwiftUI`, `AppKit`, `Carbon`, `Network`, `ServiceManagement`, `UserNotifications`, `Security`), `ForgeCueFFI.xcframework`, and embeds **Sparkle (`2.11.1`)** (`Sparkle.framework` inside `ForgeCue.app/Contents/Frameworks/`) for Ed25519-verified in-app updates — **MIT License** (see full notice below) — https://github.com/sparkle-project/Sparkle

### Windows 11 Native App (`apps/windows/`)
Self-contained Windows 11 distributions (`ForgeCue-win-{x64,arm64}-Setup.exe` and `ForgeCue-win-{x64,arm64}-Portable.zip`) bundle `ForgeCue.exe`, `forgecue_cabi.dll` (MIT; statically links `option-ext` under MPL-2.0), and the following third-party components:

- **Velopack (`1.3.39-g8d2844f`)** — Installer and in-app auto-updater runtime (`Velopack` NuGet package, channels `win-x64` and `win-arm64`) — Copyright (c) Velopack Ltd, Caelan Sayler — **MIT License** (see full notice below) — https://github.com/velopack/velopack
- **.NET 8 Runtime & Base Class Libraries** — Copyright (c) .NET Foundation and Contributors — **MIT License** — https://github.com/dotnet/runtime
- **Windows App SDK (`Microsoft.WindowsAppSDK` `2.7.2`) & WinUI 3** — Copyright (c) Microsoft Corporation — Open-source bindings/headers under **MIT License**; redistributable Windows App SDK runtime components subject to the Microsoft Software License Terms — https://github.com/microsoft/WindowsAppSDK
- **Windows Community Toolkit (`CommunityToolkit.WinUI.Controls.SettingsControls`, `CommunityToolkit.WinUI.Controls.Primitives` `8.3.x`)** — Copyright (c) .NET Foundation and Contributors — **MIT License** — https://github.com/CommunityToolkit/Windows
- **CsWin32 (`Microsoft.Windows.CsWin32` `0.3.x`)** — Build-time Win32 P/Invoke source generator (no runtime binary redistributed) — Copyright (c) Microsoft Corporation — **MIT License** — https://github.com/microsoft/CsWin32

### Linux GNOME 48 Native App (`apps/linux-gnome/`)
- **`velopack` (`1.3.39-g8d2844f`)** — Rust auto-update SDK used for self-updating Velopack AppImage builds (`ForgeCueGnome-linux-gnome-x64.AppImage`, channel `linux-gnome-x64`; automatically inactive on DEB/RPM/AUR/Nix/Flatpak/tarball installs) — Copyright (c) Velopack Ltd, Caelan Sayler — **MIT License** (see full notice below) — https://github.com/velopack/velopack
- **`gtk4-rs` (`gtk4` `0.11.x`, `gdk4`, `gio`, `glib`, `pango`, `cairo-rs`)** — Rust bindings for GTK 4 and GLib — **MIT License** — https://github.com/gtk-rs/gtk4-rs
- **`libadwaita-rs` (`libadwaita` `0.9.x`)** — Rust bindings for Libadwaita — **MIT License** — https://world.pages.gitlab.gnome.org/Rust/libadwaita-rs
- **GTK 4 & Libadwaita (system shared libraries)** — Dynamically linked at runtime against the host Linux distribution's system libraries in `.deb`, `.rpm`, AUR, Nix, and `.tar.gz` distributions (bundled inside self-contained AppImage builds) — **LGPL-2.1-or-later** — https://www.gtk.org · https://gitlab.gnome.org/GNOME/libadwaita
- **`option-ext` (`0.2.x`)** — Statically linked transitive Rust dependency — **MPL-2.0** — https://github.com/soc/option-ext

### Linux KDE Plasma 6 Native App (`apps/linux-kde/`)
- **`velopack_libc` (`1.3.39-g8d2844f`, AppImage builds)** — Optional C/C++ auto-update library used for self-updating Velopack AppImage builds (`ForgeCueKde-linux-kde-x64.AppImage`, channel `linux-kde-x64`; omitted from pure-source, `.deb`, `.rpm`, AUR, Nix, and Flatpak builds) — Copyright (c) Velopack Ltd, Caelan Sayler — **MIT License** (see full notice below) — https://github.com/velopack/velopack
- **Qt 6 (`Qt6Core`, `Qt6Gui`, `Qt6Widgets`, `Qt6Quick`, `Qt6QuickControls2`, `Qt6Network`, `Qt6DBus`, `Qt6Svg`)** — Dynamically linked at runtime against the host Linux distribution's system libraries in `.deb`, `.rpm`, AUR, Nix, and `.tar.gz` distributions (bundled inside self-contained AppImage builds) — **LGPL-3.0-only** / **LGPL-3.0-or-later** — https://www.qt.io
- **KDE Frameworks 6 (`Kirigami`, `KirigamiAddons`, `KStatusNotifierItem`, `KNotifications`, `KColorScheme`, `KIconThemes`, `KI18n`, `KCoreAddons`, `KConfig`, `KWindowSystem`) & Breeze (`qqc2-desktop-style`)** — Dynamically linked at runtime against the host Linux distribution's system libraries and QML modules in `.deb`, `.rpm`, AUR, Nix, and `.tar.gz` distributions (bundled inside self-contained AppImage builds) — **LGPL-2.0-or-later** / **LGPL-2.1-or-later** — https://invent.kde.org/frameworks
- **`libforgecue_cabi.so`** — Bundled under `lib/libforgecue_cabi.so` (or `/usr/lib/forgecue-kde/libforgecue_cabi.so` in system packages) — **MIT License** (statically links `option-ext` under **MPL-2.0**, see above)

## Auto-Update Framework Licenses

### Sparkle (`2.11.1`)
- **Repository:** https://github.com/sparkle-project/Sparkle
- **License:** MIT License (with embedded permissive external notices for `bsdiff`, `sais-lite`, `orlp/ed25519`, and `SUSignatureVerifier.m`)
- **Usage:** Embedded as `Sparkle.framework` in `ForgeCue.app` (macOS) for Ed25519-signed in-app updates via `https://karanocave.github.io/forgecue/macos/appcast.xml`.

```text
Copyright (c) 2006-2013 Andy Matuschak.
Copyright (c) 2009-2013 Elgato Systems GmbH.
Copyright (c) 2011-2014 Kornel Lesiński.
Copyright (c) 2015-2017 Mayur Pawashe.
Copyright (c) 2014 C.W. Betts.
Copyright (c) 2014 Petroules Corporation.
Copyright (c) 2014 Big Nerd Ranch.
All rights reserved.

Permission is hereby granted, free of charge, to any person obtaining a copy of
this software and associated documentation files (the "Software"), to deal in
the Software without restriction, including without limitation the rights to
use, copy, modify, merge, publish, distribute, sublicense, and/or sell copies of
the Software, and to permit persons to whom the Software is furnished to do so,
subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS
FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR
COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER
IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR IN
CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.
```

Sparkle also incorporates the following permissively licensed third-party components (full texts preserved inside `Sparkle.framework` and the upstream Sparkle `LICENSE`):
- `bsdiff` / `bspatch` 4.3 — Copyright (c) 2003-2005 Colin Percival (BSD-2-Clause)
- `sais-lite` — Copyright (c) 2008-2010 Yuta Mori (MIT License)
- `orlp/ed25519` — Copyright (c) 2015 Orson Peters (zlib License)
- `SUSignatureVerifier.m` — Copyright (c) 2011 Mark Hamlin (BSD-2-Clause)

### Velopack (`1.3.39-g8d2844f`)
- **Repository:** https://github.com/velopack/velopack
- **License:** MIT License
- **Usage:** Installer and in-app auto-updater for Windows 11 (`Velopack` NuGet package on `win-x64` / `win-arm64`), Linux GNOME AppImages (`velopack` Rust crate on `linux-gnome-x64`), and Linux KDE Plasma 6 AppImages (`velopack_libc` on `linux-kde-x64`).

```text
The MIT License (MIT)

Copyright (c) Velopack Ltd, Caelan Sayler

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

## Build & Repository Automation Dependencies (`crates/xtask`, Not Redistributed)

The internal `crates/xtask` workspace binary (`publish = false`, invoked via `just` during CI, governance checks, and release packaging; never shipped inside end-user release binaries) uses permissively licensed Rust crates including:

- **`quick-xml` (`0.42.x`)** — XML parser/validator for `.csproj`, `.resw`, AppStream `.metainfo.xml`, and Sparkle `appcast.xml` — **MIT License** — https://github.com/tafia/quick-xml
- **`yaml-rust2` (`0.13.x`)** — YAML parser/validator for GitHub workflow/template governance and WinGet manifest verification — **MIT OR Apache-2.0** — https://github.com/Ethiraric/yaml-rust2

## Dependency Lockfiles & Audits

- All Rust workspace crates — including the Linux GNOME frontend (`apps/linux-gnome`), shared bridge (`crates/forgecue-bridge`), and internal automation (`crates/xtask`) — are tracked in a single unified root `Cargo.lock` and audited via `deny.toml` (`cargo deny check`) and `cargo audit` in CI (`security.yml`).
- Complete machine-readable Cargo workspace dependency inventory (`cargo-metadata-sbom.json`) is attached to every GitHub Release.
