# ForgeCue Debian / Ubuntu (`.deb`) Packaging

ForgeCue publishes three native `.deb` packages via `just package-deb` ([`just/packaging.just`](../../just/packaging.just)):

| Package | Binary / Frontend | Build Base | Target Distributions |
| --- | --- | --- | --- |
| `forgecue-cli` | `/usr/bin/forgecue` + bash/zsh/fish completions | `ubuntu:24.04` | Debian 12+, Ubuntu 24.04+ |
| `forgecue-gnome` | `/usr/bin/forgecue-gnome` (GTK 4.16+, Libadwaita 1.7+) | `debian:trixie` | Debian 13 (Trixie), Ubuntu 25.04 / 26.04 LTS+ |
| `forgecue-kde` | `/usr/bin/forgecue-kde` + private `libforgecue_cabi.so` | `debian:trixie` | Debian 13 (Trixie), Ubuntu 25.04 / 26.04 LTS+ |

## Usage

```bash
just package-deb <cli|gnome|kde> <version> <amd64|arm64> <staged-dir-or-binary> dist-deb
```

### Examples

```bash
just package-deb cli   <version> amd64 target/release/forgecue dist-deb
just package-deb gnome <version> amd64 stage-gnome/forgecue-gnome-<version>-linux-x86_64 dist-deb
just package-deb kde   <version> amd64 stage-kde/forgecue-kde-<version>-linux-x86_64 dist-deb
```

## Technical Notes

- **`libforgecue_cabi.so` (no `SONAME`):** `just package-deb` installs the private Rust C-ABI shared library into `/usr/lib/forgecue-kde/libforgecue_cabi.so` and patches `forgecue-kde`'s `RUNPATH` to `$ORIGIN/../lib/forgecue-kde` when `patchelf` is present (falling back to `/usr/lib/libforgecue_cabi.so` matching CMake's `$ORIGIN/../lib` `RUNPATH`). `dpkg-shlibdeps` is invoked with `-l"$STAGE/usr/lib/forgecue-kde" -l"$STAGE/usr/lib" --ignore-missing-info` so all system ELF dependencies of both `forgecue-kde` and `libforgecue_cabi.so` are computed cleanly without failing on the private unversioned `.so`.
- **QML & Desktop Runtime Dependencies:** Because `dpkg-shlibdeps` only inspects ELF `DT_NEEDED` entries, `just package-deb` merges explicit runtime `Depends:` for GTK 4.16+ / Libadwaita 1.7+ / Adwaita themes (GNOME) and Qt 6 / KF6 Kirigami / Kirigami Addons / Breeze QML modules and icon themes (KDE).
- **Signed APT Repository:** See `just build-apt-repo` ([`just/release.just`](../../just/release.just)) and [`packaging/repos/`](../repos/) for publishing these `.deb` files to the signed Ed25519 GitHub Pages APT repository.
