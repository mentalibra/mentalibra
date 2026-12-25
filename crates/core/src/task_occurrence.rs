//! What is to be done of a task right now: plain data without behaviour.

use jiff::civil::{Date, Time};

use crate::task_draft::TaskEntry;

/// The occurrence of a task that is up now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskOccurrence {
    pub entry: TaskEntry,
    pub due: Option<LocalDue>,
}

/// When something is due, as the clock of this device shows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct LocalDue {
    pub date: Date,
    pub time: Option<Time>,
}
