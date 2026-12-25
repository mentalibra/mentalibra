//! Creating when an event takes place.

use std::num::NonZeroU16;

use jiff::{Span, civil::Date};

use crate::{
    event::{EventRecurrence, EventRule, EventTime},
    event_draft::{EventProblem, EventRhythmDraft},
    recurrence_schedule::RecurrenceSchedule,
    task::Recurrence,
};

/// Creates the first time and the recurrence from a checked draft.
#[derive(Debug)]
pub(crate) struct EventScheduleFactory;

impl EventScheduleFactory {
    /// With a rhythm the event begins on the first day from then on that fits
    /// it, and lasts as long as it was typed.
    pub fn create(
        time: &EventTime,
        rhythm: Option<&EventRhythmDraft>,
    ) -> Result<(EventTime, Option<EventRecurrence>), EventProblem> {
        let Some(EventRhythmDraft { rhythm, last_date }) = rhythm else {
            return Ok((time.clone(), None));
        };
        let recurrence = Recurrence {
            start: start_of(time),
            // A checked draft has no zero.
            every: NonZeroU16::new(rhythm.every).unwrap_or(NonZeroU16::MIN),
            rhythm: rhythm.rhythm.clone(),
        };
        let start = RecurrenceSchedule::find_first(&recurrence)?;
        if last_date.is_some_and(|last_date| last_date < start) {
            return Err(EventProblem::LastDateBeforeStart);
        }
        let time = move_to(time, start).ok_or(EventProblem::DateOutOfRange)?;
        let recurrence = EventRecurrence {
            rule: EventRule::Rhythm(Recurrence {
                start,
                ..recurrence
            }),
            last_date: *last_date,
        };
        Ok((time, Some(recurrence)))
    }
}

/// The first day.
pub(crate) const fn start_of(time: &EventTime) -> Date {
    let (EventTime::AllDay {
        first_day: start, ..
    }
    | EventTime::Timed { start, .. }) = time;
    *start
}

/// The same on another day. `None` if it would end after the calendar does.
pub(crate) fn move_to(time: &EventTime, day: Date) -> Option<EventTime> {
    let days = (day - start_of(time)).get_days();
    let moved = |date: Date| date.checked_add(Span::new().days(days)).ok();
    Some(match time.clone() {
        EventTime::AllDay { last_day, .. } => EventTime::AllDay {
            first_day: day,
            last_day: moved(last_day)?,
        },
        EventTime::Timed {
            start_time,
            end,
            end_time,
            time_zone,
            ..
        } => EventTime::Timed {
            start: day,
            start_time,
            end: moved(end)?,
            end_time,
            time_zone,
        },
    })
}

#[cfg(test)]
mod tests {
    use jiff::civil::{Weekday, date};

    use super::*;
    use crate::{event::test_data::*, task::Rhythm, task_draft::RhythmDraft};

    fn thursdays(last_date: Option<Date>) -> EventRhythmDraft {
        let weekdays = vec![Weekday::Thursday];
        EventRhythmDraft {
            rhythm: RhythmDraft {
                every: 2,
                rhythm: Rhythm::Weeks { weekdays },
            },
            last_date,
        }
    }

    #[test]
    fn once_means_as_typed() {
        let time = afternoon(DAY);
        let created = EventScheduleFactory::create(&time, None);
        assert_eq!(created, Ok((time, None)));
    }

    #[test]
    fn a_rhythm_begins_on_the_first_day_that_fits_and_keeps_the_length() {
        let thursday = date(2027, 1, 7);
        let typed = whole_days(DAY, date(2027, 1, 6));
        let created = EventScheduleFactory::create(&typed, Some(&thursdays(Some(thursday))));
        let (time, recurrence) = created.unwrap();
        assert_eq!(time, whole_days(thursday, date(2027, 1, 8)));
        let recurrence = recurrence.unwrap();
        assert_eq!(recurrence.last_date, Some(thursday));
        let EventRule::Rhythm(rhythm) = recurrence.rule else {
            unreachable!()
        };
        assert_eq!((rhythm.start, rhythm.every.get()), (thursday, 2));
        let (time, _) =
            EventScheduleFactory::create(&afternoon(DAY), Some(&thursdays(None))).unwrap();
        assert_eq!(time, afternoon(thursday));
    }

    #[test]
    fn a_rhythm_that_never_begins_is_a_problem() {
        let create = |time: EventTime, rhythm| EventScheduleFactory::create(&time, Some(&rhythm));
        let too_early = thursdays(Some(date(2027, 1, 6)));
        assert_eq!(
            create(afternoon(DAY), too_early),
            Err(EventProblem::LastDateBeforeStart)
        );
        // The last Thursday of the calendar, and the day after it.
        let last_days = whole_days(date(9999, 12, 29), date(9999, 12, 31));
        for time in [afternoon(Date::MAX), last_days] {
            let problem = Err(EventProblem::DateOutOfRange);
            assert_eq!(create(time, thursdays(None)), problem);
        }
    }
}
