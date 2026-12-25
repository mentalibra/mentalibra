//! What has a place in time: plain data without behaviour.

use crate::{event::CalendarEntry, task_occurrence::TaskOccurrence};

/// The tasks and what is in the calendar around today.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScheduledItems {
    /// Of every task, also done and deleted ones.
    pub occurrences: Vec<TaskOccurrence>,
    pub entries: Vec<CalendarEntry>,
    /// Whether private ones are among them.
    pub is_private_area_open: bool,
}
