//! Creating when an event takes place.

use std::num::NonZeroU16;

use jiff::{Span, civil::Date};

use crate::{
    event::{Event, EventRecurrence, EventRule, EventTime},
    event_draft::{EventDraft, EventEdit, EventProblem, EventRhythmDraft},
    recurrence_schedule::RecurrenceSchedule,
    task::{Recurrence, Rhythm},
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

    /// The same after an edit. While neither the first day nor the rhythm
    /// changes, it is still counted from the same day: what comes back on
    /// every 31st also does after February.
    pub fn change(
        event: &Event,
        EventEdit { before, after }: &EventEdit,
    ) -> Result<(EventTime, Option<EventRecurrence>), EventProblem> {
        let (time, recurrence) = Self::create(&after.time, after.rhythm.as_ref())?;
        let rhythm_in =
            |draft: &EventDraft| draft.rhythm.as_ref().map(|draft| draft.rhythm.clone());
        let is_same = start_of(&before.time) == start_of(&after.time)
            && rhythm_in(before) == rhythm_in(after);
        let old = event.recurrence.as_ref().filter(|_| is_same);
        let recurrence = recurrence.map(|EventRecurrence { rule, last_date }| EventRecurrence {
            rule: old.map_or(rule, |old| old.rule.clone()),
            last_date,
        });
        Ok((time, recurrence))
    }

    /// When it takes place if it begins on this day, one of its own, instead
    /// of earlier. Only what depends on the day of the month is still counted
    /// from where it was, and only if a shorter month moved this day.
    pub fn begin_on(recurrence: &EventRecurrence, day: Date) -> EventRecurrence {
        let mut recurrence = recurrence.clone();
        if let EventRule::Rhythm(rhythm) = &mut recurrence.rule {
            let is_moved = matches!(rhythm.rhythm, Rhythm::Months | Rhythm::Years)
                && rhythm.start.day() != day.day();
            if !is_moved {
                rhythm.start = day;
            }
        }
        recurrence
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

    fn rhythm_from(start: Date, rhythm: Rhythm) -> EventRecurrence {
        EventRecurrence {
            rule: EventRule::Rhythm(Recurrence {
                start,
                every: NonZeroU16::MIN,
                rhythm,
            }),
            last_date: None,
        }
    }

    #[test]
    fn only_a_day_that_a_short_month_moved_is_counted_from_before() {
        let [last, february, leap] = [date(2027, 1, 31), date(2027, 2, 28), date(2028, 2, 29)];
        for (rhythm, start, day, expected) in [
            (Rhythm::Months, last, february, last),
            (Rhythm::Years, leap, date(2029, 2, 28), leap),
            (Rhythm::Months, last, date(2027, 3, 31), date(2027, 3, 31)),
            (Rhythm::Days, last, february, february),
        ] {
            let begun = EventScheduleFactory::begin_on(&rhythm_from(start, rhythm.clone()), day);
            assert_eq!(begun, rhythm_from(expected, rhythm));
        }
    }

    #[test]
    fn an_edit_counts_anew_only_with_another_first_day_or_rhythm() {
        let [last, february] = [date(2027, 1, 31), date(2027, 2, 28)];
        let event = Event {
            time: afternoon(february),
            recurrence: Some(rhythm_from(last, Rhythm::Months)),
            ..full_event()
        };
        let draft = |day, every| EventDraft {
            title: String::new(),
            place: None,
            time: afternoon(day),
            rhythm: Some(EventRhythmDraft {
                rhythm: RhythmDraft {
                    every,
                    rhythm: Rhythm::Months,
                },
                last_date: None,
            }),
            person_ids: [].into(),
            visibility: crate::event_draft::EventVisibility::Shared,
            busy_reason: crate::event::BusyReason::BusyOnly,
        };
        let before = draft(february, 1);
        let start_after = |after: &EventDraft| {
            let edit = EventEdit {
                before: before.clone(),
                after: after.clone(),
            };
            let (time, recurrence) = EventScheduleFactory::change(&event, &edit).unwrap();
            assert_eq!(time, after.time);
            match recurrence.unwrap().rule {
                EventRule::Rhythm(rhythm) => rhythm.start,
                EventRule::Imported(_) => unreachable!(),
            }
        };
        let mut longer = before.clone();
        longer.time = whole_days(february, date(2027, 3, 1));
        assert_eq!(start_after(&longer), last);
        assert_eq!(start_after(&draft(february, 2)), february);
        let first = date(2027, 3, 1);
        assert_eq!(start_after(&draft(first, 1)), first);
    }
}
