//! What the page of the responsibilities shows.

use std::{cmp::Reverse, iter};

use mentalibra_core::{
    follow_up::PrivateFollowUps,
    hand_over::{HandOver, HandOverStep},
    household::{MemberId, ResponsibilityId},
    local_time::LocalTime,
    offer_rules::OfferRules,
    offer_wait::OfferWait,
    relief_rules::ReliefRules,
    responsibility::{OwnerPart, PartOwner, Responsibility, ResponsibilityOffer},
    task_occurrence::TaskOccurrence,
};

use crate::{
    dialog::{
        HandOverChoice, OfferKind, OfferSummary, PartOwnerName, PersonName, ReliefChoice,
        ReliefSummary, ResponsibilityDetails, ResponsibilityFilter, ResponsibilityGroup,
        ResponsibilityGroupKind, ResponsibilityRow, TaskFilter,
    },
    hand_over_mapping::shorten_note,
    list_draft_mapping::shorten,
    member_names::MemberNames,
    task_overview::TaskOverview,
};

/// Groups, names and counts responsibilities.
#[derive(Debug)]
pub(crate) struct ResponsibilityOverview;

impl ResponsibilityOverview {
    /// What I take care of comes first, what nobody does comes last. By title
    /// within a group, trash by when it was deleted.
    pub fn build(
        filter: ResponsibilityFilter,
        mut responsibilities: Vec<Responsibility>,
        occurrences: &[TaskOccurrence],
        names: MemberNames<'_>,
        local_time: &LocalTime,
    ) -> Vec<ResponsibilityGroup> {
        let is_trash = filter == ResponsibilityFilter::Trash;
        responsibilities.retain(|one| one.trashed_at.is_some() == is_trash);
        sort(&mut responsibilities);
        let create_group = |(kind, owns): (_, Owns)| {
            let rows = responsibilities.iter().filter(|one| owns.matches(one));
            let rows: Vec<_> = rows
                .map(|one| create_row(one, occurrences, names, local_time))
                .collect();
            (!rows.is_empty()).then_some(ResponsibilityGroup { kind, rows })
        };
        if is_trash {
            let trash = (ResponsibilityGroupKind::Trash, Owns::Anything);
            return create_group(trash).into_iter().collect();
        }
        let me = names.membership.me;
        let others = names.list_others().map(|(member_id, _)| member_id);
        let members = iter::once(me).chain(others).map(PartOwner::Member);
        let kinds = members.flat_map(|owner| {
            let name = name_owner(owner, names);
            let remembers = ResponsibilityGroupKind::Remembers(name.clone());
            let does = ResponsibilityGroupKind::Does(name);
            [
                (remembers, Owns::Part(OwnerPart::Remembering, owner)),
                (does, Owns::Part(OwnerPart::Doing, owner)),
            ]
        });
        let mentalibra = (
            ResponsibilityGroupKind::Remembers(PartOwnerName::Mentalibra),
            Owns::Part(OwnerPart::Remembering, PartOwner::Mentalibra),
        );
        let open = (ResponsibilityGroupKind::Open, Owns::NotEverything);
        let kinds = kinds.chain([mentalibra, open]);
        kinds.filter_map(create_group).collect()
    }

    /// Those with an offer that needs me: I can answer it, or somebody declined
    /// mine. While somebody else thinks about it, there is nothing to do.
    pub fn list_offers(
        mut responsibilities: Vec<Responsibility>,
        occurrences: &[TaskOccurrence],
        names: MemberNames<'_>,
        local_time: &LocalTime,
    ) -> Vec<ResponsibilityRow> {
        sort(&mut responsibilities);
        let needs_me = |row: &ResponsibilityRow| {
            let offer = row.offer.as_ref();
            offer.is_some_and(|offer| {
                offer.kind != OfferKind::WaitingForOther || offer.refusal.is_some()
            })
        };
        let rows = responsibilities.iter();
        let rows = rows.map(|one| create_row(one, occurrences, names, local_time));
        rows.filter(needs_me).collect()
    }

    /// `private` is missing if this device cannot keep an agreement.
    pub fn describe(
        responsibility: &Responsibility,
        occurrences: &[TaskOccurrence],
        private: Option<&PrivateFollowUps>,
        names: MemberNames<'_>,
        local_time: &LocalTime,
    ) -> ResponsibilityDetails {
        let tasks = list_open(responsibility.responsibility_id, occurrences);
        let tasks = tasks.cloned().collect();
        ResponsibilityDetails {
            row: create_row(responsibility, occurrences, names, local_time),
            draft: responsibility.into(),
            tasks: TaskOverview::build(TaskFilter::All, tasks, names, local_time),
            hand_overs: list_hand_overs(responsibility, names),
            relief: private.and_then(|private| describe_relief(responsibility, private, names)),
        }
    }

    /// Other members who hear of a question.
    pub fn list_askable(names: MemberNames<'_>) -> Vec<String> {
        let is_reachable = |id: &MemberId| names.membership.reachable_ids.contains(id);
        let others = names.list_others().map(|(member_id, _)| member_id);
        let others = others.filter(is_reachable);
        others.map(|member_id| member_id.to_string()).collect()
    }
}

/// Which responsibilities belong to a group.
#[derive(Debug, Clone, Copy)]
enum Owns {
    Anything,
    Part(OwnerPart, PartOwner),
    NotEverything,
}

impl Owns {
    fn matches(self, responsibility: &Responsibility) -> bool {
        let owners = responsibility.owners;
        match self {
            Self::Anything => true,
            Self::Part(OwnerPart::Remembering, owner) => owners.remembering == owner,
            Self::Part(OwnerPart::Doing, owner) => owners.doing == owner,
            Self::NotEverything => [owners.remembering, owners.doing].contains(&PartOwner::Nobody),
        }
    }
}

fn sort(responsibilities: &mut [Responsibility]) {
    responsibilities.sort_by_cached_key(|one| {
        // Only those in the trash have been trashed.
        let trashed_at = Reverse(one.trashed_at);
        (trashed_at, one.title.to_lowercase(), one.responsibility_id)
    });
}

/// Nobody is named who does not belong to the household any more.
fn name_owner(owner: PartOwner, names: MemberNames<'_>) -> PartOwnerName {
    match owner {
        PartOwner::Member(member_id) if member_id == names.membership.me => PartOwnerName::Me,
        PartOwner::Member(member_id) => names
            .find_other(member_id)
            .map_or(PartOwnerName::Nobody, PartOwnerName::Other),
        PartOwner::Mentalibra => PartOwnerName::Mentalibra,
        PartOwner::Nobody => PartOwnerName::Nobody,
    }
}

fn list_open(
    responsibility_id: ResponsibilityId,
    occurrences: &[TaskOccurrence],
) -> impl Iterator<Item = &TaskOccurrence> {
    occurrences.iter().filter(move |occurrence| {
        let task = &occurrence.entry.task;
        let is_open = !occurrence.is_done && task.trashed_at.is_none();
        is_open && task.responsibility_id == Some(responsibility_id)
    })
}

fn create_row(
    responsibility: &Responsibility,
    occurrences: &[TaskOccurrence],
    names: MemberNames<'_>,
    local_time: &LocalTime,
) -> ResponsibilityRow {
    let is_for = |person: &&PersonName| {
        let person_id = MemberId::parse(&person.person_id);
        person_id.is_some_and(|id| responsibility.person_ids.contains(&id))
    };
    let persons = names.persons.iter().filter(is_for);
    let current = OfferRules::find_current(responsibility, names.membership);
    ResponsibilityRow {
        responsibility_id: responsibility.responsibility_id.to_string(),
        title: shorten(&responsibility.title),
        remembering: name_owner(responsibility.owners.remembering, names),
        doing: name_owner(responsibility.owners.doing, names),
        person_names: persons.map(|person| person.name.clone()).collect(),
        open_task_count: list_open(responsibility.responsibility_id, occurrences).count(),
        has_conflict: responsibility.has_conflict,
        offer: current.and_then(|offer| summarize(responsibility, offer, names, local_time)),
        has_later_offer: has_later_offer(responsibility, current, names.membership.me),
    }
}

/// `None` if it is between others, or if I already said that I would rather
/// not.
fn summarize(
    responsibility: &Responsibility,
    offer: &ResponsibilityOffer,
    names: MemberNames<'_>,
    local_time: &LocalTime,
) -> Option<OfferSummary> {
    let me = names.membership.me;
    let asked = OfferRules::find_asked_member(offer);
    let (kind, other) = if offer.proposed_by == me {
        (OfferKind::WaitingForOther, asked)
    } else if asked != Some(me) || offer.declined.is_some() {
        return None;
    } else if offer.to == me {
        (OfferKind::OfferedToMe, Some(offer.proposed_by))
    } else {
        (OfferKind::AskedOfMe, Some(offer.proposed_by))
    };
    let refusal = offer.declined.as_ref();
    let days = responsibility.follow_up_days;
    let ends = OfferWait::find_end(offer.offered_at, None, days, &local_time.time_zone);
    Some(OfferSummary {
        offer_id: offer.offer_id.to_string(),
        kind,
        parts: offer.parts.iter().copied().collect(),
        other_name: other.and_then(|member_id| names.find_other(member_id)),
        note: shorten_note(&offer.note),
        refusal: refusal.map(|refusal| shorten_note(&refusal.note)),
        is_unanswered: refusal.is_none() && ends <= local_time.now,
    })
}

fn has_later_offer(
    responsibility: &Responsibility,
    current: Option<&ResponsibilityOffer>,
    me: MemberId,
) -> bool {
    let assignment_id = responsibility.owners.assignment_id;
    let mut offers = responsibility
        .offer
        .iter()
        .chain(&responsibility.other_offers);
    current.is_some_and(|current| {
        offers.any(|offer| {
            offer.offer_id != current.offer_id
                && offer.proposed_by == me
                && offer.assignment_id == assignment_id
                && offer.declined.is_none()
        })
    })
}

/// `None` if I do not do it, or if there is nobody else.
fn describe_relief(
    responsibility: &Responsibility,
    private: &PrivateFollowUps,
    names: MemberNames<'_>,
) -> Option<ReliefSummary> {
    let can_agree = |member_id: &MemberId| {
        ReliefRules::can_agree(responsibility, Some(*member_id), names.membership)
    };
    let others = names.list_others();
    let others = others.filter(|(member_id, _)| can_agree(member_id));
    let choices: Vec<_> = others
        .map(|(member_id, name)| ReliefChoice {
            member_id: member_id.to_string(),
            name: name.to_owned(),
        })
        .collect();
    let mut agreements = private.agreements.iter();
    let agreement = agreements.find(|agreement| {
        agreement.responsibility_id == responsibility.responsibility_id
            && agreement.doing_id == responsibility.owners.doing_id
    });
    let member_id = agreement.and_then(|agreement| agreement.relief_member_id);
    let member_id = member_id.filter(can_agree);
    (!choices.is_empty()).then(|| ReliefSummary {
        member_id: member_id.map(|member_id| member_id.to_string()),
        choices,
    })
}

/// Everything the rules allow, so that the page offers nothing else.
fn list_hand_overs(responsibility: &Responsibility, names: MemberNames<'_>) -> Vec<HandOverChoice> {
    use OwnerPart::{Doing, Remembering};
    let me = names.membership.me;
    let others = names.list_others().map(|(member_id, _)| member_id);
    let members = iter::once(me).chain(others).map(PartOwner::Member);
    let targets: Vec<_> = members
        .chain([PartOwner::Mentalibra, PartOwner::Nobody])
        .collect();
    let mut choices = Vec::new();
    for parts in [&[Remembering, Doing][..], &[Remembering], &[Doing]] {
        for &to in &targets {
            let hand_over = HandOver {
                parts: parts.iter().copied().collect(),
                to,
                note: String::new(),
            };
            let step = OfferRules::decide(responsibility, &hand_over, names.membership);
            let asked = match step {
                None => continue,
                Some(HandOverStep::AtOnce) => None,
                Some(HandOverStep::NeedsAnswer { from, to }) => {
                    from.filter(|_| to == me).or(Some(to))
                }
            };
            choices.push(HandOverChoice {
                parts: parts.to_vec(),
                to: to.into(),
                to_name: name_owner(to, names),
                asked_name: asked.and_then(|member_id| names.find_other(member_id)),
            });
        }
    }
    choices
}

#[cfg(test)]
mod tests {
    use mentalibra_core::{
        household::{AssignmentId, DoingId, OfferId, Timestamp},
        membership::Membership,
        responsibility::{Owners, Refusal},
    };

    use super::*;
    use crate::dialog::PartOwnerInput;

    use OwnerPart::{Doing, Remembering};
    use PartOwner::{Member, Mentalibra, Nobody};

    const ME: MemberId = MemberId::from_bytes([1; 16]);
    const ALEX: MemberId = MemberId::from_bytes([2; 16]);
    const KIM: MemberId = MemberId::from_bytes([3; 16]);
    /// Whose devices are all suspended.
    const ROBIN: MemberId = MemberId::from_bytes([4; 16]);
    const LEFT: MemberId = MemberId::from_bytes([5; 16]);
    const CHILD: MemberId = MemberId::from_bytes([6; 16]);

    fn everybody() -> (Vec<PersonName>, Membership) {
        let person = |(member_id, name): (MemberId, &str)| PersonName {
            person_id: member_id.to_string(),
            name: name.into(),
            is_member: member_id != CHILD,
            is_me: member_id == ME,
        };
        let names = [
            (ME, "Sam"),
            (ALEX, "Alex"),
            (KIM, "Kim"),
            (ROBIN, "Robin"),
            (CHILD, "Mia"),
        ];
        let membership = Membership {
            me: ME,
            member_ids: [ME, ALEX, KIM, ROBIN].into(),
            reachable_ids: [ME, ALEX, KIM].into(),
        };
        (names.map(person).into(), membership)
    }

    fn with_names<T>(show: impl FnOnce(MemberNames<'_>) -> T) -> T {
        let (persons, membership) = everybody();
        show(MemberNames {
            persons: &persons,
            membership: &membership,
        })
    }

    fn responsibility(title: &str, remembering: PartOwner, doing: PartOwner) -> Responsibility {
        let byte = title.as_bytes()[0];
        Responsibility {
            responsibility_id: ResponsibilityId::from_bytes([byte; 16]),
            title: title.into(),
            person_ids: [CHILD].into(),
            owners: Owners {
                assignment_id: AssignmentId::from_bytes([1; 16]),
                doing_id: DoingId::from_bytes([1; 16]),
                remembering,
                doing,
            },
            has_conflict: false,
            offer: None,
            other_offers: Vec::new(),
            knowledge: String::new(),
            follow_up_days: 3,
            created_at: Timestamp { unix_millis: 0 },
            trashed_at: None,
        }
    }

    /// An offer of what Alex does.
    fn offer(byte: u8, to: MemberId, proposed_by: MemberId) -> ResponsibilityOffer {
        ResponsibilityOffer {
            offer_id: OfferId::from_bytes([byte; 16]),
            assignment_id: AssignmentId::from_bytes([1; 16]),
            parts: [Doing].into(),
            from: Some(ALEX),
            to,
            proposed_by,
            note: "n".repeat(501),
            offered_at: Timestamp { unix_millis: 0 },
            declined: None,
        }
    }

    fn declined(offer: ResponsibilityOffer) -> ResponsibilityOffer {
        ResponsibilityOffer {
            declined: Some(Refusal {
                at: Timestamp { unix_millis: 0 },
                note: "Not now".into(),
            }),
            ..offer
        }
    }

    const fn after(unix_millis: i64) -> LocalTime {
        LocalTime {
            now: Timestamp { unix_millis },
            today: jiff::civil::date(1970, 1, 1),
            time_zone: String::new(),
        }
    }

    fn row(responsibility: &Responsibility) -> ResponsibilityRow {
        with_names(|names| create_row(responsibility, &[], names, &after(0)))
    }

    #[test]
    fn mine_come_first_and_open_ones_last() {
        let responsibilities = vec![
            responsibility("shoes", Mentalibra, Member(ALEX)),
            responsibility("Car", Member(ME), Member(ALEX)),
            responsibility("Doctor", Nobody, Member(ME)),
            responsibility("Zoo", Member(ROBIN), Nobody),
        ];
        let active = ResponsibilityFilter::Active;
        let groups = with_names(|names| {
            ResponsibilityOverview::build(active, responsibilities, &[], names, &after(0))
        });
        let groups = groups.into_iter().map(|group| {
            let titles = group.rows.into_iter().map(|row| row.title);
            (group.kind, titles.collect::<Vec<_>>().join(", "))
        });
        use ResponsibilityGroupKind::{Does, Open, Remembers};
        let other = |name: &str| PartOwnerName::Other(name.into());
        let expected = [
            (Remembers(PartOwnerName::Me), "Car"),
            (Does(PartOwnerName::Me), "Doctor"),
            (Does(other("Alex")), "Car, shoes"),
            (Remembers(other("Robin")), "Zoo"),
            (Remembers(PartOwnerName::Mentalibra), "shoes"),
            (Open, "Doctor, Zoo"),
        ];
        let expected = expected.map(|(kind, titles)| (kind, titles.to_owned()));
        assert_eq!(groups.collect::<Vec<_>>(), expected);
    }

    #[test]
    fn trash_begins_with_the_latest_one() {
        let trashed = |title, unix_millis| Responsibility {
            trashed_at: Some(Timestamp { unix_millis }),
            ..responsibility(title, Mentalibra, Nobody)
        };
        let all = vec![
            trashed("Car", 1),
            trashed("Doctor", 2),
            responsibility("Shoes", Mentalibra, Nobody),
        ];
        let trash = ResponsibilityFilter::Trash;
        let groups =
            with_names(|names| ResponsibilityOverview::build(trash, all, &[], names, &after(0)));
        let titles = groups[0].rows.iter().map(|row| row.title.as_str());
        assert_eq!(titles.collect::<Vec<_>>(), ["Doctor", "Car"]);
        assert_eq!(groups.len(), 1);
    }

    #[test]
    fn whoever_left_is_not_named() {
        let row = row(&responsibility("Car", Member(LEFT), Member(ALEX)));
        assert_eq!(row.remembering, PartOwnerName::Nobody);
        assert_eq!(row.doing, PartOwnerName::Other("Alex".into()));
        assert_eq!(row.person_names, ["Mia"]);
    }

    #[test]
    fn an_offer_shows_to_both_sides_until_it_is_answered() {
        use OfferKind::{AskedOfMe, OfferedToMe, WaitingForOther};
        let alexs = responsibility("Car", Mentalibra, Member(ALEX));
        let mine = responsibility("Car", Mentalibra, Member(ME));
        let from_me = |offer| ResponsibilityOffer {
            from: Some(ME),
            ..offer
        };
        for (responsibility, offer, expected) in [
            (&alexs, offer(1, ME, ALEX), Some(OfferedToMe)),
            (&alexs, offer(1, ME, ME), Some(WaitingForOther)),
            (&mine, from_me(offer(1, ALEX, ALEX)), Some(AskedOfMe)),
            (&mine, from_me(offer(1, ALEX, ME)), Some(WaitingForOther)),
            (&alexs, offer(1, KIM, ALEX), None),
            (&alexs, declined(offer(1, ME, ALEX)), None),
            (&alexs, declined(offer(1, ME, ME)), Some(WaitingForOther)),
        ] {
            let responsibility = Responsibility {
                offer: Some(offer.clone()),
                ..responsibility.clone()
            };
            let expected = expected.map(|kind| OfferSummary {
                offer_id: "01".repeat(16),
                kind,
                parts: vec![Doing],
                other_name: Some("Alex".into()),
                note: "n".repeat(500),
                refusal: offer.declined.map(|refusal| refusal.note),
                is_unanswered: false,
            });
            assert_eq!(row(&responsibility).offer, expected);
        }
    }

    #[test]
    fn after_some_days_it_says_that_nobody_answered() {
        const DAY: i64 = 24 * 60 * 60_000;
        let is_unanswered = |offer, now| {
            let responsibility = Responsibility {
                offer: Some(offer),
                ..responsibility("Car", Mentalibra, Member(ALEX))
            };
            let row = with_names(|names| create_row(&responsibility, &[], names, &after(now)));
            row.offer.unwrap().is_unanswered
        };
        assert!(!is_unanswered(offer(1, ME, ME), 3 * DAY - 1));
        assert!(is_unanswered(offer(1, ME, ME), 3 * DAY));
        assert!(!is_unanswered(declined(offer(1, ME, ME)), 3 * DAY));
    }

    #[test]
    fn only_offers_that_need_me_are_listed() {
        let with_offer = |title, offer| Responsibility {
            offer: Some(offer),
            ..responsibility(title, Mentalibra, Member(ALEX))
        };
        let all = vec![
            with_offer("Car", offer(1, ME, ME)),
            with_offer("Doctor", offer(2, KIM, ALEX)),
            with_offer("Shoes", offer(3, ME, ALEX)),
            with_offer("Garden", declined(offer(4, ME, ME))),
            responsibility("Zoo", Mentalibra, Member(ALEX)),
        ];
        let rows =
            with_names(|names| ResponsibilityOverview::list_offers(all, &[], names, &after(0)));
        let titles = rows.iter().map(|row| row.title.as_str());
        assert_eq!(titles.collect::<Vec<_>>(), ["Garden", "Shoes"]);
    }

    #[test]
    fn i_hear_that_my_offer_has_to_wait_for_another_one() {
        let two = |other: ResponsibilityOffer| {
            let responsibility = Responsibility {
                offer: Some(offer(1, KIM, ALEX)),
                other_offers: vec![other],
                ..responsibility("Car", Mentalibra, Member(ALEX))
            };
            row(&responsibility).has_later_offer
        };
        let mine = offer(2, ME, ME);
        assert!(two(mine.clone()));
        assert!(!two(declined(mine.clone())));
        assert!(!two(offer(2, KIM, KIM)));
        let for_another_assignment = ResponsibilityOffer {
            assignment_id: AssignmentId::from_bytes([2; 16]),
            ..mine.clone()
        };
        assert!(!two(for_another_assignment));
        let only_mine = Responsibility {
            offer: Some(mine),
            ..responsibility("Car", Mentalibra, Member(ALEX))
        };
        assert!(!row(&only_mine).has_later_offer);
    }

    #[test]
    fn the_page_offers_only_what_is_possible() {
        let list = |remembering, doing| {
            let responsibility = responsibility("Car", remembering, doing);
            let choices = with_names(|names| list_hand_overs(&responsibility, names));
            let choices = choices.into_iter();
            choices
                .map(|choice| (choice.parts, choice.to, choice.asked_name))
                .collect::<Vec<_>>()
        };
        let member = |member_id: MemberId| PartOwnerInput::Member(member_id.to_string());
        let name = |name: &str| Some(name.to_owned());
        assert_eq!(
            list(Mentalibra, Member(ALEX)),
            [
                (vec![Remembering], member(ME), None),
                (vec![Remembering], member(ALEX), name("Alex")),
                (vec![Remembering], member(KIM), name("Kim")),
                (vec![Doing], member(ME), name("Alex")),
            ]
        );
        assert_eq!(
            list(Member(ME), Member(ME)),
            [
                (vec![Remembering, Doing], member(ALEX), name("Alex")),
                (vec![Remembering, Doing], member(KIM), name("Kim")),
                (vec![Remembering, Doing], PartOwnerInput::Nobody, None),
                (vec![Remembering], member(ALEX), name("Alex")),
                (vec![Remembering], member(KIM), name("Kim")),
                (vec![Remembering], PartOwnerInput::Mentalibra, None),
                (vec![Remembering], PartOwnerInput::Nobody, None),
                (vec![Doing], member(ALEX), name("Alex")),
                (vec![Doing], member(KIM), name("Kim")),
                (vec![Doing], PartOwnerInput::Nobody, None),
            ]
        );
    }

    #[test]
    fn only_others_who_hear_of_it_can_be_asked() {
        let askable = with_names(ResponsibilityOverview::list_askable);
        assert_eq!(askable, [ALEX.to_string(), KIM.to_string()]);
    }
}
