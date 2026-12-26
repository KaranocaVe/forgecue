# ForgeCue Velopack Linux AppImage Packaging

ForgeCue builds self-updating Linux AppImages for both native desktop frontends on `debian:trixie` (GTK 4.18+, Libadwaita 1.7+, Qt 6.8+, Kirigami 6.13+) using **Velopack** (`vpk [linux] pack`) on distinct, collision-free GitHub Release channels:

| Frontend | Pack ID (`-u`) | Channel (`-c`) | Runtime (`-r`) | Main Executable (`-e`) |
| --- | --- | --- | --- | --- |
| GNOME | `ForgeCueGnome` | `linux-gnome-x64` | `linux-x64` | `forgecue-gnome` |
| KDE Plasma 6 | `ForgeCueKde` | `linux-kde-x64` | `linux-x64` | `forgecue-kde` |

## Prerequisites (Build Container)

- `debian:trixie` with the GNOME or KDE runtime packages installed
- `squashfs-tools` (`mksquashfs`), `zstd` (for Velopack delta updates), `librsvg2-bin` (`rsvg-convert`), `patchelf`
- Velopack CLI (`vpk`) via .NET 8+ (`dotnet tool install -g vpk`)

## Usage

```bash
# GNOME AppImage
./scripts/package-appimage-gnome.sh \
  --version 0.6.0 \
  --input stage-gnome/forgecue-gnome-0.6.0-linux-x86_64 \
  --output dist-appimage-gnome

# KDE AppImage
./scripts/package-appimage-kde.sh \
  --version 0.6.0 \
  --input stage-kde/forgecue-kde-0.6.0-linux-x86_64 \
  --output dist-appimage-kde
```

Pass `--dry-run` (and optionally `--keep-appdir`) to assemble and verify the `.AppDir` structure without invoking `vpk`.

## How Velopack `.AppDir` Packing Works

Because the pack directory path ends with `.AppDir` (`ForgeCueGnome.AppDir` / `ForgeCueKde.AppDir`), `vpk [linux] pack` preserves our custom `AppRun`, desktop entry, icon, and bundled GTK 4 / Libadwaita or Qt 6 / KF6 / Kirigami runtime while injecting `UpdateNix` and `sq.version` for delta/full in-place auto-updates from GitHub Releases.
