//! Data types of a routine: plain data without behaviour.

use std::collections::BTreeSet;

use jiff::civil::{Date, Time, Weekday};

use crate::{
    household::{MemberId, RoutineId, StepId, Timestamp},
    week_plan::PlanSymbol,
};

/// Something that comes back on some weekdays and has a goal, such as children
/// in bed at eight. When it has to begin is calculated and never stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Routine {
    pub routine_id: RoutineId,
    pub title: String,
    pub goal_time: Time,
    /// Of the device it was created on. It stays when somebody travels.
    pub time_zone: String,
    /// In the order of the week. None if they cannot be read.
    pub weekdays: Vec<Weekday>,
    /// None if they cannot be read.
    pub steps: Vec<RoutineStep>,
    /// What somebody else made of the steps at the same time. Only one of both
    /// counts, and nobody has looked at it yet.
    pub other_steps: Vec<RoutineStep>,
    /// Who carries it out and is reminded.
    pub member_ids: BTreeSet<MemberId>,
    /// Whom it is for.
    pub person_ids: BTreeSet<MemberId>,
    /// How long before the first step the reminder comes.
    pub lead_minutes: u16,
    /// Whether other reminders wait until it is over.
    pub holds_back: bool,
    /// The last day on which it does not take place.
    pub paused_until: Option<Date>,
    /// When somebody last said no to a suggestion.
    pub declined_on: Option<Date>,
    /// In the plan of the week.
    pub symbol: Option<PlanSymbol>,
    pub created_at: Timestamp,
    /// Set while the routine is in the trash.
    pub trashed_at: Option<Timestamp>,
}

/// A step of a routine. A break is a step like any other.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoutineStep {
    /// Stays the same when the step is renamed or moved.
    pub step_id: StepId,
    pub title: String,
    pub minutes: u16,
    pub is_break: bool,
}

/// What would fit better, going by how it went lately.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RoutineSuggestion {
    /// A step usually takes so many minutes.
    LongerStep { step_id: StepId, minutes: u16 },
    /// It usually begins so many minutes later, which leads to this goal.
    LaterStart { minutes: i64, goal_time: Time },
}

/// All it takes to calculate when each step begins.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoutineTimes {
    pub goal_time: Time,
    pub time_zone: String,
    pub steps: Vec<RoutineStep>,
}

/// A step with its place in time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlannedStep {
    pub step: RoutineStep,
    pub begins: Timestamp,
    pub ends: Timestamp,
}

/// A routine on one day.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlannedRoutine {
    pub routine: Routine,
    /// The day of its goal. It may begin on the evening before.
    pub day: Date,
    /// At least one.
    pub steps: Vec<PlannedStep>,
}

#[cfg(test)]
pub(crate) mod test_data {
    use jiff::civil::time;

    use super::*;

    pub const ZONE: &str = "Europe/Berlin";

    pub fn step(number: u8, title: &str, minutes: u16) -> RoutineStep {
        RoutineStep {
            step_id: StepId::from_bytes([number; 16]),
            title: title.into(),
            minutes,
            is_break: false,
        }
    }

    /// The example of the design: children in bed at eight.
    pub fn evening_steps() -> Vec<RoutineStep> {
        vec![
            step(1, "Cook", 30),
            step(2, "Eat", 40),
            RoutineStep {
                is_break: true,
                ..step(3, "Parents' break", 30)
            },
            step(4, "Teeth and pyjamas", 30),
            step(5, "Read", 30),
        ]
    }

    pub const EVERY_DAY: [Weekday; 7] = [
        Weekday::Monday,
        Weekday::Tuesday,
        Weekday::Wednesday,
        Weekday::Thursday,
        Weekday::Friday,
        Weekday::Saturday,
        Weekday::Sunday,
    ];

    /// Every day, carried out by member 1 for person 3.
    pub fn evening() -> Routine {
        Routine {
            routine_id: RoutineId::from_bytes([40; 16]),
            title: "Evening".into(),
            goal_time: time(20, 0, 0, 0),
            time_zone: ZONE.into(),
            weekdays: EVERY_DAY.into(),
            steps: evening_steps(),
            other_steps: Vec::new(),
            member_ids: BTreeSet::from([MemberId::from_bytes([1; 16])]),
            person_ids: BTreeSet::from([MemberId::from_bytes([3; 16])]),
            lead_minutes: 15,
            holds_back: true,
            paused_until: None,
            declined_on: None,
            symbol: None,
            created_at: Timestamp { unix_millis: 7 },
            trashed_at: None,
        }
    }
}
