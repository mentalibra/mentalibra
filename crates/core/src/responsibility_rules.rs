//! Rules for responsibilities.

use std::ops::RangeInclusive;

use crate::{
    responsibility::PartOwner,
    responsibility_draft::{ResponsibilityDraft, ResponsibilityProblem},
};

/// Most characters of a title.
const MAX_CHARS: usize = 200;
const MAX_KNOWLEDGE_CHARS: usize = 4000;
const FOLLOW_UP_DAYS: RangeInclusive<u16> = 1..=30;

/// Decides what may be saved as a responsibility.
#[derive(Debug)]
pub struct ResponsibilityRules;

impl ResponsibilityRules {
    /// What is wrong with the draft, if anything is.
    pub fn check(draft: &ResponsibilityDraft) -> Result<(), ResponsibilityProblem> {
        // Characters, not bytes: "ü" has two of them.
        if draft.title.trim().is_empty() {
            Err(ResponsibilityProblem::TitleMissing)
        } else if draft.title.chars().count() > MAX_CHARS {
            Err(ResponsibilityProblem::TitleTooLong)
        } else if draft.knowledge.chars().count() > MAX_KNOWLEDGE_CHARS {
            Err(ResponsibilityProblem::KnowledgeTooLong)
        } else if !Self::can_wait(draft.follow_up_days) {
            Err(ResponsibilityProblem::FollowUpOutOfRange)
        } else if draft.doing == PartOwner::Mentalibra {
            Err(ResponsibilityProblem::MentalibraCannotDo)
        } else {
            Ok(())
        }
    }

    /// Whether a follow-up may wait that many days.
    pub fn can_wait(days: u16) -> bool {
        FOLLOW_UP_DAYS.contains(&days)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::responsibility_draft::test_data::shoes_draft;

    use ResponsibilityProblem::*;

    #[test]
    fn a_draft_has_its_limits() {
        type Change = fn(&mut ResponsibilityDraft);
        let cases: [(Change, Result<(), ResponsibilityProblem>); 12] = [
            (|_| (), Ok(())),
            (|draft| draft.title = " ".into(), Err(TitleMissing)),
            (|draft| draft.title = "ü".repeat(200), Ok(())),
            (|draft| draft.title = "ü".repeat(201), Err(TitleTooLong)),
            (|draft| draft.knowledge = String::new(), Ok(())),
            (|draft| draft.knowledge = "ü".repeat(4000), Ok(())),
            (
                |draft| draft.knowledge = "ü".repeat(4001),
                Err(KnowledgeTooLong),
            ),
            (|draft| draft.follow_up_days = 0, Err(FollowUpOutOfRange)),
            (|draft| draft.follow_up_days = 30, Ok(())),
            (|draft| draft.follow_up_days = 31, Err(FollowUpOutOfRange)),
            (|draft| draft.remembering = PartOwner::Mentalibra, Ok(())),
            (
                |draft| draft.doing = PartOwner::Mentalibra,
                Err(MentalibraCannotDo),
            ),
        ];
        for (number, (change, expected)) in cases.into_iter().enumerate() {
            let mut draft = shoes_draft();
            change(&mut draft);
            assert_eq!(ResponsibilityRules::check(&draft), expected, "{number}");
        }
    }
}
