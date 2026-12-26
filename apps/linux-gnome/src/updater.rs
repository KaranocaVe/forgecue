//! Built-in Velopack auto-updater integration for Linux GNOME AppImage builds.
//!
//! Strictly enforces `#![forbid(unsafe_code)]`. All synchronous network I/O (`ureq` inside
//! `velopack`) executes on Tokio's blocking thread pool via `tokio::task::spawn_blocking`,
//! and UI callbacks are marshaled back onto the GLib main loop.

use std::cell::RefCell;
use std::path::Path;
use std::sync::mpsc;

use forgecue::{AutomaticUpdates, Language};
use gtk4::glib;
use tracing::{debug, info, warn};

use crate::i18n::{self, tr};
use crate::runtime;
use crate::state::AppController;

const GITHUB_REPO_URL: &str = "https://github.com/KaranocaVe/forgecue";

/// Detected distribution / packaging source for the running ForgeCue GNOME binary.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstallSource {
    VelopackAppImage,
    Flatpak,
    Nix,
    SystemPackage,
    PortableArchive,
}

impl InstallSource {
    /// Returns `true` only when running from a Velopack-managed AppImage capable of self-updates.
    pub fn supports_self_update(self) -> bool {
        matches!(self, Self::VelopackAppImage)
    }

    /// Honest, user-facing label describing how this copy of ForgeCue was installed.
    pub fn label(self) -> &'static str {
        match self {
            Self::VelopackAppImage => tr("AppImage (Velopack)", "AppImage (Velopack)"),
            Self::Flatpak => tr("Flatpak", "Flatpak"),
            Self::Nix => tr("Nix", "Nix"),
            Self::SystemPackage => tr("System Package", "系统软件包"),
            Self::PortableArchive => tr("Portable Archive", "便携压缩包"),
        }
    }

    /// Secondary guidance explaining where updates come from for this install source.
    pub fn description(self) -> &'static str {
        match self {
            Self::VelopackAppImage => tr(
                "Ready to check for AppImage updates via GitHub Releases",
                "可通过 GitHub Releases 检查 AppImage 更新",
            ),
            Self::Flatpak => tr("Updates are managed by Flatpak", "更新由 Flatpak 管理"),
            Self::Nix => tr("Updates are managed by Nix", "更新由 Nix 管理"),
            Self::SystemPackage => tr(
                "Updates are managed by your distribution package manager",
                "更新由系统包管理器管理",
            ),
            Self::PortableArchive => tr(
                "Download newer releases manually from GitHub Releases",
                "请从 GitHub Releases 手动下载新版本",
            ),
        }
    }
}

/// Cached update metadata discovered during startup or manual checks on the GLib main thread.
#[derive(Debug, Clone)]
pub struct CachedUpdate {
    pub info: velopack::UpdateInfo,
    pub downloaded: bool,
}

thread_local! {
    static CACHED_UPDATE: RefCell<Option<CachedUpdate>> = const { RefCell::new(None) };
}

fn create_update_manager() -> Result<velopack::UpdateManager, velopack::Error> {
    let source = velopack::sources::GithubSource::new(GITHUB_REPO_URL, None, false);
    velopack::UpdateManager::new(source, None, None)
}

fn classify_non_velopack_source(has_flatpak_info: bool, exe_path: Option<&Path>) -> InstallSource {
    if has_flatpak_info {
        return InstallSource::Flatpak;
    }
    if let Some(path) = exe_path {
        if path.starts_with("/nix/store") {
            return InstallSource::Nix;
        }
        if path.starts_with("/usr") {
            return InstallSource::SystemPackage;
        }
    }
    InstallSource::PortableArchive
}

/// Detect the active installation source for this running binary.
pub fn detect_install_source() -> InstallSource {
    if create_update_manager().is_ok() {
        return InstallSource::VelopackAppImage;
    }
    let has_flatpak = Path::new("/.flatpak-info").exists();
    let exe_path = std::env::current_exe().ok();
    classify_non_velopack_source(has_flatpak, exe_path.as_deref())
}

/// Return the currently cached update (if any) discovered in this session.
pub fn cached_update() -> Option<CachedUpdate> {
    CACHED_UPDATE.with(|slot| slot.borrow().clone())
}

/// Format a version tag cleanly with a single leading `v`.
pub fn format_version_tag(version: &str) -> String {
    format!("v{}", version.trim_start_matches('v'))
}

/// Check GitHub Releases for a newer Velopack AppImage on a background thread.
///
/// Delivers `Ok(Some(version))` when a newer version is available, `Ok(None)` when already up to
/// date, or `Err(message)` on failure, strictly on the GLib main loop.
pub fn check_for_updates<F>(on_done: F)
where
    F: FnOnce(Result<Option<String>, String>) + 'static,
{
    runtime::run_on_tokio_then_glib(
        async move {
            let join =
                tokio::task::spawn_blocking(|| -> Result<Option<velopack::UpdateInfo>, String> {
                    let um = create_update_manager().map_err(|err| err.to_string())?;
                    match um.check_for_updates() {
                        Ok(velopack::UpdateCheck::UpdateAvailable(info)) => Ok(Some(*info)),
                        Ok(
                            velopack::UpdateCheck::NoUpdateAvailable
                            | velopack::UpdateCheck::RemoteIsEmpty,
                        ) => Ok(None),
                        Err(err) => Err(err.to_string()),
                    }
                })
                .await;

            match join {
                Ok(res) => res,
                Err(err) => Err(format!("Update check task failed: {err}")),
            }
        },
        move |res| match res {
            Ok(Some(info)) => {
                let version = info.TargetFullRelease.Version.clone();
                let already_downloaded = CACHED_UPDATE.with(|slot| {
                    slot.borrow().as_ref().is_some_and(|cached| {
                        cached.downloaded && cached.info.TargetFullRelease.Version == version
                    })
                });
                CACHED_UPDATE.with(|slot| {
                    *slot.borrow_mut() = Some(CachedUpdate {
                        info,
                        downloaded: already_downloaded,
                    });
                });
                on_done(Ok(Some(version)));
            }
            Ok(None) => {
                CACHED_UPDATE.with(|slot| {
                    *slot.borrow_mut() = None;
                });
                on_done(Ok(None));
            }
            Err(err) => on_done(Err(err)),
        },
    );
}

/// Download the pending (or freshly checked) Velopack update on a background thread and invoke
/// `apply_updates_and_restart`.
///
/// `on_progress` receives download percentage updates (`0..=100`) on the GLib main loop.
/// `on_error` is called on the GLib main loop if checking, downloading, or launching the updater
/// fails.
pub fn download_and_apply_update<P, E>(on_progress: P, on_error: E)
where
    P: Fn(i16) + 'static,
    E: FnOnce(String) + 'static,
{
    let cached_info = CACHED_UPDATE.with(|slot| slot.borrow().as_ref().map(|c| c.info.clone()));
    let (std_tx, std_rx) = mpsc::channel::<i16>();
    let (prog_tx, prog_rx) = async_channel::bounded::<i16>(64);

    // Bridge synchronous Velopack progress ticks onto the GLib main loop.
    runtime::runtime().spawn_blocking(move || {
        let mut last = -1_i16;
        while let Ok(pct) = std_rx.recv() {
            let clamped = pct.clamp(0, 100);
            if clamped != last {
                last = clamped;
                let _ = prog_tx.try_send(clamped);
            }
        }
    });

    glib::spawn_future_local(async move {
        while let Ok(pct) = prog_rx.recv().await {
            on_progress(pct);
        }
    });

    runtime::run_on_tokio_then_glib(
        async move {
            let join = tokio::task::spawn_blocking(move || -> Result<(), String> {
                let um = create_update_manager().map_err(|err| err.to_string())?;
                let info = match cached_info {
                    Some(info) => info,
                    None => {
                        if let Some(asset) = um.get_update_pending_restart() {
                            let _ = std_tx.send(100);
                            drop(std_tx);
                            return um
                                .apply_updates_and_restart(&asset)
                                .map_err(|err| err.to_string());
                        }
                        match um.check_for_updates().map_err(|err| err.to_string())? {
                            velopack::UpdateCheck::UpdateAvailable(info) => *info,
                            velopack::UpdateCheck::NoUpdateAvailable
                            | velopack::UpdateCheck::RemoteIsEmpty => {
                                return Err("No update available".to_string());
                            }
                        }
                    }
                };

                um.download_updates(&info, Some(std_tx.clone()))
                    .map_err(|err| err.to_string())?;
                let _ = std_tx.send(100);
                drop(std_tx);
                um.apply_updates_and_restart(&info)
                    .map_err(|err| err.to_string())
            })
            .await;

            match join {
                Ok(res) => res,
                Err(err) => Err(format!("Update download task failed: {err}")),
            }
        },
        move |res| {
            if let Err(err) = res {
                warn!(error = %err, "Velopack update download/apply failed");
                on_error(err);
            }
        },
    );
}

/// Run the startup auto-update check respecting `config.platform.automatic_updates` and
/// `config.platform.show_update_notifications`.
///
/// - `Disabled`: skips update checks completely.
/// - `Default`: checks in the background and shows a toast if an update is available.
/// - `Enabled`: checks and downloads the update in the background, then shows a toast when ready
///   to restart (Velopack also auto-applies downloaded packages on next launch).
pub fn run_startup_check(controller: AppController) {
    if controller.is_demo_mode() {
        return;
    }

    let cfg = controller.engine().config().get();
    let policy = cfg.platform.automatic_updates;
    let show_notifications = cfg.platform.show_update_notifications;

    if matches!(policy, AutomaticUpdates::Disabled) {
        debug!("automatic updates disabled by user configuration");
        return;
    }

    if !detect_install_source().supports_self_update() {
        debug!("skipping Velopack startup check on non-Velopack installation");
        return;
    }

    match policy {
        AutomaticUpdates::Default => {
            check_for_updates(move |res| match res {
                Ok(Some(version)) => {
                    info!(version = %version, "ForgeCue update available");
                    if show_notifications {
                        let tag = format_version_tag(&version);
                        let msg = match i18n::current_language() {
                            Language::ZhHans => {
                                format!("发现新版本 ForgeCue {tag} — 请在偏好设置 → 高级中更新")
                            }
                            _ => format!(
                                "ForgeCue {tag} is available — update in Preferences → Advanced"
                            ),
                        };
                        controller.show_toast(&msg);
                    }
                }
                Ok(None) => {
                    debug!("ForgeCue is up to date");
                }
                Err(err) => {
                    debug!(error = %err, "startup Velopack update check failed");
                }
            });
        }
        AutomaticUpdates::Enabled => {
            runtime::run_on_tokio_then_glib(
                async move {
                    let join = tokio::task::spawn_blocking(
                        || -> Result<Option<velopack::UpdateInfo>, String> {
                            let um = create_update_manager().map_err(|err| err.to_string())?;
                            match um.check_for_updates().map_err(|err| err.to_string())? {
                                velopack::UpdateCheck::UpdateAvailable(info) => {
                                    um.download_updates(&info, None)
                                        .map_err(|err| err.to_string())?;
                                    Ok(Some(*info))
                                }
                                velopack::UpdateCheck::NoUpdateAvailable
                                | velopack::UpdateCheck::RemoteIsEmpty => Ok(None),
                            }
                        },
                    )
                    .await;

                    match join {
                        Ok(res) => res,
                        Err(err) => Err(format!("Automatic update task failed: {err}")),
                    }
                },
                move |res| match res {
                    Ok(Some(info)) => {
                        let version = info.TargetFullRelease.Version.clone();
                        info!(version = %version, "ForgeCue update downloaded and staged");
                        CACHED_UPDATE.with(|slot| {
                            *slot.borrow_mut() = Some(CachedUpdate {
                                info,
                                downloaded: true,
                            });
                        });
                        if show_notifications {
                            let tag = format_version_tag(&version);
                            let msg = match i18n::current_language() {
                                Language::ZhHans => format!(
                                    "ForgeCue {tag} 已下载就绪 — 请在偏好设置 → 高级中重启更新"
                                ),
                                _ => format!(
                                    "ForgeCue {tag} downloaded — restart in Preferences → Advanced to apply"
                                ),
                            };
                            controller.show_toast(&msg);
                        }
                    }
                    Ok(None) => {
                        debug!("ForgeCue is up to date");
                    }
                    Err(err) => {
                        debug!(error = %err, "automatic Velopack update check/download failed");
                    }
                },
            );
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn non_velopack_install_sources_are_classified_accurately() {
        assert_eq!(
            classify_non_velopack_source(true, Some(Path::new("/app/bin/forgecue-gnome"))),
            InstallSource::Flatpak
        );
        assert_eq!(
            classify_non_velopack_source(
                false,
                Some(Path::new("/nix/store/abc123-forgecue/bin/forgecue-gnome"))
            ),
            InstallSource::Nix
        );
        assert_eq!(
            classify_non_velopack_source(false, Some(Path::new("/usr/bin/forgecue-gnome"))),
            InstallSource::SystemPackage
        );
        assert_eq!(
            classify_non_velopack_source(
                false,
                Some(&PathBuf::from("/home/dev/Downloads/forgecue-gnome"))
            ),
            InstallSource::PortableArchive
        );
        assert_eq!(
            classify_non_velopack_source(false, None),
            InstallSource::PortableArchive
        );
    }

    #[test]
    fn self_update_is_only_enabled_for_velopack_appimage() {
        assert!(InstallSource::VelopackAppImage.supports_self_update());
        assert!(!InstallSource::Flatpak.supports_self_update());
        assert!(!InstallSource::Nix.supports_self_update());
        assert!(!InstallSource::SystemPackage.supports_self_update());
        assert!(!InstallSource::PortableArchive.supports_self_update());
    }

    #[test]
    fn version_tag_formats_without_duplicate_v_prefix() {
        assert_eq!(format_version_tag("0.6.0"), "v0.6.0");
        assert_eq!(format_version_tag("v0.6.0"), "v0.6.0");
    }
}
