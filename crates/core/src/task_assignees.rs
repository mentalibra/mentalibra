//! Who takes care of a task.

use crate::{household::MemberId, responsibility::PartOwner, task_draft::TaskEntry};

/// Works out who takes care of a task. Nothing of it is stored: a
/// responsibility that is handed over takes its tasks along in one step.
#[derive(Debug)]
pub struct TaskAssignees;

impl TaskAssignees {
    /// Whoever does it unless somebody else does for once: with a
    /// responsibility whoever does what belongs to it, and nobody if that
    /// cannot be read.
    pub fn find_regular(entry: &TaskEntry) -> Option<MemberId> {
        if entry.task.responsibility_id.is_none() {
            return entry.task.assignee;
        }
        match entry.responsibility.as_ref()?.owners.doing {
            PartOwner::Member(member_id) => Some(member_id),
            PartOwner::Mentalibra | PartOwner::Nobody => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        reminder::test_data::{ME, PARTNER},
        responsibility::{
            Responsibility,
            test_data::{owners, shoes},
        },
        task_draft::test_data::task_entry,
        visibility::Visibility,
    };

    #[test]
    fn whoever_does_the_responsibility_does_its_tasks() {
        let mut entry = task_entry(1, Visibility::Shared);
        entry.task.assignee = Some(ME);
        assert_eq!(TaskAssignees::find_regular(&entry), Some(ME));
        entry.task.responsibility_id = Some(shoes().responsibility_id);
        assert_eq!(TaskAssignees::find_regular(&entry), None, "unknown");
        for (doing, expected) in [
            (PartOwner::Member(PARTNER), Some(PARTNER)),
            (PartOwner::Mentalibra, None),
            (PartOwner::Nobody, None),
        ] {
            entry.responsibility = Some(Responsibility {
                owners: owners(1, PartOwner::Member(ME), doing),
                ..shoes()
            });
            assert_eq!(TaskAssignees::find_regular(&entry), expected);
        }
    }
}
