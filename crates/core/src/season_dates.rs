//! Days that come before a season.

use jiff::{ToSpan, civil::Date};

use crate::{
    local_time::LocalTime,
    season::{Season, SeasonChoice},
};

/// Suggests a day. What is stored is only that day, so whoever lives where
/// winter begins in June changes it once.
#[derive(Debug)]
pub struct SeasonDates;

impl SeasonDates {
    /// The next day that is so many months before the season begins. Today
    /// counts.
    pub fn suggest(choice: SeasonChoice, local_time: &LocalTime) -> Date {
        let begins_in: i8 = match choice.season {
            Season::Spring => 3,
            Season::Summer => 6,
            Season::Autumn => 9,
            Season::Winter => 12,
        };
        let today = local_time.today;
        // More than a year before is the same day of another year.
        let before = (choice.months_before % 12).cast_signed();
        let month = (begins_in - before - 1).rem_euclid(12) + 1;
        let this_year = Date::constant(today.year(), month, 1);
        if this_year >= today {
            return this_year;
        }
        this_year.checked_add(1.year()).unwrap_or(this_year)
    }
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;

    use super::*;
    use crate::household::Timestamp;

    const SEASONS: [(Season, i8); 4] = [
        (Season::Spring, 3),
        (Season::Summer, 6),
        (Season::Autumn, 9),
        (Season::Winter, 12),
    ];

    fn suggest(season: Season, months_before: u8, today: Date) -> Date {
        let choice = SeasonChoice {
            season,
            months_before,
        };
        let local_time = LocalTime {
            now: Timestamp { unix_millis: 0 },
            today,
            time_zone: "UTC".to_owned(),
        };
        SeasonDates::suggest(choice, &local_time)
    }

    #[test]
    fn two_months_before_winter_is_in_october() {
        let winter = |today| suggest(Season::Winter, 2, today);
        assert_eq!(winter(date(2026, 9, 30)), date(2026, 10, 1));
        assert_eq!(winter(date(2026, 10, 1)), date(2026, 10, 1));
        assert_eq!(winter(date(2026, 10, 2)), date(2027, 10, 1));
    }

    #[test]
    fn it_reaches_across_the_turn_of_the_year() {
        assert_eq!(
            suggest(Season::Spring, 3, date(2026, 12, 2)),
            date(2027, 12, 1)
        );
        assert_eq!(
            suggest(Season::Spring, 11, date(2027, 1, 1)),
            date(2027, 4, 1)
        );
    }

    #[test]
    fn it_is_always_the_next_such_day() {
        let days = date(2027, 6, 1).series(1.day()).take(366);
        for today in days {
            for (season, begins_in) in SEASONS {
                for before in 0..12 {
                    let day = suggest(season, before, today);
                    let begins = day.checked_add(i64::from(before).months()).unwrap();
                    assert_eq!((begins.month(), begins.day()), (begins_in, 1));
                    assert!(day >= today && day < today.checked_add(1.year()).unwrap());
                }
            }
        }
    }

    #[test]
    fn odd_values_are_harmless() {
        assert_eq!(
            suggest(Season::Winter, u8::MAX, date(2027, 1, 1)),
            date(2027, 9, 1)
        );
        assert_eq!(suggest(Season::Spring, 0, Date::MAX), date(9999, 3, 1));
    }
}
