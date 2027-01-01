//! What has a place in time: plain data without behaviour.

use crate::{
    event::CalendarEntry, follow_up::FollowUp, reminder::OpenOffer, run::RoutineDay,
    task_occurrence::TaskOccurrence,
};

/// The tasks, my routines and what is in the calendar around today.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScheduledItems {
    /// Of every task, also done and deleted ones.
    pub occurrences: Vec<TaskOccurrence>,
    pub entries: Vec<CalendarEntry>,
    /// Those I carry out.
    pub routines: Vec<RoutineDay>,
    /// What others ask me.
    pub offers: Vec<OpenOffer>,
    /// What I am asked about once more, now or later.
    pub follow_ups: Vec<FollowUp>,
    /// Whether private ones are among them.
    pub is_private_area_open: bool,
}
