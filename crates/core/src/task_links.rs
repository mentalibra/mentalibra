//! Brings tasks together with the responsibilities they belong to.

use std::collections::BTreeMap;

use crate::{responsibility::Responsibility, task_draft::TaskEntry};

/// Attaches its responsibility to each task, only for reading.
#[derive(Debug)]
pub struct TaskLinks;

impl TaskLinks {
    /// Leaves out the tasks whose responsibility is in the trash: they come
    /// back with it.
    pub fn resolve(entries: Vec<TaskEntry>, responsibilities: &[Responsibility]) -> Vec<TaskEntry> {
        let known: BTreeMap<_, _> = responsibilities
            .iter()
            .map(|one| (one.responsibility_id, one))
            .collect();
        let find = |entry: &TaskEntry| known.get(&entry.task.responsibility_id?).copied();
        let entries = entries.into_iter().map(|entry| TaskEntry {
            responsibility: find(&entry).cloned(),
            ..entry
        });
        let is_trashed = |one: &Responsibility| one.trashed_at.is_some();
        entries
            .filter(|entry| !entry.responsibility.as_ref().is_some_and(is_trashed))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        household::{ResponsibilityId, Timestamp},
        responsibility::test_data::shoes,
        task_draft::test_data::task_entry,
        visibility::Visibility,
    };

    fn linked(number: u8, responsibility: u8) -> TaskEntry {
        let mut entry = task_entry(number, Visibility::Shared);
        let responsibility_id = ResponsibilityId::from_bytes([responsibility; 16]);
        entry.task.responsibility_id = Some(responsibility_id);
        entry
    }

    #[test]
    fn each_shared_task_gets_its_responsibility() {
        let entries = vec![
            linked(1, 1),
            linked(2, 9),
            task_entry(4, Visibility::Shared),
        ];
        let mut expected = entries.clone();
        expected[0].responsibility = Some(shoes());
        assert_eq!(TaskLinks::resolve(entries, &[shoes()]), expected);
    }

    #[test]
    fn tasks_follow_into_the_trash_and_back() {
        let trashed = Responsibility {
            trashed_at: Some(Timestamp { unix_millis: 5 }),
            ..shoes()
        };
        let entries = vec![linked(1, 1), linked(3, 9)];
        let left = TaskLinks::resolve(entries.clone(), &[trashed]);
        assert_eq!(left, entries[1..]);
        assert_eq!(TaskLinks::resolve(entries, &[shoes()]).len(), 2);
    }
}
