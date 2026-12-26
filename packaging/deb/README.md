# ForgeCue Debian / Ubuntu (`.deb`) Packaging

ForgeCue publishes three native `.deb` packages:

| Package | Binary / Frontend | Build Base | Target Distributions |
| --- | --- | --- | --- |
| `forgecue-cli` | `/usr/bin/forgecue` + bash/zsh/fish completions | `ubuntu:24.04` | Debian 12+, Ubuntu 24.04+ |
| `forgecue-gnome` | `/usr/bin/forgecue-gnome` (GTK 4.16+, Libadwaita 1.7+) | `debian:trixie` | Debian 13 (Trixie), Ubuntu 25.04 / 26.04 LTS+ |
| `forgecue-kde` | `/usr/bin/forgecue-kde` + private `libforgecue_cabi.so` | `debian:trixie` | Debian 13 (Trixie), Ubuntu 25.04 / 26.04 LTS+ |

## Usage

```bash
./scripts/package-deb.sh \
  --package <cli|gnome|kde> \
  --version 0.6.0 \
  --arch <amd64|arm64> \
  --input <staged-dir-or-binary> \
  --output dist-deb
```

### Examples

```bash
# CLI package from compiled binary
./scripts/package-deb.sh \
  --package cli \
  --version 0.6.0 \
  --arch amd64 \
  --input target/release/forgecue \
  --output dist-deb

# GNOME package from staged install tree (bin/ + share/)
./scripts/package-deb.sh \
  --package gnome \
  --version 0.6.0 \
  --arch amd64 \
  --input stage-gnome/forgecue-gnome-0.6.0-linux-x86_64 \
  --output dist-deb

# KDE package from staged install tree (bin/ + lib/ + share/)
./scripts/package-deb.sh \
  --package kde \
  --version 0.6.0 \
  --arch amd64 \
  --input stage-kde/forgecue-kde-0.6.0-linux-x86_64 \
  --output dist-deb
```

## Technical Notes

- **`libforgecue_cabi.so` (no `SONAME`):** `scripts/package-deb.sh` installs the private Rust C-ABI shared library into `/usr/lib/forgecue-kde/libforgecue_cabi.so` and patches `forgecue-kde`'s `RUNPATH` to `$ORIGIN/../lib/forgecue-kde` when `patchelf` is present (falling back to `/usr/lib/libforgecue_cabi.so` matching CMake's `$ORIGIN/../lib` `RUNPATH`). `dpkg-shlibdeps` is invoked with `-l"$STAGE/usr/lib/forgecue-kde" -l"$STAGE/usr/lib" --ignore-missing-info` so all system ELF dependencies of both `forgecue-kde` and `libforgecue_cabi.so` are computed cleanly without failing on the private unversioned `.so`.
- **QML & Desktop Runtime Dependencies:** Because `dpkg-shlibdeps` only inspects ELF `DT_NEEDED` entries, `package-deb.sh` merges explicit runtime `Depends:` for GTK 4.16+ / Libadwaita 1.7+ / Adwaita themes (GNOME) and Qt 6 / KF6 Kirigami / Kirigami Addons / Breeze QML modules and icon themes (KDE).
- **Signed APT Repository:** See [`scripts/build-apt-repo.sh`](../../scripts/build-apt-repo.sh) and [`packaging/repos/`](../repos/) for publishing these `.deb` files to the signed Ed25519 GitHub Pages APT repository.
