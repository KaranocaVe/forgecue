//! Controllable clock abstraction for deterministic scheduling, backoff, and tests.

use std::sync::atomic::{AtomicI64, Ordering};

use chrono::{DateTime, Duration, Utc};

/// Abstract wall-clock provider.
pub trait Clock: Send + Sync {
    /// Return the current UTC timestamp.
    fn now(&self) -> DateTime<Utc>;
}

/// Real system UTC clock.
#[derive(Debug, Default, Clone, Copy)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> DateTime<Utc> {
        Utc::now()
    }
}

/// Deterministic mock clock controllable from unit and concurrency tests.
#[derive(Debug)]
pub struct MockClock {
    epoch_ms: AtomicI64,
}

impl MockClock {
    /// Create a mock clock initialized at `initial`.
    pub fn new(initial: DateTime<Utc>) -> Self {
        Self {
            epoch_ms: AtomicI64::new(initial.timestamp_millis()),
        }
    }

    /// Advance the mock clock by a `chrono::Duration`.
    pub fn advance(&self, delta: Duration) {
        self.epoch_ms
            .fetch_add(delta.num_milliseconds(), Ordering::SeqCst);
    }

    /// Advance the mock clock by a `std::time::Duration`.
    pub fn advance_std(&self, delta: std::time::Duration) {
        let millis = i64::try_from(delta.as_millis()).unwrap_or(i64::MAX);
        self.epoch_ms.fetch_add(millis, Ordering::SeqCst);
    }

    /// Set the mock clock directly to `time`.
    pub fn set(&self, time: DateTime<Utc>) {
        self.epoch_ms
            .store(time.timestamp_millis(), Ordering::SeqCst);
    }
}

impl Clock for MockClock {
    fn now(&self) -> DateTime<Utc> {
        DateTime::from_timestamp_millis(self.epoch_ms.load(Ordering::SeqCst))
            .unwrap_or(DateTime::UNIX_EPOCH)
    }
}
