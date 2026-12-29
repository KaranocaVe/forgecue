//! Real-engine `--screenshot-demo <out_dir>` visual verification mode.
//!
//! Spins up a real local loopback HTTP server (`tokio::net::TcpListener` on `127.0.0.1:0`)
//! wired into a **REAL `forgecue::Engine`** (`EngineConfig::ephemeral()`):
//! - Built-in `SentryAdapter` -> `http://127.0.0.1:{port}` (`/api/0/...`)
//! - Built-in `GotifyAdapter` -> `http://127.0.0.1:{port}/gotify` (`/gotify/...`)
//! - Built-in `FeedAdapter`   -> `http://127.0.0.1:{port}/releases.atom`
//! - Local-loopback `DemoGitHubAdapter` registered via `Engine::builder().with_adapter_factory(...)`
//!   talking real HTTP over `ForgeHttpClient` to `http://127.0.0.1:{port}/gh/...`
//!
//! Renders and writes 25 deterministic PNG screenshots via GTK 4's `WidgetPaintable` +
//! `gtk4::Snapshot` + `native.renderer().render_texture(...)`, covering Light/Dark themes,
//! Desktop/Narrow adaptive layouts, all Preferences tabs & subpages, Add Account Step 1 & Step 2
//! auth modes, View Options popover, Keyboard Shortcuts, and Simplified Chinese (`zh-Hans`).

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use chrono::{DateTime, Duration as ChronoDuration, Utc};
use forgecue::adapter_kit::{self, HeaderMap, HeaderValue, Method};
use forgecue::{
    Account, AccountWebUrls, ActionOutcome, AuthVerifyRequest, AuthenticatedAccountInfo,
    AuthenticatedUser, CancellationToken, CheckStatus, CheckSummary, ContainerKind, Engine,
    EngineConfig, ForgeAdapter, ForgeCueError, ForgeHttpClient, ForgeKind, Label, Language,
    LinkedIssue, ListNotificationsOptions, ListNotificationsOutcome, Milestone, Notification,
    NotificationReason, NotificationUser, PlatformKind, PullRequestReviewer, ReactionContent,
    ReactionGroup, Repository, RepositoryOwner, ResolvedAuth, ReviewDecision, ReviewRequestType,
    ReviewState, SearchToken, SecretToken, SubIssueProgress, Subject, SubjectState, SubjectType,
    Urgency, Url, UrlResolveIntent, UserType, async_trait,
};
use gtk4::glib;
use gtk4::prelude::*;
use libadwaita as adw;
use libadwaita::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::json;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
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
            Ok((engine, server_cancel, pr_composite_key, gotify_composite_key)) => {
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
                    server_cancel.cancel();
                    let eng_shutdown = engine.clone();
                    let (tx, rx) = async_channel::bounded::<()>(1);
                    runtime::spawn(async move {
                        let _ = eng_shutdown.shutdown().await;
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

/// Start the loopback mock HTTP server, build a real `EngineConfig::ephemeral()` Engine,
/// enroll GitHub, Sentry, Gotify, and Atom Feed accounts, and perform a real sync.
async fn bootstrap_demo_engine() -> Result<(Engine, CancellationToken, String, String), String> {
    let (port, server_cancel) = start_mock_http_server().await?;
    let base_url = Url::parse(&format!("http://127.0.0.1:{port}/"))
        .map_err(|e| format!("invalid loopback base URL: {e}"))?;

    let gh_base = base_url.clone();
    let engine = Engine::builder()
        .config(EngineConfig::ephemeral())
        .with_adapter_factory(move |http| Arc::new(DemoGitHubAdapter::new(http.clone(), gh_base)))
        .build()
        .map_err(|e| format!("failed to build demo Engine: {e}"))?;

    engine
        .start()
        .await
        .map_err(|e| format!("failed to start demo Engine: {e}"))?;

    // 1. Enroll GitHub account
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
            &format!("http://127.0.0.1:{port}"),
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
            &format!("http://127.0.0.1:{port}/gotify"),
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
            &format!("http://127.0.0.1:{port}/releases.atom"),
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
    Ok((engine, server_cancel, pr_key, gotify_key))
}

// ============================================================================
// Local Loopback Mock HTTP Server (serves GitHub, Sentry, Gotify, Atom Feed)
// ============================================================================

async fn start_mock_http_server() -> Result<(u16, CancellationToken), String> {
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .map_err(|e| format!("failed to bind loopback HTTP server: {e}"))?;
    let port = listener
        .local_addr()
        .map_err(|e| format!("local_addr failed: {e}"))?
        .port();
    let cancel = CancellationToken::new();
    let cancel_task = cancel.clone();

    tokio::spawn(async move {
        loop {
            tokio::select! {
                () = cancel_task.cancelled() => break,
                accepted = listener.accept() => {
                    let Ok((mut stream, _)) = accepted else {
                        break;
                    };
                    tokio::spawn(async move {
                        let mut buf = vec![0u8; 16_384];
                        let Ok(n) = stream.read(&mut buf).await else {
                            return;
                        };
                        if n == 0 {
                            return;
                        }
                        let req_str = String::from_utf8_lossy(&buf[..n]);
                        let first_line = req_str.lines().next().unwrap_or("");
                        let mut parts = first_line.split_whitespace();
                        let method = parts.next().unwrap_or("GET");
                        let raw_target = parts.next().unwrap_or("/");
                        let path = raw_target.split('?').next().unwrap_or(raw_target);

                        let (status, content_type, body) = route_mock_request(method, path, port);
                        let content_len = body.len();
                        let resp = format!(
                            "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {content_len}\r\nConnection: close\r\n\r\n{body}"
                        );
                        let _ = stream.write_all(resp.as_bytes()).await;
                    });
                }
            }
        }
    });

    Ok((port, cancel))
}

fn route_mock_request(method: &str, path: &str, port: u16) -> (&'static str, &'static str, String) {
    let now = Utc::now();
    let ts = |mins_ago: i64| (now - ChronoDuration::minutes(mins_ago)).to_rfc3339();

    match (method, path) {
        // ---- GitHub mock endpoints ----
        ("GET", "/gh/user") => (
            "200 OK",
            "application/json",
            json!({
                "id": 1001,
                "login": "alice-dev",
                "name": "Alice Chen",
                "scopes": ["notifications", "read:user", "repo"]
            })
            .to_string(),
        ),
        ("GET", "/gh/notifications") => {
            let items = build_demo_github_payload(now);
            let body = serde_json::to_string(&items).unwrap_or_else(|_| "[]".to_string());
            ("200 OK", "application/json", body)
        }
        ("PATCH" | "DELETE" | "PUT", p) if p.starts_with("/gh/") => {
            ("204 No Content", "application/json", String::new())
        }

        // ---- Sentry real adapter endpoints (/api/0/...) ----
        ("GET", "/api/0/users/me" | "/api/0/users/me/") => (
            "200 OK",
            "application/json",
            json!({
                "id": "42",
                "name": "Alice Chen",
                "username": "alice-dev",
                "email": "alice@prod-ops.dev"
            })
            .to_string(),
        ),
        ("GET", "/api/0/organizations" | "/api/0/organizations/") => (
            "200 OK",
            "application/json",
            json!([
                {
                    "slug": "prod-ops",
                    "links": {
                        "regionUrl": format!("http://127.0.0.1:{port}"),
                        "organizationUrl": format!("http://127.0.0.1:{port}/organizations/prod-ops")
                    }
                }
            ])
            .to_string(),
        ),
        (
            "GET",
            "/api/0/organizations/prod-ops/issues"
            | "/api/0/organizations/prod-ops/issues/",
        ) => (
            "200 OK",
            "application/json",
            json!([
                {
                    "id": "90404",
                    "shortId": "BILL-404",
                    "title": "NullPointerException: 'undefined' is not a function (again)",
                    "culprit": "billing::checkout::apply_tiny_css_tweak",
                    "permalink": "https://sentry.io/organizations/prod-ops/issues/90404/",
                    "level": "fatal",
                    "status": "unresolved",
                    "count": "4040",
                    "userCount": 418,
                    "lastSeen": ts(11),
                    "firstSeen": ts(185),
                    "project": { "slug": "billing-service" }
                }
            ])
            .to_string(),
        ),
        ("PUT", p) if p.starts_with("/api/0/organizations/") => (
            "200 OK",
            "application/json",
            json!({ "status": "resolved" }).to_string(),
        ),

        // ---- Gotify real adapter endpoints (/gotify/...) ----
        ("GET", "/gotify/current/user") => (
            "200 OK",
            "application/json",
            json!({ "id": 7, "name": "homelab-ops" }).to_string(),
        ),
        ("GET", "/gotify/version") => (
            "200 OK",
            "application/json",
            json!({ "version": "2.6.1" }).to_string(),
        ),
        ("GET", "/gotify/application") => (
            "200 OK",
            "application/json",
            json!([
                { "id": 12, "name": "Homelab Rack" }
            ])
            .to_string(),
        ),
        ("GET", "/gotify/message") => (
            "200 OK",
            "application/json",
            json!({
                "messages": [
                    {
                        "id": 7710,
                        "appid": 12,
                        "title": "Living room NAS hit 82°C — free space heater mode activated",
                        "message": "Proxmox fans are audible from the stairwell. Please remove the cat from the exhaust vent.",
                        "priority": 9,
                        "date": ts(19),
                        "extras": {
                            "client::notification": {
                                "click": { "url": "https://homelab.example.com/alerts/thermal-82" }
                            }
                        }
                    }
                ],
                "paging": { "since": 0 }
            })
            .to_string(),
        ),
        ("DELETE", p) if p.starts_with("/gotify/message/") => {
            ("200 OK", "application/json", "{}".to_string())
        }

        // ---- Atom 1.0 Feed real adapter endpoint (/releases.atom) ----
        ("GET", "/releases.atom") => {
            let published = ts(47);
            let atom = format!(
                r#"<?xml version="1.0" encoding="utf-8"?>
<feed xmlns="http://www.w3.org/2005/Atom">
  <title>Dev Dispatch</title>
  <id>urn:forgecue:demo:dev-dispatch</id>
  <updated>{published}</updated>
  <link href="https://devdispatch.example.com/" rel="alternate"/>
  <entry>
    <title>Announcing Rust 2.0: borrow checker now critiques your variable names</title>
    <id>urn:forgecue:demo:rust-2-0</id>
    <updated>{published}</updated>
    <author><name>Dev Dispatch</name></author>
    <link href="https://devdispatch.example.com/posts/rust-2-0"/>
    <summary>Variables named 'tmp2' or 'data_final_v3' now fail to compile with helpful life advice.</summary>
    <category term="rust"/>
    <category term="compiler"/>
  </entry>
</feed>"#
            );
            ("200 OK", "application/atom+xml", atom)
        }

        _ => (
            "404 Not Found",
            "application/json",
            json!({ "error": "not found", "path": path }).to_string(),
        ),
    }
}

// ============================================================================
// Local-loopback DemoGitHubAdapter (uses ForgeHttpClient over 127.0.0.1)
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
struct DemoGhNotificationWire {
    id: String,
    unread: bool,
    updated_at: DateTime<Utc>,
    reason: NotificationReason,
    repo_owner: String,
    repo_name: String,
    subject: Subject,
}

fn build_demo_github_payload(now: DateTime<Utc>) -> Vec<DemoGhNotificationWire> {
    let mut pr_subject = Subject::base(
        "feat: solve the Halting Problem in O(1) using a 3-second timeout",
        SubjectType::PullRequest,
        None,
        None,
    );
    pr_subject.number = Some(1936);
    pr_subject.state = Some(SubjectState::Open);
    pr_subject.html_url = Url::parse("https://github.com/academia/halting-problem/pull/1936").ok();
    pr_subject.author = Some(NotificationUser {
        login: "alan-t".to_string(),
        name: Some("Alan T.".to_string()),
        avatar_url: None,
        html_url: None,
        user_type: UserType::User,
    });
    pr_subject.user.clone_from(&pr_subject.author);
    pr_subject.review_requested = vec![ReviewRequestType::Direct];
    pr_subject.review_decision = Some(ReviewDecision::Approved);
    pr_subject.reviewers = vec![
        PullRequestReviewer {
            user: "goedel-incomp".to_string(),
            state: Some(ReviewState::Approved),
            resolved_threads: 3,
            total_threads: 3,
        },
        PullRequestReviewer {
            user: "curry-howard".to_string(),
            state: Some(ReviewState::Commented),
            resolved_threads: 2,
            total_threads: 2,
        },
    ];
    pr_subject.checks = Some(CheckSummary {
        status: CheckStatus::Success,
        passed: 8,
        failed: 0,
        pending: 0,
        total: 8,
    });
    pr_subject.labels = vec![
        Label {
            name: "undecidable".to_string(),
            color: "9141ac".to_string(),
        },
        Label {
            name: "o-of-one".to_string(),
            color: "3584e4".to_string(),
        },
        Label {
            name: "good-first-issue".to_string(),
            color: "2ec27e".to_string(),
        },
        Label {
            name: "needs-proof".to_string(),
            color: "e5a50a".to_string(),
        },
    ];
    pr_subject.milestone = Some(Milestone {
        title: "Turing Award Q4".to_string(),
        open: true,
    });
    pr_subject.is_stacked = true;
    pr_subject.stack_position = Some(2);
    pr_subject.stack_depth = Some(3);
    if let Ok(issue_url) = Url::parse("https://github.com/academia/halting-problem/issues/1931") {
        pr_subject.linked_issues = vec![LinkedIssue {
            number: 1931,
            url: issue_url,
        }];
    }
    pr_subject.sub_issue_progress = Some(SubIssueProgress {
        total: 5,
        completed: 4,
        percent_completed: 80,
    });
    pr_subject.comment_count = Some(8);
    pr_subject.reactions_count = Some(26);
    pr_subject.reaction_groups = vec![
        ReactionGroup {
            content: ReactionContent::ThumbsUp,
            count: 14,
        },
        ReactionGroup {
            content: ReactionContent::Rocket,
            count: 7,
        },
        ReactionGroup {
            content: ReactionContent::Heart,
            count: 5,
        },
    ];
    pr_subject.excerpt = Some(
        "Technically undecidable, practically solved with tokio::time::timeout. Reviewer #2 still asked for ablation benchmarks."
            .to_string(),
    );
    pr_subject.enriched = true;

    let mut ci_subject = Subject::base(
        "ci: node_modules exceeded Schwarzschild radius and collapsed into a black hole",
        SubjectType::WorkflowRun,
        None,
        None,
    );
    ci_subject.state = Some(SubjectState::Failure);
    ci_subject.html_url =
        Url::parse("https://github.com/web-scale/monorepo/actions/runs/9001").ok();
    ci_subject.author = Some(NotificationUser {
        login: "github-actions[bot]".to_string(),
        name: None,
        avatar_url: None,
        html_url: None,
        user_type: UserType::Bot,
    });
    ci_subject.user.clone_from(&ci_subject.author);
    ci_subject.checks = Some(CheckSummary {
        status: CheckStatus::Failure,
        passed: 5,
        failed: 1,
        pending: 0,
        total: 6,
    });
    ci_subject.urgency = Some(Urgency::High);
    ci_subject.excerpt =
        Some("Job 'webpack-prod' consumed 128 GiB RAM and curved local spacetime.".to_string());
    ci_subject.enriched = true;

    let mut issue_subject = Subject::base(
        "Bug: office espresso machine returns HTTP 418 when asked for decaf",
        SubjectType::Issue,
        None,
        None,
    );
    issue_subject.number = Some(418);
    issue_subject.state = Some(SubjectState::Open);
    issue_subject.html_url = Url::parse("https://github.com/coffee-os/firmware/issues/418").ok();
    issue_subject.author = Some(NotificationUser {
        login: "barista-bot".to_string(),
        name: Some("Barista Bot".to_string()),
        avatar_url: None,
        html_url: None,
        user_type: UserType::User,
    });
    issue_subject.user.clone_from(&issue_subject.author);
    issue_subject.comment_count = Some(4);
    issue_subject.labels = vec![
        Label {
            name: "wontfix".to_string(),
            color: "e01b24".to_string(),
        },
        Label {
            name: "by-design".to_string(),
            color: "26a269".to_string(),
        },
    ];
    issue_subject.sub_issue_progress = Some(SubIssueProgress {
        total: 4,
        completed: 2,
        percent_completed: 50,
    });
    issue_subject.excerpt = Some(
        "@alice-dev Per RFC 2324 section 2.3.2, refusing decaf requests is required for protocol compliance."
            .to_string(),
    );
    issue_subject.enriched = true;

    vec![
        DemoGhNotificationWire {
            id: "gh-pr-1936".to_string(),
            unread: true,
            updated_at: now - ChronoDuration::minutes(4),
            reason: NotificationReason::ReviewRequested,
            repo_owner: "academia".to_string(),
            repo_name: "halting-problem".to_string(),
            subject: pr_subject,
        },
        DemoGhNotificationWire {
            id: "gh-ci-9001".to_string(),
            unread: true,
            updated_at: now - ChronoDuration::minutes(14),
            reason: NotificationReason::CiActivity,
            repo_owner: "web-scale".to_string(),
            repo_name: "monorepo".to_string(),
            subject: ci_subject,
        },
        DemoGhNotificationWire {
            id: "gh-issue-418".to_string(),
            unread: true,
            updated_at: now - ChronoDuration::minutes(31),
            reason: NotificationReason::Mention,
            repo_owner: "coffee-os".to_string(),
            repo_name: "firmware".to_string(),
            subject: issue_subject,
        },
    ]
}

#[derive(Debug, Deserialize)]
struct DemoGhUserWire {
    id: u64,
    login: String,
    name: Option<String>,
    #[serde(default)]
    scopes: Vec<String>,
}

struct DemoGitHubAdapter {
    http: ForgeHttpClient,
    base_url: Url,
}

impl DemoGitHubAdapter {
    fn new(http: ForgeHttpClient, base_url: Url) -> Self {
        Self { http, base_url }
    }
}

#[async_trait]
impl ForgeAdapter for DemoGitHubAdapter {
    fn forge_kind(&self) -> ForgeKind {
        ForgeKind::GitHub
    }

    fn validate_hostname(&self, hostname: &str) -> Result<String, ForgeCueError> {
        let trimmed = hostname.trim();
        if trimmed.is_empty() {
            Ok("github.com".to_string())
        } else {
            Ok(trimmed.to_ascii_lowercase())
        }
    }

    fn validate_token(&self, token: &str) -> Result<(), ForgeCueError> {
        if token.trim().is_empty() {
            return Err(ForgeCueError::validation("token must not be empty"));
        }
        Ok(())
    }

    async fn fetch_authenticated_user(
        &self,
        _req: &AuthVerifyRequest,
        cancel: &CancellationToken,
    ) -> Result<AuthenticatedAccountInfo, ForgeCueError> {
        let url = self
            .base_url
            .join("gh/user")
            .map_err(|e| ForgeCueError::validation(e.to_string()))?;
        let mut headers = HeaderMap::new();
        headers.insert(
            adapter_kit::header::ACCEPT,
            HeaderValue::from_static("application/json"),
        );
        let resp = self
            .http
            .send(Method::GET, url, headers, None, cancel)
            .await?;
        let dto: DemoGhUserWire = adapter_kit::read_json_bounded(
            resp,
            adapter_kit::MAX_METADATA_JSON_BYTES,
            "Demo GitHub /gh/user",
            cancel,
        )
        .await?;

        Ok(AuthenticatedAccountInfo {
            user: AuthenticatedUser {
                id: dto.id.to_string(),
                login: dto.login,
                name: dto.name,
                avatar_url: None,
            },
            platform: PlatformKind::GitHubCloud,
            version: Some("latest".to_string()),
            scopes: dto.scopes,
            resolved_cli_identity: None,
        })
    }

    async fn list_notifications(
        &self,
        account: &Account,
        _auth: &ResolvedAuth,
        _options: &ListNotificationsOptions,
        cancel: &CancellationToken,
    ) -> Result<ListNotificationsOutcome, ForgeCueError> {
        let url = self
            .base_url
            .join("gh/notifications")
            .map_err(|e| ForgeCueError::validation(e.to_string()))?;
        let mut headers = HeaderMap::new();
        headers.insert(
            adapter_kit::header::ACCEPT,
            HeaderValue::from_static("application/json"),
        );
        let resp = self
            .http
            .send(Method::GET, url, headers, None, cancel)
            .await?;
        let wire_items: Vec<DemoGhNotificationWire> = adapter_kit::read_json_bounded(
            resp,
            adapter_kit::MAX_LIST_JSON_BYTES,
            "Demo GitHub /gh/notifications",
            cancel,
        )
        .await?;

        let notifications = wire_items
            .into_iter()
            .enumerate()
            .map(|(idx, item)| {
                let full_name = format!("{}/{}", item.repo_owner, item.repo_name);
                let repo_url = Url::parse(&format!("https://github.com/{full_name}"))
                    .unwrap_or_else(|_| self.base_url.clone());
                Notification {
                    id: item.id,
                    account_id: account.id.clone(),
                    forge: ForgeKind::GitHub,
                    unread: item.unread,
                    updated_at: item.updated_at,
                    reason: item.reason,
                    subject: item.subject,
                    repository: Repository {
                        name: item.repo_name,
                        full_name,
                        html_url: repo_url,
                        owner: RepositoryOwner {
                            login: item.repo_owner,
                            avatar_url: None,
                            user_type: UserType::Organization,
                        },
                        kind: ContainerKind::Repository,
                    },
                    order: idx as u64,
                    forge_metadata: None,
                }
            })
            .collect();

        Ok(ListNotificationsOutcome::fetched(notifications))
    }

    async fn mark_as_read(
        &self,
        _account: &Account,
        _auth: &ResolvedAuth,
        notification_ids: &[String],
        _cancel: &CancellationToken,
    ) -> Vec<ActionOutcome> {
        ActionOutcome::all_ok(notification_ids)
    }

    async fn mark_as_done(
        &self,
        _account: &Account,
        _auth: &ResolvedAuth,
        notification_ids: &[String],
        _cancel: &CancellationToken,
    ) -> Vec<ActionOutcome> {
        ActionOutcome::all_ok(notification_ids)
    }

    async fn unsubscribe(
        &self,
        _account: &Account,
        _auth: &ResolvedAuth,
        _notification_id: &str,
        _cancel: &CancellationToken,
    ) -> Result<(), ForgeCueError> {
        Ok(())
    }

    async fn resolve_notification_url(
        &self,
        _account: &Account,
        _auth: &ResolvedAuth,
        notification: &Notification,
        _intent: UrlResolveIntent,
        _cancel: &CancellationToken,
    ) -> Result<Url, ForgeCueError> {
        Ok(notification.default_web_url())
    }

    fn account_web_urls(&self, account: &Account) -> AccountWebUrls {
        AccountWebUrls {
            profile: Url::parse(&format!("https://github.com/{}", account.user.login)).ok(),
            settings: Url::parse("https://github.com/settings/profile").ok(),
            issues: Url::parse("https://github.com/issues").ok(),
            pull_requests: Url::parse("https://github.com/pulls").ok(),
            notifications: Url::parse("https://github.com/notifications").ok(),
            pat_settings: Url::parse("https://github.com/settings/tokens").ok(),
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used)]

    use super::*;

    #[test]
    fn demo_engine_syncs_all_four_real_protocols_over_loopback() {
        runtime::runtime().block_on(async {
            let (engine, cancel, pr_key, gotify_key) = bootstrap_demo_engine()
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

            cancel.cancel();
            engine.shutdown().await.expect("shutdown");
        });
    }
}
