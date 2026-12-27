//! Between the wall clock of a place and points in time.

use jiff::{
    civil::{Date, DateTime},
    tz::{TimeZone, TimeZoneDatabase},
};

use crate::{
    household::Timestamp,
    local_time::LocalTime,
    task::{DueTime, TimeZoneProblem},
    task_occurrence::LocalDue,
};

const NANOS_PER_MILLI: i128 = 1_000_000;

/// Converts with the time zone table built into the app, so that nothing is
/// read from the system.
#[derive(Debug)]
pub struct TimeZoneConversion;

impl TimeZoneConversion {
    /// When the clock shows this time on that day. A time skipped by a clock
    /// change moves on by the gap, of a repeated one the first counts.
    pub fn to_timestamp(date: Date, due: &DueTime) -> Result<Timestamp, TimeZoneProblem> {
        let at = find_time_zone(&due.time_zone)?
            .to_ambiguous_timestamp(date.to_datetime(due.time))
            .compatible()
            .map_err(|_| TimeZoneProblem::OutOfRange)?;
        let unix_millis = at.as_nanosecond().div_euclid(NANOS_PER_MILLI);
        i64::try_from(unix_millis)
            .map(|unix_millis| Timestamp { unix_millis })
            .map_err(|_| TimeZoneProblem::OutOfRange)
    }

    /// The day and time in `time_zone` when it is that time there.
    pub fn to_local(
        date: Date,
        due: &DueTime,
        time_zone: &str,
    ) -> Result<LocalDue, TimeZoneProblem> {
        let local = Self::to_datetime(Self::to_timestamp(date, due)?, time_zone)?;
        Ok(LocalDue {
            date: local.date(),
            time: Some(local.time()),
        })
    }

    /// What calendar and clock show there at this point in time.
    pub fn to_datetime(at: Timestamp, time_zone: &str) -> Result<DateTime, TimeZoneProblem> {
        Ok(find_time_zone(time_zone)?.to_datetime(to_jiff_timestamp(at)?))
    }

    /// What calendar and clock of this device show. Midnight if its time zone
    /// is unknown.
    pub fn read_clock_face(local_time: &LocalTime) -> DateTime {
        Self::to_datetime(local_time.now, &local_time.time_zone)
            .unwrap_or_else(|_| local_time.today.to_datetime(jiff::civil::Time::MIN))
    }

    /// Which day it is there at this point in time.
    pub fn to_date(at: Timestamp, time_zone: &str) -> Result<Date, TimeZoneProblem> {
        Ok(Self::to_datetime(at, time_zone)?.date())
    }
}

fn to_jiff_timestamp(at: Timestamp) -> Result<jiff::Timestamp, TimeZoneProblem> {
    jiff::Timestamp::from_millisecond(at.unix_millis).map_err(|_| TimeZoneProblem::OutOfRange)
}

fn find_time_zone(name: &str) -> Result<TimeZone, TimeZoneProblem> {
    TimeZoneDatabase::bundled()
        .get(name)
        .ok()
        // The library accepts the placeholder "Etc/Unknown" and treats it like UTC.
        .filter(|time_zone| !time_zone.is_unknown())
        .ok_or(TimeZoneProblem::UnknownTimeZone)
}

#[cfg(test)]
mod tests {
    use std::num::NonZeroU16;

    use jiff::civil::{Time, date, time};

    use super::*;
    use crate::{
        recurrence_schedule::RecurrenceSchedule,
        task::{Recurrence, Rhythm},
    };

    const BERLIN: &str = "Europe/Berlin";

    fn at(time: Time, time_zone: &str) -> DueTime {
        let time_zone = time_zone.into();
        DueTime { time, time_zone }
    }

    /// The point in time written in UTC.
    fn utc(text: &str) -> Timestamp {
        let unix_millis = text.parse::<jiff::Timestamp>().unwrap().as_millisecond();
        Timestamp { unix_millis }
    }

    #[test]
    fn an_unknown_time_zone_is_a_problem() {
        let unknown = TimeZoneProblem::UnknownTimeZone;
        for name in ["", "Europe/Entenhausen", "CEST-1", "Etc/Unknown"] {
            assert_eq!(
                TimeZoneConversion::to_timestamp(date(2026, 12, 22), &at(time(9, 0, 0, 0), name)),
                Err(unknown)
            );
            assert_eq!(
                TimeZoneConversion::to_date(utc("2026-12-22T09:00Z"), name),
                Err(unknown)
            );
        }
    }

    #[test]
    fn points_in_time_outside_the_calendar_are_a_problem() {
        for unix_millis in [i64::MAX, i64::MIN] {
            assert_eq!(
                TimeZoneConversion::to_date(Timestamp { unix_millis }, BERLIN),
                Err(TimeZoneProblem::OutOfRange)
            );
        }
        assert_eq!(
            TimeZoneConversion::to_timestamp(Date::MAX, &at(Time::MAX, "America/Los_Angeles")),
            Err(TimeZoneProblem::OutOfRange)
        );
    }

    #[test]
    fn the_last_hours_of_the_calendar_have_no_point_in_time() {
        // The day exists, but points in time end a little earlier.
        let late = at(time(23, 59, 0, 0), "UTC");
        assert_eq!(
            TimeZoneConversion::to_timestamp(Date::MAX, &late),
            Err(TimeZoneProblem::OutOfRange)
        );
        // The last whole second, and the one after it.
        let last_day = date(9999, 12, 30);
        assert_eq!(
            TimeZoneConversion::to_timestamp(last_day, &at(time(22, 0, 0, 0), "UTC")),
            Ok(utc("9999-12-30T22:00Z"))
        );
        assert_eq!(
            TimeZoneConversion::to_timestamp(last_day, &at(time(22, 0, 1, 0), "UTC")),
            Err(TimeZoneProblem::OutOfRange)
        );
    }

    #[test]
    fn summer_and_winter_time() {
        let nine = at(time(9, 0, 0, 0), BERLIN);
        assert_eq!(
            TimeZoneConversion::to_timestamp(date(2026, 12, 22), &nine),
            Ok(utc("2026-12-22T08:00Z"))
        );
        assert_eq!(
            TimeZoneConversion::to_timestamp(date(2026, 7, 22), &nine),
            Ok(utc("2026-07-22T07:00Z"))
        );
    }

    #[test]
    fn the_same_clock_time_differs_between_places() {
        assert_eq!(
            TimeZoneConversion::to_timestamp(
                date(2026, 12, 22),
                &at(time(9, 0, 0, 0), "America/Los_Angeles")
            ),
            Ok(utc("2026-12-22T17:00Z"))
        );
    }

    #[test]
    fn a_skipped_time_moves_on_by_the_gap() {
        assert_eq!(
            TimeZoneConversion::to_timestamp(date(2027, 3, 28), &at(time(2, 30, 0, 0), BERLIN)),
            // 03:30 in Berlin.
            Ok(utc("2027-03-28T01:30Z"))
        );
    }

    #[test]
    fn of_a_repeated_time_the_first_counts() {
        assert_eq!(
            TimeZoneConversion::to_timestamp(date(2026, 10, 25), &at(time(2, 30, 0, 0), BERLIN)),
            Ok(utc("2026-10-25T00:30Z"))
        );
    }

    #[test]
    fn fractions_fall_to_the_millisecond_before() {
        let late = at(time(23, 59, 59, 999_500_000), "UTC");
        assert_eq!(
            TimeZoneConversion::to_timestamp(date(2026, 12, 22), &late),
            Ok(utc("2026-12-22T23:59:59.999Z"))
        );
        assert_eq!(
            TimeZoneConversion::to_timestamp(date(1969, 12, 31), &late),
            Ok(Timestamp { unix_millis: -1 })
        );
    }

    #[test]
    fn the_day_changes_at_midnight_of_the_place() {
        let day = |text| TimeZoneConversion::to_date(utc(text), BERLIN);
        assert_eq!(day("2026-12-22T22:59:59.999Z"), Ok(date(2026, 12, 22)));
        assert_eq!(day("2026-12-22T23:00Z"), Ok(date(2026, 12, 23)));
    }

    fn daily(start: Date) -> Recurrence {
        Recurrence {
            start,
            every: NonZeroU16::MIN,
            rhythm: Rhythm::Days,
        }
    }

    #[test]
    fn a_journey_skips_no_occurrence() {
        // Due at nine in Los Angeles, done in Berlin where it is tomorrow.
        let due = date(2026, 12, 22);
        let done = utc("2026-12-23T05:00Z");
        let on = TimeZoneConversion::to_date(done, "America/Los_Angeles").unwrap();
        assert_eq!(
            RecurrenceSchedule::find_next(&daily(due), due, on),
            Ok(date(2026, 12, 23))
        );
    }

    #[test]
    fn the_clock_face_follows_the_place() {
        let mut local_time = LocalTime {
            now: utc("2026-12-22T23:30Z"),
            today: date(2026, 12, 23),
            time_zone: "Europe/Berlin".into(),
        };
        let shown = TimeZoneConversion::read_clock_face(&local_time);
        assert_eq!(shown, date(2026, 12, 23).at(0, 30, 0, 0));
        local_time.time_zone = "Nowhere/Land".into();
        let shown = TimeZoneConversion::read_clock_face(&local_time);
        assert_eq!(shown, date(2026, 12, 23).at(0, 0, 0, 0));
    }

    #[test]
    fn a_day_that_never_was_keeps_its_due_date() {
        // Samoa left out 2011-12-30 to change sides of the date line.
        let due = date(2011, 12, 30);
        let nine = at(time(9, 0, 0, 0), "Pacific/Apia");
        let reminder = TimeZoneConversion::to_timestamp(due, &nine).unwrap();
        assert_eq!(reminder, utc("2011-12-30T19:00Z"));
        let on = TimeZoneConversion::to_date(reminder, "Pacific/Apia").unwrap();
        assert_eq!(on, date(2011, 12, 31));
        assert_eq!(
            RecurrenceSchedule::find_next(&daily(due), due, on),
            Ok(date(2012, 1, 1))
        );
    }
}
