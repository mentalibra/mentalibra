//! Which completions of a task count.

use std::collections::{BTreeMap, BTreeSet};

use crate::{next_step::NextStep, task::Completion, task_occurrence::TaskOccurrence};

/// How far a task is with one of its occurrences.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OccurrenceState {
    Done,
    Open,
    /// The task has not come to it.
    Unknown,
}

/// Decides about completions.
#[derive(Debug)]
pub struct CompletionRules;

impl CompletionRules {
    /// One completion for each occurrence that was done. If several devices
    /// did the same one, an answer counts more than none, then the latest day,
    /// the later time and the larger device identifier: every device comes to
    /// the same result. The
    /// occurrences are in order. They begin at one, so nothing before counts.
    pub fn select_valid(completions: &[Completion]) -> Vec<Completion> {
        let mut completions = completions.to_vec();
        completions.sort_by_key(|completion| (completion.number, rank(completion)));
        // Keeps the first of its kind, so the best has to come first.
        completions.reverse();
        completions.dedup_by_key(|completion| completion.number);
        completions.retain(|completion| completion.number != 0);
        completions.reverse();
        completions
    }

    /// The occurrences to which there are different answers, with all of
    /// them. The same answer is another one if something else follows from it.
    pub fn list_disputed(completions: &[Completion]) -> Vec<Vec<Completion>> {
        let mut answered: BTreeMap<u32, Vec<Completion>> = BTreeMap::new();
        for completion in completions {
            if completion.number > 0 && completion.answer.is_some() {
                let same = answered.entry(completion.number).or_default();
                same.push(completion.clone());
            }
        }
        let has_others = |same: &Vec<Completion>| {
            let meaning = |it: &Completion| (it.answer.clone(), it.next_steps.clone());
            same.iter().any(|it| meaning(it) != meaning(&same[0]))
        };
        answered.into_values().filter(has_others).collect()
    }

    /// The valid ones from which something follows. Until somebody has chosen,
    /// nothing follows from a disputed one: maybe a wrong clock decided which
    /// is valid.
    pub fn select_settled(completions: &[Completion]) -> Vec<Completion> {
        let disputed = Self::list_disputed(completions);
        let disputed: BTreeSet<u32> = disputed.iter().map(|same| same[0].number).collect();
        let mut valid = Self::select_valid(completions);
        valid.retain(|completion| !disputed.contains(&completion.number));
        valid
    }

    /// Only the last occurrence can be undone, and not once the one after it
    /// was given a date of its own. Something that ended with it can always be
    /// brought back.
    pub fn can_reopen(first_open: u32, last: Option<&Completion>, is_ended: bool) -> bool {
        let is_end = |step: &NextStep| matches!(step, NextStep::EndSeries | NextStep::EndGroup);
        last.is_some_and(|last| {
            last.number >= first_open || is_ended && last.next_steps.iter().any(is_end)
        })
    }

    pub fn find_state(occurrence: &TaskOccurrence, number: u32) -> OccurrenceState {
        let current = occurrence.number;
        if occurrence.entry.has_unreadable_due || number == 0 || number > current {
            OccurrenceState::Unknown
        } else if number < current || occurrence.is_done {
            OccurrenceState::Done
        } else {
            OccurrenceState::Open
        }
    }
}

fn rank(completion: &Completion) -> impl Ord + use<> {
    let is_answered = completion.answer.is_some();
    (
        is_answered,
        completion.on,
        completion.at,
        completion.device_id,
    )
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;

    use super::*;
    use crate::{
        household::{DeviceId, Timestamp},
        question::Answer,
        task::test_data::completion,
    };

    #[test]
    fn the_latest_day_counts_then_the_time_then_the_device() {
        let first = completion(1, date(2026, 12, 22));
        let later_day = Completion {
            at: Timestamp { unix_millis: 0 },
            ..completion(1, date(2026, 12, 23))
        };
        let later_time = Completion {
            at: Timestamp { unix_millis: 9 },
            ..first.clone()
        };
        let other_device = Completion {
            device_id: DeviceId::from_bytes([9; 16]),
            ..first.clone()
        };
        for winner in [later_day, later_time, other_device] {
            for completions in [
                [first.clone(), winner.clone()],
                [winner.clone(), first.clone()],
            ] {
                let valid = CompletionRules::select_valid(&completions);
                assert_eq!(valid, std::slice::from_ref(&winner));
            }
        }
    }

    #[test]
    fn an_answer_counts_more_than_a_tick_without_one() {
        let answered = Completion {
            answer: Some(Answer::Yes),
            ..completion(1, date(2026, 12, 22))
        };
        // Ticked off later, on a device that did not know of the question yet.
        let ticked = Completion {
            device_id: DeviceId::from_bytes([9; 16]),
            ..completion(1, date(2026, 12, 23))
        };
        for completions in [[&answered, &ticked], [&ticked, &answered]] {
            let completions = completions.map(Clone::clone);
            let settled = CompletionRules::select_settled(&completions);
            assert_eq!(settled, std::slice::from_ref(&answered));
        }
    }

    #[test]
    fn different_answers_to_the_same_occurrence_are_disputed() {
        let said = |number, device, answer, next_steps| Completion {
            device_id: DeviceId::from_bytes([device; 16]),
            answer,
            next_steps,
            ..completion(number, date(2026, 12, 22))
        };
        let [yes, no] = [Answer::Yes, Answer::No].map(Some);
        let list = |completions: &[Completion]| CompletionRules::list_disputed(completions);
        let agreed = [
            said(1, 1, yes.clone(), vec![]),
            said(1, 2, yes.clone(), vec![]),
            // Done by an app that asked nothing.
            said(1, 3, None, vec![]),
        ];
        assert_eq!(list(&agreed), Vec::<Vec<_>>::new());
        assert_eq!(CompletionRules::select_settled(&agreed).len(), 1);
        for (answer, steps) in [
            (no.clone(), vec![]),
            (yes.clone(), vec![NextStep::EndSeries]),
        ] {
            let mut all = agreed.to_vec();
            all.push(said(1, 4, answer, steps));
            all.push(said(2, 1, no.clone(), vec![]));
            let mut expected = all[..2].to_vec();
            expected.push(all[3].clone());
            assert_eq!(list(&all), [expected]);
            let settled = CompletionRules::select_settled(&all);
            assert_eq!(settled, [said(2, 1, no.clone(), vec![])]);
        }
        let before_the_first = [said(0, 1, yes, vec![]), said(0, 2, no, vec![])];
        assert_eq!(list(&before_the_first), Vec::<Vec<_>>::new());
    }

    #[test]
    fn each_occurrence_has_its_own_completion() {
        let [first, second] = [1, 2].map(|number| completion(number, date(2026, 12, 22)));
        let zero = completion(0, date(2026, 12, 22));
        let expected = [first.clone(), second.clone()];
        let mut completions = [zero, first, second];
        assert_eq!(CompletionRules::select_valid(&completions), expected);
        completions.reverse();
        assert_eq!(CompletionRules::select_valid(&completions), expected);
    }
}
