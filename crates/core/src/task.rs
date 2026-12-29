//! Data types of a task: plain data without behaviour.

use std::{collections::BTreeSet, num::NonZeroU16};

use jiff::civil::{Date, Time, Weekday};

use crate::{
    household::{AssignmentId, DeviceId, EventId, MemberId, ResponsibilityId, TaskId, Timestamp},
    next_step::{NextStep, TaskOrigin},
    question::{Answer, Question},
    task_offer::TaskOffer,
};

/// Something to do. Who may see it follows from the area it is kept in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Task {
    pub task_id: TaskId,
    pub title: String,
    /// What it belongs to. Whoever does that takes care of the task as well,
    /// see `TaskAssignees`, and `assignee` is missing.
    pub responsibility_id: Option<ResponsibilityId>,
    /// The member who takes care of it. Missing while nobody does.
    pub assignee: Option<MemberId>,
    /// Another one with every choice of the assignee. Missing if older apps
    /// may still choose somebody else.
    pub assignment_id: Option<AssignmentId>,
    /// Who takes care of a single occurrence instead.
    pub substitute: Option<Substitute>,
    /// Questions whether somebody takes over. Several only if they were written
    /// at the same time, and then the one that counts comes first.
    pub offers: Vec<TaskOffer>,
    /// What is known about it already. Several can write in it at once.
    pub notes: String,
    /// Whom the task is for: members and cared-for persons.
    pub person_ids: BTreeSet<MemberId>,
    pub due: Option<TaskDue>,
    /// Which occurrence is next while the task has no date, if it had others
    /// before. Otherwise the first one.
    pub open_number: Option<u32>,
    /// The rhythm brings nothing after this day.
    pub last_date: Option<Date>,
    /// What was done of it, by any device, ordered by number and device.
    pub completions: Vec<Completion>,
    /// Then it is not ticked off but answered, and the steps are those of the
    /// answers.
    pub question: Option<Question>,
    /// What follows whenever it is done.
    pub next_steps: Vec<NextStep>,
    /// Which task it follows. Then only what somebody changed about it is
    /// stored, and everything else comes from there.
    pub origin: Option<TaskOrigin>,
    /// The birthday somebody has to think of a gift for. The same holds then:
    /// everything else comes from there.
    pub gift_for: Option<EventId>,
    pub created_at: Timestamp,
    /// Set while the task is in the trash.
    pub trashed_at: Option<Timestamp>,
}

/// Who takes care of one occurrence. After that the assignee of the task
/// does again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Substitute {
    /// The occurrence, counted from 1.
    pub number: u32,
    /// Missing while nobody has taken it on.
    pub assignee: Option<MemberId>,
    /// Another one with every choice, as in the task.
    pub assignment_id: Option<AssignmentId>,
}

/// When a task is due, and whether it comes back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskDue {
    /// Which occurrence is due on this date, counted from 1.
    pub number: u32,
    /// May differ from the rhythm if this one occurrence was moved.
    pub date: Date,
    /// The day this occurrence has by its rhythm.
    pub rhythm_date: Date,
    /// Without a time the task is due on that day, wherever you are.
    pub time: Option<DueTime>,
    pub recurrence: Option<Recurrence>,
    /// How many days before the dates of the recurrence it is due. The other
    /// dates here are those days already.
    pub lead_days: u16,
}

/// A time on the wall clock of a place.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DueTime {
    pub time: Time,
    /// IANA name, for example `Europe/Berlin`.
    pub time_zone: String,
}

/// That one occurrence of a task was done, written by the device it was done
/// on. A device has at most one for each occurrence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Completion {
    /// The occurrence, counted from 1.
    pub number: u32,
    pub device_id: DeviceId,
    /// The date the occurrence had. What is done keeps it, whatever happens
    /// to the rhythm or to the occurrences before.
    pub due: Option<Date>,
    pub at: Timestamp,
    /// The day in the time zone of the task if it is due at a time, otherwise
    /// the day the device showed.
    pub on: Date,
    /// Whoever used the device, not the one who takes care of the task.
    pub completed_by: MemberId,
    /// Only if the task was a question.
    pub answer: Option<Answer>,
    /// What followed at that time. Changing the task later does not change it.
    pub next_steps: Vec<NextStep>,
}

/// The occurrence that is up now, as far as the completions tell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CurrentDue {
    pub number: u32,
    pub date: Date,
    /// Nothing comes after it.
    pub is_done: bool,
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

#[cfg(test)]
pub(crate) mod test_data {
    use super::*;

    pub fn completion(number: u32, on: Date) -> Completion {
        Completion {
            number,
            device_id: DeviceId::from_bytes([5; 16]),
            due: None,
            at: Timestamp { unix_millis: 5 },
            on,
            completed_by: MemberId::from_bytes([1; 16]),
            answer: None,
            next_steps: Vec::new(),
        }
    }

    pub fn once(date: Date) -> TaskDue {
        TaskDue {
            lead_days: 0,
            number: 1,
            date,
            rhythm_date: date,
            time: None,
            recurrence: None,
        }
    }
}
