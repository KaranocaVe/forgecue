# Chocolatey Packaging

ForgeCue provides two Chocolatey packages generated cleanly from release checksums:

| Package ID | Upstream Asset | Install Behavior |
| --- | --- | --- |
| `forgecue` | `ForgeCue-win-x64-Portable.zip` | Extracts portable app under `tools\app`, suppresses GUI/updater PATH shims via `.ignore`, creates a Start Menu shortcut (`ForgeCue.lnk`), and cleanly removes it on uninstall. |
| `forgecue-cli` | `forgecue-v<ver>-x86_64-pc-windows-msvc.zip` | Extracts `forgecue.exe` into `tools\` so Chocolatey automatically creates a `forgecue` shim on `PATH`. |

## Install

```powershell
# Windows 11 Desktop App
choco install forgecue

# Standalone Rust CLI
choco install forgecue-cli
```

## Why `forgecue` Uses `-Portable.zip` Instead of `Setup.exe`

1. **No elevated profile mismatch**: Chocolatey installs typically run elevated (often under a separate administrator account). Velopack's `Setup.exe` is per-user (`%LocalAppData%\ForgeCue`) and would install into the administrator's profile instead of the interactive user's profile. Extracting the self-contained portable archive into Chocolatey's `tools\app` directory works consistently for both machine and non-admin installs.
2. **No dual-updater conflict**: Velopack's `-Portable.zip` contains a `.portable` marker, and ForgeCue's `UpdateService` also detects Chocolatey's `\chocolatey\lib\` install path, keeping built-in self-updates disabled so upgrades are managed cleanly via `choco upgrade forgecue`.
3. **No CLI shim collision**: `tools/chocolateyinstall.ps1` writes `.ignore` sidecar files alongside all `.exe` files unpacked in `tools\app` (`ForgeCue.exe`, `Update.exe`, and nested binaries) so installing both `forgecue` and `forgecue-cli` never causes a case-insensitive `forgecue.exe` shim collision in `C:\ProgramData\chocolatey\bin`.

## Generating, Packing & Publishing

Generate both `.nuspec` and PowerShell scripts from a release `SHA256SUMS.txt`:

```bash
python3 scripts/generate-chocolatey.py \
  --version 0.6.0 \
  --checksums SHA256SUMS.txt \
  --output dist/chocolatey
```

For local dry-run verification without a `SHA256SUMS.txt`:

```bash
python3 scripts/generate-chocolatey.py --version 0.6.0 --dry-run
```

On Windows with Chocolatey CLI installed:

```powershell
# Pack .nupkg archives
choco pack dist\chocolatey\forgecue\forgecue.nuspec --outputdirectory dist\chocolatey\nupkg
choco pack dist\chocolatey\forgecue-cli\forgecue-cli.nuspec --outputdirectory dist\chocolatey\nupkg

# Local test install & uninstall
choco install forgecue --source dist\chocolatey\nupkg -y
choco install forgecue-cli --source dist\chocolatey\nupkg -y
forgecue --version
choco uninstall forgecue forgecue-cli -y

# Push to Chocolatey Community Repository
choco push dist\chocolatey\nupkg\forgecue.0.6.0.nupkg --source https://push.chocolatey.org/ --api-key $env:CHOCO_API_KEY
choco push dist\chocolatey\nupkg\forgecue-cli.0.6.0.nupkg --source https://push.chocolatey.org/ --api-key $env:CHOCO_API_KEY
```
