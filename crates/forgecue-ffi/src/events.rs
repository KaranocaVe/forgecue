//! FFI state events, foreign observer trait, cancellation token, and subscription handle.

use std::sync::Arc;

use forgecue::CancellationToken;
use forgecue_bridge::{BridgeObserver, BridgeStateEvent, BridgeSubscription, BridgeSyncProgress};

pub use crate::types::FfiStateEvent;
use crate::types::{FfiStateSnapshot, FfiSyncProgress};

/// Foreign callback interface implemented by native frontends (Swift / Kotlin / C#).
#[uniffi::export(with_foreign)]
pub trait FfiEventObserver: Send + Sync {
    fn on_event(&self, event: FfiStateEvent);
    fn on_progress(&self, progress: FfiSyncProgress);
    fn on_resync_required(&self, latest_revision: u64);
}

pub(crate) struct FfiObserverAdapter {
    observer: Arc<dyn FfiEventObserver>,
}

impl FfiObserverAdapter {
    pub(crate) fn new(observer: Arc<dyn FfiEventObserver>) -> Arc<Self> {
        Arc::new(Self { observer })
    }
}

impl BridgeObserver for FfiObserverAdapter {
    fn on_event(&self, event: BridgeStateEvent) {
        self.observer.on_event(event);
    }

    fn on_progress(&self, progress: BridgeSyncProgress) {
        self.observer.on_progress(progress);
    }

    fn on_resync_required(&self, latest_revision: u64) {
        self.observer.on_resync_required(latest_revision);
    }
}

/// Cooperative cancellation token passed from native code into async Rust calls.
#[derive(uniffi::Object)]
pub struct FfiCancelToken {
    pub(crate) token: CancellationToken,
}

#[uniffi::export]
impl FfiCancelToken {
    #[uniffi::constructor]
    pub fn new() -> Arc<Self> {
        Arc::new(Self {
            token: CancellationToken::new(),
        })
    }

    pub fn cancel(&self) {
        self.token.cancel();
    }

    pub fn is_cancelled(&self) -> bool {
        self.token.is_cancelled()
    }
}

/// Subscription handle; cancels listener tasks on explicit `unsubscribe()` or native `deinit`.
#[derive(uniffi::Object)]
pub struct FfiSubscription {
    pub(crate) inner: BridgeSubscription,
}

#[uniffi::export]
impl FfiSubscription {
    pub fn initial_snapshot(&self) -> FfiStateSnapshot {
        self.inner.initial_snapshot().clone()
    }

    pub fn unsubscribe(&self) {
        self.inner.unsubscribe();
    }
}
