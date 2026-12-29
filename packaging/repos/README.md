# ForgeCue Signed Package Repositories & GitHub Pages Distribution

This directory holds the static template for the unified GitHub Pages distribution root (`https://karanocave.github.io/forgecue/`) assembled by `just build-pages-site` ([`just/release.just`](../../just/release.just)).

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
just build-apt-repo dist-deb site-apt gh-pages/apt 3

# 2. Build signed RPM repository (requires rpm-sign, createrepo_c, gpg)
just build-rpm-repo dist-rpm site-rpm gh-pages/rpm 3

# 3. Assemble unified GitHub Pages root
just build-pages-site <version> site-dist gh-pages site-apt site-rpm dist-macos/appcast.xml
```
