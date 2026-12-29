//! Rules for handing over responsibilities.

use std::iter;

use crate::{
    hand_over::{HandOver, HandOverStep},
    household::{MemberId, OfferId},
    membership::Membership,
    responsibility::{OwnerPart, PartOwner, Responsibility, ResponsibilityOffer},
};

/// Decides who has to agree, and which offer counts.
///
/// Nobody gets a part without a say, and nobody loses one. Another device can
/// write any offer, so each is checked again before it is shown or answered.
#[derive(Debug)]
pub struct OfferRules;

impl OfferRules {
    /// Most characters of a note.
    pub const MAX_NOTE_CHARS: usize = 500;

    /// `None` if it is not possible: the parts belong to somebody who is not
    /// asked, they already are where they should go, or they need different
    /// answers.
    pub fn decide(
        responsibility: &Responsibility,
        hand_over: &HandOver,
        membership: &Membership,
    ) -> Option<HandOverStep> {
        if hand_over.note.chars().count() > Self::MAX_NOTE_CHARS
            || responsibility.trashed_at.is_some()
        {
            return None;
        }
        let mut steps = hand_over.parts.iter().map(|part| {
            let owner = find_owner(responsibility, *part, membership);
            decide_part(*part, owner, hand_over.to, membership)
        });
        let first = steps.next()??;
        steps.all(|step| step == Some(first)).then_some(first)
    }

    /// The offer that waits for an answer or was declined. One that still
    /// waits comes first: several can be written at the same time.
    pub fn find_current<'a>(
        responsibility: &'a Responsibility,
        membership: &Membership,
    ) -> Option<&'a ResponsibilityOffer> {
        let offers = responsibility.offer.iter();
        let offers = offers.chain(&responsibility.other_offers);
        let mut offers = offers.filter(|offer| is_valid(responsibility, offer, membership));
        let first = offers.next()?;
        let mut offers = iter::once(first).chain(offers);
        let waiting = offers.find(|offer| offer.declined.is_none());
        Some(waiting.unwrap_or(first))
    }

    /// The offer I am asked about, if it is the one the page showed.
    pub fn find_asked<'a>(
        responsibility: &'a Responsibility,
        offer_id: OfferId,
        membership: &Membership,
    ) -> Option<&'a ResponsibilityOffer> {
        Self::find_current(responsibility, membership).filter(|offer| {
            offer.offer_id == offer_id
                && offer.declined.is_none()
                && Self::find_asked_member(offer) == Some(membership.me)
        })
    }

    /// My own offer, if it is the one the page showed. Also if it was
    /// declined: then it can be put away.
    pub fn find_own<'a>(
        responsibility: &'a Responsibility,
        offer_id: OfferId,
        membership: &Membership,
    ) -> Option<&'a ResponsibilityOffer> {
        Self::find_current(responsibility, membership)
            .filter(|offer| offer.offer_id == offer_id && offer.proposed_by == membership.me)
    }

    /// Whoever has to answer: always the other side. `None` if there is none.
    pub fn find_asked_member(offer: &ResponsibilityOffer) -> Option<MemberId> {
        if offer.proposed_by == offer.to {
            offer.from
        } else {
            Some(offer.to)
        }
    }
}

/// Parts of whoever is no member any more are open.
fn find_owner(
    responsibility: &Responsibility,
    part: OwnerPart,
    membership: &Membership,
) -> PartOwner {
    let owner = match part {
        OwnerPart::Remembering => responsibility.owners.remembering,
        OwnerPart::Doing => responsibility.owners.doing,
    };
    match owner {
        PartOwner::Member(member_id) if !membership.member_ids.contains(&member_id) => {
            PartOwner::Nobody
        }
        owner => owner,
    }
}

fn decide_part(
    part: OwnerPart,
    owner: PartOwner,
    to: PartOwner,
    membership: &Membership,
) -> Option<HandOverStep> {
    let me = PartOwner::Member(membership.me);
    let is_reachable = |member_id| membership.reachable_ids.contains(&member_id);
    if owner == to {
        return None;
    }
    match (owner, to) {
        (PartOwner::Member(from), _) if to == me => {
            is_reachable(from).then_some(HandOverStep::NeedsAnswer {
                from: Some(from),
                to: membership.me,
            })
        }
        (_, _) if to == me => Some(HandOverStep::AtOnce),
        // Only whoever has it can give it away.
        (PartOwner::Member(_), _) if owner != me => None,
        (_, PartOwner::Member(to)) => is_reachable(to).then_some(HandOverStep::NeedsAnswer {
            from: (owner == me).then_some(membership.me),
            to,
        }),
        (_, PartOwner::Mentalibra) => {
            (part == OwnerPart::Remembering).then_some(HandOverStep::AtOnce)
        }
        (_, PartOwner::Nobody) => (owner == me).then_some(HandOverStep::AtOnce),
    }
}

/// Whether it was made for the assignment that counts, by somebody who may,
/// and names whoever really has the parts.
fn is_valid(
    responsibility: &Responsibility,
    offer: &ResponsibilityOffer,
    membership: &Membership,
) -> bool {
    let is_from_owner = |part: &OwnerPart| match find_owner(responsibility, *part, membership) {
        PartOwner::Member(owner) => offer.from == Some(owner),
        PartOwner::Mentalibra | PartOwner::Nobody => offer.from.is_none(),
    };
    let is_member = |member_id| membership.member_ids.contains(&member_id);
    let has_other_side = match offer.from {
        Some(from) => from != offer.to && [from, offer.to].contains(&offer.proposed_by),
        None => offer.proposed_by != offer.to,
    };
    offer.assignment_id == responsibility.owners.assignment_id
        && responsibility.trashed_at.is_none()
        && offer.parts.iter().all(is_from_owner)
        && is_member(offer.to)
        && is_member(offer.proposed_by)
        && has_other_side
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet};

    use super::*;
    use crate::{
        area_merge::AreaMerge,
        hand_over::OfferIds,
        household::{AreaDocument, AssignmentId, DoingId, Timestamp},
        household_document_mapper::test_data::founding_documents,
        reminder::test_data::{CHILD, ME, PARTNER},
        responsibility::{
            Owners, Refusal,
            test_data::{offer, owners, shoes},
        },
        responsibility_document_mapper::ResponsibilityDocumentMapper,
        responsibility_update::ResponsibilityUpdate,
    };

    use OwnerPart::{Doing, Remembering};
    use PartOwner::{Member, Mentalibra, Nobody};

    /// Another member, whose only device is suspended.
    const UNREACHABLE: MemberId = MemberId::from_bytes([0x44; 16]);
    const GONE: MemberId = MemberId::from_bytes([0x55; 16]);
    const KIM: MemberId = MemberId::from_bytes([0x66; 16]);

    fn membership(me: MemberId) -> Membership {
        Membership {
            me,
            member_ids: BTreeSet::from([ME, PARTNER, KIM, UNREACHABLE]),
            reachable_ids: BTreeSet::from([ME, PARTNER, KIM]),
        }
    }

    fn with(remembering: PartOwner, doing: PartOwner) -> Responsibility {
        Responsibility {
            owners: owners(1, remembering, doing),
            ..shoes()
        }
    }

    fn hand_over(parts: &[OwnerPart], to: PartOwner) -> HandOver {
        HandOver {
            parts: parts.iter().copied().collect(),
            to,
            note: String::new(),
        }
    }

    const AT_ONCE: Option<HandOverStep> = Some(HandOverStep::AtOnce);

    const fn asks(from: Option<MemberId>, to: MemberId) -> Option<HandOverStep> {
        Some(HandOverStep::NeedsAnswer { from, to })
    }

    #[test]
    fn whoever_is_concerned_has_a_say() {
        let me = Member(ME);
        for (owner, to, remembering, doing) in [
            (
                me,
                Member(PARTNER),
                asks(Some(ME), PARTNER),
                asks(Some(ME), PARTNER),
            ),
            (me, Mentalibra, AT_ONCE, None),
            (me, Nobody, AT_ONCE, AT_ONCE),
            (me, me, None, None),
            (me, Member(UNREACHABLE), None, None),
            (me, Member(CHILD), None, None),
            (Nobody, me, AT_ONCE, AT_ONCE),
            (
                Nobody,
                Member(PARTNER),
                asks(None, PARTNER),
                asks(None, PARTNER),
            ),
            (Nobody, Member(UNREACHABLE), None, None),
            (Nobody, Mentalibra, AT_ONCE, None),
            (Nobody, Nobody, None, None),
            (Mentalibra, me, AT_ONCE, AT_ONCE),
            (
                Mentalibra,
                Member(PARTNER),
                asks(None, PARTNER),
                asks(None, PARTNER),
            ),
            (Mentalibra, Mentalibra, None, None),
            (Mentalibra, Nobody, None, None),
            (
                Member(PARTNER),
                me,
                asks(Some(PARTNER), ME),
                asks(Some(PARTNER), ME),
            ),
            (Member(PARTNER), Member(PARTNER), None, None),
            (Member(PARTNER), Member(KIM), None, None),
            (Member(PARTNER), Mentalibra, None, None),
            (Member(PARTNER), Nobody, None, None),
            (Member(UNREACHABLE), me, None, None),
            // Whoever has left cannot be asked and does not take care.
            (Member(GONE), me, AT_ONCE, AT_ONCE),
        ] {
            for (part, expected) in [(Remembering, remembering), (Doing, doing)] {
                let responsibility = with(owner, owner);
                let hand_over = hand_over(&[part], to);
                let decided = OfferRules::decide(&responsibility, &hand_over, &membership(ME));
                assert_eq!(decided, expected, "{part:?} from {owner:?} to {to:?}");
            }
        }
    }

    #[test]
    fn both_parts_need_the_same_answer() {
        let decide = |responsibility: &Responsibility, parts: &[OwnerPart], to| {
            OfferRules::decide(responsibility, &hand_over(parts, to), &membership(ME))
        };
        let both = [Remembering, Doing];
        let mine = with(Member(ME), Member(ME));
        assert_eq!(decide(&mine, &both, Member(KIM)), asks(Some(ME), KIM));
        assert_eq!(
            decide(&mine, &both, Mentalibra),
            None,
            "it cannot do anything"
        );
        assert_eq!(decide(&mine, &[], Member(KIM)), None);
        let mixed = with(Nobody, Member(PARTNER));
        assert_eq!(decide(&mixed, &both, Member(ME)), None);
        let trashed = Responsibility {
            trashed_at: Some(Timestamp { unix_millis: 5 }),
            ..mine
        };
        assert_eq!(decide(&trashed, &both, Nobody), None);
    }

    #[test]
    fn a_note_has_at_most_500_characters() {
        let decide = |length| {
            let hand_over = HandOver {
                note: "ü".repeat(length),
                ..hand_over(&[Doing], Nobody)
            };
            OfferRules::decide(&shoes(), &hand_over, &membership(ME))
        };
        assert_eq!((decide(500), decide(501)), (AT_ONCE, None));
    }

    fn offering(offer: ResponsibilityOffer) -> Responsibility {
        Responsibility {
            offer: Some(offer),
            ..shoes()
        }
    }

    #[test]
    fn an_offer_counts_only_if_it_fits() {
        let is_current = |responsibility: &Responsibility| {
            OfferRules::find_current(responsibility, &membership(ME)).is_some()
        };
        assert!(is_current(&offering(offer(5))));
        let asked = ResponsibilityOffer {
            proposed_by: PARTNER,
            ..offer(5)
        };
        assert!(is_current(&offering(asked)));
        let both = ResponsibilityOffer {
            parts: BTreeSet::from([Remembering, Doing]),
            ..offer(5)
        };
        assert!(is_current(&offering(both.clone())));
        for wrong in [
            ResponsibilityOffer {
                assignment_id: AssignmentId::from_bytes([2; 16]),
                ..offer(5)
            },
            ResponsibilityOffer {
                from: Some(KIM),
                ..offer(5)
            },
            ResponsibilityOffer {
                from: None,
                ..offer(5)
            },
            ResponsibilityOffer {
                proposed_by: KIM,
                ..offer(5)
            },
            ResponsibilityOffer { to: ME, ..offer(5) },
            ResponsibilityOffer {
                to: GONE,
                ..offer(5)
            },
        ] {
            assert!(!is_current(&offering(wrong.clone())), "{wrong:?}");
        }
        let half = Responsibility {
            offer: Some(both),
            ..with(Member(KIM), Member(ME))
        };
        assert!(!is_current(&half), "only one part is mine");
        let trashed = Responsibility {
            trashed_at: Some(Timestamp { unix_millis: 5 }),
            ..offering(offer(5))
        };
        assert!(!is_current(&trashed));
    }

    #[test]
    fn an_open_part_is_offered_by_anybody_but_never_to_oneself() {
        for (owner, proposed_by, is_current) in [
            (Nobody, ME, true),
            (Mentalibra, KIM, true),
            (Nobody, PARTNER, false),
            (Nobody, GONE, false),
            (Member(GONE), ME, true),
        ] {
            let responsibility = Responsibility {
                offer: Some(ResponsibilityOffer {
                    parts: BTreeSet::from([Remembering]),
                    from: None,
                    proposed_by,
                    ..offer(5)
                }),
                ..with(owner, Member(ME))
            };
            let found = OfferRules::find_current(&responsibility, &membership(ME));
            assert_eq!(found.is_some(), is_current, "{owner:?} {proposed_by}");
        }
    }

    #[test]
    fn one_that_waits_comes_before_one_that_was_declined() {
        let declined = |number| ResponsibilityOffer {
            declined: Some(Refusal {
                at: Timestamp { unix_millis: 30 },
                note: String::new(),
            }),
            ..offer(number)
        };
        let find = |winning: ResponsibilityOffer, others: &[ResponsibilityOffer]| {
            let responsibility = Responsibility {
                other_offers: others.to_vec(),
                ..offering(winning)
            };
            let found = OfferRules::find_current(&responsibility, &membership(ME));
            found.map(|offer| offer.offer_id)
        };
        let expected = Some(offer(5).offer_id);
        assert_eq!(find(offer(5), &[offer(6)]), expected);
        assert_eq!(find(declined(6), &[declined(7), offer(5)]), expected);
        assert_eq!(find(declined(5), &[declined(6)]), expected);
        let old = ResponsibilityOffer {
            assignment_id: AssignmentId::from_bytes([2; 16]),
            ..offer(6)
        };
        assert_eq!(find(old, &[offer(5)]), expected);
    }

    #[test]
    fn only_the_other_side_answers_and_only_what_it_was_shown() {
        let asking = ResponsibilityOffer {
            proposed_by: PARTNER,
            ..offer(5)
        };
        let open = ResponsibilityOffer {
            from: None,
            ..offer(5)
        };
        for (offer, asked) in [(offer(5), PARTNER), (asking, ME), (open, PARTNER)] {
            assert_eq!(OfferRules::find_asked_member(&offer), Some(asked));
        }
        let responsibility = offering(offer(5));
        let (this, another) = (offer(5).offer_id, offer(6).offer_id);
        for (offer_id, me, is_asked, is_own) in [
            (this, PARTNER, true, false),
            (this, ME, false, true),
            (this, KIM, false, false),
            (another, PARTNER, false, false),
            (another, ME, false, false),
        ] {
            let membership = membership(me);
            let asked = OfferRules::find_asked(&responsibility, offer_id, &membership);
            let own = OfferRules::find_own(&responsibility, offer_id, &membership);
            assert_eq!((asked.is_some(), own.is_some()), (is_asked, is_own));
        }
        let refusal = Refusal {
            at: Timestamp { unix_millis: 30 },
            note: "Not now".into(),
        };
        let declined = ResponsibilityUpdate::decline(responsibility, this, &refusal);
        let asked = OfferRules::find_asked(&declined, this, &membership(PARTNER));
        assert_eq!(asked, None, "answered");
        assert!(OfferRules::find_own(&declined, this, &membership(ME)).is_some());
    }

    /// Always the same numbers for the same seed.
    struct Dice(u64);

    impl Dice {
        fn roll(&mut self, sides: usize) -> usize {
            self.0 = self
                .0
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            usize::try_from(self.0 >> 33).unwrap() % sides
        }
    }

    /// One device each, and what they did.
    struct Household {
        devices: Vec<(MemberId, AreaDocument)>,
        dice: Dice,
        /// What each assignment said when it was made.
        assigned: BTreeMap<AssignmentId, Owners>,
        drawn: u32,
        accepted: usize,
    }

    impl Household {
        fn found(seed: u64) -> Self {
            let area = founding_documents().remove(0);
            let mut area = ResponsibilityDocumentMapper::write(area, &shoes());
            let mut fork = |member_id| {
                let document = area.document.fork();
                let area_id = area.area_id;
                (member_id, AreaDocument { area_id, document })
            };
            Self {
                devices: [ME, PARTNER, KIM].map(&mut fork).into(),
                dice: Dice(seed.wrapping_add(77)),
                assigned: BTreeMap::from([(shoes().owners.assignment_id, shoes().owners)]),
                drawn: 100,
                accepted: 0,
            }
        }

        fn draw(&mut self) -> OfferIds {
            self.drawn += 1;
            let mut bytes = [0; 16];
            bytes[..4].copy_from_slice(&self.drawn.to_be_bytes());
            OfferIds {
                offer_id: OfferId::from_bytes(bytes),
                assignment_id: AssignmentId::from_bytes(bytes),
                doing_id: DoingId::from_bytes(bytes),
            }
        }

        fn find_asked_device(&self) -> Option<usize> {
            let shown = self.list();
            let devices = self.devices.iter().zip(&shown);
            let mut devices = devices.map(|((me, _), shown)| {
                let current = OfferRules::find_current(shown, &membership(*me));
                let current = current.filter(|offer| offer.declined.is_none());
                current.and_then(OfferRules::find_asked_member) == Some(*me)
            });
            devices.position(|is_asked| is_asked)
        }

        /// Somebody taps something, whatever is possible on their device.
        fn act(&mut self) {
            let device = match self.find_asked_device() {
                Some(device) if self.dice.roll(3) > 0 => device,
                _ => self.dice.roll(3),
            };
            let me = self.devices[device].0;
            let area = self.devices[device].1.clone();
            let now = ResponsibilityDocumentMapper::list(&area).remove(0);
            let membership = membership(me);
            let ids = self.draw();
            let current = OfferRules::find_current(&now, &membership).cloned();
            let own = current.as_ref().filter(|offer| offer.proposed_by == me);
            let asked = current.as_ref().filter(|offer| {
                OfferRules::find_asked(&now, offer.offer_id, &membership).is_some()
            });
            let after = match (self.dice.roll(3), own, asked) {
                (0, Some(_), _) => ResponsibilityUpdate::withdraw(now.clone()),
                (0, _, Some(offer)) => {
                    let refusal = Refusal {
                        at: Timestamp { unix_millis: 30 },
                        note: String::new(),
                    };
                    ResponsibilityUpdate::decline(now.clone(), offer.offer_id, &refusal)
                }
                (1, _, Some(offer)) => {
                    self.accepted += 1;
                    let to = Member(offer.to);
                    ResponsibilityUpdate::hand_over(now.clone(), &offer.parts, to, ids)
                }
                _ => self.propose(now.clone(), &membership, ids),
            };
            if after.owners != now.owners {
                let consenting = [Some(me), current.as_ref().map(|offer| offer.proposed_by)];
                let has_say =
                    |owner| !matches!(owner, Member(id) if !consenting.contains(&Some(id)));
                let agreed = |before, after| before == after || has_say(before) && has_say(after);
                assert!(agreed(now.owners.remembering, after.owners.remembering));
                assert!(agreed(now.owners.doing, after.owners.doing));
                self.assigned
                    .insert(after.owners.assignment_id, after.owners);
            }
            self.devices[device].1 = ResponsibilityDocumentMapper::write(area, &after);
        }

        fn propose(
            &mut self,
            now: Responsibility,
            membership: &Membership,
            ids: OfferIds,
        ) -> Responsibility {
            let parts = [&[Remembering][..], &[Doing], &[Remembering, Doing]];
            let parts = parts[self.dice.roll(3)];
            // Mostly to each other, as that is what needs an answer.
            let to = match self.dice.roll(8) {
                0 => Mentalibra,
                1 => Nobody,
                other => Member([ME, PARTNER, KIM][other % 3]),
            };
            let hand_over = hand_over(parts, to);
            match OfferRules::decide(&now, &hand_over, membership) {
                Some(HandOverStep::AtOnce) => {
                    ResponsibilityUpdate::hand_over(now, &hand_over.parts, to, ids)
                }
                Some(HandOverStep::NeedsAnswer { from, to }) => {
                    let offer = ResponsibilityOffer {
                        offer_id: ids.offer_id,
                        assignment_id: now.owners.assignment_id,
                        parts: hand_over.parts,
                        from,
                        to,
                        proposed_by: membership.me,
                        ..offer(1)
                    };
                    ResponsibilityUpdate::offer(now, offer)
                }
                None => now,
            }
        }

        fn sync(&mut self, one: usize, two: usize) {
            let versions = [one, two].map(|at| self.devices[at].1.clone());
            let [mine, other] = versions;
            let merge = |mine, other| AreaMerge::run(mine, other).unwrap().document;
            self.devices[one].1 = merge(mine.clone(), other.clone());
            self.devices[two].1 = merge(other, mine);
        }

        fn list(&self) -> Vec<Responsibility> {
            let lists = self.devices.iter();
            lists
                .map(|(_, area)| ResponsibilityDocumentMapper::list(area).remove(0))
                .collect()
        }
    }

    #[test]
    fn nobody_ever_gets_or_loses_a_part_without_a_say() {
        let mut accepted = 0;
        for seed in 0..20 {
            let mut household = Household::found(seed);
            for _ in 0..30 {
                if household.dice.roll(3) == 0 {
                    let one = household.dice.roll(3);
                    household.sync(one, (one + 1) % 3);
                } else {
                    household.act();
                }
                for one in household.list() {
                    let made = household.assigned[&one.owners.assignment_id];
                    assert_eq!(one.owners, made, "never a mixture, seed {seed}");
                }
            }
            for (one, two) in [(0, 1), (1, 2), (0, 2)] {
                household.sync(one, two);
            }
            let list = household.list();
            assert!(list.iter().all(|one| *one == list[0]), "seed {seed}");
            accepted += household.accepted;
        }
        assert!(accepted > 10, "too few for a test: {accepted}");
    }
}
