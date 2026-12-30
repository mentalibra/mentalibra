//! Who belongs to the household right now: plain data without behaviour.

use std::collections::BTreeSet;

use crate::household::MemberId;

/// The members by their devices. Nobody can change those in the family area.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Membership {
    /// Whoever uses this device.
    pub me: MemberId,
    /// Everybody with a device that was not removed.
    pub member_ids: BTreeSet<MemberId>,
    /// Those of them who hear of a question: at least one device takes part.
    pub reachable_ids: BTreeSet<MemberId>,
}
