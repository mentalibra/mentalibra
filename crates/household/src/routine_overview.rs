//! What the page of the routines shows.

use std::cmp::Reverse;

use jiff::civil::Time;
use mentalibra_core::{
    household::MemberId,
    local_time::LocalTime,
    routine::{PlannedStep, Routine, RoutineTimes},
    routine_rules::RoutineRules,
    routine_schedule::RoutineSchedule,
    time_zone_conversion::TimeZoneConversion,
};

use crate::{
    dialog::{PersonName, RoutineFilter, RoutineRow, StepRow},
    list_draft_mapping::shorten,
};

/// Selects and sorts routines.
#[derive(Debug)]
pub(crate) struct RoutineOverview;

impl RoutineOverview {
    /// In the order of the day. Trash begins with the latest one.
    pub fn build(
        filter: RoutineFilter,
        mut routines: Vec<Routine>,
        persons: &[PersonName],
        local_time: &LocalTime,
    ) -> Vec<RoutineRow> {
        routines.retain(|routine| routine.trashed_at.is_some() == (filter == RoutineFilter::Trash));
        routines.sort_by_key(|routine| {
            // Only routines in the trash have been trashed.
            let trashed_at = Reverse(routine.trashed_at);
            (trashed_at, routine.goal_time, routine.routine_id)
        });
        let routines = routines.iter();
        routines
            .map(|routine| create_row(routine, persons, local_time))
            .collect()
    }

    /// The steps with the time each begins, on the clock of the routine.
    pub fn list_steps(steps: &[PlannedStep], time_zone: &str) -> Vec<StepRow> {
        let begins = |step: &PlannedStep| {
            let begins = TimeZoneConversion::to_datetime(step.begins, time_zone).ok()?;
            Some(begins.time())
        };
        steps
            .iter()
            .filter_map(|step| Some((step, begins(step)?).into()))
            .collect()
    }
}

fn create_row(routine: &Routine, persons: &[PersonName], local_time: &LocalTime) -> RoutineRow {
    let is_known = RoutineRules::is_readable(routine);
    let starts_at = find_start(routine, local_time).filter(|_| is_known);
    let with_other_steps = Routine {
        steps: routine.other_steps.clone(),
        ..routine.clone()
    };
    // What nobody could save is not worth a question.
    let can_choose = is_known && RoutineRules::is_readable(&with_other_steps);
    let other_steps = with_other_steps.steps.iter();
    RoutineRow {
        routine_id: routine.routine_id.to_string(),
        title: shorten(&routine.title),
        starts_at,
        other_time_zone: (routine.time_zone != local_time.time_zone)
            .then(|| shorten(&routine.time_zone)),
        person_names: list_names(routine, persons),
        paused_until: routine
            .paused_until
            .filter(|last_day| *last_day >= local_time.today),
        draft: routine.into(),
        other_steps: other_steps.filter(|_| can_choose).map(Into::into).collect(),
        is_readable: starts_at.is_some(),
    }
}

fn find_start(routine: &Routine, local_time: &LocalTime) -> Option<Time> {
    let times = RoutineTimes {
        goal_time: routine.goal_time,
        time_zone: routine.time_zone.clone(),
        steps: routine.steps.clone(),
    };
    let steps = RoutineSchedule::plan(&times, local_time.today).ok()?;
    let rows = RoutineOverview::list_steps(steps.get(..1)?, &routine.time_zone);
    rows.first().map(|row| row.begins)
}

/// Whoever left the household is left out.
fn list_names(routine: &Routine, persons: &[PersonName]) -> Vec<String> {
    let is_for = |person: &&PersonName| {
        MemberId::parse(&person.person_id).is_some_and(|id| routine.person_ids.contains(&id))
    };
    let persons = persons.iter().filter(is_for);
    persons.map(|person| person.name.clone()).collect()
}
