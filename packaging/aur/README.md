# ForgeCue Arch Linux (AUR) Packaging

ForgeCue provides three `-bin` AUR packages generated deterministically from release `SHA256SUMS.txt` via `just generate-aur` ([`just/packaging.just`](../../just/packaging.just)):

- **`forgecue-cli-bin`**: Standalone `forgecue` binary + bash, zsh, and fish completions.
- **`forgecue-gnome-bin`**: Native GNOME (GTK 4 + Libadwaita) app using Arch `extra` `gtk4`, `libadwaita`, `adwaita-icon-theme`, `gsettings-desktop-schemas`.
- **`forgecue-kde-bin`**: Native KDE Plasma 6 app using Arch `extra` `qt6-*`, `kirigami`, `kirigami-addons`, `kstatusnotifieritem`, `knotifications`, `qqc2-desktop-style`, `breeze-icons`, and bundled `/usr/lib/libforgecue_cabi.so`.

## Usage

```bash
just generate-aur <version> release-artifacts/SHA256SUMS.txt dist-aur
```

This creates:

```text
dist-aur/
├── forgecue-cli-bin/{PKGBUILD,.SRCINFO}
├── forgecue-gnome-bin/{PKGBUILD,.SRCINFO}
└── forgecue-kde-bin/{PKGBUILD,.SRCINFO}
```

## Building Directly with `makepkg`

```bash
cd dist-aur/forgecue-cli-bin && makepkg -si   # or forgecue-gnome-bin / forgecue-kde-bin
```
