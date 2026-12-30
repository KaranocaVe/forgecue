//! Built-in Velopack auto-updater integration for Linux GNOME AppImage builds.
//!
//! Strictly enforces `#![forbid(unsafe_code)]`. All synchronous network I/O (`ureq` inside
//! `velopack`) executes on Tokio's blocking thread pool via `tokio::task::spawn_blocking`,
//! `forgecue::Engine::shutdown` flushes SQLite WAL cleanly before restart, and UI callbacks
//! are marshaled back onto the GLib main loop.

use std::cell::RefCell;
use std::path::Path;
use std::sync::mpsc;

use forgecue::{AutomaticUpdates, Engine};
use gtk4::glib;
use tracing::{debug, info, warn};

use crate::i18n::{tr, tr_fmt};
use crate::runtime;
use crate::state::AppController;

const GITHUB_REPO_URL: &str = "https://github.com/KaranocaVe/forgecue";

/// Detected distribution / packaging source for the running ForgeCue GNOME binary.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum InstallSource {
    VelopackAppImage,
    Flatpak,
    Nix,
    SystemPackage,
    PortableArchive,
}

impl InstallSource {
    /// Returns `true` only when running from a Velopack-managed AppImage capable of self-updates.
    pub(crate) fn supports_self_update(self) -> bool {
        matches!(self, Self::VelopackAppImage)
    }

    /// Honest, user-facing label describing how this copy of ForgeCue was installed.
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::VelopackAppImage => "AppImage (Velopack)",
            Self::Flatpak => "Flatpak",
            Self::Nix => "Nix",
            Self::SystemPackage => tr("System Package"),
            Self::PortableArchive => tr("Portable Archive"),
        }
    }

    /// Secondary guidance explaining where updates come from for this install source.
    pub(crate) fn description(self) -> &'static str {
        match self {
            Self::VelopackAppImage => tr("Ready to check for AppImage updates via GitHub Releases"),
            Self::Flatpak => tr("Updates are managed by Flatpak"),
            Self::Nix => tr("Updates are managed by Nix"),
            Self::SystemPackage => tr("Updates are managed by your distribution package manager"),
            Self::PortableArchive => tr("Download newer releases manually from GitHub Releases"),
        }
    }
}

/// Cached update metadata discovered during startup or manual checks on the GLib main thread.
#[derive(Debug, Clone)]
pub(crate) struct CachedUpdate {
    pub(crate) info: velopack::UpdateInfo,
    pub(crate) downloaded: bool,
}

enum PreparedUpdate {
    PendingAsset(Box<velopack::VelopackAsset>),
    DownloadedInfo(Box<velopack::UpdateInfo>),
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
pub(crate) fn detect_install_source() -> InstallSource {
    if create_update_manager().is_ok() {
        return InstallSource::VelopackAppImage;
    }
    let has_flatpak = Path::new("/.flatpak-info").exists();
    let exe_path = std::env::current_exe().ok();
    classify_non_velopack_source(has_flatpak, exe_path.as_deref())
}

/// Return the currently cached update (if any) discovered in this session.
pub(crate) fn cached_update() -> Option<CachedUpdate> {
    CACHED_UPDATE.with(|slot| slot.borrow().clone())
}

/// Format a version tag cleanly with a single leading `v`.
pub(crate) fn format_version_tag(version: &str) -> String {
    format!("v{}", version.trim_start_matches('v'))
}

/// Check GitHub Releases for a newer Velopack AppImage on a background thread.
///
/// Delivers `Ok(Some(version))` when a newer version is available, `Ok(None)` when already up to
/// date, or `Err(message)` on failure, strictly on the GLib main loop.
pub(crate) fn check_for_updates<F>(on_done: F)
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
                Err(err) => Err(tr_fmt(
                    tr("Update check task failed: {error}"),
                    &[("error", &err.to_string())],
                )),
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

fn prepare_update_blocking(
    cached: Option<CachedUpdate>,
    std_tx: mpsc::Sender<i16>,
) -> Result<PreparedUpdate, String> {
    let um = create_update_manager().map_err(|err| err.to_string())?;
    let (info, already_downloaded) = if let Some(cached) = cached {
        (cached.info, cached.downloaded)
    } else {
        if let Some(asset) = um.get_update_pending_restart() {
            let _ = std_tx.send(100);
            drop(std_tx);
            return Ok(PreparedUpdate::PendingAsset(Box::new(asset)));
        }
        match um.check_for_updates().map_err(|err| err.to_string())? {
            velopack::UpdateCheck::UpdateAvailable(info) => (*info, false),
            velopack::UpdateCheck::NoUpdateAvailable | velopack::UpdateCheck::RemoteIsEmpty => {
                return Err(tr("No update available").to_string());
            }
        }
    };

    if !already_downloaded {
        um.download_updates(&info, Some(std_tx.clone()))
            .map_err(|err| err.to_string())?;
    }
    let _ = std_tx.send(100);
    drop(std_tx);
    Ok(PreparedUpdate::DownloadedInfo(Box::new(info)))
}

fn apply_prepared_update_blocking(prepared: PreparedUpdate) -> Result<(), String> {
    let um = create_update_manager().map_err(|err| err.to_string())?;
    match prepared {
        PreparedUpdate::PendingAsset(asset) => um
            .apply_updates_and_restart(&*asset)
            .map_err(|err| err.to_string()),
        PreparedUpdate::DownloadedInfo(info) => um
            .apply_updates_and_restart(&*info)
            .map_err(|err| err.to_string()),
    }
}

/// Download the pending (or freshly checked) Velopack update on a background thread,
/// gracefully shut down `engine` so SQLite WAL flushes and in-flight syncs terminate cleanly,
/// and then invoke `apply_updates_and_restart`.
///
/// `on_progress` receives download percentage updates (`0..=100`) on the GLib main loop.
/// `on_error` is called on the GLib main loop if checking, downloading, or launching the updater
/// fails.
pub(crate) fn download_and_apply_update<P, E>(engine: Engine, on_progress: P, on_error: E)
where
    P: Fn(i16) + 'static,
    E: FnOnce(String) + 'static,
{
    let cached = CACHED_UPDATE.with(|slot| slot.borrow().clone());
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
            let prepared =
                match tokio::task::spawn_blocking(move || prepare_update_blocking(cached, std_tx))
                    .await
                {
                    Ok(Ok(prepared)) => prepared,
                    Ok(Err(err)) => return Err(err),
                    Err(err) => {
                        return Err(tr_fmt(
                            tr("Update download task failed: {error}"),
                            &[("error", &err.to_string())],
                        ));
                    }
                };

            // Gracefully flush SQLite WAL and stop active syncs before Velopack restarts the app.
            if let Err(err) = engine.shutdown().await {
                warn!(
                    error = %err,
                    "failed to shut down ForgeCue Engine cleanly before updater restart"
                );
            }

            let apply_res =
                match tokio::task::spawn_blocking(move || apply_prepared_update_blocking(prepared))
                    .await
                {
                    Ok(res) => res,
                    Err(err) => Err(err.to_string()),
                };

            apply_res.map_err(|err| {
                tr_fmt(
                    tr("Failed to apply update ({error}). Background sync has stopped — please restart ForgeCue."),
                    &[("error", &err)],
                )
            })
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
pub(crate) fn run_startup_check(controller: AppController) {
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
        AutomaticUpdates::Default => run_default_startup_check(controller, show_notifications),
        AutomaticUpdates::Enabled => {
            run_auto_download_startup_check(controller, show_notifications);
        }
        _ => {}
    }
}

fn run_default_startup_check(controller: AppController, show_notifications: bool) {
    check_for_updates(move |res| match res {
        Ok(Some(version)) => {
            info!(version = %version, "ForgeCue update available");
            if show_notifications {
                let tag = format_version_tag(&version);
                let msg = tr_fmt(
                    tr("ForgeCue {version} is available — update in Preferences → Advanced"),
                    &[("version", &tag)],
                );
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

fn run_auto_download_startup_check(controller: AppController, show_notifications: bool) {
    runtime::run_on_tokio_then_glib(
        async move {
            let join =
                tokio::task::spawn_blocking(|| -> Result<Option<velopack::UpdateInfo>, String> {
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
                })
                .await;

            match join {
                Ok(res) => res,
                Err(err) => Err(tr_fmt(
                    tr("Automatic update task failed: {error}"),
                    &[("error", &err.to_string())],
                )),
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
                    let msg = tr_fmt(
                        tr(
                            "ForgeCue {version} downloaded — restart in Preferences → Advanced to apply",
                        ),
                        &[("version", &tag)],
                    );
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
