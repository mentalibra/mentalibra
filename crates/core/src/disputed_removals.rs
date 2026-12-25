//! Answers of the person about removals that contradict each other.

use crate::device_log::{HouseholdAccess, RemovalDecisions};

#[derive(Debug)]
pub struct DisputedRemovals;

impl DisputedRemovals {
    /// Adds the answers about removals that are disputed. Earlier answers about
    /// other removals stay.
    pub fn decide(
        mut decisions: RemovalDecisions,
        answers: &RemovalDecisions,
        access: &HouseholdAccess,
    ) -> RemovalDecisions {
        decisions
            .decisions
            .extend(Self::take_over(answers, access).decisions);
        decisions
    }

    /// What a new device may take over from the one that added it. An answer
    /// about an entry that is missing or not disputed is dropped: it could
    /// belong to an entry that somebody still holds back.
    pub fn take_over(given: &RemovalDecisions, access: &HouseholdAccess) -> RemovalDecisions {
        let is_disputed = |entry_id| {
            let mut disputed = access.disputed.iter();
            disputed.any(|removal| removal.entry_id == entry_id)
        };
        RemovalDecisions {
            decisions: given
                .decisions
                .iter()
                .filter(|(entry_id, _)| is_disputed(**entry_id))
                .map(|(entry_id, counts)| (*entry_id, *counts))
                .collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::log_test_data::{TestLog, removing};

    /// The entries 4 and 5 are disputed, entry 6 is not.
    fn disputed() -> TestLog {
        let mut log = TestLog::with_devices(4);
        let one = log.write(1, &[3], removing(&[2]));
        let two = log.write(2, &[3], removing(&[1]));
        log.write(0, &[one, two], removing(&[3]));
        log
    }

    #[test]
    fn only_answers_about_disputed_removals_are_taken() {
        let log = disputed();
        let access = log.access();
        let answers = log.answers(&[(4, true), (5, false), (6, false), (1, true)]);
        let expected = log.answers(&[(4, true), (5, false)]);
        assert_eq!(DisputedRemovals::take_over(&answers, &access), expected);
        let decided = DisputedRemovals::decide(RemovalDecisions::default(), &answers, &access);
        assert_eq!(decided, expected);
    }

    #[test]
    fn answer_about_a_withheld_entry_is_dropped() {
        let log = disputed();
        let part = log.part(0..5);
        let access = crate::device_log_rules::DeviceLogRules::decide_access(
            &part,
            &RemovalDecisions::default(),
        );
        let given = log.answers(&[(4, false), (5, false)]);
        let taken = DisputedRemovals::take_over(&given, &access);
        assert_eq!(taken, RemovalDecisions::default());
    }

    #[test]
    fn answers_add_up_and_can_be_changed() {
        let log = disputed();
        let first = log.answers(&[(4, true)]);
        let access = log.access_with(&[(4, true)]);
        let both = DisputedRemovals::decide(first, &log.answers(&[(5, false)]), &access);
        assert_eq!(both, log.answers(&[(4, true), (5, false)]));
        let changed = DisputedRemovals::decide(both, &log.answers(&[(4, false)]), &access);
        assert_eq!(changed, log.answers(&[(4, false), (5, false)]));
    }
}
