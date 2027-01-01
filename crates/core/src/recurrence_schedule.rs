//! The dates of a recurring task.

use std::iter;

use jiff::{
    Span,
    civil::{Date, Weekday},
};

use crate::event::DateRange;
use crate::task::{Completion, CurrentDue, Recurrence, RecurrenceProblem, Rhythm, TaskDue};

const DAYS_PER_WEEK: i64 = 7;
const MONTHS_PER_YEAR: i64 = 12;

/// The dates on which a recurring task is due. They are calculated, never
/// searched day by day: a start long ago costs nothing.
#[derive(Debug)]
pub struct RecurrenceSchedule;

impl RecurrenceSchedule {
    /// The first date of the rhythm, on or after its start.
    pub fn find_first(recurrence: &Recurrence) -> Result<Date, RecurrenceProblem> {
        check_weekdays(&recurrence.rhythm)?;
        find_date_from(recurrence, recurrence.start)
    }

    /// The first date after both the due date and the day it was done.
    /// Occurrences missed in between are left out.
    pub fn find_next(
        recurrence: &Recurrence,
        due_date: Date,
        completed_on: Date,
    ) -> Result<Date, RecurrenceProblem> {
        check_weekdays(&recurrence.rhythm)?;
        let earliest = choose_earliest_date(recurrence, due_date, completed_on)?;
        find_date_from(recurrence, earliest)
    }

    /// Every date of the rhythm on these days, in order. None without a
    /// weekday or after the calendar ends.
    pub fn list_between(recurrence: &Recurrence, days: DateRange) -> Vec<Date> {
        let find = |earliest| {
            let date = find_date_from(recurrence, earliest).ok()?;
            (date <= days.last_day).then_some(date)
        };
        let first = find(days.first_day.max(recurrence.start));
        iter::successors(first, |date| find(add_days(*date, 1)?)).collect()
    }

    /// The occurrence that comes after the last one that was done. The
    /// completions are in order. Missing ones before the last do not come
    /// back: whoever got further counts.
    pub fn find_current(due: &TaskDue, completions: &[Completion]) -> CurrentDue {
        let before = completions.partition_point(|completion| completion.number < due.number);
        let completions = &completions[before..];
        let last_day = completions.iter().map(|completion| completion.on).max();
        let Some((last, last_day)) = completions.last().zip(last_day) else {
            return CurrentDue {
                number: due.number,
                date: due.date,
                is_done: false,
            };
        };
        find_following(due, last, last_day).unwrap_or(CurrentDue {
            number: last.number,
            date: last.due.unwrap_or(due.date),
            is_done: true,
        })
    }
}

/// After every day somebody did the task, also if that was an earlier
/// occurrence, and after the day it was moved to meanwhile.
///
/// `None` if the task does not come back or the calendar ends.
fn find_following(due: &TaskDue, last: &Completion, last_day: Date) -> Option<CurrentDue> {
    let due_date = last.due.unwrap_or(last.on);
    let due_date = due_date.max(due.date).max(due.rhythm_date);
    let recurrence = due.recurrence.as_ref()?;
    let lead_days = i64::from(due.lead_days);
    let [due_date, last_day] = [due_date, last_day].map(|date| add_days(date, lead_days));
    let date = RecurrenceSchedule::find_next(recurrence, due_date?, last_day?).ok()?;
    Some(CurrentDue {
        number: last.number.checked_add(1)?,
        date: add_days(date, -lead_days)?,
        is_done: false,
    })
}

/// Checked first, so that the same mistake is always reported the same way.
fn check_weekdays(rhythm: &Rhythm) -> Result<(), RecurrenceProblem> {
    match rhythm {
        Rhythm::Weeks { weekdays } if weekdays.is_empty() => Err(RecurrenceProblem::NoWeekday),
        _ => Ok(()),
    }
}

/// The first day that may be the next date.
fn choose_earliest_date(
    recurrence: &Recurrence,
    due_date: Date,
    completed_on: Date,
) -> Result<Date, RecurrenceProblem> {
    let day_after = add_days(due_date.max(completed_on), 1);
    let day_after = day_after.ok_or(RecurrenceProblem::EndOfCalendar)?;
    Ok(day_after.max(recurrence.start))
}

/// The first date of the rhythm on or after `earliest`, which is never before
/// the start.
fn find_date_from(recurrence: &Recurrence, earliest: Date) -> Result<Date, RecurrenceProblem> {
    let start = recurrence.start;
    let every = i64::from(recurrence.every.get());
    let date = match &recurrence.rhythm {
        Rhythm::Days => find_day(start, every, earliest),
        Rhythm::Weeks { weekdays } => find_weekday(start, every, weekdays, earliest),
        Rhythm::Months => find_month(start, every, earliest),
        Rhythm::Years => find_month(start, every * MONTHS_PER_YEAR, earliest),
    };
    date.ok_or(RecurrenceProblem::EndOfCalendar)
}

fn find_day(start: Date, every: i64, earliest: Date) -> Option<Date> {
    let passed = days_between(start, earliest);
    add_days(start, every * round_up(passed, every))
}

/// Week zero is the one the start is in, from Monday to Sunday. The date is
/// in the round of `earliest` or in the one after it.
fn find_weekday(start: Date, every: i64, weekdays: &[Weekday], earliest: Date) -> Option<Date> {
    let start_day = i64::from(start.weekday().to_monday_zero_offset());
    let week = (start_day + days_between(start, earliest)) / DAYS_PER_WEEK;
    let round = week / every;
    [round, round + 1]
        .into_iter()
        .flat_map(|round| {
            weekdays.iter().filter_map(move |weekday| {
                let day = i64::from(weekday.to_monday_zero_offset());
                add_days(start, round * every * DAYS_PER_WEEK + day - start_day)
            })
        })
        .filter(|&date| date >= earliest)
        .min()
}

/// The date is in the round of `earliest` or, if its day has passed there, in
/// the one after it.
fn find_month(start: Date, every: i64, earliest: Date) -> Option<Date> {
    let round = (month_number(earliest) - month_number(start)) / every;
    [round, round + 1]
        .into_iter()
        .filter_map(|round| add_months(start, round * every))
        .find(|&date| date >= earliest)
}

fn round_up(count: i64, every: i64) -> i64 {
    (count + every - 1) / every
}

fn days_between(from: Date, to: Date) -> i64 {
    i64::from((to - from).get_days())
}

fn add_days(date: Date, days: i64) -> Option<Date> {
    date.checked_add(Span::new().try_days(days).ok()?).ok()
}

/// Months counted through all years. Only the distance between two matters.
fn month_number(date: Date) -> i64 {
    i64::from(date.year()) * MONTHS_PER_YEAR + i64::from(date.month())
}

/// The same day so many months later, or the last one of a shorter month.
fn add_months(date: Date, months: i64) -> Option<Date> {
    date.checked_add(Span::new().try_months(months).ok()?).ok()
}

#[cfg(test)]
mod tests {
    use std::num::NonZeroU16;

    use jiff::civil::{Weekday, date};

    use super::*;
    use crate::task::Rhythm;

    fn every(count: u16, rhythm: Rhythm, start: Date) -> Recurrence {
        Recurrence {
            start,
            every: NonZeroU16::new(count).unwrap(),
            rhythm,
        }
    }

    fn weeks(count: u16, weekdays: &[Weekday], start: Date) -> Recurrence {
        let weekdays = weekdays.to_vec();
        every(count, Rhythm::Weeks { weekdays }, start)
    }

    /// The next date if the task was done on the day it was due.
    fn after(recurrence: &Recurrence, due: Date) -> Date {
        RecurrenceSchedule::find_next(recurrence, due, due).unwrap()
    }

    /// The first dates, each one done on time.
    fn dates<const N: usize>(recurrence: &Recurrence) -> [Date; N] {
        let mut next = RecurrenceSchedule::find_first(recurrence).unwrap();
        std::array::from_fn(|index| {
            if index > 0 {
                next = after(recurrence, next);
            }
            next
        })
    }

    // Limits and invalid data

    #[test]
    fn a_weekly_rhythm_needs_a_weekday() {
        let none = weeks(1, &[], date(2026, 12, 22));
        let problem = Err(RecurrenceProblem::NoWeekday);
        assert_eq!(RecurrenceSchedule::find_first(&none), problem);
        let day = date(2026, 12, 22);
        assert_eq!(RecurrenceSchedule::find_next(&none, day, day), problem);
        // Even where the calendar ends as well.
        let last = Date::MAX;
        assert_eq!(RecurrenceSchedule::find_next(&none, last, last), problem);
    }

    #[test]
    fn the_calendar_ends() {
        let end = Err(RecurrenceProblem::EndOfCalendar);
        for recurrence in [
            every(1, Rhythm::Days, Date::MAX),
            weeks(1, &[Weekday::Friday], date(9999, 12, 31)),
            every(1, Rhythm::Months, Date::MAX),
            every(1, Rhythm::Years, date(9999, 3, 1)),
        ] {
            let last = RecurrenceSchedule::find_first(&recurrence).unwrap();
            assert_eq!(
                RecurrenceSchedule::find_next(&recurrence, last, last),
                end,
                "{recurrence:?}"
            );
        }
        // Friday is the last day, so there is no Saturday any more.
        let saturday = weeks(1, &[Weekday::Saturday], Date::MAX);
        assert_eq!(RecurrenceSchedule::find_first(&saturday), end);
    }

    #[test]
    fn the_first_day_of_the_calendar_is_a_valid_start() {
        for rhythm in [
            Rhythm::Days,
            Rhythm::Weeks {
                weekdays: vec![Date::MIN.weekday()],
            },
            Rhythm::Months,
            Rhythm::Years,
        ] {
            let recurrence = every(1, rhythm, Date::MIN);
            assert_eq!(RecurrenceSchedule::find_first(&recurrence), Ok(Date::MIN));
        }
    }

    #[test]
    fn the_largest_interval_works_in_every_rhythm() {
        let start = date(2026, 12, 22);
        let days = every(u16::MAX, Rhythm::Days, start);
        assert_eq!(after(&days, start), date(2206, 5, 28));
        let end = Err(RecurrenceProblem::EndOfCalendar);
        let months = every(u16::MAX, Rhythm::Months, start);
        assert_eq!(after(&months, start), date(7488, 3, 22));
        let years = every(u16::MAX, Rhythm::Years, start);
        assert_eq!(RecurrenceSchedule::find_next(&years, start, start), end);
        let tuesdays = weeks(u16::MAX, &[Weekday::Tuesday], start);
        assert_eq!(after(&tuesdays, start), date(3282, 12, 22));
    }

    #[test]
    fn a_start_long_ago_keeps_the_rhythm() {
        let daily = every(7, Rhythm::Days, date(1, 1, 1));
        // 0001-01-01 is a Monday.
        assert_eq!(after(&daily, date(2026, 12, 22)), date(2026, 12, 28));
    }

    #[test]
    fn nothing_is_due_before_the_start() {
        let monthly = every(1, Rhythm::Months, date(2027, 3, 15));
        assert_eq!(after(&monthly, date(2026, 12, 22)), date(2027, 3, 15));
        let weekly = weeks(1, &[Weekday::Monday], date(2027, 3, 17));
        assert_eq!(after(&weekly, date(2026, 12, 22)), date(2027, 3, 22));
    }

    // Month ends

    #[test]
    fn the_31st_becomes_the_last_day_of_shorter_months() {
        let monthly = every(1, Rhythm::Months, date(2027, 1, 31));
        assert_eq!(
            dates(&monthly),
            [
                date(2027, 1, 31),
                date(2027, 2, 28),
                date(2027, 3, 31),
                date(2027, 4, 30),
                date(2027, 5, 31),
            ]
        );
        assert_eq!(after(&monthly, date(2028, 1, 31)), date(2028, 2, 29));
    }

    #[test]
    fn the_last_day_of_a_short_month_stays_that_day() {
        let monthly = every(1, Rhythm::Months, date(2027, 4, 30));
        assert_eq!(after(&monthly, date(2027, 4, 30)), date(2027, 5, 30));
    }

    #[test]
    fn february_29_returns_in_the_next_leap_year() {
        let yearly = every(1, Rhythm::Years, date(2028, 2, 29));
        assert_eq!(
            dates(&yearly),
            [
                date(2028, 2, 29),
                date(2029, 2, 28),
                date(2030, 2, 28),
                date(2031, 2, 28),
                date(2032, 2, 29),
            ]
        );
    }

    // Done late, early or on another day

    #[test]
    fn missed_occurrences_are_left_out() {
        let weekly = weeks(1, &[Weekday::Tuesday], date(2026, 12, 1));
        let next = |due, on| RecurrenceSchedule::find_next(&weekly, due, on);
        assert_eq!(
            next(date(2026, 12, 1), date(2026, 12, 23)),
            Ok(date(2026, 12, 29))
        );
        // Done on a day on which it would be due again: that one counts as done.
        assert_eq!(
            next(date(2026, 12, 1), date(2026, 12, 22)),
            Ok(date(2026, 12, 29))
        );
    }

    #[test]
    fn done_early_does_not_bring_back_the_same_date() {
        let weekly = weeks(1, &[Weekday::Tuesday], date(2026, 12, 1));
        assert_eq!(
            RecurrenceSchedule::find_next(&weekly, date(2026, 12, 22), date(2026, 12, 20)),
            Ok(date(2026, 12, 29))
        );
    }

    #[test]
    fn a_moved_due_date_leaves_the_rhythm_alone() {
        let monthly = every(1, Rhythm::Months, date(2027, 1, 31));
        assert_eq!(after(&monthly, date(2027, 2, 27)), date(2027, 2, 28));
        assert_eq!(after(&monthly, date(2027, 3, 2)), date(2027, 3, 31));
    }

    // Rhythms

    #[test]
    fn days() {
        let start = date(2026, 12, 30);
        assert_eq!(
            dates(&every(1, Rhythm::Days, start)),
            [start, date(2026, 12, 31), date(2027, 1, 1)]
        );
        let every_third = every(3, Rhythm::Days, start);
        assert_eq!(
            dates(&every_third),
            [start, date(2027, 1, 2), date(2027, 1, 5)]
        );
        assert_eq!(after(&every_third, date(2027, 1, 3)), date(2027, 1, 5));
    }

    #[test]
    fn the_first_date_is_the_first_chosen_weekday() {
        // A Monday.
        let start = date(2026, 12, 21);
        let thursdays = weeks(1, &[Weekday::Thursday], start);
        assert_eq!(
            dates(&thursdays),
            [date(2026, 12, 24), date(2026, 12, 31), date(2027, 1, 7),]
        );
    }

    #[test]
    fn several_weekdays_in_any_order_and_twice() {
        use Weekday::{Friday, Monday, Wednesday};
        let start = date(2026, 12, 23);
        let expected = [
            date(2026, 12, 23),
            date(2026, 12, 25),
            date(2026, 12, 28),
            date(2026, 12, 30),
        ];
        for weekdays in [
            vec![Monday, Wednesday, Friday],
            vec![Friday, Monday, Wednesday, Friday],
        ] {
            assert_eq!(dates(&weeks(1, &weekdays, start)), expected);
        }
    }

    #[test]
    fn every_second_week_counts_from_the_week_of_the_start() {
        // A Sunday: its week is week zero, and its Monday has passed.
        let start = date(2026, 12, 27);
        let mondays = weeks(2, &[Weekday::Monday], start);
        assert_eq!(dates(&mondays), [date(2027, 1, 4), date(2027, 1, 18)]);
        let both = weeks(2, &[Weekday::Monday, Weekday::Sunday], start);
        assert_eq!(
            dates(&both),
            [
                start,
                date(2027, 1, 4),
                date(2027, 1, 10),
                date(2027, 1, 18)
            ]
        );
    }

    #[test]
    fn every_third_month_and_every_second_year() {
        let start = date(2026, 11, 15);
        assert_eq!(
            dates(&every(3, Rhythm::Months, start)),
            [start, date(2027, 2, 15), date(2027, 5, 15)]
        );
        assert_eq!(
            dates(&every(2, Rhythm::Years, start)),
            [start, date(2028, 11, 15), date(2030, 11, 15)]
        );
    }

    #[test]
    fn the_dates_between_two_days_are_those_found_one_after_the_other() {
        let start = date(2024, 1, 31);
        let weeks = Rhythm::Weeks {
            weekdays: vec![Weekday::Friday, Weekday::Monday],
        };
        for rhythm in [Rhythm::Days, weeks, Rhythm::Months, Rhythm::Years] {
            for every in [1, 2, 5] {
                let recurrence = Recurrence {
                    start,
                    every: NonZeroU16::new(every).unwrap(),
                    rhythm: rhythm.clone(),
                };
                let first = RecurrenceSchedule::find_first(&recurrence).ok();
                let all: Vec<_> = iter::successors(first, |date| {
                    RecurrenceSchedule::find_next(&recurrence, *date, *date).ok()
                })
                .take_while(|found| *found <= date(2030, 1, 1))
                .collect();
                for (from, to) in [
                    (date(2023, 1, 1), date(2024, 1, 30)),
                    (date(2023, 1, 1), date(2024, 2, 9)),
                    (start, start),
                    (date(2024, 2, 2), date(2024, 3, 11)),
                    (date(2027, 12, 27), date(2028, 2, 6)),
                    (date(2024, 2, 9), date(2024, 2, 8)),
                ] {
                    let days = DateRange {
                        first_day: from,
                        last_day: to,
                    };
                    let mut expected = all.clone();
                    expected.retain(|date| (from..=to).contains(date));
                    assert_eq!(
                        RecurrenceSchedule::list_between(&recurrence, days),
                        expected
                    );
                }
            }
        }
    }

    #[test]
    fn the_dates_end_with_the_calendar_and_need_a_weekday() {
        let list = |rhythm| {
            let recurrence = Recurrence {
                start: Date::MAX.yesterday().unwrap(),
                every: NonZeroU16::MIN,
                rhythm,
            };
            let days = DateRange {
                first_day: Date::MIN,
                last_day: Date::MAX,
            };
            RecurrenceSchedule::list_between(&recurrence, days).len()
        };
        assert_eq!(list(Rhythm::Days), 2);
        assert_eq!(list(Rhythm::Weeks { weekdays: vec![] }), 0);
    }
}
