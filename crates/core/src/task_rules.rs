//! Rules for tasks.

use std::collections::BTreeSet;

use crate::{
    household::MemberId,
    task::Rhythm,
    task_assignees::TaskAssignees,
    task_draft::{
        AssignmentScope, EditProblem, EditStep, RhythmDraft, TaskAssignment, TaskDraft, TaskEdit,
        TaskProblem,
    },
    task_occurrence::TaskOccurrence,
    visibility::Visibility,
};

/// Most characters of a title.
const MAX_TITLE_CHARS: usize = 200;

/// Whoever types more has slipped.
pub(crate) const MAX_EVERY: u16 = 999;

/// Decides what may be saved as a task.
#[derive(Debug)]
pub struct TaskRules;

impl TaskRules {
    /// What is wrong with the draft, if anything is.
    pub fn check(draft: &TaskDraft) -> Result<(), TaskProblem> {
        if draft.title.trim().is_empty() {
            Err(TaskProblem::TitleMissing)
        } else if draft.title.chars().count() > MAX_TITLE_CHARS {
            Err(TaskProblem::TitleTooLong)
        } else {
            let rhythm = draft.due.as_ref().and_then(|due| due.rhythm.as_ref());
            rhythm.map_or(Ok(()), check_rhythm)
        }
    }

    /// What is left to do about an edit, or what is in the way. `current` is what the
    /// form would show now, `others` are the members except me.
    ///
    /// Whoever changes the date or shares a task must have seen what it is by
    /// now: otherwise the one change would undo another, and the other one
    /// would show the family something that was never meant for it.
    pub fn check_edit(
        occurrence: &TaskOccurrence,
        edit: &TaskEdit,
        current: &TaskDraft,
        others: &BTreeSet<MemberId>,
    ) -> Result<EditStep, EditProblem> {
        let TaskEdit {
            number,
            before,
            after,
        } = edit;
        Self::check(after).map_err(EditProblem::Invalid)?;
        let entry = &occurrence.entry;
        // Nobody edits what is in the trash. A form from before must not share
        // it either.
        if entry.task.trashed_at.is_some() {
            return Err(EditProblem::OutOfDate);
        }
        // A date that was there and cannot be read by now is not the old one.
        let is_lost = entry.has_unreadable_due && before.due.is_some() && before.due != after.due;
        let is_moved = before.visibility != after.visibility;
        if is_moved && entry.visibility == after.visibility {
            // The first try got that far. Whatever changed since then counts.
            let is_unchanged = is_same(current, after) && !is_lost;
            let step = is_unchanged.then_some(EditStep::AlreadyDone);
            return step.ok_or(EditProblem::OutOfDate);
        }
        let is_same_date = [&before.due, &after.due].contains(&&current.due)
            && occurrence.number == *number
            && !occurrence.is_done
            && !is_lost;
        // Whoever chose a person did not know that it belongs to something, or
        // to something else.
        let has_new_owner = before.assignee != after.assignee
            || before.responsibility_id != after.responsibility_id;
        let links = [before.responsibility_id, after.responsibility_id];
        let is_linked_elsewhere = !links.contains(&current.responsibility_id);
        let is_shared_now =
            entry.visibility == Visibility::Private && after.visibility == Visibility::Shared;
        if entry.visibility != before.visibility
            || (before.due != after.due && !is_same_date)
            || (is_shared_now && before != current)
            || (has_new_owner && is_linked_elsewhere)
        {
            return Err(EditProblem::OutOfDate);
        }
        if is_shared_now && entry.has_unreadable_due && after.due.is_none() {
            return Err(EditProblem::Invalid(TaskProblem::DateUnreadable));
        }
        let becomes_private = after.visibility == Visibility::Private;
        let assignees = [occurrence.assignee, TaskAssignees::find_regular(entry)];
        if becomes_private && assignees.iter().flatten().any(|id| others.contains(id)) {
            return Err(EditProblem::Invalid(TaskProblem::AssignedToSomeoneElse));
        }
        Ok(EditStep::Apply)
    }

    /// Whether somebody else can take care of this occurrence. A private task
    /// is always mine, and one that is done or out of date is nobody's. With
    /// a responsibility somebody else can only help out: for good, that is
    /// handed over.
    pub fn can_assign(occurrence: &TaskOccurrence, assignment: &TaskAssignment) -> bool {
        let is_linked = occurrence.entry.task.responsibility_id.is_some();
        occurrence.entry.visibility == Visibility::Shared
            && occurrence.number == assignment.number
            && !occurrence.is_done
            && !(is_linked && assignment.scope == AssignmentScope::FromNowOn)
    }
}

/// Whether the task is what the form said. A private one is always mine and
/// belongs to nothing, whatever the form said about that.
fn is_same(current: &TaskDraft, wanted: &TaskDraft) -> bool {
    let (responsibility_id, assignee) = match wanted.visibility {
        Visibility::Private => (current.responsibility_id, current.assignee),
        Visibility::Shared => (wanted.responsibility_id, wanted.assignee),
    };
    let wanted = TaskDraft {
        responsibility_id,
        assignee,
        ..wanted.clone()
    };
    *current == wanted
}

fn check_rhythm(rhythm: &RhythmDraft) -> Result<(), TaskProblem> {
    if !(1..=MAX_EVERY).contains(&rhythm.every) {
        return Err(TaskProblem::EveryOutOfRange);
    }
    match &rhythm.rhythm {
        Rhythm::Weeks { weekdays } if weekdays.is_empty() => Err(TaskProblem::NoWeekday),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use jiff::civil::{Weekday, date};

    use super::*;
    use crate::{
        household::{ResponsibilityId, Timestamp},
        responsibility::{
            PartOwner, Responsibility,
            test_data::{owners, shoes},
        },
        task_draft::{TaskDueDraft, test_data::task_entry},
    };

    fn check(title: &str) -> Result<(), TaskProblem> {
        TaskRules::check(&TaskDraft {
            title: title.into(),
            visibility: Visibility::Shared,
            responsibility_id: None,
            assignee: None,
            person_ids: Vec::new(),
            due: None,
        })
    }

    #[test]
    fn a_title_is_enough_and_needed() {
        assert_eq!(check("Buy shoes"), Ok(()));
        for title in ["", " \t"] {
            assert_eq!(check(title), Err(TaskProblem::TitleMissing));
        }
    }

    fn occurrence(visibility: Visibility, is_done: bool) -> TaskOccurrence {
        TaskOccurrence {
            entry: task_entry(1, visibility),
            number: 2,
            date: None,
            due: None,
            assignee: None,
            is_substituted: false,
            is_done,
            completions: Vec::new(),
            can_reopen: false,
        }
    }

    const ME: MemberId = MemberId::from_bytes([1; 16]);
    const SHOES: Option<ResponsibilityId> = Some(ResponsibilityId::from_bytes([1; 16]));
    const ROBIN: MemberId = MemberId::from_bytes([2; 16]);
    const PRIVATE: Visibility = Visibility::Private;
    const SHARED: Visibility = Visibility::Shared;

    fn edit(before: Visibility, after: Visibility, has_new_due: bool) -> TaskEdit {
        let draft = |visibility| TaskDraft {
            title: "Buy shoes".into(),
            visibility,
            responsibility_id: None,
            assignee: None,
            person_ids: Vec::new(),
            due: None,
        };
        let due = TaskDueDraft {
            date: date(2026, 12, 24),
            time: None,
            rhythm: None,
        };
        TaskEdit {
            number: 2,
            before: draft(before),
            after: TaskDraft {
                due: has_new_due.then_some(due),
                ..draft(after)
            },
        }
    }

    const APPLY: Result<EditStep, EditProblem> = Ok(EditStep::Apply);
    const DONE: Result<EditStep, EditProblem> = Ok(EditStep::AlreadyDone);

    /// The edit of a form that shows `shown`, while `current` is what it
    /// would show now.
    fn check_shown(
        occurrence: &TaskOccurrence,
        edit: &TaskEdit,
        current: &TaskDraft,
    ) -> Result<EditStep, EditProblem> {
        TaskRules::check_edit(occurrence, edit, current, &BTreeSet::from([ROBIN]))
    }

    #[test]
    fn a_task_is_edited_only_as_the_form_showed_it() {
        let outdated = Err(EditProblem::OutOfDate);
        let check = |is_in, is_done, edit: &TaskEdit| {
            check_shown(&occurrence(is_in, is_done), edit, &edit.before)
        };
        for has_new_due in [true, false] {
            for (before, after) in [(SHARED, SHARED), (SHARED, PRIVATE), (PRIVATE, SHARED)] {
                let edit = edit(before, after, has_new_due);
                assert_eq!(check(before, false, &edit), APPLY);
                // Tried again after half of it was saved.
                let saved = occurrence(after, false);
                let expected = if before == after { APPLY } else { DONE };
                assert_eq!(check_shown(&saved, &edit, &edit.after), expected);
            }
            let edit = edit(SHARED, SHARED, has_new_due);
            assert_eq!(check(PRIVATE, false, &edit), outdated);
            // Whoever did it in the meantime meant the old date.
            let expected = if has_new_due { outdated } else { APPLY };
            assert_eq!(check(SHARED, true, &edit), expected);
            let earlier = TaskEdit { number: 1, ..edit };
            assert_eq!(check(SHARED, false, &earlier), expected);
        }
        let mut untitled = edit(SHARED, SHARED, false);
        untitled.after.title.clear();
        let missing = EditProblem::Invalid(TaskProblem::TitleMissing);
        assert_eq!(check(SHARED, false, &untitled), Err(missing));
    }

    #[test]
    fn a_new_date_does_not_undo_the_one_of_somebody_else() {
        let with_new_date = edit(SHARED, SHARED, true);
        let mut current = with_new_date.after.clone();
        current.due.as_mut().unwrap().date = date(2026, 12, 31);
        let check = |edit| check_shown(&occurrence(SHARED, false), edit, &current);
        assert_eq!(check(&with_new_date), Err(EditProblem::OutOfDate));
        // Whoever left the date alone changes nothing about it.
        assert_eq!(check(&edit(SHARED, SHARED, false)), APPLY);
    }

    #[test]
    fn a_task_is_shared_only_as_the_form_showed_it() {
        let changed = TaskDraft {
            title: "Buy a present".into(),
            ..edit(PRIVATE, SHARED, false).before
        };
        for (is_in, to, expected) in [
            (PRIVATE, SHARED, Err(EditProblem::OutOfDate)),
            (PRIVATE, PRIVATE, APPLY),
            // It is shared already, by a first try for example, and somebody
            // changed it since.
            (SHARED, SHARED, Err(EditProblem::OutOfDate)),
        ] {
            let edit = edit(PRIVATE, to, false);
            let occurrence = occurrence(is_in, false);
            assert_eq!(check_shown(&occurrence, &edit, &changed), expected);
        }
    }

    #[test]
    fn trying_again_does_not_undo_what_happened_since_the_task_moved() {
        for (from, to) in [(SHARED, PRIVATE), (PRIVATE, SHARED)] {
            let edit = edit(from, to, true);
            let check = |current: &TaskDraft, is_done| {
                check_shown(&occurrence(to, is_done), &edit, current)
            };
            // Done since then or not: there is nothing left to change.
            for is_done in [false, true] {
                assert_eq!(check(&edit.after, is_done), DONE);
            }
            let mine = TaskDraft {
                assignee: Some(ME),
                ..edit.after.clone()
            };
            let outdated = Err(EditProblem::OutOfDate);
            // A private task is mine, whatever the form said.
            let expected = if to == PRIVATE { DONE } else { outdated };
            assert_eq!(check(&mine, false), expected);
            let renamed = TaskDraft {
                title: "Buy sandals".into(),
                ..edit.after.clone()
            };
            assert_eq!(check(&renamed, false), outdated);
            // The date was removed, or it cannot be read by now.
            let undated = |has_unreadable_due| {
                let edit = TaskEdit {
                    before: edit.after.clone(),
                    ..self::edit(from, to, false)
                };
                let edit = TaskEdit {
                    before: TaskDraft {
                        visibility: from,
                        ..edit.before
                    },
                    ..edit
                };
                let mut occurrence = occurrence(to, false);
                occurrence.entry.has_unreadable_due = has_unreadable_due;
                check_shown(&occurrence, &edit, &edit.after)
            };
            assert_eq!(undated(false), DONE);
            assert_eq!(undated(true), outdated);
        }
    }

    #[test]
    fn a_task_in_the_trash_is_neither_edited_nor_shared() {
        for (from, to) in [(SHARED, SHARED), (PRIVATE, SHARED), (SHARED, PRIVATE)] {
            let edit = edit(from, to, false);
            let mut occurrence = occurrence(from, false);
            occurrence.entry.task.trashed_at = Some(Timestamp { unix_millis: 1 });
            let outcome = check_shown(&occurrence, &edit, &edit.before);
            assert_eq!(outcome, Err(EditProblem::OutOfDate));
        }
    }

    #[test]
    fn a_date_that_cannot_be_read_by_now_is_not_the_one_to_remove() {
        let dated = edit(SHARED, SHARED, true).after;
        let undated = edit(SHARED, SHARED, false).after;
        let check = |before: &TaskDraft, after: &TaskDraft| {
            let edit = TaskEdit {
                number: 2,
                before: before.clone(),
                after: after.clone(),
            };
            let mut occurrence = occurrence(SHARED, false);
            occurrence.entry.has_unreadable_due = true;
            check_shown(&occurrence, &edit, &undated)
        };
        assert_eq!(check(&dated, &undated), Err(EditProblem::OutOfDate));
        // The form did not have one either, or leaves it alone.
        assert_eq!(check(&undated, &dated), APPLY);
        assert_eq!(check(&dated, &dated), APPLY);
    }

    #[test]
    fn a_date_this_app_cannot_read_is_not_lost_by_sharing() {
        let refused = Err(EditProblem::Invalid(TaskProblem::DateUnreadable));
        for (is_in, to, has_new_due, expected) in [
            (PRIVATE, SHARED, false, refused),
            (PRIVATE, SHARED, true, APPLY),
            (PRIVATE, PRIVATE, false, APPLY),
            (SHARED, SHARED, false, APPLY),
        ] {
            let edit = edit(is_in, to, has_new_due);
            let mut occurrence = occurrence(is_in, false);
            occurrence.entry.has_unreadable_due = true;
            assert_eq!(check_shown(&occurrence, &edit, &edit.before), expected);
        }
    }

    #[test]
    fn a_task_of_somebody_else_cannot_become_private() {
        // No member, or not any more.
        let stranger = MemberId::from_bytes([9; 16]);
        let refused = Err(EditProblem::Invalid(TaskProblem::AssignedToSomeoneElse));
        for (usually, this_time, expected) in [
            (None, None, APPLY),
            (Some(ME), Some(ME), APPLY),
            (Some(stranger), Some(stranger), APPLY),
            (Some(ROBIN), Some(ROBIN), refused),
            (Some(ME), Some(ROBIN), refused),
            (Some(ROBIN), Some(ME), refused),
        ] {
            let mut occurrence = occurrence(SHARED, false);
            occurrence.entry.task.assignee = usually;
            occurrence.assignee = this_time;
            let check = |to| {
                let edit = edit(SHARED, to, false);
                check_shown(&occurrence, &edit, &edit.before)
            };
            assert_eq!(check(PRIVATE), expected);
            assert_eq!(check(SHARED), APPLY);
        }
    }

    #[test]
    fn only_an_open_shared_occurrence_can_be_assigned() {
        let assignment = |number, scope| TaskAssignment {
            number,
            assignee: Some(ROBIN),
            scope,
        };
        let can_assign = |visibility, is_done, number| {
            let assignment = assignment(number, AssignmentScope::FromNowOn);
            TaskRules::can_assign(&occurrence(visibility, is_done), &assignment)
        };
        assert!(can_assign(Visibility::Shared, false, 2));
        assert!(!can_assign(Visibility::Private, false, 2));
        assert!(!can_assign(Visibility::Shared, true, 2));
        for other in [1, 3] {
            assert!(!can_assign(Visibility::Shared, false, other));
        }
        // For good, the whole responsibility is handed over.
        let mut linked = occurrence(Visibility::Shared, false);
        linked.entry.task.responsibility_id = SHOES;
        for (scope, is_allowed) in [
            (AssignmentScope::OnlyThisTime, true),
            (AssignmentScope::FromNowOn, false),
        ] {
            let can_assign = TaskRules::can_assign(&linked, &assignment(2, scope));
            assert_eq!(can_assign, is_allowed);
        }
    }

    #[test]
    fn nobody_is_chosen_for_what_was_linked_meanwhile() {
        let outdated = Err(EditProblem::OutOfDate);
        let car = Some(ResponsibilityId::from_bytes([5; 16]));
        let check = |[before, after]: [Option<_>; 2], assignee, current| {
            let mut edit = edit(SHARED, SHARED, false);
            edit.before.responsibility_id = before;
            edit.after.responsibility_id = after;
            edit.after.assignee = assignee;
            let current = TaskDraft {
                responsibility_id: current,
                ..edit.before.clone()
            };
            check_shown(&occurrence(SHARED, false), &edit, &current)
        };
        assert_eq!(check([None, None], Some(ROBIN), None), APPLY);
        assert_eq!(check([None, None], Some(ROBIN), SHOES), outdated);
        assert_eq!(check([None, None], None, SHOES), APPLY, "only the title");
        for (links, others) in [([None, SHOES], car), ([SHOES, None], car)] {
            for current in links {
                assert_eq!(check(links, None, current), APPLY);
            }
            assert_eq!(check(links, None, others), outdated);
        }
    }

    #[test]
    fn a_task_that_somebody_does_by_responsibility_stays_shared() {
        let mut linked = occurrence(SHARED, false);
        linked.entry.task.responsibility_id = SHOES;
        linked.entry.responsibility = Some(Responsibility {
            owners: owners(1, PartOwner::Nobody, PartOwner::Member(ROBIN)),
            ..shoes()
        });
        let edit = edit(SHARED, PRIVATE, false);
        let theirs = Err(EditProblem::Invalid(TaskProblem::AssignedToSomeoneElse));
        assert_eq!(check_shown(&linked, &edit, &edit.before), theirs);
    }

    #[test]
    fn a_task_that_became_private_belongs_to_nothing() {
        let mut edit = edit(SHARED, PRIVATE, false);
        edit.before.responsibility_id = SHOES;
        edit.after.responsibility_id = SHOES;
        let mut current = edit.after.clone();
        current.responsibility_id = None;
        assert_eq!(
            check_shown(&occurrence(PRIVATE, false), &edit, &current),
            DONE
        );
    }

    #[test]
    fn a_title_has_at_most_200_characters() {
        // Characters, not bytes: "ü" has two of them.
        assert_eq!(check(&"ü".repeat(200)), Ok(()));
        assert_eq!(check(&"ü".repeat(201)), Err(TaskProblem::TitleTooLong));
    }

    #[test]
    fn a_rhythm_needs_a_sensible_number_and_a_weekday() {
        let check = |every, rhythm| {
            let mut draft = edit(SHARED, SHARED, true).after;
            draft.due.as_mut().unwrap().rhythm = Some(RhythmDraft { every, rhythm });
            TaskRules::check(&draft)
        };
        for every in [1, 999] {
            assert_eq!(check(every, Rhythm::Days), Ok(()));
        }
        for every in [0, 1000] {
            assert_eq!(
                check(every, Rhythm::Days),
                Err(TaskProblem::EveryOutOfRange)
            );
        }
        let weeks = |weekdays| check(1, Rhythm::Weeks { weekdays });
        assert_eq!(weeks(vec![Weekday::Monday]), Ok(()));
        assert_eq!(weeks(Vec::new()), Err(TaskProblem::NoWeekday));
    }
}
