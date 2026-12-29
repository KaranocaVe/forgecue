# Scoop Packaging (`KaranocaVe/scoop-forgecue`)

ForgeCue publishes two Windows Scoop manifests in the dedicated [`KaranocaVe/scoop-forgecue`](https://github.com/KaranocaVe/scoop-forgecue) bucket:

| Manifest | Artifact | Architectures | Notes |
| --- | --- | --- | --- |
| `forgecue.json` | `ForgeCue-win-{x64,arm64}-Portable.zip` | `64bit`, `arm64` | Velopack auto-updates disabled automatically; update via `scoop update forgecue` |
| `forgecue-cli.json` | `forgecue-v<ver>-{x86_64,aarch64}-pc-windows-msvc.zip` | `64bit`, `arm64` | Shims `forgecue.exe` onto `PATH` |

## Install

```powershell
scoop bucket add forgecue https://github.com/KaranocaVe/scoop-forgecue
scoop install forgecue/forgecue
scoop install forgecue/forgecue-cli
```

## Generating Manifests

Live Scoop manifests are generated deterministically by `just generate-scoop` ([`just/packaging.just`](../../just/packaging.just), backed by `crates/xtask`) from a release `SHA256SUMS.txt` rather than checked in as stale static JSON templates:

```bash
just generate-scoop <version> SHA256SUMS.txt dist/scoop
```

For local dry-run smoke testing without a release `SHA256SUMS.txt`:

```bash
just generate-scoop <version> "" "" 1 1
```
