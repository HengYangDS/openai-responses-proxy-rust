//! Relay clocks: per-context monotonic seconds for deadlines and wall-clock seconds for records.

#[cfg(test)]
use std::sync::{Arc, Mutex};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

/// The monotonic base offsets `Instant` so absolute deadline values stay comparable across
/// the context lifetime.
pub(crate) const MONOTONIC_BASE: f64 = 80_000.0;

pub(crate) struct Clock {
    start: Instant,
    #[cfg(test)]
    frozen: Mutex<Option<f64>>,
}

impl Clock {
    pub(crate) fn new() -> Self {
        Self {
            start: Instant::now(),
            #[cfg(test)]
            frozen: Mutex::new(None),
        }
    }

    pub(crate) fn monotonic(&self) -> f64 {
        #[cfg(test)]
        if let Some(value) = *self
            .frozen
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
        {
            return value;
        }
        MONOTONIC_BASE + self.start.elapsed().as_secs_f64()
    }

    #[cfg(test)]
    fn replace_frozen(&self, value: Option<f64>) -> Option<f64> {
        let mut slot = self
            .frozen
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        std::mem::replace(&mut *slot, value)
    }

    #[cfg(test)]
    fn advance_frozen(&self, seconds: f64) {
        let mut slot = self
            .frozen
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        *slot = slot.map(|now| now + seconds);
    }
}

pub(crate) fn monotonic() -> f64 {
    super::context::current().clock.monotonic()
}

pub(crate) fn wall_seconds() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0.0, |delta| delta.as_secs_f64())
}

/// Freezes the current context's `monotonic()` until the guard drops.
#[cfg(test)]
pub(crate) struct FrozenClock {
    clock: Arc<Clock>,
    previous: Option<f64>,
}

#[cfg(test)]
pub(crate) fn freeze(start: f64) -> FrozenClock {
    let clock = Arc::clone(&super::context::current().clock);
    let previous = clock.replace_frozen(Some(start));
    FrozenClock { clock, previous }
}

#[cfg(test)]
impl FrozenClock {
    pub(crate) fn advance(&self, seconds: f64) {
        self.clock.advance_frozen(seconds);
    }
}

#[cfg(test)]
impl Drop for FrozenClock {
    fn drop(&mut self) {
        let previous = self.previous;
        let _ = self.clock.replace_frozen(previous);
    }
}
