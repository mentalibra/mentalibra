//! Rules for tasks.

use crate::task_draft::{TaskDraft, TaskProblem};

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
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::visibility::Visibility;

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
    fn a_title_has_at_most_200_characters() {
        // Characters, not bytes: "ü" has two of them.
        assert_eq!(check(&"ü".repeat(200)), Ok(()));
        assert_eq!(check(&"ü".repeat(201)), Err(TaskProblem::TitleTooLong));
    }
}
