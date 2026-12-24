//! Thin UniFFI adapter layer exposing ForgeCue to Swift and future native frontends.
//!
//! Phase 2 prototype validates:
//! - Swift async/await <-> Rust Tokio async
//! - Foreign callback interfaces invoked from Rust background tasks
//! - Structured error mapping across FFI
//! - Cooperative cancellation via `FfiCancelToken`
//! - Clean ARC <-> Rust `Arc` ownership and drop semantics
//! - Engine start/shutdown lifecycle & Tokio runtime cleanup

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::time::Duration;

use tokio::sync::{Mutex, broadcast};
use tokio_util::sync::CancellationToken;

uniffi::setup_scaffolding!();

static ACTIVE_ENGINE_INSTANCES: AtomicUsize = AtomicUsize::new(0);

/// Returns the number of live `FfiEnginePrototype` instances (for ARC/ownership tests).
#[uniffi::export]
pub fn active_ffi_engine_count() -> u64 {
    ACTIVE_ENGINE_INSTANCES.load(Ordering::SeqCst) as u64
}

/// Structured error mapped across the FFI boundary.
#[derive(Debug, thiserror::Error, uniffi::Error)]
pub enum FfiError {
    #[error("Invalid input: {message}")]
    InvalidInput { message: String },
    #[error("Engine is not running")]
    NotRunning,
    #[error("Operation cancelled")]
    Cancelled,
    #[error("Internal error: {message}")]
    Internal { message: String },
}

/// Event delivered to foreign observers.
#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiEvent {
    pub revision: u64,
    pub kind: String,
    pub payload: String,
}

/// Foreign callback interface implemented in Swift (or Kotlin/C#).
#[uniffi::export(with_foreign)]
pub trait FfiEventObserver: Send + Sync {
    fn on_event(&self, event: FfiEvent);
    fn on_resync_required(&self, latest_revision: u64);
}

/// Cooperative cancellation handle passed from Swift into async Rust calls.
#[derive(uniffi::Object)]
pub struct FfiCancelToken {
    token: CancellationToken,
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

/// Subscription handle; dropping or cancelling stops background event delivery.
#[derive(uniffi::Object)]
pub struct FfiSubscription {
    cancel: CancellationToken,
}

#[uniffi::export]
impl FfiSubscription {
    pub fn unsubscribe(&self) {
        self.cancel.cancel();
    }
}

impl Drop for FfiSubscription {
    fn drop(&mut self) {
        self.cancel.cancel();
    }
}

/// Phase 2 FFI Engine prototype verifying Tokio runtime lifecycle, async calls,
/// cancellation, callbacks, and ARC ownership.
#[derive(uniffi::Object)]
pub struct FfiEnginePrototype {
    running: AtomicBool,
    revision: AtomicU64,
    events_tx: broadcast::Sender<FfiEvent>,
    shutdown: CancellationToken,
    tasks: Mutex<tokio::task::JoinSet<()>>,
}

#[uniffi::export(async_runtime = "tokio")]
impl FfiEnginePrototype {
    #[uniffi::constructor]
    pub fn new() -> Arc<Self> {
        ACTIVE_ENGINE_INSTANCES.fetch_add(1, Ordering::SeqCst);
        let (events_tx, _) = broadcast::channel(64);
        Arc::new(Self {
            running: AtomicBool::new(false),
            revision: AtomicU64::new(0),
            events_tx,
            shutdown: CancellationToken::new(),
            tasks: Mutex::new(tokio::task::JoinSet::new()),
        })
    }

    pub async fn start(&self) -> Result<u64, FfiError> {
        tokio::task::yield_now().await;
        if self.shutdown.is_cancelled() {
            return Err(FfiError::NotRunning);
        }
        if !self.running.swap(true, Ordering::SeqCst) {
            let rev = self.revision.fetch_add(1, Ordering::SeqCst) + 1;
            let _ = self.events_tx.send(FfiEvent {
                revision: rev,
                kind: "started".to_string(),
                payload: "engine started".to_string(),
            });
        }
        Ok(self.revision.load(Ordering::SeqCst))
    }

    pub async fn emit_test_event(&self, payload: String) -> Result<u64, FfiError> {
        tokio::task::yield_now().await;
        if !self.running.load(Ordering::SeqCst) {
            return Err(FfiError::NotRunning);
        }
        if payload.trim().is_empty() {
            return Err(FfiError::InvalidInput {
                message: "payload must not be empty".to_string(),
            });
        }
        let rev = self.revision.fetch_add(1, Ordering::SeqCst) + 1;
        let _ = self.events_tx.send(FfiEvent {
            revision: rev,
            kind: "notification_updated".to_string(),
            payload,
        });
        Ok(rev)
    }

    pub async fn wait_with_cancel(
        &self,
        delay_ms: u64,
        cancel: Arc<FfiCancelToken>,
    ) -> Result<String, FfiError> {
        if !self.running.load(Ordering::SeqCst) {
            return Err(FfiError::NotRunning);
        }
        tokio::select! {
            () = cancel.token.cancelled() => Err(FfiError::Cancelled),
            () = self.shutdown.cancelled() => Err(FfiError::NotRunning),
            () = tokio::time::sleep(Duration::from_millis(delay_ms)) => {
                Ok(format!("completed after {delay_ms}ms"))
            }
        }
    }

    pub async fn subscribe(
        &self,
        observer: Arc<dyn FfiEventObserver>,
    ) -> Result<Arc<FfiSubscription>, FfiError> {
        if self.shutdown.is_cancelled() {
            return Err(FfiError::NotRunning);
        }
        let mut rx = self.events_tx.subscribe();
        let sub_cancel = CancellationToken::new();
        let child_cancel = sub_cancel.child_token();
        let shutdown = self.shutdown.clone();
        let latest_rev = Arc::new(AtomicU64::new(self.revision.load(Ordering::SeqCst)));

        let mut tasks = self.tasks.lock().await;
        tasks.spawn(async move {
            loop {
                tokio::select! {
                    () = child_cancel.cancelled() => break,
                    () = shutdown.cancelled() => break,
                    recv = rx.recv() => {
                        match recv {
                            Ok(event) => {
                                latest_rev.store(event.revision, Ordering::SeqCst);
                                observer.on_event(event);
                            }
                            Err(broadcast::error::RecvError::Lagged(_)) => {
                                observer.on_resync_required(latest_rev.load(Ordering::SeqCst));
                            }
                            Err(broadcast::error::RecvError::Closed) => break,
                        }
                    }
                }
            }
        });

        Ok(Arc::new(FfiSubscription { cancel: sub_cancel }))
    }

    pub async fn shutdown(&self) -> Result<(), FfiError> {
        self.running.store(false, Ordering::SeqCst);
        self.shutdown.cancel();
        let mut tasks = self.tasks.lock().await;
        while tasks.join_next().await.is_some() {}
        Ok(())
    }
}

impl Drop for FfiEnginePrototype {
    fn drop(&mut self) {
        self.shutdown.cancel();
        ACTIVE_ENGINE_INSTANCES.fetch_sub(1, Ordering::SeqCst);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn prototype_lifecycle_and_cancel() {
        let engine = FfiEnginePrototype::new();
        assert_eq!(engine.start().await.ok(), Some(1));

        let token = FfiCancelToken::new();
        let cancel_clone = Arc::clone(&token);
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(20)).await;
            cancel_clone.cancel();
        });

        let res = engine.wait_with_cancel(5_000, token).await;
        assert!(matches!(res, Err(FfiError::Cancelled)));

        assert!(engine.shutdown().await.is_ok());
        assert!(matches!(
            engine.emit_test_event("x".to_string()).await,
            Err(FfiError::NotRunning)
        ));
    }
}
