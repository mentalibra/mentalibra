//! Turns what a page sends about a routine into a draft, and back.

use std::collections::BTreeSet;

use jiff::civil::Weekday;
use mentalibra_core::{
    household::{MemberId, StepId},
    routine::{Routine, RoutineStep},
    routine_draft::RoutineDraft,
};

use crate::dialog::{RoutineInput, StepInput};

/// Spaces around the titles are left out. The page hands back identifiers it
/// was given, and every new step got one before. Anything else names nobody.
impl From<RoutineInput> for RoutineDraft {
    fn from(input: RoutineInput) -> Self {
        // Always in the same order, whatever was tapped first.
        let weekdays: BTreeSet<_> = input.weekdays.into_iter().collect();
        let weekdays = weekdays.into_iter();
        Self {
            title: input.title.trim().to_owned(),
            goal_time: input.goal_time,
            weekdays: weekdays
                .filter_map(|day| Weekday::from_monday_one_offset(day).ok())
                .collect(),
            steps: input.steps.into_iter().filter_map(create_step).collect(),
            member_ids: parse_ids(&input.member_ids),
            person_ids: parse_ids(&input.person_ids),
            lead_minutes: input.lead_minutes,
            holds_back: input.holds_back,
            paused_until: input.paused_until,
        }
    }
}

fn create_step(input: StepInput) -> Option<RoutineStep> {
    Some(RoutineStep {
        step_id: StepId::parse(&input.step_id?)?,
        title: input.title.trim().to_owned(),
        minutes: input.minutes,
        is_break: input.is_break,
    })
}

/// What the form begins with.
impl From<&Routine> for RoutineInput {
    fn from(routine: &Routine) -> Self {
        let weekdays = routine.weekdays.iter();
        Self {
            title: routine.title.clone(),
            goal_time: routine.goal_time,
            time_zone: Some(routine.time_zone.clone()),
            weekdays: weekdays.map(|day| day.to_monday_one_offset()).collect(),
            steps: routine.steps.iter().map(Into::into).collect(),
            member_ids: routine.member_ids.iter().map(ToString::to_string).collect(),
            person_ids: routine.person_ids.iter().map(ToString::to_string).collect(),
            lead_minutes: routine.lead_minutes,
            holds_back: routine.holds_back,
            paused_until: routine.paused_until,
        }
    }
}

impl From<&RoutineStep> for StepInput {
    fn from(step: &RoutineStep) -> Self {
        Self {
            step_id: Some(step.step_id.to_string()),
            title: step.title.clone(),
            minutes: step.minutes,
            is_break: step.is_break,
        }
    }
}

fn parse_ids(ids: &[String]) -> BTreeSet<MemberId> {
    ids.iter().filter_map(|id| MemberId::parse(id)).collect()
}

#[cfg(test)]
mod tests {
    use jiff::civil::{date, time};

    use super::*;

    #[test]
    fn a_draft_is_what_was_typed_without_the_disorder() {
        let step_id = StepId::from_bytes([1; 16]);
        let member = MemberId::from_bytes([7; 16]);
        let input = RoutineInput {
            title: " Evening ".into(),
            goal_time: time(20, 0, 0, 0),
            time_zone: None,
            weekdays: vec![7, 1, 7, 9],
            steps: vec![StepInput {
                step_id: Some(step_id.to_string()),
                title: " Eat ".into(),
                minutes: 20,
                is_break: true,
            }],
            member_ids: vec![member.to_string(), "nobody".into()],
            person_ids: Vec::new(),
            lead_minutes: 10,
            holds_back: true,
            paused_until: Some(date(2027, 1, 3)),
        };
        let draft = RoutineDraft::from(input);
        let expected = RoutineDraft {
            title: "Evening".into(),
            goal_time: time(20, 0, 0, 0),
            weekdays: vec![Weekday::Monday, Weekday::Sunday],
            steps: vec![RoutineStep {
                step_id,
                title: "Eat".into(),
                minutes: 20,
                is_break: true,
            }],
            member_ids: BTreeSet::from([member]),
            person_ids: BTreeSet::new(),
            lead_minutes: 10,
            holds_back: true,
            paused_until: Some(date(2027, 1, 3)),
        };
        assert_eq!(draft, expected);
    }
}
