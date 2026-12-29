//! Primary public [`Engine`] handle and lifecycle/system-hook surface.

use std::sync::Arc;

use forgecue_core::CoreEngine;

use crate::{
    AccountsApi, CapabilitiesApi, ConfigApi, EngineBuilder, EngineStateSnapshot, EventsApi,
    ForgeCueError, LifecycleState, NotificationsApi,
};

/// Primary public handle to the ForgeCue notification engine.
///
/// Cheaply cloneable (`Arc`-backed), `Send + Sync`, and safe to embed across async tasks
/// or native FFI layers.
#[derive(Clone, Debug)]
pub struct Engine {
    inner: Arc<CoreEngine>,
}

impl Engine {
    pub(crate) const fn from_core(inner: Arc<CoreEngine>) -> Self {
        Self { inner }
    }

    /// Create a new [`EngineBuilder`].
    #[must_use]
    pub fn builder() -> EngineBuilder {
        EngineBuilder::new()
    }

    /// Start background synchronization and emit [`crate::StateEvent::EngineStarted`].
    ///
    /// Idempotent while already running; returns [`crate::ErrorKind::NotRunning`] once shut down.
    pub async fn start(&self) -> Result<(), ForgeCueError> {
        self.inner.start().await
    }

    /// Synchronously signal shutdown and cancel in-flight requests without awaiting task joins.
    /// Useful from `Drop` hooks or FFI teardown paths; call [`Engine::shutdown`] when an async
    /// context is available to await full task completion.
    pub fn request_shutdown(&self) {
        self.inner.request_shutdown();
    }

    /// Gracefully stop all background tasks, cancel in-flight requests, emit
    /// [`crate::StateEvent::EngineStopped`], and release resources. Idempotent.
    pub async fn shutdown(&self) -> Result<(), ForgeCueError> {
        self.inner.shutdown().await
    }

    /// Returns `true` if the engine is currently running and has not been shut down.
    #[must_use]
    pub fn is_running(&self) -> bool {
        self.inner.is_running()
    }

    /// Return the current lifecycle state (`Created`, `Running`, or `ShutDown`).
    #[must_use]
    pub fn lifecycle_state(&self) -> LifecycleState {
        self.inner.lifecycle_state()
    }

    /// Return the diagnostic name of the active [`crate::CredentialStore`] backend (never exposes secrets).
    #[must_use]
    pub fn credential_backend_name(&self) -> &'static str {
        self.inner.credential_backend_name()
    }

    /// Capture an immutable, point-in-time [`EngineStateSnapshot`].
    #[must_use]
    pub fn snapshot(&self) -> EngineStateSnapshot {
        self.inner.snapshot()
    }

    /// Notify the engine that the host OS entered sleep or screen lock (pauses polling).
    pub fn notify_system_sleep(&self) {
        self.inner.notify_system_sleep();
    }

    /// Notify the engine that the host OS woke from sleep or unlocked (triggers recovery sync).
    pub fn notify_system_wake(&self) {
        self.inner.notify_system_wake();
    }

    /// Notify the engine of OS network connectivity changes.
    pub fn notify_network_change(&self, online: bool) {
        self.inner.notify_network_change(online);
    }

    /// Notify the engine that the frontend inbox became visible/focused (throttled cache refresh).
    pub async fn notify_window_focused(&self) -> Result<bool, ForgeCueError> {
        self.inner.notify_window_focused().await
    }

    /// Access account enrollment, authentication, and management operations.
    #[must_use]
    pub const fn accounts(&self) -> AccountsApi<'_> {
        AccountsApi::new(&self.inner)
    }

    /// Access notification listing, querying, syncing, URL resolution, and mutations.
    #[must_use]
    pub const fn notifications(&self) -> NotificationsApi<'_> {
        NotificationsApi::new(&self.inner)
    }

    /// Access versioned configuration, schema validation, Gitify import, and resets.
    #[must_use]
    pub const fn config(&self) -> ConfigApi<'_> {
        ConfigApi::new(&self.inner)
    }

    /// Access reliable state event subscriptions and coalescing sync progress streams.
    #[must_use]
    pub const fn events(&self) -> EventsApi<'_> {
        EventsApi::new(&self.inner)
    }

    /// Access per-account forge capabilities and web shortcut URLs.
    #[must_use]
    pub const fn capabilities(&self) -> CapabilitiesApi<'_> {
        CapabilitiesApi::new(&self.inner)
    }
}
