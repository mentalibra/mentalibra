//! Changing a task.

use crate::{
    local_time::LocalTime,
    task::{Completion, Task},
};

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

    pub fn complete(mut task: Task, completion: Completion) -> Task {
        task.completions.push(completion);
        task.completions
            .sort_by_key(|completion| (completion.number, completion.device_id));
        task
    }

    /// The task without any completion of this occurrence.
    pub fn reopen(mut task: Task, number: u32) -> Task {
        task.completions
            .retain(|completion| completion.number != number);
        task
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
    use crate::{
        household::Timestamp, task::test_data::completion, task_draft::test_data::task_entry,
        visibility::Visibility,
    };

    #[test]
    fn completions_stay_in_order_and_go_by_number() {
        let done = [1, 2, 3].map(|number| completion(number, date(2026, 12, 25)));
        let mut task = task_entry(1, Visibility::Shared).task;
        for index in [1, 2, 0] {
            task = TaskUpdate::complete(task, done[index]);
        }
        assert_eq!(task.completions, done);
        let task = TaskUpdate::reopen(task, 2);
        assert_eq!(task.completions, [done[0], done[2]]);
    }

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
