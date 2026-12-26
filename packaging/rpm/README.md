# ForgeCue Fedora / RPM Packaging

ForgeCue provides three Fedora 44+ RPM spec files under `packaging/rpm/` built via [`scripts/package-rpm.sh`](../../scripts/package-rpm.sh):

| Spec | Package | Target Base |
| --- | --- | --- |
| `forgecue-cli.spec` | `forgecue-cli` | `fedora:44` (`x86_64`, `aarch64`) |
| `forgecue-gnome.spec` | `forgecue-gnome` | `fedora:44` (GTK 4.16+, Libadwaita 1.7+) |
| `forgecue-kde.spec` | `forgecue-kde` | `fedora:44` (Qt 6.6+, KF6 Kirigami + Addons) |

## Usage

```bash
./scripts/package-rpm.sh \
  --package <cli|gnome|kde> \
  --version 0.6.0 \
  --arch <x86_64|aarch64> \
  --input <staged-dir-or-tarball> \
  --output dist-rpm
```

## Technical Notes

- **`libforgecue_cabi.so` (no `SONAME`):** `forgecue-kde.spec` defines `%global __provides_exclude_from` and `%global __requires_exclude ^libforgecue_cabi\.so.*$` (plus `%global debug_package %{nil}` and `%global _build_id_links none`) so RPM's automatic ELF dependency generator does not emit an unresolvable `libforgecue_cabi.so()(64bit)` requirement while still capturing every Qt 6 / KF6 library dependency. When `patchelf` is available, `libforgecue_cabi.so` is installed to `%{_libdir}/forgecue-kde/` with `$ORIGIN/../%{_lib}/forgecue-kde` `RUNPATH`.
- **Signed YUM/DNF Repository:** See [`scripts/build-rpm-repo.sh`](../../scripts/build-rpm-repo.sh) for signing RPMs and `repodata/repomd.xml` with the ForgeCue Ed25519 GPG key.
