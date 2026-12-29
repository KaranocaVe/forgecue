# ForgeCue Flatpak & Flathub Packaging

ForgeCue ships two Flathub-ready Flatpak manifests with GitHub Pages domain-verifiable App-IDs (`karanocave.github.io`):

| Manifest | Flatpak App-ID | Runtime & SDK | Rust Extension |
| --- | --- | --- | --- |
| `io.github.karanocave.ForgeCue.Gnome.yml` | `io.github.karanocave.ForgeCue.Gnome` | `org.gnome.Platform//51` / `org.gnome.Sdk//51` | `org.freedesktop.Sdk.Extension.rust-stable//25.08` |
| `io.github.karanocave.ForgeCue.Kde.yml` | `io.github.karanocave.ForgeCue.Kde` | `org.kde.Platform//6.10` / `org.kde.Sdk//6.10` | `org.freedesktop.Sdk.Extension.rust-stable//25.08` |

## 1. Generate Offline Cargo Sources

The unified root workspace lockfile (`Cargo.lock`, covering both `apps/linux-gnome` and `crates/forgecue-cabi`) contains zero `git+` dependencies and works cleanly offline via `flatpak-cargo-generator.py`:

```bash
just generate-flatpak-sources
```

This generates:
- `packaging/flatpak/cargo-sources-gnome.json`
- `packaging/flatpak/cargo-sources-cabi.json`

## 2. Build & Lint Locally

Install the required runtimes and SDKs first:

```bash
flatpak install -y flathub \
  org.gnome.Platform//51 org.gnome.Sdk//51 \
  org.kde.Platform//6.10 org.kde.Sdk//6.10 \
  org.freedesktop.Sdk.Extension.rust-stable//25.08 \
  org.flatpak.Builder
```

Build and lint GNOME:

```bash
flatpak-builder --force-clean --repo=flatpak-repo build-flatpak-gnome \
  packaging/flatpak/io.github.karanocave.ForgeCue.Gnome.yml
flatpak run --command=flatpak-builder-lint org.flatpak.Builder builddir build-flatpak-gnome
flatpak run --command=flatpak-builder-lint org.flatpak.Builder repo flatpak-repo
```

Build and lint KDE:

```bash
flatpak-builder --force-clean --repo=flatpak-repo build-flatpak-kde \
  packaging/flatpak/io.github.karanocave.ForgeCue.Kde.yml
flatpak run --command=flatpak-builder-lint org.flatpak.Builder builddir build-flatpak-kde
flatpak run --command=flatpak-builder-lint org.flatpak.Builder repo flatpak-repo
```

## 3. Flathub Submission Checklist

1. **Domain Verification:** Place the Flathub verification token at `.well-known/org.flathub.VerifiedApps.txt` on the `gh-pages` site (`https://karanocave.github.io/.well-known/org.flathub.VerifiedApps.txt` — supported directly by `just build-pages-site` `flathub_token`).
2. **Release Source Pinning:** In the Flathub PR manifest, replace `type: dir` (`path: ../..`) with the release `type: archive` tarball URL + `sha256` (or `type: git` with `tag` + exact `commit`).
3. **AppStream Screenshots:** Ensure release metainfo includes `<screenshots>` referencing tagged GitHub raw URLs (`assets/screenshot-gnome-dark.png`, `assets/screenshot-kde-dark.png`).
