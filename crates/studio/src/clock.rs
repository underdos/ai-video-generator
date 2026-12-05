//! Injectable time, so lockouts, expiries, and Schedules are testable.

use std::sync::{Arc, Mutex};

use time::{Duration, OffsetDateTime};

/// Where Studio gets "now" from.
pub trait Clock: Send + Sync + 'static {
    fn now(&self) -> OffsetDateTime;
}

/// The real wall clock.
#[derive(Debug, Clone, Copy, Default)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> OffsetDateTime {
        OffsetDateTime::now_utc()
    }
}

/// A clock that only moves when told to. Clones share the same time.
#[derive(Debug, Clone)]
pub struct ManualClock(Arc<Mutex<OffsetDateTime>>);

impl ManualClock {
    pub fn new(start: OffsetDateTime) -> Self {
        Self(Arc::new(Mutex::new(start)))
    }

    /// A manual clock starting at the current wall-clock time, in whole
    /// seconds so times survive Postgres' microsecond precision unchanged.
    pub fn starting_now() -> Self {
        let now = OffsetDateTime::now_utc();
        Self::new(now - Duration::nanoseconds(i64::from(now.nanosecond())))
    }

    pub fn advance(&self, by: Duration) {
        *self.0.lock().expect("clock lock") += by;
    }
}

impl Clock for ManualClock {
    fn now(&self) -> OffsetDateTime {
        *self.0.lock().expect("clock lock")
    }
}
