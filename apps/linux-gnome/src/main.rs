//! ForgeCue native Linux GNOME (GTK 4 + Libadwaita) application entry point.
//!
//! Strictly enforces `#![forbid(unsafe_code)]`, runs `adw::Application::run` directly on the
//! GLib main thread (NEVER inside `#[tokio::main]`), and delegates all business logic to
//! `forgecue::Engine`.

#![forbid(unsafe_code)]

#[cfg(feature = "screenshot-demo")]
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
#[cfg(feature = "screenshot-demo")]
use std::path::PathBuf;
use std::rc::Rc;

use forgecue::{CancellationToken, Engine, EngineConfig};
use gtk4::gio;
use gtk4::glib;
use gtk4::prelude::*;
use libadwaita as adw;
use tracing::{error, info};

use crate::state::AppController;
use crate::window::ForgeCueWindow;

const APP_ID: &str = "io.forgecue.Gnome";

#[cfg(feature = "screenshot-demo")]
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

struct AppResources {
    icon_guard: RefCell<Option<icons::IconThemeGuard>>,
    network_guard: RefCell<Option<platform::NetworkMonitorGuard>>,
    sleep_cancel: RefCell<Option<CancellationToken>>,
    sleep_handle: RefCell<Option<tokio::task::JoinHandle<()>>>,
    engine: RefCell<Option<Engine>>,
    controller: RefCell<Option<AppController>>,
}

impl AppResources {
    fn new() -> Rc<Self> {
        Rc::new(Self {
            icon_guard: RefCell::new(None),
            network_guard: RefCell::new(None),
            sleep_cancel: RefCell::new(None),
            sleep_handle: RefCell::new(None),
            engine: RefCell::new(None),
            controller: RefCell::new(None),
        })
    }
}

fn main() -> glib::ExitCode {
    let raw_args: Vec<String> = std::env::args().collect();

    #[cfg(feature = "screenshot-demo")]
    let demo_out_dir = parse_screenshot_demo_dir(&raw_args);
    #[cfg(feature = "screenshot-demo")]
    let is_demo_launch = demo_out_dir.is_some();
    #[cfg(not(feature = "screenshot-demo"))]
    let is_demo_launch = false;

    // Velopack must run before GTK/Adwaita initialization; skip only for deterministic screenshot demos.
    if !is_demo_launch {
        velopack::VelopackApp::build().run();
    }

    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();

    let flags = if is_demo_launch {
        gio::ApplicationFlags::NON_UNIQUE
    } else {
        gio::ApplicationFlags::FLAGS_NONE
    };

    let app = adw::Application::builder()
        .application_id(APP_ID)
        .flags(flags)
        .build();

    let resources = AppResources::new();

    {
        let res = Rc::clone(&resources);
        app.connect_startup(move |app| {
            *res.icon_guard.borrow_mut() = Some(icons::install_icon_theme());
            style::load_css();
            register_app_actions_and_accels(app, Rc::clone(&res));
        });
    }

    {
        let res = Rc::clone(&resources);
        #[cfg(feature = "screenshot-demo")]
        let demo_dir = demo_out_dir;
        app.connect_activate(move |app| {
            #[cfg(feature = "screenshot-demo")]
            if let Some(dir) = &demo_dir {
                demo::run_screenshot_demo(app, dir.clone());
                return;
            }
            activate_main_window(app, &res);
        });
    }

    {
        let res = Rc::clone(&resources);
        app.connect_shutdown(move |_| {
            shutdown_resources(&res);
        });
    }

    // Pass only argv[0] to GTK so custom CLI flags are never rejected by GApplication.
    let gtk_args: Vec<&str> = raw_args.first().map(String::as_str).into_iter().collect();
    app.run_with_args(&gtk_args)
}

fn activate_main_window(app: &adw::Application, res: &AppResources) {
    if let Some(win) = app.active_window() {
        win.present();
        return;
    }

    // Re-activation after window close: reuse the existing Engine & controller instead of
    // spawning duplicate engines, event bridges, or D-Bus monitors.
    let existing_ctrl = res.controller.borrow().clone();
    if let Some(controller) = existing_ctrl {
        let main_win = ForgeCueWindow::build(&controller, 1240, 800);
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

    let controller = AppController::new(engine.clone(), app.clone());
    controller.start_event_bridge();
    let net_guard = platform::attach_network_monitor(engine.clone());
    let sleep_cancel = CancellationToken::new();
    let sleep_handle = platform::spawn_logind_sleep_monitor(engine.clone(), sleep_cancel.clone());

    let main_win = ForgeCueWindow::build(&controller, 1240, 800);
    main_win.window.present();

    *res.network_guard.borrow_mut() = Some(net_guard);
    *res.sleep_cancel.borrow_mut() = Some(sleep_cancel);
    *res.sleep_handle.borrow_mut() = Some(sleep_handle);
    *res.engine.borrow_mut() = Some(engine.clone());
    *res.controller.borrow_mut() = Some(controller.clone());

    // Start Engine background schedulers and initial sync on Tokio.
    runtime::run_on_tokio_then_glib(
        async move {
            engine.start().await?;
            if !engine.accounts().list().is_empty() {
                let _ = engine.notifications().refresh(false, None).await;
            }
            Ok::<(), forgecue::ForgeCueError>(())
        },
        move |start_res| match start_res {
            Ok(()) => {
                info!("ForgeCue Engine started");
                controller.notify_listeners();
                updater::run_startup_check(controller.clone());
            }
            Err(err) => {
                error!(error = %err, "ForgeCue Engine failed to start");
                controller.show_toast(i18n::error_description(err.kind()));
            }
        },
    );
}

fn shutdown_resources(res: &AppResources) {
    if let Some(cancel) = res.sleep_cancel.borrow_mut().take() {
        cancel.cancel();
    }
    if let Some(handle) = res.sleep_handle.borrow_mut().take() {
        runtime::runtime().block_on(async move {
            let _ = tokio::time::timeout(std::time::Duration::from_secs(2), handle).await;
        });
    }
    let _ = res.network_guard.borrow_mut().take();
    if let Some(ctrl) = res.controller.borrow_mut().take() {
        ctrl.clear_listeners();
    }
    platform::reset_notification_planner();
    if let Some(engine) = res.engine.borrow_mut().take() {
        let _ = runtime::runtime().block_on(engine.shutdown());
    }
    let _ = res.icon_guard.borrow_mut().take();
}

fn register_app_actions_and_accels(app: &adw::Application, res: Rc<AppResources>) {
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

    wire_desktop_notification_actions(app, res);

    app.set_accels_for_action("app.quit", &["<Primary>q"]);
    app.set_accels_for_action("win.refresh", &["<Primary>r"]);
    app.set_accels_for_action("win.search", &["<Primary>f"]);
    app.set_accels_for_action("win.toggle-sidebar", &["F9"]);
    app.set_accels_for_action("win.preferences", &["<Primary>comma"]);
    app.set_accels_for_action("win.shortcuts", &["<Primary>question"]);
}

fn wire_desktop_notification_actions(app: &adw::Application, res: Rc<AppResources>) {
    let str_param = Some(glib::VariantTy::STRING);

    let act_open = gio::SimpleAction::new("open-notification", str_param);
    {
        let res_c = Rc::clone(&res);
        let app_c = app.clone();
        act_open.connect_activate(move |_, param| {
            let needs_activate = res_c.controller.borrow().is_none();
            if needs_activate {
                app_c.activate();
            }
            let maybe_ctrl = res_c.controller.borrow().clone();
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
        let app_c = app.clone();
        act_mark_read.connect_activate(move |_, param| {
            let Some(key) = param.and_then(|v| v.str()).map(ToOwned::to_owned) else {
                return;
            };

            let maybe_ctrl = res.controller.borrow().clone();
            if let Some(ctrl) = maybe_ctrl {
                if let Some((aid, nid)) = ctrl.find_account_and_id_by_composite_key(&key) {
                    ctrl.mark_as_read(aid, vec![nid]);
                }
                return;
            }

            run_headless_mark_read(&app_c, key);
        });
    }
    app.add_action(&act_mark_read);
}

fn run_headless_mark_read(app: &adw::Application, key: String) {
    let hold_guard = app.hold();
    let app_withdraw = app.clone();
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
}
