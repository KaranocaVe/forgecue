//! Shared test helpers and deterministic synchronization utilities for `forgecue-core` integration tests.
#![allow(dead_code, clippy::expect_used)]

use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use forgecue_adapters::{ForgeHttpClient, RetryPolicy};

pub(crate) fn fast_http() -> ForgeHttpClient {
    ForgeHttpClient::new(RetryPolicy {
        max_retries: 1,
        base_delay: Duration::from_millis(5),
        max_delay: Duration::from_millis(20),
    })
    .expect("http")
}

/// Deterministic poll-predicate helper replacing blind `tokio::time::sleep` waits.
/// Yields cooperatively first, falling back to tiny 2ms polls up to `timeout`.
pub(crate) async fn wait_until<F>(timeout: Duration, description: &str, mut predicate: F)
where
    F: FnMut() -> bool,
{
    let deadline = tokio::time::Instant::now() + timeout;
    for _ in 0..8 {
        if predicate() {
            return;
        }
        tokio::task::yield_now().await;
    }
    while !predicate() {
        assert!(
            tokio::time::Instant::now() < deadline,
            "timed out waiting for condition: {description}"
        );
        tokio::time::sleep(Duration::from_millis(2)).await;
    }
}

/// Wait deterministically until an atomic counter reaches at least `expected`.
pub(crate) async fn wait_for_atomic(counter: &AtomicUsize, expected: usize, timeout: Duration) {
    wait_until(timeout, &format!("atomic counter >= {expected}"), || {
        counter.load(Ordering::SeqCst) >= expected
    })
    .await;
}
