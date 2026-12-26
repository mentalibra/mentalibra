//! The hours in which nothing rings.

use jiff::{
    ToSpan,
    civil::{DateTime, Time},
};

use crate::reminder::ReminderPreferences;

/// Moves reminders out of the quiet hours.
#[derive(Debug)]
pub(crate) struct QuietHours;

impl QuietHours {
    /// The first minute belongs to them, the last one does not.
    pub fn contain(preferences: &ReminderPreferences, time: Time) -> bool {
        let (from, until) = (preferences.quiet_from, preferences.quiet_until);
        if from <= until {
            from <= time && time < until
        } else {
            from <= time || time < until
        }
    }

    /// The next time they end after `at`.
    pub fn find_end(preferences: &ReminderPreferences, at: DateTime) -> DateTime {
        let end = at.date().to_datetime(preferences.quiet_until);
        if end > at {
            end
        } else {
            end.saturating_add(1.day())
        }
    }

    /// The last minute before those began that `at` is in.
    pub fn find_last_minute(preferences: &ReminderPreferences, at: DateTime) -> DateTime {
        let start = at.date().to_datetime(preferences.quiet_from);
        let start = if start > at {
            start.saturating_sub(1.day())
        } else {
            start
        };
        start.saturating_sub(1.minute())
    }
}

#[cfg(test)]
mod tests {
    use jiff::civil::{date, time};

    use super::*;
    use crate::reminder::USUAL_PREFERENCES;

    fn quiet(from: i8, until: i8) -> ReminderPreferences {
        ReminderPreferences {
            quiet_from: time(from, 0, 0, 0),
            quiet_until: time(until, 0, 0, 0),
            ..USUAL_PREFERENCES
        }
    }

    fn at(day: i8, hour: i8, minute: i8) -> DateTime {
        date(2027, 1, day).at(hour, minute, 0, 0)
    }

    #[test]
    fn the_first_minute_is_quiet_and_the_last_is_not() {
        for (from, until, hour, minute, is_quiet) in [
            (21, 7, 20, 59, false),
            (21, 7, 21, 0, true),
            (21, 7, 0, 0, true),
            (21, 7, 6, 59, true),
            (21, 7, 7, 0, false),
            (12, 14, 11, 59, false),
            (12, 14, 12, 0, true),
            (12, 14, 13, 59, true),
            (12, 14, 14, 0, false),
            (9, 9, 9, 0, false),
            (9, 9, 0, 0, false),
        ] {
            let time = time(hour, minute, 0, 0);
            assert_eq!(QuietHours::contain(&quiet(from, until), time), is_quiet);
        }
    }

    #[test]
    fn they_end_and_begin_on_either_side_of_midnight() {
        let night = quiet(21, 7);
        for (inside, last_minute, end) in [
            (at(5, 21, 0), at(5, 20, 59), at(6, 7, 0)),
            (at(5, 22, 0), at(5, 20, 59), at(6, 7, 0)),
            (at(6, 5, 0), at(5, 20, 59), at(6, 7, 0)),
        ] {
            assert_eq!(QuietHours::find_last_minute(&night, inside), last_minute);
            assert_eq!(QuietHours::find_end(&night, inside), end);
        }
    }

    #[test]
    fn quiet_hours_at_noon_end_on_the_same_day() {
        let noon = quiet(12, 14);
        assert_eq!(QuietHours::find_end(&noon, at(5, 13, 0)), at(5, 14, 0));
        assert_eq!(QuietHours::find_end(&noon, at(5, 14, 0)), at(6, 14, 0));
        let last_minute = QuietHours::find_last_minute(&noon, at(5, 13, 0));
        assert_eq!(last_minute, at(5, 11, 59));
    }
}
