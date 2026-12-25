//! Creating a task.

use crate::{
    household::{MemberId, TaskId},
    local_time::LocalTime,
    task::{Task, TaskDue},
    task_draft::{TaskDraft, TaskEntry},
    visibility::Visibility,
};

/// Creates a task from a checked draft.
#[derive(Debug)]
pub struct TaskFactory;

impl TaskFactory {
    /// A private task always belongs to whoever creates it.
    pub fn create(
        draft: TaskDraft,
        due: Option<TaskDue>,
        creator: MemberId,
        task_id: TaskId,
        local_time: &LocalTime,
    ) -> TaskEntry {
        let assignee = match draft.visibility {
            Visibility::Shared => draft.assignee,
            Visibility::Private => Some(creator),
        };
        TaskEntry {
            task: Task {
                task_id,
                title: draft.title,
                assignee,
                person_ids: draft.person_ids.into_iter().collect(),
                due,
                completions: Vec::new(),
                created_at: local_time.now,
                trashed_at: None,
                substitute: None,
                open_number: None,
            },
            visibility: draft.visibility,
            has_unreadable_due: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use jiff::civil::date;

    use super::*;
    use crate::{household::Timestamp, task::test_data::once};

    const ALEX: MemberId = MemberId::from_bytes([1; 16]);
    const ROBIN: MemberId = MemberId::from_bytes([2; 16]);
    const MIA: MemberId = MemberId::from_bytes([3; 16]);
    const TASK: TaskId = TaskId::from_bytes([9; 16]);

    fn draft(visibility: Visibility, assignee: Option<MemberId>) -> TaskDraft {
        TaskDraft {
            title: "Buy shoes".into(),
            visibility,
            assignee,
            person_ids: vec![MIA, ROBIN, MIA],
            due: None,
        }
    }

    fn due() -> Option<TaskDue> {
        Some(once(date(2026, 12, 31)))
    }

    fn create(draft: TaskDraft) -> TaskEntry {
        let local_time = LocalTime {
            now: Timestamp { unix_millis: 5 },
            today: date(2026, 12, 25),
            time_zone: "Europe/Berlin".into(),
        };
        TaskFactory::create(draft, due(), ALEX, TASK, &local_time)
    }

    #[test]
    fn a_shared_task_is_kept_as_typed() {
        for assignee in [Some(ROBIN), None] {
            assert_eq!(
                create(draft(Visibility::Shared, assignee)),
                TaskEntry {
                    task: Task {
                        task_id: TASK,
                        title: "Buy shoes".into(),
                        assignee,
                        person_ids: BTreeSet::from([ROBIN, MIA]),
                        due: due(),
                        completions: Vec::new(),
                        created_at: Timestamp { unix_millis: 5 },
                        trashed_at: None,
                        substitute: None,
                        open_number: None,
                    },
                    visibility: Visibility::Shared,
                    has_unreadable_due: false,
                }
            );
        }
    }

    #[test]
    fn a_private_task_belongs_to_whoever_creates_it() {
        for assignee in [Some(ROBIN), None] {
            let entry = create(draft(Visibility::Private, assignee));
            assert_eq!(entry.task.assignee, Some(ALEX));
            assert_eq!(entry.visibility, Visibility::Private);
        }
    }
}
