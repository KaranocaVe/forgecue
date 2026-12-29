# Windows 11 WinUI 3, C-ABI .NET Core Tests, Velopack Packaging, and Package Manager Verification

# Run cross-platform Windows C-ABI .NET Core integration tests (macOS/Linux host)
[group('windows')]
[unix]
test-windows-core: build-cabi
    FORGECUE_CABI_DIR="$PWD/target/release" dotnet test apps/windows/ForgeCue.Core.Tests/ForgeCue.Core.Tests.csproj -c Release

# Run Windows C-ABI .NET Core integration tests (Windows host)
[group('windows')]
[windows]
[extension('.ps1')]
test-windows-core platform="x64" rid="win-x64":
    #!/usr/bin/env pwsh
    $ErrorActionPreference = "Stop"
    $PSNativeCommandUseErrorActionPreference = $true
    $cabiDir = Join-Path $PWD "apps/windows/native/{{rid}}"
    if (-not (Test-Path (Join-Path $cabiDir "forgecue_cabi.dll"))) {
      $cabiDir = Join-Path $PWD "target/release"
    }
    $env:FORGECUE_CABI_DIR = $cabiDir
    dotnet test apps/windows/ForgeCue.Core.Tests/ForgeCue.Core.Tests.csproj `
      -c Release `
      -p:Platform={{platform}} `
      -r {{rid}} `
      --verbosity normal

# Build forgecue_cabi.dll for a Windows target and stage it under apps/windows/native/<rid>
[group('windows')]
[windows]
[extension('.ps1')]
windows-build-cabi rust_target rid:
    #!/usr/bin/env pwsh
    $ErrorActionPreference = "Stop"
    $PSNativeCommandUseErrorActionPreference = $true
    cargo build -p forgecue-cabi --release --locked --target {{rust_target}}
    $dll = "target/{{rust_target}}/release/forgecue_cabi.dll"
    if (-not (Test-Path $dll)) { throw "Expected native library not found at $dll" }
    $stageDir = "apps/windows/native/{{rid}}"
    New-Item -ItemType Directory -Force -Path $stageDir | Out-Null
    Copy-Item -Force $dll "$stageDir/forgecue_cabi.dll"
    Get-Item "$stageDir/forgecue_cabi.dll" | Format-List FullName, Length

# Publish self-contained WinUI 3 app and pack with Velopack (optionally downloading prior release for deltas)
[group('windows')]
[windows]
[extension('.ps1')]
windows-publish-velopack platform rid version="" download_prior="0" vpk_out="":
    #!/usr/bin/env pwsh
    $ErrorActionPreference = "Stop"
    $PSNativeCommandUseErrorActionPreference = $true
    $ver = ("{{version}}" -replace '^v', '').Trim()
    if (-not $ver) {
      $ver = (& "{{just_executable()}}" version).Trim()
    }
    $numericVer = ($ver -split '-')[0]
    $dllPath = Join-Path $PWD "apps/windows/native/{{rid}}/forgecue_cabi.dll"
    if (-not (Test-Path $dllPath)) { throw "Expected staged C-ABI DLL at $dllPath" }
    $env:FORGECUE_CABI_DLL = $dllPath

    $outDir = "dist/publish-{{rid}}"
    dotnet publish apps/windows/ForgeCue.App/ForgeCue.App.csproj `
      -c Release `
      -p:Platform={{platform}} `
      -r {{rid}} `
      -p:SelfContained=true `
      -p:WindowsAppSDKSelfContained=true `
      -p:Version=$ver `
      -p:AssemblyVersion="$numericVer.0" `
      -p:FileVersion="$numericVer.0" `
      -o $outDir

    Copy-Item -Force LICENSE "$outDir/LICENSE"
    Copy-Item -Force THIRD_PARTY_NOTICES.md "$outDir/THIRD_PARTY_NOTICES.md"

    foreach ($required in @("ForgeCue.exe", "forgecue_cabi.dll", "ForgeCue.pri", "Assets/ForgeCue.ico", "Assets/ForgeCue-48.png", "LICENSE", "THIRD_PARTY_NOTICES.md")) {
      $p = Join-Path $outDir $required
      if (-not (Test-Path $p)) { throw "Published bundle missing required file: $p" }
    }

    # Verify all 12 MRT Core Resources.resw languages are compiled inside ForgeCue.pri
    $makePri = Get-ChildItem -Path "${env:ProgramFiles(x86)}\Windows Kits\10\bin" -Filter "makepri.exe" -Recurse -ErrorAction SilentlyContinue |
      Where-Object { $_.FullName -match '\\(arm64|x64)\\makepri\.exe$' } |
      Sort-Object FullName -Descending |
      Select-Object -First 1
    if ($makePri) {
      $priDump = Join-Path ([System.IO.Path]::GetTempPath()) "forgecue-pri-dump-{{rid}}.xml"
      try {
        & $makePri.FullName dump /if (Join-Path $outDir "ForgeCue.pri") /of $priDump /dt basic /o | Out-Null
        $dumpXml = Get-Content -Raw -Encoding utf8 $priDump
        foreach ($langTag in @("EN-US", "ZH-HANS", "ZH-HANT", "JA-JP", "KO-KR", "DE-DE", "FR-FR", "ES-ES", "PT-BR", "RU-RU", "IT-IT", "PL-PL")) {
          if ($dumpXml -notmatch [regex]::Escape("Language-$langTag")) {
            throw "ForgeCue.pri missing compiled MRT language qualifier Language-$langTag"
          }
        }
        if ($dumpXml -notmatch 'name="Settings_Title"') {
          throw "ForgeCue.pri missing compiled Resources.resw string table (Settings_Title)"
        }
        Write-Host "==> Verified all 12 MRT Core languages inside $outDir/ForgeCue.pri"
      } finally {
        Remove-Item -Force -ErrorAction SilentlyContinue $priDump
      }
    }

    $vpkDir = if ("{{vpk_out}}") { "{{vpk_out}}" } else { "dist/vpk-{{rid}}" }
    New-Item -ItemType Directory -Force -Path $vpkDir | Out-Null

    if ("{{download_prior}}" -eq "1") {
      try {
        vpk download github --repoUrl "https://github.com/KaranocaVe/forgecue" --token $env:GH_TOKEN -c {{rid}} -o $vpkDir
      } catch {
        Write-Host "No prior Velopack release on channel {{rid}} — building initial full package."
      }
    }

    vpk pack `
      -u ForgeCue `
      -v $ver `
      -p $outDir `
      -e ForgeCue.exe `
      -r {{rid}} `
      -c {{rid}} `
      -i apps/windows/ForgeCue.App/Assets/ForgeCue.ico `
      --packTitle "ForgeCue" `
      --packAuthors "KaranocaVe" `
      -o $vpkDir

    Get-ChildItem $vpkDir | Format-Table Name, Length
    foreach ($artifact in @(
      "ForgeCue-{{rid}}-Setup.exe",
      "ForgeCue-{{rid}}-Portable.zip",
      "releases.{{rid}}.json"
    )) {
      $full = Join-Path $vpkDir $artifact
      if (-not (Test-Path $full)) { throw "Expected Velopack output missing: $full" }
    }
    $nupkgs = Get-ChildItem $vpkDir -Filter "ForgeCue-$ver-{{rid}}-full.nupkg"
    if ($nupkgs.Count -lt 1) { throw "Expected Velopack full .nupkg missing in $vpkDir" }

# Stage curated Windows Velopack artifacts for GitHub Release upload
[group('windows')]
[windows]
[extension('.ps1')]
[private]
windows-stage-release rid version vpk_dir="" upload_dir="dist-upload":
    #!/usr/bin/env pwsh
    $ErrorActionPreference = "Stop"
    $ver = ("{{version}}" -replace '^v', '').Trim()
    $vpkDir = if ("{{vpk_dir}}") { "{{vpk_dir}}" } else { "dist/vpk-{{rid}}" }
    New-Item -ItemType Directory -Force -Path "{{upload_dir}}" | Out-Null
    foreach ($pattern in @(
      "ForgeCue-{{rid}}-Setup.exe",
      "ForgeCue-{{rid}}-Portable.zip",
      "ForgeCue-$ver-*.nupkg",
      "releases.{{rid}}.json",
      "RELEASES-{{rid}}",
      "assets.{{rid}}.json"
    )) {
      Get-ChildItem $vpkDir -Filter $pattern -ErrorAction SilentlyContinue | Copy-Item -Destination "{{upload_dir}}" -Force
    }
    Get-ChildItem "{{upload_dir}}" | Format-Table Name, Length

# Smoke-test Velopack Setup.exe silent install and Update.exe silent uninstall
[group('windows')]
[windows]
[extension('.ps1')]
windows-smoke-velopack rid setup_dir="":
    #!/usr/bin/env pwsh
    $ErrorActionPreference = "Stop"
    $setupDir = if ("{{setup_dir}}") { "{{setup_dir}}" } else { "dist/vpk-{{rid}}" }
    $setup = Join-Path $setupDir "ForgeCue-{{rid}}-Setup.exe"
    $installRoot = Join-Path $env:LOCALAPPDATA "ForgeCue"

    $proc = Start-Process -FilePath $setup -ArgumentList "--silent" -Wait -PassThru
    if ($proc.ExitCode -ne 0) { throw "Velopack Setup.exe --silent exited with code $($proc.ExitCode)" }

    foreach ($installed in @("Update.exe", "current/ForgeCue.exe", "current/ForgeCue.pri", "current/forgecue_cabi.dll", "current/sq.version")) {
      $p = Join-Path $installRoot $installed
      if (-not (Test-Path $p)) { throw "Installed Velopack layout missing expected file: $p" }
    }

    Get-Process -Name "ForgeCue" -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
    $uninst = Start-Process -FilePath (Join-Path $installRoot "Update.exe") -ArgumentList "--uninstall", "--silent" -Wait -PassThru
    if ($uninst.ExitCode -ne 0) { throw "Velopack Update.exe --uninstall --silent exited with code $($uninst.ExitCode)" }
    Start-Sleep -Seconds 2
    if (Test-Path (Join-Path $installRoot "current/ForgeCue.exe")) {
      throw "Velopack uninstall did not remove installed ForgeCue.exe"
    }

# Verify Windows WinGet 1.12.0 & Scoop manifests end-to-end on x64 CI runner
[group('windows')]
[windows]
[extension('.ps1')]
windows-verify-pkg-managers cli_exe="":
    #!/usr/bin/env pwsh
    $ErrorActionPreference = "Stop"
    $PSNativeCommandUseErrorActionPreference = $true
    $ver = (& "{{just_executable()}}" version).Trim()

    $cliPath = "{{cli_exe}}"
    if (-not $cliPath) {
      & "{{just_executable()}}" build-cli x86_64-pc-windows-msvc
      $targetRoot = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { "target" }
      $cliPath = Join-Path $targetRoot "x86_64-pc-windows-msvc/release/forgecue.exe"
    }
    if (-not (Test-Path $cliPath)) { throw "Expected CLI binary not found at $cliPath" }

    $staging = "dist/pkg-stage"
    New-Item -ItemType Directory -Force -Path $staging | Out-Null
    $cliZip = Join-Path $staging "forgecue-v$ver-x86_64-pc-windows-msvc.zip"
    Compress-Archive -Force `
      -Path $cliPath, "LICENSE", "THIRD_PARTY_NOTICES.md" `
      -DestinationPath $cliZip
    Copy-Item -Force "dist/vpk-win-x64/ForgeCue-win-x64-Setup.exe" "$staging/ForgeCue-win-x64-Setup.exe"
    Copy-Item -Force "dist/vpk-win-x64/ForgeCue-win-x64-Portable.zip" "$staging/ForgeCue-win-x64-Portable.zip"

    $sums = @()
    foreach ($f in Get-ChildItem $staging -File) {
      $h = (Get-FileHash -Algorithm SHA256 -Path $f.FullName).Hash.ToLowerInvariant()
      $sums += "$h  $($f.Name)"
    }
    $sumsFile = Join-Path $staging "SHA256SUMS.txt"
    Set-Content -Path $sumsFile -Value $sums -Encoding utf8

    & "{{just_executable()}}" generate-winget "$ver" "$sumsFile" "dist/winget-out" "" "1" "0"
    if (Get-Command winget -ErrorAction SilentlyContinue) {
      Write-Host "Runner winget version: $(winget --version)"
      foreach ($manifestDir in @(
        "dist/winget-out/manifests/k/KaranocaVe/ForgeCue/$ver",
        "dist/winget-out/manifests/k/KaranocaVe/ForgeCue/CLI/$ver"
      )) {
        $PSNativeCommandUseErrorActionPreference = $false
        $valOut = & winget validate --manifest $manifestDir 2>&1
        $valCode = $LASTEXITCODE
        $PSNativeCommandUseErrorActionPreference = $true
        $valOut | ForEach-Object { Write-Host $_ }
        if ($valCode -eq 0) {
          continue
        } elseif ($valCode -eq -1978335192 -and (($valOut -join "`n") -match 'Manifest validation succeeded with warnings') -and (($valOut -join "`n") -notmatch 'Manifest Error:')) {
          Write-Host "Accepted winget validate warning-only exit (0x8A150028) for $manifestDir"
        } else {
          throw "winget validate failed for $manifestDir with exit code $valCode"
        }
      }
    } else {
      Write-Host "winget CLI not preinstalled on runner; schema & structure verified via generator"
    }

    & "{{just_executable()}}" generate-scoop "$ver" "$sumsFile" "dist/scoop-out" "1" "0"
    foreach ($jf in @("dist/scoop-out/forgecue.json", "dist/scoop-out/forgecue-cli.json")) {
      $parsed = Get-Content -Raw $jf | ConvertFrom-Json
      if ($parsed.version -ne $ver) { throw "Scoop manifest version mismatch in $jf" }
    }
