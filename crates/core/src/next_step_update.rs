//! Names for steps somebody changed.

use crate::{
    household::NextStepId,
    next_step::{NextStep, TaskTemplate},
};

/// Gives every step another identifier once it says something else. Otherwise
/// what was changed about a task that followed from the step as it was would
/// count for the new one, too.
#[derive(Debug)]
pub struct NextStepUpdate;

impl NextStepUpdate {
    /// Steps that are still as they were `before` keep theirs, but only once
    /// each.
    pub fn renew(
        before: &[NextStep],
        after: Vec<NextStep>,
        draw_id: &mut impl FnMut() -> NextStepId,
    ) -> Vec<NextStep> {
        let mut unused = before.to_vec();
        let steps = after.into_iter().map(|step| {
            let known = unused.iter().position(|unused| *unused == step);
            if let Some(known) = known {
                return unused.remove(known);
            }
            match step {
                NextStep::CreateTask(template) => {
                    let inner = find_inner(before, template.step_id);
                    let next_steps = Self::renew(inner, template.next_steps, draw_id);
                    NextStep::CreateTask(TaskTemplate {
                        step_id: draw_id(),
                        next_steps,
                        ..template
                    })
                }
                NextStep::EndSeries | NextStep::EndGroup => step,
            }
        });
        steps.collect()
    }
}

/// What followed from the step until now.
fn find_inner(steps: &[NextStep], step_id: NextStepId) -> &[NextStep] {
    let mut inner = steps.iter().filter_map(|step| match step {
        NextStep::CreateTask(template) if template.step_id == step_id => {
            Some(&*template.next_steps)
        }
        _ => None,
    });
    inner.next().unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::next_step::test_data::{after_listing, template};

    /// Counts up from 100.
    fn renew(before: &[NextStep], after: Vec<NextStep>) -> Vec<NextStep> {
        let mut number = 99;
        NextStepUpdate::renew(before, after, &mut || {
            number += 1;
            NextStepId::from_bytes([number | 0x80; 16])
        })
    }

    fn create(number: u8, title: &str, next_steps: Vec<NextStep>) -> NextStep {
        NextStep::CreateTask(TaskTemplate {
            next_steps,
            ..template(number, title, 1)
        })
    }

    #[test]
    fn steps_nobody_changed_keep_their_names() {
        assert_eq!(renew(&after_listing(), after_listing()), after_listing());
        let mut turned = after_listing();
        turned.reverse();
        assert_eq!(renew(&after_listing(), turned.clone()), turned);
    }

    #[test]
    fn a_changed_step_gets_a_new_name_and_so_does_a_new_one() {
        let inner = || create(2, "Tell the others", Vec::new());
        let before = [create(1, "Sold?", vec![inner()]), NextStep::EndSeries];
        let after = vec![
            create(
                1,
                "Is it sold?",
                vec![inner(), create(0, "Celebrate", Vec::new())],
            ),
            NextStep::EndGroup,
            create(0, "Extend", Vec::new()),
        ];
        let expected = [
            create(
                101,
                "Is it sold?",
                vec![inner(), create(100, "Celebrate", Vec::new())],
            ),
            NextStep::EndGroup,
            create(102, "Extend", Vec::new()),
        ];
        assert_eq!(renew(&before, after), expected);
    }

    #[test]
    fn a_change_further_down_counts_too() {
        let before = [create(
            1,
            "Sold?",
            vec![create(2, "Tell the others", Vec::new())],
        )];
        let after = vec![create(1, "Sold?", vec![create(2, "Tell Sam", Vec::new())])];
        let expected = [create(
            101,
            "Sold?",
            vec![create(100, "Tell Sam", Vec::new())],
        )];
        assert_eq!(renew(&before, after), expected);
    }

    #[test]
    fn two_steps_never_share_a_name() {
        let step = || create(1, "Sold?", Vec::new());
        let expected = [step(), create(100, "Sold?", Vec::new())];
        assert_eq!(renew(&[step()], vec![step(), step()]), expected);
    }
}
