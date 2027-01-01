//! Data types of offers for single tasks: plain data without behaviour.

use crate::{
    household::{AssignmentId, MemberId, OfferId, Timestamp},
    responsibility::Refusal,
    task_draft::AssignmentScope,
};

/// A question to somebody whether they take over a task, or whether they hand
/// theirs over.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskOffer {
    pub offer_id: OfferId,
    /// The assignment it was made for. Missing if the task had none yet.
    pub assignment_id: Option<AssignmentId>,
    /// The occurrence it was made for, counted from 1.
    pub number: u32,
    pub scope: AssignmentScope,
    /// Missing if nobody takes care of the task.
    pub from: Option<MemberId>,
    pub to: MemberId,
    pub proposed_by: MemberId,
    pub note: String,
    /// Whoever is asked hears of it at once.
    pub is_urgent: bool,
    pub offered_at: Timestamp,
    pub declined: Option<Refusal>,
}

#[cfg(test)]
pub(crate) mod test_data {
    use super::*;
    use crate::reminder::test_data::{ME, PARTNER};

    /// From me to my partner, for good, for a task that was never assigned
    /// anew.
    pub fn task_offer(id: u8) -> TaskOffer {
        TaskOffer {
            offer_id: OfferId::from_bytes([id; 16]),
            assignment_id: None,
            number: 1,
            scope: AssignmentScope::FromNowOn,
            from: Some(ME),
            to: PARTNER,
            proposed_by: ME,
            note: "I will be late".into(),
            is_urgent: false,
            offered_at: Timestamp { unix_millis: 20 },
            declined: None,
        }
    }
}
