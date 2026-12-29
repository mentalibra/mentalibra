//! Creating the task that follows another one.

use jiff::{ToSpan, civil::Date};

use crate::{
    household::Timestamp,
    next_step::StepAfterCompletion,
    task::{Recurrence, Rhythm, Task, TaskDue},
    task_identifiers::TaskIdentifiers,
};

/// Creates the same task on every device, as it is before anybody changes it.
#[derive(Debug)]
pub(crate) struct NextTaskFactory;

impl NextTaskFactory {
    /// Whoever had the task before has this one, too, and it is for the same
    /// persons. `None` if it would be due after the end of the calendar.
    pub fn create(step: &StepAfterCompletion) -> Option<Task> {
        let StepAfterCompletion {
            origin,
            template,
            completion,
            responsibility_id,
            assignee,
            person_ids,
        } = step;
        let date = find_day(completion.on, template.after_days)?;
        let last_date = template.ends_after_days;
        let last_date = last_date.and_then(|days| find_day(completion.on, days));
        let recurrence = template.repeat_every_days.map(|every| Recurrence {
            start: date,
            every,
            rhythm: Rhythm::Days,
        });
        let unix_millis = completion.at.unix_millis;
        Some(Task {
            task_id: TaskIdentifiers::from_origin(*origin, template.step_id),
            title: template.title.clone(),
            responsibility_id: *responsibility_id,
            assignee: assignee.filter(|_| responsibility_id.is_none()),
            assignment_id: None,
            substitute: None,
            offers: Vec::new(),
            notes: String::new(),
            person_ids: person_ids.clone(),
            due: Some(TaskDue {
                number: 1,
                date,
                rhythm_date: date,
                time: None,
                recurrence,
            }),
            open_number: None,
            last_date,
            completions: Vec::new(),
            next_steps: template.next_steps.clone(),
            origin: Some(*origin),
            created_at: Timestamp { unix_millis },
            trashed_at: None,
        })
    }
}

fn find_day(from: Date, days: u16) -> Option<Date> {
    from.checked_add(i64::from(days).days()).ok()
}

#[cfg(test)]
mod tests {
    use std::{collections::BTreeSet, num::NonZeroU16};

    use jiff::civil::date;

    use super::*;
    use crate::{
        household::{MemberId, ResponsibilityId, TaskId},
        next_step::{NextStep, TaskOrigin, TaskTemplate, test_data::template},
        task::test_data::completion,
    };

    const SAM: MemberId = MemberId::from_bytes([1; 16]);

    fn step() -> StepAfterCompletion {
        StepAfterCompletion {
            origin: TaskOrigin {
                task_id: TaskId::from_bytes([7; 16]),
                number: 3,
            },
            template: TaskTemplate {
                repeat_every_days: NonZeroU16::new(50),
                ends_after_days: Some(100),
                next_steps: vec![NextStep::EndGroup],
                ..template(2, "Extend the ad", 50)
            },
            completion: completion(3, date(2026, 3, 1)),
            responsibility_id: None,
            assignee: Some(SAM),
            person_ids: BTreeSet::from([SAM]),
        }
    }

    #[test]
    fn it_counts_from_the_day_the_task_before_was_done() {
        let task = NextTaskFactory::create(&step()).unwrap();
        assert_eq!(task.title, "Extend the ad");
        assert_eq!(task.assignee, Some(SAM));
        assert_eq!(task.person_ids, BTreeSet::from([SAM]));
        assert_eq!(task.origin, Some(step().origin));
        assert_eq!(task.next_steps, [NextStep::EndGroup]);
        assert_eq!(task.last_date, Some(date(2026, 6, 9)));
        assert_eq!(task.created_at, step().completion.at);
        let due = task.due.unwrap();
        let day = date(2026, 4, 20);
        assert_eq!((due.number, due.date, due.rhythm_date), (1, day, day));
        let recurrence = due.recurrence.unwrap();
        assert_eq!((recurrence.start, recurrence.every.get()), (day, 50));
    }

    #[test]
    fn it_belongs_to_the_same_responsibility() {
        let responsibility_id = Some(ResponsibilityId::from_bytes([5; 16]));
        let step = StepAfterCompletion {
            responsibility_id,
            ..step()
        };
        let task = NextTaskFactory::create(&step).unwrap();
        assert_eq!(
            (task.responsibility_id, task.assignee),
            (responsibility_id, None)
        );
    }

    #[test]
    fn nothing_is_due_after_the_end_of_the_calendar() {
        let mut step = step();
        step.completion.on = Date::MAX;
        assert_eq!(NextTaskFactory::create(&step), None);
    }
}
