//! Data types of the plan of a week: plain data without behaviour.

use std::collections::{BTreeMap, BTreeSet};

use jiff::civil::{Date, Time};

use crate::{
    event_draft::EventEntry,
    household::{EventId, MemberId, RoutineId},
    routine::Routine,
};

/// The name of a picture that comes with the app, such as `school`. A newer
/// app may know more of them.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct PlanSymbol(pub String);

/// What the plan is to show.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WeekPlanScope {
    /// Everybody if there are none.
    pub person_ids: BTreeSet<MemberId>,
    /// Also what is for nobody in particular.
    pub with_unassigned: bool,
    /// Any day of the week to show. Without one it is the usual week: only
    /// what comes back, whatever happens on a single day.
    pub week_of: Option<Date>,
}

/// Everything the plan is made of.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WeekPlanSources {
    /// Whoever uses this device.
    pub me: MemberId,
    pub routines: Vec<Routine>,
    /// Also private ones, which never get into the plan.
    pub events: Vec<EventEntry>,
    pub event_symbols: BTreeMap<EventId, PlanSymbol>,
}

/// One day, in three parts.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WeekPlanDay {
    /// Until noon, and what takes all day.
    pub morning: Vec<WeekPlanItem>,
    /// Until five.
    pub afternoon: Vec<WeekPlanItem>,
    pub evening: Vec<WeekPlanItem>,
}

/// A box in the plan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WeekPlanItem {
    pub target: SymbolTarget,
    pub title: String,
    pub symbol: Option<PlanSymbol>,
    /// When it begins, or the goal of a routine. Missing if it takes all day.
    pub time: Option<Time>,
    /// More than one if it does not take place every week.
    pub every_weeks: u16,
    pub person_ids: BTreeSet<MemberId>,
}

/// What a picture belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SymbolTarget {
    Event(EventId),
    Routine(RoutineId),
}
