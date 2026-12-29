//! What the user typed about a routine: plain data without behaviour.

use std::collections::BTreeSet;

use jiff::civil::{Date, Time, Weekday};
use serde::Serialize;

use crate::{
    household::{MemberId, RoutineId},
    routine::RoutineStep,
};

/// A routine as it was typed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoutineDraft {
    pub title: String,
    pub goal_time: Time,
    /// In the order of the week, once each.
    pub weekdays: Vec<Weekday>,
    pub steps: Vec<RoutineStep>,
    pub member_ids: BTreeSet<MemberId>,
    pub person_ids: BTreeSet<MemberId>,
    pub lead_minutes: u16,
    pub holds_back: bool,
    pub paused_until: Option<Date>,
}

/// What was changed about a routine on its form.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoutineEdit {
    pub routine_id: RoutineId,
    /// As the form showed it.
    pub before: RoutineDraft,
    pub after: RoutineDraft,
}

/// Why a routine cannot be saved with this input.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum RoutineProblem {
    TitleMissing,
    /// The one of the routine or of a step.
    TitleTooLong,
    NoWeekday,
    NoStep,
    TooManySteps,
    StepTitleMissing,
    MinutesOutOfRange,
    /// All steps together.
    TooLong,
    LeadOutOfRange,
    NoMember,
}
