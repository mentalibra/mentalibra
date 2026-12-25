//! Finding tasks among those of all open areas.

use std::collections::BTreeSet;

use crate::{household::TaskId, task_draft::TaskEntry, visibility::Visibility};

/// Looks through the tasks of several areas.
#[derive(Debug)]
pub struct TaskEntries;

impl TaskEntries {
    pub fn find(entries: Vec<TaskEntry>, task_id: TaskId) -> Option<TaskEntry> {
        let mut entries = entries.into_iter();
        entries.find(|entry| entry.task.task_id == task_id)
    }

    /// Keeps each task once, and the private version of one that is in two
    /// areas. That happens if the app was closed while it moved a task, or if
    /// another device copied the identifier.
    pub fn remove_duplicates(mut entries: Vec<TaskEntry>) -> Vec<TaskEntry> {
        let private: BTreeSet<TaskId> = entries
            .iter()
            .filter(|entry| entry.visibility == Visibility::Private)
            .map(|entry| entry.task.task_id)
            .collect();
        entries.retain(|entry| {
            entry.visibility == Visibility::Private || !private.contains(&entry.task.task_id)
        });
        entries
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::task_draft::test_data::task_entry;

    #[test]
    fn a_task_is_found_by_its_identifier() {
        let entries = [1, 2].map(|number| task_entry(number, Visibility::Shared));
        let find = |number| {
            let task_id = TaskId::from_bytes([number; 16]);
            TaskEntries::find(entries.to_vec(), task_id)
        };
        assert_eq!(find(2), Some(entries[1].clone()));
        assert_eq!(find(3), None);
    }

    #[test]
    fn the_private_version_of_a_task_counts_wherever_it_is_in_the_list() {
        let shared = task_entry(1, Visibility::Shared);
        let private = task_entry(1, Visibility::Private);
        let other = task_entry(2, Visibility::Shared);
        let expected = [private.clone(), other.clone()];
        for entries in [
            [shared.clone(), private.clone(), other.clone()],
            [private, shared, other],
        ] {
            assert_eq!(TaskEntries::remove_duplicates(entries.to_vec()), expected);
        }
    }
}
