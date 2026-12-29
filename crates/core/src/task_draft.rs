//! What the user typed about a task: plain data without behaviour.

use jiff::civil::{Date, Time};
use serde::{Deserialize, Serialize};

use crate::{
    household::{MemberId, ResponsibilityId},
    next_step::NextStep,
    question::Question,
    responsibility::Responsibility,
    task::{Rhythm, Task},
    visibility::Visibility,
};

/// A task as it was typed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskDraft {
    pub title: String,
    pub visibility: Visibility,
    /// What it belongs to. Then there is no assignee.
    pub responsibility_id: Option<ResponsibilityId>,
    /// Missing while nobody has taken it on.
    pub assignee: Option<MemberId>,
    pub notes: String,
    /// Whom the task is for.
    pub person_ids: Vec<MemberId>,
    pub due: Option<TaskDueDraft>,
    pub question: Option<Question>,
    /// What follows whenever it is done.
    pub next_steps: Vec<NextStep>,
}

/// When a task is due, in the time zone of the device.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskDueDraft {
    pub date: Date,
    pub time: Option<Time>,
    pub rhythm: Option<RhythmDraft>,
}

/// How a task comes back: every so many days, weeks, months or years.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RhythmDraft {
    pub every: u16,
    pub rhythm: Rhythm,
}

/// What was changed about a task on its form.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskEdit {
    /// The occurrence the form showed.
    pub number: u32,
    /// As the form showed it. Only what differs from it is changed.
    pub before: TaskDraft,
    pub after: TaskDraft,
}

/// What is left to do about an edit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditStep {
    Apply,
    /// An earlier try got that far. Applying it again would undo what
    /// happened since.
    AlreadyDone,
}

/// Why a change is not made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditProblem {
    Invalid(TaskProblem),
    /// The task is no longer as the form showed it.
    OutOfDate,
}

/// Who is to take care of a task.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskAssignment {
    /// The occurrence the page showed.
    pub number: u32,
    /// Missing if nobody has taken it on.
    pub assignee: Option<MemberId>,
    pub scope: AssignmentScope,
    /// A word to whoever is asked.
    pub note: String,
    /// Whoever is asked hears of it at once.
    pub is_urgent: bool,
}

/// How long somebody takes care of a recurring task.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AssignmentScope {
    OnlyThisTime,
    FromNowOn,
}

/// Why a task cannot be saved with this input.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum TaskProblem {
    TitleMissing,
    TitleTooLong,
    NotesTooLong,
    /// Somebody else takes care of it, or the one who is asked would not hear
    /// of it.
    CannotAsk,
    /// It would disappear for that person without a word.
    AssignedToSomeoneElse,
    /// The family would get the task without its date.
    DateUnreadable,
    /// A weekly rhythm without a weekday.
    NoWeekday,
    /// Every zero or far too many days, weeks, months or years.
    EveryOutOfRange,
    /// The first date would be after the last one the calendar knows.
    DateOutOfRange,
    /// More follows than somebody can see through.
    TooManySteps,
    /// The title of something that follows is missing or too long.
    StepTitleUnusable,
    StepDaysOutOfRange,
    /// It asks for a size of something without a usable name.
    SizeLabelUnusable,
    /// Everybody can see sizes, so a private task cannot ask for one.
    SizeQuestionPrivate,
    /// It follows from another task and has to stay where that one is.
    FollowsAnother,
}

/// A task and the kind of area it is kept in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskEntry {
    pub task: Task,
    pub visibility: Visibility,
    /// What it belongs to, only for reading. See `TaskLinks`.
    pub responsibility: Option<Responsibility>,
    /// Whatever was done elsewhere has ended its rhythm, only for reading.
    pub is_ended: bool,
    /// Another app wrote a due date that this one cannot read.
    pub has_unreadable_due: bool,
    /// Another app wrote a question that this one cannot read. Then it cannot
    /// be done here: nothing would follow.
    pub has_unreadable_question: bool,
}

#[cfg(test)]
pub(crate) mod test_data {
    use std::collections::BTreeSet;

    use super::*;
    use crate::household::{TaskId, Timestamp};

    /// A task with nothing but a title.
    pub fn task_entry(number: u8, visibility: Visibility) -> TaskEntry {
        TaskEntry {
            has_unreadable_question: false,
            is_ended: false,
            task: Task {
                gift_for: None,
                question: None,
                last_date: None,
                next_steps: Vec::new(),
                origin: None,
                notes: String::new(),
                offers: Vec::new(),
                task_id: TaskId::from_bytes([number; 16]),
                title: format!("Task {number}"),
                assignee: None,
                person_ids: BTreeSet::new(),
                due: None,
                completions: Vec::new(),
                created_at: Timestamp { unix_millis: 7 },
                trashed_at: None,
                substitute: None,
                open_number: None,
                responsibility_id: None,
                assignment_id: None,
            },
            visibility,
            has_unreadable_due: false,
            responsibility: None,
        }
    }
}
