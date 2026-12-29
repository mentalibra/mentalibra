//! Changing a task.

use jiff::civil::Date;

use crate::{
    due_factory::DueFactory,
    household::{AssignmentId, MemberId},
    local_time::LocalTime,
    task::{Completion, DueTime, Recurrence, RecurrenceProblem, Substitute, Task, TaskDue},
    task_assignees::TaskAssignees,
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
    /// it is by now. A private task is always mine and belongs to no
    /// responsibility. `assignment_id` was drawn for this edit.
    pub fn apply(
        occurrence: &TaskOccurrence,
        edit: &TaskEdit,
        me: MemberId,
        assignment_id: AssignmentId,
        local_time: &LocalTime,
    ) -> Result<TaskEntry, RecurrenceProblem> {
        let TaskEdit { before, after, .. } = edit;
        let TaskEntry {
            mut task,
            visibility,
            has_unreadable_due,
            responsibility,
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
            task.due = match &after.due {
                Some(due) => Some(change_due(
                    occurrence,
                    before.due.as_ref(),
                    due,
                    local_time,
                )?),
                None => None,
            };
        }
        let is_released = before.responsibility_id.is_some() && after.responsibility_id.is_none();
        let has_new_assignee = before.assignee != after.assignee || visibility != after.visibility;
        if after.visibility == Visibility::Private {
            task.responsibility_id = None;
            task.assignee = Some(me);
            task.assignment_id = None;
            task.substitute = None;
        } else if before.responsibility_id != after.responsibility_id && !is_released {
            // Whoever does it for once still does.
            task.responsibility_id = after.responsibility_id;
            task.assignee = None;
            task.assignment_id = None;
        } else if is_released || (task.responsibility_id.is_none() && has_new_assignee) {
            // An older app may not know yet that it belonged to something.
            // What it writes about the assignee must not count from now on.
            let must_hide_older = is_released || is_hidden_from_older(&task);
            task.responsibility_id = None;
            task.assignee = after.assignee;
            task.assignment_id = must_hide_older.then_some(assignment_id);
            task.substitute = None;
        }
        Ok(TaskEntry {
            task,
            // Read again with the next list.
            responsibility,
            visibility: after.visibility,
            has_unreadable_due: has_unreadable_due && !has_new_due,
        })
    }

    /// For good this also ends what was agreed on for one time only.
    /// `drawn` is the identifier for this assignment.
    pub fn assign(entry: TaskEntry, assignment: TaskAssignment, drawn: AssignmentId) -> Task {
        let TaskAssignment {
            number,
            assignee,
            scope,
        } = assignment;
        let regular = TaskAssignees::find_regular(&entry);
        let task = entry.task;
        let assignment_id = is_hidden_from_older(&task).then_some(drawn);
        match scope {
            AssignmentScope::OnlyThisTime => Task {
                substitute: (assignee != regular).then_some(Substitute {
                    number,
                    assignee,
                    assignment_id,
                }),
                ..task
            },
            AssignmentScope::FromNowOn => Task {
                assignee,
                assignment_id,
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

/// Whether older apps have no say any more in who takes care of the task.
/// Everything else stays as they know it, so that they can go on.
fn is_hidden_from_older(task: &Task) -> bool {
    task.responsibility_id.is_some() || task.assignment_id.is_some()
}

/// With the rhythm it had, only this occurrence moves. Another rhythm begins
/// anew on the day that was typed. What was done before stays.
fn change_due(
    occurrence: &TaskOccurrence,
    before: Option<&TaskDueDraft>,
    after: &TaskDueDraft,
    local_time: &LocalTime,
) -> Result<TaskDue, RecurrenceProblem> {
    let old = occurrence.entry.task.due.as_ref();
    let before = before.filter(|before| before.rhythm == after.rhythm);
    match old.and_then(|old| Some((before?, old, old.recurrence.as_ref()?))) {
        Some((before, old, recurrence)) => {
            let has_new_time = before.time != after.time;
            let mut due = move_due(occurrence, old, recurrence, after, local_time);
            // Between two places the hour can differ by the season. The
            // following ones must not take that over.
            if let Some(time) = old.time.as_ref().filter(|_| !has_new_time) {
                let date = find_date_there(due.date, time, after.date, local_time);
                due.date = date.unwrap_or(due.date);
                due.time = Some(time.clone());
            }
            Ok(due)
        }
        _ => DueFactory::create(after, occurrence.number, local_time),
    }
}

/// The day in the time zone of `time` on which it is `date` here at that time,
/// close to `nearby`. `None` if the clock change left that day out.
fn find_date_there(
    nearby: Date,
    time: &DueTime,
    date: Date,
    local_time: &LocalTime,
) -> Option<Date> {
    let candidates = [
        Some(nearby),
        nearby.tomorrow().ok(),
        nearby.yesterday().ok(),
    ];
    candidates.into_iter().flatten().find(|there| {
        TimeZoneConversion::to_local(*there, time, &local_time.time_zone)
            .is_ok_and(|here| here.date == date)
    })
}

/// The rhythm goes on as if nothing had been moved, and in the time zone it
/// was made for.
fn move_due(
    occurrence: &TaskOccurrence,
    old: &TaskDue,
    recurrence: &Recurrence,
    moved_to: &TaskDueDraft,
    local_time: &LocalTime,
) -> TaskDue {
    let mut date = moved_to.date;
    let mut time = moved_to.time.map(|time| DueTime {
        time,
        time_zone: local_time.time_zone.clone(),
    });
    if let Some((here, old)) = time.as_mut().zip(old.time.as_ref())
        && let Ok(there) = TimeZoneConversion::to_local(date, here, &old.time_zone)
        && let Some(time_there) = there.time
    {
        date = there.date;
        *here = DueTime {
            time: time_there,
            time_zone: old.time_zone.clone(),
        };
    }
    let is_moved_again = old.number == occurrence.number;
    let by_rhythm = occurrence.date.filter(|_| !is_moved_again);
    TaskDue {
        number: occurrence.number,
        date,
        rhythm_date: by_rhythm.unwrap_or(old.rhythm_date),
        time,
        recurrence: Some(recurrence.clone()),
    }
}

#[cfg(test)]
mod tests {
    use std::{collections::BTreeSet, num::NonZeroU16};

    use jiff::civil::{Weekday, date, time};

    use super::*;
    use crate::{
        household::{ResponsibilityId, Timestamp},
        responsibility::{
            PartOwner, Responsibility,
            test_data::{owners, shoes},
        },
        task::{
            Rhythm,
            test_data::{completion, once},
        },
        task_draft::{RhythmDraft, TaskDraft, test_data::task_entry},
        task_occurrences::TaskOccurrences,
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
            let entry = TaskEntry {
                task,
                ..task_entry(1, Visibility::Shared)
            };
            let task = TaskUpdate::assign(entry, assignment, DRAWN);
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
            assignment_id: None,
        });
        let assigned = assign(task.clone(), ALEX, AssignmentScope::OnlyThisTime);
        assert_eq!(assigned, (ALEX, None));
        let assigned = assign(task, ROBIN, AssignmentScope::FromNowOn);
        assert_eq!(assigned, (ROBIN, None));
    }

    #[test]
    fn a_task_that_once_followed_a_responsibility_stays_hidden_from_older_apps() {
        for (before, after) in [
            (None, None),
            (Some(AssignmentId::from_bytes([8; 16])), Some(DRAWN)),
        ] {
            let mut entry = task_entry(1, Visibility::Shared);
            entry.task.assignment_id = before;
            let assignment = TaskAssignment {
                number: 1,
                assignee: Some(ME),
                scope: AssignmentScope::FromNowOn,
            };
            let assigned = TaskUpdate::assign(entry, assignment, DRAWN);
            assert_eq!(assigned.assignment_id, after);
        }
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

    const ME: MemberId = MemberId::from_bytes([1; 16]);
    const ROBIN: MemberId = MemberId::from_bytes([2; 16]);
    const MIA: MemberId = MemberId::from_bytes([3; 16]);
    const KIM: MemberId = MemberId::from_bytes([4; 16]);
    const DAY: Date = date(2026, 12, 25);
    const DRAWN: AssignmentId = AssignmentId::from_bytes([3; 16]);
    const SHOES: Option<ResponsibilityId> = Some(ResponsibilityId::from_bytes([1; 16]));

    fn here(time_zone: &str) -> LocalTime {
        LocalTime {
            now: Timestamp { unix_millis: 9 },
            today: DAY,
            time_zone: time_zone.into(),
        }
    }

    /// What the form shows of a task.
    fn draft(entry: &TaskEntry, due: Option<TaskDueDraft>) -> TaskDraft {
        TaskDraft {
            title: entry.task.title.clone(),
            visibility: entry.visibility,
            responsibility_id: entry.task.responsibility_id,
            assignee: entry.task.assignee,
            person_ids: entry.task.person_ids.iter().copied().collect(),
            due,
        }
    }

    fn apply(entry: &TaskEntry, before: TaskDraft, after: TaskDraft, time_zone: &str) -> TaskEntry {
        let here = here(time_zone);
        let occurrence = TaskOccurrences::find(entry.clone(), &here);
        let edit = TaskEdit {
            number: occurrence.number,
            before,
            after,
        };
        TaskUpdate::apply(&occurrence, &edit, ME, DRAWN, &here).unwrap()
    }

    #[test]
    fn only_what_was_touched_changes() {
        let mut entry = task_entry(1, Visibility::Shared);
        entry.has_unreadable_due = true;
        entry.task.assignee = Some(ROBIN);
        entry.task.substitute = Some(Substitute {
            number: 1,
            assignee: None,
            assignment_id: None,
        });
        entry.task.person_ids = BTreeSet::from([ROBIN, MIA]);
        let before = draft(&entry, None);
        // Meanwhile somebody else changed everything.
        entry.task.title = "Theirs".into();
        entry.task.person_ids = BTreeSet::from([MIA, KIM]);
        assert_eq!(apply(&entry, before.clone(), before.clone(), "UTC"), entry);

        let after = TaskDraft {
            title: "Mine".into(),
            person_ids: vec![ROBIN, ME],
            ..before.clone()
        };
        let changed = apply(&entry, before.clone(), after, "UTC");
        assert_eq!(changed.task.title, "Mine");
        assert_eq!(changed.task.person_ids, BTreeSet::from([KIM, ME]));
        assert_eq!(changed.task.substitute, entry.task.substitute);
        assert!(changed.has_unreadable_due);

        let after = TaskDraft {
            assignee: Some(KIM),
            due: Some(day(DAY, None)),
            ..before.clone()
        };
        let changed = apply(&entry, before, after, "UTC");
        assert_eq!(changed.task.assignee, Some(KIM));
        assert_eq!(changed.task.substitute, None);
        assert_eq!(changed.task.due, Some(once(DAY)));
        assert!(!changed.has_unreadable_due);
    }

    #[test]
    fn a_private_task_is_mine_and_a_shared_one_of_whom_was_chosen() {
        let mut entry = task_entry(1, Visibility::Shared);
        entry.task.substitute = Some(Substitute {
            number: 1,
            assignee: None,
            assignment_id: None,
        });
        let shared = draft(&entry, None);
        let private = TaskDraft {
            visibility: Visibility::Private,
            ..shared.clone()
        };
        let hidden = apply(&entry, shared.clone(), private.clone(), "UTC");
        assert_eq!(hidden.visibility, Visibility::Private);
        assert_eq!(hidden.task.assignee, Some(ME));
        assert_eq!(hidden.task.substitute, None);
        let shown = apply(&hidden, private, shared, "UTC");
        assert_eq!(shown.visibility, Visibility::Shared);
        assert_eq!(shown.task.assignee, None);
    }

    /// My task, which Robin does this time.
    fn substituted(assignment_id: Option<AssignmentId>) -> TaskEntry {
        let mut entry = task_entry(1, Visibility::Shared);
        entry.task.assignee = Some(ME);
        entry.task.assignment_id = assignment_id;
        entry.task.substitute = Some(Substitute {
            number: 1,
            assignee: Some(ROBIN),
            assignment_id,
        });
        entry
    }

    fn linked() -> TaskEntry {
        let mut entry = substituted(None);
        entry.task.assignee = None;
        entry.task.responsibility_id = SHOES;
        entry.responsibility = Some(Responsibility {
            owners: owners(1, PartOwner::Nobody, PartOwner::Member(KIM)),
            ..shoes()
        });
        entry
    }

    #[test]
    fn a_responsibility_takes_the_task_over() {
        for assignment_id in [None, Some(DRAWN)] {
            let entry = substituted(assignment_id);
            let before = draft(&entry, None);
            let after = TaskDraft {
                responsibility_id: SHOES,
                ..before.clone()
            };
            let task = apply(&entry, before, after, "UTC").task;
            let expected = Task {
                responsibility_id: SHOES,
                assignee: None,
                assignment_id: None,
                ..entry.task
            };
            assert_eq!(task, expected, "Robin still does it this time");
        }
    }

    #[test]
    fn a_task_leaves_its_responsibility() {
        let entry = linked();
        let before = draft(&entry, None);
        for assignee in [Some(KIM), None] {
            let after = TaskDraft {
                responsibility_id: None,
                assignee,
                ..before.clone()
            };
            let task = apply(&entry, before.clone(), after, "UTC").task;
            let expected = Task {
                responsibility_id: None,
                assignee,
                assignment_id: Some(DRAWN),
                substitute: None,
                ..entry.task.clone()
            };
            assert_eq!(task, expected);
        }
        let after = TaskDraft {
            visibility: Visibility::Private,
            ..before.clone()
        };
        let task = apply(&entry, before.clone(), after, "UTC").task;
        assert_eq!((task.responsibility_id, task.assignee), (None, Some(ME)));
        let after = TaskDraft {
            title: "Boots".into(),
            assignee: Some(KIM),
            ..before.clone()
        };
        let task = apply(&entry, before, after, "UTC").task;
        assert_eq!((task.responsibility_id, task.assignee), (SHOES, None));
    }

    #[test]
    fn an_edit_that_chooses_somebody_draws_no_needless_identifier() {
        for (old, new) in [
            (None, None),
            (Some(AssignmentId::from_bytes([8; 16])), Some(DRAWN)),
        ] {
            let entry = substituted(old);
            let before = draft(&entry, None);
            let after = TaskDraft {
                assignee: Some(KIM),
                ..before.clone()
            };
            let task = apply(&entry, before, after, "UTC").task;
            assert_eq!((task.assignee, task.assignment_id), (Some(KIM), new));
        }
    }

    #[test]
    fn somebody_helps_out_with_a_responsibility() {
        let assign = |entry, assignee| {
            let assignment = TaskAssignment {
                number: 1,
                assignee,
                scope: AssignmentScope::OnlyThisTime,
            };
            TaskUpdate::assign(entry, assignment, DRAWN)
        };
        for assignee in [Some(ROBIN), None] {
            let substitute = Some(Substitute {
                number: 1,
                assignee,
                assignment_id: Some(DRAWN),
            });
            let entry = linked();
            let expected = Task {
                substitute,
                ..entry.task.clone()
            };
            let task = assign(entry.clone(), assignee);
            assert_eq!(task, expected);
            // Chosen once more, it is still the same person.
            assert_eq!(assign(TaskEntry { task, ..entry }, assignee), expected);
        }
        assert_eq!(assign(linked(), Some(KIM)).substitute, None, "as usual");
    }

    fn day(date: Date, rhythm: Option<Rhythm>) -> TaskDueDraft {
        TaskDueDraft {
            date,
            time: None,
            rhythm: rhythm.map(|rhythm| RhythmDraft { every: 1, rhythm }),
        }
    }

    /// Monthly on the last day, the first one done on time.
    fn second_of_monthly(time: Option<DueTime>) -> TaskEntry {
        let mut entry = task_entry(1, Visibility::Shared);
        let start = date(2027, 1, 31);
        entry.task.due = Some(TaskDue {
            time,
            recurrence: Some(Recurrence {
                start,
                every: NonZeroU16::MIN,
                rhythm: Rhythm::Months,
            }),
            ..once(start)
        });
        entry.task.completions = vec![completion(1, start)];
        entry
    }

    fn change(entry: &TaskEntry, before: TaskDueDraft, after: Option<TaskDueDraft>) -> TaskEntry {
        let (before, after) = (draft(entry, Some(before)), draft(entry, after));
        apply(entry, before, after, "Europe/Berlin")
    }

    #[test]
    fn a_new_date_moves_only_this_occurrence() {
        let entry = second_of_monthly(None);
        let monthly = |date| day(date, Some(Rhythm::Months));
        let by_rhythm = date(2027, 2, 28);
        let earlier = date(2027, 2, 26);
        let moved = change(&entry, monthly(by_rhythm), Some(monthly(earlier)));
        let due = moved.task.due.as_ref().unwrap();
        assert_eq!(
            (due.number, due.date, due.rhythm_date),
            (2, earlier, by_rhythm)
        );
        assert_eq!(due.recurrence, entry.task.due.as_ref().unwrap().recurrence);
        assert_eq!(moved.task.completions, entry.task.completions);
        // Moved again, the day it has by its rhythm is still known.
        let later = date(2027, 3, 2);
        let again = change(&moved, monthly(earlier), Some(monthly(later)));
        let due = again.task.due.unwrap();
        assert_eq!(
            (due.number, due.date, due.rhythm_date),
            (2, later, by_rhythm)
        );
    }

    #[test]
    fn a_moved_occurrence_stays_in_the_time_zone_of_the_rhythm() {
        let at = |hour| time(hour, 0, 0, 0);
        let entry = second_of_monthly(Some(DueTime {
            time: at(20),
            time_zone: "America/Los_Angeles".into(),
        }));
        // Here it is the next morning.
        let draft = |date, hour| TaskDueDraft {
            time: Some(at(hour)),
            ..day(date, Some(Rhythm::Months))
        };
        let shown = draft(date(2027, 3, 1), 5);
        let moved = change(&entry, shown.clone(), Some(draft(date(2027, 3, 3), 6)));
        let due = moved.task.due.unwrap();
        assert_eq!(due.date, date(2027, 3, 2));
        assert_eq!(due.rhythm_date, date(2027, 2, 28));
        let time = due.time.unwrap();
        assert_eq!(time.time, at(21));
        assert_eq!(time.time_zone, "America/Los_Angeles");
        // Between the two places the hour differs in these weeks only. The
        // ones after that must not take it over.
        let later = change(&entry, shown.clone(), Some(draft(date(2027, 3, 17), 5)));
        let due = later.task.due.unwrap();
        assert_eq!(due.date, date(2027, 3, 16));
        assert_eq!(due.time.unwrap().time, at(20));
        // Without a time there is nothing to convert.
        let mut untimed = shown.clone();
        untimed.time = None;
        let due = change(&entry, shown, Some(untimed)).task.due.unwrap();
        assert_eq!((due.date, due.time), (date(2027, 3, 1), None));
    }

    #[test]
    fn a_moved_occurrence_shows_the_day_that_was_typed() {
        // In these weeks the two places are an hour closer than usual, and at
        // the same time there it is another day here.
        let day_in_march = |day_of_month| date(2027, 3, day_of_month);
        for (there, time_there, here, time_here, expected) in [
            (
                "America/Los_Angeles",
                (15, 30),
                "Europe/Berlin",
                (0, 30),
                17,
            ),
            (
                "Europe/Berlin",
                (8, 30),
                "America/Los_Angeles",
                (23, 30),
                17,
            ),
        ] {
            let at = |(hour, minute)| time(hour, minute, 0, 0);
            let entry = second_of_monthly(Some(DueTime {
                time: at(time_there),
                time_zone: there.into(),
            }));
            let typed = |date| TaskDueDraft {
                time: Some(at(time_here)),
                ..day(date, Some(Rhythm::Months))
            };
            let move_to = |day| {
                let before = draft(&entry, Some(typed(day_in_march(1))));
                let after = draft(&entry, Some(typed(day_in_march(day))));
                apply(&entry, before, after, here).task.due.unwrap()
            };
            let due = move_to(17);
            let shown = TimeZoneConversion::to_local(due.date, due.time.as_ref().unwrap(), here);
            assert_eq!(shown.unwrap().date, day_in_march(17));
            assert_eq!(due.date, day_in_march(expected));
            assert_eq!(due.time.unwrap().time, at(time_there));
            // On the day of the clock change itself that is not always
            // possible. The rhythm keeps its time even then.
            let due = move_to(14);
            assert_eq!(due.time.unwrap().time, at(time_there));
        }
    }

    #[test]
    fn another_rhythm_begins_anew_and_what_was_done_stays() {
        let entry = second_of_monthly(None);
        let before = day(date(2027, 2, 28), Some(Rhythm::Months));
        let start = date(2027, 3, 1);
        let changed = change(&entry, before.clone(), Some(day(start, Some(Rhythm::Days))));
        let due = changed.task.due.as_ref().unwrap();
        assert_eq!((due.number, due.date, due.rhythm_date), (2, start, start));
        assert_eq!(due.recurrence.as_ref().unwrap().rhythm, Rhythm::Days);
        assert_eq!(changed.task.completions, entry.task.completions);

        let once = change(&entry, before, Some(day(start, None)));
        let due = once.task.due.as_ref().unwrap();
        assert_eq!((due.number, due.date), (2, start));
        assert_eq!(due.recurrence, None);
        // Now it comes back again.
        let weekly = change(
            &once,
            day(start, None),
            Some(day(start, Some(Rhythm::Years))),
        );
        assert_eq!(weekly.task.due.unwrap().number, 2);
    }

    #[test]
    fn without_a_date_a_recurring_task_is_open_once_more() {
        let entry = second_of_monthly(None);
        let before = day(date(2027, 2, 28), Some(Rhythm::Months));
        let undated = change(&entry, before, None);
        assert_eq!(undated.task.due, None);
        let find = |entry: &TaskEntry| TaskOccurrences::find(entry.clone(), &here("UTC"));
        let open = find(&undated);
        assert_eq!(
            (open.number, open.is_done, open.can_reopen),
            (2, false, false)
        );
        let mut done = undated.clone();
        done.task.completions.push(completion(2, DAY));
        let found = find(&done);
        assert_eq!(
            (found.number, found.is_done, found.can_reopen),
            (2, true, true)
        );
        // With a date again it needs no other memory.
        let (before, after) = (draft(&undated, None), draft(&undated, Some(day(DAY, None))));
        let dated = apply(&undated, before, after, "UTC").task;
        assert_eq!(dated.open_number, None);
        assert_eq!(dated.due.unwrap().number, 2);
        // The first one is where every task begins.
        let mut first = task_entry(1, Visibility::Shared);
        first.task.due = Some(once(DAY));
        let first = change(&first, day(DAY, None), None);
        assert_eq!(first.task.open_number, None);
    }

    #[test]
    fn a_first_date_after_the_end_of_the_calendar_is_refused() {
        let entry = task_entry(1, Visibility::Shared);
        let here = here("UTC");
        let mondays = Rhythm::Weeks {
            weekdays: vec![Weekday::Monday],
        };
        let edit = TaskEdit {
            number: 1,
            before: draft(&entry, None),
            after: draft(&entry, Some(day(Date::MAX, Some(mondays)))),
        };
        let occurrence = TaskOccurrences::find(entry, &here);
        let refused = TaskUpdate::apply(&occurrence, &edit, ME, DRAWN, &here);
        assert_eq!(refused, Err(RecurrenceProblem::EndOfCalendar));
    }
}
