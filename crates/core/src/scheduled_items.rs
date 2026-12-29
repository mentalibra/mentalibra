//! What has a place in time: plain data without behaviour.

use crate::{event::CalendarEntry, routine::PlannedRoutine, task_occurrence::TaskOccurrence};

/// The tasks, my routines and what is in the calendar around today.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScheduledItems {
    /// Of every task, also done and deleted ones.
    pub occurrences: Vec<TaskOccurrence>,
    pub entries: Vec<CalendarEntry>,
    /// Those I carry out.
    pub routines: Vec<PlannedRoutine>,
    /// Whether private ones are among them.
    pub is_private_area_open: bool,
}
