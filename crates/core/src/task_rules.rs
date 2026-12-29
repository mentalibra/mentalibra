//! Rules for tasks.

use std::collections::BTreeSet;

use crate::{
    household::MemberId,
    next_step_rules::NextStepRules,
    task::Rhythm,
    task_assignees::TaskAssignees,
    task_draft::{EditProblem, EditStep, RhythmDraft, TaskDraft, TaskEdit, TaskEntry, TaskProblem},
    task_occurrence::TaskOccurrence,
    visibility::Visibility,
};

/// Most characters of a title.
pub(crate) const MAX_TITLE_CHARS: usize = 200;

const MAX_NOTES_CHARS: usize = 4000;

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
        } else if draft.notes.chars().count() > MAX_NOTES_CHARS {
            Err(TaskProblem::NotesTooLong)
        } else {
            NextStepRules::check(&draft.next_steps)?;
            let question = draft.question.as_ref();
            question.map_or(Ok(()), NextStepRules::check_question)?;
            let is_private = draft.visibility == Visibility::Private;
            if is_private && NextStepRules::asks_for_size(question, &draft.next_steps) {
                return Err(TaskProblem::SizeQuestionPrivate);
            }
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
            let is_unchanged = is_same(entry, current, after) && !is_lost;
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
        // Both wrote in the notes. One of the two would be lost.
        let has_other_notes = before.notes != after.notes && before.notes != current.notes;
        let has_other_steps =
            before.next_steps != after.next_steps && before.next_steps != current.next_steps;
        let has_other_question =
            before.question != after.question && before.question != current.question;
        if entry.visibility != before.visibility
            || has_other_notes
            || has_other_steps
            || has_other_question
            || (before.due != after.due && !is_same_date)
            || (is_shared_now && before != current)
            || (has_new_owner && is_linked_elsewhere)
        {
            return Err(EditProblem::OutOfDate);
        }
        if is_shared_now && entry.has_unreadable_due && after.due.is_none() {
            return Err(EditProblem::Invalid(TaskProblem::DateUnreadable));
        }
        if is_moved && (entry.task.origin.is_some() || entry.task.gift_for.is_some()) {
            return Err(EditProblem::Invalid(TaskProblem::FollowsAnother));
        }
        let becomes_private = after.visibility == Visibility::Private;
        let assignees = [occurrence.assignee, TaskAssignees::find_regular(entry)];
        if becomes_private && assignees.iter().flatten().any(|id| others.contains(id)) {
            return Err(EditProblem::Invalid(TaskProblem::AssignedToSomeoneElse));
        }
        Ok(EditStep::Apply)
    }

    /// Whether I can put off this occurrence. Only where somebody is asked
    /// again: what belongs to a responsibility and is due at some point.
    pub fn can_postpone(occurrence: &TaskOccurrence, number: u32, me: MemberId) -> bool {
        let TaskEntry {
            task,
            visibility,
            responsibility,
            ..
        } = &occurrence.entry;
        occurrence.number == number
            && occurrence.assignee == Some(me)
            && occurrence.due.is_some()
            && !occurrence.is_done
            && *visibility == Visibility::Shared
            && task.trashed_at.is_none()
            && responsibility.is_some()
    }
}

/// Whether the task is what the form said. A private one is always mine and
/// belongs to nothing, whatever the form said about that. Whoever was chosen
/// may still be thinking about it.
fn is_same(entry: &TaskEntry, current: &TaskDraft, wanted: &TaskDraft) -> bool {
    let mut offers = entry.task.offers.iter();
    let is_asked = offers.any(|offer| wanted.assignee == Some(offer.to));
    let (responsibility_id, assignee) = match wanted.visibility {
        Visibility::Private => (current.responsibility_id, current.assignee),
        Visibility::Shared if is_asked => (wanted.responsibility_id, current.assignee),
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
        household::{EventId, ResponsibilityId, TaskId, Timestamp},
        next_step::{NextStep, TaskOrigin, test_data::after_listing},
        question::{
            Question,
            test_data::{shoes_fit, sold},
        },
        reminder::test_data::{PARTNER, task},
        responsibility::{
            PartOwner, Responsibility,
            test_data::{owners, shoes},
        },
        task_draft::{TaskDueDraft, test_data::task_entry},
        task_offer::{TaskOffer, test_data::task_offer},
    };

    fn check(title: &str) -> Result<(), TaskProblem> {
        TaskRules::check(&TaskDraft {
            question: None,
            next_steps: Vec::new(),
            notes: String::new(),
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
            disputed: Vec::new(),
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
            question: None,
            next_steps: Vec::new(),
            notes: String::new(),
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
    fn steps_somebody_else_changed_are_not_overwritten() {
        let mut edit = edit(SHARED, SHARED, false);
        edit.after.next_steps = after_listing();
        let check = |current| check_shown(&occurrence(SHARED, false), &edit, current);
        assert_eq!(check(&edit.before), APPLY);
        let other = TaskDraft {
            next_steps: vec![NextStep::EndSeries],
            ..edit.before.clone()
        };
        assert_eq!(check(&other), Err(EditProblem::OutOfDate));
        // Whoever left them alone changes nothing about them.
        let untouched = TaskEdit {
            after: edit.before.clone(),
            ..edit.clone()
        };
        assert_eq!(
            check_shown(&occurrence(SHARED, false), &untouched, &other),
            APPLY
        );
        let too_many = TaskEdit {
            after: TaskDraft {
                next_steps: vec![NextStep::EndSeries; 6],
                ..edit.before.clone()
            },
            ..edit.clone()
        };
        let invalid = Err(EditProblem::Invalid(TaskProblem::TooManySteps));
        assert_eq!(
            check_shown(&occurrence(SHARED, false), &too_many, &edit.before),
            invalid
        );
    }

    #[test]
    fn a_question_somebody_else_changed_is_not_overwritten() {
        let mut edit = edit(SHARED, SHARED, false);
        edit.after.question = Some(shoes_fit());
        let check = |edit: &TaskEdit, current: &TaskDraft| {
            check_shown(&occurrence(edit.before.visibility, false), edit, current)
        };
        assert_eq!(check(&edit, &edit.before), APPLY);
        let other = TaskDraft {
            question: Some(sold()),
            ..edit.before.clone()
        };
        assert_eq!(check(&edit, &other), Err(EditProblem::OutOfDate));
        let untouched = TaskEdit {
            after: edit.before.clone(),
            ..edit.clone()
        };
        assert_eq!(check(&untouched, &other), APPLY);
        // Everybody sees sizes, so nobody asks for them in private.
        for draft in [&mut edit.before, &mut edit.after] {
            draft.visibility = PRIVATE;
        }
        let private = EditProblem::Invalid(TaskProblem::SizeQuestionPrivate);
        assert_eq!(check(&edit, &edit.before), Err(private));
        edit.after.question = Some(sold());
        assert_eq!(check(&edit, &edit.before), APPLY);
        let Question::YesNo { on_yes, .. } = edit.after.question.as_mut().unwrap() else {
            unreachable!()
        };
        *on_yes = vec![NextStep::EndSeries; 6];
        let too_many = EditProblem::Invalid(TaskProblem::TooManySteps);
        assert_eq!(check(&edit, &edit.before), Err(too_many));
    }

    #[test]
    fn what_follows_another_task_stays_where_that_one_is() {
        for (before, after) in [(SHARED, PRIVATE), (PRIVATE, SHARED), (SHARED, SHARED)] {
            let mut occurrence = occurrence(before, false);
            occurrence.entry.task.origin = Some(TaskOrigin {
                task_id: TaskId::from_bytes([9; 16]),
                number: 1,
            });
            let edit = edit(before, after, false);
            let expected = if before == after {
                APPLY
            } else {
                Err(EditProblem::Invalid(TaskProblem::FollowsAnother))
            };
            assert_eq!(check_shown(&occurrence, &edit, &edit.before), expected);
            // So does a gift.
            occurrence.entry.task.origin = None;
            occurrence.entry.task.gift_for = Some(EventId::from_bytes([9; 16]));
            assert_eq!(check_shown(&occurrence, &edit, &edit.before), expected);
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
    fn notes_written_by_two_are_not_mixed_up() {
        let check = |before: &str, after: &str, current: &str| {
            let mut edit = edit(SHARED, SHARED, false);
            edit.before.notes = before.into();
            edit.after.notes = after.into();
            let mut shown = edit.before.clone();
            shown.notes = current.into();
            check_shown(&occurrence(SHARED, false), &edit, &shown)
        };
        assert_eq!(check("a", "b", "a"), APPLY);
        assert_eq!(check("a", "b", "c"), Err(EditProblem::OutOfDate));
        assert_eq!(check("a", "a", "c"), APPLY, "only the title");
    }

    #[test]
    fn a_shared_task_may_already_be_offered() {
        let mut edit = edit(PRIVATE, SHARED, false);
        edit.before.assignee = Some(ME);
        edit.after.assignee = Some(ROBIN);
        let mut current = edit.after.clone();
        current.assignee = Some(ME);
        let mut shared = occurrence(SHARED, false);
        let outdated = Err(EditProblem::OutOfDate);
        assert_eq!(check_shown(&shared, &edit, &current), outdated);
        let to = |to| TaskOffer {
            to,
            ..task_offer(1)
        };
        shared.entry.task.offers = vec![to(ME)];
        assert_eq!(check_shown(&shared, &edit, &current), outdated);
        shared.entry.task.offers = vec![to(ROBIN)];
        assert_eq!(check_shown(&shared, &edit, &current), DONE);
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
    fn notes_have_at_most_4000_characters() {
        let with = |chars| {
            let mut draft = edit(SHARED, SHARED, false).after;
            draft.notes = "ü".repeat(chars);
            TaskRules::check(&draft)
        };
        assert_eq!(with(4000), Ok(()));
        assert_eq!(with(4001), Err(TaskProblem::NotesTooLong));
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

    #[test]
    fn only_my_open_task_of_a_responsibility_can_be_put_off() {
        type Change = fn(&mut TaskOccurrence);
        let can = |number, change: Change| {
            let mut occurrence = task("Boots", date(2027, 1, 5), None);
            occurrence.entry.responsibility = Some(shoes());
            change(&mut occurrence);
            TaskRules::can_postpone(&occurrence, number, ME)
        };
        assert!(can(1, |_| {}));
        assert!(!can(2, |_| {}));
        let changes: [Change; 6] = [
            |it| it.assignee = Some(PARTNER),
            |it| it.due = None,
            |it| it.is_done = true,
            |it| it.entry.visibility = Visibility::Private,
            |it| it.entry.task.trashed_at = Some(Timestamp { unix_millis: 1 }),
            |it| it.entry.responsibility = None,
        ];
        for change in changes {
            assert!(!can(1, change));
        }
    }
}
