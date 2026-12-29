//! Internal ForgeCue workspace automation tool invoked via `just`.

#![forbid(unsafe_code)]

mod appcast;
mod aur;
mod check_l10n;
mod check_repo;
mod checksums;
mod release_notes;
mod scoop;
mod sync_release_pr;
mod winget;
mod xml_util;

use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand};

#[derive(Debug, Parser)]
#[command(name = "xtask", about = "ForgeCue internal repository automation")]
struct Cli {
    /// Repository root directory (defaults to current working directory).
    #[arg(long, global = true, default_value = ".")]
    root: PathBuf,

    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Validate repository governance, manifests, cross-file versions, XML/JSON/YAML, shellcheck, actionlint, and l10n.
    CheckRepo,
    /// Validate 12-language native localization parity across macOS, Windows, GNOME, and KDE.
    CheckL10n,
    /// Generate WinGet 1.12.0 multi-file manifests for KaranocaVe.ForgeCue and KaranocaVe.ForgeCue.CLI.
    GenerateWinget(winget::WinGetArgs),
    /// Generate Scoop bucket manifests for forgecue and forgecue-cli.
    GenerateScoop(scoop::ScoopArgs),
    /// Generate Arch Linux AUR PKGBUILD and .SRCINFO files for forgecue-{cli,gnome,kde}-bin.
    GenerateAur(aur::AurArgs),
    /// Generate or merge Sparkle 2 macOS appcast.xml with Ed25519 signature verification.
    GenerateAppcast(appcast::AppcastArgs),
    /// Extract CHANGELOG.md section and compose truthful multi-platform GitHub Release notes.
    ReleaseNotes(release_notes::ReleaseNotesArgs),
    /// Extract Release Please PR branch or bump README versioned download URLs.
    SyncReleasePr(sync_release_pr::SyncReleasePrArgs),
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let result = match cli.command {
        Command::CheckRepo => check_repo::run(&cli.root),
        Command::CheckL10n => check_l10n::run(&cli.root),
        Command::GenerateWinget(ref args) => winget::run(args),
        Command::GenerateScoop(ref args) => scoop::run(args),
        Command::GenerateAur(ref args) => aur::run(args),
        Command::GenerateAppcast(ref args) => appcast::run(args),
        Command::ReleaseNotes(ref args) => release_notes::run(args),
        Command::SyncReleasePr(ref args) => sync_release_pr::run(args),
    };

    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("error: {err}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cli_parses_just_delegation_invocations() -> Result<(), String> {
        let winget = Cli::try_parse_from([
            "xtask",
            "generate-winget",
            "--version=0.6.4",
            "--checksums=",
            "--output=",
            "--release-date=2026-12-29",
            "--sample=1",
            "--dry-run=1",
            "--repo=KaranocaVe/forgecue",
        ])
        .map_err(|e| e.to_string())?;
        assert!(matches!(
            winget.command,
            Command::GenerateWinget(ref a) if a.sample && a.dry_run
        ));

        let scoop = Cli::try_parse_from([
            "xtask",
            "generate-scoop",
            "--version=0.6.4",
            "--checksums=",
            "--output=",
            "--sample=1",
            "--dry-run=0",
            "--repo=KaranocaVe/forgecue",
        ])
        .map_err(|e| e.to_string())?;
        assert!(matches!(
            scoop.command,
            Command::GenerateScoop(ref a) if a.sample && !a.dry_run
        ));

        let notes =
            Cli::try_parse_from(["xtask", "release-notes", "--tag=v0.6.4", "--notarized=true"])
                .map_err(|e| e.to_string())?;
        assert!(matches!(
            notes.command,
            Command::ReleaseNotes(ref a) if a.notarized
        ));
        Ok(())
    }
}
