//! Real-engine `--screenshot-demo <out_dir>` visual verification mode.
//!
//! Spins up the shared `forgecue-demo-server` (`DemoMockServer::start(DemoProfile::Gnome)`)
//! wired into a **REAL `forgecue::Engine`** (`EngineConfig::ephemeral()`):
//! - Built-in `GitHubAdapter` -> `with_github_api_base_override(handle.base_url())`
//! - Built-in `SentryAdapter` -> `{base_url}` (`/api/0/...`)
//! - Built-in `GotifyAdapter` -> `{base_url}/gotify` (`/gotify/...`)
//! - Built-in `FeedAdapter`   -> `{base_url}/releases.atom`
//!
//! Renders and writes 25 deterministic PNG screenshots via GTK 4's `WidgetPaintable` +
//! `gtk4::Snapshot` + `native.renderer().render_texture(...)`, covering Light/Dark themes,
//! Desktop/Narrow adaptive layouts, all Preferences tabs & subpages, Add Account Step 1 & Step 2
//! auth modes, View Options popover, Keyboard Shortcuts, and Simplified Chinese (`zh-Hans`).

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use forgecue::{
    Engine, EngineConfig, ForgeKind, Language, Notification, SearchToken, SecretToken, Url,
};
use forgecue_demo_server::{DemoMockServer, DemoProfile, DemoServerHandle};
use gtk4::glib;
use gtk4::prelude::*;
use libadwaita as adw;
use libadwaita::prelude::*;
use tracing::{error, info};

use crate::i18n;
use crate::runtime;
use crate::state::AppController;
use crate::views::preferences::push_account_detail_for_demo;
use crate::window::ForgeCueWindow;

/// Execute `--screenshot-demo <out_dir>` inside an active `adw::Application`.
pub(crate) fn run_screenshot_demo(app: &adw::Application, out_dir: PathBuf) {
    if let Err(err) = fs::create_dir_all(&out_dir) {
        error!(error = %err, dir = %out_dir.display(), "failed to create screenshot output directory");
        app.quit();
        return;
    }

    // Disable GTK animations so dialog sheets, split views, and theme switches settle instantaneously.
    if let Some(settings) = gtk4::Settings::default() {
        settings.set_gtk_enable_animations(false);
    }

    let hold_guard = app.hold();
    let app_clone = app.clone();
    runtime::run_on_tokio_then_glib(async move { bootstrap_demo_engine().await }, move |res| {
        match res {
            Ok((engine, server_handle, pr_composite_key, gotify_composite_key)) => {
                glib::spawn_future_local(async move {
                    let _hold = hold_guard;
                    if let Err(err) = capture_all_screenshots(
                        &app_clone,
                        engine.clone(),
                        &out_dir,
                        &pr_composite_key,
                        &gotify_composite_key,
                    )
                    .await
                    {
                        error!(error = %err, "screenshot demo capture failed");
                    }
                    let eng_shutdown = engine.clone();
                    let (tx, rx) = async_channel::bounded::<()>(1);
                    runtime::spawn(async move {
                        let _ = eng_shutdown.shutdown().await;
                        server_handle.shutdown().await;
                        let _ = tx.send(()).await;
                    });
                    let _ = rx.recv().await;
                    app_clone.quit();
                });
            }
            Err(err) => {
                drop(hold_guard);
                error!(error = %err, "failed to bootstrap real demo engine");
                app_clone.quit();
            }
        }
    });
}

async fn modify_demo_config<F>(engine: &Engine, mutate: F)
where
    F: FnOnce(&mut forgecue::ForgeCueConfig) + Send + 'static,
{
    let eng = engine.clone();
    let _ = runtime::run_on_tokio(async move { eng.config().modify(mutate).await }).await;
}

async fn capture_all_screenshots(
    app: &adw::Application,
    engine: Engine,
    out_dir: &Path,
    pr_composite_key: &str,
    gotify_composite_key: &str,
) -> Result<(), String> {
    let style_mgr = adw::StyleManager::default();

    // Ensure deterministic English locale for primary captures regardless of host $LANG.
    modify_demo_config(&engine, |c| c.ui.language = Some(Language::En)).await;
    i18n::set_language(Some(Language::En));

    style_mgr.set_color_scheme(adw::ColorScheme::ForceLight);
    let controller = AppController::new_for_demo(engine.clone(), app.clone());
    controller.select_notification(Some(pr_composite_key.to_string()), false);
    let main_win = ForgeCueWindow::build(&controller, 1280, 820);
    main_win.window.present();

    capture_desktop_inbox_and_gotify(
        &style_mgr,
        &controller,
        &main_win,
        out_dir,
        pr_composite_key,
        gotify_composite_key,
    )
    .await?;
    capture_preferences_dialogs(&style_mgr, &engine, &controller, &main_win, out_dir).await?;
    capture_add_account_dialogs(&style_mgr, &main_win, out_dir).await?;
    main_win.window.close();
    settle_ui(140).await;

    capture_narrow_screenshots(&style_mgr, app, &engine, out_dir, pr_composite_key).await?;
    capture_zh_hans_screenshots(&style_mgr, app, engine, out_dir, pr_composite_key).await?;

    Ok(())
}

async fn capture_desktop_inbox_and_gotify(
    style_mgr: &adw::StyleManager,
    controller: &AppController,
    main_win: &ForgeCueWindow,
    out_dir: &Path,
    pr_composite_key: &str,
    gotify_composite_key: &str,
) -> Result<(), String> {
    settle_ui(380).await;
    capture_window_png(&main_win.window, &out_dir.join("gnome-inbox-light.png"))?;
    info!("saved gnome-inbox-light.png");

    style_mgr.set_color_scheme(adw::ColorScheme::ForceDark);
    settle_ui(320).await;
    capture_window_png(&main_win.window, &out_dir.join("gnome-inbox-dark.png"))?;
    info!("saved gnome-inbox-dark.png");

    style_mgr.set_color_scheme(adw::ColorScheme::ForceLight);
    controller.select_notification(Some(gotify_composite_key.to_string()), false);
    settle_ui(300).await;
    capture_window_png(&main_win.window, &out_dir.join("gnome-gotify-light.png"))?;
    info!("saved gnome-gotify-light.png");

    style_mgr.set_color_scheme(adw::ColorScheme::ForceDark);
    settle_ui(280).await;
    capture_window_png(&main_win.window, &out_dir.join("gnome-gotify-dark.png"))?;
    info!("saved gnome-gotify-dark.png");

    controller.select_notification(Some(pr_composite_key.to_string()), false);
    style_mgr.set_color_scheme(adw::ColorScheme::ForceLight);
    settle_ui(220).await;

    main_win.show_view_options();
    settle_ui(260).await;
    capture_window_with_popover_png(
        &main_win.window,
        main_win.view_options_button(),
        main_win.view_options_popover(),
        &out_dir.join("gnome-view-options-popover-light.png"),
    )?;
    info!("saved gnome-view-options-popover-light.png");
    main_win.hide_view_options();
    settle_ui(160).await;

    style_mgr.set_color_scheme(adw::ColorScheme::ForceDark);
    let shortcuts_dlg = main_win.present_shortcuts();
    settle_ui(300).await;
    capture_window_png(&main_win.window, &out_dir.join("gnome-shortcuts-dark.png"))?;
    info!("saved gnome-shortcuts-dark.png");
    shortcuts_dlg.close();
    settle_ui(160).await;
    Ok(())
}

async fn capture_preferences_dialogs(
    style_mgr: &adw::StyleManager,
    engine: &Engine,
    controller: &AppController,
    main_win: &ForgeCueWindow,
    out_dir: &Path,
) -> Result<(), String> {
    style_mgr.set_color_scheme(adw::ColorScheme::ForceLight);
    let prefs_dlg = main_win.present_preferences();
    settle_ui(340).await;
    capture_window_png(
        &main_win.window,
        &out_dir.join("gnome-preferences-light.png"),
    )?;
    info!("saved gnome-preferences-light.png");

    style_mgr.set_color_scheme(adw::ColorScheme::ForceDark);
    settle_ui(280).await;
    capture_window_png(
        &main_win.window,
        &out_dir.join("gnome-preferences-dark.png"),
    )?;
    info!("saved gnome-preferences-dark.png");

    style_mgr.set_color_scheme(adw::ColorScheme::ForceLight);
    prefs_dlg.set_visible_page_name("accounts");
    settle_ui(260).await;
    capture_window_png(
        &main_win.window,
        &out_dir.join("gnome-preferences-accounts-light.png"),
    )?;
    info!("saved gnome-preferences-accounts-light.png");

    if let Some(gh_acct) = engine
        .accounts()
        .list()
        .into_iter()
        .find(|a| a.forge == ForgeKind::GitHub)
    {
        style_mgr.set_color_scheme(adw::ColorScheme::ForceDark);
        push_account_detail_for_demo(&prefs_dlg, controller.clone(), &gh_acct);
        settle_ui(280).await;
        capture_window_png(
            &main_win.window,
            &out_dir.join("gnome-preferences-account-detail-dark.png"),
        )?;
        info!("saved gnome-preferences-account-detail-dark.png");
        prefs_dlg.pop_subpage();
        settle_ui(160).await;
    }

    style_mgr.set_color_scheme(adw::ColorScheme::ForceLight);
    prefs_dlg.set_visible_page_name("advanced");
    settle_ui(260).await;
    capture_window_png(
        &main_win.window,
        &out_dir.join("gnome-preferences-advanced-light.png"),
    )?;
    info!("saved gnome-preferences-advanced-light.png");
    prefs_dlg.close();
    settle_ui(180).await;

    modify_demo_config(engine, |c| {
        if let Ok(tok) = SearchToken::parse("org:academia") {
            c.filters.include_search_tokens.push(tok);
        }
        if let Ok(tok) = SearchToken::parse("author:dependabot") {
            c.filters.exclude_search_tokens.push(tok);
        }
    })
    .await;
    style_mgr.set_color_scheme(adw::ColorScheme::ForceLight);
    let filters_dlg = main_win.present_preferences();
    filters_dlg.set_visible_page_name("filters");
    settle_ui(320).await;
    capture_window_png(
        &main_win.window,
        &out_dir.join("gnome-preferences-filters-light.png"),
    )?;
    info!("saved gnome-preferences-filters-light.png");

    style_mgr.set_color_scheme(adw::ColorScheme::ForceDark);
    settle_ui(280).await;
    capture_window_png(
        &main_win.window,
        &out_dir.join("gnome-preferences-filters-dark.png"),
    )?;
    info!("saved gnome-preferences-filters-dark.png");
    filters_dlg.close();
    settle_ui(160).await;

    modify_demo_config(engine, |c| {
        c.filters.include_search_tokens.clear();
        c.filters.exclude_search_tokens.clear();
    })
    .await;
    controller.notify_listeners();
    settle_ui(160).await;
    Ok(())
}

async fn capture_add_account_dialogs(
    style_mgr: &adw::StyleManager,
    main_win: &ForgeCueWindow,
    out_dir: &Path,
) -> Result<(), String> {
    style_mgr.set_color_scheme(adw::ColorScheme::ForceLight);
    let add_dlg = main_win.present_add_account();
    settle_ui(340).await;
    capture_window_png(
        &main_win.window,
        &out_dir.join("gnome-add-account-light.png"),
    )?;
    info!("saved gnome-add-account-light.png");

    style_mgr.set_color_scheme(adw::ColorScheme::ForceDark);
    settle_ui(280).await;
    capture_window_png(
        &main_win.window,
        &out_dir.join("gnome-add-account-dark.png"),
    )?;
    info!("saved gnome-add-account-dark.png");
    add_dlg.close();
    settle_ui(160).await;

    let gh_step2 =
        main_win.present_add_account_for_demo(Some(ForgeKind::GitHub), Some("token"), None);
    settle_ui(320).await;
    capture_window_png(
        &main_win.window,
        &out_dir.join("gnome-add-account-step2-github-dark.png"),
    )?;
    info!("saved gnome-add-account-step2-github-dark.png");
    gh_step2.close();
    settle_ui(160).await;

    style_mgr.set_color_scheme(adw::ColorScheme::ForceLight);
    let dev_step2 = main_win.present_add_account_for_demo(
        Some(ForgeKind::GitHub),
        Some("device"),
        Some("WXYZ-4829"),
    );
    settle_ui(320).await;
    capture_window_png(
        &main_win.window,
        &out_dir.join("gnome-add-account-step2-device-light.png"),
    )?;
    info!("saved gnome-add-account-step2-device-light.png");
    dev_step2.close();
    settle_ui(160).await;

    let bb_step2 = main_win.present_add_account_for_demo(Some(ForgeKind::Bitbucket), None, None);
    settle_ui(320).await;
    capture_window_png(
        &main_win.window,
        &out_dir.join("gnome-add-account-step2-bitbucket-light.png"),
    )?;
    info!("saved gnome-add-account-step2-bitbucket-light.png");
    bb_step2.close();
    settle_ui(160).await;
    Ok(())
}

async fn capture_narrow_screenshots(
    style_mgr: &adw::StyleManager,
    app: &adw::Application,
    engine: &Engine,
    out_dir: &Path,
    pr_composite_key: &str,
) -> Result<(), String> {
    style_mgr.set_color_scheme(adw::ColorScheme::ForceLight);
    let narrow_ctrl = AppController::new_for_demo(engine.clone(), app.clone());
    let narrow_win = ForgeCueWindow::build(&narrow_ctrl, 420, 800);
    narrow_win.outer_split.set_show_sidebar(false);
    narrow_win.inner_split.set_show_content(false);
    narrow_win.window.present();
    settle_ui(380).await;
    capture_window_png(&narrow_win.window, &out_dir.join("gnome-narrow-light.png"))?;
    info!("saved gnome-narrow-light.png");

    style_mgr.set_color_scheme(adw::ColorScheme::ForceDark);
    settle_ui(280).await;
    capture_window_png(&narrow_win.window, &out_dir.join("gnome-narrow-dark.png"))?;
    info!("saved gnome-narrow-dark.png");

    style_mgr.set_color_scheme(adw::ColorScheme::ForceLight);
    narrow_ctrl.select_notification(Some(pr_composite_key.to_string()), true);
    narrow_win.inner_split.set_show_content(true);
    settle_ui(320).await;
    capture_window_png(
        &narrow_win.window,
        &out_dir.join("gnome-narrow-detail-light.png"),
    )?;
    info!("saved gnome-narrow-detail-light.png");
    narrow_win.window.close();
    settle_ui(140).await;
    Ok(())
}

async fn capture_zh_hans_screenshots(
    style_mgr: &adw::StyleManager,
    app: &adw::Application,
    engine: Engine,
    out_dir: &Path,
    pr_composite_key: &str,
) -> Result<(), String> {
    modify_demo_config(&engine, |c| c.ui.language = Some(Language::ZhHans)).await;
    i18n::set_language(Some(Language::ZhHans));
    style_mgr.set_color_scheme(adw::ColorScheme::ForceLight);

    let zh_ctrl = AppController::new_for_demo(engine.clone(), app.clone());
    zh_ctrl.select_notification(Some(pr_composite_key.to_string()), false);
    let zh_win = ForgeCueWindow::build(&zh_ctrl, 1280, 820);
    zh_win.window.present();
    settle_ui(380).await;
    capture_window_png(
        &zh_win.window,
        &out_dir.join("gnome-inbox-zh-hans-light.png"),
    )?;
    info!("saved gnome-inbox-zh-hans-light.png");

    let zh_prefs = zh_win.present_preferences();
    settle_ui(340).await;
    capture_window_png(
        &zh_win.window,
        &out_dir.join("gnome-preferences-zh-hans-light.png"),
    )?;
    info!("saved gnome-preferences-zh-hans-light.png");
    zh_prefs.close();
    settle_ui(160).await;

    let zh_add = zh_win.present_add_account();
    settle_ui(340).await;
    capture_window_png(
        &zh_win.window,
        &out_dir.join("gnome-add-account-zh-hans-light.png"),
    )?;
    info!("saved gnome-add-account-zh-hans-light.png");
    zh_add.close();
    settle_ui(160).await;
    zh_win.window.close();
    settle_ui(140).await;

    let zh_narrow_ctrl = AppController::new_for_demo(engine, app.clone());
    let zh_narrow_win = ForgeCueWindow::build(&zh_narrow_ctrl, 420, 800);
    zh_narrow_win.outer_split.set_show_sidebar(false);
    zh_narrow_win.inner_split.set_show_content(false);
    zh_narrow_win.window.present();
    settle_ui(380).await;
    capture_window_png(
        &zh_narrow_win.window,
        &out_dir.join("gnome-narrow-zh-hans-light.png"),
    )?;
    info!("saved gnome-narrow-zh-hans-light.png");
    zh_narrow_win.window.close();

    Ok(())
}

async fn settle_ui(ms: u64) {
    glib::timeout_future(Duration::from_millis(ms)).await;
    glib::timeout_future(Duration::from_millis(80)).await;
}

fn capture_window_png(window: &adw::ApplicationWindow, path: &Path) -> Result<(), String> {
    let width = window.width();
    let height = window.height();
    if width <= 0 || height <= 0 {
        return Err(format!(
            "window has non-positive dimensions ({width}x{height}) for {}",
            path.display()
        ));
    }

    let scale = window.scale_factor().max(1);
    let paintable = gtk4::WidgetPaintable::new(Some(window));
    let snapshot = gtk4::Snapshot::new();
    if scale > 1 {
        snapshot.scale(scale as f32, scale as f32);
    }
    paintable.snapshot(&snapshot, f64::from(width), f64::from(height));

    let node = snapshot.to_node().ok_or_else(|| {
        format!(
            "GTK snapshot produced no render node for {}",
            path.display()
        )
    })?;
    let native = window
        .native()
        .ok_or_else(|| "window has no gtk4::Native".to_string())?;
    let renderer = native
        .renderer()
        .ok_or_else(|| "native surface has no gsk::Renderer".to_string())?;

    let bounds =
        gtk4::graphene::Rect::new(0.0, 0.0, (width * scale) as f32, (height * scale) as f32);
    let texture = renderer.render_texture(&node, Some(&bounds));
    texture
        .save_to_png(path)
        .map_err(|e| format!("failed to write PNG {}: {e}", path.display()))?;
    Ok(())
}

fn capture_window_with_popover_png(
    window: &adw::ApplicationWindow,
    anchor: &impl IsA<gtk4::Widget>,
    popover: &gtk4::Popover,
    path: &Path,
) -> Result<(), String> {
    let width = window.width();
    let height = window.height();
    if width <= 0 || height <= 0 {
        return Err(format!(
            "window has non-positive dimensions ({width}x{height}) for {}",
            path.display()
        ));
    }

    let scale = window.scale_factor().max(1);
    let paintable = gtk4::WidgetPaintable::new(Some(window));
    let snapshot = gtk4::Snapshot::new();
    if scale > 1 {
        snapshot.scale(scale as f32, scale as f32);
    }
    paintable.snapshot(&snapshot, f64::from(width), f64::from(height));

    // GtkPopover renders in its own GtkNative popup surface; composite it cleanly over the
    // window snapshot at the anchor button's coordinates so headless captures include it.
    let pw = popover.width();
    let ph = popover.height();
    if popover.is_visible() && pw > 0 && ph > 0 {
        let max_x = (width - pw).max(8) as f32;
        let max_y = (height - ph).max(8) as f32;
        let (px, py) = if let Some(rect) = anchor.compute_bounds(window) {
            let x = (rect.x() + rect.width() * 0.5 - pw as f32 * 0.5).clamp(8.0, max_x);
            let y = (rect.y() + rect.height()).clamp(8.0, max_y);
            (x, y)
        } else {
            (max_x, 48.0)
        };
        snapshot.save();
        snapshot.translate(&gtk4::graphene::Point::new(px, py));
        let pop_paintable = gtk4::WidgetPaintable::new(Some(popover));
        pop_paintable.snapshot(&snapshot, f64::from(pw), f64::from(ph));
        snapshot.restore();
    }

    let node = snapshot.to_node().ok_or_else(|| {
        format!(
            "GTK snapshot produced no render node for {}",
            path.display()
        )
    })?;
    let native = window
        .native()
        .ok_or_else(|| "window has no gtk4::Native".to_string())?;
    let renderer = native
        .renderer()
        .ok_or_else(|| "native surface has no gsk::Renderer".to_string())?;

    let bounds =
        gtk4::graphene::Rect::new(0.0, 0.0, (width * scale) as f32, (height * scale) as f32);
    let texture = renderer.render_texture(&node, Some(&bounds));
    texture
        .save_to_png(path)
        .map_err(|e| format!("failed to write PNG {}: {e}", path.display()))?;
    Ok(())
}

/// Start the shared `forgecue-demo-server` (`DemoProfile::Gnome`), build a real
/// `EngineConfig::ephemeral()` Engine with the built-in `GitHubAdapter` pointed at loopback,
/// enroll GitHub, Sentry, Gotify, and Atom Feed accounts, and perform a real sync.
async fn bootstrap_demo_engine() -> Result<(Engine, DemoServerHandle, String, String), String> {
    let server = DemoMockServer::start(DemoProfile::Gnome)
        .await
        .map_err(|e| format!("failed to start forgecue-demo-server: {e}"))?;
    let base_url =
        Url::parse(server.base_url()).map_err(|e| format!("invalid loopback base URL: {e}"))?;

    let engine = Engine::builder()
        .config(EngineConfig::ephemeral())
        .with_github_api_base_override(base_url)
        .build()
        .map_err(|e| format!("failed to build demo Engine: {e}"))?;

    engine
        .start()
        .await
        .map_err(|e| format!("failed to start demo Engine: {e}"))?;

    // 1. Enroll GitHub account (uses real built-in GitHubAdapter over loopback HTTP!)
    let gh_acct = engine
        .accounts()
        .add_personal_access_token(
            ForgeKind::GitHub,
            "github.com",
            SecretToken::from("ghp_demo_token_12345678901234567890"),
            None,
            None,
        )
        .await
        .map_err(|e| format!("enroll GitHub demo account failed: {e}"))?;

    // 2. Enroll Sentry account (uses real built-in SentryAdapter over loopback HTTP!)
    engine
        .accounts()
        .add_personal_access_token(
            ForgeKind::Sentry,
            server.base_url(),
            SecretToken::from("sntrys_demo_token_9876543210"),
            None,
            None,
        )
        .await
        .map_err(|e| format!("enroll Sentry demo account failed: {e}"))?;

    // 3. Enroll Gotify account (uses real built-in GotifyAdapter over loopback HTTP!)
    engine
        .accounts()
        .add_personal_access_token(
            ForgeKind::Gotify,
            &format!("{}/gotify", server.base_url()),
            SecretToken::from("C_gotify_demo_client_key"),
            None,
            None,
        )
        .await
        .map_err(|e| format!("enroll Gotify demo account failed: {e}"))?;

    // 4. Enroll Atom Feed (uses real built-in FeedAdapter over loopback HTTP!)
    engine
        .accounts()
        .add_public(
            ForgeKind::Feed,
            &format!("{}/releases.atom", server.base_url()),
            None,
        )
        .await
        .map_err(|e| format!("enroll Feed demo account failed: {e}"))?;

    // Sync all 4 enrolled accounts through the real Engine pipeline!
    let snap = engine
        .notifications()
        .refresh(true, None)
        .await
        .map_err(|e| format!("demo sync failed: {e}"))?;
    info!(
        accounts = snap.accounts.len(),
        total = snap.total_count,
        unread = snap.unread_count,
        "demo engine synced successfully"
    );

    let pr_key = format!("{}:gh-pr-1936", gh_acct.id.as_str());
    let gotify_key = snap
        .account_notifications
        .iter()
        .flat_map(|b| &b.notifications)
        .find(|n| n.forge == ForgeKind::Gotify)
        .map(Notification::composite_key)
        .ok_or_else(|| "missing synced Gotify notification in demo snapshot".to_string())?;
    Ok((engine, server, pr_key, gotify_key))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used)]

    use super::*;

    #[test]
    fn demo_engine_syncs_all_four_real_protocols_over_loopback() {
        runtime::runtime().block_on(async {
            let (engine, server, pr_key, gotify_key) = bootstrap_demo_engine()
                .await
                .expect("demo engine should bootstrap and sync");
            let snap = engine.snapshot();
            assert_eq!(snap.accounts.len(), 4);
            assert!(snap.total_count >= 6, "expected >= 6 synced demo items");
            assert!(pr_key.ends_with(":gh-pr-1936"));
            assert_ne!(gotify_key, "");

            // Verify Sentry remote_resolve and Gotify delete_remote capabilities from real Engine!
            let sentry = snap
                .accounts
                .iter()
                .find(|a| a.forge == ForgeKind::Sentry)
                .expect("sentry account");
            let gotify = snap
                .accounts
                .iter()
                .find(|a| a.forge == ForgeKind::Gotify)
                .expect("gotify account");
            assert!(
                engine
                    .capabilities()
                    .for_account(&sentry.id)
                    .expect("sentry caps")
                    .remote_resolve
            );
            assert_eq!(
                engine
                    .capabilities()
                    .for_account(&gotify.id)
                    .expect("gotify caps")
                    .done_semantics,
                forgecue::DoneSemantics::DeleteRemote
            );

            engine.shutdown().await.expect("shutdown");
            server.shutdown().await;
        });
    }
}
