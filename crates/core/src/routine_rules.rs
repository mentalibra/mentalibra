//! Rules for routines.

use crate::{
    routine::{Routine, RoutineStep},
    routine_draft::{RoutineDraft, RoutineProblem},
};

/// Most characters of a title.
const MAX_CHARS: usize = 200;
const MAX_STEPS: usize = 20;
/// Of one step.
const MAX_MINUTES: u16 = 240;
/// Of all steps together: twelve hours.
const MAX_TOTAL_MINUTES: u16 = 12 * 60;
const MAX_LEAD_MINUTES: u16 = 240;

/// Decides what may be saved as a routine and what can be calculated.
#[derive(Debug)]
pub struct RoutineRules;

impl RoutineRules {
    /// What is wrong with the draft, if anything is.
    pub fn check(draft: &RoutineDraft) -> Result<(), RoutineProblem> {
        if draft.title.trim().is_empty() {
            return Err(RoutineProblem::TitleMissing);
        }
        check_length(&draft.title)?;
        if draft.weekdays.is_empty() {
            return Err(RoutineProblem::NoWeekday);
        }
        check_steps(&draft.steps)?;
        if draft.lead_minutes > MAX_LEAD_MINUTES {
            return Err(RoutineProblem::LeadOutOfRange);
        }
        if draft.member_ids.is_empty() {
            return Err(RoutineProblem::NoMember);
        }
        Ok(())
    }

    /// Whether the steps can be planned, also while some have no title yet.
    pub fn check_times(steps: &[RoutineStep]) -> Result<(), RoutineProblem> {
        if steps.is_empty() {
            return Err(RoutineProblem::NoStep);
        }
        if steps.len() > MAX_STEPS {
            return Err(RoutineProblem::TooManySteps);
        }
        if steps
            .iter()
            .any(|step| !(1..=MAX_MINUTES).contains(&step.minutes))
        {
            return Err(RoutineProblem::MinutesOutOfRange);
        }
        let total: u16 = steps.iter().map(|step| step.minutes).sum();
        if total > MAX_TOTAL_MINUTES {
            return Err(RoutineProblem::TooLong);
        }
        Ok(())
    }

    /// Whether what is stored makes sense: another device can write anything.
    pub fn is_readable(routine: &Routine) -> bool {
        !routine.weekdays.is_empty()
            && routine.lead_minutes <= MAX_LEAD_MINUTES
            && check_steps(&routine.steps).is_ok()
    }
}

fn check_steps(steps: &[RoutineStep]) -> Result<(), RoutineProblem> {
    RoutineRules::check_times(steps)?;
    if steps.iter().any(|step| step.title.trim().is_empty()) {
        return Err(RoutineProblem::StepTitleMissing);
    }
    steps.iter().try_for_each(|step| check_length(&step.title))
}

/// Characters, not bytes: "ü" has two of them.
fn check_length(title: &str) -> Result<(), RoutineProblem> {
    if title.chars().count() > MAX_CHARS {
        Err(RoutineProblem::TitleTooLong)
    } else {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;
    use crate::routine::test_data::{evening, step};

    fn draft() -> RoutineDraft {
        (&evening()).into()
    }

    fn with_steps(steps: Vec<RoutineStep>) -> RoutineDraft {
        RoutineDraft { steps, ..draft() }
    }

    fn steps(count: u8, minutes: u16) -> Vec<RoutineStep> {
        let numbers = 0..count;
        numbers
            .map(|number| step(number, "Step", minutes))
            .collect()
    }

    #[test]
    fn up_to_the_limits_everything_is_fine() {
        let longest = RoutineDraft {
            title: "ü".repeat(200),
            lead_minutes: 240,
            ..with_steps(vec![step(1, &"ü".repeat(200), 1)])
        };
        for draft in [
            draft(),
            longest,
            with_steps(steps(20, 36)),
            with_steps(steps(3, 240)),
        ] {
            assert_eq!(RoutineRules::check(&draft), Ok(()));
        }
    }

    #[test]
    fn beyond_the_limits_it_says_what_is_wrong() {
        let titled = |title: String| RoutineDraft { title, ..draft() };
        for (draft, problem) in [
            (titled(" ".into()), RoutineProblem::TitleMissing),
            (titled("x".repeat(201)), RoutineProblem::TitleTooLong),
            (
                RoutineDraft {
                    weekdays: Vec::new(),
                    ..draft()
                },
                RoutineProblem::NoWeekday,
            ),
            (with_steps(Vec::new()), RoutineProblem::NoStep),
            (with_steps(steps(21, 1)), RoutineProblem::TooManySteps),
            (with_steps(steps(1, 0)), RoutineProblem::MinutesOutOfRange),
            (with_steps(steps(1, 241)), RoutineProblem::MinutesOutOfRange),
            (
                with_steps([steps(3, 240), steps(1, 1)].concat()),
                RoutineProblem::TooLong,
            ),
            (
                with_steps(vec![step(1, " ", 5)]),
                RoutineProblem::StepTitleMissing,
            ),
            (
                with_steps(vec![step(1, &"x".repeat(201), 5)]),
                RoutineProblem::TitleTooLong,
            ),
            (
                RoutineDraft {
                    lead_minutes: 241,
                    ..draft()
                },
                RoutineProblem::LeadOutOfRange,
            ),
            (
                RoutineDraft {
                    member_ids: BTreeSet::new(),
                    ..draft()
                },
                RoutineProblem::NoMember,
            ),
        ] {
            assert_eq!(RoutineRules::check(&draft), Err(problem));
        }
    }

    #[test]
    fn a_step_without_a_title_can_be_planned_already() {
        assert_eq!(RoutineRules::check_times(&[step(1, "", 5)]), Ok(()));
    }

    #[test]
    fn what_makes_no_sense_is_not_readable() {
        assert!(RoutineRules::is_readable(&evening()));
        let without_steps = Routine {
            steps: Vec::new(),
            ..evening()
        };
        let without_weekdays = Routine {
            weekdays: Vec::new(),
            ..evening()
        };
        let too_early = Routine {
            lead_minutes: 241,
            ..evening()
        };
        for routine in [without_steps, without_weekdays, too_early] {
            assert!(!RoutineRules::is_readable(&routine));
        }
        let latest = Routine {
            lead_minutes: 240,
            ..evening()
        };
        assert!(RoutineRules::is_readable(&latest));
    }
}
