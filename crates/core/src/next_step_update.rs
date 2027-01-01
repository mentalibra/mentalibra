//! Names for steps somebody changed.

use crate::{
    household::NextStepId,
    next_step::{NextStep, TaskTemplate},
    question::Question,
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
                    let former = find_template(before, template.step_id);
                    let inner = former.map_or(&[][..], |it| &it.next_steps);
                    let next_steps = Self::renew(inner, template.next_steps, draw_id);
                    let asked = former.and_then(|it| it.question.as_ref());
                    let question = template.question;
                    let question = question.map(|it| Self::renew_question(asked, it, draw_id));
                    NextStep::CreateTask(TaskTemplate {
                        question,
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

    /// The same for the steps after each answer. Those of another kind of
    /// question are all new, and so are those about another size.
    pub fn renew_question(
        before: Option<&Question>,
        after: Question,
        draw_id: &mut impl FnMut() -> NextStepId,
    ) -> Question {
        match after {
            Question::YesNo { on_yes, on_no } => {
                let former = match before {
                    Some(Question::YesNo { on_yes, on_no }) => [&on_yes[..], &on_no[..]],
                    _ => [&[][..], &[][..]],
                };
                Question::YesNo {
                    on_yes: Self::renew(former[0], on_yes, draw_id),
                    on_no: Self::renew(former[1], on_no, draw_id),
                }
            }
            Question::Size {
                person_id,
                kind,
                on_new,
            } => {
                // The identifier of the task does not tell whose size it was.
                let former = match before {
                    Some(Question::Size {
                        person_id: asked,
                        kind: asked_kind,
                        on_new,
                    }) if (asked, asked_kind) == (&person_id, &kind) => &on_new[..],
                    _ => &[][..],
                };
                Question::Size {
                    person_id,
                    kind,
                    on_new: Self::renew(former, on_new, draw_id),
                }
            }
        }
    }
}

/// The step as it was.
fn find_template(steps: &[NextStep], step_id: NextStepId) -> Option<&TaskTemplate> {
    steps.iter().find_map(|step| match step {
        NextStep::CreateTask(template) if template.step_id == step_id => Some(template),
        _ => None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        household::MemberId,
        next_step::test_data::{after_listing, template},
        size::{SizeKind, test_data::draft},
    };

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
    fn each_step_is_compared_with_itself() {
        let inner = |number| vec![create(number, "Tell the others", Vec::new())];
        let before = [create(1, "Sold?", inner(3)), create(2, "Paid?", inner(4))];
        let after = vec![create(2, "Is it paid?", inner(4))];
        let expected = [create(100, "Is it paid?", inner(4))];
        assert_eq!(renew(&before, after), expected);
    }

    #[test]
    fn two_steps_never_share_a_name() {
        let step = || create(1, "Sold?", Vec::new());
        let expected = [step(), create(100, "Sold?", Vec::new())];
        assert_eq!(renew(&[step()], vec![step(), step()]), expected);
    }

    #[test]
    fn steps_after_an_answer_keep_their_names_too() {
        let step = |number, title| create(number, title, Vec::new());
        let yes_no = |on_yes, on_no| Question::YesNo { on_yes, on_no };
        let size = |on_new| Question::Size {
            person_id: draft().person_id,
            kind: draft().kind,
            on_new,
        };
        let renew = |before: Option<&Question>, after| {
            let mut number = 99;
            NextStepUpdate::renew_question(before, after, &mut || {
                number += 1;
                NextStepId::from_bytes([number | 0x80; 16])
            })
        };
        let before = yes_no(vec![step(1, "A")], vec![step(2, "B")]);
        assert_eq!(renew(Some(&before), before.clone()), before);
        let changed = yes_no(vec![step(1, "A")], vec![step(2, "C")]);
        let expected = yes_no(vec![step(1, "A")], vec![step(100, "C")]);
        assert_eq!(renew(Some(&before), changed), expected);
        // An answer has steps of its own.
        let turned = yes_no(vec![step(2, "B")], vec![step(1, "A")]);
        let expected = yes_no(vec![step(100, "B")], vec![step(101, "A")]);
        assert_eq!(renew(Some(&before), turned), expected);
        let sizes = size(vec![step(1, "A")]);
        assert_eq!(renew(Some(&sizes), sizes.clone()), sizes);
        let expected = size(vec![step(100, "A")]);
        assert_eq!(renew(Some(&before), sizes.clone()), expected);
        assert_eq!(renew(None, sizes.clone()), expected);
        // So are those about somebody else or another size.
        for (person_id, kind) in [
            (MemberId::from_bytes([9; 16]), draft().kind),
            (draft().person_id, SizeKind::Other("Helmet".to_owned())),
        ] {
            let other = |number| Question::Size {
                person_id,
                kind: kind.clone(),
                on_new: vec![step(number, "A")],
            };
            assert_eq!(renew(Some(&sizes), other(1)), other(100));
        }
        let expected = yes_no(vec![step(100, "A")], vec![step(101, "B")]);
        assert_eq!(renew(Some(&sizes), before), expected);
    }

    #[test]
    fn a_changed_task_keeps_the_names_after_its_question() {
        let ask = |number, title: &str, on_yes| {
            NextStep::CreateTask(TaskTemplate {
                question: Some(Question::YesNo {
                    on_yes,
                    on_no: Vec::new(),
                }),
                ..template(number, title, 1)
            })
        };
        let inner = || vec![create(2, "Tell the others", Vec::new())];
        let after = vec![ask(1, "Is it sold?", inner())];
        let expected = [ask(100, "Is it sold?", inner())];
        assert_eq!(renew(&[ask(1, "Sold?", inner())], after), expected);
    }
}
