//! The clock the app reads the time from.
//!
//! Almost everything that happens in XELOXY happens at a moment in time, and
//! a scheduler has to know what that moment is. Reading the system clock
//! directly makes that untestable: a test cannot ask what happens at nine in
//! the morning without waiting for nine in the morning.
//!
//! So the time comes from a [`Clock`]. The app uses [`SystemClock`], which
//! reads the system clock. A test uses [`FixedClock`], which stands still
//! until it is moved.

use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::Arc;

/// Where the app reads the time from.
pub trait Clock: Send + Sync + std::fmt::Debug {
    /// The current time, in milliseconds since the Unix epoch.
    fn now_ms(&self) -> i64;
}

/// The real clock.
#[derive(Debug, Clone, Copy, Default)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn now_ms(&self) -> i64 {
        chrono::Utc::now().timestamp_millis()
    }
}

/// A clock that stands still until it is moved.
///
/// A test sets the time it wants, runs the code and then moves the clock
/// forward to see what happens next. The clock is shared, so a test can hold
/// a copy and move it while the code under test holds another.
#[derive(Debug, Clone)]
pub struct FixedClock {
    now: Arc<AtomicI64>,
}

impl FixedClock {
    /// A clock that reads `now_ms`.
    pub fn new(now_ms: i64) -> Self {
        Self {
            now: Arc::new(AtomicI64::new(now_ms)),
        }
    }

    /// Move the clock to `now_ms`.
    pub fn set(&self, now_ms: i64) {
        self.now.store(now_ms, Ordering::SeqCst);
    }

    /// Move the clock forward by `by_ms`.
    pub fn advance(&self, by_ms: i64) {
        self.now.fetch_add(by_ms, Ordering::SeqCst);
    }
}

impl Clock for FixedClock {
    fn now_ms(&self) -> i64 {
        self.now.load(Ordering::SeqCst)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_system_clock_reads_the_wall_clock() {
        let clock = SystemClock;
        let now = clock.now_ms();
        /* The test only checks that the clock is in the same decade as the
        test itself, so it cannot fail because a machine's clock is off. */
        assert!(now > 1_600_000_000_000);
    }

    #[test]
    fn a_fixed_clock_stands_still_until_it_is_moved() {
        let clock = FixedClock::new(1_000);
        assert_eq!(clock.now_ms(), 1_000);
        assert_eq!(clock.now_ms(), 1_000);
        clock.advance(500);
        assert_eq!(clock.now_ms(), 1_500);
        clock.set(42);
        assert_eq!(clock.now_ms(), 42);
    }

    #[test]
    fn a_fixed_clock_is_shared_by_the_copies_of_it() {
        let clock = FixedClock::new(1_000);
        let copy = clock.clone();
        copy.advance(250);
        assert_eq!(clock.now_ms(), 1_250);
    }
}
