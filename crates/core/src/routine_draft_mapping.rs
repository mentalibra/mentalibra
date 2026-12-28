//! Turns a routine into what its form begins with.

use crate::{
    routine::{Routine, RoutineStep},
    routine_draft::RoutineDraft,
};

/// Spaces around the titles are left out, as they are of what was typed.
impl From<&Routine> for RoutineDraft {
    fn from(routine: &Routine) -> Self {
        let steps = routine.steps.iter().cloned();
        Self {
            title: routine.title.trim().to_owned(),
            goal_time: routine.goal_time,
            weekdays: routine.weekdays.clone(),
            steps: steps
                .map(|step| RoutineStep {
                    title: step.title.trim().to_owned(),
                    ..step
                })
                .collect(),
            member_ids: routine.member_ids.clone(),
            person_ids: routine.person_ids.clone(),
            lead_minutes: routine.lead_minutes,
            holds_back: routine.holds_back,
            paused_until: routine.paused_until,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::routine::test_data::{evening, step};

    #[test]
    fn spaces_around_titles_make_no_difference() {
        let tidy = Routine {
            steps: vec![step(1, "Cook", 30)],
            ..evening()
        };
        let untidy = Routine {
            title: " Evening ".into(),
            steps: vec![step(1, " Cook ", 30)],
            ..evening()
        };
        assert_eq!(RoutineDraft::from(&untidy), RoutineDraft::from(&tidy));
        assert_eq!(RoutineDraft::from(&tidy).title, "Evening");
        assert_eq!(RoutineDraft::from(&tidy).steps, tidy.steps);
    }
}
