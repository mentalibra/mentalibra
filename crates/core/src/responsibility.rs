//! Data types of a responsibility: plain data without behaviour.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::household::{AssignmentId, DoingId, MemberId, OfferId, ResponsibilityId, Timestamp};

/// How long nothing is asked again unless somebody chose something else.
pub const USUAL_FOLLOW_UP_DAYS: u16 = 3;

/// A topic somebody takes care of for good, such as shoes or the car.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Responsibility {
    pub responsibility_id: ResponsibilityId,
    pub title: String,
    /// Whom it is for: members and cared-for persons.
    pub person_ids: BTreeSet<MemberId>,
    pub owners: Owners,
    /// Others were written at the same time and lost.
    pub has_conflict: bool,
    /// Counts only while the assignment it was made for does.
    pub offer: Option<ResponsibilityOffer>,
    /// Written at the same time as the one above, which counts.
    pub other_offers: Vec<ResponsibilityOffer>,
    /// What everybody should know about it. Several can write in it at once.
    pub knowledge: String,
    pub follow_up_days: u16,
    pub created_at: Timestamp,
    /// Set while it is in the trash.
    pub trashed_at: Option<Timestamp>,
}

/// Who remembers and who does. Both are always assigned together.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Owners {
    /// Another one with every assignment.
    pub assignment_id: AssignmentId,
    /// Another one whenever somebody else does it.
    pub doing_id: DoingId,
    pub remembering: PartOwner,
    /// Never Mentalibra.
    pub doing: PartOwner,
}

/// Whom a part belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PartOwner {
    Member(MemberId),
    Mentalibra,
    Nobody,
}

/// A part of a responsibility.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum OwnerPart {
    Remembering,
    Doing,
}

/// A question to somebody whether they take over, or whether they hand over.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResponsibilityOffer {
    pub offer_id: OfferId,
    /// The assignment it was made for.
    pub assignment_id: AssignmentId,
    pub parts: BTreeSet<OwnerPart>,
    /// Missing if the parts belong to nobody.
    pub from: Option<MemberId>,
    pub to: MemberId,
    pub proposed_by: MemberId,
    pub note: String,
    pub offered_at: Timestamp,
    pub declined: Option<Refusal>,
}

/// That somebody would rather not.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refusal {
    pub at: Timestamp,
    pub note: String,
}

/// Drawn identifiers for a new responsibility and what comes with it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResponsibilityIds {
    pub responsibility_id: ResponsibilityId,
    pub assignment_id: AssignmentId,
    pub doing_id: DoingId,
    /// For each part that may have to be offered.
    pub offer_id: OfferId,
}

#[cfg(test)]
pub(crate) mod test_data {
    use super::*;
    use crate::reminder::test_data::{CHILD, ME, PARTNER};

    pub fn owners(number: u8, remembering: PartOwner, doing: PartOwner) -> Owners {
        Owners {
            assignment_id: AssignmentId::from_bytes([number; 16]),
            doing_id: DoingId::from_bytes([number; 16]),
            remembering,
            doing,
        }
    }

    /// My partner should do it, too.
    pub fn offer(number: u8) -> ResponsibilityOffer {
        ResponsibilityOffer {
            offer_id: OfferId::from_bytes([number; 16]),
            assignment_id: AssignmentId::from_bytes([1; 16]),
            parts: BTreeSet::from([OwnerPart::Doing]),
            from: Some(ME),
            to: PARTNER,
            proposed_by: ME,
            note: "Please".into(),
            offered_at: Timestamp { unix_millis: 20 },
            declined: None,
        }
    }

    /// I remember it and do it.
    pub fn shoes() -> Responsibility {
        let me = PartOwner::Member(ME);
        Responsibility {
            responsibility_id: ResponsibilityId::from_bytes([1; 16]),
            title: "Shoes".into(),
            person_ids: BTreeSet::from([CHILD]),
            owners: owners(1, me, me),
            has_conflict: false,
            offer: None,
            other_offers: Vec::new(),
            knowledge: "Size 31. Narrow feet.".into(),
            follow_up_days: 3,
            created_at: Timestamp { unix_millis: 10 },
            trashed_at: None,
        }
    }
}
