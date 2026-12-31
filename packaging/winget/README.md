# WinGet Packaging (`microsoft/winget-pkgs`)

ForgeCue publishes two official Windows Package Manager (`winget`) packages using **WinGet manifest schema `1.12.0`** with bilingual (`en-US` and `zh-CN`) metadata:

| Package Identifier | Artifact | Architectures | Scope | Installer Type |
| --- | --- | --- | --- | --- |
| `KaranocaVe.ForgeCue` | `ForgeCue-win-{x64,arm64}-Setup.exe` (Velopack) | `x64`, `arm64` | `user` | `exe` (`--silent`) |
| `KaranocaVe.ForgeCue.CLI` | `forgecue-v<ver>-{x86_64,aarch64}-pc-windows-msvc.zip` | `x64`, `arm64` | `user` | `zip` (`NestedInstallerType: portable`) |

## Install

```powershell
# Desktop app (Windows 11 WinUI 3 + Fluent 2, with Velopack auto-updates)
winget install KaranocaVe.ForgeCue

# Standalone Rust CLI
winget install KaranocaVe.ForgeCue.CLI
```

## Generating Manifests

Run `just generate-winget` ([`just/packaging.just`](../../just/packaging.just)) against a release `SHA256SUMS.txt`:

```bash
just generate-winget <version> SHA256SUMS.txt dist/winget
```

For local smoke testing without a release `SHA256SUMS.txt`:

```bash
just generate-winget <version> "" "" "" 1 1
```

This emits the exact `microsoft/winget-pkgs` directory tree:

- `manifests/k/KaranocaVe/ForgeCue/<ver>/KaranocaVe.ForgeCue.{yaml,installer.yaml,locale.en-US.yaml,locale.zh-CN.yaml}`
- `manifests/k/KaranocaVe/ForgeCue/CLI/<ver>/KaranocaVe.ForgeCue.CLI.{yaml,installer.yaml,locale.en-US.yaml,locale.zh-CN.yaml}`

## Validation & Submission

On Windows 11 with WinGet installed:

```powershell
winget validate --manifest dist\winget\manifests\k\KaranocaVe\ForgeCue\<version>
winget validate --manifest dist\winget\manifests\k\KaranocaVe\ForgeCue\CLI\<version>

# Optional local install test (requires LocalManifestFiles enabled in winget settings)
winget install --manifest dist\winget\manifests\k\KaranocaVe\ForgeCue\<version>
```

Submit the generated directories under `manifests/` to [`microsoft/winget-pkgs`](https://github.com/microsoft/winget-pkgs) via Pull Request (or `komac update --submit`).

## Technical Notes

- **Silent installation**: Velopack's `Setup.exe` supports `--silent` for both `Silent` and `SilentWithProgress` switches and installs per-user under `%LocalAppData%\ForgeCue` (`Scope: user`).
- **ARP reconciliation**: `AppsAndFeaturesEntries` matches Velopack's Uninstall registry keys (`DisplayName: ForgeCue`, `Publisher: KaranocaVe`; `DisplayVersion` is intentionally omitted per WinGet schema policy because Velopack reports the same version as `PackageVersion`) so `winget list` and `winget upgrade` reconcile cleanly with Velopack's built-in updater.
- **CLI portable shim**: `KaranocaVe.ForgeCue.CLI` uses WinGet's native `InstallerType: zip` + `NestedInstallerType: portable` with `PortableCommandAlias: forgecue`, putting `forgecue` directly onto the user's `PATH`.
