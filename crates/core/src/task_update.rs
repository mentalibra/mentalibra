//! Changing a task.

use crate::{local_time::LocalTime, task::Task};

/// Brings a decision into an existing task.
#[derive(Debug)]
pub struct TaskUpdate;

impl TaskUpdate {
    /// The task in the trash. Everything else stays, so that it can come back.
    pub fn trash(task: Task, local_time: &LocalTime) -> Task {
        Task {
            trashed_at: Some(local_time.now),
            ..task
        }
    }

    pub fn restore(task: Task) -> Task {
        Task {
            trashed_at: None,
            ..task
        }
    }
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;

    use super::*;
    use crate::{household::Timestamp, task_draft::test_data::task_entry, visibility::Visibility};

    #[test]
    fn a_task_comes_back_from_the_trash_as_it_was() {
        let task = task_entry(1, Visibility::Shared).task;
        let local_time = LocalTime {
            now: Timestamp { unix_millis: 9 },
            today: date(2026, 12, 25),
            time_zone: "UTC".into(),
        };
        let trashed = TaskUpdate::trash(task.clone(), &local_time);
        assert_eq!(trashed.trashed_at, Some(local_time.now));
        assert_eq!(TaskUpdate::restore(trashed), task);
    }
}
