//! Data types of a run: plain data without behaviour.

use jiff::civil::Date;
use serde::Serialize;

use crate::{
    household::{PlanId, RoutineId, StepId, Timestamp},
    routine::{PlannedRoutine, RoutineStep},
};

/// A routine on one day.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RunKey {
    pub routine_id: RoutineId,
    /// The day of its goal where the routine belongs.
    pub day: Date,
}

/// What happened with a routine on one day. Who tapped is not known. Until
/// somebody taps there is only the plan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoutineRun {
    pub key: RunKey,
    /// The one it began with, or what the routine says until then.
    pub plan: RunPlan,
    /// Each step at most once.
    pub begun: Vec<BegunStep>,
    /// Of one step, the longest counts.
    pub extensions: Vec<StepExtension>,
    /// The step during which somebody finished, and when.
    pub finished: Option<BegunStep>,
    /// Not on this day.
    pub is_skipped: bool,
}

/// The steps and the goal of one day. Changing the routine does not change it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunPlan {
    pub plan_id: PlanId,
    pub steps: Vec<RoutineStep>,
    pub goal: Timestamp,
}

/// That somebody tapped, when, and which plan they saw.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BegunStep {
    pub step_id: StepId,
    pub at: Timestamp,
    pub plan_id: PlanId,
}

/// That a step takes longer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StepExtension {
    pub step_id: StepId,
    /// All additional ones together, so that nobody adds them twice.
    pub minutes: u16,
    pub plan_id: PlanId,
}

/// How far a run is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunProgress {
    pub state: RunState,
    /// In the order of the plan.
    pub steps: Vec<RunStep>,
    pub goal: Timestamp,
    pub forecast: RunForecast,
    /// When it is over, as far as the taps say. It does not move by itself.
    pub hold_until: Timestamp,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum RunState {
    /// Nobody has begun.
    Planned,
    Running,
    Finished,
    /// Not on this day.
    Skipped,
}

/// A step with its place in the run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunStep {
    pub step: RoutineStep,
    pub extra_minutes: u16,
    pub state: RunStepState,
    /// When it began, or when it is going to.
    pub begins: Timestamp,
    /// By its length. Whether somebody goes on is another question.
    pub ends: Timestamp,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum RunStepState {
    Ahead,
    Current,
    Done,
    LeftOut,
}

/// What to say about the goal. A few minutes are not worth mentioning.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunForecast {
    OnTime,
    /// The new goal, rounded up to five minutes.
    Later(Timestamp),
    /// Minutes left over.
    Spare(i64),
}

/// A routine on one day and what has happened with it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoutineDay {
    pub planned: PlannedRoutine,
    pub progress: RunProgress,
}

#[cfg(test)]
pub(crate) mod test_data {
    use jiff::civil::date;

    use super::*;
    use crate::{
        reminder::test_data::moment, routine::test_data::evening, run_plan_factory::RunPlanFactory,
    };

    pub const DAY: Date = date(2027, 1, 7);

    /// The time on this evening.
    pub fn clock(hour: i8, minute: i8) -> Timestamp {
        moment(DAY, hour, minute)
    }

    /// The evening of the design as it was planned: from 17:20 to 20:00.
    pub fn planned() -> RoutineRun {
        let routine = evening();
        RoutineRun {
            key: RunKey {
                routine_id: routine.routine_id,
                day: DAY,
            },
            plan: RunPlanFactory::create(&routine, DAY).unwrap(),
            begun: Vec::new(),
            extensions: Vec::new(),
            finished: None,
            is_skipped: false,
        }
    }

    pub const fn step_id(number: u8) -> StepId {
        StepId::from_bytes([number; 16])
    }
}
