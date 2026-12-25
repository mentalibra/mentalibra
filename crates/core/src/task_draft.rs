//! What the user typed about a task: plain data without behaviour.

use jiff::civil::{Date, Time};
use serde::Serialize;

use crate::{household::MemberId, task::Task, visibility::Visibility};

/// A task as it was typed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskDraft {
    pub title: String,
    pub visibility: Visibility,
    /// Missing while nobody has taken it on.
    pub assignee: Option<MemberId>,
    /// Whom the task is for.
    pub person_ids: Vec<MemberId>,
    pub due: Option<TaskDueDraft>,
}

/// When a task is due, in the time zone of the device.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TaskDueDraft {
    pub date: Date,
    pub time: Option<Time>,
}

/// Why a task cannot be saved with this input.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum TaskProblem {
    TitleMissing,
    TitleTooLong,
}

/// A task and the kind of area it is kept in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskEntry {
    pub task: Task,
    pub visibility: Visibility,
    /// Another app wrote a due date that this one cannot read.
    pub has_unreadable_due: bool,
}
