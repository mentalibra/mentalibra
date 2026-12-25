//! Rules for tasks.

use crate::task_draft::{TaskDraft, TaskProblem};

/// Most characters of a title.
const MAX_TITLE_CHARS: usize = 200;

/// Decides what may be saved as a task.
#[derive(Debug)]
pub struct TaskRules;

impl TaskRules {
    /// The draft without spaces around its title, or what is wrong with it.
    pub fn check(draft: &TaskDraft) -> Result<TaskDraft, TaskProblem> {
        let title = draft.title.trim();
        if title.is_empty() {
            return Err(TaskProblem::TitleMissing);
        }
        if title.chars().count() > MAX_TITLE_CHARS {
            return Err(TaskProblem::TitleTooLong);
        }
        Ok(TaskDraft {
            title: title.to_owned(),
            ..draft.clone()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{household::MemberId, visibility::Visibility};

    fn draft(title: &str) -> TaskDraft {
        TaskDraft {
            title: title.into(),
            visibility: Visibility::Shared,
            assignee: Some(MemberId::from_bytes([1; 16])),
            person_ids: vec![MemberId::from_bytes([2; 16])],
            due: None,
        }
    }

    #[test]
    fn a_title_is_enough_and_loses_the_spaces_around_it() {
        assert_eq!(
            TaskRules::check(&draft(" Buy shoes\n")),
            Ok(draft("Buy shoes"))
        );
    }

    #[test]
    fn a_task_needs_a_title() {
        for title in ["", " \t"] {
            assert_eq!(
                TaskRules::check(&draft(title)),
                Err(TaskProblem::TitleMissing)
            );
        }
    }

    #[test]
    fn a_title_has_at_most_200_characters() {
        // Characters, not bytes: "ü" has two of them.
        let longest = "ü".repeat(200);
        let padded = format!("  {longest}  ");
        assert_eq!(TaskRules::check(&draft(&padded)), Ok(draft(&longest)));
        assert_eq!(
            TaskRules::check(&draft(&"ü".repeat(201))),
            Err(TaskProblem::TitleTooLong)
        );
    }
}
