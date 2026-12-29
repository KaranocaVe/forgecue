//! Tokio <-> GLib main loop bridge.
//!
//! Keeps 100% of GTK 4 / Libadwaita widget mutations strictly on the GLib main thread while
//! running all `forgecue::Engine` async I/O and D-Bus monitors on a dedicated 2-worker Tokio
//! runtime initialized lazily via `OnceLock`.

use std::future::Future;
use std::sync::OnceLock;

use gtk4::glib;
use tokio::runtime::{Builder, Runtime};

static TOKIO_RUNTIME: OnceLock<Runtime> = OnceLock::new();

/// Access the shared 2-worker Tokio runtime.
pub(crate) fn runtime() -> &'static Runtime {
    TOKIO_RUNTIME.get_or_init(|| {
        Builder::new_multi_thread()
            .worker_threads(2)
            .thread_name("forgecue-tokio")
            .enable_all()
            .build()
            .unwrap_or_else(|err| panic!("failed to initialize ForgeCue Tokio runtime: {err}"))
    })
}

/// Spawn a background future onto the shared Tokio runtime.
pub(crate) fn spawn<F>(future: F) -> tokio::task::JoinHandle<F::Output>
where
    F: Future + Send + 'static,
    F::Output: Send + 'static,
{
    runtime().spawn(future)
}

/// Run an async task on the Tokio runtime and deliver its output back onto the GLib main loop.
pub(crate) fn run_on_tokio_then_glib<F, T, C>(future: F, on_complete: C)
where
    F: Future<Output = T> + Send + 'static,
    T: Send + 'static,
    C: FnOnce(T) + 'static,
{
    let (tx, rx) = async_channel::bounded::<T>(1);
    runtime().spawn(async move {
        let output = future.await;
        let _ = tx.send(output).await;
    });
    glib::spawn_future_local(async move {
        if let Ok(output) = rx.recv().await {
            on_complete(output);
        }
    });
}

/// Run an async future on the Tokio runtime and await its completion from a GLib local future.
#[cfg(feature = "screenshot-demo")]
pub(crate) async fn run_on_tokio<F, T>(future: F) -> Option<T>
where
    F: Future<Output = T> + Send + 'static,
    T: Send + 'static,
{
    let (tx, rx) = async_channel::bounded::<T>(1);
    runtime().spawn(async move {
        let output = future.await;
        let _ = tx.send(output).await;
    });
    rx.recv().await.ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shared_tokio_runtime_executes_async_work() {
        let val = runtime().block_on(async { 21 * 2 });
        assert_eq!(val, 42);
    }
}
