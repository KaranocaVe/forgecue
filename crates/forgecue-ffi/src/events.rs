//! FFI state events, foreign observer trait, cancellation token, and subscription handle.

use std::sync::Arc;

use forgecue::CancellationToken;
use forgecue_bridge::{BridgeObserver, BridgeStateEvent, BridgeSubscription, BridgeSyncProgress};

use crate::error::FfiErrorInfo;
use crate::types::{
    FfiActionFailure, FfiConfigStatus, FfiNotification, FfiStateSnapshot, FfiSyncProgress,
};

/// Reliable state-change event delivered to native observers.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum FfiStateEvent {
    EngineStarted {
        revision: u64,
    },
    EngineStopped {
        revision: u64,
    },
    StatusChanged {
        revision: u64,
        status: String,
        is_online: bool,
        is_paused: bool,
        global_error: Option<FfiErrorInfo>,
    },
    AccountsChanged {
        revision: u64,
        account_ids: Vec<String>,
    },
    NotificationsUpdated {
        revision: u64,
        account_id: Option<String>,
        total_count: u64,
        unread_count: u64,
    },
    NewNotificationsArrived {
        revision: u64,
        notifications: Vec<FfiNotification>,
    },
    NotificationsCleared {
        revision: u64,
        composite_keys: Vec<String>,
    },
    ActionFailed {
        revision: u64,
        failure: FfiActionFailure,
    },
    ConfigChanged {
        revision: u64,
        status: FfiConfigStatus,
    },
}

impl From<BridgeStateEvent> for FfiStateEvent {
    fn from(e: BridgeStateEvent) -> Self {
        match e {
            BridgeStateEvent::EngineStarted { revision } => Self::EngineStarted { revision },
            BridgeStateEvent::EngineStopped { revision } => Self::EngineStopped { revision },
            BridgeStateEvent::StatusChanged {
                revision,
                status,
                is_online,
                is_paused,
                global_error,
            } => Self::StatusChanged {
                revision,
                status,
                is_online,
                is_paused,
                global_error: global_error.map(FfiErrorInfo::from),
            },
            BridgeStateEvent::AccountsChanged {
                revision,
                account_ids,
            } => Self::AccountsChanged {
                revision,
                account_ids,
            },
            BridgeStateEvent::NotificationsUpdated {
                revision,
                account_id,
                total_count,
                unread_count,
            } => Self::NotificationsUpdated {
                revision,
                account_id,
                total_count,
                unread_count,
            },
            BridgeStateEvent::NewNotificationsArrived {
                revision,
                notifications,
            } => Self::NewNotificationsArrived {
                revision,
                notifications: notifications
                    .into_iter()
                    .map(FfiNotification::from)
                    .collect(),
            },
            BridgeStateEvent::NotificationsCleared {
                revision,
                composite_keys,
            } => Self::NotificationsCleared {
                revision,
                composite_keys,
            },
            BridgeStateEvent::ActionFailed { revision, failure } => Self::ActionFailed {
                revision,
                failure: FfiActionFailure::from(failure),
            },
            BridgeStateEvent::ConfigChanged { revision, status } => Self::ConfigChanged {
                revision,
                status: FfiConfigStatus::from(status),
            },
        }
    }
}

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
        self.observer.on_event(FfiStateEvent::from(event));
    }

    fn on_progress(&self, progress: BridgeSyncProgress) {
        self.observer.on_progress(FfiSyncProgress::from(progress));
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
        FfiStateSnapshot::from(self.inner.initial_snapshot().clone())
    }

    pub fn unsubscribe(&self) {
        self.inner.unsubscribe();
    }
}
