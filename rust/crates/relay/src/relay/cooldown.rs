//! Provider-neutral bounded cooldown for repeated upstream failures.

use openai_responses_proxy_rust_runtime::errors;
use std::collections::HashMap;
use std::sync::Mutex;

use serde_json::{Value, json};

use super::clock;
use super::encoded;

const RATE_LIMIT_FALLBACK_SECONDS: i64 = 5;
const RATE_LIMIT_MAX_SECONDS: i64 = 300;

#[derive(Debug, Default)]
pub(crate) struct CooldownState {
    failures: Mutex<HashMap<String, f64>>,
}

impl CooldownState {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    fn failures(&self) -> std::sync::MutexGuard<'_, HashMap<String, f64>> {
        match self.failures.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        }
    }

    pub(crate) fn remember_failure(
        &self,
        key: &str,
        capacity: usize,
        cooldown_seconds: i64,
        moment: f64,
    ) {
        let mut map = self.failures();
        purge_expired_locked(&mut map, moment);
        let previous = map.get(key).copied().unwrap_or(moment);
        map.insert(
            key.to_string(),
            previous.max(moment + cooldown_seconds as f64),
        );
        let limit = capacity.max(1);
        if map.len() > limit {
            let mut ordered: Vec<(String, f64)> =
                map.iter().map(|(k, v)| (k.clone(), *v)).collect();
            ordered.sort_by(|a, b| a.1.total_cmp(&b.1));
            let remove = ordered.len() - limit;
            for (oldest, _) in ordered.into_iter().take(remove) {
                map.remove(&oldest);
            }
        }
    }

    /// Remaining cooldown seconds as a JSON number, or `0` when absent or expired.
    pub(crate) fn remaining(&self, key: &str, moment: f64) -> Value {
        let mut map = self.failures();
        purge_expired_locked(&mut map, moment);
        match map.get(key).copied() {
            Some(expires_at) if expires_at - moment > 0.0 => json!(expires_at - moment),
            _ => json!(0),
        }
    }
}

fn purge_expired_locked(map: &mut HashMap<String, f64>, now: f64) {
    map.retain(|_, expires_at| *expires_at > now);
}

pub(crate) fn remember_failure(
    key: &str,
    capacity: usize,
    cooldown_seconds: i64,
    now: Option<f64>,
) {
    let moment = now.unwrap_or_else(clock::monotonic);
    super::context::current()
        .cooldown
        .remember_failure(key, capacity, cooldown_seconds, moment);
}

pub(crate) fn remaining(key: &str, now: Option<f64>) -> Value {
    let moment = now.unwrap_or_else(clock::monotonic);
    super::context::current().cooldown.remaining(key, moment)
}

pub(crate) fn retry_after_seconds(headers: &Value, now: Option<&Value>) -> errors::Result<i64> {
    let raw_value = encoded::dict_get_opt(headers, "Retry-After")?
        .unwrap_or_else(|| Value::String(String::new()));
    let raw =
        encoded::str_text(&raw_value).ok_or_else(|| encoded::attr_error(&raw_value, "strip"))?;
    let raw = encoded::strip_space(&raw);
    let seconds = if raw.is_ascii() && raw.chars().all(|c| c.is_ascii_digit()) && !raw.is_empty() {
        let significant = raw.trim_start_matches('0');
        if significant.len() > RATE_LIMIT_MAX_SECONDS.to_string().len() {
            RATE_LIMIT_MAX_SECONDS
        } else {
            significant.parse::<i64>().unwrap_or(0)
        }
    } else {
        match parse_retry_date(&raw) {
            Some(target) => {
                let current = match now {
                    None => Some(clock::wall_seconds()),
                    Some(Value::Null) => Some(clock::wall_seconds()),
                    Some(_) => None,
                };
                match current {
                    Some(current) => {
                        let seconds = ((target - current) + 0.999).trunc();
                        if seconds.is_finite() && seconds.abs() < 1e18 {
                            seconds as i64
                        } else {
                            0
                        }
                    }
                    None => 0,
                }
            }
            None => 0,
        }
    };
    if seconds <= 0 {
        return Ok(RATE_LIMIT_FALLBACK_SECONDS);
    }
    Ok(seconds.min(RATE_LIMIT_MAX_SECONDS))
}

fn parse_retry_date(raw: &str) -> Option<f64> {
    // RFC 2822 / HTTP-date: an optional day name, day, month, year, time and optional zone.
    let text = raw.trim();
    if text.is_empty() {
        return None;
    }
    let tokens: Vec<&str> = text.split_whitespace().collect();
    let mut index = 0;
    if let Some(first) = tokens.first()
        && first.ends_with(',')
        && !first[..first.len() - 1].is_empty()
    {
        index = 1;
    }
    let rest: Vec<&str> = tokens[index..].to_vec();
    let (day, month, year, time, zone) = match rest.as_slice() {
        [day, month, year, time] => (*day, *month, *year, *time, None),
        [day, month, year, time, zone] => (*day, *month, *year, *time, Some(*zone)),
        _ => return None,
    };
    let day: i64 = day.parse().ok()?;
    let month = month_number(month)?;
    let year: i64 = year.parse().ok()?;
    let parts: Vec<&str> = time.split(':').collect();
    if parts.len() < 2 || parts.len() > 3 {
        return None;
    }
    let hour: i64 = parts[0].parse().ok()?;
    let minute: i64 = parts[1].parse().ok()?;
    let second: i64 = if parts.len() == 3 {
        parts[2].parse().ok()?
    } else {
        0
    };
    if !(1..=31).contains(&day)
        || !(0..=23).contains(&hour)
        || !(0..=59).contains(&minute)
        || !(0..=60).contains(&second)
    {
        return None;
    }
    let offset = zone_offset(zone)?;
    let days = days_from_civil(year, month, day);
    let seconds = days * 86_400 + hour * 3600 + minute * 60 + second - offset;
    Some(seconds as f64)
}

fn month_number(month: &str) -> Option<i64> {
    let lower = month.to_ascii_lowercase();
    let months = [
        "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
    ];
    months
        .iter()
        .position(|m| *m == lower)
        .map(|i| i as i64 + 1)
}

fn zone_offset(zone: Option<&str>) -> Option<i64> {
    let Some(zone) = zone else {
        return Some(0);
    };
    match zone.to_ascii_uppercase().as_str() {
        "GMT" | "UTC" | "UT" | "Z" => Some(0),
        "EST" => Some(-5 * 3600),
        "EDT" => Some(-4 * 3600),
        "CST" => Some(-6 * 3600),
        "CDT" => Some(-5 * 3600),
        "MST" => Some(-7 * 3600),
        "MDT" => Some(-6 * 3600),
        "PST" => Some(-8 * 3600),
        "PDT" => Some(-7 * 3600),
        _ => {
            let bytes = zone.as_bytes();
            if bytes.len() == 5 && (bytes[0] == b'+' || bytes[0] == b'-') {
                let hours: i64 = zone[1..3].parse().ok()?;
                let minutes: i64 = zone[3..5].parse().ok()?;
                let sign = if bytes[0] == b'+' { 1 } else { -1 };
                Some(sign * (hours * 3600 + minutes * 60))
            } else {
                None
            }
        }
    }
}

/// Days since 1970-01-01 for a proleptic Gregorian date (Howard Hinnant's algorithm).
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = if year >= 0 { year } else { year - 399 } / 400;
    let yoe = year - era * 400;
    let doy = (153 * (month + if month > 2 { -3 } else { 9 }) + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

pub(crate) fn rate_limit_key(origin: &str) -> String {
    format!("rate-limit:{origin}")
}

pub(crate) fn unavailable_key(origin: &str) -> String {
    format!("unavailable:{origin}")
}
