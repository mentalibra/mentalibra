//! What is to be done of a task right now: plain data without behaviour.

use jiff::civil::{Date, Time};

use crate::{task::Completion, task_draft::TaskEntry};

/// The occurrence of a task that is up now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskOccurrence {
    pub entry: TaskEntry,
    /// Counted from 1.
    pub number: u32,
    /// Where the task is due, not converted to this device.
    pub date: Option<Date>,
    pub due: Option<LocalDue>,
    /// It was the last one.
    pub is_done: bool,
    /// The one that counts for each occurrence done so far, oldest first.
    pub completions: Vec<Completion>,
    /// Whether the last of them can be undone.
    pub can_reopen: bool,
}

/// When something is due, as the clock of this device shows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct LocalDue {
    pub date: Date,
    pub time: Option<Time>,
}
