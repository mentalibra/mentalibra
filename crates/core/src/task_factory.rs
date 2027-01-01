//! Creating a task.

use crate::{
    hand_over::HandOverStep,
    household::{OfferId, TaskId},
    local_time::LocalTime,
    membership::Membership,
    task::{Task, TaskDue},
    task_draft::{AssignmentScope, TaskDraft, TaskEntry, TaskProblem},
    task_offer::TaskOffer,
    task_offer_rules::TaskOfferRules,
    visibility::Visibility,
};

/// Occurrences are counted from 1.
const FIRST: u32 = 1;

/// Creates a task from a checked draft.
#[derive(Debug)]
pub struct TaskFactory;

impl TaskFactory {
    /// A private task always belongs to whoever creates it, and to no
    /// responsibility. A shared one for somebody else stays open and is
    /// offered to them.
    pub fn create(
        draft: TaskDraft,
        due: Option<TaskDue>,
        membership: &Membership,
        task_id: TaskId,
        offer_id: OfferId,
        local_time: &LocalTime,
    ) -> Result<TaskEntry, TaskProblem> {
        let me = membership.me;
        let (responsibility_id, wanted) = match draft.visibility {
            Visibility::Shared if draft.responsibility_id.is_some() => {
                (draft.responsibility_id, None)
            }
            Visibility::Shared => (None, draft.assignee),
            Visibility::Private => (None, Some(me)),
        };
        let scope = AssignmentScope::FromNowOn;
        let (assignee, offer) = match TaskOfferRules::decide_owner(None, wanted, scope, membership)
        {
            Some(HandOverStep::AtOnce) => (wanted, None),
            Some(HandOverStep::NeedsAnswer { from, to }) => {
                let offer = TaskOffer {
                    offer_id,
                    assignment_id: None,
                    number: FIRST,
                    scope,
                    from,
                    to,
                    proposed_by: me,
                    note: String::new(),
                    is_urgent: false,
                    offered_at: local_time.now,
                    declined: None,
                };
                (None, Some(offer))
            }
            None if wanted.is_none() => (None, None),
            None => return Err(TaskProblem::CannotAsk),
        };
        Ok(TaskEntry {
            task: Task {
                gift_for: None,
                task_id,
                title: draft.title,
                assignee,
                offers: offer.into_iter().collect(),
                notes: draft.notes,
                person_ids: draft.person_ids.into_iter().collect(),
                due,
                last_date: None,
                completions: Vec::new(),
                question: draft.question,
                next_steps: draft.next_steps,
                origin: None,
                created_at: local_time.now,
                trashed_at: None,
                substitute: None,
                open_number: None,
                responsibility_id,
                assignment_id: None,
            },
            visibility: draft.visibility,
            has_unreadable_due: false,
            has_unreadable_question: false,
            responsibility: None,
            is_ended: false,
        })
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use jiff::civil::date;

    use super::*;
    use crate::{
        household::{MemberId, ResponsibilityId, Timestamp},
        task::test_data::once,
    };

    const ALEX: MemberId = MemberId::from_bytes([1; 16]);
    const ROBIN: MemberId = MemberId::from_bytes([2; 16]);
    const MIA: MemberId = MemberId::from_bytes([3; 16]);
    const TASK: TaskId = TaskId::from_bytes([9; 16]);

    fn draft(visibility: Visibility, assignee: Option<MemberId>) -> TaskDraft {
        TaskDraft {
            question: None,
            next_steps: Vec::new(),
            notes: "Size 31".into(),
            title: "Buy shoes".into(),
            visibility,
            responsibility_id: None,
            assignee,
            person_ids: vec![MIA, ROBIN, MIA],
            due: None,
        }
    }

    fn due() -> Option<TaskDue> {
        Some(once(date(2026, 12, 31)))
    }

    const OFFER: OfferId = OfferId::from_bytes([8; 16]);

    fn try_create(draft: TaskDraft) -> Result<TaskEntry, TaskProblem> {
        let local_time = LocalTime {
            now: Timestamp { unix_millis: 5 },
            today: date(2026, 12, 25),
            time_zone: "Europe/Berlin".into(),
        };
        // Mia is no member.
        let membership = Membership {
            me: ALEX,
            member_ids: BTreeSet::from([ALEX, ROBIN]),
            reachable_ids: BTreeSet::from([ALEX, ROBIN]),
        };
        TaskFactory::create(draft, due(), &membership, TASK, OFFER, &local_time)
    }

    fn create(draft: TaskDraft) -> TaskEntry {
        try_create(draft).unwrap()
    }

    #[test]
    fn a_shared_task_is_kept_as_typed() {
        for assignee in [Some(ALEX), None] {
            assert_eq!(
                create(draft(Visibility::Shared, assignee)),
                TaskEntry {
                    has_unreadable_question: false,
                    is_ended: false,
                    task: Task {
                        gift_for: None,
                        question: None,
                        last_date: None,
                        next_steps: Vec::new(),
                        origin: None,
                        notes: "Size 31".into(),
                        offers: Vec::new(),
                        task_id: TASK,
                        title: "Buy shoes".into(),
                        assignee,
                        person_ids: BTreeSet::from([ROBIN, MIA]),
                        due: due(),
                        completions: Vec::new(),
                        created_at: Timestamp { unix_millis: 5 },
                        trashed_at: None,
                        substitute: None,
                        open_number: None,
                        responsibility_id: None,
                        assignment_id: None,
                    },
                    visibility: Visibility::Shared,
                    has_unreadable_due: false,
                    responsibility: None,
                }
            );
        }
    }

    #[test]
    fn somebody_else_is_asked_first() {
        let task = create(draft(Visibility::Shared, Some(ROBIN))).task;
        assert_eq!(task.assignee, None);
        let offer = TaskOffer {
            offer_id: OFFER,
            assignment_id: None,
            number: 1,
            scope: AssignmentScope::FromNowOn,
            from: None,
            to: ROBIN,
            proposed_by: ALEX,
            note: String::new(),
            is_urgent: false,
            offered_at: Timestamp { unix_millis: 5 },
            declined: None,
        };
        assert_eq!(task.offers, [offer]);
        let refused = try_create(draft(Visibility::Shared, Some(MIA)));
        assert_eq!(refused, Err(TaskProblem::CannotAsk));
    }

    #[test]
    fn a_task_of_a_responsibility_is_assigned_with_it() {
        let shoes = Some(ResponsibilityId::from_bytes([4; 16]));
        for visibility in [Visibility::Shared, Visibility::Private] {
            let task = create(TaskDraft {
                responsibility_id: shoes,
                ..draft(visibility, Some(ROBIN))
            })
            .task;
            let expected = match visibility {
                Visibility::Shared => (shoes, None),
                Visibility::Private => (None, Some(ALEX)),
            };
            assert_eq!((task.responsibility_id, task.assignee), expected);
            assert_eq!(task.offers, []);
        }
    }

    #[test]
    fn a_private_task_belongs_to_whoever_creates_it() {
        for assignee in [Some(ROBIN), None] {
            let entry = create(draft(Visibility::Private, assignee));
            assert_eq!(entry.task.assignee, Some(ALEX));
            assert_eq!(entry.visibility, Visibility::Private);
        }
    }
}
