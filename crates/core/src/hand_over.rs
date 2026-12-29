//! Handing over parts of a responsibility: plain data without behaviour.

use std::collections::BTreeSet;

use crate::{
    household::{AssignmentId, DoingId, MemberId, OfferId},
    responsibility::{OwnerPart, PartOwner},
};

/// Who is to have these parts from now on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HandOver {
    pub parts: BTreeSet<OwnerPart>,
    pub to: PartOwner,
    /// A word to whoever is asked.
    pub note: String,
}

/// What it takes to hand something over.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HandOverStep {
    /// Nobody else has a say.
    AtOnce,
    /// Somebody has to agree first: whoever gets it, or whoever has it now.
    NeedsAnswer {
        /// Missing if the parts belong to nobody.
        from: Option<MemberId>,
        to: MemberId,
    },
}

/// Drawn identifiers for an offer and for an assignment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OfferIds {
    pub offer_id: OfferId,
    pub assignment_id: AssignmentId,
    pub doing_id: DoingId,
}
