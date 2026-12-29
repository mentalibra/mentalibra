//! The stored form of who owns a responsibility and of an offer.

use std::collections::BTreeSet;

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

/// Writes both parts as one JSON text, an offer as another, and so its
/// refusal. Each makes sense only as a whole, so that two devices must not mix
/// them. The refusal is on its own because somebody else writes it: with the
/// offer in it, it could take the place of a newer one.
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
        })
    }

    /// Without its refusal, which is stored elsewhere. An offer of nothing is
    /// none.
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
        let parts: BTreeSet<_> = parts
            .into_iter()
            .filter_map(|(is_offered, part)| is_offered.then_some(part))
            .collect();
        if parts.is_empty() {
            return None;
        }
        Some(ResponsibilityOffer {
            offer_id: OfferId::parse(&stored.id)?,
            assignment_id: AssignmentId::parse(&stored.assignment_id)?,
            parts,
            from,
            to: MemberId::parse(&stored.to)?,
            proposed_by: MemberId::parse(&stored.by)?,
            note: stored.note,
            offered_at: Self::decode_time(stored.at)?,
            declined: None,
        })
    }

    pub fn encode_refusal(refusal: &Refusal) -> String {
        to_json(&StoredRefusal {
            at: refusal.at.unix_millis,
            note: refusal.note.clone(),
        })
    }

    pub fn decode_refusal(text: &str) -> Option<Refusal> {
        let stored: StoredRefusal = decode(text)?;
        Some(Refusal {
            at: Self::decode_time(stored.at)?,
            note: stored.note,
        })
    }

    /// `None` if no calendar has such a day.
    pub fn decode_time(unix_millis: i64) -> Option<Timestamp> {
        let is_readable = jiff::Timestamp::from_millisecond(unix_millis).is_ok();
        is_readable.then_some(Timestamp { unix_millis })
    }

    /// The same owners with another member in place of the former one.
    pub fn replace_owner(text: &str, former: MemberId, new: MemberId) -> Option<String> {
        let mut owners = Self::decode_owners(text)?;
        for owner in [&mut owners.remembering, &mut owners.doing] {
            if *owner == PartOwner::Member(former) {
                *owner = PartOwner::Member(new);
            }
        }
        Some(Self::encode_owners(&owners))
    }

    /// The same offer with another member in place of the former one. What
    /// somebody typed stays.
    pub fn replace_offer_member(text: &str, former: MemberId, new: MemberId) -> Option<String> {
        let mut offer = Self::decode_offer(text)?;
        let named = [&mut offer.to, &mut offer.proposed_by];
        for member_id in named.into_iter().chain(offer.from.as_mut()) {
            if *member_id == former {
                *member_id = new;
            }
        }
        Some(Self::encode_offer(&offer))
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
        let both = ResponsibilityOffer {
            parts: BTreeSet::from([OwnerPart::Remembering, OwnerPart::Doing]),
            from: None,
            ..offer(6)
        };
        let remembering = ResponsibilityOffer {
            parts: BTreeSet::from([OwnerPart::Remembering]),
            ..offer(6)
        };
        for offer in [offer(6), both, remembering] {
            let text = ResponsibilityCodec::encode_offer(&offer);
            assert_eq!(ResponsibilityCodec::decode_offer(&text), Some(offer));
        }
    }

    #[test]
    fn a_refusal_stays_the_same() {
        let refusal = |unix_millis| Refusal {
            at: Timestamp { unix_millis },
            note: "Not now".into(),
        };
        let text = ResponsibilityCodec::encode_refusal(&refusal(30));
        assert_eq!(
            ResponsibilityCodec::decode_refusal(&text),
            Some(refusal(30))
        );
        let text = ResponsibilityCodec::encode_refusal(&refusal(i64::MAX));
        assert_eq!(ResponsibilityCodec::decode_refusal(&text), None);
    }

    #[test]
    fn another_member_takes_every_place_but_no_note() {
        const NEW: MemberId = MemberId::from_bytes([0xcc; 16]);
        let with = |by: MemberId| {
            let owners = owners(5, Member(by), Member(PARTNER));
            let swapped = Owners {
                remembering: owners.doing,
                doing: owners.remembering,
                ..owners
            };
            [owners, swapped].map(|owners| ResponsibilityCodec::encode_owners(&owners))
        };
        for (text, expected) in with(ME).into_iter().zip(with(NEW)) {
            let replaced = ResponsibilityCodec::replace_owner(&text, ME, NEW);
            assert_eq!(replaced, Some(expected));
        }
        let with = |from, to, proposed_by| {
            ResponsibilityCodec::encode_offer(&ResponsibilityOffer {
                from,
                to,
                proposed_by,
                note: format!("\"{ME}\""),
                ..offer(6)
            })
        };
        for (text, expected) in [
            (with(Some(ME), PARTNER, ME), with(Some(NEW), PARTNER, NEW)),
            (with(None, ME, PARTNER), with(None, NEW, PARTNER)),
        ] {
            let replaced = ResponsibilityCodec::replace_offer_member(&text, ME, NEW);
            assert_eq!(replaced, Some(expected));
        }
        assert_eq!(ResponsibilityCodec::replace_owner("?", ME, NEW), None);
        assert_eq!(
            ResponsibilityCodec::replace_offer_member("?", ME, NEW),
            None
        );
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
            text.replace("\"doing\":true", "\"doing\":false"),
            text.replace("\"at\":20", &format!("\"at\":{}", i64::MAX)),
        ] {
            assert_ne!(broken, text);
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
