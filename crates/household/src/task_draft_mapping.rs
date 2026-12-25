//! Turns what a page sends about a task into a draft.

use mentalibra_core::{household::MemberId, task_draft::TaskDraft};

use crate::dialog::TaskInput;

/// Spaces around the title are left out. The page hands back identifiers it was given. Anything else names nobody.
impl From<TaskInput> for TaskDraft {
    fn from(input: TaskInput) -> Self {
        let person_ids = input.person_ids.iter();
        Self {
            title: input.title.trim().to_owned(),
            visibility: input.visibility,
            assignee: input.assignee.and_then(|id| MemberId::parse(&id)),
            person_ids: person_ids.filter_map(|id| MemberId::parse(id)).collect(),
            due: input.due,
        }
    }
}
