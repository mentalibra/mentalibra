//! What follows once a task is done: plain data without behaviour.

use std::{collections::BTreeSet, num::NonZeroU16};

use crate::{
    household::{MemberId, NextStepId, ResponsibilityId, TaskId},
    question::Question,
    task::Completion,
};

/// One consequence of doing a task.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NextStep {
    /// Another task is up.
    CreateTask(TaskTemplate),
    /// This task does not come back any more.
    EndSeries,
    /// Neither do the others that began together with it.
    EndGroup,
}

/// What the next task will be like.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskTemplate {
    /// Another one whenever somebody changes the step, so that what was done
    /// never counts for something else.
    pub step_id: NextStepId,
    pub title: String,
    /// Counted from the day the task before was done.
    pub after_days: u16,
    /// Missing if it does not come back.
    pub repeat_every_days: Option<NonZeroU16>,
    /// Counted from the day the task before was done. Missing if it comes back
    /// until somebody ends it.
    pub ends_after_days: Option<u16>,
    /// Then its steps are those of the answers.
    pub question: Option<Question>,
    pub next_steps: Vec<NextStep>,
}

/// Which completion brought a task about. All with the same origin are a
/// group.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct TaskOrigin {
    pub task_id: TaskId,
    /// The occurrence, counted from 1.
    pub number: u32,
}

/// Everything a next task begins with, taken from the task before.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StepAfterCompletion {
    pub origin: TaskOrigin,
    pub template: TaskTemplate,
    pub completion: Completion,
    pub responsibility_id: Option<ResponsibilityId>,
    pub assignee: Option<MemberId>,
    pub person_ids: BTreeSet<MemberId>,
}

#[cfg(test)]
pub(crate) mod test_data {
    use super::*;

    pub fn template(number: u8, title: &str, after_days: u16) -> TaskTemplate {
        TaskTemplate {
            // Nobody in the tests has such an identifier.
            step_id: NextStepId::from_bytes([number | 0x80; 16]),
            title: title.to_owned(),
            after_days,
            repeat_every_days: None,
            ends_after_days: None,
            question: None,
            next_steps: Vec::new(),
        }
    }

    /// What follows once something for sale is online.
    pub fn after_listing() -> Vec<NextStep> {
        let every = |days| NonZeroU16::new(days);
        let sold = TaskTemplate {
            repeat_every_days: every(7),
            next_steps: vec![NextStep::EndGroup],
            ..template(1, "Sold?", 7)
        };
        let extend = TaskTemplate {
            repeat_every_days: every(50),
            ..template(2, "Extend the ad", 50)
        };
        let lower = TaskTemplate {
            next_steps: vec![NextStep::CreateTask(template(4, "Tell the others", 1))],
            ..template(3, "Lower the price", 21)
        };
        [sold, extend, lower].map(NextStep::CreateTask).into()
    }
}
