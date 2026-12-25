//! Reactive GTK main-thread application controller wrapping `forgecue::Engine`.
//!
//! Zero business logic is duplicated here: every query, grouping, facet count, capability
//! lookup, and notification mutation calls `forgecue::Engine` directly.

use std::cell::RefCell;
use std::rc::Rc;

use forgecue::{
    AccountId, ContainerSummary, Engine, EngineStateSnapshot, EventStreamItem, FilterFacetCounts,
    FilterSet, ForgeCapabilities, GroupBy, InboxCategory, Notification, NotificationGroup,
    NotificationQuery, SortOrder, StateEvent, SyncProgress, UrlResolveIntent,
};
use gtk4::glib;
use gtk4::prelude::*;
use libadwaita as adw;
use tracing::{debug, warn};

use crate::i18n::{self, tr};
use crate::platform;
use crate::runtime;
use crate::style;

/// Active left-sidebar navigation target.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NavSelection {
    SmartView(InboxCategory),
    Account(AccountId),
    Container {
        account_id: AccountId,
        full_name: String,
    },
}

impl Default for NavSelection {
    fn default() -> Self {
        Self::SmartView(InboxCategory::All)
    }
}

/// Active view-level query and selection state.
#[derive(Debug, Clone)]
pub struct UiState {
    pub nav: NavSelection,
    pub search_query: String,
    pub sort_order: SortOrder,
    pub show_read: bool,
    pub selected_key: Option<String>,
    /// True when the narrow inner NavigationSplitView should navigate to detail content.
    pub detail_requested: bool,
}

impl Default for UiState {
    fn default() -> Self {
        Self {
            nav: NavSelection::SmartView(InboxCategory::All),
            search_query: String::new(),
            sort_order: SortOrder::Stabilized,
            show_read: true,
            selected_key: None,
            detail_requested: false,
        }
    }
}

type Listener = Rc<dyn Fn()>;

struct Inner {
    engine: Engine,
    app: adw::Application,
    demo_mode: bool,
    toast_overlay: RefCell<Option<adw::ToastOverlay>>,
    ui: RefCell<UiState>,
    snapshot: RefCell<EngineStateSnapshot>,
    progress: RefCell<SyncProgress>,
    listeners: RefCell<Vec<Listener>>,
}

/// Cheaply cloneable main-thread handle to ForgeCue's UI state and Engine bridge.
#[derive(Clone)]
pub struct AppController {
    inner: Rc<Inner>,
}

impl AppController {
    /// Construct a controller bound to `engine` and `app`.
    pub fn new(engine: Engine, app: adw::Application, demo_mode: bool) -> Self {
        let cfg = engine.config().get();
        i18n::set_language(cfg.ui.language);
        style::apply_theme(cfg.ui.theme);

        let snapshot = engine.snapshot();
        Self {
            inner: Rc::new(Inner {
                engine,
                app,
                demo_mode,
                toast_overlay: RefCell::new(None),
                ui: RefCell::new(UiState::default()),
                snapshot: RefCell::new(snapshot),
                progress: RefCell::new(SyncProgress::default()),
                listeners: RefCell::new(Vec::new()),
            }),
        }
    }

    pub fn engine(&self) -> &Engine {
        &self.inner.engine
    }

    pub fn app(&self) -> &adw::Application {
        &self.inner.app
    }

    pub fn is_demo_mode(&self) -> bool {
        self.inner.demo_mode
    }

    pub fn set_toast_overlay(&self, overlay: adw::ToastOverlay) {
        *self.inner.toast_overlay.borrow_mut() = Some(overlay);
    }

    pub fn show_toast(&self, message: &str) {
        if let Some(overlay) = self.inner.toast_overlay.borrow().as_ref() {
            let toast = adw::Toast::new(message);
            toast.set_timeout(3);
            overlay.add_toast(toast);
        }
    }

    /// Subscribe a UI refresh callback executed on the GLib main thread on every state update.
    pub fn on_change<F: Fn() + 'static>(&self, callback: F) {
        self.inner.listeners.borrow_mut().push(Rc::new(callback));
    }

    /// Notify all subscribed UI components to re-render from current state.
    pub fn notify_listeners(&self) {
        let snapshot = self.inner.engine.snapshot();
        *self.inner.snapshot.borrow_mut() = snapshot;
        let listeners: Vec<Listener> = self.inner.listeners.borrow().clone();
        for cb in listeners {
            cb();
        }
    }

    pub fn snapshot(&self) -> EngineStateSnapshot {
        self.inner.snapshot.borrow().clone()
    }

    pub fn progress(&self) -> SyncProgress {
        self.inner.progress.borrow().clone()
    }

    pub fn ui_state(&self) -> UiState {
        self.inner.ui.borrow().clone()
    }

    pub fn set_nav(&self, nav: NavSelection) {
        {
            let mut ui = self.inner.ui.borrow_mut();
            if ui.nav == nav {
                return;
            }
            ui.nav = nav;
            ui.detail_requested = false;
        }
        self.notify_listeners();
    }

    pub fn set_search_query(&self, query: String) {
        {
            let mut ui = self.inner.ui.borrow_mut();
            if ui.search_query == query {
                return;
            }
            ui.search_query = query;
        }
        self.notify_listeners();
    }

    pub fn set_sort_order(&self, sort_order: SortOrder) {
        {
            let mut ui = self.inner.ui.borrow_mut();
            if ui.sort_order == sort_order {
                return;
            }
            ui.sort_order = sort_order;
        }
        self.notify_listeners();
    }

    pub fn set_show_read(&self, show_read: bool) {
        {
            let mut ui = self.inner.ui.borrow_mut();
            if ui.show_read == show_read {
                return;
            }
            ui.show_read = show_read;
        }
        self.notify_listeners();
    }

    pub fn select_notification(&self, composite_key: Option<String>, navigate_detail: bool) {
        {
            let mut ui = self.inner.ui.borrow_mut();
            ui.selected_key = composite_key;
            if navigate_detail {
                ui.detail_requested = true;
            }
        }
        self.notify_listeners();
    }

    pub fn clear_detail_request(&self) {
        self.inner.ui.borrow_mut().detail_requested = false;
    }

    /// Build a `forgecue::NotificationQuery` strictly combining portable config filters with active UI controls.
    pub fn build_query(&self) -> NotificationQuery {
        let cfg = self.inner.engine.config().get();
        let ui = self.inner.ui.borrow().clone();

        let mut filters = FilterSet {
            portable: cfg.filters,
            accounts: self.inner.engine.config().local_account_filters(),
            ..FilterSet::default()
        };

        if !ui.search_query.trim().is_empty() {
            filters.search_query = Some(ui.search_query);
        }

        if !ui.show_read {
            filters.unread_only = Some(true);
        }

        match ui.nav {
            NavSelection::SmartView(cat) => {
                if cat != InboxCategory::All {
                    filters.category = Some(cat);
                }
            }
            NavSelection::Account(aid) => {
                filters.accounts = vec![aid];
            }
            NavSelection::Container {
                account_id,
                full_name,
            } => {
                filters.accounts = vec![account_id];
                filters.repository = Some(full_name);
            }
        }

        NotificationQuery {
            filters,
            group_by: cfg.ui.group_by,
            sort_order: ui.sort_order,
            apply_account_filter: true,
            deduplicate_by_url: false,
            limit: None,
            offset: 0,
        }
    }

    /// Query grouped notifications directly from `forgecue::Engine`.
    pub fn query_groups(&self) -> Vec<NotificationGroup> {
        let query = self.build_query();
        self.inner.engine.notifications().query_groups(&query)
    }

    /// Query authoritative facet counts directly from `forgecue::Engine`.
    pub fn facet_counts(&self) -> FilterFacetCounts {
        self.inner.engine.notifications().facet_counts()
    }

    /// Query account-scoped container summaries directly from `forgecue::Engine`.
    pub fn container_summaries(&self) -> Vec<ContainerSummary> {
        self.inner.engine.notifications().container_summaries()
    }

    /// Resolve the currently selected notification, if present in the cache.
    pub fn selected_notification(&self) -> Option<Notification> {
        let key = self.inner.ui.borrow().selected_key.clone()?;
        // Find matching notification across current snapshot buckets (avoiding ambiguity on colons in AccountId).
        let snap = self.inner.snapshot.borrow();
        for bucket in &snap.account_notifications {
            for notif in &bucket.notifications {
                if notif.composite_key() == key {
                    return Some(notif.clone());
                }
            }
        }
        None
    }

    /// Look up live capabilities for an enrolled account directly from `forgecue::Engine`.
    pub fn capabilities_for(&self, account_id: &AccountId) -> ForgeCapabilities {
        self.inner
            .engine
            .capabilities()
            .for_account(account_id)
            .unwrap_or_else(|_| ForgeCapabilities::for_server())
    }

    /// Active header title for the currently selected sidebar item.
    pub fn active_view_title(&self) -> String {
        let ui = self.inner.ui.borrow();
        match &ui.nav {
            NavSelection::SmartView(cat) => i18n::smart_view_label(*cat).to_string(),
            NavSelection::Account(aid) => self
                .inner
                .engine
                .accounts()
                .get(aid)
                .map_or_else(|| tr("Account", "账户").to_string(), |a| a.display_handle()),
            NavSelection::Container {
                account_id,
                full_name,
            } => {
                let kind = self
                    .inner
                    .engine
                    .notifications()
                    .container_summaries()
                    .into_iter()
                    .find(|c| &c.account_id == account_id && &c.full_name == full_name)
                    .map(|c| c.container_kind);
                crate::views::clean_container_label(full_name, kind).to_string()
            }
        }
    }

    /// Start forwarding `Engine` state events and sync progress streams onto the GLib main loop.
    pub fn start_event_bridge(&self) {
        let (initial_snapshot, mut event_sub) =
            self.inner.engine.events().subscribe_with_snapshot();
        *self.inner.snapshot.borrow_mut() = initial_snapshot;
        let mut progress_sub = self.inner.engine.events().subscribe_progress();

        let (ev_tx, ev_rx) = async_channel::bounded::<EventStreamItem>(64);
        runtime::spawn(async move {
            while let Some(item) = event_sub.recv().await {
                if ev_tx.send(item).await.is_err() {
                    break;
                }
            }
        });

        let (prog_tx, prog_rx) = async_channel::bounded::<SyncProgress>(16);
        runtime::spawn(async move {
            while let Some(progress) = progress_sub.changed().await {
                if prog_tx.send(progress).await.is_err() {
                    break;
                }
            }
        });

        let ctrl_ev = self.clone();
        glib::spawn_future_local(async move {
            while let Ok(item) = ev_rx.recv().await {
                match item {
                    EventStreamItem::Event(event) => {
                        match &event {
                            StateEvent::NewNotificationsArrived { notifications, .. } => {
                                if !ctrl_ev.is_demo_mode() {
                                    let cfg = ctrl_ev.engine().config().get();
                                    if cfg.platform.show_notifications {
                                        platform::send_desktop_notifications(
                                            ctrl_ev.app(),
                                            notifications,
                                        );
                                    }
                                }
                            }
                            StateEvent::NotificationsCleared { composite_keys, .. } => {
                                if !ctrl_ev.is_demo_mode() {
                                    platform::withdraw_desktop_notifications(
                                        ctrl_ev.app(),
                                        composite_keys,
                                    );
                                }
                            }
                            StateEvent::ConfigChanged { .. } => {
                                let cfg = ctrl_ev.engine().config().get();
                                i18n::set_language(cfg.ui.language);
                                if !ctrl_ev.is_demo_mode() {
                                    style::apply_theme(cfg.ui.theme);
                                }
                            }
                            StateEvent::ActionFailed { failure, .. } => {
                                ctrl_ev.show_toast(&failure.error.message);
                            }
                            _ => {}
                        }
                        debug!(revision = event.revision(), "received ForgeCue StateEvent");
                        ctrl_ev.notify_listeners();
                    }
                    EventStreamItem::ResyncRequired { latest_revision } => {
                        debug!(latest_revision, "event stream resync required");
                        ctrl_ev.notify_listeners();
                    }
                    _ => {
                        ctrl_ev.notify_listeners();
                    }
                }
            }
        });

        let ctrl_prog = self.clone();
        glib::spawn_future_local(async move {
            while let Ok(progress) = prog_rx.recv().await {
                *ctrl_prog.inner.progress.borrow_mut() = progress;
                ctrl_prog.notify_listeners();
            }
        });
    }

    // ---- Async engine commands ----

    pub fn refresh(&self, force: bool) {
        let engine = self.inner.engine.clone();
        let ctrl = self.clone();
        runtime::run_on_tokio_then_glib(
            async move { engine.notifications().refresh(force, None).await },
            move |res| match res {
                Ok(snap) => {
                    ctrl.notify_listeners();
                    let msg = format!(
                        "{} ({})",
                        tr("Synced notifications", "通知已同步"),
                        snap.total_count
                    );
                    ctrl.show_toast(&msg);
                }
                Err(err) => {
                    warn!(error = %err, "refresh failed");
                    ctrl.show_toast(err.message());
                    ctrl.notify_listeners();
                }
            },
        );
    }

    pub fn set_group_by(&self, group_by: GroupBy) {
        match self.inner.engine.config().modify(|cfg| {
            cfg.ui.group_by = group_by;
        }) {
            Ok(_) => self.notify_listeners(),
            Err(err) => self.show_toast(err.message()),
        }
    }

    pub fn mark_as_read(&self, account_id: AccountId, ids: Vec<String>) {
        if ids.is_empty() {
            return;
        }
        let engine = self.inner.engine.clone();
        let ctrl = self.clone();
        runtime::run_on_tokio_then_glib(
            async move {
                engine
                    .notifications()
                    .mark_as_read(&account_id, &ids, None)
                    .await
            },
            move |res| match res {
                Ok(report) => {
                    ctrl.notify_listeners();
                    if let Some((_, first_err)) = report.failed.first() {
                        ctrl.show_toast(&first_err.message);
                    } else {
                        ctrl.show_toast(tr("Marked as read", "已标为已读"));
                    }
                }
                Err(err) => ctrl.show_toast(err.message()),
            },
        );
    }

    pub fn mark_as_done(&self, account_id: AccountId, ids: Vec<String>, toast_ok: &'static str) {
        if ids.is_empty() {
            return;
        }
        let engine = self.inner.engine.clone();
        let ctrl = self.clone();
        runtime::run_on_tokio_then_glib(
            async move {
                engine
                    .notifications()
                    .mark_as_done(&account_id, &ids, None)
                    .await
            },
            move |res| match res {
                Ok(report) => {
                    ctrl.notify_listeners();
                    if let Some((_, first_err)) = report.failed.first() {
                        ctrl.show_toast(&first_err.message);
                    } else {
                        ctrl.show_toast(toast_ok);
                    }
                }
                Err(err) => ctrl.show_toast(err.message()),
            },
        );
    }

    pub fn resolve_notifications(&self, account_id: AccountId, ids: Vec<String>) {
        if ids.is_empty() {
            return;
        }
        let engine = self.inner.engine.clone();
        let ctrl = self.clone();
        runtime::run_on_tokio_then_glib(
            async move {
                engine
                    .notifications()
                    .resolve(&account_id, &ids, None)
                    .await
            },
            move |res| match res {
                Ok(report) => {
                    ctrl.notify_listeners();
                    if let Some((_, first_err)) = report.failed.first() {
                        ctrl.show_toast(&first_err.message);
                    } else {
                        ctrl.show_toast(tr("Resolved remote issue", "已在远端解决"));
                    }
                }
                Err(err) => ctrl.show_toast(err.message()),
            },
        );
    }

    pub fn unsubscribe(&self, account_id: AccountId, notification_id: String) {
        let engine = self.inner.engine.clone();
        let ctrl = self.clone();
        runtime::run_on_tokio_then_glib(
            async move {
                engine
                    .notifications()
                    .unsubscribe(&account_id, &notification_id, None)
                    .await
            },
            move |res| match res {
                Ok(()) => {
                    ctrl.notify_listeners();
                    ctrl.show_toast(tr("Unsubscribed from thread", "已取消订阅"));
                }
                Err(err) => ctrl.show_toast(err.message()),
            },
        );
    }

    pub fn open_notification(&self, account_id: AccountId, notification_id: String) {
        let engine = self.inner.engine.clone();
        let ctrl = self.clone();
        runtime::run_on_tokio_then_glib(
            async move {
                engine
                    .notifications()
                    .open(&account_id, &notification_id, None)
                    .await
            },
            move |res| match res {
                Ok(_) => ctrl.notify_listeners(),
                Err(err) => ctrl.show_toast(err.message()),
            },
        );
    }

    pub fn copy_link(&self, account_id: AccountId, notification_id: String, widget: gtk4::Widget) {
        let engine = self.inner.engine.clone();
        let ctrl = self.clone();
        runtime::run_on_tokio_then_glib(
            async move {
                engine
                    .notifications()
                    .resolve_url(&account_id, &notification_id, UrlResolveIntent::Copy, None)
                    .await
            },
            move |res| match res {
                Ok(url) => {
                    widget.clipboard().set_text(url.as_str());
                    ctrl.show_toast(tr("Link copied to clipboard", "链接已复制到剪贴板"));
                }
                Err(err) => ctrl.show_toast(err.message()),
            },
        );
    }

    pub fn mark_repository(&self, account_id: AccountId, repo_full_name: String, as_done: bool) {
        let engine = self.inner.engine.clone();
        let ctrl = self.clone();
        runtime::run_on_tokio_then_glib(
            async move {
                engine
                    .notifications()
                    .mark_repository(&account_id, &repo_full_name, as_done, None)
                    .await
            },
            move |res| match res {
                Ok(report) => {
                    ctrl.notify_listeners();
                    if let Some((_, first_err)) = report.failed.first() {
                        ctrl.show_toast(&first_err.message);
                    } else if as_done {
                        ctrl.show_toast(tr("Group marked as done", "分组已标为完成"));
                    } else {
                        ctrl.show_toast(tr("Group marked as read", "分组已标为已读"));
                    }
                }
                Err(err) => ctrl.show_toast(err.message()),
            },
        );
    }

    pub fn mark_batch(&self, batches: Vec<(AccountId, Vec<String>)>, as_done: bool) {
        if batches.is_empty() {
            return;
        }
        let engine = self.inner.engine.clone();
        let ctrl = self.clone();
        runtime::run_on_tokio_then_glib(
            async move {
                let mut any_err: Option<String> = None;
                for (aid, ids) in batches {
                    if ids.is_empty() {
                        continue;
                    }
                    let res = if as_done {
                        engine.notifications().mark_as_done(&aid, &ids, None).await
                    } else {
                        engine.notifications().mark_as_read(&aid, &ids, None).await
                    };
                    match res {
                        Ok(report) => {
                            if any_err.is_none()
                                && let Some((_, e)) = report.failed.first()
                            {
                                any_err = Some(e.message.clone());
                            }
                        }
                        Err(e) => {
                            if any_err.is_none() {
                                any_err = Some(e.message().to_string());
                            }
                        }
                    }
                }
                any_err
            },
            move |maybe_err| {
                ctrl.notify_listeners();
                if let Some(msg) = maybe_err {
                    ctrl.show_toast(&msg);
                } else if as_done {
                    ctrl.show_toast(tr("Group marked as done", "分组已标为完成"));
                } else {
                    ctrl.show_toast(tr("Group marked as read", "分组已标为已读"));
                }
            },
        );
    }

    pub fn mark_all(&self, as_done: bool) {
        let engine = self.inner.engine.clone();
        let ctrl = self.clone();
        runtime::run_on_tokio_then_glib(
            async move { engine.notifications().mark_all(as_done, None).await },
            move |res| match res {
                Ok(report) => {
                    ctrl.notify_listeners();
                    if let Some((_, first_err)) = report.failed.first() {
                        ctrl.show_toast(&first_err.message);
                    } else if as_done {
                        ctrl.show_toast(tr("Marked all as done", "已全部标为完成"));
                    } else {
                        ctrl.show_toast(tr("Marked all as read", "已全部标为已读"));
                    }
                }
                Err(err) => ctrl.show_toast(err.message()),
            },
        );
    }

    /// Find notification by composite key (used by `gio::Notification` desktop action callbacks).
    pub fn find_account_and_id_by_composite_key(
        &self,
        composite_key: &str,
    ) -> Option<(AccountId, String)> {
        let snap = self.inner.engine.snapshot();
        for bucket in snap.account_notifications {
            for n in bucket.notifications {
                if n.composite_key() == composite_key {
                    return Some((n.account_id, n.id));
                }
            }
        }
        None
    }
}
