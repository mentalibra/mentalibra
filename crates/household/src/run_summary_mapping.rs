//! Turns a run into what the pages show.

use jiff::civil::{Date, Time};
use mentalibra_core::{
    household::Timestamp,
    local_time::LocalTime,
    routine::Routine,
    run::{RunForecast, RunProgress, RunStep},
    time_zone_conversion::TimeZoneConversion,
};

use crate::{
    dialog::{RunKey, RunStepRow, RunSummary, StepRow},
    list_draft_mapping::shorten,
};

/// All times are on the clock of the routine.
impl From<(&Routine, Date, RunProgress, &LocalTime)> for RunSummary {
    fn from(
        (routine, day, progress, local_time): (&Routine, Date, RunProgress, &LocalTime),
    ) -> Self {
        let zone = &routine.time_zone;
        let steps = progress.steps.iter();
        Self {
            key: RunKey {
                routine_id: routine.routine_id.to_string(),
                day,
            },
            title: shorten(&routine.title),
            state: progress.state,
            steps: steps.map(|step| to_row(step, zone)).collect(),
            goal_time: to_time(progress.goal, zone),
            expected_time: match progress.forecast {
                RunForecast::Later(end) => Some(to_time(end, zone)),
                RunForecast::OnTime | RunForecast::Spare(_) => None,
            },
            spare_minutes: match progress.forecast {
                RunForecast::Spare(minutes) => Some(minutes),
                RunForecast::OnTime | RunForecast::Later(_) => None,
            },
            other_time_zone: (*zone != local_time.time_zone).then(|| zone.clone()),
        }
    }
}

fn to_row(planned: &RunStep, time_zone: &str) -> RunStepRow {
    let step = &planned.step;
    RunStepRow {
        step: StepRow {
            step_id: step.step_id.to_string(),
            title: shorten(&step.title),
            begins: to_time(planned.begins, time_zone),
            minutes: step.minutes,
            is_break: step.is_break,
        },
        extra_minutes: planned.extra_minutes,
        state: planned.state,
    }
}

/// Only an unknown time zone has no time, and such a routine has no run.
fn to_time(at: Timestamp, time_zone: &str) -> Time {
    TimeZoneConversion::to_datetime(at, time_zone).map_or(Time::MIN, |at| at.time())
}
