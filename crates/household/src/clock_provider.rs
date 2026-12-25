//! The clock of the device.

use std::time::{SystemTime, UNIX_EPOCH};

use jiff::civil::Date;
use mentalibra_core::{
    household::Timestamp, local_time::LocalTime, time_zone_conversion::TimeZoneConversion,
};

const UTC: &str = "UTC";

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

    /// The current time and day in the time zone of the device.
    pub fn read_local_time() -> LocalTime {
        let time_zone = iana_time_zone::get_timezone().ok();
        choose_local_time(Self::read_clock(), time_zone)
    }
}

/// UTC if the time zone is missing or unknown here.
fn choose_local_time(now: Timestamp, time_zone: Option<String>) -> LocalTime {
    let day_there = |time_zone: String| {
        let today = TimeZoneConversion::to_date(now, &time_zone).ok()?;
        Some((today, time_zone))
    };
    let (today, time_zone) = time_zone
        .and_then(day_there)
        .or_else(|| day_there(UTC.into()))
        // Only for a clock set beyond the year 9999.
        .unwrap_or_else(|| (Date::MAX, UTC.into()));
    LocalTime {
        now,
        today,
        time_zone,
    }
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;

    use super::*;

    /// 2026-12-25 23:30 UTC.
    const LATE: Timestamp = Timestamp {
        unix_millis: 1_798_241_400_000,
    };

    #[test]
    fn today_is_the_day_in_the_time_zone_of_the_device() {
        for (time_zone, today) in [
            ("Europe/Berlin", date(2026, 12, 26)),
            ("America/New_York", date(2026, 12, 25)),
        ] {
            let time_zone = time_zone.to_owned();
            assert_eq!(
                choose_local_time(LATE, Some(time_zone.clone())),
                LocalTime {
                    now: LATE,
                    today,
                    time_zone
                }
            );
        }
    }

    #[test]
    fn utc_counts_without_a_known_time_zone() {
        for time_zone in [None, Some("Nowhere/Else".to_owned())] {
            let local_time = choose_local_time(LATE, time_zone);
            assert_eq!(local_time.today, date(2026, 12, 25));
            assert_eq!(local_time.time_zone, "UTC");
        }
    }

    #[test]
    fn a_clock_beyond_the_calendar_shows_its_last_day() {
        let now = Timestamp {
            unix_millis: i64::MAX,
        };
        assert_eq!(choose_local_time(now, None).today, Date::MAX);
    }

    #[test]
    fn the_local_time_comes_from_the_clock() {
        let before = ClockProvider::read_clock();
        let local_time = ClockProvider::read_local_time();
        assert!(local_time.now >= before);
        assert!(TimeZoneConversion::to_date(local_time.now, &local_time.time_zone).is_ok());
    }

    #[test]
    fn clock_is_in_milliseconds_and_this_century() {
        let start_of_2026 = 1_767_225_600_000;
        let start_of_2100 = 4_102_444_800_000;
        let now = ClockProvider::read_clock().unix_millis;
        assert!((start_of_2026..start_of_2100).contains(&now), "{now}");
    }
}
