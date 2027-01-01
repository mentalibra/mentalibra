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
    /// A private task always belongs to whoever creates it, and to no
    /// responsibility.
    pub fn create(
        draft: TaskDraft,
        due: Option<TaskDue>,
        creator: MemberId,
        task_id: TaskId,
        local_time: &LocalTime,
    ) -> TaskEntry {
        let (responsibility_id, assignee) = match draft.visibility {
            Visibility::Shared if draft.responsibility_id.is_some() => {
                (draft.responsibility_id, None)
            }
            Visibility::Shared => (None, draft.assignee),
            Visibility::Private => (None, Some(creator)),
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
                responsibility_id,
                assignment_id: None,
            },
            visibility: draft.visibility,
            has_unreadable_due: false,
            responsibility: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use jiff::civil::date;

    use super::*;
    use crate::{
        household::{ResponsibilityId, Timestamp},
        task::test_data::once,
    };

    const ALEX: MemberId = MemberId::from_bytes([1; 16]);
    const ROBIN: MemberId = MemberId::from_bytes([2; 16]);
    const MIA: MemberId = MemberId::from_bytes([3; 16]);
    const TASK: TaskId = TaskId::from_bytes([9; 16]);

    fn draft(visibility: Visibility, assignee: Option<MemberId>) -> TaskDraft {
        TaskDraft {
            title: "Buy shoes".into(),
            visibility,
            responsibility_id: None,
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
                        responsibility_id: None,
                        assignment_id: None,
                    },
                    visibility: Visibility::Shared,
                    has_unreadable_due: false,
                    responsibility: None,
                }
            );
        }
    }

    #[test]
    fn a_task_of_a_responsibility_is_assigned_with_it() {
        let shoes = Some(ResponsibilityId::from_bytes([4; 16]));
        for visibility in [Visibility::Shared, Visibility::Private] {
            let task = create(TaskDraft {
                responsibility_id: shoes,
                ..draft(visibility, Some(ROBIN))
            })
            .task;
            let expected = match visibility {
                Visibility::Shared => (shoes, None),
                Visibility::Private => (None, Some(ALEX)),
            };
            assert_eq!((task.responsibility_id, task.assignee), expected);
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
