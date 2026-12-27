//! How an event of another calendar comes back.

use std::num::NonZeroU16;

use calcard::icalendar::{
    ICalendarDay, ICalendarFrequency, ICalendarRecurrenceRule, ICalendarWeekday,
};
use jiff::civil::{Date, Weekday};
use mentalibra_core::{
    event::{EventRecurrence, EventRule, EventTime},
    recurrence_schedule::RecurrenceSchedule,
    task::{Recurrence, Rhythm},
};

/// More times than anybody plans. The end of such a series is left open.
const MAX_COUNT: u32 = 10_000;

/// Months and years go on from this day at most. Later ones are not in every
/// month, and calendars leave them out where this app takes the last day.
const LAST_DAY_OF_EVERY_MONTH: i8 = 28;

/// Translates rules into the rhythms of this app.
#[derive(Debug)]
pub(crate) struct ICalendarRuleConversion;

impl ICalendarRuleConversion {
    /// Keeps the rule as text if none of the rhythms means exactly the same.
    /// `until` is the last day it allows, on the clock of the event.
    pub fn to_recurrence(
        rule: &ICalendarRecurrenceRule,
        time: &EventTime,
        until: Option<Date>,
    ) -> EventRecurrence {
        let (EventTime::AllDay {
            first_day: start, ..
        }
        | EventTime::Timed { start, .. }) = *time;
        let Some(recurrence) = find_rhythm(rule, start) else {
            return EventRecurrence {
                rule: EventRule::Imported(rule.to_string()),
                last_date: until,
            };
        };
        let last_counted = rule.count.and_then(|count| find_last(&recurrence, count));
        EventRecurrence {
            rule: EventRule::Rhythm(recurrence),
            last_date: until.or(last_counted),
        }
    }
}

fn find_rhythm(rule: &ICalendarRecurrenceRule, start: Date) -> Option<Recurrence> {
    let is_plain = rule.bysecond.is_empty()
        && rule.byminute.is_empty()
        && rule.byhour.is_empty()
        && rule.byyearday.is_empty()
        && rule.byweekno.is_empty()
        && rule.bysetpos.is_empty()
        && rule.rscale.is_none()
        && rule.skip.is_none();
    let every = NonZeroU16::new(rule.interval.unwrap_or(1))?;
    let has_weekdays = !rule.byday.is_empty();
    let has_days = !rule.bymonthday.is_empty();
    let has_months = !rule.bymonth.is_empty();
    let is_own_day = !has_days || rule.bymonthday == [start.day()];
    let is_own_month = match rule.bymonth.as_slice() {
        [] => !has_days,
        [month] => !month.is_leap() && i8::try_from(month.month()) == Ok(start.month()),
        _ => false,
    };
    let is_in_every_month = start.day() <= LAST_DAY_OF_EVERY_MONTH;
    let rhythm = match rule.freq {
        ICalendarFrequency::Daily if !has_weekdays && !has_days && !has_months => Rhythm::Days,
        ICalendarFrequency::Weekly if !has_days && !has_months => Rhythm::Weeks {
            weekdays: find_weekdays(rule, start, every)?,
        },
        ICalendarFrequency::Monthly
            if !has_weekdays && !has_months && is_own_day && is_in_every_month =>
        {
            Rhythm::Months
        }
        ICalendarFrequency::Yearly
            if !has_weekdays && is_own_month && is_own_day && is_in_every_month =>
        {
            Rhythm::Years
        }
        _ => return None,
    };
    is_plain.then_some(Recurrence {
        start,
        every,
        rhythm,
    })
}

/// `None` if the first day is not one of them: it takes place all the same.
/// With several weekdays in every other week it matters when a week begins,
/// here always on Monday.
fn find_weekdays(
    rule: &ICalendarRecurrenceRule,
    start: Date,
    every: NonZeroU16,
) -> Option<Vec<Weekday>> {
    if rule.byday.is_empty() {
        return Some(vec![start.weekday()]);
    }
    let weekdays = rule.byday.iter().map(|day| match day {
        ICalendarDay {
            ordwk: None,
            weekday,
        } => Some(convert_weekday(*weekday)),
        ICalendarDay { .. } => None,
    });
    let mut weekdays = weekdays.collect::<Option<Vec<_>>>()?;
    weekdays.sort_by_key(|weekday| weekday.to_monday_one_offset());
    weekdays.dedup();
    let begins_on_monday = matches!(rule.wkst, None | Some(ICalendarWeekday::Monday));
    let is_clear = every == NonZeroU16::MIN || weekdays.len() == 1 || begins_on_monday;
    (is_clear && weekdays.contains(&start.weekday())).then_some(weekdays)
}

const fn convert_weekday(weekday: ICalendarWeekday) -> Weekday {
    match weekday {
        ICalendarWeekday::Monday => Weekday::Monday,
        ICalendarWeekday::Tuesday => Weekday::Tuesday,
        ICalendarWeekday::Wednesday => Weekday::Wednesday,
        ICalendarWeekday::Thursday => Weekday::Thursday,
        ICalendarWeekday::Friday => Weekday::Friday,
        ICalendarWeekday::Saturday => Weekday::Saturday,
        ICalendarWeekday::Sunday => Weekday::Sunday,
    }
}

fn find_last(recurrence: &Recurrence, count: u32) -> Option<Date> {
    if count > MAX_COUNT {
        return None;
    }
    (1..count).try_fold(recurrence.start, |date, _| {
        RecurrenceSchedule::find_next(recurrence, date, date).ok()
    })
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;

    use super::*;
    use crate::i_calendar_codec::ICalendarCodec;

    /// A Tuesday.
    const DAY: Date = date(2027, 1, 5);

    fn convert_from(start: Date, rule: &str) -> EventRecurrence {
        let file = format!(
            "BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nRRULE:{rule}\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n"
        );
        let calendars = ICalendarCodec::decode(file.as_bytes()).unwrap();
        let entry = &calendars[0].components[1].entries[0];
        let calcard::icalendar::ICalendarValue::RecurrenceRule(rule) = &entry.values[0] else {
            panic!("a rule");
        };
        let time = EventTime::AllDay {
            first_day: start,
            last_day: start,
        };
        ICalendarRuleConversion::to_recurrence(rule, &time, None)
    }

    fn convert(rule: &str) -> EventRecurrence {
        convert_from(DAY, rule)
    }

    fn rhythm_from(start: Date, rule: &str) -> Option<(u16, Rhythm)> {
        match convert_from(start, rule).rule {
            EventRule::Rhythm(recurrence) => {
                assert_eq!(recurrence.start, start);
                Some((recurrence.every.get(), recurrence.rhythm))
            }
            EventRule::Imported(_) => None,
        }
    }

    fn rhythm(rule: &str) -> Option<(u16, Rhythm)> {
        rhythm_from(DAY, rule)
    }

    fn weeks(weekdays: &[Weekday]) -> Rhythm {
        Rhythm::Weeks {
            weekdays: weekdays.to_vec(),
        }
    }

    #[test]
    fn rules_that_mean_the_same_become_rhythms() {
        use Weekday::{Friday, Monday, Saturday, Sunday, Thursday, Tuesday, Wednesday};
        let all = [
            Monday, Tuesday, Wednesday, Thursday, Friday, Saturday, Sunday,
        ];
        for (rule, expected) in [
            ("FREQ=DAILY", (1, Rhythm::Days)),
            ("FREQ=DAILY;INTERVAL=3", (3, Rhythm::Days)),
            ("FREQ=WEEKLY", (1, weeks(&[Tuesday]))),
            ("FREQ=WEEKLY;BYDAY=TU,MO,TU", (1, weeks(&[Monday, Tuesday]))),
            ("FREQ=WEEKLY;BYDAY=SU,SA,FR,TH,WE,TU,MO", (1, weeks(&all))),
            (
                "FREQ=WEEKLY;INTERVAL=2;BYDAY=TU;WKST=SU",
                (2, weeks(&[Tuesday])),
            ),
            (
                "FREQ=WEEKLY;BYDAY=MO,TU;WKST=SU",
                (1, weeks(&[Monday, Tuesday])),
            ),
            (
                "FREQ=WEEKLY;INTERVAL=2;BYDAY=TU,FR;WKST=MO",
                (2, weeks(&[Tuesday, Friday])),
            ),
            ("FREQ=MONTHLY", (1, Rhythm::Months)),
            ("FREQ=MONTHLY;BYMONTHDAY=5", (1, Rhythm::Months)),
            ("FREQ=YEARLY;INTERVAL=2", (2, Rhythm::Years)),
            ("FREQ=YEARLY;BYMONTH=1", (1, Rhythm::Years)),
            ("FREQ=YEARLY;BYMONTH=1;BYMONTHDAY=5", (1, Rhythm::Years)),
        ] {
            assert_eq!(rhythm(rule), Some(expected), "{rule}");
        }
        let last = date(2027, 1, 28);
        assert_eq!(rhythm_from(last, "FREQ=MONTHLY"), Some((1, Rhythm::Months)));
    }

    #[test]
    fn everything_else_is_kept_as_it_is() {
        for rule in [
            "FREQ=HOURLY",
            "FREQ=SECONDLY",
            "FREQ=DAILY;BYDAY=TU",
            "FREQ=DAILY;BYMONTHDAY=5",
            "FREQ=DAILY;BYMONTH=1",
            "FREQ=DAILY;BYHOUR=9",
            "FREQ=DAILY;BYMINUTE=9",
            "FREQ=DAILY;BYSECOND=9",
            "FREQ=WEEKLY;BYDAY=WE",
            "FREQ=WEEKLY;BYDAY=1TU",
            "FREQ=WEEKLY;BYMONTH=1",
            "FREQ=WEEKLY;INTERVAL=2;BYDAY=TU,SU;WKST=SU",
            "FREQ=MONTHLY;BYDAY=1TU",
            "FREQ=MONTHLY;BYMONTHDAY=6",
            "FREQ=MONTHLY;BYMONTHDAY=5,6",
            "FREQ=MONTHLY;BYMONTH=1",
            "FREQ=MONTHLY;BYDAY=TU;BYSETPOS=1",
            "FREQ=MONTHLY;BYSETPOS=1",
            "FREQ=YEARLY;BYMONTH=2",
            "FREQ=YEARLY;BYMONTH=1,2",
            "FREQ=YEARLY;BYMONTHDAY=5",
            "FREQ=YEARLY;BYMONTHDAY=6;BYMONTH=1",
            "FREQ=YEARLY;BYDAY=TU",
            "FREQ=YEARLY;BYYEARDAY=5",
            "FREQ=YEARLY;BYWEEKNO=1",
        ] {
            let expected = EventRecurrence {
                rule: EventRule::Imported(rule.into()),
                last_date: None,
            };
            assert_eq!(convert(rule), expected);
        }
        for rule in ["FREQ=MONTHLY", "FREQ=YEARLY"] {
            assert_eq!(rhythm_from(date(2028, 2, 29), rule), None);
        }
    }

    #[test]
    fn a_count_becomes_the_last_day() {
        for (rule, expected) in [
            ("FREQ=DAILY;COUNT=1", Some(DAY)),
            ("FREQ=DAILY;INTERVAL=2;COUNT=3", Some(date(2027, 1, 9))),
            ("FREQ=WEEKLY;BYDAY=TU,TH;COUNT=4", Some(date(2027, 1, 14))),
            ("FREQ=YEARLY;COUNT=2", Some(date(2028, 1, 5))),
            ("FREQ=DAILY;COUNT=10000", Some(date(2054, 5, 22))),
            ("FREQ=DAILY;COUNT=10001", None),
            ("FREQ=YEARLY;COUNT=9000", None),
        ] {
            assert_eq!(convert(rule).last_date, expected, "{rule}");
        }
    }
}
