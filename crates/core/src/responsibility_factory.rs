//! Creating a responsibility.

use std::collections::BTreeSet;

use crate::{
    local_time::LocalTime,
    membership::Membership,
    responsibility::{
        OwnerPart, Owners, PartOwner, Responsibility, ResponsibilityIds, ResponsibilityOffer,
    },
    responsibility_draft::ResponsibilityDraft,
};

/// Creates a responsibility from a checked draft.
#[derive(Debug)]
pub struct ResponsibilityFactory;

impl ResponsibilityFactory {
    /// Nobody gets a part without a say: only I and Mentalibra have theirs
    /// at once. A part for somebody else stays open and is offered to them.
    ///
    /// `None` if the parts are for two others, as there is one offer at a time,
    /// or for somebody who would not hear of it.
    pub fn create(
        draft: ResponsibilityDraft,
        membership: &Membership,
        ids: ResponsibilityIds,
        local_time: &LocalTime,
    ) -> Option<Responsibility> {
        let me = membership.me;
        let own = |owner| match owner {
            PartOwner::Member(member_id) if member_id != me => PartOwner::Nobody,
            owner => owner,
        };
        let owners = Owners {
            assignment_id: ids.assignment_id,
            doing_id: ids.doing_id,
            remembering: own(draft.remembering),
            doing: own(draft.doing),
        };
        let parts = [
            (OwnerPart::Remembering, draft.remembering),
            (OwnerPart::Doing, draft.doing),
        ];
        let for_others = parts.into_iter().filter_map(|(part, owner)| match owner {
            PartOwner::Member(member_id) if member_id != me => Some((member_id, part)),
            _ => None,
        });
        let (others, parts): (BTreeSet<_>, BTreeSet<_>) = for_others.unzip();
        if others.len() > 1 || !others.is_subset(&membership.reachable_ids) {
            return None;
        }
        let offer = others.first().map(|to| ResponsibilityOffer {
            offer_id: ids.offer_id,
            assignment_id: ids.assignment_id,
            parts,
            from: None,
            to: *to,
            proposed_by: me,
            note: String::new(),
            offered_at: local_time.now,
            declined: None,
        });
        Some(Responsibility {
            responsibility_id: ids.responsibility_id,
            title: draft.title,
            person_ids: draft.person_ids,
            owners,
            has_conflict: false,
            offer,
            other_offers: Vec::new(),
            knowledge: draft.knowledge,
            follow_up_days: draft.follow_up_days,
            created_at: local_time.now,
            trashed_at: None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        household::{AssignmentId, DoingId, MemberId, OfferId, ResponsibilityId},
        reminder::test_data::{CHILD, ME, PARTNER, TODAY, local},
        responsibility::test_data::shoes,
        responsibility_draft::test_data::shoes_draft,
    };

    use OwnerPart::{Doing, Remembering};
    use PartOwner::{Member, Mentalibra, Nobody};

    const IDS: ResponsibilityIds = ResponsibilityIds {
        responsibility_id: ResponsibilityId::from_bytes([1; 16]),
        assignment_id: AssignmentId::from_bytes([1; 16]),
        doing_id: DoingId::from_bytes([1; 16]),
        offer_id: OfferId::from_bytes([4; 16]),
    };

    /// Every device of theirs is suspended.
    const ASLEEP: MemberId = MemberId::from_bytes([9; 16]);

    fn create(remembering: PartOwner, doing: PartOwner) -> Option<Responsibility> {
        let draft = ResponsibilityDraft {
            remembering,
            doing,
            ..shoes_draft()
        };
        let membership = Membership {
            me: ME,
            member_ids: [ME, PARTNER, CHILD, ASLEEP].into(),
            reachable_ids: [ME, PARTNER, CHILD].into(),
        };
        ResponsibilityFactory::create(draft, &membership, IDS, &local(TODAY, 12, 0))
    }

    #[test]
    fn a_new_one_has_what_was_typed() {
        let created = create(Member(ME), Member(ME)).unwrap();
        let expected = Responsibility {
            created_at: local(TODAY, 12, 0).now,
            ..shoes()
        };
        assert_eq!(created, expected);
    }

    #[test]
    fn nobody_gets_a_part_without_a_say() {
        let (me, partner) = (Member(ME), Member(PARTNER));
        for (typed, assigned, offered) in [
            ((me, me), (me, me), &[][..]),
            ((Mentalibra, me), (Mentalibra, me), &[]),
            ((Nobody, Nobody), (Nobody, Nobody), &[]),
            ((me, partner), (me, Nobody), &[Doing]),
            ((partner, me), (Nobody, me), &[Remembering]),
            ((Mentalibra, partner), (Mentalibra, Nobody), &[Doing]),
            ((partner, partner), (Nobody, Nobody), &[Remembering, Doing]),
        ] {
            let created = create(typed.0, typed.1).unwrap();
            let owners = created.owners;
            assert_eq!((owners.remembering, owners.doing), assigned, "{typed:?}");
            let expected = (!offered.is_empty()).then(|| ResponsibilityOffer {
                offer_id: IDS.offer_id,
                assignment_id: IDS.assignment_id,
                parts: offered.iter().copied().collect(),
                from: None,
                to: PARTNER,
                proposed_by: ME,
                note: String::new(),
                offered_at: local(TODAY, 12, 0).now,
                declined: None,
            });
            assert_eq!(created.offer, expected, "{typed:?}");
        }
    }

    #[test]
    fn two_others_cannot_be_asked_at_once() {
        assert_eq!(create(Member(PARTNER), Member(CHILD)), None);
    }

    #[test]
    fn whoever_hears_of_nothing_cannot_be_asked() {
        assert_eq!(create(Member(ME), Member(ASLEEP)), None);
    }
}
