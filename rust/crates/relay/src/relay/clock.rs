//! Process clocks: monotonic seconds for deadlines and wall-clock seconds for record times.

#[cfg(test)]
use std::cell::Cell;
use std::sync::OnceLock;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

/// The monotonic base offsets `Instant` so absolute deadline values stay comparable across
/// the process lifetime.
pub(crate) const MONOTONIC_BASE: f64 = 80_000.0;

#[cfg(test)]
thread_local! {
    static FROZEN: Cell<Option<f64>> = const { Cell::new(None) };
}

pub(crate) fn monotonic() -> f64 {
    #[cfg(test)]
    if let Some(value) = FROZEN.with(Cell::get) {
        return value;
    }
    static START: OnceLock<Instant> = OnceLock::new();
    let start = START.get_or_init(Instant::now);
    MONOTONIC_BASE + start.elapsed().as_secs_f64()
}

pub(crate) fn wall_seconds() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0.0, |delta| delta.as_secs_f64())
}

/// Freezes `monotonic()` on this thread until the guard drops.
#[cfg(test)]
pub(crate) struct FrozenClock {
    previous: Option<f64>,
}

#[cfg(test)]
pub(crate) fn freeze(start: f64) -> FrozenClock {
    let previous = FROZEN.with(|cell| cell.replace(Some(start)));
    FrozenClock { previous }
}

#[cfg(test)]
impl FrozenClock {
    pub(crate) fn advance(&self, seconds: f64) {
        FROZEN.with(|cell| cell.set(cell.get().map(|now| now + seconds)));
    }
}

#[cfg(test)]
impl Drop for FrozenClock {
    fn drop(&mut self) {
        let previous = self.previous;
        FROZEN.with(|cell| cell.set(previous));
    }
}
