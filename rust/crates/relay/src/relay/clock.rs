//! Process clocks: monotonic seconds for deadlines and wall-clock seconds for record times.

use std::sync::OnceLock;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

/// The monotonic base offsets `Instant` so absolute deadline values stay comparable across
/// the process lifetime.
pub(crate) const MONOTONIC_BASE: f64 = 80_000.0;

pub(crate) fn monotonic() -> f64 {
    static START: OnceLock<Instant> = OnceLock::new();
    let start = START.get_or_init(Instant::now);
    MONOTONIC_BASE + start.elapsed().as_secs_f64()
}

pub(crate) fn wall_seconds() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0.0, |delta| delta.as_secs_f64())
}
