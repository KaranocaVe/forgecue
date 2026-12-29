//! Multi-platform GitHub Release notes generator with `CHANGELOG.md` extraction.

use std::env;
use std::fs::{self, OpenOptions};
use std::io::Write as _;
use std::path::{Path, PathBuf};

use clap::Args;

use crate::checksums::{normalize_version, parse_bool_flag};

#[derive(Debug, Args)]
pub(crate) struct ReleaseNotesArgs {
    #[arg(long)]
    pub tag: String,

    #[arg(long, default_value = "false", action = clap::ArgAction::Set, value_parser = parse_bool_flag)]
    pub notarized: bool,

    #[arg(long, default_value = "CHANGELOG.md")]
    pub changelog: PathBuf,
}

pub(crate) fn run(args: &ReleaseNotesArgs) -> Result<(), String> {
    let ver = normalize_version(&args.tag)?;
    let changelog_section = extract_changelog_section_from_file(&args.changelog, &ver)?;
    let body = render_release_notes(
        &args.tag,
        &ver,
        args.notarized,
        changelog_section.as_deref(),
    );

    if let Ok(gh_output) = env::var("GITHUB_OUTPUT") {
        let trimmed = gh_output.trim();
        if !trimmed.is_empty() {
            let mut file = OpenOptions::new()
                .create(true)
                .append(true)
                .open(trimmed)
                .map_err(|err| format!("failed to open GITHUB_OUTPUT {trimmed}: {err}"))?;
            writeln!(file, "body<<FORGECUE_RELEASE_NOTES_EOF")
                .and_then(|()| writeln!(file, "{body}"))
                .and_then(|()| writeln!(file, "FORGECUE_RELEASE_NOTES_EOF"))
                .map_err(|err| format!("failed to write GITHUB_OUTPUT: {err}"))?;
            return Ok(());
        }
    }

    println!("{body}");
    Ok(())
}

fn extract_changelog_section_from_file(path: &Path, ver: &str) -> Result<Option<String>, String> {
    if !path.is_file() {
        return Ok(None);
    }
    let text = fs::read_to_string(path)
        .map_err(|err| format!("failed to read {}: {err}", path.display()))?;
    Ok(extract_changelog_section(&text, ver))
}

/// Extract the body of the `## [v?<ver>]` / `## v?<ver>` section from `CHANGELOG.md`.
pub(crate) fn extract_changelog_section(changelog: &str, ver: &str) -> Option<String> {
    let mut collecting = false;
    let mut collected = Vec::new();

    for line in changelog.lines() {
        if let Some(heading) = line.strip_prefix("## ") {
            if collecting {
                break;
            }
            if heading_matches_version(heading.trim_start(), ver) {
                collecting = true;
            }
        } else if collecting {
            collected.push(line);
        }
    }

    let body = collected.join("\n").trim().to_string();
    if body.is_empty() { None } else { Some(body) }
}

fn heading_matches_version(heading: &str, ver: &str) -> bool {
    let candidates = [
        format!("[v{ver}]"),
        format!("[{ver}]"),
        format!("v{ver}"),
        ver.to_string(),
    ];
    for prefix in candidates {
        if let Some(rest) = heading.strip_prefix(&prefix) {
            match rest.chars().next() {
                None => return true,
                Some(c) if c.is_whitespace() || matches!(c, '(' | ']' | '—' | '-') => {
                    return true;
                }
                Some(_) => {}
            }
        }
    }
    false
}

/// Compose truthful multi-platform GitHub Release notes.
pub(crate) fn render_release_notes(
    tag: &str,
    ver: &str,
    notarized: bool,
    changelog_section: Option<&str>,
) -> String {
    let sign_note = if notarized {
        "This macOS release is **Developer ID signed and Apple notarized**."
    } else {
        "This macOS release is **ad-hoc signed** (`codesign --sign -`) with fixed Bundle ID `io.forgecue.app`, and auto-updates via **Sparkle 2** (Ed25519-verified `appcast.xml`). On first launch, drag `ForgeCue.app` to `/Applications` and run `xattr -dr com.apple.quarantine /Applications/ForgeCue.app` (or right-click → Open)."
    };

    let changelog_block = match changelog_section {
        Some(section) if !section.trim().is_empty() => format!("\n{}\n", section.trim()),
        _ => String::new(),
    };

    format!(
        r"### ForgeCue {tag}
{changelog_block}
#### macOS (Universal `arm64` + `x86_64`, macOS 15+, Liquid Glass on macOS 26+)
- **Direct Download (DMG only)**: `ForgeCue-{ver}-macos.dmg` — built-in **Sparkle 2** auto-updater via [`appcast.xml`](https://karanocave.github.io/forgecue/macos/appcast.xml)
- **Homebrew**:
  ```bash
  brew tap karanocave/forgecue
  brew install --cask forgecue
  brew install forgecue-cli
  ```
  > **Signing status:** {sign_note}

#### Windows 11 (`x64` & `arm64`, WinUI 3 / Fluent 2)
- **Installer (Velopack auto-updating)**: `ForgeCue-win-x64-Setup.exe`, `ForgeCue-win-arm64-Setup.exe`
- **Portable**: `ForgeCue-win-x64-Portable.zip`, `ForgeCue-win-arm64-Portable.zip`
- **Scoop**: `scoop bucket add forgecue https://github.com/KaranocaVe/scoop-forgecue && scoop install forgecue/forgecue`
- **WinGet**: `winget install KaranocaVe.ForgeCue` / `winget install KaranocaVe.ForgeCue.CLI` (subject to `microsoft/winget-pkgs` review)
  > **Signing status:** Windows executables are currently **unsigned** (no Authenticode certificate). If Windows Defender SmartScreen prompts on first launch, choose *More info → Run anyway*.

#### Linux (GNOME 48 GTK 4 / Libadwaita 1.7+, KDE Plasma 6 Qt 6 / Kirigami 6, & CLI)
- **Official Signed APT & RPM/DNF Repositories**: [https://karanocave.github.io/forgecue/](https://karanocave.github.io/forgecue/) (Ed25519 GPG key fingerprint `7C88 E682 2FC4 5B63 E2BF C2DC C08B E346 D70B 9BF4`)
- **Direct Packages**: `.deb` (Debian 13+ / Ubuntu 26.04+ GUI, Ubuntu 24.04+ CLI) and `.rpm` (Fedora 44+)
- **Self-Updating Velopack AppImages**: `ForgeCueGnome-linux-gnome-x64.AppImage`, `ForgeCueKde-linux-kde-x64.AppImage`
- **Nix Flake**: `nix run github:KaranocaVe/forgecue#forgecue-cli` (`#forgecue-gnome`, `#forgecue-kde`)
- **Portable Archives**: `forgecue-{tag}-*.tar.gz`, `forgecue-gnome-{ver}-linux-x86_64.tar.gz`, `forgecue-kde-{ver}-linux-x86_64.tar.gz`

#### Verification
- Checksums in `SHA256SUMS.txt`, unified Cargo dependency inventory in `cargo-metadata-sbom.json`, and GitHub build provenance attestation attached."
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_matching_changelog_section_without_prefix_collision() {
        let log = "\
# Changelog

## [0.6.40](https://example.invalid/0.6.40) (2026-12-30)

- Should not match 0.6.4

## [0.6.4](https://example.invalid/0.6.4) (2026-12-29)

### Features

- Unified bridge crate

## [0.6.3](https://example.invalid/0.6.3) (2026-12-20)

- Older release
";
        let extracted = extract_changelog_section(log, "0.6.4");
        assert_eq!(
            extracted.as_deref(),
            Some("### Features\n\n- Unified bridge crate")
        );
        assert_eq!(extract_changelog_section(log, "0.6.9"), None);
    }

    #[test]
    fn renders_notarized_and_adhoc_copy_truthfully() {
        let adhoc = render_release_notes("v0.6.4", "0.6.4", false, Some("- Added feature"));
        assert!(adhoc.contains("### ForgeCue v0.6.4"));
        assert!(adhoc.contains("- Added feature"));
        assert!(adhoc.contains("**ad-hoc signed**"));
        assert!(adhoc.contains("ForgeCue-0.6.4-macos.dmg"));

        let notarized = render_release_notes("v0.6.4", "0.6.4", true, None);
        assert!(notarized.contains("**Developer ID signed and Apple notarized**"));
        assert!(!notarized.contains("com.apple.quarantine"));
    }
}
