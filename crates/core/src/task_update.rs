//! Changing a task.

use crate::{
    household::MemberId,
    local_time::LocalTime,
    task::{Completion, DueTime, Substitute, Task, TaskDue},
    task_draft::{AssignmentScope, TaskAssignment, TaskDueDraft, TaskEdit, TaskEntry},
    task_occurrence::TaskOccurrence,
    time_zone_conversion::TimeZoneConversion,
    visibility::Visibility,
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

    /// Brings in what differs between the two drafts. Everything else stays as
    /// it is by now. A private task is always mine.
    pub fn apply(
        occurrence: &TaskOccurrence,
        edit: &TaskEdit,
        me: MemberId,
        local_time: &LocalTime,
    ) -> TaskEntry {
        let TaskEdit { before, after, .. } = edit;
        let TaskEntry {
            mut task,
            visibility,
            has_unreadable_due,
        } = occurrence.entry.clone();
        if before.title != after.title {
            task.title.clone_from(&after.title);
        }
        task.person_ids
            .retain(|id| !before.person_ids.contains(id) || after.person_ids.contains(id));
        let mut added = after.person_ids.clone();
        added.retain(|id| !before.person_ids.contains(id));
        task.person_ids.extend(added);
        let has_new_due = before.due != after.due;
        if has_new_due {
            // Without a date the task still has to know what was done of it.
            let is_undated = after.due.is_none() && occurrence.number > 1;
            task.open_number = is_undated.then_some(occurrence.number);
            task.due = (after.due).map(|due| move_due(occurrence, due, local_time));
        }
        let has_new_assignee = before.assignee != after.assignee || visibility != after.visibility;
        if after.visibility == Visibility::Private || has_new_assignee {
            task.assignee = match after.visibility {
                Visibility::Private => Some(me),
                Visibility::Shared => after.assignee,
            };
            task.substitute = None;
        }
        TaskEntry {
            task,
            visibility: after.visibility,
            has_unreadable_due: has_unreadable_due && !has_new_due,
        }
    }

    /// For good this also ends what was agreed on for one time only.
    pub fn assign(task: Task, assignment: TaskAssignment) -> Task {
        let TaskAssignment {
            number,
            assignee,
            scope,
        } = assignment;
        match scope {
            AssignmentScope::OnlyThisTime => Task {
                substitute: (assignee != task.assignee).then_some(Substitute { number, assignee }),
                ..task
            },
            AssignmentScope::FromNowOn => Task {
                assignee,
                substitute: None,
                ..task
            },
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

/// Moves this one occurrence. The rhythm goes on as if it had not been moved,
/// and in the time zone it was made for.
fn move_due(occurrence: &TaskOccurrence, due: TaskDueDraft, local_time: &LocalTime) -> TaskDue {
    let old = occurrence.entry.task.due.as_ref();
    let mut moved = TaskDue {
        number: occurrence.number,
        date: due.date,
        rhythm_date: due.date,
        time: due.time.map(|time| DueTime {
            time,
            time_zone: local_time.time_zone.clone(),
        }),
        recurrence: old.and_then(|old| old.recurrence.clone()),
    };
    let Some(old) = old.filter(|old| old.recurrence.is_some()) else {
        return moved;
    };
    moved.rhythm_date = if old.number == occurrence.number {
        old.rhythm_date
    } else {
        occurrence.date.unwrap_or(due.date)
    };
    let zones = moved.time.as_mut().zip(old.time.as_ref());
    if let Some((time, old)) = zones
        && let Ok(there) = TimeZoneConversion::to_local(due.date, time, &old.time_zone)
        && let Some(time_there) = there.time
    {
        moved.date = there.date;
        *time = DueTime {
            time: time_there,
            time_zone: old.time_zone.clone(),
        };
    }
    moved
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;

    use super::*;
    use crate::{
        household::Timestamp, task::test_data::completion, task_draft::test_data::task_entry,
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
    fn a_task_is_assigned_once_or_for_good() {
        const ALEX: Option<MemberId> = Some(MemberId::from_bytes([1; 16]));
        const ROBIN: Option<MemberId> = Some(MemberId::from_bytes([2; 16]));
        let assign = |task, assignee, scope| {
            let assignment = TaskAssignment {
                number: 3,
                assignee,
                scope,
            };
            let task = TaskUpdate::assign(task, assignment);
            (
                task.assignee,
                task.substitute.map(|once| (once.number, once.assignee)),
            )
        };
        let mut task = task_entry(1, Visibility::Shared).task;
        task.assignee = ALEX;
        for (assignee, substitute) in [
            (ROBIN, Some((3, ROBIN))),
            (None, Some((3, None))),
            (ALEX, None),
        ] {
            let assigned = assign(task.clone(), assignee, AssignmentScope::OnlyThisTime);
            assert_eq!(assigned, (ALEX, substitute));
        }
        task.substitute = Some(Substitute {
            number: 3,
            assignee: None,
        });
        let assigned = assign(task.clone(), ALEX, AssignmentScope::OnlyThisTime);
        assert_eq!(assigned, (ALEX, None));
        let assigned = assign(task, ROBIN, AssignmentScope::FromNowOn);
        assert_eq!(assigned, (ROBIN, None));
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
