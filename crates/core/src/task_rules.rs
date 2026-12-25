//! Rules for tasks.

use crate::{
    task_draft::{TaskDraft, TaskProblem},
    task_occurrence::TaskOccurrence,
    visibility::Visibility,
};

/// Most characters of a title.
const MAX_TITLE_CHARS: usize = 200;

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
            Ok(())
        }
    }

    /// Whether somebody else can take care of this occurrence. A private task
    /// is always mine, and one that is done or out of date is nobody's.
    pub fn can_assign(occurrence: &TaskOccurrence, number: u32) -> bool {
        occurrence.entry.visibility == Visibility::Shared
            && occurrence.number == number
            && !occurrence.is_done
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::task_draft::test_data::task_entry;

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

    #[test]
    fn only_an_open_shared_occurrence_can_be_assigned() {
        let occurrence = |visibility, is_done| TaskOccurrence {
            entry: task_entry(1, visibility),
            number: 2,
            date: None,
            due: None,
            assignee: None,
            is_substituted: false,
            is_done,
            completions: Vec::new(),
            can_reopen: false,
        };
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
}
