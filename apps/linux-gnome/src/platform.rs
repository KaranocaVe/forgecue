//! Native Linux / GNOME platform integrations:
//! - `gio::Notification` with interactive Open & Mark Read action callbacks
//! - `gio::NetworkMonitor` wired directly to `engine.notify_network_change(...)`
//! - `zbus` system D-Bus subscription to `org.freedesktop.login1.Manager::PrepareForSleep`
//!   wired directly to `engine.notify_system_sleep()` / `engine.notify_system_wake()`

use std::cell::RefCell;
use std::collections::HashSet;

use forgecue::{Engine, Notification};
use gtk4::gio;
use gtk4::glib;
use gtk4::prelude::*;
use libadwaita as adw;
use tracing::{debug, info, warn};

use crate::i18n::{self, tr, tr_fmt, trn};
use crate::runtime;

/// Monitor `gio::NetworkMonitor` reachability changes and forward them into `Engine`.
pub fn attach_network_monitor(engine: Engine) {
    let monitor = gio::NetworkMonitor::default();
    engine.notify_network_change(monitor.is_network_available());
    monitor.connect_network_changed(move |_mon, available| {
        debug!(online = available, "gio::NetworkMonitor status changed");
        engine.notify_network_change(available);
    });
}

/// Subscribe to `org.freedesktop.login1.Manager::PrepareForSleep(bool)` on the system D-Bus
/// via `zbus` inside the background Tokio runtime. Fails gracefully in containers or sessions
/// without systemd-logind.
pub fn spawn_logind_sleep_monitor(engine: Engine) {
    runtime::spawn(async move {
        let Ok(conn) = zbus::Connection::system().await else {
            debug!("system D-Bus unavailable; skipping login1 PrepareForSleep monitor");
            return;
        };

        let Ok(proxy) = zbus::Proxy::new(
            &conn,
            "org.freedesktop.login1",
            "/org/freedesktop/login1",
            "org.freedesktop.login1.Manager",
        )
        .await
        else {
            debug!("login1 Manager proxy unavailable");
            return;
        };

        let Ok(mut stream) = proxy.receive_signal("PrepareForSleep").await else {
            debug!("could not subscribe to PrepareForSleep signal");
            return;
        };

        info!("subscribed to org.freedesktop.login1.Manager::PrepareForSleep");
        while let Some(msg) = next_signal(&mut stream).await {
            match msg.body().deserialize::<bool>() {
                Ok(true) => {
                    info!("system entering sleep; pausing ForgeCue engine");
                    engine.notify_system_sleep();
                }
                Ok(false) => {
                    info!("system woke from sleep; triggering ForgeCue recovery sync");
                    engine.notify_system_wake();
                }
                Err(err) => {
                    warn!(error = %err, "failed to deserialize PrepareForSleep signal payload");
                }
            }
        }
    });
}

async fn next_signal(stream: &mut zbus::proxy::SignalStream<'_>) -> Option<zbus::Message> {
    use std::future::poll_fn;
    use std::pin::Pin;
    use std::task::Poll;

    poll_fn(|cx| {
        let pinned = Pin::new(&mut *stream);
        match futures_poll_stream(pinned, cx) {
            Poll::Ready(item) => Poll::Ready(item),
            Poll::Pending => Poll::Pending,
        }
    })
    .await
}

fn futures_poll_stream(
    stream: std::pin::Pin<&mut zbus::proxy::SignalStream<'_>>,
    cx: &mut std::task::Context<'_>,
) -> std::task::Poll<Option<zbus::Message>> {
    use futures_core::Stream;
    stream.poll_next(cx)
}

const BATCH_NOTIFICATION_ID: &str = "forgecue-batch";

thread_local! {
    static ACTIVE_BATCH_KEYS: RefCell<HashSet<String>> = RefCell::new(HashSet::new());
}

/// Emit native GNOME desktop notifications (`gio::Notification`) for newly arrived unread items.
pub fn send_desktop_notifications(app: &adw::Application, items: &[Notification]) {
    if items.is_empty() {
        return;
    }

    if items.len() > 3 {
        let notif = gio::Notification::new("ForgeCue");
        let count = items.len() as u64;
        let count_str = count.to_string();
        let body = tr_fmt(
            trn(
                "{n} new developer notification",
                "{n} new developer notifications",
                count,
            ),
            &[("n", &count_str)],
        );
        notif.set_body(Some(&body));
        notif.set_default_action("app.present-window");
        ACTIVE_BATCH_KEYS.with(|slot| {
            let mut keys = slot.borrow_mut();
            keys.clear();
            keys.extend(items.iter().map(Notification::composite_key));
        });
        app.send_notification(Some(BATCH_NOTIFICATION_ID), &notif);
        return;
    }

    for item in items {
        let container = crate::views::clean_container_label(
            &item.repository.full_name,
            Some(item.repository.kind),
        );
        let title = format!("{} · {}", container, i18n::forge_label(&item.forge));
        let notif = gio::Notification::new(&title);
        notif.set_body(Some(&item.subject.title));
        let key = item.composite_key();
        let target = glib::Variant::from(key.as_str());
        notif.set_default_action_and_target_value("app.open-notification", Some(&target));
        notif.add_button_with_target_value(
            tr("Mark Read"),
            "app.mark-read-notification",
            Some(&target),
        );
        app.send_notification(Some(&key), &notif);
    }
}

/// Withdraw GNOME desktop notifications whose composite keys have been read/cleared.
/// Also withdraws the coalesced batch notification when no unread notifications remain
/// or once every item represented by the active batch has been cleared.
pub fn withdraw_desktop_notifications(
    app: &adw::Application,
    composite_keys: &[String],
    has_remaining_unread: bool,
) {
    for key in composite_keys {
        app.withdraw_notification(key);
    }

    let should_withdraw_batch = ACTIVE_BATCH_KEYS.with(|slot| {
        let mut keys = slot.borrow_mut();
        let had_batch = !keys.is_empty();
        for key in composite_keys {
            keys.remove(key);
        }
        if !has_remaining_unread {
            keys.clear();
            true
        } else {
            had_batch && keys.is_empty()
        }
    });

    if should_withdraw_batch {
        app.withdraw_notification(BATCH_NOTIFICATION_ID);
    }
}
