//! Creating the due date of a task.

use std::num::NonZeroU16;

use crate::{
    local_time::LocalTime,
    recurrence_schedule::RecurrenceSchedule,
    task::{DueTime, Recurrence, RecurrenceProblem, TaskDue},
    task_draft::TaskDueDraft,
};

/// Creates a due date from a checked draft.
#[derive(Debug)]
pub struct DueFactory;

impl DueFactory {
    /// Due on the day that was typed or, with a rhythm, on the first one from
    /// then on that fits it. A time counts in the time zone of the device.
    pub fn create(
        draft: &TaskDueDraft,
        number: u32,
        local_time: &LocalTime,
    ) -> Result<TaskDue, RecurrenceProblem> {
        let recurrence = draft.rhythm.as_ref().map(|rhythm| Recurrence {
            start: draft.date,
            // A checked draft has no zero.
            every: NonZeroU16::new(rhythm.every).unwrap_or(NonZeroU16::MIN),
            rhythm: rhythm.rhythm.clone(),
        });
        let date = match &recurrence {
            Some(recurrence) => RecurrenceSchedule::find_first(recurrence)?,
            None => draft.date,
        };
        Ok(TaskDue {
            number,
            date,
            rhythm_date: date,
            time: draft.time.map(|time| DueTime {
                time,
                time_zone: local_time.time_zone.clone(),
            }),
            recurrence,
            lead_days: 0,
        })
    }
}

#[cfg(test)]
mod tests {
    use jiff::civil::{Date, Weekday, date, time};

    use super::*;
    use crate::{household::Timestamp, task::Rhythm, task_draft::RhythmDraft};

    fn create(date: Date, rhythm: Option<RhythmDraft>) -> Result<TaskDue, RecurrenceProblem> {
        let draft = TaskDueDraft {
            date,
            time: Some(time(17, 30, 0, 0)),
            rhythm,
        };
        let local_time = LocalTime {
            now: Timestamp { unix_millis: 5 },
            today: date,
            time_zone: "Europe/Berlin".into(),
        };
        DueFactory::create(&draft, 3, &local_time)
    }

    /// A Thursday.
    const DAY: Date = date(2026, 12, 31);

    #[test]
    fn without_a_rhythm_it_is_due_on_the_day_typed() {
        let expected = TaskDue {
            lead_days: 0,
            number: 3,
            date: DAY,
            rhythm_date: DAY,
            time: Some(DueTime {
                time: time(17, 30, 0, 0),
                time_zone: "Europe/Berlin".into(),
            }),
            recurrence: None,
        };
        assert_eq!(create(DAY, None), Ok(expected));
    }

    #[test]
    fn with_a_rhythm_it_is_due_on_the_first_day_that_fits() {
        let mondays = |start| {
            let rhythm = RhythmDraft {
                every: 2,
                rhythm: Rhythm::Weeks {
                    weekdays: vec![Weekday::Monday],
                },
            };
            create(start, Some(rhythm))
        };
        let due = mondays(DAY).unwrap();
        // The week of the start counts as the first, the next one is left out.
        let first = date(2027, 1, 11);
        assert_eq!((due.date, due.rhythm_date), (first, first));
        let recurrence = due.recurrence.unwrap();
        assert_eq!((recurrence.start, recurrence.every.get()), (DAY, 2));
        assert_eq!(mondays(Date::MAX), Err(RecurrenceProblem::EndOfCalendar));
    }
}
