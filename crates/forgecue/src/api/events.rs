//! Event subscription & coalescing sync progress stream API facade.

use std::sync::Arc;

use forgecue_core::CoreEngine;

use crate::{EngineStateSnapshot, EventSubscription, ProgressSubscription};

/// Event subscription & progress stream API.
#[derive(Debug, Clone, Copy)]
pub struct EventsApi<'a> {
    inner: &'a Arc<CoreEngine>,
}

impl<'a> EventsApi<'a> {
    pub(crate) const fn new(inner: &'a Arc<CoreEngine>) -> Self {
        Self { inner }
    }

    /// Race-free subscription handshake: returns initial snapshot and a reliable stream whose
    /// events all strictly follow `snapshot.revision`.
    #[must_use]
    pub fn subscribe_with_snapshot(&self) -> (EngineStateSnapshot, EventSubscription) {
        self.inner.subscribe_with_snapshot()
    }

    /// Subscribe to latest-wins coalescing sync progress updates.
    ///
    /// [`ProgressSubscription::changed`] terminates cleanly with `None` upon [`crate::Engine::shutdown`].
    #[must_use]
    pub fn subscribe_progress(&self) -> ProgressSubscription {
        self.inner.subscribe_progress()
    }
}
