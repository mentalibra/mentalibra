//! Which occurrence of a task is up now.

use jiff::civil::Date;

use crate::{
    completion_rules::CompletionRules,
    local_time::LocalTime,
    recurrence_schedule::RecurrenceSchedule,
    task::TaskDue,
    task_assignees::TaskAssignees,
    task_draft::TaskEntry,
    task_occurrence::{LocalDue, TaskOccurrence},
    time_zone_conversion::TimeZoneConversion,
};

/// Finds the current occurrence of tasks.
#[derive(Debug)]
pub struct TaskOccurrences;

impl TaskOccurrences {
    pub fn list(entries: Vec<TaskEntry>, local_time: &LocalTime) -> Vec<TaskOccurrence> {
        let entries = entries.into_iter();
        entries.map(|entry| Self::find(entry, local_time)).collect()
    }

    /// A task whose date this app cannot read has no occurrence that could be
    /// done here: it may be any of them.
    pub fn find(entry: TaskEntry, local_time: &LocalTime) -> TaskOccurrence {
        let completions = match entry.has_unreadable_due {
            true => Vec::new(),
            false => CompletionRules::select_valid(&entry.task.completions),
        };
        let disputed = CompletionRules::list_disputed(&entry.task.completions);
        let disputed = disputed.into_iter().next().unwrap_or_default();
        let due = entry.task.due.as_ref();
        let last = completions.last();
        let current = due.map(|due| RecurrenceSchedule::find_current(due, &completions));
        let local_due = due
            .zip(current)
            .map(|(due, current)| find_local_due(due, current.date, local_time));
        let undated = entry.task.open_number.unwrap_or(1);
        let first_open = due.map_or(undated, |due| due.number);
        let done = last.filter(|last| last.number >= first_open);
        let undated = done.map_or(first_open, |done| done.number);
        let number = current.map_or(undated, |current| current.number);
        let substitute = entry.task.substitute;
        let substitute = substitute.filter(|substitute| substitute.number == number);
        let regular = TaskAssignees::find_regular(&entry);
        let assignee = substitute.map_or(regular, |substitute| substitute.assignee);
        TaskOccurrence {
            number,
            assignee,
            // The regular one may have it back for this time.
            is_substituted: assignee != regular,
            date: current.map(|current| current.date),
            due: local_due,
            is_done: entry.is_ended
                || current.map_or(done.is_some(), |current| {
                    let last_date = entry.task.last_date;
                    current.is_done || last_date.is_some_and(|last| current.date > last)
                }),
            can_reopen: CompletionRules::can_reopen(first_open, last, entry.is_ended),
            completions,
            disputed,
            entry,
        }
    }
}

/// A time in a time zone this device does not know stays as it is.
fn find_local_due(due: &TaskDue, date: Date, local_time: &LocalTime) -> LocalDue {
    let time = due.time.as_ref();
    let converted =
        time.and_then(|time| TimeZoneConversion::to_local(date, time, &local_time.time_zone).ok());
    converted.unwrap_or(LocalDue {
        date,
        time: time.map(|due| due.time),
    })
}

#[cfg(test)]
mod tests {
    use jiff::civil::{Time, date, time};

    use super::*;
    use crate::{
        household::{MemberId, Timestamp},
        task::{DueTime, Substitute, test_data::once},
        task_draft::test_data::task_entry,
        visibility::Visibility,
    };

    /// Christmas eve, seen from Los Angeles.
    fn found(due: Option<(Time, &str)>) -> LocalDue {
        let mut entry = task_entry(1, Visibility::Shared);
        entry.task.due = Some(TaskDue {
            time: due.map(|(time, time_zone)| DueTime {
                time,
                time_zone: time_zone.into(),
            }),
            ..once(date(2026, 12, 24))
        });
        let local_time = LocalTime {
            now: Timestamp { unix_millis: 0 },
            today: date(2026, 12, 24),
            time_zone: "America/Los_Angeles".into(),
        };
        let mut found = TaskOccurrences::list(vec![entry.clone()], &local_time);
        assert_eq!(found[0].entry, entry);
        found.remove(0).due.unwrap()
    }

    #[test]
    fn a_time_is_converted_to_the_day_and_time_here() {
        let due = found(Some((time(8, 0, 0, 0), "Europe/Berlin")));
        assert_eq!(due.date, date(2026, 12, 23));
        assert_eq!(due.time, Some(time(23, 0, 0, 0)));
    }

    #[test]
    fn a_day_is_the_same_everywhere() {
        let due = found(None);
        assert_eq!((due.date, due.time), (date(2026, 12, 24), None));
    }

    #[test]
    fn a_time_in_an_unknown_time_zone_stays() {
        let due = found(Some((time(8, 0, 0, 0), "Europe/Entenhausen")));
        assert_eq!(due.date, date(2026, 12, 24));
        assert_eq!(due.time, Some(time(8, 0, 0, 0)));
    }

    #[test]
    fn a_task_without_a_date_is_not_due() {
        let local_time = LocalTime {
            now: Timestamp { unix_millis: 0 },
            today: date(2026, 12, 24),
            time_zone: "UTC".into(),
        };
        let entry = task_entry(1, Visibility::Shared);
        assert_eq!(TaskOccurrences::find(entry, &local_time).due, None);
    }

    #[test]
    fn a_substitute_takes_care_of_one_occurrence_only() {
        let [alex, robin] = [1, 2].map(|id| MemberId::from_bytes([id; 16]));
        let local_time = LocalTime {
            now: Timestamp { unix_millis: 0 },
            today: date(2026, 12, 24),
            time_zone: "UTC".into(),
        };
        for (number, assignee, is_substituted) in [(1, robin, true), (2, alex, false)] {
            let mut entry = task_entry(1, Visibility::Shared);
            entry.task.assignee = Some(alex);
            entry.task.substitute = Some(Substitute {
                number,
                assignee: Some(robin),
                assignment_id: None,
            });
            let found = TaskOccurrences::find(entry, &local_time);
            assert_eq!(found.assignee, Some(assignee));
            assert_eq!(found.is_substituted, is_substituted);
        }
    }
}
