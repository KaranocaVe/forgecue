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
- Swift package targets are declared in `bindings/swift/Package.swift` and `apps/macos/Package.swift` with zero external third-party Swift packages; only Apple system frameworks (`SwiftUI`, `AppKit`, `Carbon`, `Network`, `ServiceManagement`, `UserNotifications`) and the statically linked Rust `ForgeCueFFI.xcframework` are used.

### Windows 11 Native App (`apps/windows/`)
Self-contained Windows 11 distributions (`ForgeCue-<ver>-windows-{x64,arm64}.zip`) bundle `ForgeCue.exe`, `forgecue_cabi.dll` (MIT; statically links `option-ext` under MPL-2.0), and the following third-party components:

- **.NET 8 Runtime & Base Class Libraries** — Copyright (c) .NET Foundation and Contributors — **MIT License** — https://github.com/dotnet/runtime
- **Windows App SDK (`Microsoft.WindowsAppSDK` `1.8.x`) & WinUI 3** — Copyright (c) Microsoft Corporation — Open-source bindings/headers under **MIT License**; redistributable Windows App SDK runtime components subject to the Microsoft Software License Terms — https://github.com/microsoft/WindowsAppSDK
- **Windows Community Toolkit (`CommunityToolkit.WinUI.Controls.SettingsControls`, `CommunityToolkit.WinUI.Controls.Primitives` `8.2.x`)** — Copyright (c) .NET Foundation and Contributors — **MIT License** — https://github.com/CommunityToolkit/Windows
- **CsWin32 (`Microsoft.Windows.CsWin32` `0.3.x`)** — Build-time Win32 P/Invoke source generator (no runtime binary redistributed) — Copyright (c) Microsoft Corporation — **MIT License** — https://github.com/microsoft/CsWin32

### Linux GNOME 48 Native App (`apps/linux-gnome/`)
- **`gtk4-rs` (`gtk4` `0.11.x`, `gdk4`, `gio`, `glib`, `pango`, `cairo-rs`)** — Rust bindings for GTK 4 and GLib — **MIT License** — https://github.com/gtk-rs/gtk4-rs
- **`libadwaita-rs` (`libadwaita` `0.9.x`)** — Rust bindings for Libadwaita — **MIT License** — https://world.pages.gitlab.gnome.org/Rust/libadwaita-rs
- **GTK 4 & Libadwaita (system shared libraries)** — Dynamically linked at runtime against the host Linux distribution's system libraries (not bundled in the release tarball) — **LGPL-2.1-or-later** — https://www.gtk.org · https://gitlab.gnome.org/GNOME/libadwaita
- **`option-ext` (`0.2.x`)** — Statically linked transitive Rust dependency — **MPL-2.0** — https://github.com/soc/option-ext

### Linux KDE Plasma 6 Native App (`apps/linux-kde/`)
- **Qt 6 (`Qt6Core`, `Qt6Gui`, `Qt6Widgets`, `Qt6Quick`, `Qt6QuickControls2`, `Qt6Network`, `Qt6DBus`, `Qt6Svg`)** — Dynamically linked at runtime against the host Linux distribution's system libraries (not bundled in the release tarball) — **LGPL-3.0-only** / **LGPL-3.0-or-later** — https://www.qt.io
- **KDE Frameworks 6 (`Kirigami`, `KirigamiAddons`, `KStatusNotifierItem`, `KNotifications`, `KColorScheme`, `KIconThemes`, `KI18n`, `KCoreAddons`, `KConfig`, `KWindowSystem`) & Breeze (`qqc2-desktop-style`)** — Dynamically linked at runtime against the host Linux distribution's system libraries and QML modules (not bundled in the release tarball) — **LGPL-2.0-or-later** / **LGPL-2.1-or-later** — https://invent.kde.org/frameworks
- **`libforgecue_cabi.so`** — Bundled under `lib/libforgecue_cabi.so` — **MIT License** (statically links `option-ext` under **MPL-2.0**, see above)

## Dependency Lockfiles & Audits

- Workspace Rust crate dependencies are tracked in `Cargo.lock` and audited via `deny.toml` (`cargo deny check`) and `cargo audit` in CI.
- Standalone Linux GNOME Rust crate dependencies are tracked in `apps/linux-gnome/Cargo.lock` and audited via `cargo audit --file apps/linux-gnome/Cargo.lock` in CI.
- Complete machine-readable Cargo dependency inventories (`cargo-metadata-sbom.json` and `cargo-metadata-gnome-sbom.json`) are attached to every GitHub Release.
