//! Rules for tasks.

use crate::{
    household::MemberId,
    task::Rhythm,
    task_draft::{EditProblem, RhythmDraft, TaskDraft, TaskEdit, TaskProblem},
    task_occurrence::TaskOccurrence,
    visibility::Visibility,
};

/// Most characters of a title.
const MAX_TITLE_CHARS: usize = 200;

/// Whoever types more has slipped.
const MAX_EVERY: u16 = 999;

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

    /// What is in the way of an edit by `me`, if anything is.
    pub fn check_edit(
        occurrence: &TaskOccurrence,
        edit: &TaskEdit,
        me: MemberId,
    ) -> Result<(), EditProblem> {
        Self::check(&edit.after).map_err(EditProblem::Invalid)?;
        let TaskOccurrence { entry, .. } = occurrence;
        // It may be there already if this is tried a second time.
        let expected = [edit.before.visibility, edit.after.visibility];
        let is_date_lost = edit.before.due != edit.after.due
            && (occurrence.number != edit.number || occurrence.is_done);
        if !expected.contains(&entry.visibility) || is_date_lost {
            return Err(EditProblem::OutOfDate);
        }
        let becomes_private = edit.after.visibility == Visibility::Private;
        let assignees = [occurrence.assignee, entry.task.assignee];
        if becomes_private && assignees.iter().flatten().any(|&assignee| assignee != me) {
            return Err(EditProblem::Invalid(TaskProblem::AssignedToSomeoneElse));
        }
        Ok(())
    }

    /// Whether somebody else can take care of this occurrence. A private task
    /// is always mine, and one that is done or out of date is nobody's.
    pub fn can_assign(occurrence: &TaskOccurrence, number: u32) -> bool {
        occurrence.entry.visibility == Visibility::Shared
            && occurrence.number == number
            && !occurrence.is_done
    }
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
    use crate::task_draft::{TaskDueDraft, test_data::task_entry};

    fn check(title: &str) -> Result<(), TaskProblem> {
        TaskRules::check(&TaskDraft {
            title: title.into(),
            visibility: Visibility::Shared,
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
    const ROBIN: MemberId = MemberId::from_bytes([2; 16]);
    const PRIVATE: Visibility = Visibility::Private;
    const SHARED: Visibility = Visibility::Shared;

    fn edit(before: Visibility, after: Visibility, has_new_due: bool) -> TaskEdit {
        let draft = |visibility| TaskDraft {
            title: "Buy shoes".into(),
            visibility,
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

    #[test]
    fn a_task_is_edited_only_as_the_form_showed_it() {
        let outdated = Err(EditProblem::OutOfDate);
        let check = |is_in, is_done, edit: &TaskEdit| {
            TaskRules::check_edit(&occurrence(is_in, is_done), edit, ME)
        };
        for has_new_due in [true, false] {
            for (before, after) in [(SHARED, SHARED), (SHARED, PRIVATE), (PRIVATE, SHARED)] {
                let edit = edit(before, after, has_new_due);
                assert_eq!(check(before, false, &edit), Ok(()));
                // Tried again after half of it was saved.
                assert_eq!(check(after, false, &edit), Ok(()));
            }
            let edit = edit(SHARED, SHARED, has_new_due);
            assert_eq!(check(PRIVATE, false, &edit), outdated);
            // Whoever did it in the meantime meant the old date.
            let expected = if has_new_due { outdated } else { Ok(()) };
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
    fn a_task_of_somebody_else_cannot_become_private() {
        let refused = Err(EditProblem::Invalid(TaskProblem::AssignedToSomeoneElse));
        for (usually, this_time, expected) in [
            (None, None, Ok(())),
            (Some(ME), Some(ME), Ok(())),
            (Some(ROBIN), Some(ROBIN), refused),
            (Some(ME), Some(ROBIN), refused),
            (Some(ROBIN), Some(ME), refused),
        ] {
            let mut occurrence = occurrence(SHARED, false);
            occurrence.entry.task.assignee = usually;
            occurrence.assignee = this_time;
            let check = |to| TaskRules::check_edit(&occurrence, &edit(SHARED, to, false), ME);
            assert_eq!(check(PRIVATE), expected);
            assert_eq!(check(SHARED), Ok(()));
        }
    }

    #[test]
    fn only_an_open_shared_occurrence_can_be_assigned() {
        let can_assign = |visibility, is_done, number| {
            TaskRules::can_assign(&occurrence(visibility, is_done), number)
        };
        assert!(can_assign(Visibility::Shared, false, 2));
        assert!(!can_assign(Visibility::Private, false, 2));
        assert!(!can_assign(Visibility::Shared, true, 2));
        for other in [1, 3] {
            assert!(!can_assign(Visibility::Shared, false, other));
        }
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
