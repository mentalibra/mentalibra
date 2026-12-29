//! Translates between responsibilities and the family document.

use automerge::{AutoCommit, ObjId, ROOT, ReadDoc};

use crate::{
    area_schema as schema,
    document_fields::{
        child, ids_in, long_text, new_long_text, new_map, number, put, put_or_delete, text,
        update_long_text, values, write_ids,
    },
    household::{AreaDocument, AssignmentId, DoingId, ResponsibilityId, Timestamp},
    responsibility::{Owners, PartOwner, Responsibility},
    responsibility_codec::ResponsibilityCodec,
    schema_version_update::SchemaVersionUpdate,
};

/// How long a follow-up waits, unless it can be read.
const USUAL_FOLLOW_UP_DAYS: u16 = 3;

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
        let stored = stored.as_ref();
        if stored.map(|stored| &stored.title) != Some(&responsibility.title) {
            let title = responsibility.title.as_str();
            put(document, &entry, schema::TITLE, title);
        }
        write_ids(
            document,
            &entry,
            schema::PERSONS,
            &responsibility.person_ids,
        );
        if stored.map(|stored| stored.owners) != Some(responsibility.owners) {
            let owners = ResponsibilityCodec::encode_owners(&responsibility.owners);
            put(document, &entry, schema::OWNERS, owners);
        }
        if stored.and_then(|stored| stored.offer.as_ref()) != responsibility.offer.as_ref() {
            let offer = responsibility.offer.as_ref();
            let offer = offer.map(ResponsibilityCodec::encode_offer);
            put_or_delete(document, &entry, schema::OFFER, offer);
        }
        if stored.map(|stored| &stored.knowledge) != Some(&responsibility.knowledge) {
            let knowledge = &responsibility.knowledge;
            update_long_text(document, &entry, schema::KNOWLEDGE, knowledge);
        }
        if stored.map(|stored| stored.follow_up_days) != Some(responsibility.follow_up_days) {
            let days = i64::from(responsibility.follow_up_days);
            put(document, &entry, schema::FOLLOW_UP_DAYS, days);
        }
        if stored.and_then(|stored| stored.trashed_at) != responsibility.trashed_at {
            let trashed_at = responsibility.trashed_at.map(|at| at.unix_millis);
            put_or_delete(document, &entry, schema::TRASHED_AT, trashed_at);
        }
        area
    }

    /// Every responsibility with a readable title, ordered by identifier.
    pub fn list(area: &AreaDocument) -> Vec<Responsibility> {
        let document = &area.document;
        document
            .keys(ROOT)
            .filter_map(|field| {
                let id = field.strip_prefix(schema::RESPONSIBILITY)?;
                let entry = child(document, &ROOT, &field)?;
                responsibility_in(document, &entry, ResponsibilityId::parse(id)?)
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

fn responsibility_in(
    document: &AutoCommit,
    entry: &ObjId,
    responsibility_id: ResponsibilityId,
) -> Option<Responsibility> {
    let time_in = |key| {
        let unix_millis = number(document, entry, key)?;
        Some(Timestamp { unix_millis })
    };
    let (owners, other_owners) = read_both(
        document,
        entry,
        schema::OWNERS,
        ResponsibilityCodec::decode_owners,
    );
    let (offer, other_offer) = read_both(
        document,
        entry,
        schema::OFFER,
        ResponsibilityCodec::decode_offer,
    );
    let follow_up_days = number(document, entry, schema::FOLLOW_UP_DAYS);
    Some(Responsibility {
        responsibility_id,
        title: text(document, entry, schema::TITLE)?,
        person_ids: ids_in(document, entry, schema::PERSONS),
        owners: owners.unwrap_or(NO_OWNERS),
        has_conflict: other_owners.is_some(),
        offer,
        other_offer,
        knowledge: long_text(document, entry, schema::KNOWLEDGE).unwrap_or_default(),
        follow_up_days: follow_up_days
            .and_then(|days| u16::try_from(days).ok())
            .unwrap_or(USUAL_FOLLOW_UP_DAYS),
        created_at: time_in(schema::CREATED_AT).unwrap_or(Timestamp { unix_millis: 0 }),
        trashed_at: time_in(schema::TRASHED_AT),
    })
}

/// The value that counts, and another one that was written at the same time.
fn read_both<T: PartialEq>(
    document: &AutoCommit,
    entry: &ObjId,
    key: &str,
    decode: impl Fn(&str) -> Option<T>,
) -> (Option<T>, Option<T>) {
    let counting = text(document, entry, key).and_then(|text| decode(&text));
    let mut written = values(document, entry, key).filter_map(|(value, _)| decode(value.as_str()?));
    let other = written.find(|value| Some(value) != counting.as_ref());
    (counting, other)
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

    /// What both have after each of two devices saved its version.
    fn merge(one: &Responsibility, two: &Responsibility) -> Responsibility {
        let mut start = family_with(&shoes());
        let mut save = |responsibility| {
            let area = AreaDocument {
                area_id: start.area_id,
                document: start.document.fork(),
            };
            ResponsibilityDocumentMapper::write(area, responsibility)
        };
        let (one, two) = (save(one), save(two));
        let merged = AreaMerge::run(one.clone(), two.clone()).unwrap().document;
        let other_way = AreaMerge::run(two, one).unwrap().document;
        assert_eq!(list(&merged), list(&other_way));
        list(&merged).remove(0)
    }

    fn full() -> Responsibility {
        Responsibility {
            title: "Clothes".into(),
            person_ids: BTreeSet::from([PARTNER]),
            owners: owners(2, Mentalibra, Member(PARTNER)),
            offer: Some(offer(5)),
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
        // The next assignment settles it.
        let area = family_with(&shoes());
        assert!(!list(&area)[0].has_conflict);
        assert!(!merge(&one, &one).has_conflict, "both the same");
    }

    #[test]
    fn an_offer_that_lost_can_still_be_seen() {
        let with_offer = |number| Responsibility {
            offer: Some(offer(number)),
            ..shoes()
        };
        let merged = merge(&with_offer(5), &with_offer(6));
        let numbers = [merged.offer, merged.other_offer].map(Option::unwrap);
        assert!(numbers == [offer(5), offer(6)] || numbers == [offer(6), offer(5)]);
    }

    #[test]
    fn what_another_device_wrote_wrong_breaks_nothing_else() {
        let cases: [(&str, ScalarValue, Responsibility); 6] = [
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
            (
                schema::FOLLOW_UP_DAYS,
                (-1).into(),
                Responsibility {
                    follow_up_days: 3,
                    ..full()
                },
            ),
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
    fn entries_without_a_title_or_an_identifier_are_left_out() {
        let mut area = family_with(&shoes());
        let entry = entry(&area);
        put(&mut area.document, &entry, schema::TITLE, 5);
        let unnamed = format!("{}x", schema::RESPONSIBILITY);
        let unnamed = new_map(&mut area.document, &ROOT, &unnamed);
        put(&mut area.document, &unnamed, schema::TITLE, "Car");
        assert_eq!(list(&area), []);
    }
}
