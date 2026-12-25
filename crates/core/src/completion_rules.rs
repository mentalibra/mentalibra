//! Which completions of a task count.

use std::collections::BTreeMap;

use crate::{
    task::{Completion, TaskDue},
    task_occurrence::TaskOccurrence,
};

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
    /// did the same one, the latest day counts, then the later time, then the
    /// larger device identifier: every device comes to the same answer.
    pub fn select_valid(completions: &[Completion]) -> BTreeMap<u32, Completion> {
        let mut valid = BTreeMap::new();
        for completion in completions {
            let best = valid.entry(completion.number).or_insert(*completion);
            if rank(completion) > rank(best) {
                *best = *completion;
            }
        }
        valid
    }

    /// Only the last occurrence can be undone, and not once the one after it
    /// was given a date of its own.
    pub fn can_reopen(due: Option<&TaskDue>, completions: &[Completion]) -> bool {
        let first_open = due.map_or(1, |due| due.number);
        completions
            .last()
            .is_some_and(|last| last.number >= first_open)
    }

    pub fn find_state(occurrence: &TaskOccurrence, number: u32) -> OccurrenceState {
        let current = occurrence.number;
        if occurrence.entry.has_unreadable_due || number > current {
            OccurrenceState::Unknown
        } else if number < current || occurrence.is_done {
            OccurrenceState::Done
        } else {
            OccurrenceState::Open
        }
    }
}

fn rank(completion: &Completion) -> impl Ord {
    (completion.on, completion.at, completion.device_id)
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;

    use super::*;
    use crate::{
        household::{DeviceId, Timestamp},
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
            ..first
        };
        let other_device = Completion {
            device_id: DeviceId::from_bytes([9; 16]),
            ..first
        };
        for winner in [later_day, later_time, other_device] {
            for completions in [[first, winner], [winner, first]] {
                let valid = CompletionRules::select_valid(&completions);
                assert_eq!(valid, BTreeMap::from([(1, winner)]));
            }
        }
    }

    #[test]
    fn each_occurrence_has_its_own_completion() {
        let completions = [1, 2].map(|number| completion(number, date(2026, 12, 22)));
        let expected = BTreeMap::from([(1, completions[0]), (2, completions[1])]);
        assert_eq!(CompletionRules::select_valid(&completions), expected);
    }
}
