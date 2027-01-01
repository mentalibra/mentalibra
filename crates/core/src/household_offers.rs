//! What others ask me.

use crate::{
    membership::Membership,
    offer_rules::OfferRules,
    reminder::OpenOffer,
    responsibility::{Responsibility, USUAL_FOLLOW_UP_DAYS},
    task_occurrence::TaskOccurrence,
    task_offer_rules::TaskOfferRules,
};

/// Collects the offers that wait for my answer, of responsibilities and of
/// single tasks.
#[derive(Debug)]
pub struct HouseholdOffers;

impl HouseholdOffers {
    pub fn list_asked(
        responsibilities: &[Responsibility],
        occurrences: &[TaskOccurrence],
        membership: &Membership,
    ) -> Vec<OpenOffer> {
        let me = Some(membership.me);
        let responsibilities = responsibilities.iter().filter_map(|one| {
            let offer = OfferRules::find_current(one, membership)?;
            let is_mine = offer.declined.is_none() && OfferRules::find_asked_member(offer) == me;
            is_mine.then(|| OpenOffer {
                offer_id: offer.offer_id,
                task_id: None,
                title: one.title.clone(),
                is_request: offer.proposed_by == offer.to,
                is_urgent: false,
                due: None,
                follow_up_days: one.follow_up_days,
            })
        });
        let tasks = occurrences.iter().filter_map(|occurrence| {
            let task = &occurrence.entry.task;
            let responsibility = occurrence.entry.responsibility.as_ref();
            let offer = TaskOfferRules::find_current(occurrence, membership)?;
            let asked = TaskOfferRules::find_asked_member(offer);
            let is_mine = offer.declined.is_none() && asked == me;
            is_mine.then(|| OpenOffer {
                offer_id: offer.offer_id,
                task_id: Some(task.task_id),
                title: task.title.clone(),
                is_request: offer.proposed_by == offer.to,
                is_urgent: offer.is_urgent,
                due: occurrence.due,
                follow_up_days: responsibility
                    .map_or(USUAL_FOLLOW_UP_DAYS, |one| one.follow_up_days),
            })
        });
        responsibilities.chain(tasks).collect()
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;
    use crate::{
        household::{MemberId, Timestamp},
        reminder::test_data::{ME, PARTNER, TODAY, task},
        responsibility::{
            PartOwner, Refusal,
            test_data::{offer, owners, shoes},
        },
        task_occurrence::LocalDue,
        task_offer::{TaskOffer, test_data::task_offer},
    };

    fn list(offer: &TaskOffer, me: MemberId) -> Vec<OpenOffer> {
        let members = BTreeSet::from([ME, PARTNER]);
        let membership = Membership {
            me,
            member_ids: members.clone(),
            reachable_ids: members,
        };
        let owned = Responsibility {
            owners: owners(1, PartOwner::Member(ME), PartOwner::Member(ME)),
            offer: Some(crate::responsibility::ResponsibilityOffer {
                assignment_id: owners(1, PartOwner::Nobody, PartOwner::Nobody).assignment_id,
                from: offer.from,
                to: offer.to,
                proposed_by: offer.proposed_by,
                declined: offer.declined.clone(),
                ..self::offer(5)
            }),
            ..shoes()
        };
        let mut paper = task("Paper", TODAY, None);
        paper.entry.task.offers = vec![offer.clone()];
        let nothing = task("Nothing", TODAY, None);
        HouseholdOffers::list_asked(&[owned, shoes()], &[nothing, paper], &membership)
    }

    #[test]
    fn only_whoever_is_asked_has_to_answer() {
        let given = TaskOffer {
            is_urgent: true,
            ..task_offer(1)
        };
        let expected = |is_request| {
            [
                OpenOffer {
                    offer_id: offer(5).offer_id,
                    task_id: None,
                    title: shoes().title,
                    is_request,
                    is_urgent: false,
                    due: None,
                    follow_up_days: 3,
                },
                OpenOffer {
                    offer_id: given.offer_id,
                    task_id: Some(task("Paper", TODAY, None).entry.task.task_id),
                    title: "Paper".into(),
                    is_request,
                    is_urgent: true,
                    due: Some(LocalDue {
                        date: TODAY,
                        time: None,
                    }),
                    follow_up_days: 3,
                },
            ]
        };
        assert_eq!(list(&given, PARTNER), expected(false));
        assert_eq!(list(&given, ME), []);
        let requested = TaskOffer {
            proposed_by: PARTNER,
            ..given.clone()
        };
        assert_eq!(list(&requested, ME), expected(true));
        assert_eq!(list(&requested, PARTNER), []);
        let declined = TaskOffer {
            declined: Some(Refusal {
                at: Timestamp { unix_millis: 1 },
                note: String::new(),
            }),
            ..given.clone()
        };
        assert_eq!(list(&declined, PARTNER), []);
    }
}
