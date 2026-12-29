//! Who takes care of a task.

use crate::{
    household::{AssignmentId, MemberId},
    responsibility::PartOwner,
    task_draft::{AssignmentScope, TaskEntry},
    task_occurrence::TaskOccurrence,
};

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

    /// Another one with every choice of whoever takes care of it, so that an offer
    /// does not come back to life with the one who made it.
    pub fn find_assignment_id(
        occurrence: &TaskOccurrence,
        scope: AssignmentScope,
    ) -> Option<AssignmentId> {
        let task = &occurrence.entry.task;
        let once = task.substitute.filter(|substitute| {
            scope == AssignmentScope::OnlyThisTime && substitute.number == occurrence.number
        });
        if let Some(substitute) = once {
            return substitute.assignment_id;
        }
        match task.responsibility_id {
            Some(_) => {
                let responsibility = occurrence.entry.responsibility.as_ref();
                responsibility.map(|one| one.owners.assignment_id)
            }
            None => task.assignment_id,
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
