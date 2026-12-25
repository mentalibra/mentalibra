//! Data types of a task: plain data without behaviour.

use std::{collections::BTreeSet, num::NonZeroU16};

use jiff::civil::{Date, Time, Weekday};

use crate::household::{MemberId, TaskId, Timestamp};

/// Something to do. Who may see it follows from the area it is kept in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Task {
    pub task_id: TaskId,
    pub title: String,
    /// The member who takes care of it. Missing while nobody does.
    pub assignee: Option<MemberId>,
    /// Whom the task is for: members and cared-for persons.
    pub person_ids: BTreeSet<MemberId>,
    pub due: Option<TaskDue>,
    pub created_at: Timestamp,
    /// Set while the task is in the trash.
    pub trashed_at: Option<Timestamp>,
}

/// When a task is due, and whether it comes back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskDue {
    /// May differ from the rhythm if this one occurrence was moved.
    pub date: Date,
    /// Without a time the task is due on that day, wherever you are.
    pub time: Option<DueTime>,
    pub recurrence: Option<Recurrence>,
}

/// A time on the wall clock of a place.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DueTime {
    pub time: Time,
    /// IANA name, for example `Europe/Berlin`.
    pub time_zone: String,
}

/// When a task was done, written by the device it was done on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Completion {
    pub at: Timestamp,
    /// The day in the time zone of the task if it is due at a time, otherwise
    /// the day the device showed.
    pub on: Date,
}

/// How a task comes back: every so many days, weeks, months or years.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Recurrence {
    /// The rhythm is counted from this day. No occurrence is before it.
    pub start: Date,
    pub every: NonZeroU16,
    pub rhythm: Rhythm,
}

/// The unit a recurrence counts in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Rhythm {
    Days,
    /// On these weekdays. Weeks begin on Monday.
    Weeks {
        weekdays: Vec<Weekday>,
    },
    /// On the day of the start date, or the last day of a shorter month.
    Months,
    /// On the date of the start date. February 29 becomes 28 in common years.
    Years,
}

/// Why there is no date.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecurrenceProblem {
    /// A weekly rhythm without a weekday.
    NoWeekday,
    /// The date would be after the last one the calendar knows.
    EndOfCalendar,
}

/// Why a time could not be converted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimeZoneProblem {
    UnknownTimeZone,
    /// Points in time end at 9999-12-30 22:00 UTC, before the calendar does.
    OutOfRange,
}
