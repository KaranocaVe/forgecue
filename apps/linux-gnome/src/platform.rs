//! Native Linux / GNOME platform integrations:
//! - `gio::Notification` with interactive Open & Mark Read action callbacks, planned via
//!   Core's `forgecue::BurstNotificationPlanner`
//! - `gio::NetworkMonitor` wired directly to `engine.notify_network_change(...)`
//! - `zbus` system D-Bus subscription to `org.freedesktop.login1.Manager::PrepareForSleep`
//!   wired directly to `engine.notify_system_sleep()` / `engine.notify_system_wake()` with
//!   clean `CancellationToken` shutdown

use std::cell::RefCell;

use forgecue::{BurstNotificationPlanner, CancellationToken, DeliveryPlan, Engine, Notification};
use gtk4::gio;
use gtk4::glib;
use gtk4::prelude::*;
use libadwaita as adw;
use tracing::{debug, info, warn};

use crate::i18n::{self, tr, tr_fmt, trn};
use crate::runtime;

/// RAII guard disconnecting the `gio::NetworkMonitor` signal handler on application shutdown
/// so the singleton monitor never retains a stale `Engine` clone.
pub(crate) struct NetworkMonitorGuard {
    monitor: glib::WeakRef<gio::NetworkMonitor>,
    handler_id: Option<glib::SignalHandlerId>,
}

impl Drop for NetworkMonitorGuard {
    fn drop(&mut self) {
        if let (Some(mon), Some(id)) = (self.monitor.upgrade(), self.handler_id.take()) {
            mon.disconnect(id);
        }
    }
}

/// Monitor `gio::NetworkMonitor` reachability changes and forward them into `Engine`.
pub(crate) fn attach_network_monitor(engine: Engine) -> NetworkMonitorGuard {
    let monitor = gio::NetworkMonitor::default();
    engine.notify_network_change(monitor.is_network_available());
    let handler_id = monitor.connect_network_changed(move |_mon, available| {
        debug!(online = available, "gio::NetworkMonitor status changed");
        engine.notify_network_change(available);
    });
    NetworkMonitorGuard {
        monitor: monitor.downgrade(),
        handler_id: Some(handler_id),
    }
}

/// Subscribe to `org.freedesktop.login1.Manager::PrepareForSleep(bool)` on the system D-Bus
/// via `zbus` inside the background Tokio runtime. Exits promptly when `cancel` is triggered
/// so no detached task ever leaks an `Engine` clone on shutdown.
pub(crate) fn spawn_logind_sleep_monitor(
    engine: Engine,
    cancel: CancellationToken,
) -> tokio::task::JoinHandle<()> {
    runtime::spawn(async move {
        let Some(conn) = connect_system_bus(&cancel).await else {
            return;
        };
        let Some(proxy) = create_login1_proxy(&conn, &cancel).await else {
            return;
        };
        let Some(mut stream) = subscribe_prepare_for_sleep(&proxy, &cancel).await else {
            return;
        };

        info!("subscribed to org.freedesktop.login1.Manager::PrepareForSleep");
        loop {
            let msg = tokio::select! {
                () = cancel.cancelled() => {
                    debug!("stopping login1 PrepareForSleep monitor on shutdown");
                    break;
                }
                maybe_msg = next_signal(&mut stream) => match maybe_msg {
                    Some(msg) => msg,
                    None => break,
                }
            };
            handle_sleep_signal(&engine, &msg);
        }
    })
}

async fn connect_system_bus(cancel: &CancellationToken) -> Option<zbus::Connection> {
    tokio::select! {
        () = cancel.cancelled() => None,
        res = zbus::Connection::system() => {
            res.map_or_else(
                |_| {
                    debug!("system D-Bus unavailable; skipping login1 PrepareForSleep monitor");
                    None
                },
                Some,
            )
        }
    }
}

async fn create_login1_proxy<'a>(
    conn: &zbus::Connection,
    cancel: &CancellationToken,
) -> Option<zbus::Proxy<'a>> {
    tokio::select! {
        () = cancel.cancelled() => None,
        res = zbus::Proxy::new(
            conn,
            "org.freedesktop.login1",
            "/org/freedesktop/login1",
            "org.freedesktop.login1.Manager",
        ) => {
            res.map_or_else(
                |_| {
                    debug!("login1 Manager proxy unavailable");
                    None
                },
                Some,
            )
        }
    }
}

async fn subscribe_prepare_for_sleep<'a>(
    proxy: &zbus::Proxy<'a>,
    cancel: &CancellationToken,
) -> Option<zbus::proxy::SignalStream<'a>> {
    tokio::select! {
        () = cancel.cancelled() => None,
        res = proxy.receive_signal("PrepareForSleep") => {
            res.map_or_else(
                |_| {
                    debug!("could not subscribe to PrepareForSleep signal");
                    None
                },
                Some,
            )
        }
    }
}

fn handle_sleep_signal(engine: &Engine, msg: &zbus::Message) {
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

async fn next_signal(stream: &mut zbus::proxy::SignalStream<'_>) -> Option<zbus::Message> {
    use std::future::poll_fn;
    use std::pin::Pin;

    poll_fn(|cx| futures_poll_stream(Pin::new(&mut *stream), cx)).await
}

fn futures_poll_stream(
    stream: std::pin::Pin<&mut zbus::proxy::SignalStream<'_>>,
    cx: &mut std::task::Context<'_>,
) -> std::task::Poll<Option<zbus::Message>> {
    use futures_core::Stream;
    stream.poll_next(cx)
}

thread_local! {
    static NOTIFICATION_PLANNER: RefCell<BurstNotificationPlanner> =
        RefCell::new(BurstNotificationPlanner::new());
}

/// Reset the GLib-thread `BurstNotificationPlanner` state on shutdown.
pub(crate) fn reset_notification_planner() {
    NOTIFICATION_PLANNER.with(|slot| slot.borrow_mut().reset());
}

/// Emit native GNOME desktop notifications (`gio::Notification`) for newly arrived unread items
/// using Core's deterministic [`BurstNotificationPlanner`].
pub(crate) fn send_desktop_notifications(app: &adw::Application, items: &[Notification]) {
    let plan = plan_desktop_arrival(items);
    if !plan.is_empty() {
        apply_delivery_plan(app, &plan);
    }
}

/// Withdraw GNOME desktop notifications whose composite keys have been read/cleared.
/// Delegates batch-summary and leftover individual withdrawal rules to Core's
/// [`BurstNotificationPlanner`].
pub(crate) fn withdraw_desktop_notifications(
    app: &adw::Application,
    composite_keys: &[String],
    has_remaining_unread: bool,
) {
    let plan = plan_desktop_withdrawal(composite_keys, has_remaining_unread);
    if !plan.is_empty() {
        apply_delivery_plan(app, &plan);
    }
}

fn plan_desktop_arrival(items: &[Notification]) -> DeliveryPlan {
    NOTIFICATION_PLANNER.with(|slot| slot.borrow_mut().plan_arrival(items))
}

fn plan_desktop_withdrawal(composite_keys: &[String], has_remaining_unread: bool) -> DeliveryPlan {
    NOTIFICATION_PLANNER.with(|slot| {
        slot.borrow_mut()
            .plan_withdrawal(composite_keys, has_remaining_unread)
    })
}

fn apply_delivery_plan(app: &adw::Application, plan: &DeliveryPlan) {
    for id in &plan.withdraw_ids {
        app.withdraw_notification(id);
    }

    if let Some(summary) = &plan.summary {
        let notif = gio::Notification::new("ForgeCue");
        let count = summary.count as u64;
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
        app.send_notification(Some(&summary.notification_id), &notif);
    }

    for item in &plan.individual {
        let container = item.display_container_name();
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

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used)]

    use std::time::Duration;

    use chrono::Utc;
    use forgecue::{
        AccountId, AuthMethod, BATCH_NOTIFICATION_ID, ContainerKind, EngineConfig, ForgeKind,
        NotificationReason, Repository, RepositoryOwner, Subject, SubjectType, Url, UserType,
    };

    use super::*;

    fn mk_notif(id: &str) -> Notification {
        Notification {
            id: id.to_string(),
            account_id: AccountId::generate(
                &ForgeKind::GitHub,
                "github.com",
                "1",
                AuthMethod::PersonalAccessToken,
            ),
            forge: ForgeKind::GitHub,
            unread: true,
            updated_at: Utc::now(),
            reason: NotificationReason::Mention,
            subject: Subject::base(format!("Issue {id}"), SubjectType::Issue, None, None),
            repository: Repository {
                name: "forgecue".to_string(),
                full_name: "org/forgecue".to_string(),
                html_url: Url::parse("https://github.com/org/forgecue").expect("url"),
                owner: RepositoryOwner {
                    login: "org".to_string(),
                    avatar_url: None,
                    user_type: UserType::Organization,
                },
                kind: ContainerKind::Repository,
            },
            order: 0,
            forge_metadata: None,
        }
    }

    #[test]
    fn desktop_notification_planner_coalesces_bursts_and_withdraws_batch() {
        reset_notification_planner();

        let small = vec![mk_notif("1"), mk_notif("2")];
        let plan_small = plan_desktop_arrival(&small);
        assert_eq!(plan_small.individual.len(), 2);
        assert!(plan_small.summary.is_none());

        let burst = vec![mk_notif("3"), mk_notif("4"), mk_notif("5"), mk_notif("6")];
        let keys: Vec<String> = burst.iter().map(Notification::composite_key).collect();
        let plan_burst = plan_desktop_arrival(&burst);
        assert_eq!(plan_burst.individual.len(), 0);
        let summary = plan_burst.summary.expect("coalesced batch");
        assert_eq!(summary.notification_id, BATCH_NOTIFICATION_ID);
        assert_eq!(summary.count, 4);

        let cleared = plan_desktop_withdrawal(&keys, true);
        assert!(
            cleared
                .withdraw_ids
                .contains(&BATCH_NOTIFICATION_ID.to_string())
        );

        reset_notification_planner();
    }

    #[test]
    fn sleep_monitor_exits_promptly_on_cancellation() {
        runtime::runtime().block_on(async {
            let engine = Engine::builder()
                .config(EngineConfig::ephemeral())
                .build()
                .expect("ephemeral engine");
            let cancel = CancellationToken::new();
            let handle = spawn_logind_sleep_monitor(engine.clone(), cancel.clone());
            cancel.cancel();

            let joined = tokio::time::timeout(Duration::from_secs(2), handle).await;
            assert!(
                joined.is_ok(),
                "sleep monitor task must terminate promptly after cancellation"
            );
            engine.shutdown().await.expect("shutdown");
        });
    }
}
