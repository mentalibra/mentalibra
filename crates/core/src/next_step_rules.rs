//! Rules for what follows once a task is done.

use crate::{
    next_step::{NextStep, TaskTemplate},
    question::Question,
    size_rules::SizeRules,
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

    /// The same for the steps after each answer.
    pub fn check_question(question: &Question) -> Result<(), TaskProblem> {
        check_question(question, MAX_LEVELS)
    }

    /// Whether anything ever asks for a size.
    pub fn asks_for_size(question: Option<&Question>, steps: &[NextStep]) -> bool {
        let is_asked = match question {
            Some(Question::Size { .. }) => true,
            Some(Question::YesNo { on_yes, on_no }) => {
                Self::asks_for_size(None, on_yes) || Self::asks_for_size(None, on_no)
            }
            None => false,
        };
        let mut templates = templates_in(steps);
        is_asked || templates.any(|it| Self::asks_for_size(it.question.as_ref(), &it.next_steps))
    }
}

fn check_level(steps: &[NextStep], levels_left: usize) -> Result<(), TaskProblem> {
    if steps.len() > MAX_STEPS {
        return Err(TaskProblem::TooManySteps);
    }
    for template in templates_in(steps) {
        let levels_left = levels_left.checked_sub(1);
        let levels_left = levels_left.ok_or(TaskProblem::TooManySteps)?;
        check_template(template)?;
        check_level(&template.next_steps, levels_left)?;
        if let Some(question) = &template.question {
            check_question(question, levels_left)?;
        }
    }
    Ok(())
}

fn check_question(question: &Question, levels_left: usize) -> Result<(), TaskProblem> {
    match question {
        Question::YesNo { on_yes, on_no } => {
            check_level(on_yes, levels_left)?;
            check_level(on_no, levels_left)
        }
        Question::Size { kind, on_new, .. } => {
            SizeRules::check_kind(kind).map_err(|_| TaskProblem::SizeLabelUnusable)?;
            check_level(on_new, levels_left)
        }
    }
}

fn templates_in(steps: &[NextStep]) -> impl Iterator<Item = &TaskTemplate> {
    steps.iter().filter_map(|step| match step {
        NextStep::CreateTask(template) => Some(template),
        NextStep::EndSeries | NextStep::EndGroup => None,
    })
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
    use crate::{
        household::MemberId,
        next_step::test_data::{after_listing, template},
        question::test_data::{shoes_fit, sold},
        size::SizeKind,
    };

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
    fn the_steps_after_an_answer_follow_the_same_rules() {
        let steps = |count| vec![NextStep::CreateTask(template(1, "Extend", 5)); count];
        let yes_no = |on_yes, on_no| Question::YesNo { on_yes, on_no };
        let size = |on_new| match shoes_fit() {
            Question::Size {
                person_id, kind, ..
            } => Question::Size {
                person_id,
                kind,
                on_new,
            },
            other => other,
        };
        let too_many = Err(TaskProblem::TooManySteps);
        for (question, expected) in [
            (yes_no(steps(5), steps(5)), Ok(())),
            (yes_no(steps(6), steps(0)), too_many),
            (yes_no(steps(0), steps(6)), too_many),
            (size(steps(5)), Ok(())),
            (size(steps(6)), too_many),
        ] {
            assert_eq!(NextStepRules::check_question(&question), expected);
            assert_eq!(check(|it| it.question = Some(question)), expected);
        }
        // Two levels, however they are reached.
        let ask = |on_yes| {
            NextStep::CreateTask(TaskTemplate {
                question: Some(yes_no(on_yes, Vec::new())),
                ..template(1, "Sold?", 5)
            })
        };
        let deep = |below| NextStepRules::check_question(&yes_no(vec![ask(below)], Vec::new()));
        assert_eq!(deep(steps(1)), Ok(()));
        assert_eq!(deep(vec![ask(steps(1))]), too_many);
        let unnamed = Question::Size {
            person_id: MemberId::from_bytes([1; 16]),
            kind: SizeKind::Other(String::new()),
            on_new: Vec::new(),
        };
        let expected = Err(TaskProblem::SizeLabelUnusable);
        assert_eq!(NextStepRules::check_question(&unnamed), expected);
    }

    #[test]
    fn a_question_for_a_size_is_found_wherever_it_is() {
        let asks = |question: Option<Question>, steps: &[NextStep]| {
            NextStepRules::asks_for_size(question.as_ref(), steps)
        };
        let later = [NextStep::CreateTask(TaskTemplate {
            question: Some(shoes_fit()),
            ..template(1, "Later", 5)
        })];
        let after_later = [NextStep::CreateTask(TaskTemplate {
            next_steps: later.to_vec(),
            ..template(1, "Before", 5)
        })];
        let yes_no = |on_yes: &[NextStep], on_no: &[NextStep]| {
            Some(Question::YesNo {
                on_yes: on_yes.to_vec(),
                on_no: on_no.to_vec(),
            })
        };
        assert!(asks(Some(shoes_fit()), &[]));
        assert!(asks(None, &later));
        assert!(asks(None, &after_later));
        assert!(asks(yes_no(&later, &[]), &[]));
        assert!(asks(yes_no(&[], &later), &[]));
        assert!(!asks(None, &after_listing()));
        assert!(!asks(Some(sold()), &after_listing()));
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
