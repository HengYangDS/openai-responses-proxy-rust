//! Typed configuration units.

use std::fmt;

use super::MAX_TCP_PORT;
use crate::errors;

/// A validated TCP listener port.
#[derive(Clone, Copy, Debug, PartialEq, PartialOrd)]
pub struct Port(i64);

impl Port {
    /// Validate a port number in `1..=MAX_TCP_PORT`.
    pub fn new(value: i64) -> errors::Result<Self> {
        if (1..=MAX_TCP_PORT).contains(&value) {
            Ok(Self(value))
        } else {
            Err(errors::plain(format!(
                "port must be an integer in 1..{MAX_TCP_PORT}"
            )))
        }
    }

    /// The numeric port.
    #[must_use]
    pub fn get(self) -> i64 {
        self.0
    }
}

impl fmt::Display for Port {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}", self.0)
    }
}

/// A finite non-negative number of seconds.
#[derive(Clone, Copy, Debug, PartialEq, PartialOrd)]
pub struct Seconds(f64);

impl Seconds {
    /// Validate a finite non-negative number of seconds.
    pub fn new(value: f64) -> errors::Result<Self> {
        if value.is_finite() && value >= 0.0 {
            Ok(Self(value))
        } else {
            Err(errors::plain(
                "seconds must be a finite non-negative number",
            ))
        }
    }

    /// The numeric seconds.
    #[must_use]
    pub fn get(self) -> f64 {
        self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn port_accepts_real_tcp_ports_and_refuses_the_rest() {
        assert_eq!(Port::new(1).unwrap().get(), 1);
        assert_eq!(Port::new(MAX_TCP_PORT).unwrap().get(), MAX_TCP_PORT);
        assert_eq!(Port::new(8793).unwrap().to_string(), "8793");
        for value in [i64::MIN, -1, 0, MAX_TCP_PORT + 1, i64::MAX] {
            assert!(Port::new(value).is_err(), "{value} should be refused");
        }
    }

    #[test]
    fn seconds_accepts_finite_non_negative_values_and_refuses_the_rest() {
        assert_eq!(Seconds::new(0.0).unwrap().get(), 0.0);
        assert_eq!(Seconds::new(30.5).unwrap().get(), 30.5);
        for value in [-0.001, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert!(Seconds::new(value).is_err(), "{value} should be refused");
        }
    }
}
