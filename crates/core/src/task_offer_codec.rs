//! The stored form of an offer for a single task.

use serde::{Deserialize, Serialize};

use crate::{
    event_time_codec::{from_json, to_json},
    household::{AssignmentId, MemberId, OfferId},
    responsibility_codec::ResponsibilityCodec,
    task_draft::AssignmentScope,
    task_offer::TaskOffer,
};

/// Far more than an offer needs. Another device can write anything.
const MOST_BYTES: usize = 100_000;

/// Writes an offer as one JSON text, without its refusal, for the same reason
/// as in `ResponsibilityCodec`.
#[derive(Debug)]
pub(crate) struct TaskOfferCodec;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct StoredTaskOffer {
    id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    assignment_id: Option<String>,
    number: u32,
    is_for_good: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    from: Option<String>,
    to: String,
    by: String,
    note: String,
    is_urgent: bool,
    at: i64,
}

impl TaskOfferCodec {
    pub fn encode(offer: &TaskOffer) -> String {
        to_json(&StoredTaskOffer {
            id: offer.offer_id.to_string(),
            assignment_id: offer.assignment_id.map(|id| id.to_string()),
            number: offer.number,
            is_for_good: offer.scope == AssignmentScope::FromNowOn,
            from: offer.from.map(|from| from.to_string()),
            to: offer.to.to_string(),
            by: offer.proposed_by.to_string(),
            note: offer.note.clone(),
            is_urgent: offer.is_urgent,
            at: offer.offered_at.unix_millis,
        })
    }

    /// `None` if a part of it is broken: then nobody can tell what was asked.
    pub fn decode(text: &str) -> Option<TaskOffer> {
        if text.len() > MOST_BYTES {
            return None;
        }
        let stored: StoredTaskOffer = from_json(text)?;
        let assignment_id = stored.assignment_id.map(|id| AssignmentId::parse(&id));
        let from = stored.from.map(|from| MemberId::parse(&from));
        if assignment_id == Some(None) || from == Some(None) {
            return None;
        }
        Some(TaskOffer {
            offer_id: OfferId::parse(&stored.id)?,
            assignment_id: assignment_id.flatten(),
            number: stored.number,
            scope: match stored.is_for_good {
                true => AssignmentScope::FromNowOn,
                false => AssignmentScope::OnlyThisTime,
            },
            from: from.flatten(),
            to: MemberId::parse(&stored.to)?,
            proposed_by: MemberId::parse(&stored.by)?,
            note: stored.note,
            is_urgent: stored.is_urgent,
            offered_at: ResponsibilityCodec::decode_time(stored.at)?,
            declined: None,
        })
    }

    /// The same offer with another member in place of the former one.
    pub fn replace_member(text: &str, former: MemberId, new: MemberId) -> Option<String> {
        let mut offer = Self::decode(text)?;
        let named = [&mut offer.to, &mut offer.proposed_by];
        for member_id in named.into_iter().chain(offer.from.as_mut()) {
            if *member_id == former {
                *member_id = new;
            }
        }
        Some(Self::encode(&offer))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        reminder::test_data::{ME, PARTNER},
        task_offer::test_data::task_offer,
    };

    #[test]
    fn an_offer_comes_back_as_it_was() {
        let offer = task_offer(1);
        let other = TaskOffer {
            assignment_id: Some(AssignmentId::from_bytes([7; 16])),
            number: 3,
            scope: AssignmentScope::OnlyThisTime,
            from: None,
            is_urgent: true,
            ..offer.clone()
        };
        for offer in [offer, other] {
            let text = TaskOfferCodec::encode(&offer);
            assert_eq!(TaskOfferCodec::decode(&text), Some(offer));
        }
    }

    #[test]
    fn a_broken_offer_is_none() {
        let offer = TaskOffer {
            assignment_id: Some(AssignmentId::from_bytes([7; 16])),
            ..task_offer(1)
        };
        let text = TaskOfferCodec::encode(&offer);
        assert!(TaskOfferCodec::decode(&text).is_some());
        let id = AssignmentId::from_bytes([7; 16]).to_string();
        for (part, broken) in [
            (id.as_str(), "x"),
            (ME.to_string().as_str(), "x"),
            (PARTNER.to_string().as_str(), "x"),
            ("\"number\":1", "\"number\":-1"),
            ("\"at\":20", "\"at\":9223372036854775807"),
            ("\"at\":20", "\"at\":20,\"new\":1"),
        ] {
            assert!(text.contains(part), "{part}");
            let broken = text.replace(part, broken);
            assert_eq!(TaskOfferCodec::decode(&broken), None, "{broken}");
        }
        let with_note = |chars| {
            let note = "a".repeat(chars);
            TaskOfferCodec::encode(&TaskOffer {
                note,
                ..task_offer(1)
            })
        };
        let rest = with_note(0).len();
        assert!(TaskOfferCodec::decode(&with_note(MOST_BYTES - rest)).is_some());
        assert!(TaskOfferCodec::decode(&with_note(MOST_BYTES - rest + 1)).is_none());
    }

    #[test]
    fn a_member_is_replaced_wherever_the_offer_names_them() {
        let new = MemberId::from_bytes([9; 16]);
        let text = TaskOfferCodec::encode(&task_offer(1));
        let replace = |former| {
            let text = TaskOfferCodec::replace_member(&text, former, new).unwrap();
            let offer = TaskOfferCodec::decode(&text).unwrap();
            (offer.from, offer.to, offer.proposed_by)
        };
        assert_eq!(replace(ME), (Some(new), PARTNER, new));
        assert_eq!(replace(PARTNER), (Some(ME), new, ME));
    }
}
