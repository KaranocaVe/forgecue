# ForgeCue Signed Package Repositories & GitHub Pages Distribution

This directory holds the static template for the unified GitHub Pages distribution root (`https://karanocave.github.io/forgecue/`) assembled by [`scripts/build-pages-site.sh`](../../scripts/build-pages-site.sh).

## Repository Layout

```text
gh-pages/
├── .nojekyll
├── .well-known/
│   └── org.flathub.VerifiedApps.txt
├── index.html
├── forgecue-archive-keyring.asc
├── macos/
│   └── appcast.xml
├── apt/
│   ├── forgecue.gpg
│   ├── forgecue.asc
│   ├── forgecue.sources
│   ├── pool/main/f/{forgecue-cli,forgecue-gnome,forgecue-kde}/
│   └── dists/stable/{Release,Release.gpg,InRelease,main/binary-{amd64,arm64}/}
└── rpm/
    ├── RPM-GPG-KEY-forgecue
    ├── forgecue.repo
    ├── x86_64/{*.rpm,repodata/{repomd.xml,repomd.xml.asc,...}}
    └── aarch64/{*.rpm,repodata/{repomd.xml,repomd.xml.asc,...}}
```

## Build Pipeline

```bash
# 1. Build signed APT repository (requires apt-utils, gpg)
./scripts/build-apt-repo.sh \
  --debs dist-deb \
  --existing gh-pages/apt \
  --keep-versions 3 \
  --output site-apt

# 2. Build signed RPM repository (requires rpm-sign, createrepo_c, gpg)
./scripts/build-rpm-repo.sh \
  --rpms dist-rpm \
  --existing gh-pages/rpm \
  --keep-versions 3 \
  --output site-rpm

# 3. Assemble unified GitHub Pages root
./scripts/build-pages-site.sh \
  --version 0.6.0 \
  --existing gh-pages \
  --apt-dir site-apt \
  --rpm-dir site-rpm \
  --appcast dist-macos/appcast.xml \
  --output site-dist
```
