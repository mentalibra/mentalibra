//! What is asked about once more: plain data without behaviour.

use jiff::civil::Date;

use crate::household::{DoingId, MemberId, ResponsibilityId, TaskId, Timestamp};

/// One step of asking again about a task that is still open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FollowUp {
    pub task_id: TaskId,
    /// The occurrence, counted from 1.
    pub number: u32,
    pub title: String,
    pub kind: FollowUpKind,
    /// When it is up. That can be later than now.
    pub at: Timestamp,
}

/// How far it has come.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FollowUpKind {
    /// I hear that it is still open.
    RemindAgain,
    /// I am asked whether somebody should relieve me.
    OfferRelief,
    /// This member is asked to take over, as I agreed before.
    AskRelief(MemberId),
}

/// Until when nothing is asked about an occurrence.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TaskPause {
    pub task_id: TaskId,
    /// The occurrence, counted from 1.
    pub number: u32,
    /// Counting begins anew on this day.
    pub until: Date,
}

/// Whom I would like to be asked if I do not get round to something.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReliefAgreement {
    pub responsibility_id: ResponsibilityId,
    /// It counts for as long as I do it without a break.
    pub doing_id: DoingId,
    /// Missing if nobody is to be asked any more.
    pub relief_member_id: Option<MemberId>,
}

/// What only my own devices know. Nobody else can see or fake it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PrivateFollowUps {
    pub pauses: Vec<TaskPause>,
    pub agreements: Vec<ReliefAgreement>,
}
