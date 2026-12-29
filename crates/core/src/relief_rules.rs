//! Rules for being relieved.

use crate::{
    household::MemberId,
    membership::Membership,
    responsibility::{PartOwner, Responsibility},
};

/// Decides who may agree on what.
#[derive(Debug)]
pub struct ReliefRules;

impl ReliefRules {
    /// Only whoever does it can say who is asked in their place, and only
    /// another member. Without one, the agreement is called off.
    pub fn can_agree(
        responsibility: &Responsibility,
        relief_member_id: Option<MemberId>,
        membership: &Membership,
    ) -> bool {
        let is_member = relief_member_id.is_none_or(|id| membership.member_ids.contains(&id));
        responsibility.trashed_at.is_none()
            && responsibility.owners.doing == PartOwner::Member(membership.me)
            && relief_member_id != Some(membership.me)
            && is_member
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;
    use crate::{
        household::Timestamp,
        reminder::test_data::{CHILD, ME, PARTNER},
        responsibility::test_data::{owners, shoes},
    };

    fn can_agree(responsibility: &Responsibility, to: Option<MemberId>) -> bool {
        let member_ids = BTreeSet::from([ME, PARTNER]);
        let membership = Membership {
            me: ME,
            reachable_ids: member_ids.clone(),
            member_ids,
        };
        ReliefRules::can_agree(responsibility, to, &membership)
    }

    #[test]
    fn i_can_name_another_member_or_nobody() {
        assert!(can_agree(&shoes(), Some(PARTNER)));
        assert!(can_agree(&shoes(), None));
        assert!(!can_agree(&shoes(), Some(CHILD)));
        assert!(!can_agree(&shoes(), Some(ME)));
    }

    #[test]
    fn only_what_i_do_can_be_agreed_on() {
        let me = PartOwner::Member(ME);
        let with_owners = |remembering, doing| Responsibility {
            owners: owners(1, remembering, doing),
            ..shoes()
        };
        assert!(can_agree(
            &with_owners(PartOwner::Nobody, me),
            Some(PARTNER)
        ));
        assert!(!can_agree(
            &with_owners(me, PartOwner::Nobody),
            Some(PARTNER)
        ));
        let trashed = Responsibility {
            trashed_at: Some(Timestamp { unix_millis: 1 }),
            ..shoes()
        };
        assert!(!can_agree(&trashed, None));
    }
}
