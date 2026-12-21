//! Process clocks: monotonic seconds for deadlines and wall-clock seconds for record times.

use std::sync::OnceLock;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

/// The recorded deadlines were taken from a live process's monotonic clock; this base keeps
/// those absolute deadline values comparable while staying consistent with `Instant`.
pub const MONOTONIC_BASE: f64 = 80_000.0;

pub fn monotonic() -> f64 {
    static START: OnceLock<Instant> = OnceLock::new();
    let start = START.get_or_init(Instant::now);
    MONOTONIC_BASE + start.elapsed().as_secs_f64()
}

pub fn wall_seconds() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0.0, |delta| delta.as_secs_f64())
}
