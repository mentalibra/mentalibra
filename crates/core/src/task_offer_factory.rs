//! Asking somebody to take over a task.

use crate::{
    hand_over::HandOverStep,
    household::{MemberId, OfferId, Timestamp},
    task_assignees::TaskAssignees,
    task_draft::TaskAssignment,
    task_occurrence::TaskOccurrence,
    task_offer::TaskOffer,
};

/// Creates every offer for an existing task, whoever or whatever wants it:
/// nothing about it may tell.
#[derive(Debug)]
pub struct TaskOfferFactory;

impl TaskOfferFactory {
    /// `None` if nobody has to answer. `step` is what `TaskOfferRules` decided
    /// for this assignment, `me` the one who asks.
    pub fn create(
        occurrence: &TaskOccurrence,
        assignment: &TaskAssignment,
        step: HandOverStep,
        me: MemberId,
        offer_id: OfferId,
        now: Timestamp,
    ) -> Option<TaskOffer> {
        let HandOverStep::NeedsAnswer { from, to } = step else {
            return None;
        };
        let scope = assignment.scope;
        Some(TaskOffer {
            offer_id,
            assignment_id: TaskAssignees::find_assignment_id(occurrence, scope),
            number: assignment.number,
            scope,
            from,
            to,
            proposed_by: me,
            note: assignment.note.clone(),
            is_urgent: assignment.is_urgent,
            offered_at: now,
            declined: None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        reminder::test_data::{ME, PARTNER, TODAY, task},
        responsibility::test_data::shoes,
        task_draft::AssignmentScope,
    };

    #[test]
    fn an_offer_says_what_was_chosen_and_for_which_assignment() {
        let mut occurrence = task("Boots", TODAY, None);
        occurrence.number = 2;
        occurrence.entry.task.responsibility_id = Some(shoes().responsibility_id);
        occurrence.entry.responsibility = Some(shoes());
        let assignment = TaskAssignment {
            number: 2,
            assignee: Some(PARTNER),
            scope: AssignmentScope::OnlyThisTime,
            note: "Please".into(),
            is_urgent: true,
        };
        let (offer_id, now) = (OfferId::from_bytes([7; 16]), Timestamp { unix_millis: 5 });
        let create =
            |step| TaskOfferFactory::create(&occurrence, &assignment, step, ME, offer_id, now);
        let step = HandOverStep::NeedsAnswer {
            from: Some(ME),
            to: PARTNER,
        };
        let expected = TaskOffer {
            offer_id,
            assignment_id: Some(shoes().owners.assignment_id),
            number: 2,
            scope: AssignmentScope::OnlyThisTime,
            from: Some(ME),
            to: PARTNER,
            proposed_by: ME,
            note: "Please".into(),
            is_urgent: true,
            offered_at: now,
            declined: None,
        };
        assert_eq!(create(step), Some(expected));
        assert_eq!(create(HandOverStep::AtOnce), None);
    }
}
