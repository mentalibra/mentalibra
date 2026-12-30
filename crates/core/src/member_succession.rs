//! Data types of a member who came back: plain data without behaviour.

use crate::household::{Member, MemberId};

/// Whoever was `former` has another identifier today: every device they had is
/// gone, and a new one came with a new identifier.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MemberSuccession {
    pub former: MemberId,
    pub member_id: MemberId,
}

/// A succession that counts, followed to whoever the person is today.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemberHandoverStep {
    pub former: MemberId,
    pub member: Member,
}
