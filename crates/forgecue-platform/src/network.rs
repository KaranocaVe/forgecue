//! Cross-platform network connectivity state tracking.

use std::sync::atomic::{AtomicBool, Ordering};

use tokio::sync::watch;

/// Abstract network availability provider.
pub trait NetworkMonitor: Send + Sync {
    fn is_online(&self) -> bool;
    fn subscribe(&self) -> watch::Receiver<bool>;
    fn set_online(&self, online: bool);
}

/// Thread-safe network state monitor driven by native frontend observers (e.g., `NWPathMonitor`
/// on macOS) or tests.
#[derive(Debug)]
pub struct AtomicNetworkMonitor {
    online: AtomicBool,
    tx: watch::Sender<bool>,
}

impl AtomicNetworkMonitor {
    pub fn new(initially_online: bool) -> Self {
        let (tx, _) = watch::channel(initially_online);
        Self {
            online: AtomicBool::new(initially_online),
            tx,
        }
    }
}

impl Default for AtomicNetworkMonitor {
    fn default() -> Self {
        Self::new(true)
    }
}

impl NetworkMonitor for AtomicNetworkMonitor {
    fn is_online(&self) -> bool {
        self.online.load(Ordering::SeqCst)
    }

    fn subscribe(&self) -> watch::Receiver<bool> {
        self.tx.subscribe()
    }

    fn set_online(&self, online: bool) {
        let prev = self.online.swap(online, Ordering::SeqCst);
        if prev != online {
            let _ = self.tx.send(online);
        }
    }
}
