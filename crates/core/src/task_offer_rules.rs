//! Rules for handing over single tasks.

use crate::{
    hand_over::HandOverStep,
    household::{MemberId, OfferId},
    membership::Membership,
    offer_rules::OfferRules,
    task_assignees::TaskAssignees,
    task_draft::{AssignmentScope, TaskAssignment},
    task_occurrence::TaskOccurrence,
    task_offer::TaskOffer,
    visibility::Visibility,
};

/// Decides who has to agree, and which offer counts, for the same reasons as
/// `OfferRules`.
///
/// Everybody can take a task off somebody once without asking: that is help.
#[derive(Debug)]
pub struct TaskOfferRules;

impl TaskOfferRules {
    /// `None` if it is not possible: the occurrence is done or out of date, the
    /// task is private, it already is where it should go, or it belongs to
    /// somebody who is not asked. With a responsibility somebody else can only
    /// help out: for good, that is handed over.
    pub fn decide(
        occurrence: &TaskOccurrence,
        assignment: &TaskAssignment,
        membership: &Membership,
    ) -> Option<HandOverStep> {
        let is_possible = occurrence.number == assignment.number
            && can_change(occurrence, assignment.scope)
            && assignment.note.chars().count() <= OfferRules::MAX_NOTE_CHARS;
        let owner = find_owner(occurrence, assignment.scope);
        is_possible
            .then(|| Self::decide_owner(owner, assignment.assignee, assignment.scope, membership))
            .flatten()
    }

    /// The same for any task, whatever is up of it now.
    pub fn decide_owner(
        owner: Option<MemberId>,
        to: Option<MemberId>,
        scope: AssignmentScope,
        membership: &Membership,
    ) -> Option<HandOverStep> {
        if owner == to {
            return None;
        }
        // What belongs to whoever is no member any more is open.
        let owner = owner.filter(|owner| membership.member_ids.contains(owner));
        let me = membership.me;
        let ask = |asked, to| {
            let is_reachable = membership.reachable_ids.contains(&asked);
            is_reachable.then_some(HandOverStep::NeedsAnswer { from: owner, to })
        };
        match (owner, to) {
            (Some(owner), Some(to)) if to == me && scope == AssignmentScope::FromNowOn => {
                ask(owner, to)
            }
            (_, Some(to)) if to == me => Some(HandOverStep::AtOnce),
            // Only whoever has it can give it away.
            (Some(owner), _) if owner != me => None,
            (_, Some(to)) => ask(to, to),
            (_, None) => Some(HandOverStep::AtOnce),
        }
    }

    /// The offer that waits for an answer or was declined. One that still
    /// waits comes first: several can be written at the same time.
    pub fn find_current<'a>(
        occurrence: &'a TaskOccurrence,
        membership: &Membership,
    ) -> Option<&'a TaskOffer> {
        let offers = occurrence.entry.task.offers.iter();
        let mut offers = offers.filter(|offer| is_valid(occurrence, offer, membership));
        let waiting = offers.clone().find(|offer| offer.declined.is_none());
        waiting.or_else(|| offers.next())
    }

    /// The offer I am asked about, if it is the one the page showed.
    pub fn find_asked<'a>(
        occurrence: &'a TaskOccurrence,
        offer_id: OfferId,
        membership: &Membership,
    ) -> Option<&'a TaskOffer> {
        Self::find_current(occurrence, membership).filter(|offer| {
            offer.offer_id == offer_id
                && offer.declined.is_none()
                && Self::find_asked_member(offer) == Some(membership.me)
        })
    }

    /// My own offer, if it is the one the page showed. Also if it was
    /// declined: then it can be put away.
    pub fn find_own<'a>(
        occurrence: &'a TaskOccurrence,
        offer_id: OfferId,
        membership: &Membership,
    ) -> Option<&'a TaskOffer> {
        Self::find_current(occurrence, membership)
            .filter(|offer| offer.offer_id == offer_id && offer.proposed_by == membership.me)
    }

    /// Whoever has to answer: always the other side. `None` if there is none.
    pub fn find_asked_member(offer: &TaskOffer) -> Option<MemberId> {
        if offer.proposed_by == offer.to {
            offer.from
        } else {
            Some(offer.to)
        }
    }
}

/// Whether somebody else can take care of this occurrence at all.
fn can_change(occurrence: &TaskOccurrence, scope: AssignmentScope) -> bool {
    let TaskOccurrence { entry, is_done, .. } = occurrence;
    let is_linked = entry.task.responsibility_id.is_some();
    entry.visibility == Visibility::Shared
        && !is_done
        && entry.task.trashed_at.is_none()
        && !(is_linked && scope == AssignmentScope::FromNowOn)
}

fn find_owner(occurrence: &TaskOccurrence, scope: AssignmentScope) -> Option<MemberId> {
    match scope {
        AssignmentScope::OnlyThisTime => occurrence.assignee,
        AssignmentScope::FromNowOn => TaskAssignees::find_regular(&occurrence.entry),
    }
}

/// Whether it was made for what is up now, by somebody who may, and names
/// whoever really has the task.
fn is_valid(occurrence: &TaskOccurrence, offer: &TaskOffer, membership: &Membership) -> bool {
    let is_member = |member_id: &MemberId| membership.member_ids.contains(member_id);
    let owner = find_owner(occurrence, offer.scope).filter(is_member);
    let has_other_side = match offer.from {
        Some(from) => from != offer.to && [from, offer.to].contains(&offer.proposed_by),
        None => offer.proposed_by != offer.to,
    };
    offer.number == occurrence.number
        && offer.assignment_id == TaskAssignees::find_assignment_id(occurrence, offer.scope)
        && can_change(occurrence, offer.scope)
        && offer.from == owner
        && is_member(&offer.to)
        && is_member(&offer.proposed_by)
        && has_other_side
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use jiff::civil::date;

    use super::*;
    use crate::{
        area_merge::AreaMerge,
        household::{AreaDocument, AssignmentId, ResponsibilityId, Timestamp},
        household_document_mapper::test_data::founding_documents,
        reminder::test_data::{ME, PARTNER, local},
        responsibility::{
            PartOwner, Refusal, Responsibility,
            test_data::{owners, shoes},
        },
        task::{Substitute, Task},
        task_document_mapper::TaskDocumentMapper,
        task_draft::{TaskEntry, test_data::task_entry},
        task_occurrences::TaskOccurrences,
        task_offer::test_data::task_offer,
        task_update::TaskUpdate,
    };

    use AssignmentScope::{FromNowOn, OnlyThisTime};

    const KIM: MemberId = MemberId::from_bytes([0x66; 16]);
    /// Another member, whose only device is suspended.
    const UNREACHABLE: MemberId = MemberId::from_bytes([0x44; 16]);
    const GONE: MemberId = MemberId::from_bytes([0x55; 16]);

    fn membership(me: MemberId) -> Membership {
        Membership {
            me,
            member_ids: BTreeSet::from([ME, PARTNER, KIM, UNREACHABLE]),
            reachable_ids: BTreeSet::from([ME, PARTNER, KIM]),
        }
    }

    /// The first occurrence of a task that this member has for good.
    fn owned(owner: Option<MemberId>) -> TaskOccurrence {
        let mut entry = task_entry(1, Visibility::Shared);
        entry.task.assignee = owner;
        TaskOccurrences::find(entry, &local(date(2026, 12, 25), 12, 0))
    }

    fn change(
        occurrence: &TaskOccurrence,
        change: impl FnOnce(&mut crate::task_draft::TaskEntry),
    ) -> TaskOccurrence {
        let mut entry = occurrence.entry.clone();
        change(&mut entry);
        TaskOccurrences::find(entry, &local(date(2026, 12, 25), 12, 0))
    }

    fn assignment(to: Option<MemberId>, scope: AssignmentScope) -> TaskAssignment {
        TaskAssignment {
            number: 1,
            assignee: to,
            scope,
            note: String::new(),
            is_urgent: false,
        }
    }

    const AT_ONCE: Option<HandOverStep> = Some(HandOverStep::AtOnce);

    #[expect(clippy::unnecessary_wraps, reason = "it is compared to a decision")]
    const fn asks(from: Option<MemberId>, to: MemberId) -> Option<HandOverStep> {
        Some(HandOverStep::NeedsAnswer { from, to })
    }

    #[test]
    fn whoever_is_concerned_has_a_say() {
        let (me, partner) = (Some(ME), Some(PARTNER));
        for (owner, to, once, for_good) in [
            (None, me, AT_ONCE, AT_ONCE),
            (Some(GONE), me, AT_ONCE, AT_ONCE),
            (partner, me, AT_ONCE, asks(partner, ME)),
            (Some(UNREACHABLE), me, AT_ONCE, None),
            (me, me, None, None),
            (me, partner, asks(me, PARTNER), asks(me, PARTNER)),
            (None, partner, asks(None, PARTNER), asks(None, PARTNER)),
            (me, Some(UNREACHABLE), None, None),
            (me, Some(GONE), None, None),
            (me, None, AT_ONCE, AT_ONCE),
            (Some(GONE), None, AT_ONCE, AT_ONCE),
            (None, None, None, None),
            (partner, None, None, None),
            (partner, Some(KIM), None, None),
        ] {
            let decide = |scope| {
                TaskOfferRules::decide(&owned(owner), &assignment(to, scope), &membership(ME))
            };
            assert_eq!(decide(OnlyThisTime), once, "{owner:?} to {to:?} once");
            assert_eq!(decide(FromNowOn), for_good, "{owner:?} to {to:?} for good");
        }
    }

    #[test]
    fn whoever_does_it_this_time_decides_about_this_time() {
        // Mine for good, but my partner does it this time.
        let occurrence = change(&owned(Some(ME)), |entry| {
            entry.task.substitute = Some(Substitute {
                number: 1,
                assignee: Some(PARTNER),
                assignment_id: None,
            });
        });
        let decide = |to, scope, me| {
            TaskOfferRules::decide(&occurrence, &assignment(to, scope), &membership(me))
        };
        assert_eq!(decide(Some(KIM), OnlyThisTime, ME), None);
        assert_eq!(decide(Some(KIM), FromNowOn, ME), asks(Some(ME), KIM));
        let given = decide(Some(KIM), OnlyThisTime, PARTNER);
        assert_eq!(given, asks(Some(PARTNER), KIM));
        assert_eq!(decide(Some(ME), OnlyThisTime, ME), AT_ONCE);
    }

    fn linked() -> TaskOccurrence {
        change(&owned(None), |entry| {
            entry.task.responsibility_id = Some(ResponsibilityId::from_bytes([1; 16]));
            entry.responsibility = Some(Responsibility {
                owners: owners(4, PartOwner::Nobody, PartOwner::Member(ME)),
                ..shoes()
            });
        })
    }

    #[test]
    fn only_an_open_shared_occurrence_changes_hands() {
        let decide = |occurrence: &TaskOccurrence, assignment: &TaskAssignment| {
            TaskOfferRules::decide(occurrence, assignment, &membership(ME))
        };
        let mine = owned(Some(ME));
        let open = assignment(None, FromNowOn);
        assert_eq!(decide(&mine, &open), AT_ONCE);
        for impossible in [
            change(&mine, |entry| entry.visibility = Visibility::Private),
            change(&mine, |entry| {
                entry.task.trashed_at = Some(Timestamp { unix_millis: 1 });
            }),
            TaskOccurrence {
                is_done: true,
                ..mine.clone()
            },
            TaskOccurrence {
                number: 2,
                ..mine.clone()
            },
        ] {
            assert_eq!(decide(&impossible, &open), None);
        }
        // For good, the whole responsibility is handed over.
        assert_eq!(decide(&linked(), &assignment(None, OnlyThisTime)), AT_ONCE);
        assert_eq!(decide(&linked(), &open), None);
        let note = |chars| TaskAssignment {
            note: "ü".repeat(chars),
            ..open.clone()
        };
        assert_eq!(decide(&mine, &note(500)), AT_ONCE);
        assert_eq!(decide(&mine, &note(501)), None);
    }

    fn refused(offer: TaskOffer) -> TaskOffer {
        TaskOffer {
            declined: Some(Refusal {
                at: Timestamp { unix_millis: 9 },
                note: String::new(),
            }),
            ..offer
        }
    }

    fn with(occurrence: &TaskOccurrence, offers: Vec<TaskOffer>) -> TaskOccurrence {
        change(occurrence, |entry| entry.task.offers = offers)
    }

    fn is_current(occurrence: &TaskOccurrence, offer: &TaskOffer) -> bool {
        let with = with(occurrence, vec![offer.clone()]);
        TaskOfferRules::find_current(&with, &membership(ME)).is_some()
    }

    #[test]
    fn an_offer_counts_only_for_what_it_was_made() {
        let mine = owned(Some(ME));
        let offer = task_offer(1);
        assert!(is_current(&mine, &offer));
        let id = Some(AssignmentId::from_bytes([7; 16]));
        let anew = change(&mine, |entry| entry.task.assignment_id = id);
        assert!(!is_current(&anew, &offer));
        let made_since = TaskOffer {
            assignment_id: id,
            ..offer.clone()
        };
        assert!(is_current(&anew, &made_since));
        assert!(!is_current(&owned(Some(KIM)), &offer));
        assert!(!is_current(&owned(None), &offer));
        for broken in [
            TaskOffer {
                number: 2,
                ..offer.clone()
            },
            TaskOffer {
                from: None,
                ..offer.clone()
            },
            TaskOffer {
                to: GONE,
                ..offer.clone()
            },
            TaskOffer {
                to: ME,
                ..offer.clone()
            },
            // Written by somebody who has no say.
            TaskOffer {
                proposed_by: KIM,
                ..offer.clone()
            },
        ] {
            assert!(!is_current(&mine, &broken), "{broken:?}");
        }
        for impossible in [
            change(&mine, |entry| entry.visibility = Visibility::Private),
            change(&mine, |entry| {
                entry.task.trashed_at = Some(Timestamp { unix_millis: 1 });
            }),
        ] {
            assert!(!is_current(&impossible, &offer));
        }
    }

    #[test]
    fn an_offer_of_an_open_task_needs_another_side() {
        let open = |proposed_by| TaskOffer {
            from: None,
            proposed_by,
            ..task_offer(1)
        };
        for (by, is_valid) in [(ME, true), (KIM, true), (PARTNER, false), (GONE, false)] {
            assert_eq!(is_current(&owned(None), &open(by)), is_valid);
            let left = is_current(&owned(Some(GONE)), &open(by));
            assert_eq!(left, is_valid, "whoever left has nothing");
        }
    }

    #[test]
    fn an_offer_for_once_goes_by_who_does_it_this_time() {
        let once = |assignment_id| TaskOffer {
            scope: OnlyThisTime,
            assignment_id,
            ..task_offer(1)
        };
        let [first, second] = [4, 5].map(|id| Some(AssignmentId::from_bytes([id; 16])));
        // The one of the responsibility, unless somebody helps out.
        assert!(is_current(&linked(), &once(first)));
        assert!(!is_current(&linked(), &once(None)));
        let for_good = TaskOffer {
            scope: FromNowOn,
            ..once(first)
        };
        assert!(!is_current(&linked(), &for_good));
        let substituted = |number| {
            change(&linked(), |entry| {
                entry.task.substitute = Some(Substitute {
                    number,
                    assignee: Some(ME),
                    assignment_id: second,
                });
            })
        };
        assert!(is_current(&substituted(1), &once(second)));
        assert!(!is_current(&substituted(1), &once(first)));
        assert!(is_current(&substituted(2), &once(first)), "that is over");
        // For good, nothing of that matters.
        let alone = change(&owned(Some(ME)), |entry| {
            entry.task.substitute = substituted(1).entry.task.substitute;
        });
        assert!(is_current(&alone, &task_offer(1)));
    }

    #[test]
    fn the_one_that_waits_comes_first() {
        let other = TaskOffer {
            to: KIM,
            ..task_offer(2)
        };
        let find = |offers| {
            let mine = with(&owned(Some(ME)), offers);
            TaskOfferRules::find_current(&mine, &membership(ME)).cloned()
        };
        let first = task_offer(1);
        assert_eq!(
            find(vec![first.clone(), other.clone()]),
            Some(first.clone())
        );
        let declined = refused(first);
        assert_eq!(find(vec![declined.clone(), other.clone()]), Some(other));
        assert_eq!(find(vec![declined.clone()]), Some(declined));
        assert_eq!(find(vec![]), None);
    }

    #[test]
    fn everybody_answers_and_withdraws_only_their_own() {
        let id = task_offer(1).offer_id;
        let find = |occurrence: &TaskOccurrence, id, me| {
            let membership = membership(me);
            (
                TaskOfferRules::find_asked(occurrence, id, &membership).is_some(),
                TaskOfferRules::find_own(occurrence, id, &membership).is_some(),
            )
        };
        let offered = with(&owned(Some(ME)), vec![task_offer(1)]);
        assert_eq!(find(&offered, id, ME), (false, true));
        assert_eq!(find(&offered, id, PARTNER), (true, false));
        assert_eq!(find(&offered, id, KIM), (false, false));
        let another = task_offer(2).offer_id;
        assert_eq!(find(&offered, another, ME), (false, false));
        assert_eq!(find(&offered, another, PARTNER), (false, false));
        let declined = with(&owned(Some(ME)), vec![refused(task_offer(1))]);
        assert_eq!(find(&declined, id, ME), (false, true), "to put it away");
        assert_eq!(find(&declined, id, PARTNER), (false, false));
        // My partner asks for it: then I answer.
        let asked = TaskOffer {
            proposed_by: PARTNER,
            ..task_offer(1)
        };
        let asked = with(&owned(Some(ME)), vec![asked]);
        assert_eq!(find(&asked, id, ME), (true, false));
        assert_eq!(find(&asked, id, PARTNER), (false, true));
    }

    /// The same numbers for the same seed.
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
        drawn: u32,
        accepted: usize,
    }

    impl Household {
        fn found(seed: u64) -> Self {
            let mut entry = task_entry(1, Visibility::Shared);
            entry.task.assignee = Some(ME);
            entry.task.assignment_id = Some(AssignmentId::from_bytes([0xff; 16]));
            let area = founding_documents().remove(0);
            let mut area = TaskDocumentMapper::write(area, &entry.task);
            let mut fork = |member_id| {
                let document = area.document.fork();
                let area_id = area.area_id;
                (member_id, AreaDocument { area_id, document })
            };
            Self {
                devices: [ME, PARTNER, KIM].map(&mut fork).into(),
                dice: Dice(seed.wrapping_add(77)),
                drawn: 100,
                accepted: 0,
            }
        }

        fn draw(&mut self) -> [u8; 16] {
            self.drawn += 1;
            let mut bytes = [0; 16];
            bytes[..4].copy_from_slice(&self.drawn.to_be_bytes());
            bytes
        }

        fn read(area: &AreaDocument) -> TaskOccurrence {
            let entry = TaskDocumentMapper::list(area, Visibility::Shared).remove(0);
            TaskOccurrences::find(entry, &local(date(2026, 12, 25), 12, 0))
        }

        fn find_asked_device(&self) -> Option<usize> {
            let mut devices = self.devices.iter();
            devices.position(|(me, area)| {
                let now = Self::read(area);
                let current = TaskOfferRules::find_current(&now, &membership(*me));
                let current = current.filter(|offer| offer.declined.is_none());
                current.and_then(TaskOfferRules::find_asked_member) == Some(*me)
            })
        }

        /// Somebody taps something, whatever is possible on their device.
        fn act(&mut self) {
            let device = match self.find_asked_device() {
                Some(device) if self.dice.roll(3) > 0 => device,
                _ => self.dice.roll(3),
            };
            let (me, area) = self.devices[device].clone();
            let now = Self::read(&area);
            let membership = membership(me);
            let id = self.draw();
            let current = TaskOfferRules::find_current(&now, &membership).cloned();
            let own = current.as_ref().filter(|offer| offer.proposed_by == me);
            let asked = current.as_ref().filter(|offer| {
                TaskOfferRules::find_asked(&now, offer.offer_id, &membership).is_some()
            });
            let task = now.entry.task.clone();
            let after = match (self.dice.roll(3), own, asked) {
                (0, Some(_), _) => TaskUpdate::withdraw(task),
                (0, _, Some(offer)) => {
                    let refusal = refused(offer.clone()).declined.unwrap();
                    TaskUpdate::decline(task, offer.offer_id, &refusal)
                }
                (_, _, Some(offer)) => {
                    self.accepted += 1;
                    let accepted = TaskAssignment {
                        number: offer.number,
                        ..assignment(Some(offer.to), offer.scope)
                    };
                    TaskUpdate::assign(now.entry.clone(), &accepted, AssignmentId::from_bytes(id))
                }
                _ => self.propose(&now, &membership, id),
            };
            // Whoever is new has agreed: I am it, or I accept what they asked.
            let after_all = change(&now, |entry| entry.task = after.clone());
            let consenting = [Some(me), current.map(|offer| offer.proposed_by)];
            for (before, after) in [
                (now.assignee, after_all.assignee),
                (now.entry.task.assignee, after.assignee),
            ] {
                let has_say = after.is_none() || consenting.contains(&after);
                assert!(before == after || has_say, "{before:?} to {after:?}");
            }
            let loses = now.entry.task.assignee;
            let is_kept = loses == after.assignee || loses.is_none();
            assert!(is_kept || consenting.contains(&loses));
            self.devices[device].1 = TaskDocumentMapper::write(area, &after);
        }

        fn propose(
            &mut self,
            now: &TaskOccurrence,
            membership: &Membership,
            id: [u8; 16],
        ) -> crate::task::Task {
            let scope = [OnlyThisTime, FromNowOn][self.dice.roll(2)];
            let to = [None, Some(ME), Some(PARTNER), Some(KIM)][self.dice.roll(4)];
            let assignment = assignment(to, scope);
            let task = now.entry.task.clone();
            match TaskOfferRules::decide(now, &assignment, membership) {
                Some(HandOverStep::AtOnce) => {
                    let drawn = AssignmentId::from_bytes(id);
                    TaskUpdate::assign(now.entry.clone(), &assignment, drawn)
                }
                Some(HandOverStep::NeedsAnswer { from, to }) => {
                    let offer = TaskOffer {
                        offer_id: OfferId::from_bytes(id),
                        assignment_id: TaskAssignees::find_assignment_id(now, scope),
                        scope,
                        from,
                        to,
                        proposed_by: membership.me,
                        ..task_offer(1)
                    };
                    let asked = TaskUpdate::offer(task, offer);
                    let shown = change(now, |entry| entry.task = asked.clone());
                    assert!(TaskOfferRules::find_current(&shown, membership).is_some());
                    asked
                }
                None => task,
            }
        }

        fn sync(&mut self, one: usize, two: usize) {
            let [mine, other] = [one, two].map(|at| self.devices[at].1.clone());
            let merge = |mine, other| AreaMerge::run(mine, other).unwrap().document;
            self.devices[one].1 = merge(mine.clone(), other.clone());
            self.devices[two].1 = merge(other, mine);
        }
    }

    #[test]
    fn nobody_ever_gets_or_loses_a_task_for_good_without_a_say() {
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
            }
            for (one, two) in [(0, 1), (1, 2), (0, 2)] {
                household.sync(one, two);
            }
            let devices = household.devices.iter();
            let list: Vec<_> = devices.map(|(_, area)| Household::read(area)).collect();
            assert!(list.iter().all(|one| *one == list[0]), "seed {seed}");
            accepted += household.accepted;
        }
        assert!(accepted > 5, "too few for a test: {accepted}");
    }

    /// Whoever said yes has it, whatever I did elsewhere at that time.
    #[test]
    fn a_yes_counts_although_the_offer_is_gone_elsewhere() {
        let drawn = |id| AssignmentId::from_bytes([id; 16]);
        let mine = |id, to| TaskOffer {
            to,
            assignment_id: Some(drawn(0xff)),
            ..task_offer(id)
        };
        let change = |area: &mut AreaDocument, change: &dyn Fn(TaskEntry) -> Task| {
            let task = change(Household::read(area).entry);
            *area = TaskDocumentMapper::write(area.clone(), &task);
        };
        let accept =
            |entry| TaskUpdate::assign(entry, &assignment(Some(PARTNER), FromNowOn), drawn(1));
        let after = |meanwhile: &dyn Fn(TaskEntry) -> Task| {
            let mut household = Household::found(1);
            let ask = |entry: TaskEntry| TaskUpdate::offer(entry.task, mine(1, PARTNER));
            change(&mut household.devices[0].1, &ask);
            household.sync(0, 1);
            change(&mut household.devices[1].1, &accept);
            change(&mut household.devices[0].1, meanwhile);
            household.sync(0, 1);
            let [one, two] = [0, 1].map(|device| Household::read(&household.devices[device].1));
            assert_eq!(one, two);
            for me in [ME, PARTNER, KIM] {
                assert_eq!(TaskOfferRules::find_current(&one, &membership(me)), None);
            }
            one
        };
        let withdraw = |entry: TaskEntry| TaskUpdate::withdraw(entry.task);
        assert_eq!(after(&withdraw).assignee, Some(PARTNER));
        let ask_kim = |entry: TaskEntry| TaskUpdate::offer(entry.task, mine(2, KIM));
        assert_eq!(after(&ask_kim).assignee, Some(PARTNER));
        let trash = |entry: TaskEntry| Task {
            trashed_at: Some(Timestamp { unix_millis: 9 }),
            ..entry.task
        };
        let trashed = after(&trash);
        assert!(trashed.entry.task.trashed_at.is_some());
        assert_eq!(trashed.assignee, Some(PARTNER));
        // Two decisions at the same time: one of them, the same everywhere.
        let leave = |entry| TaskUpdate::assign(entry, &assignment(None, FromNowOn), drawn(2));
        assert!([None, Some(PARTNER)].contains(&after(&leave).assignee));
    }

    #[test]
    fn an_offer_does_not_come_back_with_the_task() {
        // I offer it to Kim while my partner gets it and gives it back.
        let mut household = Household::found(1);
        let drawn = |id| AssignmentId::from_bytes([id; 16]);
        let give = |area: &AreaDocument, to, id| {
            let entry = Household::read(area).entry;
            let task = TaskUpdate::assign(entry, &assignment(Some(to), FromNowOn), drawn(id));
            TaskDocumentMapper::write(area.clone(), &task)
        };
        let mine = household.devices[0].1.clone();
        let offer = TaskOffer {
            to: KIM,
            assignment_id: Some(drawn(0xff)),
            ..task_offer(1)
        };
        let task = TaskUpdate::offer(Household::read(&mine).entry.task, offer);
        household.devices[0].1 = TaskDocumentMapper::write(mine, &task);
        let theirs = give(&household.devices[1].1.clone(), PARTNER, 1);
        household.devices[1].1 = give(&theirs, ME, 2);
        household.sync(0, 1);
        let now = Household::read(&household.devices[0].1);
        assert_eq!(now.assignee, Some(ME));
        assert_eq!(now.entry.task.offers.len(), 1, "it is still written there");
        assert_eq!(TaskOfferRules::find_current(&now, &membership(ME)), None);
    }
}
