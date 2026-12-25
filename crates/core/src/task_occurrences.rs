//! Which occurrence of a task is up now.

use crate::{
    local_time::LocalTime,
    task::TaskDue,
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

    pub fn find(entry: TaskEntry, local_time: &LocalTime) -> TaskOccurrence {
        let due = entry.task.due.as_ref();
        let due = due.map(|due| find_local_due(due, local_time));
        TaskOccurrence { entry, due }
    }
}

/// A time in a time zone this device does not know stays as it is.
fn find_local_due(due: &TaskDue, local_time: &LocalTime) -> LocalDue {
    let converted = due
        .time
        .as_ref()
        .and_then(|time| TimeZoneConversion::to_local(due.date, time, &local_time.time_zone).ok());
    converted.unwrap_or(LocalDue {
        date: due.date,
        time: due.time.as_ref().map(|due| due.time),
    })
}

#[cfg(test)]
mod tests {
    use jiff::civil::{Time, date, time};

    use super::*;
    use crate::{
        household::Timestamp, task::DueTime, task_draft::test_data::task_entry,
        visibility::Visibility,
    };

    /// Christmas eve, seen from Los Angeles.
    fn found(due: Option<(Time, &str)>) -> LocalDue {
        let mut entry = task_entry(1, Visibility::Shared);
        entry.task.due = Some(TaskDue {
            date: date(2026, 12, 24),
            time: due.map(|(time, time_zone)| DueTime {
                time,
                time_zone: time_zone.into(),
            }),
            recurrence: None,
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
}
