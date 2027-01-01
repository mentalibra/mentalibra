//! What the page of the routines shows.

use std::cmp::Reverse;

use jiff::{ToSpan, civil::Time};
use mentalibra_core::{
    household::MemberId,
    local_time::LocalTime,
    routine::{PlannedStep, Routine, RoutineSuggestion, RoutineTimes},
    routine_rules::RoutineRules,
    routine_schedule::RoutineSchedule,
    time_zone_conversion::TimeZoneConversion,
};

use crate::{
    dialog::{PersonName, RoutineFilter, RoutineRow, StepRow, SuggestionRow},
    list_draft_mapping::shorten,
};

/// Selects and sorts routines.
#[derive(Debug)]
pub(crate) struct RoutineOverview;

impl RoutineOverview {
    /// In the order of the day. Trash begins with the latest one.
    pub fn select(filter: RoutineFilter, mut routines: Vec<Routine>) -> Vec<Routine> {
        routines.retain(|routine| routine.trashed_at.is_some() == (filter == RoutineFilter::Trash));
        routines.sort_by_key(|routine| {
            // Only routines in the trash have been trashed.
            let trashed_at = Reverse(routine.trashed_at);
            (trashed_at, routine.goal_time, routine.routine_id)
        });
        routines
    }

    pub fn build<'a>(
        routines: impl Iterator<Item = (&'a Routine, Option<RoutineSuggestion>)>,
        persons: &[PersonName],
        local_time: &LocalTime,
    ) -> Vec<RoutineRow> {
        let rows = routines.map(|(routine, suggestion)| RoutineRow {
            suggestion: suggestion.and_then(|suggestion| describe(routine, suggestion, local_time)),
            ..create_row(routine, persons, local_time)
        });
        rows.collect()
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
        suggestion: None,
    }
}

fn describe(
    routine: &Routine,
    suggestion: RoutineSuggestion,
    local_time: &LocalTime,
) -> Option<SuggestionRow> {
    Some(match suggestion {
        RoutineSuggestion::LongerStep { step_id, minutes } => {
            let mut longer = routine.clone();
            let step = longer.steps.iter_mut().find(|it| it.step_id == step_id)?;
            step.minutes = minutes;
            SuggestionRow::LongerStep {
                step_id: step_id.to_string(),
                title: shorten(&step.title),
                minutes,
                starts_at: find_start(&longer, local_time)?,
            }
        }
        RoutineSuggestion::LaterStart { minutes, goal_time } => SuggestionRow::LaterStart {
            usual_start: find_start(routine, local_time)?.wrapping_add(minutes.minutes()),
            goal_time,
        },
    })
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

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use jiff::civil::Weekday;
    use mentalibra_core::{
        household::{RoutineId, StepId, Timestamp},
        routine::RoutineStep,
    };

    use super::*;

    #[test]
    fn other_steps_are_offered_only_beside_steps_that_can_be_read() {
        let step = |minutes| RoutineStep {
            step_id: StepId::from_bytes([1; 16]),
            title: "Cook".into(),
            minutes,
            is_break: false,
        };
        let count_offered = |steps, other_steps| {
            let routine = Routine {
                routine_id: RoutineId::from_bytes([1; 16]),
                title: "Evening".into(),
                goal_time: Time::constant(20, 0, 0, 0),
                time_zone: "Europe/Berlin".into(),
                weekdays: vec![Weekday::Monday],
                steps,
                other_steps,
                member_ids: BTreeSet::new(),
                person_ids: BTreeSet::new(),
                lead_minutes: 15,
                holds_back: true,
                paused_until: None,
                created_at: Timestamp { unix_millis: 0 },
                trashed_at: None,
                declined_on: None,
                symbol: None,
            };
            let local_time = LocalTime {
                now: Timestamp { unix_millis: 0 },
                today: "2027-01-05".parse().unwrap(),
                time_zone: "Europe/Berlin".into(),
            };
            let rows = RoutineOverview::build([(&routine, None)].into_iter(), &[], &local_time);
            rows[0].other_steps.len()
        };
        assert_eq!(count_offered(vec![step(30)], vec![step(40)]), 1);
        assert_eq!(count_offered(Vec::new(), vec![step(40)]), 0);
        assert_eq!(count_offered(vec![step(30)], vec![step(0)]), 0);
    }
}
