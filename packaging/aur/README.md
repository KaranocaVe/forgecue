# ForgeCue Arch Linux (AUR) Packaging

ForgeCue provides three `-bin` AUR packages generated deterministically from release `SHA256SUMS.txt` via [`scripts/generate-aur.sh`](../../scripts/generate-aur.sh):

- **`forgecue-cli-bin`**: Standalone `forgecue` binary + bash, zsh, and fish completions.
- **`forgecue-gnome-bin`**: Native GNOME (GTK 4 + Libadwaita) app using Arch `extra` `gtk4`, `libadwaita`, `adwaita-icon-theme`, `gsettings-desktop-schemas`.
- **`forgecue-kde-bin`**: Native KDE Plasma 6 app using Arch `extra` `qt6-*`, `kirigami`, `kirigami-addons`, `kstatusnotifieritem`, `knotifications`, `qqc2-desktop-style`, `breeze-icons`, and bundled `/usr/lib/libforgecue_cabi.so`.

## Usage

```bash
./scripts/generate-aur.sh \
  --version 0.6.0 \
  --checksums release-artifacts/SHA256SUMS.txt \
  --output dist-aur
```

This creates:

```text
dist-aur/
├── forgecue-cli-bin/{PKGBUILD,.SRCINFO}
├── forgecue-gnome-bin/{PKGBUILD,.SRCINFO}
└── forgecue-kde-bin/{PKGBUILD,.SRCINFO}
```

## Publishing to AUR

```bash
git clone ssh://aur@aur.archlinux.org/forgecue-cli-bin.git
cp dist-aur/forgecue-cli-bin/{PKGBUILD,.SRCINFO} forgecue-cli-bin/
cd forgecue-cli-bin && git add PKGBUILD .SRCINFO && git commit -m "Update to 0.6.0" && git push
```

Repeat for `forgecue-gnome-bin` and `forgecue-kde-bin`.
