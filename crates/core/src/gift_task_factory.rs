//! Creating the task to think of a gift.

use jiff::{ToSpan, civil::Date};

use crate::{
    birthday::{BirthdaySource, GiftPlan},
    event::{Event, EventRecurrence, EventRule},
    event_schedule_factory::start_of,
    recurrence_schedule::RecurrenceSchedule,
    task::{Rhythm, Task, TaskDue},
    task_identifiers::TaskIdentifiers,
};

/// Creates the same task on every device, as it is before anybody changes it.
#[derive(Debug)]
pub(crate) struct GiftTaskFactory;

impl GiftTaskFactory {
    /// It follows the event wherever that is moved. `None` without a gift or
    /// if the event does not come back every year any more.
    pub fn create(source: &BirthdaySource, event: &Event) -> Option<Task> {
        let GiftPlan { title, days_before } = source.gift.as_ref()?;
        let EventRecurrence { rule, last_date } = event.recurrence.as_ref()?;
        let recurrence = match rule {
            EventRule::Rhythm(rhythm) if rhythm.rhythm == Rhythm::Years => rhythm,
            EventRule::Rhythm(_) | EventRule::Imported(_) => return None,
        };
        let added_on = source.added_on.max(start_of(&event.time));
        let day_before = added_on.yesterday().ok()?;
        let next = RecurrenceSchedule::find_next(recurrence, day_before, day_before).ok()?;
        let rhythm_date = find_day_before(next, *days_before)?;
        Some(Task {
            task_id: TaskIdentifiers::from_birthday(event.event_id),
            title: title.clone(),
            responsibility_id: None,
            assignee: None,
            assignment_id: None,
            substitute: None,
            offers: Vec::new(),
            notes: String::new(),
            person_ids: event.person_ids.clone(),
            due: Some(TaskDue {
                number: 1,
                // Only this once, if there is less time.
                date: rhythm_date.max(source.added_on),
                rhythm_date,
                time: None,
                recurrence: Some(recurrence.clone()),
                lead_days: *days_before,
            }),
            open_number: None,
            last_date: last_date.and_then(|last| find_day_before(last, *days_before)),
            completions: Vec::new(),
            question: None,
            next_steps: Vec::new(),
            origin: None,
            gift_for: Some(event.event_id),
            created_at: event.created_at,
            trashed_at: None,
        })
    }
}

fn find_day_before(date: Date, days: u16) -> Option<Date> {
    date.checked_sub(i64::from(days).days()).ok()
}

#[cfg(test)]
mod tests {
    use std::num::NonZeroU16;

    use jiff::civil::date;

    use super::*;
    use crate::{
        birthday_factory::{BirthdayFactory, test_data::*},
        event::{EventTime, test_data::plain_event},
        household::EventId,
        task::{Completion, CurrentDue, Recurrence, test_data::completion},
    };

    /// The birthday of Mia on this day, added on another one.
    fn birthday(first_day: Date, added_on: Date) -> (BirthdaySource, Event) {
        let (day, month, year) = (first_day.day(), first_day.month(), first_day.year());
        let draft = draft(day, month, Some(year));
        let event_id = EventId::from_bytes([5; 16]);
        let source = BirthdayFactory::create(draft, event_id, &on(added_on)).source;
        let recurrence = EventRecurrence {
            rule: EventRule::Rhythm(Recurrence {
                start: first_day,
                every: NonZeroU16::MIN,
                rhythm: Rhythm::Years,
            }),
            last_date: None,
        };
        let event = Event {
            time: EventTime::AllDay {
                first_day,
                last_day: first_day,
            },
            recurrence: Some(recurrence),
            ..plain_event()
        };
        (source, event)
    }

    fn create(first_day: Date, added_on: Date) -> Task {
        let (source, event) = birthday(first_day, added_on);
        GiftTaskFactory::create(&source, &event).unwrap()
    }

    /// The days on which it is due if each is done in time.
    fn next_days(task: &Task, count: usize) -> Vec<Date> {
        let due = task.due.as_ref().unwrap();
        let mut completions = Vec::new();
        let days = (0..count).map(|_| {
            let CurrentDue { number, date, .. } =
                RecurrenceSchedule::find_current(due, &completions);
            completions.push(Completion {
                due: Some(date),
                ..completion(number, date)
            });
            date
        });
        days.collect()
    }

    #[test]
    fn it_is_for_the_same_persons_and_belongs_to_nobody() {
        let (source, event) = birthday(date(2019, 1, 5), date(2026, 12, 1));
        let task = GiftTaskFactory::create(&source, &event).unwrap();
        assert_eq!(task.title, "Gift for Mia");
        assert_eq!(task.assignee, None);
        assert_eq!(task.person_ids, event.person_ids);
        assert_eq!(task.gift_for, Some(event.event_id));
        assert_eq!(task.created_at, event.created_at);
        assert_eq!(task.last_date, None);
        let other = Event {
            event_id: EventId::from_bytes([77; 16]),
            ..event
        };
        let other = GiftTaskFactory::create(&source, &other).unwrap();
        assert_ne!(other.task_id, task.task_id);
    }

    #[test]
    fn it_counts_back_from_the_birthday_every_year() {
        let january = create(date(2019, 1, 5), date(2026, 12, 1));
        let expected = [date(2026, 12, 22), date(2027, 12, 22)];
        assert_eq!(next_days(&january, 2), expected);
        let march = create(date(2019, 3, 1), date(2026, 12, 1));
        let expected = [date(2027, 2, 15), date(2028, 2, 16), date(2029, 2, 15)];
        assert_eq!(next_days(&march, 3), expected);
        let leap_day = create(date(2024, 2, 29), date(2026, 12, 1));
        let expected = [date(2027, 2, 14), date(2028, 2, 15), date(2029, 2, 14)];
        assert_eq!(next_days(&leap_day, 3), expected);
    }

    #[test]
    fn with_less_time_it_is_due_at_once_and_only_this_time() {
        // Also on the day itself, but not on the day after.
        for added_on in [date(2026, 12, 23), date(2027, 1, 5)] {
            let task = create(date(2019, 1, 5), added_on);
            assert_eq!(next_days(&task, 2), [added_on, date(2027, 12, 22)]);
        }
        let task = create(date(2019, 1, 5), date(2027, 1, 6));
        assert_eq!(next_days(&task, 1), [date(2027, 12, 22)]);
    }

    #[test]
    fn it_begins_where_the_event_begins() {
        // Somebody moved the event further ahead.
        let (source, mut event) = birthday(date(2019, 1, 5), date(2026, 12, 1));
        let (_, moved) = birthday(date(2028, 6, 20), date(2026, 12, 1));
        (event.time, event.recurrence) = (moved.time, moved.recurrence);
        let task = GiftTaskFactory::create(&source, &event).unwrap();
        assert_eq!(next_days(&task, 1), [date(2028, 6, 6)]);
    }

    #[test]
    fn it_ends_with_the_event() {
        let (source, mut event) = birthday(date(2019, 1, 5), date(2026, 12, 1));
        let recurrence = event.recurrence.as_mut().unwrap();
        recurrence.last_date = Some(date(2030, 1, 5));
        let task = GiftTaskFactory::create(&source, &event).unwrap();
        assert_eq!(task.last_date, Some(date(2029, 12, 22)));
    }

    #[test]
    fn there_is_none_without_a_gift_or_a_birthday_every_year() {
        let (source, event) = birthday(date(2019, 1, 5), date(2026, 12, 1));
        let without_gift = BirthdaySource {
            gift: None,
            ..source.clone()
        };
        assert_eq!(GiftTaskFactory::create(&without_gift, &event), None);
        let once = Event {
            recurrence: None,
            ..event.clone()
        };
        assert_eq!(GiftTaskFactory::create(&source, &once), None);
        let mut monthly = event.clone();
        let rule = &mut monthly.recurrence.as_mut().unwrap().rule;
        *rule = EventRule::Rhythm(Recurrence {
            start: date(2019, 1, 5),
            every: NonZeroU16::MIN,
            rhythm: Rhythm::Months,
        });
        assert_eq!(GiftTaskFactory::create(&source, &monthly), None);
    }
}
