//! ForgeCue native Linux GNOME (GTK 4 + Libadwaita) application entry point.
//!
//! Strictly enforces `#![forbid(unsafe_code)]`, runs `adw::Application::run` directly on the
//! GLib main thread (NEVER inside `#[tokio::main]`), and delegates all business logic to
//! `forgecue::Engine`.

#![forbid(unsafe_code)]

mod demo;
mod i18n;
mod icons;
mod model;
mod platform;
mod runtime;
mod state;
mod style;
mod updater;
mod views;
mod window;

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use forgecue::{Engine, EngineConfig};
use gtk4::gio;
use gtk4::glib;
use gtk4::prelude::*;
use libadwaita as adw;
use tracing::{error, info};

use crate::state::AppController;
use crate::window::ForgeCueWindow;

const APP_ID: &str = "io.forgecue.Gnome";

fn parse_screenshot_demo_dir(args: &[String]) -> Option<PathBuf> {
    let mut iter = args.iter().skip(1);
    while let Some(arg) = iter.next() {
        if arg == "--screenshot-demo" {
            return iter.next().map(PathBuf::from);
        }
        if let Some(val) = arg.strip_prefix("--screenshot-demo=") {
            return Some(PathBuf::from(val));
        }
    }
    None
}

fn main() -> glib::ExitCode {
    let raw_args: Vec<String> = std::env::args().collect();
    let demo_out_dir = parse_screenshot_demo_dir(&raw_args);

    // Velopack must run before GTK/Adwaita initialization; skip only for deterministic screenshot demos.
    if demo_out_dir.is_none() {
        velopack::VelopackApp::build().run();
    }

    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();

    let flags = if demo_out_dir.is_some() {
        gio::ApplicationFlags::NON_UNIQUE
    } else {
        gio::ApplicationFlags::FLAGS_NONE
    };

    let app = adw::Application::builder()
        .application_id(APP_ID)
        .flags(flags)
        .build();

    // Hold runtime icon theme RAII guard until after `app.run_with_args` exits so temp SVGs are cleaned up.
    let icon_guard: Rc<RefCell<Option<icons::IconThemeGuard>>> = Rc::new(RefCell::new(None));
    let active_engine: Rc<RefCell<Option<Engine>>> = Rc::new(RefCell::new(None));
    let active_controller: Rc<RefCell<Option<AppController>>> = Rc::new(RefCell::new(None));

    // Startup: install bundled symbolic icon theme, load Adwaita semantic CSS, register global actions & shortcuts.
    {
        let guard_slot = Rc::clone(&icon_guard);
        let ctrl_slot = Rc::clone(&active_controller);
        app.connect_startup(move |app| {
            *guard_slot.borrow_mut() = Some(icons::install_icon_theme());
            style::load_css();
            register_app_actions_and_accels(app, Rc::clone(&ctrl_slot));
        });
    }

    // Activate: either run deterministic `--screenshot-demo <out_dir>` or launch normal interactive inbox.
    {
        let engine_slot = Rc::clone(&active_engine);
        let ctrl_slot = Rc::clone(&active_controller);
        let demo_dir = demo_out_dir.clone();
        app.connect_activate(move |app| {
            if let Some(dir) = &demo_dir {
                demo::run_screenshot_demo(app, dir.clone());
                return;
            }

            if let Some(win) = app.active_window() {
                win.present();
                return;
            }

            // Re-activation after window close: reuse the existing Engine & controller instead of
            // spawning duplicate engines, event bridges, or D-Bus monitors.
            let existing_ctrl = ctrl_slot.borrow().clone();
            if let Some(controller) = existing_ctrl {
                controller.clear_listeners();
                let main_win = ForgeCueWindow::build(controller, 1240, 800);
                main_win.window.present();
                return;
            }

            let engine = match Engine::builder().config(EngineConfig::default()).build() {
                Ok(e) => e,
                Err(err) => {
                    error!(error = %err, "failed to initialize ForgeCue Engine");
                    return;
                }
            };

            let controller = AppController::new(engine.clone(), app.clone(), false);
            controller.start_event_bridge();
            platform::attach_network_monitor(engine.clone());
            platform::spawn_logind_sleep_monitor(engine.clone());

            let main_win = ForgeCueWindow::build(controller.clone(), 1240, 800);
            main_win.window.present();

            *engine_slot.borrow_mut() = Some(engine.clone());
            *ctrl_slot.borrow_mut() = Some(controller.clone());

            // Start Engine background schedulers and initial sync on Tokio.
            runtime::run_on_tokio_then_glib(
                async move {
                    engine.start().await?;
                    if !engine.accounts().list().is_empty() {
                        let _ = engine.notifications().refresh(false, None).await;
                    }
                    Ok::<(), forgecue::ForgeCueError>(())
                },
                move |res| match res {
                    Ok(()) => {
                        info!("ForgeCue Engine started");
                        controller.notify_listeners();
                        updater::run_startup_check(controller.clone());
                    }
                    Err(err) => {
                        error!(error = %err, "ForgeCue Engine failed to start");
                        controller.show_toast(err.message());
                    }
                },
            );
        });
    }

    // Shutdown: gracefully stop ForgeCue Engine, release controller, and drop runtime icon theme guard.
    {
        let engine_slot = Rc::clone(&active_engine);
        let ctrl_slot = Rc::clone(&active_controller);
        let guard_slot = Rc::clone(&icon_guard);
        app.connect_shutdown(move |_| {
            let maybe_ctrl = ctrl_slot.borrow_mut().take();
            if let Some(ctrl) = maybe_ctrl {
                ctrl.clear_listeners();
            }
            let maybe_engine = engine_slot.borrow_mut().take();
            if let Some(engine) = maybe_engine {
                let _ = runtime::runtime().block_on(engine.shutdown());
            }
            let _ = guard_slot.borrow_mut().take();
        });
    }

    // Pass only argv[0] to GTK so custom CLI flags like `--screenshot-demo` are handled cleanly.
    let gtk_args: Vec<&str> = raw_args.first().map(String::as_str).into_iter().collect();
    app.run_with_args(&gtk_args)
}

fn register_app_actions_and_accels(
    app: &adw::Application,
    ctrl_slot: Rc<RefCell<Option<AppController>>>,
) {
    let act_quit = gio::SimpleAction::new("quit", None);
    {
        let app_c = app.clone();
        act_quit.connect_activate(move |_, _| app_c.quit());
    }
    app.add_action(&act_quit);

    let act_present = gio::SimpleAction::new("present-window", None);
    {
        let app_c = app.clone();
        act_present.connect_activate(move |_, _| {
            if let Some(win) = app_c.active_window() {
                win.present();
            } else {
                app_c.activate();
            }
        });
    }
    app.add_action(&act_present);

    wire_desktop_notification_actions(app, ctrl_slot);

    app.set_accels_for_action("app.quit", &["<Primary>q"]);
    app.set_accels_for_action("win.refresh", &["<Primary>r"]);
    app.set_accels_for_action("win.search", &["<Primary>f"]);
    app.set_accels_for_action("win.toggle-sidebar", &["F9"]);
    app.set_accels_for_action("win.preferences", &["<Primary>comma"]);
    app.set_accels_for_action("win.shortcuts", &["<Primary>question"]);
}

fn wire_desktop_notification_actions(
    app: &adw::Application,
    ctrl_slot: Rc<RefCell<Option<AppController>>>,
) {
    let str_param = Some(glib::VariantTy::STRING);

    let act_open = gio::SimpleAction::new("open-notification", str_param);
    {
        let ctrl_slot_c = Rc::clone(&ctrl_slot);
        let app_c = app.clone();
        act_open.connect_activate(move |_, param| {
            let needs_activate = ctrl_slot_c.borrow().is_none();
            if needs_activate {
                app_c.activate();
            }
            let maybe_ctrl = ctrl_slot_c.borrow().clone();
            if let Some(ctrl) = maybe_ctrl
                && let Some(key) = param.and_then(|v| v.str())
                && let Some((aid, nid)) = ctrl.find_account_and_id_by_composite_key(key)
            {
                ctrl.focus_notification_by_key(key.to_string());
                ctrl.open_notification(aid, nid);
            }
            if let Some(win) = app_c.active_window() {
                win.present();
            } else {
                app_c.activate();
            }
        });
    }
    app.add_action(&act_open);

    let act_mark_read = gio::SimpleAction::new("mark-read-notification", str_param);
    {
        let ctrl_slot_c = ctrl_slot;
        let app_c = app.clone();
        act_mark_read.connect_activate(move |_, param| {
            let Some(key) = param.and_then(|v| v.str()).map(ToOwned::to_owned) else {
                return;
            };

            // Warm launch: reuse the running AppController without creating extra Engines.
            let maybe_ctrl = ctrl_slot_c.borrow().clone();
            if let Some(ctrl) = maybe_ctrl {
                if let Some((aid, nid)) = ctrl.find_account_and_id_by_composite_key(&key) {
                    ctrl.mark_as_read(aid, vec![nid]);
                }
                return;
            }

            // Cold launch from a GNOME desktop notification button: hold the GApplication and
            // execute mark-as-read headlessly without presenting the main window.
            let hold_guard = app_c.hold();
            let app_withdraw = app_c.clone();
            runtime::run_on_tokio_then_glib(
                async move {
                    let engine = Engine::builder().config(EngineConfig::default()).build()?;
                    let target = engine
                        .snapshot()
                        .account_notifications
                        .into_iter()
                        .flat_map(|b| b.notifications)
                        .find(|n| n.composite_key() == key)
                        .map(|n| (n.account_id, n.id));
                    let mut result = Ok(());
                    let mut has_remaining_unread = false;
                    if let Some((aid, nid)) = target {
                        result = engine
                            .notifications()
                            .mark_as_read(&aid, &[nid], None)
                            .await
                            .map(|_| ());
                        has_remaining_unread = engine.snapshot().unread_count > 0;
                    }
                    let _ = engine.shutdown().await;
                    result.map(|()| (key, has_remaining_unread))
                },
                move |res| {
                    match res {
                        Ok((key, has_remaining_unread)) => {
                            platform::withdraw_desktop_notifications(
                                &app_withdraw,
                                &[key],
                                has_remaining_unread,
                            );
                        }
                        Err(err) => {
                            error!(error = %err, "headless mark-read-notification failed");
                        }
                    }
                    drop(hold_guard);
                },
            );
        });
    }
    app.add_action(&act_mark_read);
}
