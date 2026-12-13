//! The clock of the device.

use std::time::{SystemTime, UNIX_EPOCH};

use mentalibra_core::household::Timestamp;

/// Reads the clock.
#[derive(Debug)]
pub struct ClockProvider;

impl ClockProvider {
    /// The current time. A clock set before 1970 counts as 1970.
    pub fn read_clock() -> Timestamp {
        let since_1970 = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default();
        Timestamp {
            unix_millis: i64::try_from(since_1970.as_millis()).unwrap_or(i64::MAX),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clock_is_in_milliseconds_and_this_century() {
        let start_of_2026 = 1_767_225_600_000;
        let start_of_2100 = 4_102_444_800_000;
        let now = ClockProvider::read_clock().unix_millis;
        assert!((start_of_2026..start_of_2100).contains(&now), "{now}");
    }
}
