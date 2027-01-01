//! Which answers count.

use crate::{
    completion_rules::{CompletionRules, OccurrenceState},
    household::{DeviceId, Timestamp},
    question::{Answer, Question},
    size::SizeProblem,
    size_rules::SizeRules,
    task::Completion,
    task_occurrence::TaskOccurrence,
};

/// Why an answer is not saved.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnswerProblem {
    /// Nothing is asked any more.
    Missing,
    /// Something else is asked by now, or something else would follow.
    OutOfDate,
    Invalid(SizeProblem),
}

/// Decides about answers to questions.
#[derive(Debug)]
pub struct AnswerRules;

impl AnswerRules {
    /// Whether the open occurrence can be answered like this. `shown` is what
    /// the page asked: nobody agrees to what they did not see.
    pub fn check(
        occurrence: &TaskOccurrence,
        number: u32,
        shown: &Question,
        answer: &Answer,
    ) -> Result<(), AnswerProblem> {
        let task = &occurrence.entry.task;
        let is_open = CompletionRules::find_state(occurrence, number) == OccurrenceState::Open;
        if !is_open || task.trashed_at.is_some() || occurrence.entry.has_unreadable_question {
            return Err(AnswerProblem::Missing);
        }
        if task.question.as_ref() != Some(shown) || !fits(shown, answer) {
            return Err(AnswerProblem::OutOfDate);
        }
        if let Answer::NewSize { value, .. } = answer {
            SizeRules::check_value(value).map_err(AnswerProblem::Invalid)?;
        }
        Ok(())
    }

    /// The answer of this device, if it can still be chosen. `shown` is what
    /// the page showed: which device answered, and when. Somebody may have
    /// answered anew on the same device since.
    pub fn check_choice<'a>(
        occurrence: &'a TaskOccurrence,
        number: u32,
        chosen: DeviceId,
        shown: &[(DeviceId, Timestamp)],
    ) -> Result<&'a Completion, AnswerProblem> {
        let disputed = &occurrence.disputed;
        if disputed.first().is_none_or(|first| first.number != number) {
            return Err(AnswerProblem::Missing);
        }
        let is_shown = |it: &Completion| shown.contains(&(it.device_id, it.at));
        let chosen = disputed.iter().find(|it| it.device_id == chosen);
        match chosen {
            Some(chosen) if disputed.iter().all(is_shown) => Ok(chosen),
            _ => Err(AnswerProblem::OutOfDate),
        }
    }
}

fn fits(question: &Question, answer: &Answer) -> bool {
    match (question, answer) {
        (Question::YesNo { .. }, Answer::Yes | Answer::No)
        | (Question::Size { .. }, Answer::SizeFits) => true,
        (
            Question::Size {
                person_id: asked,
                kind: asked_kind,
                ..
            },
            Answer::NewSize {
                person_id, kind, ..
            },
        ) => (asked, asked_kind) == (person_id, kind),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;

    use super::*;
    use crate::{
        household::MemberId,
        next_step::NextStep,
        question::test_data::{new_size, shoes_fit, sold},
        size::{SizeKind, test_data::today},
        task::test_data::completion,
        task_draft::{TaskEntry, test_data::task_entry},
        task_occurrences::TaskOccurrences,
        visibility::Visibility,
    };

    const OUTDATED: Result<(), AnswerProblem> = Err(AnswerProblem::OutOfDate);
    const MISSING: Result<(), AnswerProblem> = Err(AnswerProblem::Missing);

    fn asking(question: Question) -> TaskEntry {
        let mut entry = task_entry(1, Visibility::Shared);
        entry.task.question = Some(question);
        entry
    }

    fn check(entry: TaskEntry, shown: &Question, answer: &Answer) -> Result<(), AnswerProblem> {
        AnswerRules::check(&TaskOccurrences::find(entry, &today()), 1, shown, answer)
    }

    #[test]
    fn each_question_has_its_own_answers() {
        for answer in [Answer::Yes, Answer::No] {
            assert_eq!(check(asking(sold()), &sold(), &answer), Ok(()));
            assert_eq!(check(asking(shoes_fit()), &shoes_fit(), &answer), OUTDATED);
        }
        for answer in [Answer::SizeFits, new_size("31")] {
            assert_eq!(check(asking(shoes_fit()), &shoes_fit(), &answer), Ok(()));
            assert_eq!(check(asking(sold()), &sold(), &answer), OUTDATED);
        }
        let Answer::NewSize {
            person_id, kind, ..
        } = new_size("31")
        else {
            unreachable!()
        };
        let value = "31".to_owned();
        for answer in [
            Answer::NewSize {
                person_id: MemberId::from_bytes([9; 16]),
                kind,
                value: value.clone(),
            },
            Answer::NewSize {
                person_id,
                kind: SizeKind::Clothes,
                value,
            },
        ] {
            assert_eq!(check(asking(shoes_fit()), &shoes_fit(), &answer), OUTDATED);
        }
        let invalid = Err(AnswerProblem::Invalid(SizeProblem::ValueMissing));
        assert_eq!(
            check(asking(shoes_fit()), &shoes_fit(), &new_size("")),
            invalid
        );
    }

    #[test]
    fn only_what_was_shown_and_is_still_asked_can_be_answered() {
        let more = Question::YesNo {
            on_yes: vec![NextStep::EndSeries],
            on_no: Vec::new(),
        };
        assert_eq!(check(asking(more), &sold(), &Answer::Yes), OUTDATED);
        let plain = task_entry(1, Visibility::Shared);
        assert_eq!(check(plain, &sold(), &Answer::Yes), OUTDATED);
        let mut trashed = asking(sold());
        trashed.task.trashed_at = Some(Timestamp { unix_millis: 1 });
        assert_eq!(check(trashed, &sold(), &Answer::Yes), MISSING);
        let mut done = asking(sold());
        done.task.completions = vec![completion(1, date(2026, 12, 1))];
        assert_eq!(check(done, &sold(), &Answer::Yes), MISSING);
        let mut unreadable = asking(sold());
        unreadable.has_unreadable_question = true;
        assert_eq!(check(unreadable, &sold(), &Answer::Yes), MISSING);
        let occurrence = TaskOccurrences::find(asking(sold()), &today());
        let next = AnswerRules::check(&occurrence, 2, &sold(), &Answer::Yes);
        assert_eq!(next, MISSING);
    }

    #[test]
    fn one_of_the_shown_answers_can_be_chosen() {
        let [one, two, three] = [1, 2, 3].map(|number| DeviceId::from_bytes([number; 16]));
        let said = |device_id, answer| Completion {
            device_id,
            answer: Some(answer),
            ..completion(1, date(2026, 12, 1))
        };
        let mut entry = asking(sold());
        entry.task.completions = vec![said(one, Answer::Yes), said(two, Answer::No)];
        let occurrence = TaskOccurrences::find(entry.clone(), &today());
        let at = completion(1, date(2026, 12, 1)).at;
        let choose = |number, chosen, shown: &[DeviceId]| {
            let shown: Vec<_> = shown.iter().map(|id| (*id, at)).collect();
            AnswerRules::check_choice(&occurrence, number, chosen, &shown).cloned()
        };
        assert_eq!(choose(1, two, &[one, two]), Ok(said(two, Answer::No)));
        assert_eq!(
            choose(1, one, &[one, two, three]),
            Ok(said(one, Answer::Yes))
        );
        let outdated = Err(AnswerProblem::OutOfDate);
        assert_eq!(choose(1, two, &[two]), outdated);
        assert_eq!(choose(1, three, &[one, two, three]), outdated);
        assert_eq!(choose(2, two, &[one, two]), Err(AnswerProblem::Missing));
        // Answered anew on the same device in the meantime.
        let earlier = Timestamp { unix_millis: -1 };
        let choice = AnswerRules::check_choice(&occurrence, 1, two, &[(one, at), (two, earlier)]);
        assert_eq!(choice, Err(AnswerProblem::OutOfDate));
        entry.task.completions.pop();
        let settled = TaskOccurrences::find(entry, &today());
        let choice = AnswerRules::check_choice(&settled, 1, one, &[(one, at)]);
        assert_eq!(choice, Err(AnswerProblem::Missing));
    }
}
