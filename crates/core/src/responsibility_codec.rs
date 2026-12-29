//! The stored form of who owns a responsibility and of an offer.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::{
    event_time_codec::{from_json, to_json},
    household::{AssignmentId, DoingId, MemberId, OfferId, Timestamp},
    responsibility::{OwnerPart, Owners, PartOwner, Refusal, ResponsibilityOffer},
};

/// Far more than an offer needs. Another device can write anything.
const MOST_BYTES: usize = 100_000;

const MENTALIBRA: &str = "mentalibra";

/// Writes both parts as one JSON text, and an offer as another. Each makes
/// sense only as a whole, so that two devices must not mix them.
#[derive(Debug)]
pub(crate) struct ResponsibilityCodec;

#[derive(Serialize, Deserialize)]
struct StoredOwners {
    assignment_id: String,
    doing_id: String,
    /// `null` for nobody, `"mentalibra"` or `{ "member": id }`.
    #[serde(default)]
    remembering: Value,
    #[serde(default)]
    doing: Value,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct StoredOffer {
    id: String,
    assignment_id: String,
    remembering: bool,
    doing: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    from: Option<String>,
    to: String,
    by: String,
    note: String,
    at: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    declined: Option<StoredRefusal>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct StoredRefusal {
    at: i64,
    note: String,
}

impl ResponsibilityCodec {
    pub fn encode_owners(owners: &Owners) -> String {
        to_json(&StoredOwners {
            assignment_id: owners.assignment_id.to_string(),
            doing_id: owners.doing_id.to_string(),
            remembering: encode_owner(owners.remembering),
            doing: encode_owner(owners.doing),
        })
    }

    /// An owner this app does not know is nobody: then everybody sees that
    /// the part is open, and nobody has it by mistake.
    pub fn decode_owners(text: &str) -> Option<Owners> {
        let stored: StoredOwners = decode(text)?;
        let doing = decode_owner(&stored.doing);
        Some(Owners {
            assignment_id: AssignmentId::parse(&stored.assignment_id)?,
            doing_id: DoingId::parse(&stored.doing_id)?,
            remembering: decode_owner(&stored.remembering),
            doing: match doing {
                PartOwner::Mentalibra => PartOwner::Nobody,
                doing => doing,
            },
        })
    }

    pub fn encode_offer(offer: &ResponsibilityOffer) -> String {
        let declined = offer.declined.as_ref();
        to_json(&StoredOffer {
            id: offer.offer_id.to_string(),
            assignment_id: offer.assignment_id.to_string(),
            remembering: offer.parts.contains(&OwnerPart::Remembering),
            doing: offer.parts.contains(&OwnerPart::Doing),
            from: offer.from.map(|from| from.to_string()),
            to: offer.to.to_string(),
            by: offer.proposed_by.to_string(),
            note: offer.note.clone(),
            at: offer.offered_at.unix_millis,
            declined: declined.map(|declined| StoredRefusal {
                at: declined.at.unix_millis,
                note: declined.note.clone(),
            }),
        })
    }

    pub fn decode_offer(text: &str) -> Option<ResponsibilityOffer> {
        let stored: StoredOffer = decode(text)?;
        let parts = [
            (stored.remembering, OwnerPart::Remembering),
            (stored.doing, OwnerPart::Doing),
        ];
        let from = match stored.from {
            Some(from) => Some(MemberId::parse(&from)?),
            None => None,
        };
        let to_time = |unix_millis| Timestamp { unix_millis };
        Some(ResponsibilityOffer {
            offer_id: OfferId::parse(&stored.id)?,
            assignment_id: AssignmentId::parse(&stored.assignment_id)?,
            parts: parts
                .into_iter()
                .filter_map(|(is_offered, part)| is_offered.then_some(part))
                .collect(),
            from,
            to: MemberId::parse(&stored.to)?,
            proposed_by: MemberId::parse(&stored.by)?,
            note: stored.note,
            offered_at: to_time(stored.at),
            declined: stored.declined.map(|declined| Refusal {
                at: to_time(declined.at),
                note: declined.note,
            }),
        })
    }
}

fn decode<T: serde::de::DeserializeOwned>(text: &str) -> Option<T> {
    from_json(text).filter(|_| text.len() <= MOST_BYTES)
}

fn encode_owner(owner: PartOwner) -> Value {
    match owner {
        PartOwner::Member(member_id) => json!({ "member": member_id.to_string() }),
        PartOwner::Mentalibra => MENTALIBRA.into(),
        PartOwner::Nobody => Value::Null,
    }
}

fn decode_owner(value: &Value) -> PartOwner {
    if value.as_str() == Some(MENTALIBRA) {
        return PartOwner::Mentalibra;
    }
    let member_id = value["member"].as_str().and_then(MemberId::parse);
    member_id.map_or(PartOwner::Nobody, PartOwner::Member)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;
    use crate::{
        reminder::test_data::{ME, PARTNER},
        responsibility::test_data::{offer, owners},
    };

    use PartOwner::{Member, Mentalibra, Nobody};

    #[test]
    fn owners_stay_the_same() {
        for (remembering, doing) in [
            (Member(ME), Member(PARTNER)),
            (Mentalibra, Nobody),
            (Nobody, Member(ME)),
        ] {
            let owners = owners(5, remembering, doing);
            let text = ResponsibilityCodec::encode_owners(&owners);
            assert_eq!(ResponsibilityCodec::decode_owners(&text), Some(owners));
        }
    }

    #[test]
    fn an_unknown_owner_is_nobody() {
        let known = owners(5, Member(ME), Member(ME));
        let text = ResponsibilityCodec::encode_owners(&known);
        let member = to_json(&encode_owner(Member(ME)));
        for unknown in ["\"robot\"", "5", "{\"member\":\"x\"}", "{\"team\":[]}"] {
            let text = text.replace(&member, unknown);
            let expected = Some(owners(5, Nobody, Nobody));
            assert_eq!(ResponsibilityCodec::decode_owners(&text), expected);
        }
        let text = text.replace(&member, "\"mentalibra\"");
        let expected = Some(owners(5, Mentalibra, Nobody));
        assert_eq!(ResponsibilityCodec::decode_owners(&text), expected);
    }

    #[test]
    fn an_offer_stays_the_same() {
        let declined = ResponsibilityOffer {
            parts: BTreeSet::from([OwnerPart::Remembering, OwnerPart::Doing]),
            from: None,
            declined: Some(Refusal {
                at: Timestamp { unix_millis: 30 },
                note: "Not now".into(),
            }),
            ..offer(6)
        };
        let remembering = ResponsibilityOffer {
            parts: BTreeSet::from([OwnerPart::Remembering]),
            ..offer(6)
        };
        for offer in [offer(6), declined, remembering] {
            let text = ResponsibilityCodec::encode_offer(&offer);
            assert_eq!(ResponsibilityCodec::decode_offer(&text), Some(offer));
        }
    }

    #[test]
    fn what_makes_no_sense_is_not_read() {
        let text = ResponsibilityCodec::encode_offer(&offer(6));
        let from = format!("\"from\":\"{ME}\"");
        assert!(text.contains(&from));
        for broken in [
            String::new(),
            text.replace(&from, "\"from\":\"x\""),
            text.replace(&PARTNER.to_string(), "x"),
            text.replace(&from, "\"urgent\":true"),
        ] {
            assert_eq!(ResponsibilityCodec::decode_offer(&broken), None);
        }
        assert_eq!(ResponsibilityCodec::decode_owners("{}"), None);
    }

    #[test]
    fn a_very_long_text_is_not_read() {
        let with_note = |length| {
            let note = "x".repeat(length);
            let offer = ResponsibilityOffer { note, ..offer(6) };
            ResponsibilityCodec::encode_offer(&offer)
        };
        let rest = with_note(0).len();
        let longest = with_note(MOST_BYTES - rest);
        assert_eq!(longest.len(), MOST_BYTES);
        assert!(ResponsibilityCodec::decode_offer(&longest).is_some());
        let too_long = with_note(MOST_BYTES - rest + 1);
        assert_eq!(ResponsibilityCodec::decode_offer(&too_long), None);
    }
}
