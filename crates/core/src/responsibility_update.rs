//! Changing a responsibility.

use std::collections::BTreeSet;

use crate::{
    hand_over::OfferIds,
    household::OfferId,
    local_time::LocalTime,
    responsibility::{OwnerPart, PartOwner, Refusal, Responsibility, ResponsibilityOffer},
    responsibility_draft::ResponsibilityEdit,
};

/// Brings a decision into an existing responsibility.
#[derive(Debug)]
pub struct ResponsibilityUpdate;

impl ResponsibilityUpdate {
    /// Only what differs between the two drafts. Who owns a part is not
    /// changed here, because nobody was asked.
    ///
    /// `None` if the text of the knowledge has changed since the form showed
    /// it and was changed there as well. One of the two would be lost.
    pub fn apply(mut stored: Responsibility, edit: ResponsibilityEdit) -> Option<Responsibility> {
        let ResponsibilityEdit { before, after, .. } = edit;
        if after.knowledge != before.knowledge {
            if stored.knowledge != before.knowledge {
                return None;
            }
            stored.knowledge = after.knowledge;
        }
        if after.title != before.title {
            stored.title = after.title;
        }
        if after.follow_up_days != before.follow_up_days {
            stored.follow_up_days = after.follow_up_days;
        }
        for removed in before.person_ids.difference(&after.person_ids) {
            stored.person_ids.remove(removed);
        }
        let added = after.person_ids.difference(&before.person_ids);
        stored.person_ids.extend(added);
        Some(stored)
    }

    /// Gives the parts to whoever they are for. Nobody can answer an offer for
    /// the assignment before any more.
    pub fn hand_over(
        mut responsibility: Responsibility,
        parts: &BTreeSet<OwnerPart>,
        to: PartOwner,
        ids: OfferIds,
    ) -> Responsibility {
        let owners = &mut responsibility.owners;
        owners.assignment_id = ids.assignment_id;
        if parts.contains(&OwnerPart::Remembering) {
            owners.remembering = to;
        }
        if parts.contains(&OwnerPart::Doing) {
            owners.doing = to;
            owners.doing_id = ids.doing_id;
        }
        Self::withdraw(responsibility)
    }

    /// Asks somebody, in place of whatever was offered before.
    pub fn offer(responsibility: Responsibility, offer: ResponsibilityOffer) -> Responsibility {
        Responsibility {
            offer: Some(offer),
            other_offers: Vec::new(),
            ..responsibility
        }
    }

    /// Only this offer: another one may have been written at the same time.
    pub fn decline(
        mut responsibility: Responsibility,
        offer_id: OfferId,
        refusal: &Refusal,
    ) -> Responsibility {
        let offers = responsibility.offer.iter_mut();
        for offer in offers.chain(&mut responsibility.other_offers) {
            if offer.offer_id == offer_id {
                offer.declined = Some(refusal.clone());
            }
        }
        responsibility
    }

    /// Without any offer.
    pub fn withdraw(responsibility: Responsibility) -> Responsibility {
        Responsibility {
            offer: None,
            other_offers: Vec::new(),
            ..responsibility
        }
    }

    pub fn trash(responsibility: Responsibility, local_time: &LocalTime) -> Responsibility {
        Responsibility {
            trashed_at: Some(local_time.now),
            ..responsibility
        }
    }

    pub fn restore(responsibility: Responsibility) -> Responsibility {
        Responsibility {
            trashed_at: None,
            ..responsibility
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        household::{AssignmentId, DoingId, Timestamp},
        reminder::test_data::{CHILD, ME, PARTNER, TODAY, local},
        responsibility::{
            Owners, PartOwner,
            test_data::{offer, shoes},
        },
        responsibility_draft::{ResponsibilityDraft, test_data::shoes_draft},
    };

    fn edit(after: ResponsibilityDraft) -> ResponsibilityEdit {
        ResponsibilityEdit {
            responsibility_id: shoes().responsibility_id,
            before: shoes_draft(),
            after,
        }
    }

    /// Somebody else changed everything while the form was open.
    fn changed_meanwhile() -> Responsibility {
        Responsibility {
            title: "Boots".into(),
            person_ids: BTreeSet::from([CHILD, PARTNER]),
            follow_up_days: 7,
            ..shoes()
        }
    }

    #[test]
    fn everything_typed_is_applied() {
        let after = ResponsibilityDraft {
            title: "Clothes".into(),
            person_ids: BTreeSet::from([ME]),
            knowledge: "Size 32".into(),
            follow_up_days: 5,
            ..shoes_draft()
        };
        let changed = ResponsibilityUpdate::apply(shoes(), edit(after.clone())).unwrap();
        assert_eq!(ResponsibilityDraft::from(&changed), after);
    }

    #[test]
    fn what_was_left_alone_stays_as_it_is_now() {
        let same = ResponsibilityUpdate::apply(changed_meanwhile(), edit(shoes_draft()));
        assert_eq!(same, Some(changed_meanwhile()));
        let after = ResponsibilityDraft {
            person_ids: BTreeSet::from([ME]),
            ..shoes_draft()
        };
        let changed = ResponsibilityUpdate::apply(changed_meanwhile(), edit(after)).unwrap();
        assert_eq!(changed.person_ids, BTreeSet::from([ME, PARTNER]));
        assert_eq!(changed.title, "Boots");
    }

    #[test]
    fn two_texts_never_replace_each_other() {
        let stored = Responsibility {
            knowledge: "Size 32".into(),
            ..shoes()
        };
        let with = |knowledge: &str| {
            edit(ResponsibilityDraft {
                title: "Clothes".into(),
                knowledge: knowledge.into(),
                ..shoes_draft()
            })
        };
        let outdated = ResponsibilityUpdate::apply(stored.clone(), with("Size 33"));
        assert_eq!(outdated, None);
        let untouched = with(&shoes_draft().knowledge);
        let changed = ResponsibilityUpdate::apply(stored, untouched).unwrap();
        assert_eq!(changed.knowledge, "Size 32");
        assert_eq!(changed.title, "Clothes");
    }

    #[test]
    fn the_form_never_assigns_a_part() {
        let after = ResponsibilityDraft {
            remembering: PartOwner::Member(PARTNER),
            doing: PartOwner::Nobody,
            ..shoes_draft()
        };
        let changed = ResponsibilityUpdate::apply(shoes(), edit(after));
        assert_eq!(changed, Some(shoes()));
    }

    #[test]
    fn the_trash_gives_everything_back() {
        let trashed = ResponsibilityUpdate::trash(shoes(), &local(TODAY, 12, 0));
        assert_eq!(trashed.trashed_at, Some(local(TODAY, 12, 0).now));
        assert_eq!(ResponsibilityUpdate::restore(trashed), shoes());
    }

    fn offered() -> Responsibility {
        ResponsibilityUpdate::offer(
            Responsibility {
                other_offers: vec![offer(7)],
                ..shoes()
            },
            offer(5),
        )
    }

    #[test]
    fn there_is_one_offer_until_it_is_withdrawn() {
        let expected = Responsibility {
            offer: Some(offer(5)),
            ..shoes()
        };
        assert_eq!(offered(), expected);
        let both = Responsibility {
            other_offers: vec![offer(6)],
            ..offered()
        };
        assert_eq!(ResponsibilityUpdate::withdraw(both.clone()), shoes());
        let refusal = Refusal {
            at: Timestamp { unix_millis: 30 },
            note: "Not now".into(),
        };
        let declined = |number| ResponsibilityOffer {
            declined: Some(refusal.clone()),
            ..offer(number)
        };
        for (number, offers) in [
            (5, [declined(5), offer(6)]),
            (6, [offer(5), declined(6)]),
            (7, [offer(5), offer(6)]),
        ] {
            let id = offer(number).offer_id;
            let after = ResponsibilityUpdate::decline(both.clone(), id, &refusal);
            let after: Vec<_> = after.offer.into_iter().chain(after.other_offers).collect();
            assert_eq!(after, offers);
        }
    }

    #[test]
    fn whoever_takes_over_gets_exactly_these_parts() {
        let ids = OfferIds {
            offer_id: OfferId::from_bytes([8; 16]),
            assignment_id: AssignmentId::from_bytes([8; 16]),
            doing_id: DoingId::from_bytes([8; 16]),
        };
        let before = shoes().owners;
        let partner = PartOwner::Member(PARTNER);
        let (remembering, doing) = (OwnerPart::Remembering, OwnerPart::Doing);
        for (parts, expected) in [
            (
                &[remembering][..],
                Owners {
                    remembering: partner,
                    ..before
                },
            ),
            (
                &[doing],
                Owners {
                    doing: partner,
                    doing_id: ids.doing_id,
                    ..before
                },
            ),
            (
                &[remembering, doing],
                Owners {
                    remembering: partner,
                    doing: partner,
                    doing_id: ids.doing_id,
                    ..before
                },
            ),
        ] {
            let parts = parts.iter().copied().collect();
            let expected = Responsibility {
                owners: Owners {
                    assignment_id: ids.assignment_id,
                    ..expected
                },
                ..shoes()
            };
            let after = ResponsibilityUpdate::hand_over(offered(), &parts, partner, ids);
            assert_eq!(after, expected);
        }
    }
}
