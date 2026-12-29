//! Arch Linux AUR `PKGBUILD` and `.SRCINFO` generator for `forgecue-{cli,gnome,kde}-bin`.
//!
//! Both files are emitted from a single [`AurPackage`] metadata struct so `.SRCINFO` matches
//! `makepkg --printsrcinfo` byte-for-byte with zero manual duplication.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::path::Path;

use clap::Args;

use crate::checksums::{normalize_version, parse_checksums_file};

const REPO_URL: &str = "https://github.com/KaranocaVe/forgecue";
const MAINTAINER: &str = "ForgeCue Contributors <forgecue-packages@users.noreply.github.com>";

#[derive(Debug, Args)]
pub(crate) struct AurArgs {
    #[arg(long)]
    pub version: String,

    #[arg(long)]
    pub checksums: String,

    #[arg(long)]
    pub output: String,

    #[arg(long, default_value = "1")]
    pub pkgrel: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AurArchSource {
    pub arch: &'static str,
    pub filename: String,
    pub url: String,
    pub sha256: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AurPackage {
    pub pkgname: &'static str,
    pub upstream_ver: String,
    pub pkgver: String,
    pub pkgrel: u32,
    pub pkgdesc: &'static str,
    pub url: &'static str,
    pub licenses: &'static [&'static str],
    pub depends: &'static [&'static str],
    pub optdepends: &'static [&'static str],
    pub provides: &'static [&'static str],
    pub conflicts: &'static [&'static str],
    pub options: &'static [&'static str],
    pub sources: Vec<AurArchSource>,
    pub package_fn_body: &'static str,
}

impl AurPackage {
    /// Render the Arch Linux `PKGBUILD` file.
    pub(crate) fn render_pkgbuild(&self) -> String {
        let mut out = String::new();
        let _ = writeln!(out, "# Maintainer: {MAINTAINER}");
        let _ = writeln!(out, "pkgname={}", self.pkgname);
        let _ = writeln!(out, "_upstream_ver={}", self.upstream_ver);
        let _ = writeln!(out, "pkgver={}", self.pkgver);
        let _ = writeln!(out, "pkgrel={}", self.pkgrel);
        let _ = writeln!(out, "pkgdesc='{}'", self.pkgdesc);

        let arches: Vec<&str> = self.sources.iter().map(|s| s.arch).collect();
        write_bash_array(&mut out, "arch", &arches, false);
        let _ = writeln!(out, "url='{}'", self.url);
        write_bash_array(&mut out, "license", self.licenses, false);
        write_bash_array(&mut out, "depends", self.depends, self.depends.len() > 2);
        write_bash_array(
            &mut out,
            "optdepends",
            self.optdepends,
            self.optdepends.len() > 1,
        );
        write_bash_array(&mut out, "provides", self.provides, false);
        write_bash_array(&mut out, "conflicts", self.conflicts, false);
        write_bash_array(&mut out, "options", self.options, false);

        for src in &self.sources {
            let _ = writeln!(
                out,
                "source_{}=(\"{}::{}\")",
                src.arch, src.filename, src.url
            );
            let _ = writeln!(out, "sha256sums_{}=('{}')", src.arch, src.sha256);
        }

        let _ = writeln!(out);
        out.push_str(self.package_fn_body);
        if !out.ends_with('\n') {
            out.push('\n');
        }
        out
    }

    /// Render `.SRCINFO` matching `makepkg --printsrcinfo` byte-for-byte.
    pub(crate) fn render_srcinfo(&self) -> String {
        let mut out = String::new();
        let _ = writeln!(out, "pkgbase = {}", self.pkgname);
        let _ = writeln!(out, "\tpkgdesc = {}", self.pkgdesc);
        let _ = writeln!(out, "\tpkgver = {}", self.pkgver);
        let _ = writeln!(out, "\tpkgrel = {}", self.pkgrel);
        let _ = writeln!(out, "\turl = {}", self.url);
        for src in &self.sources {
            let _ = writeln!(out, "\tarch = {}", src.arch);
        }
        for lic in self.licenses {
            let _ = writeln!(out, "\tlicense = {lic}");
        }
        for dep in self.depends {
            let _ = writeln!(out, "\tdepends = {dep}");
        }
        for opt in self.optdepends {
            let _ = writeln!(out, "\toptdepends = {opt}");
        }
        for prov in self.provides {
            let _ = writeln!(out, "\tprovides = {prov}");
        }
        for conf in self.conflicts {
            let _ = writeln!(out, "\tconflicts = {conf}");
        }
        for opt in self.options {
            let _ = writeln!(out, "\toptions = {opt}");
        }
        for src in &self.sources {
            let _ = writeln!(out, "\tsource_{} = {}::{}", src.arch, src.filename, src.url);
            let _ = writeln!(out, "\tsha256sums_{} = {}", src.arch, src.sha256);
        }
        let _ = writeln!(out);
        let _ = writeln!(out, "pkgname = {}", self.pkgname);
        out
    }
}

fn write_bash_array(out: &mut String, name: &str, items: &[&str], multiline: bool) {
    if multiline {
        let _ = writeln!(out, "{name}=(");
        for item in items {
            let _ = writeln!(out, "  '{item}'");
        }
        let _ = writeln!(out, ")");
    } else {
        let quoted: Vec<String> = items.iter().map(|item| format!("'{item}'")).collect();
        let _ = writeln!(out, "{name}=({})", quoted.join(" "));
    }
}

pub(crate) fn run(args: &AurArgs) -> Result<(), String> {
    if args.pkgrel == 0 {
        return Err("pkgrel must be a positive integer".to_string());
    }
    let upstream_ver = normalize_version(&args.version)?;
    let checksums = parse_checksums_file(Path::new(&args.checksums))?;
    let packages = build_packages(&upstream_ver, args.pkgrel, &checksums)?;

    let out_root = Path::new(&args.output);
    fs::create_dir_all(out_root)
        .map_err(|err| format!("failed to create {}: {err}", out_root.display()))?;

    for pkg in &packages {
        let pkg_dir = out_root.join(pkg.pkgname);
        fs::create_dir_all(&pkg_dir)
            .map_err(|err| format!("failed to create {}: {err}", pkg_dir.display()))?;
        fs::write(pkg_dir.join("PKGBUILD"), pkg.render_pkgbuild())
            .map_err(|err| format!("failed to write {}/PKGBUILD: {err}", pkg_dir.display()))?;
        fs::write(pkg_dir.join(".SRCINFO"), pkg.render_srcinfo())
            .map_err(|err| format!("failed to write {}/.SRCINFO: {err}", pkg_dir.display()))?;
    }

    println!(
        "==> Generated AUR packages in {} (forgecue-{{cli,gnome,kde}}-bin)",
        out_root.display()
    );
    Ok(())
}

fn find_asset(
    checksums: &BTreeMap<String, String>,
    candidates: &[String],
    release_base: &str,
    arch: &'static str,
) -> Option<AurArchSource> {
    for candidate in candidates {
        if let Some(sha) = checksums.get(candidate) {
            return Some(AurArchSource {
                arch,
                filename: candidate.clone(),
                url: format!("{release_base}/{candidate}"),
                sha256: sha.clone(),
            });
        }
    }
    None
}

pub(crate) fn build_packages(
    upstream_ver: &str,
    pkgrel: u32,
    checksums: &BTreeMap<String, String>,
) -> Result<Vec<AurPackage>, String> {
    let tag = format!("v{upstream_ver}");
    let pkgver = upstream_ver.replace('-', ".");
    let release_base = format!("{REPO_URL}/releases/download/{tag}");

    let cli_x64 = find_asset(
        checksums,
        &[
            format!("forgecue-{tag}-x86_64-unknown-linux-gnu.tar.gz"),
            format!("forgecue-{upstream_ver}-x86_64-unknown-linux-gnu.tar.gz"),
        ],
        &release_base,
        "x86_64",
    )
    .ok_or_else(|| "missing x86_64 CLI tarball checksum".to_string())?;
    let mut cli_sources = vec![cli_x64];
    if let Some(arm64) = find_asset(
        checksums,
        &[
            format!("forgecue-{tag}-aarch64-unknown-linux-gnu.tar.gz"),
            format!("forgecue-{upstream_ver}-aarch64-unknown-linux-gnu.tar.gz"),
        ],
        &release_base,
        "aarch64",
    ) {
        cli_sources.push(arm64);
    }

    let gnome_x64 = find_asset(
        checksums,
        &[
            format!("forgecue-gnome-{upstream_ver}-linux-x86_64.tar.gz"),
            format!("forgecue-gnome-{tag}-linux-x86_64.tar.gz"),
        ],
        &release_base,
        "x86_64",
    )
    .ok_or_else(|| "missing x86_64 GNOME tarball checksum".to_string())?;
    let mut gnome_sources = vec![gnome_x64];
    if let Some(arm64) = find_asset(
        checksums,
        &[
            format!("forgecue-gnome-{upstream_ver}-linux-aarch64.tar.gz"),
            format!("forgecue-gnome-{tag}-linux-aarch64.tar.gz"),
        ],
        &release_base,
        "aarch64",
    ) {
        gnome_sources.push(arm64);
    }

    let kde_x64 = find_asset(
        checksums,
        &[
            format!("forgecue-kde-{upstream_ver}-linux-x86_64.tar.gz"),
            format!("forgecue-kde-{tag}-linux-x86_64.tar.gz"),
        ],
        &release_base,
        "x86_64",
    )
    .ok_or_else(|| "missing x86_64 KDE tarball checksum".to_string())?;
    let mut kde_sources = vec![kde_x64];
    if let Some(arm64) = find_asset(
        checksums,
        &[
            format!("forgecue-kde-{upstream_ver}-linux-aarch64.tar.gz"),
            format!("forgecue-kde-{tag}-linux-aarch64.tar.gz"),
        ],
        &release_base,
        "aarch64",
    ) {
        kde_sources.push(arm64);
    }

    Ok(vec![
        AurPackage {
            pkgname: "forgecue-cli-bin",
            upstream_ver: upstream_ver.to_string(),
            pkgver: pkgver.clone(),
            pkgrel,
            pkgdesc: "Unified multi-source developer notification CLI client (prebuilt binary)",
            url: REPO_URL,
            licenses: &["MIT"],
            depends: &["glibc", "libgcc"],
            optdepends: &["libsecret: system keyring credential storage via Secret Service"],
            provides: &["forgecue-cli"],
            conflicts: &["forgecue-cli"],
            options: &["!strip", "!debug"],
            sources: cli_sources,
            package_fn_body: CLI_PACKAGE_FN,
        },
        AurPackage {
            pkgname: "forgecue-gnome-bin",
            upstream_ver: upstream_ver.to_string(),
            pkgver: pkgver.clone(),
            pkgrel,
            pkgdesc: "Native GNOME (GTK 4 + Libadwaita) developer notification inbox (prebuilt binary)",
            url: REPO_URL,
            licenses: &["MIT"],
            depends: &[
                "glibc",
                "libgcc",
                "glib2",
                "gtk4",
                "libadwaita",
                "adwaita-icon-theme",
                "gsettings-desktop-schemas",
                "hicolor-icon-theme",
            ],
            optdepends: &[
                "gnome-keyring: Secret Service credential storage",
                "xdg-utils: open notification URLs in default browser",
            ],
            provides: &["forgecue-gnome"],
            conflicts: &["forgecue-gnome"],
            options: &["!strip", "!debug"],
            sources: gnome_sources,
            package_fn_body: GNOME_PACKAGE_FN,
        },
        AurPackage {
            pkgname: "forgecue-kde-bin",
            upstream_ver: upstream_ver.to_string(),
            pkgver,
            pkgrel,
            pkgdesc: "Native KDE Plasma 6 (Qt 6 + Kirigami 6) developer notification hub (prebuilt binary)",
            url: REPO_URL,
            licenses: &["MIT"],
            depends: &[
                "glibc",
                "libgcc",
                "libstdc++",
                "qt6-base",
                "qt6-declarative",
                "qt6-svg",
                "kirigami",
                "kirigami-addons",
                "kstatusnotifieritem",
                "knotifications",
                "kwindowsystem",
                "kiconthemes",
                "kcolorscheme",
                "ki18n",
                "kcoreaddons",
                "kconfig",
                "qqc2-desktop-style",
                "breeze-icons",
                "hicolor-icon-theme",
            ],
            optdepends: &[
                "breeze: native Breeze QStyle integration",
                "plasma-integration: KDE Plasma platform theme integration",
                "kwallet: Secret Service credential storage",
                "xdg-utils: open notification URLs in default browser",
            ],
            provides: &["forgecue-kde"],
            conflicts: &["forgecue-kde"],
            options: &["!strip", "!debug"],
            sources: kde_sources,
            package_fn_body: KDE_PACKAGE_FN,
        },
    ])
}

const CLI_PACKAGE_FN: &str = r#"package() {
  cd "${srcdir}"
  install -Dm755 forgecue "${pkgdir}/usr/bin/forgecue"

  install -dm755 \
    "${pkgdir}/usr/share/bash-completion/completions" \
    "${pkgdir}/usr/share/zsh/site-functions" \
    "${pkgdir}/usr/share/fish/vendor_completions.d"
  ./forgecue completions bash > "${pkgdir}/usr/share/bash-completion/completions/forgecue"
  ./forgecue completions zsh > "${pkgdir}/usr/share/zsh/site-functions/_forgecue"
  ./forgecue completions fish > "${pkgdir}/usr/share/fish/vendor_completions.d/forgecue.fish"

  install -Dm644 LICENSE "${pkgdir}/usr/share/licenses/${pkgname}/LICENSE"
  install -Dm644 THIRD_PARTY_NOTICES.md "${pkgdir}/usr/share/licenses/${pkgname}/THIRD_PARTY_NOTICES.md"
}
"#;

const GNOME_PACKAGE_FN: &str = r#"package() {
  cd "${srcdir}/forgecue-gnome-${_upstream_ver}-linux-${CARCH}"
  install -Dm755 bin/forgecue-gnome "${pkgdir}/usr/bin/forgecue-gnome"
  install -Dm644 share/applications/io.forgecue.Gnome.desktop \
    "${pkgdir}/usr/share/applications/io.forgecue.Gnome.desktop"
  install -Dm644 share/metainfo/io.forgecue.Gnome.metainfo.xml \
    "${pkgdir}/usr/share/metainfo/io.forgecue.Gnome.metainfo.xml"
  install -Dm644 share/icons/hicolor/scalable/apps/io.forgecue.Gnome.svg \
    "${pkgdir}/usr/share/icons/hicolor/scalable/apps/io.forgecue.Gnome.svg"
  if [[ -d share/locale ]]; then
    install -dm755 "${pkgdir}/usr/share/locale"
    cp -a share/locale/. "${pkgdir}/usr/share/locale/"
  fi
  install -Dm644 LICENSE "${pkgdir}/usr/share/licenses/${pkgname}/LICENSE"
  install -Dm644 THIRD_PARTY_NOTICES.md "${pkgdir}/usr/share/licenses/${pkgname}/THIRD_PARTY_NOTICES.md"
}
"#;

const KDE_PACKAGE_FN: &str = r#"package() {
  cd "${srcdir}/forgecue-kde-${_upstream_ver}-linux-${CARCH}"
  install -Dm755 bin/forgecue-kde "${pkgdir}/usr/bin/forgecue-kde"
  install -Dm755 lib/libforgecue_cabi.so "${pkgdir}/usr/lib/libforgecue_cabi.so"
  install -Dm644 share/applications/org.forgecue.kde.desktop \
    "${pkgdir}/usr/share/applications/org.forgecue.kde.desktop"
  install -Dm644 share/metainfo/org.forgecue.kde.metainfo.xml \
    "${pkgdir}/usr/share/metainfo/org.forgecue.kde.metainfo.xml"
  install -Dm644 share/knotifications6/forgecue.notifyrc \
    "${pkgdir}/usr/share/knotifications6/forgecue.notifyrc"
  install -Dm644 share/icons/hicolor/scalable/apps/org.forgecue.kde.svg \
    "${pkgdir}/usr/share/icons/hicolor/scalable/apps/org.forgecue.kde.svg"
  if [[ -d share/locale ]]; then
    install -dm755 "${pkgdir}/usr/share/locale"
    cp -a share/locale/. "${pkgdir}/usr/share/locale/"
  fi
  install -Dm644 LICENSE "${pkgdir}/usr/share/licenses/${pkgname}/LICENSE"
  install -Dm644 THIRD_PARTY_NOTICES.md "${pkgdir}/usr/share/licenses/${pkgname}/THIRD_PARTY_NOTICES.md"
}
"#;

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    fn sample_checksums(include_arm64: bool) -> BTreeMap<String, String> {
        let mut map = BTreeMap::new();
        map.insert(
            "forgecue-v0.6.4-x86_64-unknown-linux-gnu.tar.gz".to_string(),
            "1".repeat(64),
        );
        map.insert(
            "forgecue-gnome-0.6.4-linux-x86_64.tar.gz".to_string(),
            "2".repeat(64),
        );
        map.insert(
            "forgecue-kde-0.6.4-linux-x86_64.tar.gz".to_string(),
            "3".repeat(64),
        );
        if include_arm64 {
            map.insert(
                "forgecue-v0.6.4-aarch64-unknown-linux-gnu.tar.gz".to_string(),
                "4".repeat(64),
            );
            map.insert(
                "forgecue-gnome-0.6.4-linux-aarch64.tar.gz".to_string(),
                "5".repeat(64),
            );
            map.insert(
                "forgecue-kde-0.6.4-linux-aarch64.tar.gz".to_string(),
                "6".repeat(64),
            );
        }
        map
    }

    #[test]
    fn pkgbuild_and_srcinfo_maintain_exact_parity() -> Result<(), String> {
        for include_arm64 in [false, true] {
            let pkgs = build_packages("0.6.4", 1, &sample_checksums(include_arm64))?;
            assert_eq!(pkgs.len(), 3);
            for pkg in &pkgs {
                let pkgbuild = pkg.render_pkgbuild();
                let srcinfo = pkg.render_srcinfo();

                assert!(pkgbuild.contains(&format!("pkgname={}", pkg.pkgname)));
                assert!(srcinfo.starts_with(&format!("pkgbase = {}\n", pkg.pkgname)));
                assert!(srcinfo.ends_with(&format!("\npkgname = {}\n", pkg.pkgname)));

                for dep in pkg.depends {
                    assert!(pkgbuild.contains(&format!("'{dep}'")));
                    assert!(srcinfo.contains(&format!("\tdepends = {dep}\n")));
                }
                for opt in pkg.optdepends {
                    assert!(pkgbuild.contains(&format!("'{opt}'")));
                    assert!(srcinfo.contains(&format!("\toptdepends = {opt}\n")));
                }
                for src in &pkg.sources {
                    assert!(pkgbuild.contains(&format!("source_{}=(", src.arch)));
                    assert!(
                        pkgbuild.contains(&format!("sha256sums_{}=('{}')", src.arch, src.sha256))
                    );
                    assert!(srcinfo.contains(&format!(
                        "\tsource_{} = {}::{}\n\tsha256sums_{} = {}\n",
                        src.arch, src.filename, src.url, src.arch, src.sha256
                    )));
                    assert!(srcinfo.contains(&format!("\tarch = {}\n", src.arch)));
                }
            }
        }
        Ok(())
    }

    #[test]
    fn writes_all_three_aur_directories() -> Result<(), String> {
        let tmp = TempDir::new().map_err(|e| e.to_string())?;
        let sums = tmp.path().join("SHA256SUMS.txt");
        let mut content = String::new();
        for (file, sha) in sample_checksums(true) {
            let _ = writeln!(content, "{sha}  {file}");
        }
        fs::write(&sums, content).map_err(|e| e.to_string())?;

        let out = tmp.path().join("aur");
        run(&AurArgs {
            version: "v0.6.4".to_string(),
            checksums: sums.display().to_string(),
            output: out.display().to_string(),
            pkgrel: 1,
        })?;

        for name in ["forgecue-cli-bin", "forgecue-gnome-bin", "forgecue-kde-bin"] {
            assert!(out.join(name).join("PKGBUILD").is_file());
            assert!(out.join(name).join(".SRCINFO").is_file());
        }
        Ok(())
    }
}
