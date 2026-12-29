//! What the user typed about a responsibility: plain data without behaviour.

use std::collections::BTreeSet;

use serde::Serialize;

use crate::{
    household::{MemberId, ResponsibilityId},
    responsibility::PartOwner,
};

/// A responsibility as it was typed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResponsibilityDraft {
    pub title: String,
    pub person_ids: BTreeSet<MemberId>,
    /// Counts only for a new one. After that it is handed over.
    pub remembering: PartOwner,
    /// Counts only for a new one. After that it is handed over.
    pub doing: PartOwner,
    pub knowledge: String,
    pub follow_up_days: u16,
}

/// What was changed about a responsibility on its form.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResponsibilityEdit {
    pub responsibility_id: ResponsibilityId,
    /// As the form showed it.
    pub before: ResponsibilityDraft,
    pub after: ResponsibilityDraft,
}

/// Why a responsibility cannot be saved with this input.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum ResponsibilityProblem {
    TitleMissing,
    TitleTooLong,
    KnowledgeTooLong,
    FollowUpOutOfRange,
    MentalibraCannotDo,
}

#[cfg(test)]
pub(crate) mod test_data {
    use super::*;
    use crate::reminder::test_data::{CHILD, ME};

    pub fn shoes_draft() -> ResponsibilityDraft {
        ResponsibilityDraft {
            title: "Shoes".into(),
            person_ids: BTreeSet::from([CHILD]),
            remembering: PartOwner::Member(ME),
            doing: PartOwner::Member(ME),
            knowledge: "Size 31. Narrow feet.".into(),
            follow_up_days: 3,
        }
    }
}
