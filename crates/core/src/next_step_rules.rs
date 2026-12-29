//! Rules for what follows once a task is done.

use crate::{
    next_step::{NextStep, TaskTemplate},
    task_draft::TaskProblem,
    task_rules::{MAX_EVERY, MAX_TITLE_CHARS},
};

const MAX_STEPS: usize = 5;

/// What follows, and what follows after that.
const MAX_LEVELS: usize = 2;

/// Keeps what follows small enough to see through.
#[derive(Debug)]
pub struct NextStepRules;

impl NextStepRules {
    /// What is wrong with the steps, if anything is. Whatever another device
    /// wrote has to pass this, too.
    pub fn check(steps: &[NextStep]) -> Result<(), TaskProblem> {
        check_level(steps, MAX_LEVELS)
    }
}

fn check_level(steps: &[NextStep], levels_left: usize) -> Result<(), TaskProblem> {
    if steps.len() > MAX_STEPS {
        return Err(TaskProblem::TooManySteps);
    }
    let templates = steps.iter().filter_map(|step| match step {
        NextStep::CreateTask(template) => Some(template),
        NextStep::EndSeries | NextStep::EndGroup => None,
    });
    for template in templates {
        let levels_left = levels_left.checked_sub(1);
        let levels_left = levels_left.ok_or(TaskProblem::TooManySteps)?;
        check_template(template)?;
        check_level(&template.next_steps, levels_left)?;
    }
    Ok(())
}

fn check_template(template: &TaskTemplate) -> Result<(), TaskProblem> {
    let title = template.title.trim();
    if title.is_empty() || title.chars().count() > MAX_TITLE_CHARS {
        return Err(TaskProblem::StepTitleUnusable);
    }
    let every = template.repeat_every_days.map(Into::into);
    let days = [Some(template.after_days), every, template.ends_after_days];
    let ends_too_early =
        template.ends_after_days < Some(template.after_days) && template.ends_after_days.is_some();
    if ends_too_early || days.iter().flatten().any(|days| *days > MAX_EVERY) {
        return Err(TaskProblem::StepDaysOutOfRange);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::num::NonZeroU16;

    use super::*;
    use crate::next_step::test_data::{after_listing, template};

    fn check(change: impl FnOnce(&mut TaskTemplate)) -> Result<(), TaskProblem> {
        let mut template = template(1, "Extend", 5);
        change(&mut template);
        NextStepRules::check(&[NextStep::CreateTask(template)])
    }

    #[test]
    fn usual_steps_are_fine() {
        assert_eq!(NextStepRules::check(&[]), Ok(()));
        assert_eq!(NextStepRules::check(&after_listing()), Ok(()));
    }

    #[test]
    fn at_most_five_steps_and_two_levels() {
        let steps = |count| vec![NextStep::CreateTask(template(1, "Extend", 5)); count];
        assert_eq!(NextStepRules::check(&steps(5)), Ok(()));
        let too_many = Err(TaskProblem::TooManySteps);
        assert_eq!(NextStepRules::check(&steps(6)), too_many);
        assert_eq!(NextStepRules::check(&vec![NextStep::EndGroup; 6]), too_many);
        assert_eq!(check(|it| it.next_steps = steps(5)), Ok(()));
        assert_eq!(check(|it| it.next_steps = steps(6)), too_many);
        let deep = |below| {
            let mut second = template(2, "Again", 1);
            second.next_steps = below;
            check(|it| it.next_steps = vec![NextStep::CreateTask(second)])
        };
        assert_eq!(deep(vec![NextStep::EndSeries]), Ok(()));
        assert_eq!(deep(steps(1)), too_many);
    }

    #[test]
    fn every_step_has_a_title_and_possible_days() {
        let odd_title = Err(TaskProblem::StepTitleUnusable);
        assert_eq!(check(|it| it.title = " ".to_owned()), odd_title);
        assert_eq!(check(|it| it.title = "ß".repeat(200)), Ok(()));
        assert_eq!(check(|it| it.title = "ß".repeat(201)), odd_title);
        let odd_days = Err(TaskProblem::StepDaysOutOfRange);
        assert_eq!(check(|it| it.after_days = 999), Ok(()));
        assert_eq!(check(|it| it.after_days = 1000), odd_days);
        let every = |days| check(|it| it.repeat_every_days = NonZeroU16::new(days));
        assert_eq!((every(999), every(1000)), (Ok(()), odd_days));
        let ends = |days| check(|it| it.ends_after_days = Some(days));
        assert_eq!((ends(4), ends(5)), (odd_days, Ok(())));
        assert_eq!((ends(999), ends(1000)), (Ok(()), odd_days));
    }
}
