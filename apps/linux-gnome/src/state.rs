//! Reactive GTK main-thread application controller wrapping `forgecue::Engine`.
//!
//! Zero business logic is duplicated here: every query, grouping, facet count, capability
//! lookup, and notification mutation calls `forgecue::Engine` directly.

use std::cell::RefCell;
use std::rc::Rc;

use forgecue::{
    Account, AccountId, ContainerSummary, Engine, EngineStateSnapshot, EventStreamItem,
    FilterFacetCounts, FilterSet, ForgeCapabilities, ForgeCueConfig, ForgeCueError, GroupBy,
    InboxCategory, Notification, NotificationGroup, NotificationQuery, SortOrder, StateEvent,
    SyncProgress, UrlResolveIntent,
};
use gtk4::glib;
use gtk4::prelude::*;
use libadwaita as adw;
use tracing::{debug, warn};

use crate::i18n::{self, tr, tr_fmt, trn};
use crate::platform;
use crate::runtime;
use crate::style;

/// Build an `adw::Toast` with Pango markup disabled so raw strings containing `&`, `<`, or `>`
/// render literally without Pango markup warnings or injection.
pub fn plain_toast(message: &str) -> adw::Toast {
    let toast = adw::Toast::new(message);
    toast.set_use_markup(false);
    toast
}

/// Reconcile active sidebar navigation against the current enrolled accounts.
/// Falls back to `NavSelection::SmartView(InboxCategory::All)` whenever the referenced account
/// no longer exists.
pub fn reconcile_nav(nav: &NavSelection, accounts: &[Account]) -> NavSelection {
    match nav {
        NavSelection::SmartView(_) => nav.clone(),
        NavSelection::Account(aid)
        | NavSelection::Container {
            account_id: aid, ..
        } => {
            if accounts.iter().any(|a| &a.id == aid) {
                nav.clone()
            } else {
                NavSelection::SmartView(InboxCategory::All)
            }
        }
    }
}

/// Reconcile the selected notification composite key against currently visible filtered items.
/// Clears selection when the selected item is no longer visible.
pub fn reconcile_selected_key(
    selected_key: Option<&str>,
    visible_keys: &[String],
) -> Option<String> {
    let key = selected_key?;
    if visible_keys.iter().any(|k| k == key) {
        Some(key.to_string())
    } else {
        None
    }
}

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
            show_read: false,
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
    progress_listeners: RefCell<Vec<Listener>>,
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
        let initial_ui = UiState {
            show_read: cfg.settings.fetch_read_notifications,
            ..UiState::default()
        };
        Self {
            inner: Rc::new(Inner {
                engine,
                app,
                demo_mode,
                toast_overlay: RefCell::new(None),
                ui: RefCell::new(initial_ui),
                snapshot: RefCell::new(snapshot),
                progress: RefCell::new(SyncProgress::default()),
                listeners: RefCell::new(Vec::new()),
                progress_listeners: RefCell::new(Vec::new()),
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
        let overlay = self.inner.toast_overlay.borrow().clone();
        if let Some(overlay) = overlay {
            let toast = plain_toast(message);
            toast.set_timeout(3);
            overlay.add_toast(toast);
        }
    }

    /// Subscribe a UI refresh callback executed on the GLib main thread on every state update.
    pub fn on_change<F: Fn() + 'static>(&self, callback: F) {
        self.inner.listeners.borrow_mut().push(Rc::new(callback));
    }

    /// Subscribe a lightweight UI callback executed only when `SyncProgress` ticks.
    pub fn on_progress_change<F: Fn() + 'static>(&self, callback: F) {
        self.inner
            .progress_listeners
            .borrow_mut()
            .push(Rc::new(callback));
    }

    /// Drop all subscribed window listeners (used before re-creating the window on re-activation
    /// or during application shutdown).
    pub fn clear_listeners(&self) {
        self.inner.listeners.borrow_mut().clear();
        self.inner.progress_listeners.borrow_mut().clear();
    }

    /// Reconcile `ui.nav` and `ui.selected_key` against the latest snapshot and visible items.
    pub fn reconcile_ui_state(&self) {
        let accounts = self.inner.snapshot.borrow().accounts.clone();
        {
            let mut ui = self.inner.ui.borrow_mut();
            let next_nav = reconcile_nav(&ui.nav, &accounts);
            if next_nav != ui.nav {
                ui.nav = next_nav;
                ui.detail_requested = false;
            }
        }

        let has_selection = self.inner.ui.borrow().selected_key.is_some();
        if has_selection {
            let visible_keys: Vec<String> = self
                .query_groups()
                .into_iter()
                .flat_map(|g| g.notifications.into_iter().map(|n| n.composite_key()))
                .collect();
            let mut ui = self.inner.ui.borrow_mut();
            let next_key = reconcile_selected_key(ui.selected_key.as_deref(), &visible_keys);
            if next_key != ui.selected_key {
                ui.selected_key = next_key;
                if ui.selected_key.is_none() {
                    ui.detail_requested = false;
                }
            }
        }
    }

    /// Notify all subscribed UI components to re-render from current state.
    pub fn notify_listeners(&self) {
        let snapshot = self.inner.engine.snapshot();
        *self.inner.snapshot.borrow_mut() = snapshot;
        self.reconcile_ui_state();
        let listeners: Vec<Listener> = self.inner.listeners.borrow().clone();
        for cb in listeners {
            cb();
        }
    }

    /// Notify lightweight sync-progress listeners without triggering full snapshot/view rebuilds.
    pub fn notify_progress_listeners(&self) {
        let listeners: Vec<Listener> = self.inner.progress_listeners.borrow().clone();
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

    pub fn set_show_read(&self, show_read: bool) -> Result<(), ForgeCueError> {
        let cfg = self.inner.engine.config().get();
        let current_ui_show_read = self.inner.ui.borrow().show_read;
        if cfg.settings.fetch_read_notifications == show_read && current_ui_show_read == show_read {
            return Ok(());
        }
        self.inner
            .engine
            .config()
            .modify(|c| c.settings.fetch_read_notifications = show_read)?;
        {
            let mut ui = self.inner.ui.borrow_mut();
            ui.show_read = show_read;
        }
        self.notify_listeners();
        Ok(())
    }

    /// Synchronize ephemeral UI fields driven by `ForgeCueConfig` after config reload/reset.
    pub fn sync_ui_from_config(&self, cfg: &ForgeCueConfig) {
        self.inner.ui.borrow_mut().show_read = cfg.settings.fetch_read_notifications;
    }

    /// Reset UI view state (navigation, search, selection, sort, and read visibility) to defaults.
    pub fn reset_ui_state(&self) {
        let cfg = self.inner.engine.config().get();
        {
            let mut ui = self.inner.ui.borrow_mut();
            *ui = UiState {
                show_read: cfg.settings.fetch_read_notifications,
                ..UiState::default()
            };
        }
        self.notify_listeners();
    }

    /// Focus a notification invoked from an external surface (e.g., GNOME desktop notification).
    /// Resets view/search filters to `All` only if the notification is not currently visible.
    pub fn focus_notification_by_key(&self, composite_key: String) {
        let visible_now = self.query_groups().into_iter().any(|g| {
            g.notifications
                .iter()
                .any(|n| n.composite_key() == composite_key)
        });
        {
            let mut ui = self.inner.ui.borrow_mut();
            if !visible_now {
                ui.nav = NavSelection::SmartView(InboxCategory::All);
                ui.search_query.clear();
            }
            ui.selected_key = Some(composite_key);
            ui.detail_requested = true;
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

        if !ui.show_read && !cfg.settings.delay_notification_state {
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

    /// Return `true` if at least one notification is visible under the active view & filters.
    pub fn has_visible_notifications(&self) -> bool {
        if self.inner.snapshot.borrow().accounts.is_empty() {
            return false;
        }
        self.query_groups()
            .iter()
            .any(|g| !g.notifications.is_empty())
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
        let nav = self.inner.ui.borrow().nav.clone();
        match &nav {
            NavSelection::SmartView(cat) => i18n::smart_view_label(*cat).to_string(),
            NavSelection::Account(aid) => self
                .inner
                .engine
                .accounts()
                .get(aid)
                .map_or_else(|| tr("Account").to_string(), |a| a.display_handle()),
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
                                    let has_remaining_unread =
                                        ctrl_ev.engine().snapshot().unread_count > 0;
                                    platform::withdraw_desktop_notifications(
                                        ctrl_ev.app(),
                                        composite_keys,
                                        has_remaining_unread,
                                    );
                                }
                            }
                            StateEvent::ConfigChanged { .. } => {
                                let cfg = ctrl_ev.engine().config().get();
                                i18n::set_language(cfg.ui.language);
                                if !ctrl_ev.is_demo_mode() {
                                    style::apply_theme(cfg.ui.theme);
                                }
                                ctrl_ev.sync_ui_from_config(&cfg);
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
                ctrl_prog.notify_progress_listeners();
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
                    let count = snap.total_count as u64;
                    let count_str = count.to_string();
                    let msg = tr_fmt(
                        trn("Synced {n} notification", "Synced {n} notifications", count),
                        &[("n", &count_str)],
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
                        ctrl.show_toast(tr("Marked as read"));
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
                        ctrl.show_toast(tr("Resolved remote issue"));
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
                    ctrl.show_toast(tr("Unsubscribed from thread"));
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
                    ctrl.show_toast(tr("Link copied to clipboard"));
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
                    ctrl.show_toast(tr("Group marked as done"));
                } else {
                    ctrl.show_toast(tr("Group marked as read"));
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
                        ctrl.show_toast(tr("Marked all as done"));
                    } else {
                        ctrl.show_toast(tr("Marked all as read"));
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

#[cfg(test)]
mod tests {
    use super::*;
    use forgecue::{AuthMethod, AuthenticatedUser, ForgeKind, PlatformKind};

    fn make_account(forge: ForgeKind, host: &str, user_id: &str) -> Account {
        let id = AccountId::generate(&forge, host, user_id, AuthMethod::PersonalAccessToken);
        Account {
            id,
            forge,
            method: AuthMethod::PersonalAccessToken,
            platform: PlatformKind::GitHubCloud,
            hostname: host.to_string(),
            version: None,
            client_id: None,
            username: None,
            cli_identity: None,
            user: AuthenticatedUser {
                id: user_id.to_string(),
                login: format!("user-{user_id}"),
                name: None,
                avatar_url: None,
            },
            scopes: Vec::new(),
            credential_generation: 1,
            position: 0,
            created_at: chrono::Utc::now(),
            last_refreshed_at: None,
            delivery_policy: None,
        }
    }

    #[test]
    fn reconcile_nav_falls_back_to_all_when_account_removed() {
        let a1 = make_account(ForgeKind::GitHub, "github.com", "1");
        let a2 = make_account(ForgeKind::GitLab, "gitlab.com", "2");
        let accounts = vec![a1.clone()];

        assert_eq!(
            reconcile_nav(&NavSelection::SmartView(InboxCategory::Reviews), &accounts),
            NavSelection::SmartView(InboxCategory::Reviews)
        );
        assert_eq!(
            reconcile_nav(&NavSelection::Account(a1.id.clone()), &accounts),
            NavSelection::Account(a1.id.clone())
        );
        assert_eq!(
            reconcile_nav(
                &NavSelection::Container {
                    account_id: a1.id.clone(),
                    full_name: "org/repo".to_string(),
                },
                &accounts
            ),
            NavSelection::Container {
                account_id: a1.id,
                full_name: "org/repo".to_string(),
            }
        );

        // Removed account and its container must fall back to All.
        assert_eq!(
            reconcile_nav(&NavSelection::Account(a2.id.clone()), &accounts),
            NavSelection::SmartView(InboxCategory::All)
        );
        assert_eq!(
            reconcile_nav(
                &NavSelection::Container {
                    account_id: a2.id,
                    full_name: "org/removed".to_string(),
                },
                &accounts
            ),
            NavSelection::SmartView(InboxCategory::All)
        );
    }

    #[test]
    fn reconcile_selected_key_clears_stale_and_preserves_visible() {
        let visible = vec!["acc:1".to_string(), "acc:2".to_string()];
        assert_eq!(
            reconcile_selected_key(Some("acc:2"), &visible),
            Some("acc:2".to_string())
        );
        assert_eq!(reconcile_selected_key(Some("acc:999"), &visible), None);
        assert_eq!(reconcile_selected_key(None, &visible), None);
        assert_eq!(reconcile_selected_key(Some("acc:1"), &[]), None);
    }
}
