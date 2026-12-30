//! Translates between responsibilities and the family document.

use automerge::{AutoCommit, ObjId, ROOT, ReadDoc};

use crate::{
    area_schema as schema,
    document_fields::{
        child, delete, ids_in, long_text, new_long_text, new_map, number, put, put_or_delete, text,
        update_long_text, values, write_ids,
    },
    household::{AreaDocument, AssignmentId, DoingId, OfferId, ResponsibilityId, Timestamp},
    responsibility::{Owners, PartOwner, Refusal, Responsibility, ResponsibilityOffer},
    responsibility_codec::ResponsibilityCodec,
    responsibility_rules::ResponsibilityRules,
    schema_version_update::SchemaVersionUpdate,
};

/// How long a follow-up waits, unless it can be read.
const USUAL_FOLLOW_UP_DAYS: u16 = 3;

/// Far more than a text may have, also if two wrote in it at once. Another
/// device can write anything.
const MOST_CHARS: usize = 20_000;

/// If nobody can tell who owns it.
const NO_OWNERS: Owners = Owners {
    assignment_id: AssignmentId::from_bytes([0; 16]),
    doing_id: DoingId::from_bytes([0; 16]),
    remembering: PartOwner::Nobody,
    doing: PartOwner::Nobody,
};

/// Writes and reads responsibilities. Each has an entry of its own at the
/// root, for the same reason as in `PersonDocumentMapper`.
#[derive(Debug)]
pub struct ResponsibilityDocumentMapper;

impl ResponsibilityDocumentMapper {
    /// Writes only what differs from what this app reads, so that a change
    /// made elsewhere at the same time is kept, and so is what it cannot read.
    ///
    /// From the first one on, older apps ask for an update: they would show
    /// tasks as if nobody took care of them.
    pub fn write(mut area: AreaDocument, responsibility: &Responsibility) -> AreaDocument {
        SchemaVersionUpdate::raise(&mut area.document);
        let document = &mut area.document;
        let field = schema::responsibility_key(responsibility.responsibility_id);
        let entry = child(document, &ROOT, &field)
            .unwrap_or_else(|| create_entry(document, &field, responsibility));
        let stored = responsibility_in(document, &entry, responsibility.responsibility_id);
        if stored.title != responsibility.title {
            let title = responsibility.title.as_str();
            put(document, &entry, schema::TITLE, title);
        }
        write_ids(
            document,
            &entry,
            schema::PERSONS,
            &responsibility.person_ids,
        );
        if stored.owners != responsibility.owners {
            let owners = ResponsibilityCodec::encode_owners(&responsibility.owners);
            put(document, &entry, schema::OWNERS, owners);
        }
        let encode_offer = |responsibility: &Responsibility| {
            let offer = responsibility.offer.as_ref();
            offer.map(ResponsibilityCodec::encode_offer)
        };
        let offer = encode_offer(responsibility);
        // Fewer than there were: whoever wrote it knew of the others.
        let has_fewer = stored.other_offers.len() > responsibility.other_offers.len();
        if encode_offer(&stored) != offer || has_fewer {
            put_or_delete(document, &entry, schema::OFFER, offer);
        }
        write_refusals(document, &entry, responsibility);
        if stored.knowledge != responsibility.knowledge {
            let knowledge = &responsibility.knowledge;
            update_long_text(document, &entry, schema::KNOWLEDGE, knowledge);
        }
        if stored.follow_up_days != responsibility.follow_up_days {
            let days = i64::from(responsibility.follow_up_days);
            put(document, &entry, schema::FOLLOW_UP_DAYS, days);
        }
        if stored.trashed_at != responsibility.trashed_at {
            let trashed_at = responsibility.trashed_at.map(|at| at.unix_millis);
            put_or_delete(document, &entry, schema::TRASHED_AT, trashed_at);
        }
        area
    }

    /// Every responsibility, ordered by identifier. One whose title cannot be
    /// read has an empty one: its tasks still belong to somebody.
    pub fn list(area: &AreaDocument) -> Vec<Responsibility> {
        let document = &area.document;
        document
            .keys(ROOT)
            .filter_map(|field| {
                let id = field.strip_prefix(schema::RESPONSIBILITY)?;
                let entry = child(document, &ROOT, &field)?;
                let id = ResponsibilityId::parse(id)?;
                Some(responsibility_in(document, &entry, id))
            })
            .collect()
    }
}

/// The persons and the text are there from the beginning: two devices creating
/// one of them at once would lose what the other put into it.
fn create_entry(document: &mut AutoCommit, field: &str, responsibility: &Responsibility) -> ObjId {
    let entry = new_map(document, &ROOT, field);
    let created_at = responsibility.created_at.unix_millis;
    put(document, &entry, schema::CREATED_AT, created_at);
    new_map(document, &entry, schema::PERSONS);
    new_long_text(document, &entry, schema::KNOWLEDGE);
    entry
}

/// Each answer is kept under the offer it belongs to, so that it cannot touch
/// another one. Answers to offers that are gone go as well.
fn write_refusals(document: &mut AutoCommit, entry: &ObjId, responsibility: &Responsibility) {
    let offers = responsibility.offer.iter();
    let offers: Vec<_> = offers.chain(&responsibility.other_offers).collect();
    for offer in &offers {
        let key = refusal_key(offer.offer_id);
        let refusal = offer.declined.as_ref();
        if find_refusal(document, entry, offer.offer_id).as_ref() != refusal {
            let refusal = refusal.map(ResponsibilityCodec::encode_refusal);
            put_or_delete(document, entry, &key, refusal);
        }
    }
    let needed: Vec<_> = offers.iter().map(|it| refusal_key(it.offer_id)).collect();
    for key in document.keys(entry).collect::<Vec<_>>() {
        if key.starts_with(schema::REFUSAL) && !needed.contains(&key) {
            delete(document, entry, &key);
        }
    }
}

fn refusal_key(offer_id: OfferId) -> String {
    format!("{}{offer_id}", schema::REFUSAL)
}

fn find_refusal(document: &AutoCommit, entry: &ObjId, offer_id: OfferId) -> Option<Refusal> {
    let refusal = text(document, entry, &refusal_key(offer_id))?;
    ResponsibilityCodec::decode_refusal(&refusal)
}

fn responsibility_in(
    document: &AutoCommit,
    entry: &ObjId,
    responsibility_id: ResponsibilityId,
) -> Responsibility {
    let time_in = |key| ResponsibilityCodec::decode_time(number(document, entry, key)?);
    let (owners, other_owners) = read_all(
        document,
        entry,
        schema::OWNERS,
        ResponsibilityCodec::decode_owners,
    );
    let (offer, other_offers) = read_all(document, entry, schema::OFFER, |text| {
        let offer = ResponsibilityCodec::decode_offer(text)?;
        Some(ResponsibilityOffer {
            declined: find_refusal(document, entry, offer.offer_id),
            ..offer
        })
    });
    let follow_up_days = number(document, entry, schema::FOLLOW_UP_DAYS);
    Responsibility {
        responsibility_id,
        title: shorten(text(document, entry, schema::TITLE)),
        person_ids: ids_in(document, entry, schema::PERSONS),
        owners: owners.unwrap_or(NO_OWNERS),
        has_conflict: !other_owners.is_empty(),
        offer,
        other_offers,
        knowledge: shorten(long_text(document, entry, schema::KNOWLEDGE)),
        follow_up_days: follow_up_days
            .and_then(|days| u16::try_from(days).ok())
            .filter(|days| ResponsibilityRules::can_wait(*days))
            .unwrap_or(USUAL_FOLLOW_UP_DAYS),
        created_at: time_in(schema::CREATED_AT).unwrap_or(Timestamp { unix_millis: 0 }),
        trashed_at: time_in(schema::TRASHED_AT),
    }
}

fn shorten(text: Option<String>) -> String {
    let text = text.unwrap_or_default();
    match text.char_indices().nth(MOST_CHARS) {
        Some((end, _)) => text[..end].into(),
        None => text,
    }
}

/// The value that counts, and the others that were written at the same time.
fn read_all<T: PartialEq>(
    document: &AutoCommit,
    entry: &ObjId,
    key: &str,
    decode: impl Fn(&str) -> Option<T>,
) -> (Option<T>, Vec<T>) {
    let counting = text(document, entry, key).and_then(|text| decode(&text));
    let mut others = Vec::new();
    for (value, _) in values(document, entry, key) {
        if let Some(value) = value.as_str().and_then(&decode)
            && Some(&value) != counting.as_ref()
            && !others.contains(&value)
        {
            others.push(value);
        }
    }
    (counting, others)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use automerge::ScalarValue;

    use super::*;
    use crate::{
        area_merge::AreaMerge,
        area_schema::SCHEMA,
        household_document_mapper::test_data::founding_documents,
        reminder::test_data::{CHILD, ME, PARTNER},
        responsibility::test_data::{offer, owners, shoes},
    };

    use PartOwner::{Member, Mentalibra, Nobody};

    fn family() -> AreaDocument {
        founding_documents().remove(0)
    }

    fn family_with(responsibility: &Responsibility) -> AreaDocument {
        ResponsibilityDocumentMapper::write(family(), responsibility)
    }

    fn list(area: &AreaDocument) -> Vec<Responsibility> {
        ResponsibilityDocumentMapper::list(area)
    }

    fn entry(area: &AreaDocument) -> ObjId {
        let key = schema::responsibility_key(shoes().responsibility_id);
        child(&area.document, &ROOT, &key).unwrap()
    }

    /// What every device has after each of them saved its version.
    fn merge_areas(start: &AreaDocument, versions: &[Responsibility]) -> AreaDocument {
        let saved: Vec<_> = versions
            .iter()
            .map(|version| {
                let area = AreaDocument {
                    area_id: start.area_id,
                    document: start.document.clone().fork(),
                };
                ResponsibilityDocumentMapper::write(area, version)
            })
            .collect();
        let join = |one: AreaDocument, two| AreaMerge::run(one, two).unwrap().document;
        let merged = saved.iter().cloned().reduce(join).unwrap();
        let other_way = saved.into_iter().rev().reduce(join).unwrap();
        assert_eq!(list(&merged), list(&other_way));
        merged
    }

    fn merge(one: &Responsibility, two: &Responsibility) -> Responsibility {
        let versions = [one.clone(), two.clone()];
        list(&merge_areas(&family_with(&shoes()), &versions)).remove(0)
    }

    fn refusal() -> Refusal {
        Refusal {
            at: Timestamp { unix_millis: 30 },
            note: "Not now".into(),
        }
    }

    fn declined(number: u8) -> ResponsibilityOffer {
        ResponsibilityOffer {
            declined: Some(refusal()),
            ..offer(number)
        }
    }

    fn with_offer(offer: ResponsibilityOffer) -> Responsibility {
        Responsibility {
            offer: Some(offer),
            ..shoes()
        }
    }

    fn full() -> Responsibility {
        Responsibility {
            title: "Clothes".into(),
            person_ids: BTreeSet::from([PARTNER]),
            owners: owners(2, Mentalibra, Member(PARTNER)),
            offer: Some(declined(5)),
            knowledge: "Größe 32 👟".into(),
            follow_up_days: 7,
            trashed_at: Some(Timestamp { unix_millis: 40 }),
            ..shoes()
        }
    }

    #[test]
    fn everything_can_be_written_changed_and_taken_back() {
        let area = family_with(&shoes());
        assert_eq!(list(&area), [shoes()]);
        let area = ResponsibilityDocumentMapper::write(area, &full());
        assert_eq!(list(&area), [full()]);
        let area = ResponsibilityDocumentMapper::write(area, &shoes());
        assert_eq!(list(&area), [shoes()]);
        assert_eq!(list(&family_with(&full())), [full()]);
    }

    #[test]
    fn the_first_one_needs_a_newer_app() {
        assert_eq!(number(&family().document, &ROOT, SCHEMA), Some(0));
        let area = family_with(&shoes());
        assert_eq!(number(&area.document, &ROOT, SCHEMA), Some(1));
    }

    #[test]
    fn saving_without_a_change_writes_nothing() {
        let mut area = family_with(&full());
        let before = area.document.get_heads();
        let mut area = ResponsibilityDocumentMapper::write(area, &full());
        assert_eq!(area.document.get_heads(), before);
    }

    #[test]
    fn different_changes_at_the_same_time_are_all_kept() {
        let one = Responsibility {
            title: "Boots".into(),
            person_ids: BTreeSet::from([CHILD, PARTNER]),
            ..shoes()
        };
        let two = Responsibility {
            follow_up_days: 9,
            person_ids: BTreeSet::from([CHILD, ME]),
            ..shoes()
        };
        let expected = Responsibility {
            person_ids: BTreeSet::from([CHILD, ME, PARTNER]),
            follow_up_days: 9,
            ..one.clone()
        };
        assert_eq!(merge(&one, &two), expected);
    }

    #[test]
    fn two_can_write_in_the_same_text() {
        let write = |knowledge: String| Responsibility {
            knowledge,
            ..shoes()
        };
        let text = shoes().knowledge;
        let merged = merge(
            &write(format!("Shop: Main Street. {text}")),
            &write(format!("{text} No laces.")),
        );
        let expected = format!("Shop: Main Street. {text} No laces.");
        assert_eq!(merged.knowledge, expected);
    }

    #[test]
    fn two_assignments_at_the_same_time_are_never_mixed() {
        let assign = |number, remembering, doing| Responsibility {
            owners: owners(number, remembering, doing),
            ..shoes()
        };
        let one = assign(2, Member(PARTNER), Member(ME));
        let two = assign(3, Mentalibra, Nobody);
        let merged = merge(&one, &two);
        assert!([one.owners, two.owners].contains(&merged.owners));
        assert!(merged.has_conflict);
        assert!(!merge(&one, &one).has_conflict, "both the same");
        // The next assignment settles it.
        let area = merge_areas(&family_with(&shoes()), &[one, two]);
        let settled = assign(4, Nobody, Member(ME));
        let area = ResponsibilityDocumentMapper::write(area, &settled);
        assert_eq!(list(&area), [settled]);
    }

    #[test]
    fn offers_that_lost_can_still_be_seen() {
        let versions = [5, 6, 7].map(|number| with_offer(offer(number)));
        let merged = list(&merge_areas(&family_with(&shoes()), &versions)).remove(0);
        let mut offers = merged.other_offers;
        assert_eq!(offers.len(), 2);
        offers.extend(merged.offer);
        offers.sort_by_key(|offer| offer.offer_id);
        assert_eq!(offers, [offer(5), offer(6), offer(7)]);
    }

    #[test]
    fn a_refusal_takes_no_newer_offer_away() {
        let start = family_with(&with_offer(offer(5)));
        let versions = [with_offer(declined(5)), with_offer(offer(6))];
        let area = merge_areas(&start, &versions);
        assert_eq!(list(&area), [with_offer(offer(6))]);
        // The answer goes with the next change, and only that one.
        let area = ResponsibilityDocumentMapper::write(area, &with_offer(declined(6)));
        assert_eq!(list(&area), [with_offer(declined(6))]);
        let keys: Vec<_> = area.document.keys(entry(&area)).collect();
        let refusals = keys.iter().filter(|key| key.starts_with(schema::REFUSAL));
        assert_eq!(refusals.count(), 1);
    }

    #[test]
    fn whoever_chose_one_offer_ends_the_others() {
        let versions = [5, 6].map(|number| with_offer(offer(number)));
        let area = merge_areas(&family_with(&shoes()), &versions);
        let chosen = Responsibility {
            other_offers: Vec::new(),
            ..list(&area).remove(0)
        };
        let settled = ResponsibilityDocumentMapper::write(area.clone(), &chosen);
        assert_eq!(list(&settled), [chosen]);
        let none = ResponsibilityDocumentMapper::write(area, &shoes());
        assert_eq!(list(&none), [shoes()]);
    }

    #[test]
    fn an_offer_that_lost_can_be_declined() {
        let versions = [5, 6].map(|number| with_offer(offer(number)));
        let area = merge_areas(&family_with(&shoes()), &versions);
        let mut answered = list(&area).remove(0);
        answered.other_offers[0].declined = Some(refusal());
        let area = ResponsibilityDocumentMapper::write(area, &answered);
        assert_eq!(list(&area), [answered]);
    }

    #[test]
    fn a_text_that_nobody_can_have_typed_is_cut() {
        let long = |length| Responsibility {
            title: "ü".repeat(length),
            knowledge: "ü".repeat(length),
            ..shoes()
        };
        let longest = long(MOST_CHARS);
        assert_eq!(
            list(&family_with(&long(MOST_CHARS + 1))),
            std::slice::from_ref(&longest)
        );
        assert_eq!(list(&family_with(&longest)), [longest]);
    }

    #[test]
    fn what_another_device_wrote_wrong_breaks_nothing_else() {
        let usual = || Responsibility {
            follow_up_days: 3,
            ..full()
        };
        let cases: [(&str, ScalarValue, Responsibility); 10] = [
            (
                schema::TITLE,
                5.into(),
                Responsibility {
                    title: String::new(),
                    ..full()
                },
            ),
            (schema::FOLLOW_UP_DAYS, 0.into(), usual()),
            (schema::FOLLOW_UP_DAYS, 31.into(), usual()),
            (
                schema::TRASHED_AT,
                i64::MAX.into(),
                Responsibility {
                    trashed_at: None,
                    ..full()
                },
            ),
            (
                schema::OWNERS,
                "?".into(),
                Responsibility {
                    owners: NO_OWNERS,
                    ..full()
                },
            ),
            (
                schema::OFFER,
                5.into(),
                Responsibility {
                    offer: None,
                    ..full()
                },
            ),
            (
                schema::KNOWLEDGE,
                5.into(),
                Responsibility {
                    knowledge: String::new(),
                    ..full()
                },
            ),
            (schema::FOLLOW_UP_DAYS, (-1).into(), usual()),
            (
                schema::PERSONS,
                5.into(),
                Responsibility {
                    person_ids: BTreeSet::new(),
                    ..full()
                },
            ),
            (
                schema::CREATED_AT,
                "?".into(),
                Responsibility {
                    created_at: Timestamp { unix_millis: 0 },
                    ..full()
                },
            ),
        ];
        for (key, value, expected) in cases {
            let mut area = family_with(&full());
            let entry = entry(&area);
            put(&mut area.document, &entry, key, value);
            assert_eq!(list(&area), std::slice::from_ref(&expected), "{key}");
            // It can be repaired, and what cannot be read stays until then.
            let same = ResponsibilityDocumentMapper::write(area, &expected);
            let repaired = Responsibility {
                created_at: expected.created_at,
                ..full()
            };
            let area = ResponsibilityDocumentMapper::write(same, &repaired);
            assert_eq!(list(&area), [repaired], "{key}");
        }
    }

    #[test]
    fn entries_without_an_identifier_are_left_out() {
        let mut area = family();
        let unnamed = format!("{}x", schema::RESPONSIBILITY);
        let unnamed = new_map(&mut area.document, &ROOT, &unnamed);
        put(&mut area.document, &unnamed, schema::TITLE, "Car");
        assert_eq!(list(&area), []);
    }
}
