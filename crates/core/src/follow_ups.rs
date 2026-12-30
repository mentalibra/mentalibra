//! What to ask about once more.

use jiff::{
    ToSpan,
    civil::{Date, Time},
};

use crate::{
    follow_up::{FollowUp, FollowUpKind, PrivateFollowUps},
    household::MemberId,
    local_time::LocalTime,
    membership::Membership,
    planned_reminders::to_timestamp,
    responsibility::{PartOwner, Refusal},
    task_occurrence::TaskOccurrence,
    task_offer_rules::TaskOfferRules,
    task_rules::TaskRules,
    time_zone_conversion::TimeZoneConversion,
};

/// When it is up without a time of its own.
pub(crate) const USUAL_TIME: Time = Time::constant(17, 0, 0, 0);

/// Works out how long my tasks have been waiting, only from what is known
/// anyway: nothing is written, so nobody else learns that I hesitated.
#[derive(Debug)]
pub struct FollowUps;

impl FollowUps {
    /// For each occurrence the last step that is up by now and the one after
    /// that. Whoever was away for long is asked once, not once for each step.
    ///
    /// Only for what belongs to a responsibility of mine. While somebody
    /// thinks about an offer, nothing else is asked.
    pub fn list(
        occurrences: &[TaskOccurrence],
        membership: &Membership,
        private: &PrivateFollowUps,
        local_time: &LocalTime,
    ) -> Vec<FollowUp> {
        let steps = occurrences.iter().filter_map(|occurrence| {
            let steps = list_steps(occurrence, membership, private, local_time)?;
            let is_up = |step: &FollowUp| step.at <= local_time.now;
            let next = steps.iter().find(|step| !is_up(step)).cloned();
            let current = steps.into_iter().rfind(is_up);
            Some([current, next])
        });
        steps.flatten().flatten().collect()
    }
}

fn list_steps(
    occurrence: &TaskOccurrence,
    membership: &Membership,
    private: &PrivateFollowUps,
    local_time: &LocalTime,
) -> Option<Vec<FollowUp>> {
    let task = &occurrence.entry.task;
    let due = occurrence.due?;
    let days = occurrence.entry.responsibility.as_ref()?.follow_up_days;
    let offer = TaskOfferRules::find_current(occurrence, membership);
    let refusal = offer.map(|offer| offer.declined.as_ref());
    if !TaskRules::can_postpone(occurrence, occurrence.number, membership.me)
        || refusal == Some(None)
    {
        return None;
    }
    let refused_on = refusal
        .flatten()
        .and_then(|refusal| find_day(refusal, local_time));
    let mut pauses = private.pauses.iter();
    let pause = pauses
        .find(|pause| pause.task_id == task.task_id && pause.number == occurrence.number)
        .map(|pause| pause.until);
    let since = [refused_on, pause].into_iter().flatten();
    let since = since.fold(due.date, Date::max);
    let relief = find_relief(occurrence, membership, private);
    let kinds = [
        Some(FollowUpKind::RemindAgain),
        Some(FollowUpKind::OfferRelief),
        relief.map(FollowUpKind::AskRelief),
    ];
    let steps = (1..).zip(kinds).filter_map(|(step, kind)| {
        let day = since.checked_add((step * i64::from(days)).days()).ok()?;
        Some(FollowUp {
            task_id: task.task_id,
            number: occurrence.number,
            title: task.title.clone(),
            kind: kind?,
            at: to_timestamp(day, due.time.unwrap_or(USUAL_TIME), &local_time.time_zone)?,
        })
    });
    Some(steps.collect())
}

/// The clock of the other device may be ahead, but by no more than a day. A
/// later time does not count: it would be new every day and silence this
/// device for years.
fn find_day(refusal: &Refusal, local_time: &LocalTime) -> Option<Date> {
    let at = TimeZoneConversion::to_datetime(refusal.at, &local_time.time_zone);
    let day = at.ok()?.date();
    let tomorrow = local_time.today.tomorrow().ok()?;
    (day <= tomorrow).then_some(day)
}

/// Whom I agreed on. Whoever stands in for me has agreed on nothing.
fn find_relief(
    occurrence: &TaskOccurrence,
    membership: &Membership,
    private: &PrivateFollowUps,
) -> Option<MemberId> {
    let responsibility = occurrence.entry.responsibility.as_ref()?;
    let owners = responsibility.owners;
    let is_mine = owners.doing == PartOwner::Member(membership.me) && !occurrence.is_substituted;
    let mut agreements = private.agreements.iter().filter(|_| is_mine);
    let agreement = agreements.find(|agreement| {
        agreement.responsibility_id == responsibility.responsibility_id
            && agreement.doing_id == owners.doing_id
    })?;
    let is_other = |id: &MemberId| *id != membership.me && membership.member_ids.contains(id);
    agreement.relief_member_id.filter(is_other)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use jiff::civil::date;

    use super::*;
    use crate::{
        follow_up::{ReliefAgreement, TaskPause},
        household::{DoingId, Timestamp},
        reminder::test_data::{ME, PARTNER, clock, local, moment, task},
        responsibility::test_data::{owners, shoes},
        task::Substitute,
        task_draft::AssignmentScope,
        task_offer::{TaskOffer, test_data::task_offer},
    };

    use FollowUpKind::{AskRelief, OfferRelief, RemindAgain};

    const DUE: Date = date(2027, 1, 5);
    const LONG_AFTER: Date = date(2027, 12, 31);

    fn membership() -> Membership {
        let members = BTreeSet::from([ME, PARTNER]);
        Membership {
            me: ME,
            member_ids: members.clone(),
            reachable_ids: members,
        }
    }

    /// My task, which belongs to the shoes and waits for three days each time.
    fn boots() -> TaskOccurrence {
        let mut occurrence = task("Buy boots", DUE, None);
        occurrence.entry.task.responsibility_id = Some(shoes().responsibility_id);
        occurrence.entry.responsibility = Some(shoes());
        occurrence
    }

    fn agreed() -> PrivateFollowUps {
        PrivateFollowUps {
            pauses: Vec::new(),
            agreements: vec![ReliefAgreement {
                responsibility_id: shoes().responsibility_id,
                doing_id: shoes().owners.doing_id,
                relief_member_id: Some(PARTNER),
            }],
        }
    }

    fn list(
        occurrence: &TaskOccurrence,
        private: &PrivateFollowUps,
        now: &LocalTime,
    ) -> Vec<(FollowUpKind, Timestamp)> {
        let occurrences = [occurrence.clone()];
        let steps = FollowUps::list(&occurrences, &membership(), private, now).into_iter();
        steps.map(|step| (step.kind, step.at)).collect()
    }

    fn kinds(occurrence: &TaskOccurrence, private: &PrivateFollowUps) -> Vec<FollowUpKind> {
        let steps = list(occurrence, private, &local(LONG_AFTER, 12, 0)).into_iter();
        steps.map(|(kind, _)| kind).collect()
    }

    fn january(day: i8) -> Timestamp {
        moment(date(2027, 1, day), 17, 0)
    }

    #[test]
    fn day_by_day_one_step_follows_the_other_and_then_it_is_quiet() {
        let mut said = Vec::new();
        for (days, day) in DUE.series(1.day()).take(365).enumerate() {
            let now = local(day, 17, 0);
            let steps = list(&boots(), &agreed(), &now).into_iter();
            let up: Vec<_> = steps.filter(|(_, at)| *at <= now.now).collect();
            assert!(up.len() <= 1, "only the last one counts");
            for (kind, at) in up {
                if at == now.now {
                    said.push((days, kind));
                }
            }
        }
        let expected = [(3, RemindAgain), (6, OfferRelief), (9, AskRelief(PARTNER))];
        assert_eq!(said, expected);
        assert_eq!(kinds(&boots(), &agreed()), [AskRelief(PARTNER)]);
        assert_eq!(kinds(&boots(), &PrivateFollowUps::default()), [OfferRelief]);
    }

    #[test]
    fn the_next_step_is_known_before_it_is_up() {
        let at = |day, hour| list(&boots(), &agreed(), &local(date(2027, 1, day), hour, 0));
        assert_eq!(at(1, 12), [(RemindAgain, january(8))]);
        assert_eq!(at(8, 16), [(RemindAgain, january(8))]);
        let both = [(RemindAgain, january(8)), (OfferRelief, january(11))];
        assert_eq!(at(8, 17), both);
        assert_eq!(at(20, 17), [(AskRelief(PARTNER), january(14))]);
    }

    #[test]
    fn it_comes_at_the_time_of_the_task_and_as_often_as_was_chosen() {
        let mut occurrence = boots();
        occurrence.due.as_mut().unwrap().time = Some(clock(9, 30));
        occurrence
            .entry
            .responsibility
            .as_mut()
            .unwrap()
            .follow_up_days = 1;
        let steps = FollowUps::list(
            &[occurrence],
            &membership(),
            &agreed(),
            &local(date(2027, 1, 7), 9, 30),
        );
        let step = |kind, day| FollowUp {
            task_id: boots().entry.task.task_id,
            number: 1,
            title: "Buy boots".into(),
            kind,
            at: moment(date(2027, 1, day), 9, 30),
        };
        assert_eq!(steps, [step(OfferRelief, 7), step(AskRelief(PARTNER), 8)]);
    }

    #[test]
    fn only_my_own_open_tasks_of_a_responsibility_are_asked_about() {
        type Change = fn(&mut TaskOccurrence);
        let changes: [Change; 4] = [
            |it| it.assignee = Some(PARTNER),
            |it| it.entry.responsibility = None,
            |it| it.due = None,
            |it| it.is_done = true,
        ];
        for change in changes {
            let mut occurrence = boots();
            change(&mut occurrence);
            assert_eq!(kinds(&occurrence, &agreed()), []);
        }
    }

    #[test]
    fn a_pause_begins_anew_for_this_occurrence_only() {
        let pause = |number, day| PrivateFollowUps {
            pauses: vec![TaskPause {
                task_id: boots().entry.task.task_id,
                number,
                until: date(2027, 1, day),
            }],
            ..agreed()
        };
        let first = |private: &PrivateFollowUps| list(&boots(), private, &local(DUE, 12, 0))[0];
        assert_eq!(first(&pause(1, 10)), (RemindAgain, january(13)));
        assert_eq!(first(&pause(2, 10)), (RemindAgain, january(8)));
        // From before the date was moved.
        assert_eq!(first(&pause(1, 2)), (RemindAgain, january(8)));
        let mut other = pause(1, 10);
        other.pauses[0].task_id = task("Other", DUE, None).entry.task.task_id;
        assert_eq!(first(&other), (RemindAgain, january(8)));
    }

    /// I asked my partner to help out this time.
    fn asked(declined: Option<Timestamp>) -> TaskOccurrence {
        let mut occurrence = boots();
        occurrence.entry.task.offers = vec![TaskOffer {
            assignment_id: Some(shoes().owners.assignment_id),
            scope: AssignmentScope::OnlyThisTime,
            declined: declined.map(|at| Refusal {
                at,
                note: String::new(),
            }),
            ..task_offer(1)
        }];
        occurrence
    }

    #[test]
    fn it_rests_while_an_offer_is_open_and_begins_anew_after_a_refusal() {
        assert_eq!(kinds(&asked(None), &agreed()), []);
        let after = |declined, day| {
            let now = local(date(2027, 1, day), 12, 0);
            list(&asked(Some(declined)), &agreed(), &now)[0]
        };
        let refused = moment(date(2027, 1, 7), 23, 30);
        assert_eq!(after(refused, 8), (RemindAgain, january(10)));
        // The clock of the other device is a little ahead, or by years.
        let ahead = moment(date(2027, 1, 9), 0, 30);
        assert_eq!(after(ahead, 8), (RemindAgain, january(12)));
        let later = moment(date(2027, 1, 10), 0, 30);
        assert_eq!(after(later, 8), (RemindAgain, january(8)));
    }

    #[test]
    fn an_agreement_counts_while_i_do_it_and_only_for_another_member() {
        let with_owners = |change: fn(&mut TaskOccurrence)| {
            let mut occurrence = boots();
            change(&mut occurrence);
            kinds(&occurrence, &agreed())
        };
        let responsibility = |occurrence: &mut TaskOccurrence, new| {
            occurrence.entry.responsibility.as_mut().unwrap().owners = new;
        };
        assert_eq!(with_owners(|_| {}), [AskRelief(PARTNER)]);
        // It went to somebody else and came back.
        let returned = with_owners(|it| {
            let me = PartOwner::Member(ME);
            it.entry.responsibility.as_mut().unwrap().owners = owners(2, me, me);
        });
        assert_eq!(returned, [OfferRelief]);
        // Only who remembers it has changed.
        let mut occurrence = boots();
        let mut remembering = owners(3, PartOwner::Member(PARTNER), PartOwner::Member(ME));
        remembering.doing_id = shoes().owners.doing_id;
        responsibility(&mut occurrence, remembering);
        assert_eq!(kinds(&occurrence, &agreed()), [AskRelief(PARTNER)]);
        // I only stand in for somebody.
        let mut others = owners(1, PartOwner::Nobody, PartOwner::Member(PARTNER));
        others.doing_id = shoes().owners.doing_id;
        responsibility(&mut occurrence, others);
        assert_eq!(kinds(&occurrence, &agreed()), [OfferRelief]);
        let stands_in = with_owners(|it| {
            it.is_substituted = true;
            it.entry.task.substitute = Some(Substitute {
                number: 1,
                assignee: Some(ME),
                assignment_id: None,
            });
        });
        assert_eq!(stands_in, [OfferRelief]);

        for (change, is_asked) in [
            (None, false),
            (Some(ME), false),
            (Some(MemberId::from_bytes([9; 16])), false),
            (Some(PARTNER), true),
        ] {
            let mut private = agreed();
            private.agreements[0].relief_member_id = change;
            let expected = if is_asked {
                AskRelief(PARTNER)
            } else {
                OfferRelief
            };
            assert_eq!(kinds(&boots(), &private), [expected]);
        }
        let mut other = agreed();
        other.agreements[0].doing_id = DoingId::from_bytes([8; 16]);
        assert_eq!(kinds(&boots(), &other), [OfferRelief]);
        let mut other = agreed();
        other.agreements[0].responsibility_id =
            crate::household::ResponsibilityId::from_bytes([8; 16]);
        assert_eq!(kinds(&boots(), &other), [OfferRelief]);
    }
}
