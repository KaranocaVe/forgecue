//! Cross-platform network connectivity state tracking.

use tokio::sync::watch;

/// Abstract network availability provider.
pub trait NetworkMonitor: Send + Sync {
    /// Return current online status.
    fn is_online(&self) -> bool;
    /// Subscribe to online/offline state transitions.
    fn subscribe(&self) -> watch::Receiver<bool>;
    /// Update connectivity state; returns `true` if the online state actually transitioned.
    fn set_online(&self, online: bool) -> bool;
}

/// Thread-safe network state monitor driven by native frontend observers (e.g., `NWPathMonitor`
/// on macOS) or tests.
///
/// Uses `watch::Sender<bool>` as the sole atomic source of truth, eliminating any torn-state
/// divergence between `is_online()` and subscribers.
#[derive(Debug)]
pub struct AtomicNetworkMonitor {
    tx: watch::Sender<bool>,
}

impl AtomicNetworkMonitor {
    /// Create a monitor initialized with `initially_online`.
    pub fn new(initially_online: bool) -> Self {
        let (tx, _) = watch::channel(initially_online);
        Self { tx }
    }
}

impl Default for AtomicNetworkMonitor {
    fn default() -> Self {
        Self::new(true)
    }
}

impl NetworkMonitor for AtomicNetworkMonitor {
    fn is_online(&self) -> bool {
        *self.tx.borrow()
    }

    fn subscribe(&self) -> watch::Receiver<bool> {
        self.tx.subscribe()
    }

    fn set_online(&self, online: bool) -> bool {
        self.tx.send_if_modified(|current| {
            if *current == online {
                false
            } else {
                *current = online;
                true
            }
        })
    }
}
