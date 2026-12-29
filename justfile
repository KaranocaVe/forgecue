set shell := ["bash", "-euo", "pipefail", "-c"]
set windows-shell := ["pwsh", "-NoLogo", "-NoProfile", "-Command"]

export VELOPACK_VERSION := env("VELOPACK_VERSION", "1.3.39-g8d2844f")

import 'just/rust.just'
import 'just/macos.just'
import 'just/windows.just'
import 'just/linux.just'
import 'just/packaging.just'
import 'just/release.just'

# Show available recipes grouped by domain
default:
    @{{just_executable()}} --list --unsorted

# Print canonical workspace version from Cargo.toml (strips comments safely)
[group('governance')]
[unix]
version:
    @awk -F'"' '/^version[[:space:]]*=[[:space:]]*"/ { print $2; exit }' Cargo.toml

# Print canonical workspace version from Cargo.toml (Windows)
[group('governance')]
[windows]
version:
    @if ((Get-Content -Raw Cargo.toml) -match '(?m)^version\s*=\s*"([^"]+)"') { Write-Output $Matches[1] } else { throw "Could not determine workspace version from Cargo.toml" }

# Verify required local toolchains
[group('governance')]
[unix]
setup:
    rustc --version
    cargo --version
    {{just_executable()}} --version
    @if command -v swift >/dev/null 2>&1; then swift --version; else echo "swift not found (only needed for macOS bindings/app)"; fi
    @if command -v dotnet >/dev/null 2>&1; then dotnet --version; else echo "dotnet not found (only needed for Windows tests/Velopack)"; fi

# Verify required local toolchains (Windows)
[group('governance')]
[windows]
setup:
    rustc --version
    cargo --version
    just --version
    dotnet --version

# Validate repository governance, manifests, cross-file versions, shellcheck, workflows, XML/JSON/YAML & l10n
[group('governance')]
check-repo:
    cargo run --quiet --locked -p xtask -- check-repo

# Validate native localization parity across macOS (.xcstrings), Windows (.resw), GNOME (.po), and KDE (.po) against Rust Core Language::ALL
[group('governance')]
check-l10n:
    cargo run --quiet --locked -p xtask -- check-l10n

# Restore project-scoped agent skills from skills-lock.json (gitignored locally)
[group('governance')]
skills-install:
    npx skills install
