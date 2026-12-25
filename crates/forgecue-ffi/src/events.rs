//! FFI state events, observer callback trait, cancellation token, and non-blocking dispatch loop.

use std::sync::Arc;

use forgecue::{
    CancellationToken, EventStreamItem, EventSubscription, ProgressSubscription, StateEvent,
};

use crate::types::{
    FfiActionFailure, FfiConfigStatus, FfiNotification, FfiStateSnapshot, FfiSyncProgress,
    inbox_status_slug,
};

/// Reliable state-change event delivered to native observers.
#[derive(Debug, Clone, uniffi::Enum)]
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

impl FfiStateEvent {
    fn try_from_core(e: StateEvent) -> Option<Self> {
        Some(match e {
            StateEvent::EngineStarted { revision } => Self::EngineStarted { revision },
            StateEvent::EngineStopped { revision } => Self::EngineStopped { revision },
            StateEvent::StatusChanged {
                revision,
                status,
                is_online,
                is_paused,
                ..
            } => Self::StatusChanged {
                revision,
                status: inbox_status_slug(status),
                is_online,
                is_paused,
            },
            StateEvent::AccountsChanged {
                revision,
                account_ids,
            } => Self::AccountsChanged {
                revision,
                account_ids: account_ids.into_iter().map(|id| id.to_string()).collect(),
            },
            StateEvent::NotificationsUpdated {
                revision,
                account_id,
                total_count,
                unread_count,
            } => Self::NotificationsUpdated {
                revision,
                account_id: account_id.map(|id| id.to_string()),
                total_count: total_count as u64,
                unread_count: unread_count as u64,
            },
            StateEvent::NewNotificationsArrived {
                revision,
                notifications,
            } => Self::NewNotificationsArrived {
                revision,
                notifications: notifications.iter().map(FfiNotification::from).collect(),
            },
            StateEvent::NotificationsCleared {
                revision,
                composite_keys,
            } => Self::NotificationsCleared {
                revision,
                composite_keys,
            },
            StateEvent::ActionFailed { revision, failure } => Self::ActionFailed {
                revision,
                failure: FfiActionFailure::from(&failure),
            },
            StateEvent::ConfigChanged { revision, status } => Self::ConfigChanged {
                revision,
                status: FfiConfigStatus::from(&status),
            },
            _ => return None,
        })
    }
}

/// Foreign callback interface implemented by native frontends (Swift / Kotlin / C#).
#[uniffi::export(with_foreign)]
pub trait FfiEventObserver: Send + Sync {
    fn on_event(&self, event: FfiStateEvent);
    fn on_progress(&self, progress: FfiSyncProgress);
    fn on_resync_required(&self, latest_revision: u64);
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
    pub(crate) initial_snapshot: FfiStateSnapshot,
    pub(crate) cancel: CancellationToken,
}

#[uniffi::export]
impl FfiSubscription {
    pub fn initial_snapshot(&self) -> FfiStateSnapshot {
        self.initial_snapshot.clone()
    }

    pub fn unsubscribe(&self) {
        self.cancel.cancel();
    }
}

impl Drop for FfiSubscription {
    fn drop(&mut self) {
        self.cancel.cancel();
    }
}

/// Drive one observer subscription:
/// - Guards `progress_rx.changed()` with `progress_open` so a closed watch channel never busy-spins.
/// - Offloads synchronous foreign callbacks via `spawn_blocking` (sequentially per observer to
///   preserve strict FIFO order) so a slow foreign callback never starves Tokio worker threads.
pub(crate) async fn run_observer_loop(
    mut sub: EventSubscription,
    mut progress_rx: ProgressSubscription,
    observer: Arc<dyn FfiEventObserver>,
    child_cancel: CancellationToken,
    shutdown: CancellationToken,
) {
    let mut progress_open = true;
    loop {
        tokio::select! {
            () = child_cancel.cancelled() => break,
            () = shutdown.cancelled() => break,
            item = sub.recv() => {
                match item {
                    Some(EventStreamItem::Event(ev)) => {
                        if let Some(ffi_ev) = FfiStateEvent::try_from_core(ev) {
                            let obs = Arc::clone(&observer);
                            let _ = tokio::task::spawn_blocking(move || obs.on_event(ffi_ev)).await;
                        }
                    }
                    Some(EventStreamItem::ResyncRequired { latest_revision }) => {
                        let obs = Arc::clone(&observer);
                        let _ = tokio::task::spawn_blocking(move || {
                            obs.on_resync_required(latest_revision);
                        }).await;
                    }
                    Some(_) => {}
                    None => break,
                }
            }
            changed = progress_rx.changed(), if progress_open => {
                match changed {
                    Some(p) => {
                        let obs = Arc::clone(&observer);
                        let ffi_p: FfiSyncProgress = p.into();
                        let _ = tokio::task::spawn_blocking(move || obs.on_progress(ffi_p)).await;
                    }
                    None => {
                        progress_open = false;
                    }
                }
            }
        }
    }
}
