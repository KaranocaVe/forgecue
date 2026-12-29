//! Reliable state-event broadcast subscription and latest-wins sync progress stream.

use std::sync::{Arc, Weak};

use forgecue_models::{EngineStateSnapshot, EventStreamItem, StateEvent, SyncProgress};
use tokio::sync::{broadcast, watch};
use tokio_util::sync::CancellationToken;

use super::StateStore;

/// Default bounded capacity for reliable state-change broadcast subscribers.
pub const DEFAULT_EVENT_CHANNEL_CAPACITY: usize = 256;

/// Reliable subscriber stream paired with explicit lag -> `ResyncRequired` signaling.
///
/// Guarantees delivery of [`StateEvent::EngineStopped`] exactly once on engine shutdown
/// (even after a `Lagged` resync) before terminating with `None`.
pub struct EventSubscription {
    rx: broadcast::Receiver<StateEvent>,
    state: Weak<StateStore>,
    initial_revision: u64,
    min_revision_exclusive: u64,
    sub_cancel: CancellationToken,
    shutdown_signal: CancellationToken,
    saw_stopped: bool,
    ended: bool,
}

impl std::fmt::Debug for EventSubscription {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EventSubscription")
            .field("min_revision_exclusive", &self.min_revision_exclusive)
            .field("cancelled", &self.sub_cancel.is_cancelled())
            .field("saw_stopped", &self.saw_stopped)
            .field("ended", &self.ended)
            .finish_non_exhaustive()
    }
}

impl EventSubscription {
    /// Receive the next state event (or `ResyncRequired` if consumer lagged behind the bounded queue).
    ///
    /// Automatically skips any buffered non-terminal event with `revision <= min_revision_exclusive`
    /// so `subscribe_with_snapshot()` is race-free and duplicate-free. [`StateEvent::EngineStopped`]
    /// is never filtered out by `min_revision_exclusive`, guaranteeing every subscriber observes
    /// shutdown exactly once (even after a `Lagged` resync) before receiving `None`.
    pub async fn recv(&mut self) -> Option<EventStreamItem> {
        if self.ended || self.sub_cancel.is_cancelled() {
            return None;
        }
        loop {
            if self.shutdown_signal.is_cancelled() {
                match self.rx.try_recv() {
                    Ok(event) => {
                        if let Some(item) = self.handle_received_event(event) {
                            return Some(item);
                        }
                        if self.ended {
                            return None;
                        }
                    }
                    Err(broadcast::error::TryRecvError::Lagged(_)) => {
                        return Some(self.handle_lagged());
                    }
                    Err(
                        broadcast::error::TryRecvError::Empty
                        | broadcast::error::TryRecvError::Closed,
                    ) => {
                        return self.finish_with_optional_stopped();
                    }
                }
            }

            tokio::select! {
                biased;
                () = self.sub_cancel.cancelled() => {
                    self.ended = true;
                    return None;
                }
                msg = self.rx.recv() => {
                    match msg {
                        Ok(event) => {
                            if let Some(item) = self.handle_received_event(event) {
                                return Some(item);
                            }
                            if self.ended {
                                return None;
                            }
                        }
                        Err(broadcast::error::RecvError::Lagged(_)) => {
                            return Some(self.handle_lagged());
                        }
                        Err(broadcast::error::RecvError::Closed) => {
                            return self.finish_with_optional_stopped();
                        }
                    }
                }
                () = self.shutdown_signal.cancelled() => {
                    // Loop once to drain buffered events (including `EngineStopped`) before closing.
                }
            }
        }
    }

    fn handle_received_event(&mut self, event: StateEvent) -> Option<EventStreamItem> {
        if matches!(event, StateEvent::EngineStopped { .. }) {
            self.ended = true;
            if self.saw_stopped {
                return None;
            }
            self.saw_stopped = true;
            return Some(EventStreamItem::Event(event));
        }
        if event.revision() <= self.min_revision_exclusive {
            return None;
        }
        Some(EventStreamItem::Event(event))
    }

    fn handle_lagged(&mut self) -> EventStreamItem {
        let latest = self
            .state
            .upgrade()
            .map_or(self.min_revision_exclusive, |s| s.revision());
        self.min_revision_exclusive = latest;
        EventStreamItem::ResyncRequired {
            latest_revision: latest,
        }
    }

    fn finish_with_optional_stopped(&mut self) -> Option<EventStreamItem> {
        if !self.saw_stopped
            && let Some(stopped_rev) = self
                .state
                .upgrade()
                .and_then(|s| s.stopped_revision())
                .filter(|&rev| rev > self.initial_revision)
        {
            self.saw_stopped = true;
            self.ended = true;
            return Some(EventStreamItem::Event(StateEvent::EngineStopped {
                revision: stopped_rev,
            }));
        }
        self.ended = true;
        None
    }

    /// Cancel this subscription immediately.
    pub fn cancel(&self) {
        self.sub_cancel.cancel();
    }

    #[cfg(test)]
    pub(super) fn try_recv_for_test(
        &mut self,
    ) -> Result<StateEvent, broadcast::error::TryRecvError> {
        self.rx.try_recv()
    }
}

/// Latest-wins coalescing sync progress stream that terminates cleanly on engine shutdown.
pub struct ProgressSubscription {
    rx: watch::Receiver<SyncProgress>,
    sub_cancel: CancellationToken,
    shutdown_signal: CancellationToken,
}

impl std::fmt::Debug for ProgressSubscription {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ProgressSubscription")
            .field("current", &self.current())
            .field("cancelled", &self.sub_cancel.is_cancelled())
            .finish_non_exhaustive()
    }
}

impl ProgressSubscription {
    /// Read the most recent [`SyncProgress`] snapshot without waiting.
    pub fn current(&self) -> SyncProgress {
        self.rx.borrow().clone()
    }

    /// Wait for the next progress update, returning `None` if cancelled or after engine shutdown.
    pub async fn changed(&mut self) -> Option<SyncProgress> {
        if self.sub_cancel.is_cancelled() || self.shutdown_signal.is_cancelled() {
            return None;
        }
        tokio::select! {
            biased;
            () = self.sub_cancel.cancelled() => None,
            () = self.shutdown_signal.cancelled() => None,
            res = self.rx.changed() => {
                res.ok().map(|()| self.rx.borrow_and_update().clone())
            }
        }
    }

    /// Cancel this progress subscription immediately.
    pub fn cancel(&self) {
        self.sub_cancel.cancel();
    }
}

impl StateStore {
    /// Race-free handshake: subscribes BEFORE taking the initial snapshot so zero events
    /// can slip between snapshot capture and live delivery, and already-reflected events are skipped.
    pub fn subscribe_with_snapshot(
        self: &Arc<Self>,
        shutdown_signal: CancellationToken,
    ) -> (EngineStateSnapshot, EventSubscription) {
        let rx = self.events_tx.subscribe();
        let snap = self.snapshot();
        let sub = EventSubscription {
            rx,
            state: Arc::downgrade(self),
            initial_revision: snap.revision,
            min_revision_exclusive: snap.revision,
            sub_cancel: CancellationToken::new(),
            shutdown_signal,
            saw_stopped: false,
            ended: false,
        };
        (snap, sub)
    }

    /// Subscribe to latest-wins coalescing sync progress updates that terminate cleanly on shutdown.
    pub fn subscribe_progress(&self, shutdown_signal: CancellationToken) -> ProgressSubscription {
        ProgressSubscription {
            rx: self.progress_tx.subscribe(),
            sub_cancel: CancellationToken::new(),
            shutdown_signal,
        }
    }

    pub fn update_progress(&self, progress: SyncProgress) {
        let _ = self.progress_tx.send(progress);
    }
}
