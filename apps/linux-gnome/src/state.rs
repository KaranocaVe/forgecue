//! Reactive GTK main-thread application controller wrapping `forgecue::Engine`.
//!
//! Zero business logic is duplicated here: every query, grouping, facet count, capability
//! lookup, and notification mutation calls `forgecue::Engine` directly.
//! All disk-persisting `ConfigApi` mutations execute asynchronously on the Tokio runtime and
//! deliver results back onto the GLib main loop without blocking UI frames.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use forgecue::{
    Account, AccountId, ContainerSummary, Engine, EngineStateSnapshot, ErrorKind, EventStreamItem,
    FilterSet, ForgeCapabilities, ForgeCueConfig, ForgeCueError, ForgeKind, GroupBy, InboxCategory,
    Notification, NotificationGroup, NotificationQuery, ProviderDescriptor, SortOrder, StateEvent,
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
use crate::views;

/// Build an `adw::Toast` with Pango markup disabled so raw strings containing `&`, `<`, or `>`
/// render literally without Pango markup warnings or injection.
pub(crate) fn plain_toast(message: &str) -> adw::Toast {
    let toast = adw::Toast::new(message);
    toast.set_use_markup(false);
    toast
}

/// Reconcile active sidebar navigation against the current enrolled accounts.
/// Falls back to `NavSelection::SmartView(InboxCategory::All)` whenever the referenced account
/// no longer exists.
pub(crate) fn reconcile_nav(nav: &NavSelection, accounts: &[Account]) -> NavSelection {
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
pub(crate) fn reconcile_selected_key(
    selected_key: Option<&str>,
    visible_keys: &[String],
) -> Option<String> {
    let key = selected_key?;
    visible_keys
        .iter()
        .any(|k| k == key)
        .then(|| key.to_string())
}

/// Opaque handle returned when subscribing a UI listener, used to unregister cleanly on window destroy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct ListenerId(u64);

/// Active left-sidebar navigation target.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum NavSelection {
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
pub(crate) struct UiState {
    pub(crate) nav: NavSelection,
    pub(crate) search_query: String,
    pub(crate) sort_order: SortOrder,
    pub(crate) show_read: bool,
    pub(crate) selected_key: Option<String>,
    /// True when the narrow inner NavigationSplitView should navigate to detail content.
    pub(crate) detail_requested: bool,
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

/// Single pre-fetched query snapshot computed once inside `AppController::notify_listeners()`
/// and shared across `SidebarView`, `InboxListView`, and `DetailView`.
#[derive(Debug, Clone)]
pub(crate) struct UiRefreshBundle {
    pub(crate) config: ForgeCueConfig,
    pub(crate) snapshot: EngineStateSnapshot,
    pub(crate) ui: UiState,
    pub(crate) groups: Vec<NotificationGroup>,
    pub(crate) sidebar_category_counts: HashMap<InboxCategory, usize>,
    pub(crate) containers: Vec<ContainerSummary>,
    pub(crate) selected_notification: Option<Notification>,
    pub(crate) has_visible_notifications: bool,
    pub(crate) active_view_title: String,
}

type ChangeListener = Rc<dyn Fn(&UiRefreshBundle)>;
type ProgressListener = Rc<dyn Fn()>;

struct Inner {
    engine: Engine,
    app: adw::Application,
    #[cfg(feature = "screenshot-demo")]
    demo_mode: bool,
    providers: HashMap<ForgeKind, ProviderDescriptor>,
    in_flight_keys: RefCell<HashSet<String>>,
    toast_overlay: RefCell<Option<glib::WeakRef<adw::ToastOverlay>>>,
    ui: RefCell<UiState>,
    snapshot: RefCell<EngineStateSnapshot>,
    latest_bundle: RefCell<Option<Rc<UiRefreshBundle>>>,
    progress: RefCell<SyncProgress>,
    next_listener_id: Cell<u64>,
    listeners: RefCell<Vec<(ListenerId, ChangeListener)>>,
    progress_listeners: RefCell<Vec<(ListenerId, ProgressListener)>>,
}

/// Cheaply cloneable main-thread handle to ForgeCue's UI state and Engine bridge.
#[derive(Clone)]
pub(crate) struct AppController {
    inner: Rc<Inner>,
}

impl AppController {
    /// Construct a production controller bound to `engine` and `app`.
    pub(crate) fn new(engine: Engine, app: adw::Application) -> Self {
        Self::new_inner(engine, app, false)
    }

    /// Construct a demo controller bound to an ephemeral `--screenshot-demo` engine.
    #[cfg(feature = "screenshot-demo")]
    pub(crate) fn new_for_demo(engine: Engine, app: adw::Application) -> Self {
        Self::new_inner(engine, app, true)
    }

    fn new_inner(engine: Engine, app: adw::Application, demo_mode: bool) -> Self {
        let cfg = engine.config().get();
        i18n::set_language(cfg.ui.language);
        style::apply_theme(cfg.ui.theme);

        let providers: HashMap<ForgeKind, ProviderDescriptor> = engine
            .capabilities()
            .providers()
            .into_iter()
            .map(|desc| (desc.forge.clone(), desc))
            .collect();
        let snapshot = engine.snapshot();
        let initial_ui = UiState {
            show_read: cfg.settings.fetch_read_notifications,
            ..UiState::default()
        };
        #[cfg(not(feature = "screenshot-demo"))]
        let _ = demo_mode;
        Self {
            inner: Rc::new(Inner {
                engine,
                app,
                #[cfg(feature = "screenshot-demo")]
                demo_mode,
                providers,
                in_flight_keys: RefCell::new(HashSet::new()),
                toast_overlay: RefCell::new(None),
                ui: RefCell::new(initial_ui),
                snapshot: RefCell::new(snapshot),
                latest_bundle: RefCell::new(None),
                progress: RefCell::new(SyncProgress::default()),
                next_listener_id: Cell::new(1),
                listeners: RefCell::new(Vec::new()),
                progress_listeners: RefCell::new(Vec::new()),
            }),
        }
    }

    pub(crate) fn providers_map(&self) -> Option<&HashMap<ForgeKind, ProviderDescriptor>> {
        (!self.inner.providers.is_empty()).then_some(&self.inner.providers)
    }

    pub(crate) fn is_in_flight(&self, composite_key: &str) -> bool {
        self.inner.in_flight_keys.borrow().contains(composite_key)
    }

    pub(crate) fn engine(&self) -> &Engine {
        &self.inner.engine
    }

    pub(crate) fn app(&self) -> &adw::Application {
        &self.inner.app
    }

    #[cfg_attr(not(feature = "screenshot-demo"), allow(clippy::unused_self))]
    pub(crate) fn is_demo_mode(&self) -> bool {
        #[cfg(feature = "screenshot-demo")]
        {
            self.inner.demo_mode
        }
        #[cfg(not(feature = "screenshot-demo"))]
        {
            false
        }
    }

    /// Store a weak reference to the active window's `adw::ToastOverlay` so `AppController`
    /// never retains the GTK widget tree past window destruction.
    pub(crate) fn set_toast_overlay(&self, overlay: &adw::ToastOverlay) {
        *self.inner.toast_overlay.borrow_mut() = Some(overlay.downgrade());
    }

    /// Clear the stored toast overlay reference if it belongs to the destroyed window (or is dead).
    pub(crate) fn clear_toast_overlay(&self, overlay: &adw::ToastOverlay) {
        let mut slot = self.inner.toast_overlay.borrow_mut();
        let should_clear = match slot.as_ref().and_then(glib::WeakRef::upgrade) {
            None => true,
            Some(current) => &current == overlay,
        };
        if should_clear {
            *slot = None;
        }
    }

    pub(crate) fn show_toast(&self, message: &str) {
        let overlay = self
            .inner
            .toast_overlay
            .borrow()
            .as_ref()
            .and_then(glib::WeakRef::upgrade);
        if let Some(overlay) = overlay {
            let toast = plain_toast(message);
            toast.set_timeout(3);
            overlay.add_toast(toast);
        }
    }

    fn alloc_listener_id(&self) -> ListenerId {
        let id = self.inner.next_listener_id.get();
        self.inner.next_listener_id.set(id.wrapping_add(1));
        ListenerId(id)
    }

    /// Subscribe a UI refresh callback executed on the GLib main thread with a shared
    /// pre-fetched [`UiRefreshBundle`].
    pub(crate) fn on_change<F: Fn(&UiRefreshBundle) + 'static>(&self, callback: F) -> ListenerId {
        let id = self.alloc_listener_id();
        self.inner
            .listeners
            .borrow_mut()
            .push((id, Rc::new(callback)));
        id
    }

    /// Subscribe a lightweight UI callback executed only when `SyncProgress` ticks.
    pub(crate) fn on_progress_change<F: Fn() + 'static>(&self, callback: F) -> ListenerId {
        let id = self.alloc_listener_id();
        self.inner
            .progress_listeners
            .borrow_mut()
            .push((id, Rc::new(callback)));
        id
    }

    /// Unregister a previously registered change listener.
    pub(crate) fn remove_change_listener(&self, id: ListenerId) {
        self.inner
            .listeners
            .borrow_mut()
            .retain(|(lid, _)| *lid != id);
    }

    /// Unregister a previously registered progress listener.
    pub(crate) fn remove_progress_listener(&self, id: ListenerId) {
        self.inner
            .progress_listeners
            .borrow_mut()
            .retain(|(lid, _)| *lid != id);
    }

    /// Drop all subscribed window listeners and toast references (called during app shutdown).
    pub(crate) fn clear_listeners(&self) {
        self.inner.listeners.borrow_mut().clear();
        self.inner.progress_listeners.borrow_mut().clear();
        self.inner.in_flight_keys.borrow_mut().clear();
        *self.inner.toast_overlay.borrow_mut() = None;
        *self.inner.latest_bundle.borrow_mut() = None;
    }

    /// Return the most recently computed [`UiRefreshBundle`] (if any) without re-querying Core.
    pub(crate) fn latest_bundle(&self) -> Option<Rc<UiRefreshBundle>> {
        self.inner.latest_bundle.borrow().clone()
    }

    /// Build a single coherent [`UiRefreshBundle`], reconciling navigation & selection once
    /// without redundant Core queries.
    pub(crate) fn build_refresh_bundle(&self) -> Rc<UiRefreshBundle> {
        let snapshot = self.inner.engine.snapshot();
        *self.inner.snapshot.borrow_mut() = snapshot.clone();
        let config = self.inner.engine.config().get();

        // 1. Reconcile sidebar navigation against current accounts.
        {
            let mut ui = self.inner.ui.borrow_mut();
            let next_nav = reconcile_nav(&ui.nav, &snapshot.accounts);
            if next_nav != ui.nav {
                ui.nav = next_nav;
                ui.detail_requested = false;
            }
        }

        // 2. Single grouped notification query for this refresh cycle.
        let pre_ui = self.inner.ui.borrow().clone();
        let query = self.build_query_with(&config, &pre_ui);
        let groups = self.inner.engine.notifications().query_groups(&query);

        // 3. Reconcile selected notification key against the already-computed visible groups.
        let visible_keys: Vec<String> = groups
            .iter()
            .flat_map(|g| g.notifications.iter().map(Notification::composite_key))
            .collect();
        let has_visible_notifications = !snapshot.accounts.is_empty() && !visible_keys.is_empty();

        {
            let mut ui = self.inner.ui.borrow_mut();
            if ui.selected_key.is_some() {
                let next_key = reconcile_selected_key(ui.selected_key.as_deref(), &visible_keys);
                if next_key != ui.selected_key {
                    ui.selected_key = next_key;
                    if ui.selected_key.is_none() {
                        ui.detail_requested = false;
                    }
                }
            }
        }

        let ui = self.inner.ui.borrow().clone();
        let selected_notification = ui.selected_key.as_deref().and_then(|sel_key| {
            groups
                .iter()
                .flat_map(|g| g.notifications.iter())
                .find(|n| n.composite_key() == sel_key)
                .cloned()
        });

        // 4. Single sidebar category count & container summary fetch for sidebar and header title.
        let sidebar_category_counts = self.compute_sidebar_category_counts(&config, &ui);
        let containers = self.inner.engine.notifications().container_summaries();
        let active_view_title =
            compute_active_view_title(&snapshot, &containers, &ui.nav, self.is_demo_mode());

        let bundle = Rc::new(UiRefreshBundle {
            config,
            snapshot,
            ui,
            groups,
            sidebar_category_counts,
            containers,
            selected_notification,
            has_visible_notifications,
            active_view_title,
        });
        *self.inner.latest_bundle.borrow_mut() = Some(Rc::clone(&bundle));
        bundle
    }

    /// Notify all subscribed UI components using a single pre-fetched [`UiRefreshBundle`].
    pub(crate) fn notify_listeners(&self) {
        let bundle = self.build_refresh_bundle();
        self.dispatch_bundle(&bundle);
    }

    /// Re-notify UI views using the cached [`UiRefreshBundle`] so relative timestamps, date
    /// headers, and in-flight visual states refresh live without Core queries or network sync.
    pub(crate) fn refresh_relative_times(&self) {
        self.refresh_views_from_cache();
    }

    fn refresh_views_from_cache(&self) {
        if let Some(bundle) = self.latest_bundle() {
            self.dispatch_bundle(&bundle);
        }
    }

    fn dispatch_bundle(&self, bundle: &UiRefreshBundle) {
        let listeners: Vec<ChangeListener> = self
            .inner
            .listeners
            .borrow()
            .iter()
            .map(|(_, cb)| Rc::clone(cb))
            .collect();
        for cb in listeners {
            cb(bundle);
        }
    }

    /// Notify lightweight sync-progress listeners without triggering full snapshot/view rebuilds.
    pub(crate) fn notify_progress_listeners(&self) {
        let listeners: Vec<ProgressListener> = self
            .inner
            .progress_listeners
            .borrow()
            .iter()
            .map(|(_, cb)| Rc::clone(cb))
            .collect();
        for cb in listeners {
            cb();
        }
    }

    pub(crate) fn snapshot(&self) -> EngineStateSnapshot {
        self.inner.snapshot.borrow().clone()
    }

    pub(crate) fn progress(&self) -> SyncProgress {
        self.inner.progress.borrow().clone()
    }

    pub(crate) fn ui_state(&self) -> UiState {
        self.inner.ui.borrow().clone()
    }

    pub(crate) fn set_nav(&self, nav: NavSelection) {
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

    pub(crate) fn set_search_query(&self, query: String) {
        {
            let mut ui = self.inner.ui.borrow_mut();
            if ui.search_query == query {
                return;
            }
            ui.search_query = query;
        }
        self.notify_listeners();
    }

    pub(crate) fn set_sort_order(&self, sort_order: SortOrder) {
        {
            let mut ui = self.inner.ui.borrow_mut();
            if ui.sort_order == sort_order {
                return;
            }
            ui.sort_order = sort_order;
        }
        self.notify_listeners();
    }

    /// Persist a configuration mutation asynchronously on the Tokio runtime and invoke
    /// `on_complete` back on the GLib main loop.
    pub(crate) fn modify_config<F, C>(&self, mutate: F, on_complete: C)
    where
        F: FnOnce(&mut ForgeCueConfig) + Send + 'static,
        C: FnOnce(Result<ForgeCueConfig, ForgeCueError>) + 'static,
    {
        let engine = self.inner.engine.clone();
        runtime::run_on_tokio_then_glib(
            async move { engine.config().modify(mutate).await },
            on_complete,
        );
    }

    /// Persist `fetch_read_notifications` asynchronously on Tokio without blocking the GLib main thread.
    pub(crate) fn set_show_read<C>(&self, show_read: bool, on_error: C)
    where
        C: FnOnce(ForgeCueError) + 'static,
    {
        let cfg = self.inner.engine.config().get();
        let current_ui_show_read = self.inner.ui.borrow().show_read;
        if cfg.settings.fetch_read_notifications == show_read && current_ui_show_read == show_read {
            return;
        }
        let ctrl = self.clone();
        self.modify_config(
            move |c| c.settings.fetch_read_notifications = show_read,
            move |res| match res {
                Ok(updated) => {
                    ctrl.inner.ui.borrow_mut().show_read =
                        updated.settings.fetch_read_notifications;
                    ctrl.notify_listeners();
                }
                Err(err) => on_error(err),
            },
        );
    }

    /// Synchronize ephemeral UI fields driven by `ForgeCueConfig` after config reload/reset.
    pub(crate) fn sync_ui_from_config(&self, cfg: &ForgeCueConfig) {
        self.inner.ui.borrow_mut().show_read = cfg.settings.fetch_read_notifications;
    }

    /// Reset ephemeral sort order back to default (`SortOrder::Stabilized`) without firing listeners.
    pub(crate) fn reset_sort_order(&self) {
        self.inner.ui.borrow_mut().sort_order = SortOrder::Stabilized;
    }

    /// Reset UI view state (navigation, search, selection, sort, and read visibility) to defaults.
    pub(crate) fn reset_ui_state(&self) {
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
    pub(crate) fn focus_notification_by_key(&self, composite_key: String) {
        let cfg = self.inner.engine.config().get();
        let pre_ui = self.inner.ui.borrow().clone();
        let query = self.build_query_with(&cfg, &pre_ui);
        let visible_now = self
            .inner
            .engine
            .notifications()
            .query_groups(&query)
            .into_iter()
            .any(|g| {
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

    pub(crate) fn select_notification(&self, composite_key: Option<String>, navigate_detail: bool) {
        {
            let mut ui = self.inner.ui.borrow_mut();
            ui.selected_key = composite_key;
            if navigate_detail {
                ui.detail_requested = true;
            }
        }
        self.notify_listeners();
    }

    pub(crate) fn clear_detail_request(&self) {
        self.inner.ui.borrow_mut().detail_requested = false;
    }

    fn compute_sidebar_category_counts(
        &self,
        cfg: &ForgeCueConfig,
        ui: &UiState,
    ) -> HashMap<InboxCategory, usize> {
        let unread_only = (!ui.show_read && !cfg.settings.delay_notification_state).then_some(true);
        self.inner
            .engine
            .notifications()
            .facet_counts_filtered(unread_only)
            .categories
    }

    fn build_query_with(&self, cfg: &ForgeCueConfig, ui: &UiState) -> NotificationQuery {
        let mut filters = FilterSet {
            portable: cfg.filters.clone(),
            accounts: self.inner.engine.config().local_account_filters(),
            ..FilterSet::default()
        };

        if !ui.search_query.trim().is_empty() {
            filters.search_query = Some(ui.search_query.clone());
        }

        if !ui.show_read && !cfg.settings.delay_notification_state {
            filters.unread_only = Some(true);
        }

        match &ui.nav {
            NavSelection::SmartView(cat) => {
                if *cat != InboxCategory::All {
                    filters.category = Some(*cat);
                }
            }
            NavSelection::Account(aid) => {
                filters.accounts = vec![aid.clone()];
            }
            NavSelection::Container {
                account_id,
                full_name,
            } => {
                filters.accounts = vec![account_id.clone()];
                filters.repository = Some(full_name.clone());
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

    /// Resolve the currently selected notification from the latest refresh bundle or snapshot.
    pub(crate) fn selected_notification(&self) -> Option<Notification> {
        if let Some(bundle) = self.inner.latest_bundle.borrow().as_ref() {
            return bundle.selected_notification.clone();
        }
        let key = self.inner.ui.borrow().selected_key.clone()?;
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
    pub(crate) fn capabilities_for(&self, account_id: &AccountId) -> ForgeCapabilities {
        self.inner
            .engine
            .capabilities()
            .for_account(account_id)
            .unwrap_or_else(|_| ForgeCapabilities::for_server())
    }

    /// Start forwarding `Engine` state events and sync progress streams onto the GLib main loop.
    pub(crate) fn start_event_bridge(&self) {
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
                handle_event_stream_item(&ctrl_ev, item);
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

    // ---- In-flight mutation deduplication ----

    fn acquire_in_flight_ids(
        &self,
        account_id: &AccountId,
        ids: Vec<String>,
    ) -> (Vec<String>, Vec<String>) {
        let mut acquired_ids = Vec::with_capacity(ids.len());
        let mut acquired_keys = Vec::with_capacity(ids.len());
        {
            let mut in_flight = self.inner.in_flight_keys.borrow_mut();
            for id in ids {
                let key = composite_key_for(account_id, &id);
                if in_flight.insert(key.clone()) {
                    acquired_ids.push(id);
                    acquired_keys.push(key);
                }
            }
        }
        if !acquired_keys.is_empty() {
            self.refresh_views_from_cache();
        }
        (acquired_ids, acquired_keys)
    }

    fn acquire_in_flight_single(&self, account_id: &AccountId, id: &str) -> Option<String> {
        let key = composite_key_for(account_id, id);
        let inserted = self.inner.in_flight_keys.borrow_mut().insert(key.clone());
        if inserted {
            self.refresh_views_from_cache();
            Some(key)
        } else {
            None
        }
    }

    fn acquire_in_flight_batches(
        &self,
        batches: Vec<(AccountId, Vec<String>)>,
    ) -> (Vec<(AccountId, Vec<String>)>, Vec<String>) {
        let mut acquired_batches = Vec::with_capacity(batches.len());
        let mut acquired_keys = Vec::new();
        {
            let mut in_flight = self.inner.in_flight_keys.borrow_mut();
            for (aid, ids) in batches {
                let mut kept = Vec::with_capacity(ids.len());
                for id in ids {
                    let key = composite_key_for(&aid, &id);
                    if in_flight.insert(key.clone()) {
                        kept.push(id);
                        acquired_keys.push(key);
                    }
                }
                if !kept.is_empty() {
                    acquired_batches.push((aid, kept));
                }
            }
        }
        if !acquired_keys.is_empty() {
            self.refresh_views_from_cache();
        }
        (acquired_batches, acquired_keys)
    }

    fn release_in_flight_keys(&self, keys: &[String]) {
        let mut in_flight = self.inner.in_flight_keys.borrow_mut();
        for key in keys {
            in_flight.remove(key);
        }
    }

    // ---- Async engine commands ----

    pub(crate) fn refresh(&self, force: bool) {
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
                    warn!(kind = ?err.kind(), error = %err, "refresh failed");
                    ctrl.show_toast(i18n::error_description(err.kind()));
                    ctrl.notify_listeners();
                }
            },
        );
    }

    pub(crate) fn set_group_by(&self, group_by: GroupBy) {
        let ctrl = self.clone();
        self.modify_config(
            move |cfg| cfg.ui.group_by = group_by,
            move |res| match res {
                Ok(_) => ctrl.notify_listeners(),
                Err(err) => {
                    warn!(kind = ?err.kind(), error = %err, "set_group_by failed");
                    ctrl.show_toast(i18n::error_description(err.kind()));
                }
            },
        );
    }

    pub(crate) fn mark_as_read(&self, account_id: AccountId, ids: Vec<String>) {
        if ids.is_empty() {
            return;
        }
        let (acquired_ids, acquired_keys) = self.acquire_in_flight_ids(&account_id, ids);
        if acquired_ids.is_empty() {
            return;
        }
        let engine = self.inner.engine.clone();
        let ctrl = self.clone();
        runtime::run_on_tokio_then_glib(
            async move {
                engine
                    .notifications()
                    .mark_as_read(&account_id, &acquired_ids, None)
                    .await
            },
            move |res| {
                ctrl.release_in_flight_keys(&acquired_keys);
                match res {
                    Ok(report) => {
                        ctrl.notify_listeners();
                        if let Some((_, first_err)) = report.failed.first() {
                            warn!(kind = ?first_err.kind, detail = %first_err.message, "mark_as_read item failed");
                            ctrl.show_toast(i18n::error_description(first_err.kind));
                        } else {
                            ctrl.show_toast(tr("Marked as read"));
                        }
                    }
                    Err(err) => {
                        warn!(kind = ?err.kind(), error = %err, "mark_as_read failed");
                        ctrl.notify_listeners();
                        ctrl.show_toast(i18n::error_description(err.kind()));
                    }
                }
            },
        );
    }

    pub(crate) fn mark_as_done(
        &self,
        account_id: AccountId,
        ids: Vec<String>,
        toast_ok: &'static str,
    ) {
        if ids.is_empty() {
            return;
        }
        let (acquired_ids, acquired_keys) = self.acquire_in_flight_ids(&account_id, ids);
        if acquired_ids.is_empty() {
            return;
        }
        let engine = self.inner.engine.clone();
        let ctrl = self.clone();
        runtime::run_on_tokio_then_glib(
            async move {
                engine
                    .notifications()
                    .mark_as_done(&account_id, &acquired_ids, None)
                    .await
            },
            move |res| {
                ctrl.release_in_flight_keys(&acquired_keys);
                match res {
                    Ok(report) => {
                        ctrl.notify_listeners();
                        if let Some((_, first_err)) = report.failed.first() {
                            warn!(kind = ?first_err.kind, detail = %first_err.message, "mark_as_done item failed");
                            ctrl.show_toast(i18n::error_description(first_err.kind));
                        } else {
                            ctrl.show_toast(toast_ok);
                        }
                    }
                    Err(err) => {
                        warn!(kind = ?err.kind(), error = %err, "mark_as_done failed");
                        ctrl.notify_listeners();
                        ctrl.show_toast(i18n::error_description(err.kind()));
                    }
                }
            },
        );
    }

    pub(crate) fn resolve_notifications(&self, account_id: AccountId, ids: Vec<String>) {
        if ids.is_empty() {
            return;
        }
        let (acquired_ids, acquired_keys) = self.acquire_in_flight_ids(&account_id, ids);
        if acquired_ids.is_empty() {
            return;
        }
        let engine = self.inner.engine.clone();
        let ctrl = self.clone();
        runtime::run_on_tokio_then_glib(
            async move {
                engine
                    .notifications()
                    .resolve(&account_id, &acquired_ids, None)
                    .await
            },
            move |res| {
                ctrl.release_in_flight_keys(&acquired_keys);
                match res {
                    Ok(report) => {
                        ctrl.notify_listeners();
                        if let Some((_, first_err)) = report.failed.first() {
                            warn!(kind = ?first_err.kind, detail = %first_err.message, "resolve item failed");
                            ctrl.show_toast(i18n::error_description(first_err.kind));
                        } else {
                            ctrl.show_toast(tr("Resolved remote issue"));
                        }
                    }
                    Err(err) => {
                        warn!(kind = ?err.kind(), error = %err, "resolve failed");
                        ctrl.notify_listeners();
                        ctrl.show_toast(i18n::error_description(err.kind()));
                    }
                }
            },
        );
    }

    pub(crate) fn unsubscribe(&self, account_id: AccountId, notification_id: String) {
        let Some(key) = self.acquire_in_flight_single(&account_id, &notification_id) else {
            return;
        };
        let engine = self.inner.engine.clone();
        let ctrl = self.clone();
        runtime::run_on_tokio_then_glib(
            async move {
                engine
                    .notifications()
                    .unsubscribe(&account_id, &notification_id, None)
                    .await
            },
            move |res| {
                ctrl.release_in_flight_keys(std::slice::from_ref(&key));
                match res {
                    Ok(()) => {
                        ctrl.notify_listeners();
                        ctrl.show_toast(tr("Unsubscribed from thread"));
                    }
                    Err(err) => {
                        warn!(kind = ?err.kind(), error = %err, "unsubscribe failed");
                        ctrl.notify_listeners();
                        ctrl.show_toast(i18n::error_description(err.kind()));
                    }
                }
            },
        );
    }

    pub(crate) fn open_notification(&self, account_id: AccountId, notification_id: String) {
        let Some(key) = self.acquire_in_flight_single(&account_id, &notification_id) else {
            return;
        };
        let engine = self.inner.engine.clone();
        let ctrl = self.clone();
        runtime::run_on_tokio_then_glib(
            async move {
                engine
                    .notifications()
                    .open(&account_id, &notification_id, None)
                    .await
            },
            move |res| {
                ctrl.release_in_flight_keys(std::slice::from_ref(&key));
                ctrl.notify_listeners();
                if let Err(err) = res {
                    warn!(kind = ?err.kind(), error = %err, "open_notification failed");
                    ctrl.show_toast(i18n::error_description(err.kind()));
                }
            },
        );
    }

    pub(crate) fn copy_link(
        &self,
        account_id: AccountId,
        notification_id: String,
        widget: gtk4::Widget,
    ) {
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
                Err(err) => {
                    warn!(kind = ?err.kind(), error = %err, "copy_link failed");
                    ctrl.show_toast(i18n::error_description(err.kind()));
                }
            },
        );
    }

    pub(crate) fn mark_batch(&self, batches: Vec<(AccountId, Vec<String>)>, as_done: bool) {
        if batches.is_empty() {
            return;
        }
        let (acquired_batches, acquired_keys) = self.acquire_in_flight_batches(batches);
        if acquired_batches.is_empty() {
            return;
        }
        let engine = self.inner.engine.clone();
        let ctrl = self.clone();
        runtime::run_on_tokio_then_glib(
            async move { run_mark_batch(&engine, acquired_batches, as_done).await },
            move |maybe_err| {
                ctrl.release_in_flight_keys(&acquired_keys);
                ctrl.notify_listeners();
                if let Some(kind) = maybe_err {
                    ctrl.show_toast(i18n::error_description(kind));
                } else if as_done {
                    ctrl.show_toast(tr("Group marked as done"));
                } else {
                    ctrl.show_toast(tr("Group marked as read"));
                }
            },
        );
    }

    pub(crate) fn mark_all(&self, as_done: bool) {
        let engine = self.inner.engine.clone();
        let ctrl = self.clone();
        runtime::run_on_tokio_then_glib(
            async move { engine.notifications().mark_all(as_done, None).await },
            move |res| match res {
                Ok(report) => {
                    ctrl.notify_listeners();
                    if let Some((_, first_err)) = report.failed.first() {
                        warn!(kind = ?first_err.kind, detail = %first_err.message, "mark_all item failed");
                        ctrl.show_toast(i18n::error_description(first_err.kind));
                    } else if as_done {
                        ctrl.show_toast(tr("Marked all as done"));
                    } else {
                        ctrl.show_toast(tr("Marked all as read"));
                    }
                }
                Err(err) => {
                    warn!(kind = ?err.kind(), error = %err, "mark_all failed");
                    ctrl.show_toast(i18n::error_description(err.kind()));
                }
            },
        );
    }

    /// Find notification by composite key (used by `gio::Notification` desktop action callbacks).
    pub(crate) fn find_account_and_id_by_composite_key(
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

fn compute_active_view_title(
    snapshot: &EngineStateSnapshot,
    containers: &[ContainerSummary],
    nav: &NavSelection,
    demo_mode: bool,
) -> String {
    match nav {
        NavSelection::SmartView(cat) => i18n::smart_view_label(*cat).to_string(),
        NavSelection::Account(aid) => snapshot
            .accounts
            .iter()
            .find(|a| &a.id == aid)
            .map_or_else(|| tr("Account").to_string(), Account::display_handle),
        NavSelection::Container {
            account_id,
            full_name,
        } => {
            if let Some(notif) = snapshot
                .account_notifications
                .iter()
                .find(|b| &b.account_id == account_id)
                .and_then(|b| {
                    b.notifications
                        .iter()
                        .find(|n| &n.repository.full_name == full_name)
                })
            {
                return views::notification_container_label(notif, demo_mode);
            }
            let kind = containers
                .iter()
                .find(|c| &c.account_id == account_id && &c.full_name == full_name)
                .map(|c| c.container_kind);
            views::container_display_label(full_name, kind, demo_mode).to_string()
        }
    }
}

fn handle_event_stream_item(ctrl: &AppController, item: EventStreamItem) {
    match item {
        EventStreamItem::Event(event) => {
            handle_state_event(ctrl, &event);
            debug!(revision = event.revision(), "received ForgeCue StateEvent");
            ctrl.notify_listeners();
        }
        EventStreamItem::ResyncRequired { latest_revision } => {
            debug!(latest_revision, "event stream resync required");
            ctrl.notify_listeners();
        }
        _ => {
            ctrl.notify_listeners();
        }
    }
}

fn handle_state_event(ctrl: &AppController, event: &StateEvent) {
    match event {
        StateEvent::NewNotificationsArrived { notifications, .. } => {
            if !ctrl.is_demo_mode() {
                let cfg = ctrl.engine().config().get();
                if cfg.platform.show_notifications {
                    platform::send_desktop_notifications(ctrl.app(), notifications);
                }
            }
        }
        StateEvent::NotificationsCleared { composite_keys, .. } => {
            if !ctrl.is_demo_mode() {
                let has_remaining_unread = ctrl.engine().snapshot().unread_count > 0;
                platform::withdraw_desktop_notifications(
                    ctrl.app(),
                    composite_keys,
                    has_remaining_unread,
                );
            }
        }
        StateEvent::ConfigChanged { .. } => {
            let cfg = ctrl.engine().config().get();
            i18n::set_language(cfg.ui.language);
            if !ctrl.is_demo_mode() {
                style::apply_theme(cfg.ui.theme);
            }
            ctrl.sync_ui_from_config(&cfg);
        }
        StateEvent::ActionFailed { failure, .. } => {
            debug!(
                error = %failure.error.message,
                "action failed event received (surfaced via command callback)"
            );
        }
        _ => {}
    }
}

fn composite_key_for(account_id: &AccountId, notification_id: &str) -> String {
    format!("{}:{notification_id}", account_id.as_str())
}

async fn run_mark_batch(
    engine: &Engine,
    batches: Vec<(AccountId, Vec<String>)>,
    as_done: bool,
) -> Option<ErrorKind> {
    let mut any_err: Option<ErrorKind> = None;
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
                if let Some((_, e)) = report.failed.first() {
                    warn!(kind = ?e.kind, detail = %e.message, "mark_batch item failed");
                    if any_err.is_none() {
                        any_err = Some(e.kind);
                    }
                }
            }
            Err(e) => {
                warn!(kind = ?e.kind(), error = %e, "mark_batch failed");
                if any_err.is_none() {
                    any_err = Some(e.kind());
                }
            }
        }
    }
    any_err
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
